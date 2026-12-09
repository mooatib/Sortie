//! Right column: information about the selected file or files (INF-01, INF-03), with their
//! rating, colour label and tags (TAG-02, TAG-03, TAG-04), and the tag input.

use gpui::{ClickEvent, Context, Div, Entity, div, prelude::*, px, rgb};
use sortie_core::format::{format_size, format_timestamp};
use sortie_core::{Common, Decision, Label, Metadata, Rating, Row, SelectionSummary};

use crate::file_list::label_dot;
use crate::tag_input::TagInput;
use crate::workspace::SortieWindow;

/// Draws the info for the focused file (or the summary of several selected files), or a hint
/// when nothing is selected. `info` is the focused file's metadata once it has been read; the
/// photo fields show only when present.
pub fn render(
    focused: Option<Row>,
    summary: SelectionSummary,
    info: Option<&Metadata>,
    tag_input: &Entity<TagInput>,
    cx: &mut Context<SortieWindow>,
) -> impl IntoElement {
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

    let Some(row) = focused.filter(|_| summary.count > 0) else {
        return panel.child(div().text_color(rgb(0x999999)).child("No file selected"));
    };

    let mut details = div().flex_1().min_h_0().flex().flex_col().gap_2();
    if summary.count > 1 {
        details = details.child(
            div()
                .text_base()
                .child(format!("{} files selected", summary.count)),
        );
    } else {
        details = details.child(div().text_base().child(row.entry.name_lossy().into_owned()));
    }
    details = details
        .child(info_row("Decision", decision_text(summary.decision)))
        .child(element_row("Rating", rating_element(summary.rating)))
        .child(element_row("Label", label_element(summary.label)))
        .child(element_row("Tags", tag_chips(&summary, cx)));
    if summary.count == 1 {
        let entry = &row.entry;
        details = details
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
            .children(photo_rows(info));
    }
    // The tag input sits at the bottom. Its dropdown opens upwards over the details.
    panel.child(details).child(tag_input.clone())
}

fn decision_text(decision: Common<Decision>) -> String {
    match decision {
        Common::Same(Decision::Keep) => "Keep".to_string(),
        Common::Same(Decision::Reject) => "Reject".to_string(),
        Common::Same(Decision::Undecided) | Common::Nothing => "Undecided".to_string(),
        Common::Mixed => "mixed".to_string(),
    }
}

fn rating_element(rating: Common<Rating>) -> Div {
    match rating {
        Common::Same(rating) if rating.stars() > 0 => {
            let stars = usize::from(rating.stars());
            let empty = usize::from(Rating::MAX) - stars;
            div().text_color(rgb(0xe0b030)).child(format!(
                "{}{}",
                "★".repeat(stars),
                "☆".repeat(empty)
            ))
        }
        Common::Mixed => div().text_color(rgb(0x999999)).child("mixed"),
        _ => div().text_color(rgb(0x999999)).child("None"),
    }
}

fn label_element(label: Common<Label>) -> Div {
    match label {
        Common::Same(label) if label != Label::None => div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(label_dot(label))
            .child(label.name()),
        Common::Mixed => div().text_color(rgb(0x999999)).child("mixed"),
        _ => div().text_color(rgb(0x999999)).child("None"),
    }
}

/// Chips for the tags every selected file has, then dimmer chips for tags only some have.
/// The cross removes the tag from all selected files.
fn tag_chips(summary: &SelectionSummary, cx: &mut Context<SortieWindow>) -> Div {
    let chips = div().flex().flex_row().flex_wrap().gap_1();
    if summary.common_tags.is_empty() && summary.partial_tags.is_empty() {
        return chips.child(div().text_color(rgb(0x999999)).child("None"));
    }
    let common = summary.common_tags.iter().map(|name| (name, false));
    let partial = summary.partial_tags.iter().map(|name| (name, true));
    chips.children(common.chain(partial).map(|(name, some)| {
        // The click handler outlives this call, so it owns its own copy of the name.
        let to_remove = name.clone();
        div()
            .id(format!("tag-{some}-{name}"))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_2()
            .rounded_sm()
            .bg(rgb(if some { 0x2a2a2a } else { 0x34455c }))
            .text_color(rgb(if some { 0x999999 } else { 0xdddddd }))
            .child(if some {
                format!("{name} (some)")
            } else {
                name.clone()
            })
            .child(
                div()
                    .id(format!("remove-tag-{some}-{name}"))
                    .cursor_pointer()
                    .hover(|x| x.text_color(rgb(0xffffff)))
                    .child("×")
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.remove_tag(&to_remove, cx);
                    })),
            )
    }))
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
    element_row(label, div().child(value))
}

fn element_row(label: &'static str, value: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .child(div().text_color(rgb(0x888888)).child(label))
        .child(value)
}
