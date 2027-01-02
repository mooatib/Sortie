use gpui::{ClickEvent, Context, Div, Stateful, Window, div, prelude::*, px};
use sortie_core::ThemeChoice;

use crate::actions::{CloseSettings, NextSettingChoice, PreviousSettingChoice};
use crate::controls::{button, key_hint, screen_header, segment, segments};
use crate::i18n::{Language, Text};
use crate::theme::Palette;
use crate::workspace::SortieWindow;

pub const KEY_CONTEXT: &str = "SettingsScreen";

const LABEL_WIDTH: f32 = 140.0;

pub fn render(
    view: &SortieWindow,
    window: &Window,
    cx: &mut Context<SortieWindow>,
) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let close = button(palette, "settings-close", false)
        .debug_selector(|| "settings-close".into())
        .child(Text::CloseEsc.get(language))
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.close_settings(window, cx);
        }));
    div()
        .id("settings-screen")
        .debug_selector(|| "settings-screen".into())
        .key_context(KEY_CONTEXT)
        .on_action(cx.listener(|this, _: &CloseSettings, window, cx| {
            this.close_settings(window, cx);
        }))
        .absolute()
        .size_full()
        .occlude()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .bg(palette.root_bg)
        .text_color(palette.text)
        .text_sm()
        .child(screen_header(
            palette,
            Text::SettingsTitle.get(language),
            close,
        ))
        .children(view.storage_notice().map(|notice| {
            div()
                .debug_selector(|| "settings-notice".into())
                .px_3()
                .pt_3()
                .text_color(palette.error)
                .child(notice.to_string())
        }))
        .child(theme_setting(view, window, cx))
}

fn theme_setting(view: &SortieWindow, window: &Window, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let chosen = view.theme_choice();
    let focus = view.theme_setting_focus();
    let choices = ThemeChoice::ALL.map(|choice| {
        let (id, text) = theme_option(choice);
        segment(palette, id, choice == chosen)
            .debug_selector(|| id.to_string())
            .child(text.get(language))
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.choose_theme(choice, cx);
            }))
    });
    div()
        .track_focus(focus)
        .on_action(cx.listener(|this, _: &NextSettingChoice, _window, cx| {
            step_theme(this, true, cx);
        }))
        .on_action(cx.listener(|this, _: &PreviousSettingChoice, _window, cx| {
            step_theme(this, false, cx);
        }))
        .flex()
        .flex_col()
        .flex_none()
        .gap_1()
        .p_3()
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(LABEL_WIDTH))
                        .flex_none()
                        .child(Text::ThemeSetting.get(language)),
                )
                .child(
                    segments(palette)
                        .when(focus.is_focused(window), |group| {
                            group.border_color(palette.accent)
                        })
                        .children(choices),
                )
                .child(key_hint(palette, "← →")),
        )
        .child(
            div()
                .text_color(palette.text_muted)
                .child(Text::ThemeSettingHint.get(language)),
        )
}

fn theme_option(choice: ThemeChoice) -> (&'static str, Text) {
    match choice {
        ThemeChoice::Device => ("theme-device", Text::ThemeDevice),
        ThemeChoice::Light => ("theme-light", Text::ThemeLight),
        ThemeChoice::Dark => ("theme-dark", Text::ThemeDark),
    }
}

fn step_theme(view: &mut SortieWindow, forward: bool, cx: &mut Context<SortieWindow>) {
    if let Some(choice) = neighbour(&ThemeChoice::ALL, view.theme_choice(), forward) {
        view.choose_theme(choice, cx);
    }
}

fn neighbour<T: Copy + PartialEq>(choices: &[T], current: T, forward: bool) -> Option<T> {
    let position = choices.iter().position(|choice| *choice == current)?;
    let next = if forward {
        position.checked_add(1)?
    } else {
        position.checked_sub(1)?
    };
    choices.get(next).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_stops_at_both_ends() {
        let choices = ['a', 'b', 'c'];
        assert_eq!(neighbour(&choices, 'a', true), Some('b'));
        assert_eq!(neighbour(&choices, 'b', false), Some('a'));
        assert_eq!(neighbour(&choices, 'a', false), None);
        assert_eq!(neighbour(&choices, 'c', true), None);
    }
}
