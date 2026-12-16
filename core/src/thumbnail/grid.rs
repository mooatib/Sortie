use std::ops::Range;

pub fn columns(width: f32, tile: f32, gap: f32) -> usize {
    if !width.is_finite() || tile <= 0.0 {
        return 1;
    }
    let fit = ((width + gap) / (tile + gap)).floor();
    if fit < 1.0 { 1 } else { fit as usize }
}

pub fn row_count(items: usize, columns: usize) -> usize {
    items.div_ceil(columns.max(1))
}

pub fn row_items(row: usize, columns: usize, items: usize) -> Range<usize> {
    let columns = columns.max(1);
    let start = row.saturating_mul(columns).min(items);
    let end = start.saturating_add(columns).min(items);
    start..end
}

pub fn row_of(position: usize, columns: usize) -> usize {
    position / columns.max(1)
}

pub fn step_vertical(position: usize, columns: usize, items: usize, down: bool) -> usize {
    let columns = columns.max(1);
    if items == 0 {
        return 0;
    }
    if down {
        let next = position + columns;
        if next < items { next } else { items - 1 }
    } else {
        position.checked_sub(columns).unwrap_or(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_for_various_widths() {
        assert_eq!(columns(0.0, 100.0, 10.0), 1);
        assert_eq!(columns(50.0, 100.0, 10.0), 1);
        assert_eq!(columns(100.0, 100.0, 10.0), 1);
        assert_eq!(columns(209.0, 100.0, 10.0), 1);
        assert_eq!(columns(210.0, 100.0, 10.0), 2);
        assert_eq!(columns(1000.0, 100.0, 10.0), 9);
        assert_eq!(columns(f32::NAN, 100.0, 10.0), 1);
    }

    #[test]
    fn row_math() {
        assert_eq!(row_count(0, 4), 0);
        assert_eq!(row_count(8, 4), 2);
        assert_eq!(row_count(9, 4), 3);
        assert_eq!(row_items(0, 4, 9), 0..4);
        assert_eq!(row_items(2, 4, 9), 8..9);
        assert_eq!(row_items(3, 4, 9), 9..9);
        assert_eq!(row_of(8, 4), 2);
        assert_eq!(row_of(3, 4), 0);
    }

    #[test]
    fn vertical_steps_clamp() {
        assert_eq!(step_vertical(1, 4, 10, true), 5);
        assert_eq!(step_vertical(7, 4, 10, true), 9);
        assert_eq!(step_vertical(9, 4, 10, true), 9);
        assert_eq!(step_vertical(5, 4, 10, false), 1);
        assert_eq!(step_vertical(2, 4, 10, false), 2);
        assert_eq!(step_vertical(0, 4, 0, true), 0);
    }
}
