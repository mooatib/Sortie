use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::controls::{ARROW_GLYPH_SIZE, UNAVAILABLE_OPACITY, hint, quiet_button};
use crate::i18n::{Language, Text};
use crate::job_counter::JobCounter;
use crate::theme::Palette;
use gpui::{
    ClickEvent, Context, Div, EventEmitter, Hsla, ObjectFit, RenderImage, ScrollEvent,
    ScrollStrategy, Stateful, StyledImage, UniformListScrollHandle, Window, canvas, div, img,
    prelude::*, px, uniform_list,
};
use image::Frame;
use sortie_core::format::{format_size, format_timestamp};
use sortie_core::preview::{PreviewCache, neighbours};
use sortie_core::thumbnail::generate::is_supported as thumbnail_supported;
use sortie_core::thumbnail::{
    self, DEFAULT_MAX_SIDE, ThumbFailures, ThumbStamp, ThumbnailDiskCache, ThumbnailError, grid,
};
use sortie_core::{
    Decision, FileEntry, Filter, Label, Rating, Row, Selection, SelectionSummary, Session, SortKey,
    SortOrder, sorted_order,
};

const ROW_HEIGHT: f32 = 24.0;

const DECISION_WIDTH: f32 = 190.0;

const MODIFIED_WIDTH: f32 = 170.0;
const SIZE_WIDTH: f32 = 90.0;
const TYPE_WIDTH: f32 = 70.0;

const TILE_SIZES: [f32; 4] = [112.0, 160.0, 208.0, 256.0];

const DEFAULT_TILE_STEP: usize = 1;

const TILE_NAME_HEIGHT: f32 = 22.0;

pub const FILMSTRIP_HEIGHT: f32 = 100.0;

const FILM_TILE_WIDTH: f32 = 96.0;

const FILM_TILE_HEIGHT: f32 = 78.0;

const FILM_MARK_HEIGHT: f32 = 4.0;

const FILM_SIDE_WIDTH: f32 = 32.0;

const TILE_BORDER: f32 = 2.0;

const FILM_PICTURE_HEIGHT: f32 = FILM_TILE_HEIGHT - FILM_MARK_HEIGHT - 2.0 * TILE_BORDER;

const REJECTED_OPACITY: f32 = 0.4;

const NAME_MIN_WIDTH: f32 = 160.0;

const TILE_GAP: f32 = 8.0;

const THUMB_MEMORY_BUDGET: usize = 128 * 1024 * 1024;

const MAX_THUMBS_IN_FLIGHT: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Photo,
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StripPlace {
    AroundCursor,
    Held(usize),
    Browsed(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ListColumns {
    pub size: bool,
    pub kind: bool,
    pub modified: bool,
}

impl ListColumns {
    pub(crate) fn for_width(width: Option<f32>) -> Self {
        let Some(width) = width else {
            return Self {
                size: true,
                kind: true,
                modified: true,
            };
        };
        let spare = width - NAME_MIN_WIDTH - DECISION_WIDTH - 2.0 * TILE_GAP;
        let modified = spare >= MODIFIED_WIDTH;
        let size = spare >= MODIFIED_WIDTH + SIZE_WIDTH;
        let kind = spare >= MODIFIED_WIDTH + SIZE_WIDTH + TYPE_WIDTH;
        Self {
            size,
            kind,
            modified,
        }
    }
}

const DISK_CACHE_BUDGET: u64 = 500 * 1024 * 1024;

type ThumbResult = Result<(Arc<RenderImage>, usize), ThumbnailError>;

pub struct SelectionChanged;

pub struct FileListView {
    session: Session,
    filter: Filter,
    visible: Vec<usize>,
    selection: Selection,
    key: SortKey,
    order: SortOrder,
    sort_generation: u64,
    pub(crate) scroll: UniformListScrollHandle,
    mode: ViewMode,
    pub(crate) grid_scroll: UniformListScrollHandle,
    pub(crate) columns: usize,
    grid_width: Option<f32>,
    width: Option<f32>,
    strip_place: StripPlace,
    strip_scroll: f32,
    tile_step: usize,
    thumb_dir: Option<PathBuf>,
    cache_pruned: bool,
    thumbs: PreviewCache<Arc<RenderImage>>,
    thumb_keys: HashMap<PathBuf, ThumbStamp>,
    thumbs_in_flight: HashSet<PathBuf>,
    thumb_jobs: JobCounter,
    thumbs_failed: ThumbFailures,
    thumb_generation: u64,
    to_drop: Vec<Arc<RenderImage>>,
}

impl FileListView {
    pub fn new(thumb_dir: Option<PathBuf>) -> Self {
        Self {
            session: Session::new(PathBuf::new(), Vec::new()),
            filter: Filter::default(),
            visible: Vec::new(),
            selection: Selection::new(),
            key: SortKey::Name,
            order: SortOrder::Ascending,
            sort_generation: 0,
            scroll: UniformListScrollHandle::new(),
            mode: ViewMode::Photo,
            grid_scroll: UniformListScrollHandle::new(),
            columns: 4,
            grid_width: None,
            width: None,
            strip_place: StripPlace::AroundCursor,
            strip_scroll: 0.0,
            tile_step: DEFAULT_TILE_STEP,
            thumb_dir,
            cache_pruned: false,
            thumbs: PreviewCache::new(THUMB_MEMORY_BUDGET),
            thumb_keys: HashMap::new(),
            thumbs_in_flight: HashSet::new(),
            thumb_jobs: JobCounter::new(MAX_THUMBS_IN_FLIGHT),
            thumbs_failed: ThumbFailures::new(),
            thumb_generation: 0,
            to_drop: Vec::new(),
        }
    }

    pub fn view_mode(&self) -> ViewMode {
        self.mode
    }

    pub fn toggle_view_mode(&mut self, cx: &mut Context<Self>) {
        let next = match self.mode {
            ViewMode::Grid => ViewMode::Photo,
            ViewMode::Photo | ViewMode::List => ViewMode::Grid,
        };
        self.set_view_mode(next, cx);
    }

    pub fn set_view_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        self.mode = mode;
        if let Some(position) = self.selected_position() {
            self.scroll_to_position(position);
        }
        cx.notify();
    }

    pub fn sort_state(&self) -> (SortKey, SortOrder) {
        (self.key, self.order)
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn position(&self) -> Option<usize> {
        self.selected_position()
    }

    fn tile_size(&self) -> f32 {
        TILE_SIZES
            .get(self.tile_step)
            .copied()
            .unwrap_or(TILE_SIZES[DEFAULT_TILE_STEP])
    }

    pub fn enlarge_tiles(&mut self, cx: &mut Context<Self>) {
        self.set_tile_step((self.tile_step + 1).min(TILE_SIZES.len() - 1), cx);
    }

    pub fn shrink_tiles(&mut self, cx: &mut Context<Self>) {
        self.set_tile_step(self.tile_step.saturating_sub(1), cx);
    }

    fn set_tile_step(&mut self, step: usize, cx: &mut Context<Self>) {
        self.tile_step = step;
        if let Some(width) = self.grid_width {
            self.record_grid_width(width, cx);
        }
        cx.notify();
    }

    pub fn visible_count(&self) -> usize {
        self.visible.len()
    }

    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    pub fn set_session(&mut self, mut session: Session, cx: &mut Context<Self>) {
        session.inherit_history(&mut self.session);
        self.prune_disk_cache(cx);
        self.sort_generation += 1;
        let before = self.selected_path();
        self.session = session;
        self.selection.clear();
        self.reset_thumbnails();
        self.refresh_visible(Some(0));
        self.place_strip(StripPlace::AroundCursor);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.grid_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.notify_selection(before, cx);
        cx.notify();
    }

    fn prune_disk_cache(&mut self, cx: &mut Context<Self>) {
        if self.cache_pruned {
            return;
        }
        self.cache_pruned = true;
        let Some(dir) = self.thumb_dir.clone() else {
            return;
        };
        cx.background_spawn(async move {
            let _ = ThumbnailDiskCache::new(dir).prune(DISK_CACHE_BUDGET);
        })
        .detach();
    }

    pub fn sort_by(&mut self, key: SortKey, cx: &mut Context<Self>) {
        self.order = if key == self.key {
            self.order.flipped()
        } else {
            SortOrder::Ascending
        };
        self.key = key;
        self.resort(cx);
    }

    pub fn resort(&mut self, cx: &mut Context<Self>) {
        self.sort_generation += 1;
        let generation = self.sort_generation;
        let (key, order) = (self.key, self.order);
        let entries: Vec<FileEntry> = self
            .session
            .rows()
            .iter()
            .map(|row| row.entry.clone())
            .collect();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let permutation = cx
                .background_spawn(async move { sorted_order(&entries, key, order) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.apply_sorted(generation, &permutation, cx)
            });
        })
        .detach();
    }

    fn apply_sorted(&mut self, generation: u64, permutation: &[usize], cx: &mut Context<Self>) {
        if generation != self.sort_generation {
            return;
        }
        let before = self.selected_path();
        let wanted: HashMap<PathBuf, usize> = self
            .selection
            .rows()
            .into_iter()
            .chain(self.selection.anchor())
            .chain(self.selection.cursor())
            .filter_map(|ix| Some((self.session.rows().get(ix)?.entry.path.clone(), ix)))
            .collect();
        if !self.session.apply_order(permutation) {
            return;
        }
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
        self.place_strip(StripPlace::AroundCursor);
        self.notify_selection(before, cx);
        cx.notify();
    }

    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        let before = self.selected_path();
        let position = self.selected_position().unwrap_or(0);
        self.filter = filter;
        self.refresh_visible(Some(position));
        if let Some(position) = self.selected_position() {
            self.scroll_to_position(position);
        }
        self.notify_selection(before, cx);
        cx.notify();
    }

    pub fn mark_selected(&mut self, decision: Decision, cx: &mut Context<Self>) -> bool {
        self.edit_and_advance(cx, |session, rows| {
            session.set_decision_many(rows, decision)
        })
    }

    pub fn rate_selected(&mut self, rating: Rating, cx: &mut Context<Self>) -> bool {
        if rating == Rating::default() {
            return self.edit_selection(cx, |session, rows| session.set_rating_many(rows, rating))
                > 0;
        }
        self.edit_and_advance(cx, |session, rows| session.rate_many(rows, rating))
    }

    fn edit_and_advance(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Session, &[usize]) -> usize,
    ) -> bool {
        let targets = self.selection.targets();
        let before = self.selected_path();
        let position = self.selected_position();
        let changed = edit(&mut self.session, &targets) > 0;
        self.refresh_visible(position);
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

    pub fn undo_edit(&mut self, cx: &mut Context<Self>) -> bool {
        let before = self.selected_path();
        let position = self.selected_position();
        let restored = self.session.undo_last_edit();
        if restored.is_empty() {
            return false;
        }
        self.refresh_visible(position);
        self.select_restored(&restored);
        self.notify_selection(before, cx);
        cx.notify();
        true
    }

    fn select_restored(&mut self, restored: &[usize]) {
        let shown: Vec<usize> = self
            .visible
            .iter()
            .copied()
            .filter(|row| restored.binary_search(row).is_ok())
            .collect();
        if shown.is_empty() {
            return;
        }
        self.selection.clear();
        self.selection.select_all(&shown);
        if let Some(position) = self.selected_position() {
            self.scroll_to_position(position);
        }
    }

    pub fn selection_summary(&self) -> SelectionSummary {
        self.session.summarize(&self.selection.targets())
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        let before = self.selected_path();
        self.selection.select_all(&self.visible);
        self.notify_selection(before, cx);
        cx.notify();
    }

    fn click_position(&mut self, position: usize, event: &ClickEvent, cx: &mut Context<Self>) {
        let modifiers = event.modifiers();
        let click_count = event.click_count();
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
        if click_count > 1 && !modifiers.modified() {
            self.mode = ViewMode::Photo;
        }
        self.notify_selection(before, cx);
        cx.notify();
    }

    pub fn select_next(&mut self, cx: &mut Context<Self>) {
        let next = match self.selected_position() {
            Some(pos) if pos + 1 < self.visible.len() => pos + 1,
            Some(pos) => pos,
            None => 0,
        };
        self.select_position(next, cx);
    }

    pub fn select_previous(&mut self, cx: &mut Context<Self>) {
        let previous = self
            .selected_position()
            .map_or(0, |pos| pos.saturating_sub(1));
        self.select_position(previous, cx);
    }

    pub fn select_down(&mut self, cx: &mut Context<Self>) {
        self.select_vertical(true, cx);
    }

    pub fn select_up(&mut self, cx: &mut Context<Self>) {
        self.select_vertical(false, cx);
    }

    pub fn extend_down(&mut self, cx: &mut Context<Self>) {
        let target = self.vertical_target(true);
        self.extend_to_position(target, cx);
    }

    pub fn extend_up(&mut self, cx: &mut Context<Self>) {
        let target = self.vertical_target(false);
        self.extend_to_position(target, cx);
    }

    pub fn extend_next(&mut self, cx: &mut Context<Self>) {
        let target = self.selected_position().map(|pos| pos + 1);
        self.extend_to_position(target, cx);
    }

    pub fn extend_previous(&mut self, cx: &mut Context<Self>) {
        let target = self.selected_position().map(|pos| pos.saturating_sub(1));
        self.extend_to_position(target, cx);
    }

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

    fn vertical_target(&self, down: bool) -> Option<usize> {
        let position = self.selected_position()?;
        Some(match self.mode {
            ViewMode::Photo | ViewMode::List => {
                if down {
                    (position + 1).min(self.visible.len().saturating_sub(1))
                } else {
                    position.saturating_sub(1)
                }
            }
            ViewMode::Grid => grid::step_vertical(position, self.columns, self.visible.len(), down),
        })
    }

    pub fn take_pending(&mut self) -> Vec<sortie_core::Change> {
        self.session.take_pending()
    }

    pub fn restore_pending(&mut self, changes: Vec<sortie_core::Change>) {
        self.session.restore_pending(changes);
    }

    pub fn selected(&self) -> Option<&Row> {
        self.selection
            .cursor()
            .and_then(|ix| self.session.rows().get(ix))
    }

    fn selected_position(&self) -> Option<usize> {
        let row = self.selection.cursor()?;
        self.visible.iter().position(|&visible| visible == row)
    }

    fn refresh_visible(&mut self, prefer_position: Option<usize>) {
        let cursor = self.selection.cursor();
        let visible = self.session.visible(&self.filter);
        let same_files = visible == self.visible;
        self.visible = visible;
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
        let browsing = matches!(self.strip_place, StripPlace::Browsed(_));
        if !(browsing && same_files && self.selection.cursor() == cursor) {
            self.place_strip(StripPlace::AroundCursor);
        }
    }

    fn place_strip(&mut self, place: StripPlace) {
        self.strip_place = place;
        self.strip_scroll = 0.0;
    }

    fn select_position(&mut self, position: usize, cx: &mut Context<Self>) {
        let before = self.selected_path();
        self.move_selection_to(position);
        self.notify_selection(before, cx);
        cx.notify();
    }

    fn move_selection_to(&mut self, position: usize) {
        let Some(&row) = self.visible.get(position) else {
            return;
        };
        self.selection.click(row);
        self.scroll_to_position(position);
    }

    fn scroll_to_position(&mut self, position: usize) {
        self.place_strip(StripPlace::AroundCursor);
        match self.mode {
            ViewMode::Photo => {}
            ViewMode::List => self
                .scroll
                .scroll_to_item(position, ScrollStrategy::Nearest),
            ViewMode::Grid => self.grid_scroll.scroll_to_item(
                grid::row_of(position, self.columns),
                ScrollStrategy::Nearest,
            ),
        }
    }

    fn reset_thumbnails(&mut self) {
        self.thumb_generation += 1;
        self.thumbs_in_flight.clear();
        self.thumbs_failed.clear();
        self.thumb_keys.clear();
        let drained = self.thumbs.drain();
        self.to_drop.extend(drained);
    }

    fn request_thumbnail(&mut self, entry: &FileEntry, cx: &mut Context<Self>) {
        let current = self.thumb_keys.get(&entry.path) == Some(&ThumbStamp::of(entry));
        if (current && self.thumbs.contains(&entry.path))
            || self.thumbs_in_flight.contains(&entry.path)
            || self.thumbs_failed.is_blocked(&entry.path, Instant::now())
            || !self.thumb_jobs.has_capacity()
        {
            return;
        }
        if !thumbnail_supported(&entry.path) {
            self.thumbs_failed.mark_permanent(&entry.path);
            return;
        }
        self.thumbs_in_flight.insert(entry.path.clone());
        self.thumb_jobs.start();
        let generation = self.thumb_generation;
        let entry = entry.clone();
        let disk = self.thumb_dir.clone().map(ThumbnailDiskCache::new);
        cx.spawn(async move |this, cx| {
            let job_entry = entry.clone();
            let result = cx
                .background_spawn(async move { make_thumbnail(&job_entry, disk.as_ref()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.finish_thumbnail(generation, ThumbStamp::of(&entry), entry.path, result, cx)
            });
        })
        .detach();
    }

    fn finish_thumbnail(
        &mut self,
        generation: u64,
        stamp: ThumbStamp,
        path: PathBuf,
        result: ThumbResult,
        cx: &mut Context<Self>,
    ) {
        self.thumb_jobs.finish();
        if generation != self.thumb_generation {
            cx.notify();
            return;
        }
        self.thumbs_in_flight.remove(&path);
        match result {
            Ok((image, bytes)) => {
                self.thumb_keys.insert(path.clone(), stamp);
                let removed = self.thumbs.insert(path, image, bytes);
                self.to_drop.extend(removed);
            }
            Err(error) => {
                eprintln!("thumbnail failed: {error}");
                let delay = self.thumbs_failed.record(&path, &error, Instant::now());
                if let Some(delay) = delay {
                    self.schedule_retry(generation, delay, cx);
                }
            }
        }
        cx.notify();
    }

    fn schedule_retry(&mut self, generation: u64, delay: Duration, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if generation == this.thumb_generation {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn record_grid_width(&mut self, width: f32, cx: &mut Context<Self>) {
        let columns = grid::columns(width - 2.0 * TILE_GAP, self.tile_size(), TILE_GAP);
        if self.grid_width != Some(width) || self.columns != columns {
            let columns_changed = self.columns != columns;
            self.grid_width = Some(width);
            self.columns = columns;
            if columns_changed
                && self.mode == ViewMode::Grid
                && let Some(position) = self.selected_position()
            {
                self.scroll_to_position(position);
            }
            cx.notify();
        }
    }

    fn record_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.width != Some(width) {
            self.width = Some(width);
            cx.notify();
        }
    }

    pub fn selected_path(&self) -> Option<PathBuf> {
        self.selected().map(|row| row.entry.path.clone())
    }

    fn notify_selection(&self, before: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.selected_path() != before {
            cx.emit(SelectionChanged);
        }
    }

    pub fn selected_entry(&self) -> Option<FileEntry> {
        self.selected().map(|row| row.entry.clone())
    }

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

    fn rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        let rows = self.session.rows();
        let columns = ListColumns::for_width(self.width);
        range
            .filter_map(|position| {
                let row_ix = *self.visible.get(position)?;
                let row = rows.get(row_ix)?;
                let state = self.select_state(row_ix);
                let badges = RowBadges::of(row);
                let item = div()
                    .id(position)
                    .debug_selector(|| format!("row-{}", row.entry.name_lossy()))
                    .flex()
                    .flex_row()
                    .w_full()
                    .items_center()
                    .h(px(ROW_HEIGHT))
                    .px_2()
                    .text_sm()
                    .cursor_pointer()
                    .when(state.selected, |item| item.bg(palette.selection))
                    .when(state.cursor, |item| item.bg(palette.cursor))
                    .when(!state.selected && !state.cursor, |item| {
                        item.hover(|item| item.bg(palette.row_hover))
                    })
                    .on_click(cx.listener(move |this, event: &ClickEvent, _window, cx| {
                        this.click_position(position, event, cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(NAME_MIN_WIDTH))
                            .truncate()
                            .child(row.entry.name_lossy().into_owned()),
                    )
                    .when(columns.size, |item| {
                        item.child(cell(SIZE_WIDTH).child(format_size(row.entry.size)))
                    })
                    .when(columns.kind, |item| {
                        item.child(
                            cell(TYPE_WIDTH)
                                .child(crate::i18n::kind_name(row.entry.kind, language)),
                        )
                    })
                    .child(
                        cell(DECISION_WIDTH)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(50.))
                                    .text_color(badges.decision_color(palette))
                                    .child(badges.decision_label(language)),
                            )
                            .child(badges.rating_text(palette))
                            .child(label_dot(badges.label, palette))
                            .child(badges.tags_text(palette)),
                    )
                    .when(columns.modified, |item| {
                        item.child(cell(MODIFIED_WIDTH).child(format_timestamp(row.entry.modified)))
                    });
                Some(item)
            })
            .collect()
    }

    fn grid_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<Div> {
        let columns = self.columns;
        let row_height = self.tile_size() + TILE_NAME_HEIGHT + TILE_GAP;
        range
            .map(|grid_row| {
                let mut row = div()
                    .flex()
                    .flex_row()
                    .gap(px(TILE_GAP))
                    .px(px(TILE_GAP))
                    .pt(px(TILE_GAP))
                    .h(px(row_height));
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

    fn select_state(&self, row: usize) -> SelectState {
        SelectState {
            selected: self.selection.is_selected(row),
            cursor: self.selection.cursor() == Some(row),
        }
    }

    fn tile(
        &self,
        position: usize,
        entry: &FileEntry,
        badges: RowBadges,
        image: Option<Arc<RenderImage>>,
        state: SelectState,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        let size = self.tile_size();
        let has_top = badges.label != Label::None || badges.rating.stars() > 0;
        let picture = div()
            .relative()
            .w_full()
            .h(px(size))
            .overflow_hidden()
            .bg(palette.well_bg)
            .border_2()
            .border_color(tile_border(state, palette))
            .child(self.tile_body(entry, badges, image, palette))
            .when(has_top, |tile| {
                tile.child(
                    badge(palette)
                        .top_0()
                        .left_0()
                        .when(badges.label != Label::None, |b| {
                            b.child(label_dot(badges.label, palette))
                        })
                        .child(badges.rating_text(palette)),
                )
            })
            .when(badges.tag_count > 0, |tile| {
                tile.child(
                    badge(palette)
                        .bottom_0()
                        .left_0()
                        .child(badges.tags_text(palette)),
                )
            })
            .when(badges.decision != Decision::Undecided, |tile| {
                tile.child(
                    badge(palette)
                        .bottom_0()
                        .right_0()
                        .text_color(badges.decision_color(palette))
                        .child(badges.decision_label(language)),
                )
            });
        div()
            .id(position)
            .debug_selector(|| format!("tile-{}", entry.name_lossy()))
            .w(px(size))
            .flex_none()
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, _window, cx| {
                this.click_position(position, event, cx);
            }))
            .child(picture)
            .child(
                div()
                    .h(px(TILE_NAME_HEIGHT))
                    .text_xs()
                    .text_color(palette.text_muted)
                    .truncate()
                    .child(entry.name_lossy().into_owned()),
            )
    }

    fn tile_body(
        &self,
        entry: &FileEntry,
        badges: RowBadges,
        image: Option<Arc<RenderImage>>,
        palette: Palette,
    ) -> Div {
        let body = div()
            .size_full()
            .when(badges.decision == Decision::Reject, |body| {
                body.opacity(REJECTED_OPACITY)
            });
        match image {
            Some(image) => body.child(img(image).size_full().object_fit(ObjectFit::Contain)),
            None => body
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(palette.text_muted)
                .when(self.thumbs_failed.has_failed(&entry.path), |body| {
                    body.child(entry.extension_lossy().to_uppercase())
                }),
        }
    }

    fn strip_shown(&self) -> Option<(Range<usize>, usize)> {
        let width = self.width?;
        let cursor = self.selected_position()?;
        let items = self.visible.len();
        let fit = grid::strip_fit(
            width - 2.0 * TILE_GAP,
            FILM_TILE_WIDTH,
            TILE_GAP,
            FILM_SIDE_WIDTH,
            items,
        );
        let shown = match self.strip_place {
            StripPlace::AroundCursor => grid::strip_range(cursor, fit, items),
            StripPlace::Held(start) => grid::held_strip_range(start, cursor, fit, items),
            StripPlace::Browsed(start) => grid::strip_from(start, fit, items),
        };
        Some((shown, fit))
    }

    fn scroll_strip(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let Some((shown, fit)) = self.strip_shown() else {
            return;
        };
        let tile_step = FILM_TILE_WIDTH + TILE_GAP;
        let delta = event.delta.pixel_delta(px(tile_step));
        let (across, down): (f32, f32) = (delta.x.into(), delta.y.into());
        let moved = if across.abs() > down.abs() {
            across
        } else {
            down
        };
        let items = self.visible.len();
        let at_end = |start: usize| {
            if moved < 0.0 {
                start + fit >= items
            } else {
                start == 0
            }
        };
        if at_end(shown.start) {
            self.strip_scroll = 0.0;
            return;
        }
        let scrolled = self.strip_scroll - moved / tile_step;
        let steps = scrolled.trunc();
        if steps == 0.0 {
            self.strip_scroll = scrolled;
            return;
        }
        let start = grid::step_strip(shown.start, steps as isize, fit, items);
        self.browse_strip(start, cx);
        if !at_end(start) {
            self.strip_scroll = scrolled - steps;
        }
    }

    fn filmstrip(&mut self, cx: &mut Context<Self>) -> Div {
        let strip = div()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_row()
            .items_center()
            .px(px(TILE_GAP))
            .gap(px(TILE_GAP))
            .on_scroll(cx.listener(Self::scroll_strip));
        let Some((shown, fit)) = self.strip_shown() else {
            return strip;
        };
        let items = self.visible.len();
        let strip_start = shown.start;
        let overflows = shown.len() < items;
        let earlier = (shown.start > 0).then(|| shown.start.saturating_sub(fit));
        let later = (shown.end < items).then_some(shown.end);
        let tiles: Vec<Stateful<Div>> = shown
            .filter_map(|position| self.film_tile(position, strip_start, cx))
            .collect();
        let tiles = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_row()
            .justify_center()
            .gap(px(TILE_GAP))
            .children(tiles);
        strip
            .when(overflows, |strip| {
                strip.child(film_arrow(
                    "film-before",
                    "‹",
                    Text::EarlierFiles,
                    earlier,
                    cx,
                ))
            })
            .child(tiles)
            .when(overflows, |strip| {
                strip.child(film_arrow("film-after", "›", Text::LaterFiles, later, cx))
            })
    }

    fn browse_strip(&mut self, start: usize, cx: &mut Context<Self>) {
        self.place_strip(StripPlace::Browsed(start));
        cx.notify();
    }

    fn film_tile(
        &mut self,
        position: usize,
        strip_start: usize,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let index = *self.visible.get(position)?;
        let row = self.session.rows().get(index)?;
        let entry = row.entry.clone();
        let badges = RowBadges::of(row);
        let state = self.select_state(index);
        self.request_thumbnail(&entry, cx);
        let image = self.thumbs.get(&entry.path).cloned();
        let palette = Palette::current(cx);
        let mark = match badges.decision {
            Decision::Undecided => palette.tile_border,
            Decision::Keep | Decision::Reject => badges.decision_color(palette),
        };
        Some(
            div()
                .id(("film", position))
                .debug_selector(|| format!("film-{position}"))
                .w(px(FILM_TILE_WIDTH))
                .h(px(FILM_TILE_HEIGHT))
                .flex_none()
                .flex()
                .flex_col()
                .bg(palette.well_bg)
                .border_2()
                .border_color(tile_border(state, palette))
                .cursor_pointer()
                .on_click(cx.listener(move |this, event: &ClickEvent, _window, cx| {
                    this.place_strip(StripPlace::Held(strip_start));
                    this.click_position(position, event, cx);
                }))
                .child(
                    div()
                        .w_full()
                        .h(px(FILM_PICTURE_HEIGHT))
                        .flex_none()
                        .overflow_hidden()
                        .child(self.tile_body(&entry, badges, image, palette)),
                )
                .child(div().w_full().h(px(FILM_MARK_HEIGHT)).bg(mark)),
        )
    }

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
        let palette = Palette::current(cx);
        let header = div()
            .id(label)
            .debug_selector(|| format!("header-{label}"))
            .flex()
            .items_center()
            .h_full()
            .cursor_pointer()
            .hover(|header| header.text_color(palette.text_hover))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.sort_by(key, cx);
            }))
            .child(format!("{label}{arrow}"));
        match width {
            Some(w) => header.w(px(w)).flex_none(),
            None => header,
        }
    }

    fn list_header(&self, cx: &mut Context<Self>) -> Div {
        let lang = Language::current(cx);
        let columns = ListColumns::for_width(self.width);
        header_row(Palette::current(cx))
            .child(
                self.header_cell(Text::Name.get(lang), SortKey::Name, None, cx)
                    .flex_1()
                    .min_w(px(NAME_MIN_WIDTH)),
            )
            .when(columns.size, |row| {
                row.child(self.header_cell(
                    Text::Size.get(lang),
                    SortKey::Size,
                    Some(SIZE_WIDTH),
                    cx,
                ))
            })
            .when(columns.kind, |row| {
                row.child(self.header_cell(
                    Text::Type.get(lang),
                    SortKey::Type,
                    Some(TYPE_WIDTH),
                    cx,
                ))
            })
            .child(cell(DECISION_WIDTH).child(Text::Decision.get(lang)))
            .when(columns.modified, |row| {
                row.child(self.header_cell(
                    Text::ModifiedUtc.get(lang),
                    SortKey::Modified,
                    Some(MODIFIED_WIDTH),
                    cx,
                ))
            })
    }

    fn grid_header(&self, cx: &mut Context<Self>) -> Div {
        let lang = Language::current(cx);
        header_row(Palette::current(cx))
            .gap_4()
            .child(Text::SortBy.get(lang))
            .child(self.header_cell(Text::Name.get(lang), SortKey::Name, None, cx))
            .child(self.header_cell(Text::Size.get(lang), SortKey::Size, None, cx))
            .child(self.header_cell(Text::Type.get(lang), SortKey::Type, None, cx))
            .child(self.header_cell(Text::ModifiedUtc.get(lang), SortKey::Modified, None, cx))
    }
}

fn header_row(palette: Palette) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .w_full()
        .h(px(ROW_HEIGHT))
        .px_2()
        .items_center()
        .text_sm()
        .text_color(palette.text_muted)
        .border_b_1()
        .border_color(palette.divider)
}

fn cell(width: f32) -> Div {
    div().w(px(width)).flex_none()
}

fn badge(palette: Palette) -> Div {
    div()
        .absolute()
        .px_1()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .text_xs()
        .bg(palette.overlay_bg)
}

fn tile_border(state: SelectState, palette: Palette) -> Hsla {
    match (state.cursor, state.selected) {
        (true, _) => palette.tile_border_cursor,
        (false, true) => palette.accent,
        (false, false) => palette.tile_border,
    }
}

impl EventEmitter<SelectionChanged> for FileListView {}

#[derive(Debug, Clone, Copy)]
struct SelectState {
    selected: bool,
    cursor: bool,
}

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

    fn decision_label(self, language: Language) -> &'static str {
        match self.decision {
            Decision::Keep => Text::DecisionKeep.get(language),
            Decision::Reject => Text::DecisionReject.get(language),
            Decision::Undecided => "—",
        }
    }

    fn decision_color(self, palette: Palette) -> Hsla {
        match self.decision {
            Decision::Keep => palette.decision_keep,
            Decision::Reject => palette.decision_reject,
            Decision::Undecided => palette.decision_undecided,
        }
    }

    fn rating_text(self, palette: Palette) -> Div {
        div()
            .text_color(palette.rating)
            .child("★".repeat(usize::from(self.rating.stars())))
    }

    fn tags_text(self, palette: Palette) -> Div {
        let text = if self.tag_count == 0 {
            String::new()
        } else {
            format!("#{}", self.tag_count)
        };
        div().text_color(palette.text_muted).child(text)
    }
}

fn film_arrow(
    id: &'static str,
    arrow: &'static str,
    tooltip: Text,
    target: Option<usize>,
    cx: &Context<FileListView>,
) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let available = target.is_some();
    quiet_button(palette, id)
        .debug_selector(|| {
            if available {
                id.into()
            } else {
                format!("{id}-unavailable")
            }
        })
        .w(px(FILM_SIDE_WIDTH))
        .h(px(FILM_TILE_HEIGHT))
        .p_0()
        .justify_center()
        .text_size(px(ARROW_GLYPH_SIZE))
        .text_color(palette.text)
        .when(!available, |button| button.opacity(UNAVAILABLE_OPACITY))
        .tooltip(hint(tooltip.get(Language::current(cx))))
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            if let Some(start) = target {
                this.browse_strip(start, cx);
            }
        }))
        .child(arrow)
}

fn label_color(label: Label, palette: Palette) -> Option<Hsla> {
    match label {
        Label::None => None,
        Label::Red => Some(palette.label_red),
        Label::Yellow => Some(palette.label_yellow),
        Label::Green => Some(palette.label_green),
        Label::Blue => Some(palette.label_blue),
        Label::Purple => Some(palette.label_purple),
    }
}

pub fn label_dot(label: Label, palette: Palette) -> Div {
    let dot = div().size(px(10.)).flex_none();
    match label_color(label, palette) {
        Some(color) => dot.bg(color),
        None => dot,
    }
}

impl Render for FileListView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.to_drop.drain(..) {
            let _ = window.drop_image(image);
        }
        let entity = cx.entity();
        let measure = canvas(
            move |bounds, window, cx| {
                let width: f32 = bounds.size.width.into();
                window.defer(cx, move |_window, cx| {
                    entity.update(cx, |list, cx| match list.mode {
                        ViewMode::Grid => list.record_grid_width(width, cx),
                        ViewMode::Photo | ViewMode::List => list.record_width(width, cx),
                    });
                });
            },
            |_bounds, _state, _window, _cx| {},
        )
        .absolute()
        .size_full();
        let body = div().relative().flex_1().min_h_0().child(measure);
        let root = div().flex().flex_col().size_full();
        match self.mode {
            ViewMode::Photo => root.child(body.child(self.filmstrip(cx))),
            ViewMode::List => {
                let rows = cx.processor(|this: &mut Self, range, _window, cx| this.rows(range, cx));
                root.child(self.list_header(cx)).child(
                    body.child(
                        uniform_list("file-rows", self.visible.len(), rows)
                            .track_scroll(&self.scroll)
                            .size_full(),
                    ),
                )
            }
            ViewMode::Grid => {
                let row_count = grid::row_count(self.visible.len(), self.columns);
                let rows =
                    cx.processor(|this: &mut Self, range, _window, cx| this.grid_rows(range, cx));
                root.child(self.grid_header(cx)).child(
                    body.child(
                        uniform_list("thumb-rows", row_count, rows)
                            .track_scroll(&self.grid_scroll)
                            .size_full(),
                    ),
                )
            }
        }
    }
}

fn make_thumbnail(entry: &FileEntry, disk: Option<&ThumbnailDiskCache>) -> ThumbResult {
    let thumb = match disk {
        Some(cache) => thumbnail::load(entry, DEFAULT_MAX_SIDE, cache),
        None => thumbnail::generate(&entry.path, DEFAULT_MAX_SIDE),
    }?;
    let bytes = thumb.rgba.len();
    let mut rgba = thumb.rgba;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(thumb.width, thumb.height, rgba).ok_or_else(|| {
        ThumbnailError::InvalidBuffer {
            path: entry.path.clone(),
        }
    })?;
    Ok((Arc::new(RenderImage::new([Frame::new(buffer)])), bytes))
}
