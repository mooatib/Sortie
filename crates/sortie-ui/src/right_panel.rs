//! Right column: information about the selected file (INF-01).

use gpui::{Div, div, prelude::*, px, rgb};
use sortie_core::format::{format_size, format_timestamp};
use sortie_core::{Decision, Metadata, Row};

/// Draws the info for the selected file, or a hint when nothing is selected.
/// `info` is the file's metadata once it has been read; the photo fields show only when present.
pub fn render(selected: Option<Row>, info: Option<&Metadata>) -> impl IntoElement {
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
                .child(info_row(
                    "Dimensions",
                    info.and_then(|m| m.dimensions)
                        .map_or("—".to_string(), |(w, h)| format!("{w} × {h} px")),
                ))
                .children(photo_rows(info))
        }
    }
}

/// Rows for the EXIF fields that are present. A file with no EXIF shows none of them.
fn photo_rows(info: Option<&Metadata>) -> Vec<Div> {
    let Some(meta) = info else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    let text_fields = [
        ("Camera", &meta.camera),
        ("Lens", &meta.lens),
        ("Exposure", &meta.exposure),
        ("Aperture", &meta.f_number),
        ("Focal length", &meta.focal_length),
        ("Captured", &meta.capture_time),
    ];
    for (label, value) in text_fields {
        if let Some(value) = value {
            rows.push(info_row(label, value.clone()));
        }
    }
    if let Some(iso) = meta.iso {
        rows.push(info_row("ISO", iso.to_string()));
    }
    if let Some((latitude, longitude)) = meta.gps {
        rows.push(info_row("GPS", format!("{latitude:.5}, {longitude:.5}")));
    }
    rows
}

fn info_row(label: &'static str, value: String) -> Div {
    div()
        .flex()
        .flex_col()
        .child(div().text_color(rgb(0x888888)).child(label))
        .child(div().child(value))
}
