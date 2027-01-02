use gpui::{ClickEvent, Context, Div, Stateful, div, prelude::*, px};
use sortie_core::{Common, Decision, Label, Rating, SelectionSummary, Shortcut};

use crate::controls::{button, hint, key_hint};
use crate::file_list::label_dot;
use crate::i18n::{Language, Text, label_name};
use crate::shortcuts::key_text;
use crate::theme::Palette;
use crate::workspace::SortieWindow;

pub fn render(summary: &SelectionSummary, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_4()
        .px_3()
        .py_2()
        .border_t_1()
        .border_color(palette.divider)
        .child(decisions(summary.decision, cx))
        .child(stars(summary.rating, cx))
        .child(labels(summary.label, cx))
}

fn mixed_note<T: PartialEq>(
    current: Common<T>,
    selector: &'static str,
    cx: &Context<SortieWindow>,
) -> Option<Div> {
    (current == Common::Mixed).then(|| {
        div()
            .debug_selector(|| selector.into())
            .px_1()
            .text_sm()
            .text_color(Palette::current(cx).text_muted)
            .child(Text::Mixed.get(Language::current(cx)))
    })
}

fn decisions(current: Common<Decision>, cx: &mut Context<SortieWindow>) -> Div {
    let language = Language::current(cx);
    let palette = Palette::current(cx);
    let choices = [
        (
            "mark-reject",
            Text::DecisionReject,
            Shortcut::MarkReject,
            Decision::Reject,
            palette.decision_reject,
        ),
        (
            "mark-undecided",
            Text::DecisionUndecided,
            Shortcut::MarkUndecided,
            Decision::Undecided,
            palette.text,
        ),
        (
            "mark-keep",
            Text::DecisionKeep,
            Shortcut::MarkKeep,
            Decision::Keep,
            palette.decision_keep,
        ),
    ];
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .children(choices.map(|(id, text, shortcut, decision, color)| {
            button(palette, id, current == Common::Same(decision))
                .debug_selector(|| id.to_string())
                .text_color(color)
                .child(text.get(language))
                .children(key_text(shortcut, cx).map(|key| key_hint(palette, key)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.mark(decision, cx);
                }))
        }))
        .children(mixed_note(current, "mixed-decision", cx))
}

fn stars(current: Common<Rating>, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let filled = match current {
        Common::Same(rating) => rating.stars(),
        Common::Mixed | Common::Nothing => 0,
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .children((1..=Rating::MAX).map(|value| star(value, filled, palette, cx)))
        .children(mixed_note(current, "mixed-rating", cx))
}

fn star(value: u8, filled: u8, palette: Palette, cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    let next = if value == filled { 0 } else { value };
    div()
        .id(("rate", usize::from(value)))
        .debug_selector(|| format!("rate-{value}"))
        .px_1()
        .cursor_pointer()
        .text_color(if value <= filled {
            palette.rating
        } else {
            palette.text_muted
        })
        .hover(|star| star.text_color(palette.rating))
        .child(if value <= filled { "★" } else { "☆" })
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            this.set_rating(next, cx);
        }))
}

fn labels(current: Common<Label>, cx: &mut Context<SortieWindow>) -> Div {
    let language = Language::current(cx);
    let palette = Palette::current(cx);
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .children(Label::COLOURS.into_iter().enumerate().map(|(ix, label)| {
            let active = current == Common::Same(label);
            let next = if active { Label::None } else { label };
            div()
                .id(("label", ix))
                .debug_selector(|| format!("label-{ix}"))
                .p(px(4.))
                .rounded_md()
                .border_1()
                .border_color(if active {
                    palette.text
                } else {
                    palette.root_bg
                })
                .cursor_pointer()
                .hover(|dot| dot.bg(palette.button_hover))
                .tooltip(hint(label_name(label, language)))
                .child(label_dot(label, palette))
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.set_label(next, cx);
                }))
        }))
        .children(mixed_note(current, "mixed-label", cx))
}
