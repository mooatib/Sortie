//! The virtualized file list: visible rows, selection, sort and filter state.
//! The rows themselves live in the core `Session`; this view only decides what to show.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    ClickEvent, Context, Div, EventEmitter, Modifiers, ObjectFit, RenderImage, ScrollStrategy,
    Stateful, StyledImage, UniformListScrollHandle, Window, canvas, div, img, prelude::*, px, rgb,
    uniform_list,
};
use image::Frame;
use sortie_core::format::{format_size, format_timestamp};
use sortie_core::preview::{PreviewCache, neighbours};
use sortie_core::thumbnail::generate::is_supported as thumbnail_supported;
use sortie_core::thumbnail::{self, DEFAULT_MAX_SIDE, ThumbnailDiskCache, grid};
use sortie_core::{
    Decision, FileEntry, Filter, Label, Rating, Row, Selection, SelectionSummary, Session, SortKey,
    SortOrder,
};

/// Height of every row. `uniform_list` needs a fixed height to scroll 50k rows smoothly.
const ROW_HEIGHT: f32 = 24.0;

/// Width of the decision column in the list: the decision, stars, label dot and tag count.
const DECISION_WIDTH: f32 = 190.0;

/// Width of the modified-time column. Wide enough for "YYYY-MM-DD HH:MM UTC".
const MODIFIED_WIDTH: f32 = 170.0;

/// Width and height of one thumbnail tile, in logical pixels.
const TILE_SIZE: f32 = 112.0;

/// Space between tiles, and around the grid, in logical pixels.
const TILE_GAP: f32 = 8.0;

/// Memory budget for decoded thumbnails kept for drawing: 128 MB, about 500 full tiles.
const THUMB_MEMORY_BUDGET: usize = 128 * 1024 * 1024;

/// Most thumbnail jobs running at once. Bounds CPU use and the work wasted on tiles the
/// user has already scrolled past.
const MAX_THUMBS_IN_FLIGHT: usize = 6;

/// How the file list is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    /// One detailed row per file.
    List,
    /// Rows of thumbnail tiles.
    Grid,
}

/// Largest size of the on-disk thumbnail cache: 500 MB.
const DISK_CACHE_BUDGET: u64 = 500 * 1024 * 1024;

/// A thumbnail ready to draw, with its size in bytes for the memory budget.
type ThumbResult = Result<(Arc<RenderImage>, usize), ()>;

/// Sent when the focused file (the selection's cursor) changes, so the viewer can show it.
pub struct SelectionChanged;

/// Shows the session's rows through the current filter, sort and selection.
pub struct FileListView {
    session: Session,
    filter: Filter,
    /// Indices into `session.rows()` of the rows that pass the filter, in display order.
    visible: Vec<usize>,
    /// The selected rows, as indices into `session.rows()`, which stay stable across filter
    /// changes. Its cursor is the focused file that the viewer and info panel show.
    selection: Selection,
    key: SortKey,
    order: SortOrder,
    scroll: UniformListScrollHandle,
    mode: ViewMode,
    /// Scroll state of the grid. Separate from `scroll`, because each belongs to one list element.
    grid_scroll: UniformListScrollHandle,
    /// Tiles per row, from the last measured width. Starts at a guess until the first paint.
    columns: usize,
    /// Width available to the grid, in logical pixels, as last measured.
    grid_width: Option<f32>,
    /// Where thumbnails are cached on disk. `None` turns the disk cache off.
    thumb_dir: Option<PathBuf>,
    /// True once the disk cache has been pruned in this run.
    cache_pruned: bool,
    /// Thumbnails ready to draw, least recently used evicted first.
    thumbs: PreviewCache<Arc<RenderImage>>,
    /// Every path ever inserted into `thumbs` since the last reset, so they can be freed.
    thumb_keys: HashSet<PathBuf>,
    /// Files whose thumbnail is being made right now.
    thumbs_in_flight: HashSet<PathBuf>,
    /// Files that cannot have a thumbnail (RAW, corrupt, ...). They keep a placeholder tile.
    thumbs_failed: HashSet<PathBuf>,
    /// Incremented when the session is replaced; results of older jobs are dropped.
    thumb_generation: u64,
    /// Images the cache let go of. They are dropped on the GPU at the next render,
    /// because that is where a `Window` is at hand.
    to_drop: Vec<Arc<RenderImage>>,
}

impl FileListView {
    /// An empty list sorted by name, showing every file. Thumbnails are cached in `thumb_dir`.
    pub fn new(thumb_dir: Option<PathBuf>) -> Self {
        Self {
            session: Session::new(PathBuf::new(), Vec::new()),
            filter: Filter::default(),
            visible: Vec::new(),
            selection: Selection::new(),
            key: SortKey::Name,
            order: SortOrder::Ascending,
            scroll: UniformListScrollHandle::new(),
            mode: ViewMode::List,
            grid_scroll: UniformListScrollHandle::new(),
            columns: 4,
            grid_width: None,
            thumb_dir,
            cache_pruned: false,
            thumbs: PreviewCache::new(THUMB_MEMORY_BUDGET),
            thumb_keys: HashSet::new(),
            thumbs_in_flight: HashSet::new(),
            thumbs_failed: HashSet::new(),
            thumb_generation: 0,
            to_drop: Vec::new(),
        }
    }

    /// The current view mode.
    pub fn view_mode(&self) -> ViewMode {
        self.mode
    }

    /// Switches between the detailed list and the thumbnail grid, keeping the selection in view.
    pub fn toggle_view_mode(&mut self, cx: &mut Context<Self>) {
        self.mode = match self.mode {
            ViewMode::List => ViewMode::Grid,
            ViewMode::Grid => ViewMode::List,
        };
        if let Some(position) = self.selected_position() {
            self.scroll_to_position(position);
        }
        cx.notify();
    }

    /// The current sort column and direction. A scan sorts its rows with it before they arrive.
    pub fn sort_state(&self) -> (SortKey, SortOrder) {
        (self.key, self.order)
    }

    /// The session behind the list.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// How many rows pass the current filter.
    pub fn visible_count(&self) -> usize {
        self.visible.len()
    }

    /// The filter currently applied.
    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    /// Replaces the session after a scan. The session must already be sorted.
    pub fn set_session(&mut self, session: Session, cx: &mut Context<Self>) {
        self.prune_disk_cache(cx);
        let before = self.selected_path();
        self.session = session;
        self.selection.clear();
        self.reset_thumbnails();
        self.refresh_visible(Some(0));
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.grid_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.notify_selection(before, cx);
        cx.notify();
    }

    /// Trims the on-disk thumbnail cache to `DISK_CACHE_BUDGET`, once per run, off the UI thread.
    fn prune_disk_cache(&mut self, cx: &mut Context<Self>) {
        if self.cache_pruned {
            return;
        }
        self.cache_pruned = true;
        let Some(dir) = self.thumb_dir.clone() else {
            return;
        };
        cx.background_spawn(async move {
            // Best effort: a missing directory or a failed removal is not worth reporting.
            let _ = ThumbnailDiskCache::new(dir).prune(DISK_CACHE_BUDGET);
        })
        .detach();
    }

    /// Sorts by `key`. Choosing the current key again reverses the direction.
    pub fn sort_by(&mut self, key: SortKey, cx: &mut Context<Self>) {
        let before = self.selected_path();
        self.order = if key == self.key {
            self.order.flipped()
        } else {
            SortOrder::Ascending
        };
        self.key = key;
        // Sorting moves the rows, so their indices change. Remember each file that matters to
        // the selection by path, then look its new index up. The paths are cloned because the
        // rows they borrow from are about to be reordered.
        let wanted: HashMap<PathBuf, usize> = self
            .selection
            .rows()
            .into_iter()
            .chain(self.selection.anchor())
            .chain(self.selection.cursor())
            .filter_map(|ix| Some((self.session.rows().get(ix)?.entry.path.clone(), ix)))
            .collect();
        self.session.sort(self.key, self.order);
        let mut moved: HashMap<usize, usize> = HashMap::new();
        if !wanted.is_empty() {
            for (new_ix, row) in self.session.rows().iter().enumerate() {
                if let Some(&old_ix) = wanted.get(&row.entry.path) {
                    moved.insert(old_ix, new_ix);
                }
            }
        }
        self.selection.remap(|old| moved.get(&old).copied());
        let position = self.selected_position();
        self.refresh_visible(position);
        self.notify_selection(before, cx);
        cx.notify();
    }

    /// Shows only the rows that pass `filter`.
    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        let before = self.selected_path();
        let position = self.selected_position();
        self.filter = filter;
        self.refresh_visible(position);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.grid_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.notify_selection(before, cx);
        cx.notify();
    }

    /// Sets the decision of every selected file. With a single file selected, moves the
    /// selection to the next visible file afterwards (auto-advance). Returns true if any
    /// decision changed.
    pub fn mark_selected(&mut self, decision: Decision, cx: &mut Context<Self>) -> bool {
        let targets = self.selection.targets();
        let before = self.selected_path();
        let position = self.selected_position();
        let changed = self.session.set_decision_many(&targets, decision) > 0;
        self.refresh_visible(position);
        // If the row left the filter, refresh_visible has already selected the row that moved
        // into its place. Advancing again would skip that row.
        if let [row] = targets[..]
            && self.visible.contains(&row)
            && let Some(pos) = position.filter(|pos| pos + 1 < self.visible.len())
        {
            self.move_selection_to(pos + 1);
        }
        self.notify_selection(before, cx);
        cx.notify();
        changed
    }

    /// Runs `edit` on the session with the rows an action applies to (the selection, or the
    /// cursor row if nothing is selected). `edit` returns how many files it changed; that count
    /// is returned. Redraws and keeps the selection valid afterwards.
    pub fn edit_selection(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Session, &[usize]) -> usize,
    ) -> usize {
        let targets = self.selection.targets();
        if targets.is_empty() {
            return 0;
        }
        let before = self.selected_path();
        let position = self.selected_position();
        let changed = edit(&mut self.session, &targets);
        if changed > 0 {
            self.refresh_visible(position);
            self.notify_selection(before, cx);
            cx.notify();
        }
        changed
    }

    /// What the selected files have in common, for the info panel.
    pub fn selection_summary(&self) -> SelectionSummary {
        self.session.summarize(&self.selection.targets())
    }

    /// Selects every visible file.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        let before = self.selected_path();
        self.selection.select_all(&self.visible);
        self.notify_selection(before, cx);
        cx.notify();
    }

    /// Handles a mouse click on the file at `position`: plain click selects it, Ctrl/Cmd-click
    /// toggles it, Shift-click selects the range from the anchor.
    fn click_position(&mut self, position: usize, modifiers: Modifiers, cx: &mut Context<Self>) {
        let Some(&row) = self.visible.get(position) else {
            return;
        };
        let before = self.selected_path();
        if modifiers.shift {
            self.selection.shift_click(row, &self.visible);
        } else if modifiers.secondary(cx) {
            self.selection.ctrl_click(row);
        } else {
            self.selection.click(row);
        }
        self.notify_selection(before, cx);
        cx.notify();
    }

    /// Moves the selection down one row, scrolling it into view.
    pub fn select_next(&mut self, cx: &mut Context<Self>) {
        let next = match self.selected_position() {
            Some(pos) if pos + 1 < self.visible.len() => pos + 1,
            Some(pos) => pos,
            None => 0,
        };
        self.select_position(next, cx);
    }

    /// Moves the selection up one row, scrolling it into view.
    pub fn select_previous(&mut self, cx: &mut Context<Self>) {
        let previous = self
            .selected_position()
            .map_or(0, |pos| pos.saturating_sub(1));
        self.select_position(previous, cx);
    }

    /// Moves the selection one row down. In the grid that is one grid row (`columns` files).
    pub fn select_down(&mut self, cx: &mut Context<Self>) {
        self.select_vertical(true, cx);
    }

    /// Moves the selection one row up. In the grid that is one grid row (`columns` files).
    pub fn select_up(&mut self, cx: &mut Context<Self>) {
        self.select_vertical(false, cx);
    }

    /// Extends the selection one row down (Shift+Down).
    pub fn extend_down(&mut self, cx: &mut Context<Self>) {
        let target = self.vertical_target(true);
        self.extend_to_position(target, cx);
    }

    /// Extends the selection one row up (Shift+Up).
    pub fn extend_up(&mut self, cx: &mut Context<Self>) {
        let target = self.vertical_target(false);
        self.extend_to_position(target, cx);
    }

    /// Extends the selection one file forward (Shift+Right).
    pub fn extend_next(&mut self, cx: &mut Context<Self>) {
        let target = self.selected_position().map(|pos| pos + 1);
        self.extend_to_position(target, cx);
    }

    /// Extends the selection one file back (Shift+Left).
    pub fn extend_previous(&mut self, cx: &mut Context<Self>) {
        let target = self.selected_position().map(|pos| pos.saturating_sub(1));
        self.extend_to_position(target, cx);
    }

    /// Selects the range from the anchor to the file at `target`, if there is one. With nothing
    /// focused yet it selects the first file.
    fn extend_to_position(&mut self, target: Option<usize>, cx: &mut Context<Self>) {
        let target = target
            .unwrap_or(0)
            .min(self.visible.len().saturating_sub(1));
        let Some(&row) = self.visible.get(target) else {
            return;
        };
        let before = self.selected_path();
        self.selection.shift_click(row, &self.visible);
        self.scroll_to_position(target);
        self.notify_selection(before, cx);
        cx.notify();
    }

    fn select_vertical(&mut self, down: bool, cx: &mut Context<Self>) {
        match self.vertical_target(down) {
            Some(target) => self.select_position(target, cx),
            None => self.select_position(0, cx),
        }
    }

    /// The position one list row (or one grid row) up or down from the focused file.
    /// `None` if no file is focused.
    fn vertical_target(&self, down: bool) -> Option<usize> {
        let position = self.selected_position()?;
        Some(match self.mode {
            ViewMode::List => {
                if down {
                    (position + 1).min(self.visible.len().saturating_sub(1))
                } else {
                    position.saturating_sub(1)
                }
            }
            ViewMode::Grid => grid::step_vertical(position, self.columns, self.visible.len(), down),
        })
    }

    /// Takes the queued decision changes out of the session, for saving.
    pub fn take_pending(&mut self) -> Vec<sortie_core::Change> {
        self.session.take_pending()
    }

    /// Puts changes back after a failed save.
    pub fn restore_pending(&mut self, changes: Vec<sortie_core::Change>) {
        self.session.restore_pending(changes);
    }

    /// The focused row (the selection's cursor), if any.
    pub fn selected(&self) -> Option<&Row> {
        self.selection
            .cursor()
            .and_then(|ix| self.session.rows().get(ix))
    }

    /// Position of the focused row within the visible rows.
    fn selected_position(&self) -> Option<usize> {
        let row = self.selection.cursor()?;
        self.visible.iter().position(|&visible| visible == row)
    }

    /// Recomputes the visible rows and drops selected rows that are now hidden. If nothing
    /// is left selected, selects the row at `prefer_position` (clamped), so the selection stays
    /// near where it was.
    fn refresh_visible(&mut self, prefer_position: Option<usize>) {
        self.visible = self.session.visible(&self.filter);
        self.selection.retain_visible(&self.visible);
        if self.selection.cursor().is_none() {
            let preferred = prefer_position.and_then(|pos| {
                self.visible
                    .get(pos.min(self.visible.len().saturating_sub(1)))
            });
            if let Some(&row) = preferred {
                self.selection.click(row);
            }
        }
    }

    fn select_position(&mut self, position: usize, cx: &mut Context<Self>) {
        let before = self.selected_path();
        self.move_selection_to(position);
        self.notify_selection(before, cx);
        cx.notify();
    }

    /// Selects the visible row at `position` and scrolls it into view. Emits nothing:
    /// the caller emits once, after all its changes.
    fn move_selection_to(&mut self, position: usize) {
        let Some(&row) = self.visible.get(position) else {
            return;
        };
        self.selection.click(row);
        self.scroll_to_position(position);
    }

    /// Scrolls the list that is on screen so the file at `position` is visible. In the grid
    /// the scrolled item is a whole row of tiles.
    fn scroll_to_position(&self, position: usize) {
        match self.mode {
            ViewMode::List => self
                .scroll
                .scroll_to_item(position, ScrollStrategy::Nearest),
            ViewMode::Grid => self.grid_scroll.scroll_to_item(
                grid::row_of(position, self.columns),
                ScrollStrategy::Nearest,
            ),
        }
    }

    /// Forgets all thumbnails after the session changed. Jobs still running are ignored
    /// when they finish, because their generation is old.
    fn reset_thumbnails(&mut self) {
        self.thumb_generation += 1;
        self.thumbs_in_flight.clear();
        self.thumbs_failed.clear();
        // `PreviewCache` cannot list its values, so the images are fetched by the keys we
        // remembered. Keys the cache has already evicted simply return `None`.
        for path in std::mem::take(&mut self.thumb_keys) {
            if let Some(image) = self.thumbs.get(&path) {
                // Cloning an `Arc` copies a pointer, not the pixels.
                self.to_drop.push(image.clone());
            }
        }
        self.thumbs = PreviewCache::new(THUMB_MEMORY_BUDGET);
    }

    /// Starts a background job for the thumbnail of `entry`, unless it is cached, running,
    /// known to fail, or the in-flight limit is reached (a later render asks again).
    fn request_thumbnail(&mut self, entry: &FileEntry, cx: &mut Context<Self>) {
        if self.thumbs.contains(&entry.path)
            || self.thumbs_in_flight.contains(&entry.path)
            || self.thumbs_failed.contains(&entry.path)
            || self.thumbs_in_flight.len() >= MAX_THUMBS_IN_FLIGHT
        {
            return;
        }
        if !thumbnail_supported(&entry.path) {
            self.thumbs_failed.insert(entry.path.clone());
            return;
        }
        self.thumbs_in_flight.insert(entry.path.clone());
        let generation = self.thumb_generation;
        // The job needs owned data: it outlives this call and runs on another thread.
        // Cloning one `FileEntry` and one small `PathBuf` per job is cheap.
        let entry = entry.clone();
        let disk = self.thumb_dir.clone().map(ThumbnailDiskCache::new);
        cx.spawn(async move |this, cx| {
            let job_entry = entry.clone();
            let result = cx
                .background_spawn(async move { make_thumbnail(&job_entry, disk.as_ref()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.finish_thumbnail(generation, entry.path, result, cx)
            });
        })
        .detach();
    }

    /// Stores a finished thumbnail, unless the session has changed since the job started.
    fn finish_thumbnail(
        &mut self,
        generation: u64,
        path: PathBuf,
        result: ThumbResult,
        cx: &mut Context<Self>,
    ) {
        if generation != self.thumb_generation {
            return;
        }
        self.thumbs_in_flight.remove(&path);
        match result {
            Ok((image, bytes)) => {
                self.thumb_keys.insert(path.clone());
                let removed = self.thumbs.insert(path, image, bytes);
                self.to_drop.extend(removed);
            }
            Err(()) => {
                self.thumbs_failed.insert(path);
            }
        }
        // Redraw: shows the tile, and lets the next render ask for more tiles.
        cx.notify();
    }

    /// Records the width available to the grid. A change can change the column count.
    fn record_grid_width(&mut self, width: f32, cx: &mut Context<Self>) {
        let columns = grid::columns(width - 2.0 * TILE_GAP, TILE_SIZE, TILE_GAP);
        if self.grid_width != Some(width) || self.columns != columns {
            self.grid_width = Some(width);
            self.columns = columns;
            cx.notify();
        }
    }

    /// The path of the selected file, if any.
    pub fn selected_path(&self) -> Option<PathBuf> {
        self.selected().map(|row| row.entry.path.clone())
    }

    /// Emits `SelectionChanged` if the selected file is no longer `before`.
    fn notify_selection(&self, before: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.selected_path() != before {
            cx.emit(SelectionChanged);
        }
    }

    /// The selected file, if any.
    pub fn selected_entry(&self) -> Option<FileEntry> {
        self.selected().map(|row| row.entry.clone())
    }

    /// The files up to `radius` steps before and after the selection, in display order.
    /// The viewer prefetches these.
    pub fn neighbour_entries(&self, radius: usize) -> Vec<FileEntry> {
        let Some(position) = self.selected_position() else {
            return Vec::new();
        };
        neighbours(position, self.visible.len(), radius)
            .into_iter()
            .filter_map(|pos| self.visible.get(pos))
            .filter_map(|&row| self.session.rows().get(row))
            .map(|row| row.entry.clone())
            .collect()
    }

    /// Builds the rows for the visible range only.
    fn rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let rows = self.session.rows();
        range
            .filter_map(|position| {
                let row_ix = *self.visible.get(position)?;
                let row = rows.get(row_ix)?;
                let state = self.select_state(row_ix);
                let badges = RowBadges::of(row);
                let item = div()
                    .id(position)
                    .flex()
                    .flex_row()
                    .w_full()
                    .items_center()
                    .h(px(ROW_HEIGHT))
                    .px_2()
                    .text_sm()
                    .cursor_pointer()
                    .when(state.selected, |item| item.bg(rgb(0x2d4f7c)))
                    .when(state.cursor, |item| item.bg(rgb(0x3a6199)))
                    .hover(|item| item.bg(rgb(0x2a2a2a)))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _window, cx| {
                        this.click_position(position, event.modifiers(), cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(row.entry.name_lossy().into_owned()),
                    )
                    .child(div().w(px(90.)).child(format_size(row.entry.size)))
                    .child(div().w(px(70.)).child(row.entry.kind.label()))
                    .child(
                        div()
                            .w(px(DECISION_WIDTH))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(50.))
                                    .text_color(rgb(badges.decision_color()))
                                    .child(badges.decision_label()),
                            )
                            .child(badges.rating_text())
                            .child(label_dot(badges.label))
                            .child(badges.tags_text()),
                    )
                    .child(
                        div()
                            .w(px(MODIFIED_WIDTH))
                            .child(format_timestamp(row.entry.modified)),
                    );
                Some(item)
            })
            .collect()
    }

    /// Builds the grid rows in `range`. Each row holds up to `columns` tiles. Tiles on screen
    /// ask for their thumbnail here.
    fn grid_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<Div> {
        let columns = self.columns;
        range
            .map(|grid_row| {
                let mut row = div()
                    .flex()
                    .flex_row()
                    .gap(px(TILE_GAP))
                    .px(px(TILE_GAP))
                    .pt(px(TILE_GAP))
                    .h(px(TILE_SIZE + TILE_GAP));
                for position in grid::row_items(grid_row, columns, self.visible.len()) {
                    let Some(index) = self.visible.get(position).copied() else {
                        continue;
                    };
                    let Some(entry_row) = self.session.rows().get(index) else {
                        continue;
                    };
                    let entry = entry_row.entry.clone();
                    let badges = RowBadges::of(entry_row);
                    let state = self.select_state(index);
                    self.request_thumbnail(&entry, cx);
                    let image = self.thumbs.get(&entry.path).cloned();
                    row = row.child(self.tile(position, &entry, badges, image, state, cx));
                }
                row
            })
            .collect()
    }

    /// How the row at index `row` is highlighted.
    fn select_state(&self, row: usize) -> SelectState {
        SelectState {
            selected: self.selection.is_selected(row),
            cursor: self.selection.cursor() == Some(row),
        }
    }

    /// One tile: the thumbnail (or a placeholder with the file name), a decision badge, and
    /// badges for rating, colour label and tag count.
    fn tile(
        &self,
        position: usize,
        entry: &FileEntry,
        badges: RowBadges,
        image: Option<Arc<RenderImage>>,
        state: SelectState,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let body = match image {
            Some(image) => img(image)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_1()
                .text_xs()
                .text_color(rgb(0x777777))
                .overflow_hidden()
                .child(if self.thumbs_failed.contains(&entry.path) {
                    entry.extension_lossy().to_uppercase()
                } else {
                    String::new()
                })
                .into_any_element(),
        };
        div()
            .id(position)
            .relative()
            .w(px(TILE_SIZE))
            .h(px(TILE_SIZE))
            .flex_none()
            .overflow_hidden()
            .bg(rgb(0x161616))
            .border_2()
            .border_color(rgb(match (state.cursor, state.selected) {
                (true, _) => 0x9cc8ff,
                (false, true) => 0x4a86d0,
                (false, false) => 0x2a2a2a,
            }))
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, _window, cx| {
                this.click_position(position, event.modifiers(), cx);
            }))
            .child(body)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .px_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .text_xs()
                    .bg(rgb(0x000000))
                    .child(label_dot(badges.label))
                    .child(badges.rating_text()),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .px_1()
                    .text_xs()
                    .bg(rgb(0x000000))
                    .child(badges.tags_text()),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .right_0()
                    .px_1()
                    .text_xs()
                    .bg(rgb(0x000000))
                    .text_color(rgb(badges.decision_color()))
                    .child(badges.decision_label()),
            )
    }

    /// One header cell. Clicking it sorts by that column.
    fn header_cell(
        &self,
        label: &'static str,
        key: SortKey,
        width: Option<f32>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let arrow = match (self.key == key, self.order) {
            (false, _) => "",
            (true, SortOrder::Ascending) => " ▲",
            (true, SortOrder::Descending) => " ▼",
        };
        let cell = div()
            .id(label)
            .flex()
            .items_center()
            .h_full()
            .cursor_pointer()
            .hover(|cell| cell.text_color(rgb(0xffffff)))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.sort_by(key, cx);
            }))
            .child(format!("{label}{arrow}"));
        match width {
            Some(w) => cell.w(px(w)),
            None => cell.flex_1(),
        }
    }
}

impl EventEmitter<SelectionChanged> for FileListView {}

/// How a row is highlighted: part of the selection, and/or the focused file.
#[derive(Debug, Clone, Copy)]
struct SelectState {
    selected: bool,
    cursor: bool,
}

/// What a list row or grid tile shows besides the file name. A small `Copy` snapshot, so the
/// tile code does not have to hold on to the row (and its tag names).
#[derive(Debug, Clone, Copy)]
struct RowBadges {
    decision: Decision,
    rating: Rating,
    label: Label,
    tag_count: usize,
}

impl RowBadges {
    fn of(row: &Row) -> Self {
        Self {
            decision: row.decision,
            rating: row.rating,
            label: row.label,
            tag_count: row.tags.len(),
        }
    }

    fn decision_label(self) -> &'static str {
        match self.decision {
            Decision::Keep => "Keep",
            Decision::Reject => "Reject",
            Decision::Undecided => "—",
        }
    }

    fn decision_color(self) -> u32 {
        match self.decision {
            Decision::Keep => 0x58b368,
            Decision::Reject => 0xd96c6c,
            Decision::Undecided => 0x777777,
        }
    }

    /// Filled stars, or nothing for an unrated file.
    fn rating_text(self) -> Div {
        div()
            .text_color(rgb(0xe0b030))
            .child("★".repeat(usize::from(self.rating.stars())))
    }

    /// "#3" for a file with three tags, or nothing.
    fn tags_text(self) -> Div {
        let text = if self.tag_count == 0 {
            String::new()
        } else {
            format!("#{}", self.tag_count)
        };
        div().text_color(rgb(0x9aa7b8)).child(text)
    }
}

/// The colour of a label as `0xRRGGBB`.
fn label_color(label: Label) -> Option<u32> {
    match label {
        Label::None => None,
        Label::Red => Some(0xd9534f),
        Label::Yellow => Some(0xe0b030),
        Label::Green => Some(0x58b368),
        Label::Blue => Some(0x4a86d0),
        Label::Purple => Some(0x9b6bd0),
    }
}

/// A small coloured square for a label, or an empty spacer of the same size for no label.
pub fn label_dot(label: Label) -> Div {
    let dot = div().size(px(10.)).flex_none();
    match label_color(label) {
        Some(color) => dot.bg(rgb(color)),
        None => dot,
    }
}

impl Render for FileListView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Free the GPU copies of thumbnails the cache has let go of. A failure means the
        // image was already gone, which is fine.
        for image in self.to_drop.drain(..) {
            let _ = window.drop_image(image);
        }

        let toggle = div()
            .id("toggle-view-mode")
            .px_2()
            .cursor_pointer()
            .text_color(rgb(0xbbbbbb))
            .hover(|b| b.text_color(rgb(0xffffff)))
            .on_click(cx.listener(|this, _event, _window, cx| this.toggle_view_mode(cx)))
            .child(match self.mode {
                ViewMode::List => "Grid",
                ViewMode::Grid => "List",
            });

        let header = div()
            .flex()
            .flex_row()
            .w_full()
            .h(px(ROW_HEIGHT))
            .px_2()
            .items_center()
            .text_sm()
            .text_color(rgb(0x999999))
            .border_b_1()
            .border_color(rgb(0x333333));
        let header = match self.mode {
            ViewMode::List => header
                .child(self.header_cell("Name", SortKey::Name, None, cx))
                .child(self.header_cell("Size", SortKey::Size, Some(90.), cx))
                .child(self.header_cell("Type", SortKey::Type, Some(70.), cx))
                .child(div().w(px(DECISION_WIDTH)).child("Decision"))
                .child(self.header_cell(
                    "Modified (UTC)",
                    SortKey::Modified,
                    Some(MODIFIED_WIDTH),
                    cx,
                )),
            ViewMode::Grid => header
                .child(self.header_cell("Name", SortKey::Name, None, cx))
                .child(self.header_cell("Modified", SortKey::Modified, Some(90.), cx))
                .child(self.header_cell("Size", SortKey::Size, Some(60.), cx)),
        }
        .child(toggle);

        let body = match self.mode {
            ViewMode::List => {
                let rows = cx.processor(|this: &mut Self, range, _window, cx| this.rows(range, cx));
                uniform_list("file-rows", self.visible.len(), rows)
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .into_any_element()
            }
            ViewMode::Grid => {
                let entity = cx.entity();
                // An invisible canvas that reports the grid's width each time it is painted.
                let measure = canvas(
                    move |bounds, _window, cx| {
                        let width: f32 = bounds.size.width.into();
                        entity.update(cx, |list, cx| list.record_grid_width(width, cx));
                    },
                    |_bounds, _state, _window, _cx| {},
                )
                .absolute()
                .size_full();
                let row_count = grid::row_count(self.visible.len(), self.columns);
                let rows =
                    cx.processor(|this: &mut Self, range, _window, cx| this.grid_rows(range, cx));
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(measure)
                    .child(
                        uniform_list("thumb-rows", row_count, rows)
                            .track_scroll(&self.grid_scroll)
                            .size_full(),
                    )
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(body)
    }
}

/// Makes the thumbnail of `entry` (from the disk cache when possible) and converts it for
/// GPUI. Runs on a background thread. Returns the image and its size in bytes.
fn make_thumbnail(entry: &FileEntry, disk: Option<&ThumbnailDiskCache>) -> ThumbResult {
    let thumb = match disk {
        Some(cache) => thumbnail::load(entry, DEFAULT_MAX_SIDE, cache),
        None => thumbnail::generate(&entry.path, DEFAULT_MAX_SIDE),
    }
    .map_err(|error| eprintln!("thumbnail failed: {error}"))?;
    let bytes = thumb.rgba.len();
    let mut rgba = thumb.rgba;
    // GPUI draws BGRA, so the red and blue channels of every pixel are swapped.
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(thumb.width, thumb.height, rgba).ok_or(())?;
    Ok((Arc::new(RenderImage::new([Frame::new(buffer)])), bytes))
}
