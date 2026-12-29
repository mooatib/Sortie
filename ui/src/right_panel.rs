use std::path::Path;
use std::sync::Arc;

use gpui::{ClickEvent, Context, Div, Entity, Stateful, div, prelude::*, px};
use sortie_core::format::{format_capture_time, format_size, format_timestamp};
use sortie_core::{Metadata, Row, SelectionSummary};

use crate::i18n::{Language, Text, fill, kind_name};
use crate::tag_input::TagInput;
use crate::theme::Palette;
use crate::workspace::SortieWindow;

const PANEL_WIDTH: f32 = 260.0;

pub fn render(
    row: &Row,
    summary: &SelectionSummary,
    info: Option<&Metadata>,
    details_open: bool,
    tag_input: &Entity<TagInput>,
    cx: &mut Context<SortieWindow>,
) -> Div {
    let lang = Language::current(cx);
    let palette = Palette::current(cx);
    let single = summary.count <= 1;
    let title = if single {
        row.entry.name_lossy().into_owned()
    } else {
        fill(
            Text::FilesSelected.get(lang),
            &[("count", &summary.count.to_string())],
        )
    };
    let head = div()
        .debug_selector(|| "panel-head".into())
        .flex()
        .flex_col()
        .flex_none()
        .gap_2()
        .p_3()
        .child(div().text_base().child(title))
        .child(tag_input.clone());
    let body = div()
        .id(Arc::<Path>::from(row.entry.path.as_path()))
        .debug_selector(|| "file-info".into())
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_2()
        .px_3()
        .pb_3()
        .child(tag_chips(summary, lang, cx).flex_none())
        .when(single, |body| {
            body.children(info.and_then(photo_lines).map(|lines| lines.flex_none()))
                .child(
                    div()
                        .text_color(palette.text_muted)
                        .child(size_line(row, info)),
                )
                .child(details_toggle(details_open, cx))
                .when(details_open, |list| {
                    list.children(detail_rows(palette, row, info, lang))
                })
        });
    div()
        .w(px(PANEL_WIDTH))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(palette.divider)
        .text_sm()
        .child(head)
        .child(body)
}

fn photo_lines(meta: &Metadata) -> Option<Div> {
    let captured = meta.capture_time.as_deref().map(format_capture_time);
    let settings = camera_settings(meta);
    let empty =
        captured.is_none() && meta.camera.is_none() && meta.lens.is_none() && settings.is_none();
    let lines = div()
        .flex()
        .flex_col()
        .gap_2()
        .children(captured.map(|line| div().child(line)))
        .children(
            meta.camera
                .clone()
                .map(|line| div().debug_selector(|| "camera-name".into()).child(line)),
        )
        .children(meta.lens.clone().map(|line| div().child(line)))
        .children(settings.map(|line| {
            div()
                .debug_selector(|| "camera-settings".into())
                .text_xs()
                .child(line)
        }));
    (!empty).then_some(lines)
}

fn camera_settings(meta: &Metadata) -> Option<String> {
    let settings: Vec<String> = [
        meta.focal_length.clone(),
        meta.exposure.clone(),
        meta.f_number.clone(),
        meta.iso.map(|iso| format!("ISO {iso}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!settings.is_empty()).then(|| settings.join(" · "))
}

fn size_line(row: &Row, info: Option<&Metadata>) -> String {
    let size = format_size(row.entry.size);
    match info.and_then(|meta| meta.dimensions) {
        Some((width, height)) => format!("{width} × {height} · {size}"),
        None => size,
    }
}

fn details_toggle(open: bool, cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let arrow = if open { "▼" } else { "▶" };
    div()
        .id("toggle-details")
        .debug_selector(|| "toggle-details".into())
        .cursor_pointer()
        .text_color(palette.text_toggle)
        .hover(|toggle| toggle.text_color(palette.text_hover))
        .child(format!(
            "{arrow} {}",
            Text::FileDetails.get(Language::current(cx))
        ))
        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
            this.toggle_details(cx);
        }))
}

fn detail_rows(palette: Palette, row: &Row, info: Option<&Metadata>, lang: Language) -> Vec<Div> {
    let entry = &row.entry;
    let mut rows = vec![
        info_row(
            palette,
            Text::Path.get(lang),
            entry.path.display().to_string(),
        ),
        info_row(
            palette,
            Text::Type.get(lang),
            kind_name(entry.kind, lang).to_string(),
        ),
        info_row(
            palette,
            Text::Modified.get(lang),
            format_timestamp(entry.modified),
        ),
        info_row(
            palette,
            Text::Created.get(lang),
            format_timestamp(entry.created),
        ),
    ];
    if let Some((latitude, longitude)) = info.and_then(|meta| meta.gps) {
        rows.push(info_row(
            palette,
            Text::Gps.get(lang),
            format!("{latitude:.5}, {longitude:.5}"),
        ));
    }
    rows
}

fn info_row(palette: Palette, label: &'static str, value: String) -> Div {
    div()
        .flex()
        .flex_col()
        .debug_selector(move || format!("info-{label}"))
        .child(div().text_color(palette.text_subtle).child(label))
        .child(value)
}

fn tag_chips(
    summary: &SelectionSummary,
    language: Language,
    cx: &mut Context<SortieWindow>,
) -> Div {
    let palette = Palette::current(cx);
    let chips = div().flex().flex_row().flex_wrap().gap_1();
    let common = summary.common_tags.iter().map(|name| (name, false));
    let partial = summary.partial_tags.iter().map(|name| (name, true));
    chips.children(common.chain(partial).map(|(name, some)| {
        let to_remove = name.clone();
        div()
            .id(format!("tag-{some}-{name}"))
            .debug_selector(|| format!("chip-{name}"))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_2()
            .rounded_sm()
            .bg(if some {
                palette.chip_partial_bg
            } else {
                palette.chip_bg
            })
            .text_color(if some {
                palette.text_muted
            } else {
                palette.text
            })
            .child(if some {
                fill(Text::SomeTag.get(language), &[("name", name.as_str())])
            } else {
                name.clone()
            })
            .child(
                div()
                    .id(format!("remove-tag-{some}-{name}"))
                    .cursor_pointer()
                    .hover(|x| x.text_color(palette.text_hover))
                    .child("×")
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.remove_tag(&to_remove, cx);
                    })),
            )
    }))
}
