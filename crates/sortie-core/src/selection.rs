//! Which rows are selected: a set, an anchor for Shift-ranges and a cursor (the focused row).
//! Pure logic, so it is tested without a window.
//!
//! All numbers are indices into the session's rows (not positions in the filtered list), so
//! they stay valid when a filter hides rows. A range is computed over the `visible` list the
//! caller passes in, which is the list in display order.

use std::collections::BTreeSet;

/// The selection state of the file list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    selected: BTreeSet<usize>,
    /// Where a Shift-range starts. Stays put while the range is extended.
    anchor: Option<usize>,
    /// The focused row: the one the viewer and the info panel show.
    cursor: Option<usize>,
}

impl Selection {
    /// An empty selection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Plain click: selects only `row`, and makes it the anchor and the cursor.
    pub fn click(&mut self, row: usize) {
        self.selected.clear();
        self.selected.insert(row);
        self.anchor = Some(row);
        self.cursor = Some(row);
    }

    /// Ctrl/Cmd-click: toggles `row`, and makes it the anchor and the cursor.
    pub fn ctrl_click(&mut self, row: usize) {
        if !self.selected.remove(&row) {
            self.selected.insert(row);
        }
        self.anchor = Some(row);
        self.cursor = Some(row);
    }

    /// Shift-click: selects every row between the anchor and `row`, in display order, and
    /// replaces the rest of the selection. The anchor stays; `row` becomes the cursor. With no
    /// usable anchor it acts like a plain click. A `row` that is not visible is ignored.
    pub fn shift_click(&mut self, row: usize, visible: &[usize]) {
        let Some(to) = position_of(visible, row) else {
            return;
        };
        let from = self.anchor.and_then(|anchor| position_of(visible, anchor));
        let Some(from) = from else {
            self.click(row);
            return;
        };
        let (low, high) = if from <= to { (from, to) } else { (to, from) };
        self.selected = visible[low..=high].iter().copied().collect();
        self.cursor = Some(row);
    }

    /// Selects every visible row. Keeps the anchor and cursor if there are any, else uses the
    /// first visible row for both.
    pub fn select_all(&mut self, visible: &[usize]) {
        self.selected = visible.iter().copied().collect();
        if self.anchor.is_none() || self.cursor.is_none() {
            self.anchor = visible.first().copied();
            self.cursor = self.anchor;
        }
    }

    /// Deselects everything.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// True if `row` is selected.
    pub fn is_selected(&self, row: usize) -> bool {
        self.selected.contains(&row)
    }

    /// Number of selected rows.
    pub fn len(&self) -> usize {
        self.selected.len()
    }

    /// True if no row is selected.
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    /// The focused row, if any.
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    /// The row a Shift-range starts from, if any.
    pub fn anchor(&self) -> Option<usize> {
        self.anchor
    }

    /// The selected rows, ascending.
    pub fn rows(&self) -> Vec<usize> {
        self.selected.iter().copied().collect()
    }

    /// The rows an action applies to: the selected rows, or just the cursor if nothing is
    /// selected (Ctrl-click can deselect the last row and leave the cursor on it).
    pub fn targets(&self) -> Vec<usize> {
        if self.selected.is_empty() {
            self.cursor.into_iter().collect()
        } else {
            self.rows()
        }
    }

    /// Drops everything that is not in `visible`, after a filter or rescan changed the list.
    /// If the cursor was dropped but rows remain selected, the anchor (if still selected) or
    /// the first remaining row becomes the cursor. An empty selection has no anchor or cursor.
    pub fn retain_visible(&mut self, visible: &[usize]) {
        let shown: BTreeSet<usize> = visible.iter().copied().collect();
        self.selected.retain(|row| shown.contains(row));
        self.fix_up(|row| shown.contains(&row).then_some(row));
    }

    /// Renumbers rows after the session's rows were reordered or replaced. `map` gives a row's
    /// new index, or `None` if it is gone. Gone rows leave the selection.
    pub fn remap(&mut self, map: impl Fn(usize) -> Option<usize>) {
        self.selected = self.selected.iter().filter_map(|&row| map(row)).collect();
        self.fix_up(map);
    }

    /// Maps the anchor and cursor, then repairs them so they never dangle.
    fn fix_up(&mut self, map: impl Fn(usize) -> Option<usize>) {
        self.anchor = self.anchor.and_then(&map);
        self.cursor = self.cursor.and_then(&map);
        if self.selected.is_empty() {
            self.anchor = None;
            self.cursor = None;
            return;
        }
        let first = self.selected.first().copied();
        if self.cursor.is_none() {
            self.cursor = self
                .anchor
                .filter(|anchor| self.selected.contains(anchor))
                .or(first);
        }
        if self.anchor.is_none() {
            self.anchor = self.cursor;
        }
    }
}

/// Where `row` sits in the display-ordered list.
fn position_of(visible: &[usize], row: usize) -> Option<usize> {
    visible.iter().position(|&candidate| candidate == row)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(n: usize) -> Vec<usize> {
        (0..n).collect()
    }

    #[test]
    fn click_selects_one_and_sets_anchor_and_cursor() {
        let mut s = Selection::new();
        s.click(3);
        s.click(5);
        assert_eq!(s.rows(), vec![5]);
        assert_eq!((s.anchor(), s.cursor()), (Some(5), Some(5)));
    }

    #[test]
    fn ctrl_click_toggles() {
        let mut s = Selection::new();
        s.click(1);
        s.ctrl_click(4);
        assert_eq!(s.rows(), vec![1, 4]);
        s.ctrl_click(1);
        assert_eq!(s.rows(), vec![4]);
        assert_eq!(s.cursor(), Some(1), "cursor follows the last click");
        s.ctrl_click(4);
        assert!(s.is_empty());
        assert_eq!(
            s.targets(),
            vec![4],
            "cursor stands in for an empty selection"
        );
    }

    #[test]
    fn shift_click_selects_range_forward_and_backward() {
        let v = all(10);
        let mut s = Selection::new();
        s.click(3);
        s.shift_click(6, &v);
        assert_eq!(s.rows(), vec![3, 4, 5, 6]);
        assert_eq!((s.anchor(), s.cursor()), (Some(3), Some(6)));
        s.shift_click(1, &v);
        assert_eq!(s.rows(), vec![1, 2, 3], "range is replaced, anchor kept");
        assert_eq!(s.anchor(), Some(3));
    }

    #[test]
    fn shift_click_follows_display_order_not_index_order() {
        // Sorted descending: row 9 is shown first.
        let v = vec![9, 7, 5, 3, 1];
        let mut s = Selection::new();
        s.click(7);
        s.shift_click(3, &v);
        assert_eq!(s.rows(), vec![3, 5, 7]);
        s.shift_click(99, &v);
        assert_eq!(s.rows(), vec![3, 5, 7], "a hidden row is ignored");
    }

    #[test]
    fn shift_click_without_anchor_acts_like_click() {
        let v = all(5);
        let mut s = Selection::new();
        s.shift_click(2, &v);
        assert_eq!(s.rows(), vec![2]);
        assert_eq!(s.anchor(), Some(2));
    }

    #[test]
    fn extending_one_step_at_a_time_keeps_the_anchor() {
        let v = all(6);
        let mut s = Selection::new();
        s.click(2);
        s.shift_click(3, &v);
        s.shift_click(4, &v);
        assert_eq!(s.rows(), vec![2, 3, 4]);
        s.shift_click(3, &v);
        assert_eq!(s.rows(), vec![2, 3]);
        assert_eq!(s.anchor(), Some(2));
    }

    #[test]
    fn select_all_and_clear() {
        let v = vec![4, 2, 8];
        let mut s = Selection::new();
        s.select_all(&v);
        assert_eq!(s.rows(), vec![2, 4, 8]);
        assert_eq!(s.cursor(), Some(4), "first visible row");
        s.click(8);
        s.select_all(&v);
        assert_eq!((s.anchor(), s.cursor()), (Some(8), Some(8)), "kept");
        s.clear();
        assert!(s.is_empty());
        assert_eq!((s.anchor(), s.cursor()), (None, None));
        let mut empty = Selection::new();
        empty.select_all(&[]);
        assert!(empty.is_empty() && empty.cursor().is_none());
    }

    #[test]
    fn retain_visible_drops_hidden_rows_and_repairs_cursor() {
        let mut s = Selection::new();
        s.click(1);
        s.shift_click(4, &all(6)); // 1..=4, anchor 1, cursor 4
        s.retain_visible(&[1, 2, 5]);
        assert_eq!(s.rows(), vec![1, 2]);
        assert_eq!(s.anchor(), Some(1));
        assert_eq!(s.cursor(), Some(1), "cursor fell back to the anchor");
        s.retain_visible(&[7]);
        assert!(s.is_empty());
        assert_eq!((s.anchor(), s.cursor()), (None, None));
    }

    #[test]
    fn remap_follows_a_sort_and_drops_vanished_rows() {
        let mut s = Selection::new();
        s.click(0);
        s.ctrl_click(2);
        // Reverse of 4 rows, and row 2 disappears from the new list.
        s.remap(|row| match row {
            0 => Some(3),
            1 => Some(2),
            3 => Some(0),
            _ => None,
        });
        assert_eq!(s.rows(), vec![3]);
        assert_eq!(s.cursor(), Some(3), "cursor repaired onto a selected row");
        assert_eq!(s.anchor(), Some(3));
    }

    #[test]
    fn remap_never_leaves_dangling_indices() {
        let mut s = Selection::new();
        s.click(5);
        s.remap(|_| None);
        assert!(s.is_empty());
        assert_eq!((s.anchor(), s.cursor()), (None, None));
    }
}
