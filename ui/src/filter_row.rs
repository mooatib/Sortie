use gpui::{ClickEvent, Context, Div, SharedString, Stateful, div, prelude::*, px};
use sortie_core::{Filter, Label, Rating};

use crate::controls::{button, hint};
use crate::file_list::label_dot;
use crate::i18n::{Language, Text, fill, label_name};
use crate::theme::Palette;
use crate::workspace::SortieWindow;

const MAX_TAG_CHOICES: usize = 8;

const MAX_TAG_WIDTH: f32 = 220.0;

pub fn render(view: &SortieWindow, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let list = view.list().read(cx);
    let filter = list.filter().clone();
    let tags = list.session().tags_in_use();
    let shown = list.visible_count();
    let total = list.session().rows().len();
    let subfolders = view.include_subfolders();
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .flex_none()
        .items_center()
        .gap_x_4()
        .gap_y_2()
        .px_3()
        .py_2()
        .text_sm()
        .border_b_1()
        .border_color(palette.divider)
        .child(ratings(&filter, cx))
        .child(labels(&filter, cx))
        .when(!tags.is_empty() || filter.tag.is_some(), |row| {
            row.child(tag_group(&filter, &tags, cx))
        })
        .child(
            button(palette, "toggle-subfolders", subfolders)
                .debug_selector(|| "toggle-subfolders".into())
                .child(Text::IncludeSubfolders.get(language))
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.toggle_subfolders(cx);
                })),
        )
        .when(filter.is_active(), |row| {
            row.child(div().text_color(palette.text_muted).child(fill(
                Text::FilesShown.get(language),
                &[("shown", &shown.to_string()), ("total", &total.to_string())],
            )))
            .child(
                button(palette, "filter-clear", false)
                    .debug_selector(|| "filter-clear".into())
                    .child(Text::ClearFilters.get(language))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.set_filter(Filter::default(), cx);
                    })),
            )
        })
}

fn group(palette: Palette, name: &'static str) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1()
        .child(div().text_color(palette.text_muted).child(name))
}

fn choice(
    id: impl Into<gpui::ElementId>,
    active: bool,
    next: Filter,
    cx: &mut Context<SortieWindow>,
) -> Stateful<Div> {
    button(Palette::current(cx), id, active).on_click(cx.listener(
        move |this, _: &ClickEvent, _window, cx| {
            this.set_filter(next.clone(), cx);
        },
    ))
}

fn ratings(filter: &Filter, cx: &mut Context<SortieWindow>) -> Div {
    let language = Language::current(cx);
    let choices = (0..=Rating::MAX).map(|stars| {
        let rating = Rating::new(stars).unwrap_or_default();
        let text = if stars == 0 {
            Text::FilterAny.get(language).to_string()
        } else {
            format!("{stars}+")
        };
        choice(
            ("filter-rating", usize::from(stars)),
            filter.min_rating == rating,
            filter.clone().with_min_rating(rating),
            cx,
        )
        .debug_selector(|| format!("filter-rating-{stars}"))
        .child(text)
    });
    let choices: Vec<_> = choices.collect();
    group(Palette::current(cx), Text::Rating.get(language)).children(choices)
}

fn labels(filter: &Filter, cx: &mut Context<SortieWindow>) -> Div {
    let language = Language::current(cx);
    let palette = Palette::current(cx);
    let any = choice(
        "filter-label-any",
        filter.label.is_none(),
        filter.clone().with_label(None),
        cx,
    )
    .child(Text::FilterAny.get(language));
    let none = choice(
        "filter-label-none",
        filter.label == Some(Label::None),
        filter.clone().with_label(Some(Label::None)),
        cx,
    )
    .child(Text::NoneLabel.get(language));
    let colours = Label::COLOURS.into_iter().enumerate().map(|(ix, label)| {
        choice(
            ("filter-label", ix),
            filter.label == Some(label),
            filter.clone().with_label(Some(label)),
            cx,
        )
        .py(px(7.))
        .tooltip(hint(label_name(label, language)))
        .child(label_dot(label, palette))
    });
    let colours: Vec<_> = colours.collect();
    group(palette, Text::Label.get(language))
        .child(any)
        .child(none)
        .children(colours)
}

fn tag_group(filter: &Filter, tags: &[String], cx: &mut Context<SortieWindow>) -> Div {
    let language = Language::current(cx);
    let active_key = filter.tag.as_deref().map(sortie_core::tags::tag_key);
    let is_active =
        |name: &str| active_key.as_deref() == Some(sortie_core::tags::tag_key(name).as_str());
    let mut listed: Vec<String> = tags.iter().take(MAX_TAG_CHOICES).cloned().collect();
    if let Some(active) = filter.tag.as_deref()
        && !listed.iter().any(|name| is_active(name))
    {
        listed.push(active.to_string());
    }
    let any = choice(
        "filter-tag-any",
        filter.tag.is_none(),
        filter.clone().with_tag(None),
        cx,
    )
    .debug_selector(|| "filter-tag-any".into())
    .child(Text::FilterAny.get(language));
    let choices: Vec<_> = listed
        .into_iter()
        .map(|name| {
            choice(
                SharedString::from(format!(
                    "filter-tag-named-{}",
                    sortie_core::tags::tag_key(&name)
                )),
                is_active(&name),
                filter.clone().with_tag(Some(name.clone())),
                cx,
            )
            .debug_selector(|| format!("filter-tag-named-{name}"))
            .max_w(px(MAX_TAG_WIDTH))
            .child(div().truncate().child(name))
        })
        .collect();
    group(Palette::current(cx), Text::Tag.get(language))
        .child(any)
        .children(choices)
}
