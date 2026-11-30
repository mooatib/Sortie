//! The virtualized file list: visible rows, selection, sort and filter state.
//! The rows themselves live in the core `Session`; this view only decides what to show.

use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    Context, Div, EventEmitter, ScrollStrategy, Stateful, UniformListScrollHandle, Window, div,
    prelude::*, px, rgb, uniform_list,
};
use sortie_core::format::{format_size, format_timestamp};
use sortie_core::preview::neighbours;
use sortie_core::{Decision, FileEntry, Filter, Row, Session, SortKey, SortOrder};

/// Height of every row. `uniform_list` needs a fixed height to scroll 50k rows smoothly.
const ROW_HEIGHT: f32 = 24.0;

/// Width of the modified-time column. Wide enough for "YYYY-MM-DD HH:MM UTC".
const MODIFIED_WIDTH: f32 = 170.0;

/// Sent when the selected file changes, so the viewer can show it.
pub struct SelectionChanged;

/// Shows the session's rows through the current filter, sort and selection.
pub struct FileListView {
    session: Session,
    filter: Filter,
    /// Indices into `session.rows()` of the rows that pass the filter, in display order.
    visible: Vec<usize>,
    /// The selected row, as an index into `session.rows()`. Stays stable across filter changes.
    selected_row: Option<usize>,
    key: SortKey,
    order: SortOrder,
    scroll: UniformListScrollHandle,
}

impl FileListView {
    /// An empty list sorted by name, showing every file.
    pub fn new() -> Self {
        Self {
            session: Session::new(PathBuf::new(), Vec::new()),
            filter: Filter::All,
            visible: Vec::new(),
            selected_row: None,
            key: SortKey::Name,
            order: SortOrder::Ascending,
            scroll: UniformListScrollHandle::new(),
        }
    }

    /// The current sort column and direction. A scan sorts its rows with it before they arrive.
    pub fn sort_state(&self) -> (SortKey, SortOrder) {
        (self.key, self.order)
    }

    /// The session behind the list.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// The filter currently applied.
    pub fn filter(&self) -> Filter {
        self.filter
    }

    /// Replaces the session after a scan. The session must already be sorted.
    pub fn set_session(&mut self, session: Session, cx: &mut Context<Self>) {
        let before = self.selected_path();
        self.session = session;
        self.selected_row = None;
        self.refresh_visible(Some(0));
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.notify_selection(before, cx);
        cx.notify();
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
        // Remember the selected file by path: its row index changes when the rows move.
        let selected_path = self.selected().map(|row| row.entry.path.clone());
        self.session.sort(self.key, self.order);
        self.selected_row = selected_path.and_then(|path| {
            self.session
                .rows()
                .iter()
                .position(|row| row.entry.path == path)
        });
        let position = self.selected_position();
        self.refresh_visible(position);
        self.notify_selection(before, cx);
        cx.notify();
    }

    /// Shows only the rows that pass `filter`.
    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let before = self.selected_path();
        let position = self.selected_position();
        self.filter = filter;
        self.refresh_visible(position);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.notify_selection(before, cx);
        cx.notify();
    }

    /// Sets the decision of the selected file, then moves the selection to the next visible
    /// file (auto-advance). Returns true if the decision changed.
    pub fn mark_selected(&mut self, decision: Decision, cx: &mut Context<Self>) -> bool {
        let Some(row) = self.selected_row else {
            return false;
        };
        let before = self.selected_path();
        let position = self.selected_position();
        let changed = self.session.set_decision(row, decision);
        // If the row left the filter, refresh_visible has already selected the row that moved
        // into its place. Advancing again would skip that row.
        self.refresh_visible(position);
        if self.visible.contains(&row)
            && let Some(pos) = position.filter(|pos| pos + 1 < self.visible.len())
        {
            self.move_selection_to(pos + 1);
        }
        self.notify_selection(before, cx);
        cx.notify();
        changed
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

    /// Takes the queued decision changes out of the session, for saving.
    pub fn take_pending(&mut self) -> Vec<sortie_core::Change> {
        self.session.take_pending()
    }

    /// Puts changes back after a failed save.
    pub fn restore_pending(&mut self, changes: Vec<sortie_core::Change>) {
        self.session.restore_pending(changes);
    }

    /// The selected row, if any.
    pub fn selected(&self) -> Option<&Row> {
        self.selected_row.and_then(|ix| self.session.rows().get(ix))
    }

    /// Position of the selected row within the visible rows.
    fn selected_position(&self) -> Option<usize> {
        let row = self.selected_row?;
        self.visible.iter().position(|&visible| visible == row)
    }

    /// Recomputes the visible rows. If the selected row is hidden, selects the row at
    /// `prefer_position` (clamped), so the selection stays near where it was.
    fn refresh_visible(&mut self, prefer_position: Option<usize>) {
        self.visible = self.session.visible(self.filter);
        let still_visible = self
            .selected_row
            .is_some_and(|row| self.visible.contains(&row));
        if !still_visible {
            self.selected_row = prefer_position
                .and_then(|pos| {
                    self.visible
                        .get(pos.min(self.visible.len().saturating_sub(1)))
                })
                .copied();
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
        self.selected_row = Some(row);
        self.scroll
            .scroll_to_item(position, ScrollStrategy::Nearest);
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
        let selected = self.selected_position();
        let rows = self.session.rows();
        range
            .filter_map(|position| {
                let row = rows.get(*self.visible.get(position)?)?;
                let is_selected = selected == Some(position);
                let (decision_label, decision_color) = decision_style(row.decision);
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
                    .when(is_selected, |item| item.bg(rgb(0x2d4f7c)))
                    .hover(|item| item.bg(rgb(0x2a2a2a)))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.select_position(position, cx);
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
                            .w(px(70.))
                            .text_color(rgb(decision_color))
                            .child(decision_label),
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

/// Label and colour for a decision in the list.
fn decision_style(decision: Decision) -> (&'static str, u32) {
    match decision {
        Decision::Keep => ("Keep", 0x58b368),
        Decision::Reject => ("Reject", 0xd96c6c),
        Decision::Undecided => ("—", 0x777777),
    }
}

impl Render for FileListView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .border_color(rgb(0x333333))
            .child(self.header_cell("Name", SortKey::Name, None, cx))
            .child(self.header_cell("Size", SortKey::Size, Some(90.), cx))
            .child(self.header_cell("Type", SortKey::Type, Some(70.), cx))
            .child(div().w(px(70.)).child("Decision"))
            .child(self.header_cell(
                "Modified (UTC)",
                SortKey::Modified,
                Some(MODIFIED_WIDTH),
                cx,
            ));

        let rows = cx.processor(|this: &mut Self, range, _window, cx| this.rows(range, cx));
        div().flex().flex_col().size_full().child(header).child(
            uniform_list("file-rows", self.visible.len(), rows)
                .track_scroll(&self.scroll)
                .flex_1(),
        )
    }
}
