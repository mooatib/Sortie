use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    selected: BTreeSet<usize>,
    anchor: Option<usize>,
    cursor: Option<usize>,
}

impl Selection {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn click(&mut self, row: usize) {
        self.selected.clear();
        self.selected.insert(row);
        self.anchor = Some(row);
        self.cursor = Some(row);
    }

    pub fn ctrl_click(&mut self, row: usize) {
        if !self.selected.remove(&row) {
            self.selected.insert(row);
        }
        self.anchor = Some(row);
        self.cursor = Some(row);
    }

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

    pub fn select_all(&mut self, visible: &[usize]) {
        self.selected = visible.iter().copied().collect();
        if self.anchor.is_none() || self.cursor.is_none() {
            self.anchor = visible.first().copied();
            self.cursor = self.anchor;
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn is_selected(&self, row: usize) -> bool {
        self.selected.contains(&row)
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn anchor(&self) -> Option<usize> {
        self.anchor
    }

    pub fn rows(&self) -> Vec<usize> {
        self.selected.iter().copied().collect()
    }

    pub fn targets(&self) -> Vec<usize> {
        if self.selected.is_empty() {
            self.cursor.into_iter().collect()
        } else {
            self.rows()
        }
    }

    pub fn retain_visible(&mut self, visible: &[usize]) {
        let shown: BTreeSet<usize> = visible.iter().copied().collect();
        self.selected.retain(|row| shown.contains(row));
        self.fix_up(|row| shown.contains(&row).then_some(row));
    }

    pub fn remap(&mut self, map: impl Fn(usize) -> Option<usize>) {
        self.selected = self.selected.iter().filter_map(|&row| map(row)).collect();
        self.fix_up(map);
    }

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
        s.shift_click(4, &all(6));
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
