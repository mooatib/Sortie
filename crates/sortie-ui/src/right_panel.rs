//! Right column: information about the selected file (INF-01).

use gpui::{Div, div, prelude::*, px, rgb};
use sortie_core::format::{format_size, format_timestamp};
use sortie_core::{Decision, Row};

/// Draws the info for the selected file, or a hint when nothing is selected.
pub fn render(selected: Option<Row>) -> impl IntoElement {
    let panel = div()
        .w(px(300.))
        .h_full()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .border_l_1()
        .border_color(rgb(0x333333))
        .text_sm();

    match selected {
        None => panel.child(div().text_color(rgb(0x999999)).child("No file selected")),
        Some(row) => {
            let entry = &row.entry;
            let decision = match row.decision {
                Decision::Keep => "Keep",
                Decision::Reject => "Reject",
                Decision::Undecided => "Undecided",
            };
            panel
                .child(div().text_base().child(entry.name_lossy().into_owned()))
                .child(info_row("Decision", decision.to_string()))
                .child(info_row("Path", entry.path.display().to_string()))
                .child(info_row("Type", entry.kind.label().to_string()))
                .child(info_row("Size", format_size(entry.size)))
                .child(info_row("Modified", format_timestamp(entry.modified)))
                .child(info_row("Created", format_timestamp(entry.created)))
                // Dimensions need image decoding; they arrive with metadata reading (Step 4).
                .child(info_row("Dimensions", "—".to_string()))
        }
    }
}

fn info_row(label: &'static str, value: String) -> Div {
    div()
        .flex()
        .flex_col()
        .child(div().text_color(rgb(0x888888)).child(label))
        .child(div().child(value))
}
