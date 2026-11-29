//! The virtualized file list: rows, selection and sort state.

use gpui::{
    Context, Div, ScrollStrategy, Stateful, UniformListScrollHandle, Window, div, prelude::*, px,
    rgb, uniform_list,
};
use sortie_core::FileEntry;
use sortie_core::format::{format_size, format_timestamp};
use sortie_core::sort::{SortKey, SortOrder, sort_entries};
use std::ops::Range;

/// Height of every row. `uniform_list` needs a fixed height to scroll 50k rows smoothly.
const ROW_HEIGHT: f32 = 24.0;

/// Width of the modified-time column. Wide enough for "YYYY-MM-DD HH:MM UTC".
const MODIFIED_WIDTH: f32 = 170.0;

/// Holds the scanned entries and draws them. Sorting happens here, on the UI thread: a
/// comparison-only sort of tens of thousands of names takes milliseconds.
pub struct FileListView {
    entries: Vec<FileEntry>,
    key: SortKey,
    order: SortOrder,
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
}

impl FileListView {
    /// An empty list sorted by name.
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            key: SortKey::Name,
            order: SortOrder::Ascending,
            selected: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    /// The current sort column and direction. A scan uses it to sort its own results.
    pub fn sort_state(&self) -> (SortKey, SortOrder) {
        (self.key, self.order)
    }

    /// Replaces the entries with a scan result. The list takes ownership, so nothing is cloned.
    pub fn set_entries(&mut self, entries: Vec<FileEntry>, cx: &mut Context<Self>) {
        self.entries = entries;
        self.selected = if self.entries.is_empty() {
            None
        } else {
            Some(0)
        };
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    /// Number of files and their total size in bytes.
    pub fn totals(&self) -> (usize, u64) {
        let size = self.entries.iter().map(|e| e.size).sum();
        (self.entries.len(), size)
    }

    /// The highlighted file, if any.
    pub fn selected_entry(&self) -> Option<&FileEntry> {
        self.selected.and_then(|ix| self.entries.get(ix))
    }

    /// Sorts by `key`. Choosing the current key again reverses the direction.
    pub fn sort_by(&mut self, key: SortKey, cx: &mut Context<Self>) {
        self.order = if key == self.key {
            self.order.flipped()
        } else {
            SortOrder::Ascending
        };
        self.key = key;
        // Keep the same file selected after it moves.
        let selected_path = self.selected_entry().map(|e| e.path.clone());
        sort_entries(&mut self.entries, self.key, self.order);
        self.selected = selected_path
            .and_then(|path| self.entries.iter().position(|e| e.path == path))
            .or(if self.entries.is_empty() {
                None
            } else {
                Some(0)
            });
        cx.notify();
    }

    /// Moves the selection down one row, scrolling it into view.
    pub fn select_next(&mut self, cx: &mut Context<Self>) {
        let next = match self.selected {
            Some(ix) if ix + 1 < self.entries.len() => ix + 1,
            Some(ix) => ix,
            None => 0,
        };
        self.select(next, cx);
    }

    /// Moves the selection up one row, scrolling it into view.
    pub fn select_previous(&mut self, cx: &mut Context<Self>) {
        let previous = self.selected.map_or(0, |ix| ix.saturating_sub(1));
        self.select(previous, cx);
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.entries.len() {
            return;
        }
        self.selected = Some(ix);
        self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Builds the rows for the visible range only.
    fn rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let selected = self.selected;
        range
            .filter_map(|ix| {
                let entry = self.entries.get(ix)?;
                let is_selected = selected == Some(ix);
                let row = div()
                    .id(ix)
                    .flex()
                    .flex_row()
                    .w_full()
                    .items_center()
                    .h(px(ROW_HEIGHT))
                    .px_2()
                    .text_sm()
                    .cursor_pointer()
                    .when(is_selected, |row| row.bg(rgb(0x2d4f7c)))
                    .hover(|row| row.bg(rgb(0x2a2a2a)))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.select(ix, cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(entry.name_lossy().into_owned()),
                    )
                    .child(div().w(px(90.)).child(format_size(entry.size)))
                    .child(div().w(px(70.)).child(entry.kind.label()))
                    .child(
                        div()
                            .w(px(MODIFIED_WIDTH))
                            .child(format_timestamp(entry.modified)),
                    );
                Some(row)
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
        let arrow = if self.key == key {
            match self.order {
                SortOrder::Ascending => " ▲",
                SortOrder::Descending => " ▼",
            }
        } else {
            ""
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
            .child(self.header_cell(
                "Modified (UTC)",
                SortKey::Modified,
                Some(MODIFIED_WIDTH),
                cx,
            ));

        let rows = cx.processor(|this: &mut Self, range, _window, cx| this.rows(range, cx));
        div().flex().flex_col().size_full().child(header).child(
            uniform_list("file-rows", self.entries.len(), rows)
                .track_scroll(&self.scroll)
                .flex_1(),
        )
    }
}
