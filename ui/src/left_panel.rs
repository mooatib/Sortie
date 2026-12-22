use gpui::{ClickEvent, Context, Div, ElementId, Stateful, div, prelude::*, px};
use sortie_core::format::format_size;
use sortie_core::{Decision, Filter, Label, Rating};

use crate::i18n::{Language, Text, fill, label_name, plural};
use crate::theme::Palette;
use crate::workspace::SortieWindow;

pub fn render(view: &SortieWindow, cx: &mut Context<SortieWindow>) -> impl IntoElement {
    let lang = Language::current(cx);
    let palette = Palette::current(cx);
    let list = view.list().read(cx);
    let counters = list.session().counters();
    let total_size: u64 = list.session().rows().iter().map(|r| r.entry.size).sum();
    let filter = list.filter().clone();
    let tags = list.session().tags_in_use();
    let shown = list.visible_count();

    let folder_label = match view.folder() {
        Some(folder) => folder.display().to_string(),
        None => Text::NoFolderOpen.get(lang).to_string(),
    };
    let status = if view.scanning() {
        Text::Scanning.get(lang).to_string()
    } else {
        let count = counters.total;
        format!(
            "{count} {}, {}",
            plural(count, Text::FileOne, Text::FileMany, lang),
            format_size(total_size)
        )
    };

    div()
        .id("left-panel")
        .w(px(260.))
        .h_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_3()
        .p_3()
        .border_r_1()
        .border_color(palette.divider)
        .child(
            button(palette, "open-folder", Text::OpenFolderButton.get(lang)).on_click(cx.listener(
                |this, _: &ClickEvent, window, cx| {
                    this.open_folder(window, cx);
                },
            )),
        )
        .child(
            button(
                palette,
                "toggle-subfolders",
                checkbox_label(view.include_subfolders(), lang),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.toggle_subfolders(cx);
            })),
        )
        .child(
            div()
                .text_sm()
                .text_color(palette.text_muted)
                .child(folder_label),
        )
        .child(div().child(status))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .text_sm()
                .child(fill(
                    Text::KeptCount.get(lang),
                    &[("count", &counters.kept.to_string())],
                ))
                .child(fill(
                    Text::RejectedCount.get(lang),
                    &[("count", &counters.rejected.to_string())],
                ))
                .child(fill(
                    Text::UndecidedCount.get(lang),
                    &[("count", &counters.undecided.to_string())],
                )),
        )
        .child(filter_section(
            &filter,
            &tags,
            shown,
            counters.total,
            lang,
            cx,
        ))
        .when(view.error_count() > 0, |panel| {
            panel.child(
                div()
                    .text_sm()
                    .text_color(palette.warning_unread)
                    .child(fill(
                        Text::UnreadItems.get(lang),
                        &[
                            ("count", &view.error_count().to_string()),
                            (
                                "item",
                                plural(view.error_count(), Text::ItemOne, Text::ItemMany, lang),
                            ),
                        ],
                    )),
            )
        })
        .when(view.skipped_symlinks() > 0, |panel| {
            panel.child(div().text_sm().text_color(palette.text_muted).child(fill(
                Text::SkippedSymlinks.get(lang),
                &[
                    ("count", &view.skipped_symlinks().to_string()),
                    (
                        "symlink",
                        plural(
                            view.skipped_symlinks(),
                            Text::SymlinkOne,
                            Text::SymlinkMany,
                            lang,
                        ),
                    ),
                ],
            )))
        })
        .when_some(view.notice(), |panel, notice| {
            panel.child(
                div()
                    .text_sm()
                    .text_color(palette.error)
                    .child(notice.to_string()),
            )
        })
}

const MAX_TAG_CHOICES: usize = 8;

fn filter_section(
    filter: &Filter,
    tags: &[String],
    shown: usize,
    total: usize,
    lang: Language,
    cx: &mut Context<SortieWindow>,
) -> Div {
    let palette = Palette::current(cx);
    let mut section = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(heading(palette, Text::Filter.get(lang)));

    let mut decisions = row_box().child(choice(
        ("filter-decision", 0),
        Text::FilterAll.get(lang),
        filter.decision.is_none(),
        filter.clone().with_decision(None),
        cx,
    ));
    for (ix, (label, decision)) in [
        (Text::DecisionKeep.get(lang), Decision::Keep),
        (Text::DecisionReject.get(lang), Decision::Reject),
        (Text::DecisionUndecided.get(lang), Decision::Undecided),
    ]
    .into_iter()
    .enumerate()
    {
        decisions = decisions.child(choice(
            ("filter-decision", ix + 1),
            label,
            filter.decision == Some(decision),
            filter.clone().with_decision(Some(decision)),
            cx,
        ));
    }
    section = section.child(decisions);

    let mut ratings = row_box().child(small_label(palette, Text::Rating.get(lang)));
    for stars in 0..=Rating::MAX {
        let rating = Rating::new(stars).unwrap_or_default();
        let text = if stars == 0 {
            Text::FilterAny.get(lang).to_string()
        } else {
            format!("{stars}+")
        };
        ratings = ratings.child(choice(
            ("filter-rating", usize::from(stars)),
            text,
            filter.min_rating == rating,
            filter.clone().with_min_rating(rating),
            cx,
        ));
    }
    section = section.child(ratings);

    let mut labels = row_box()
        .child(small_label(palette, Text::Label.get(lang)))
        .child(choice(
            ("filter-label", 0),
            Text::FilterAny.get(lang),
            filter.label.is_none(),
            filter.clone().with_label(None),
            cx,
        ));
    for (ix, label) in std::iter::once(Label::None)
        .chain(Label::COLOURS)
        .enumerate()
    {
        let name = label_name(label, lang);
        let text = if label == Label::None {
            name
        } else {
            name.get(..name.chars().next().map_or(0, char::len_utf8))
                .unwrap_or("")
        };
        labels = labels.child(choice(
            ("filter-label", ix + 1),
            text,
            filter.label == Some(label),
            filter.clone().with_label(Some(label)),
            cx,
        ));
    }
    section = section.child(labels);

    let mut tag_row = row_box()
        .child(small_label(palette, Text::Tag.get(lang)))
        .child(choice(
            ("filter-tag", 0),
            Text::FilterAny.get(lang),
            filter.tag.is_none(),
            filter.clone().with_tag(None),
            cx,
        ));
    let active_key = filter.tag.as_deref().map(sortie_core::tags::tag_key);
    let is_active_name = |name: &str| {
        active_key
            .as_deref()
            .is_some_and(|key| sortie_core::tags::tag_key(name) == key)
    };
    let mut listed: Vec<String> = tags.iter().take(MAX_TAG_CHOICES).cloned().collect();
    if let Some(active) = filter.tag.as_deref()
        && !listed.iter().any(|name| is_active_name(name))
    {
        listed.push(active.to_string());
    }
    for name in listed {
        let id = tag_element_id(&name);
        let active = is_active_name(&name);
        tag_row = tag_row.child(
            choice(
                ("filter-tag", id),
                name.clone(),
                active,
                filter.clone().with_tag(Some(name)),
                cx,
            )
            .max_w(px(220.))
            .overflow_hidden(),
        );
    }
    section = section.child(tag_row);

    if filter.is_active() {
        section = section
            .child(div().text_sm().text_color(palette.text_muted).child(fill(
                Text::FilesShown.get(lang),
                &[("shown", &shown.to_string()), ("total", &total.to_string())],
            )))
            .child(
                button(palette, "filter-clear", Text::ClearFilters.get(lang)).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.set_filter(Filter::default(), cx);
                    }),
                ),
            );
    }
    section
}

fn tag_element_id(name: &str) -> usize {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    sortie_core::tags::tag_key(name).hash(&mut hasher);
    hasher.finish() as usize
}

fn row_box() -> Div {
    div().flex().flex_wrap().items_center().gap_1()
}

fn heading(palette: Palette, text: &'static str) -> Div {
    div().text_sm().text_color(palette.text_muted).child(text)
}

fn small_label(palette: Palette, text: &'static str) -> Div {
    div().text_xs().text_color(palette.text_muted).child(text)
}

fn choice(
    id: (&'static str, usize),
    text: impl Into<String>,
    active: bool,
    next: Filter,
    cx: &mut Context<SortieWindow>,
) -> Stateful<Div> {
    let palette = Palette::current(cx);
    button(palette, id, text)
        .px_2()
        .py_1()
        .text_sm()
        .when(active, |item| item.bg(palette.selection))
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            this.set_filter(next.clone(), cx);
        }))
}

fn checkbox_label(checked: bool, language: Language) -> String {
    let mark = if checked { "x" } else { " " };
    format!("[{mark}] {}", Text::IncludeSubfolders.get(language))
}

fn button(palette: Palette, id: impl Into<ElementId>, label: impl Into<String>) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_2()
        .rounded_md()
        .bg(palette.button_bg)
        .cursor_pointer()
        .hover(|b| b.bg(palette.button_hover))
        .child(label.into())
}
