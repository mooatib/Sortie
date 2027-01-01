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

pub fn strip_fit(width: f32, tile: f32, gap: f32, side: f32, items: usize) -> usize {
    let fit = columns(width, tile, gap);
    if items <= fit {
        fit
    } else {
        columns(width - 2.0 * (side + gap), tile, gap)
    }
}

pub fn strip_range(cursor: usize, fit: usize, items: usize) -> Range<usize> {
    let shown = fit.max(1).min(items);
    let start = cursor.saturating_sub(shown / 2).min(items - shown);
    start..start + shown
}

pub fn strip_from(start: usize, fit: usize, items: usize) -> Range<usize> {
    let shown = fit.max(1).min(items);
    let start = start.min(items - shown);
    start..start + shown
}

pub fn step_strip(start: usize, steps: isize, fit: usize, items: usize) -> usize {
    strip_from(start.saturating_add_signed(steps), fit, items).start
}

pub fn held_strip_range(start: usize, cursor: usize, fit: usize, items: usize) -> Range<usize> {
    let held = strip_from(start, fit, items);
    if held.contains(&cursor) {
        held
    } else {
        strip_range(cursor, fit, items)
    }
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
    fn strip_gives_up_room_for_its_sides_only_when_files_are_hidden() {
        assert_eq!(strip_fit(540.0, 100.0, 10.0, 50.0, 5), 5);
        assert_eq!(strip_fit(540.0, 100.0, 10.0, 50.0, 6), 3);
        assert_eq!(strip_fit(50.0, 100.0, 10.0, 50.0, 6), 1);
    }

    #[test]
    fn strip_centres_the_cursor_and_clamps_at_both_ends() {
        assert_eq!(strip_range(10, 5, 40), 8..13);
        assert_eq!(strip_range(0, 5, 40), 0..5);
        assert_eq!(strip_range(39, 5, 40), 35..40);
        assert_eq!(strip_range(2, 9, 4), 0..4);
        assert_eq!(strip_range(0, 5, 0), 0..0);
        assert_eq!(strip_range(3, 0, 10), 3..4);
    }

    #[test]
    fn strip_from_clamps_to_the_last_full_page() {
        assert_eq!(strip_from(8, 5, 40), 8..13);
        assert_eq!(strip_from(38, 5, 40), 35..40);
        assert_eq!(strip_from(3, 5, 4), 0..4);
        assert_eq!(strip_from(3, 5, 0), 0..0);
    }

    #[test]
    fn step_strip_stops_at_both_ends() {
        assert_eq!(step_strip(8, 3, 5, 40), 11);
        assert_eq!(step_strip(8, -3, 5, 40), 5);
        assert_eq!(step_strip(1, -3, 5, 40), 0);
        assert_eq!(step_strip(34, 3, 5, 40), 35);
        assert_eq!(step_strip(0, 3, 5, 4), 0);
    }

    #[test]
    fn held_strip_stays_until_the_cursor_leaves_it() {
        assert_eq!(held_strip_range(8, 12, 5, 40), 8..13);
        assert_eq!(held_strip_range(8, 13, 5, 40), 11..16);
        assert_eq!(held_strip_range(8, 7, 5, 40), 5..10);
        assert_eq!(held_strip_range(38, 39, 5, 40), 35..40);
        assert_eq!(held_strip_range(8, 2, 5, 4), 0..4);
        assert_eq!(held_strip_range(3, 0, 5, 0), 0..0);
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
