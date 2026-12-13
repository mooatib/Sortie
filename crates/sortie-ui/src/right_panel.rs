use gpui::{ClickEvent, Context, Div, Entity, div, prelude::*, px, rgb};
use sortie_core::format::{format_size, format_timestamp};
use sortie_core::{Common, Decision, Label, Metadata, Rating, Row, SelectionSummary};

use crate::file_list::label_dot;
use crate::i18n::{Language, Text, fill, kind_name, label_name};
use crate::tag_input::TagInput;
use crate::workspace::SortieWindow;

pub fn render(
    focused: Option<Row>,
    summary: SelectionSummary,
    info: Option<&Metadata>,
    tag_input: &Entity<TagInput>,
    cx: &mut Context<SortieWindow>,
) -> impl IntoElement {
    let lang = Language::current(cx);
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
        return panel.child(
            div()
                .text_color(rgb(0x999999))
                .child(Text::NoFileSelected.get(lang)),
        );
    };

    let mut details = div().flex_1().min_h_0().flex().flex_col().gap_2();
    if summary.count > 1 {
        details = details.child(div().text_base().child(fill(
            Text::FilesSelected.get(lang),
            &[("count", &summary.count.to_string())],
        )));
    } else {
        details = details.child(div().text_base().child(row.entry.name_lossy().into_owned()));
    }
    details = details
        .child(info_row(
            Text::Decision.get(lang),
            decision_text(summary.decision, lang),
        ))
        .child(element_row(
            Text::Rating.get(lang),
            rating_element(summary.rating, lang),
        ))
        .child(element_row(
            Text::Label.get(lang),
            label_element(summary.label, lang),
        ))
        .child(element_row(
            Text::Tags.get(lang),
            tag_chips(&summary, lang, cx),
        ));
    if summary.count == 1 {
        let entry = &row.entry;
        details = details
            .child(info_row(
                Text::Path.get(lang),
                entry.path.display().to_string(),
            ))
            .child(info_row(
                Text::Type.get(lang),
                kind_name(entry.kind, lang).to_string(),
            ))
            .child(info_row(Text::Size.get(lang), format_size(entry.size)))
            .child(info_row(
                Text::Modified.get(lang),
                format_timestamp(entry.modified),
            ))
            .child(info_row(
                Text::Created.get(lang),
                format_timestamp(entry.created),
            ))
            .child(info_row(
                Text::Dimensions.get(lang),
                info.and_then(|m| m.dimensions)
                    .map_or("—".to_string(), |(w, h)| format!("{w} × {h} px")),
            ))
            .children(photo_rows(info, lang));
    }
    panel.child(details).child(tag_input.clone())
}

fn decision_text(decision: Common<Decision>, language: Language) -> String {
    match decision {
        Common::Same(Decision::Keep) => Text::DecisionKeep.get(language).to_string(),
        Common::Same(Decision::Reject) => Text::DecisionReject.get(language).to_string(),
        Common::Same(Decision::Undecided) | Common::Nothing => {
            Text::DecisionUndecided.get(language).to_string()
        }
        Common::Mixed => Text::Mixed.get(language).to_string(),
    }
}

fn rating_element(rating: Common<Rating>, language: Language) -> Div {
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
        Common::Mixed => div()
            .text_color(rgb(0x999999))
            .child(Text::Mixed.get(language)),
        _ => div()
            .text_color(rgb(0x999999))
            .child(Text::NoneLabel.get(language)),
    }
}

fn label_element(label: Common<Label>, language: Language) -> Div {
    match label {
        Common::Same(label) if label != Label::None => div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(label_dot(label))
            .child(label_name(label, language)),
        Common::Mixed => div()
            .text_color(rgb(0x999999))
            .child(Text::Mixed.get(language)),
        _ => div()
            .text_color(rgb(0x999999))
            .child(Text::NoneLabel.get(language)),
    }
}

fn tag_chips(
    summary: &SelectionSummary,
    language: Language,
    cx: &mut Context<SortieWindow>,
) -> Div {
    let chips = div().flex().flex_row().flex_wrap().gap_1();
    if summary.common_tags.is_empty() && summary.partial_tags.is_empty() {
        return chips.child(
            div()
                .text_color(rgb(0x999999))
                .child(Text::NoneLabel.get(language)),
        );
    }
    let common = summary.common_tags.iter().map(|name| (name, false));
    let partial = summary.partial_tags.iter().map(|name| (name, true));
    chips.children(common.chain(partial).map(|(name, some)| {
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
                fill(Text::SomeTag.get(language), &[("name", name.as_str())])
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

fn photo_rows(info: Option<&Metadata>, language: Language) -> Vec<Div> {
    let Some(meta) = info else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    let text_fields = [
        (Text::Camera.get(language), &meta.camera),
        (Text::Lens.get(language), &meta.lens),
        (Text::Exposure.get(language), &meta.exposure),
        (Text::Aperture.get(language), &meta.f_number),
        (Text::FocalLength.get(language), &meta.focal_length),
        (Text::Captured.get(language), &meta.capture_time),
    ];
    for (label, value) in text_fields {
        if let Some(value) = value {
            rows.push(info_row(label, value.clone()));
        }
    }
    if let Some(iso) = meta.iso {
        rows.push(info_row(Text::Iso.get(language), iso.to_string()));
    }
    if let Some((latitude, longitude)) = meta.gps {
        rows.push(info_row(
            Text::Gps.get(language),
            format!("{latitude:.5}, {longitude:.5}"),
        ));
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
