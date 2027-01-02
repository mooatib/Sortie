use gpui::{ClickEvent, Context, Div, KeyDownEvent, Stateful, Window, div, prelude::*, px};
use sortie_core::{Conflict, FixedKey, Place, Shortcut, ShortcutChange};

use crate::controls::{UNAVAILABLE_OPACITY, button, key_hint, quiet_button};
use crate::i18n::{Language, Text, fill};
use crate::settings_screen::{SettingRow, focus_border};
use crate::shortcuts::{key_label, key_text, recorded_key, shortcut_name};
use crate::theme::Palette;
use crate::workspace::SortieWindow;

const ROW_MAX_WIDTH: f32 = 720.0;

const KEY_WIDTH: f32 = 180.0;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Edit {
    #[default]
    Idle,
    Recording(Shortcut),
    Asking(Question),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    change: ShortcutChange,
    conflict: Conflict,
    replace: bool,
}

impl Question {
    fn can_replace(&self) -> bool {
        matches!(self.conflict, Conflict::Shortcuts(_))
    }

    pub fn choose(&mut self, replace: bool) {
        self.replace = replace && self.can_replace();
    }
}

pub fn start_recording(
    view: &mut SortieWindow,
    shortcut: Shortcut,
    cx: &mut Context<SortieWindow>,
) {
    let screen = &mut view.settings_screen;
    screen.select(SettingRow::Shortcut(shortcut));
    screen.edit = Edit::Recording(shortcut);
    cx.notify();
}

pub fn stop_recording(view: &mut SortieWindow, cx: &mut Context<SortieWindow>) {
    if view.settings_screen.is_recording() {
        view.settings_screen.edit = Edit::Idle;
        cx.notify();
    }
}

pub fn record(view: &mut SortieWindow, event: &KeyDownEvent, cx: &mut Context<SortieWindow>) {
    let Edit::Recording(shortcut) = view.settings_screen.edit else {
        return;
    };
    cx.stop_propagation();
    if event.is_held {
        return;
    }
    let Some(key) = recorded_key(&event.keystroke) else {
        return;
    };
    if key == FixedKey::SettingsConfirm.key() && !view.settings_screen.press_confirm() {
        return;
    }
    if key == FixedKey::Close.key() {
        stop_recording(view, cx);
        return;
    }
    let change = ShortcutChange {
        shortcut,
        key: Some(key),
    };
    propose(view, change, cx);
}

pub fn reset(view: &mut SortieWindow, shortcut: Shortcut, cx: &mut Context<SortieWindow>) {
    if !view.shortcuts().is_default(shortcut) {
        propose(view, ShortcutChange::to_default(shortcut), cx);
    }
}

pub fn reset_all(view: &mut SortieWindow, cx: &mut Context<SortieWindow>) {
    view.settings_screen.edit = Edit::Idle;
    view.settings_screen.select(SettingRow::ResetAll);
    if all_default(view) {
        cx.notify();
    } else {
        view.reset_shortcuts(cx);
    }
}

fn all_default(view: &SortieWindow) -> bool {
    Shortcut::ALL
        .iter()
        .all(|shortcut| view.shortcuts().is_default(*shortcut))
}

fn find_conflict(view: &SortieWindow, change: &ShortcutChange) -> Option<Conflict> {
    view.shortcuts()
        .conflict(change.shortcut, change.key.as_ref()?)
}

fn propose(view: &mut SortieWindow, change: ShortcutChange, cx: &mut Context<SortieWindow>) {
    let conflict = find_conflict(view, &change);
    let screen = &mut view.settings_screen;
    screen.select(SettingRow::Shortcut(change.shortcut));
    match conflict {
        Some(conflict) => {
            screen.edit = Edit::Asking(Question {
                change,
                conflict,
                replace: false,
            });
            cx.notify();
        }
        None => {
            screen.edit = Edit::Idle;
            view.change_shortcut(change, cx);
        }
    }
}

pub fn answer(view: &mut SortieWindow, cx: &mut Context<SortieWindow>) {
    if let Edit::Asking(question) = std::mem::take(&mut view.settings_screen.edit)
        && question.replace
    {
        if find_conflict(view, &question.change).as_ref() == Some(&question.conflict) {
            view.change_shortcut(question.change, cx);
        } else {
            propose(view, question.change, cx);
        }
    }
    cx.notify();
}

fn click_answer(view: &mut SortieWindow, replace: bool, cx: &mut Context<SortieWindow>) {
    if let Edit::Asking(question) = &mut view.settings_screen.edit {
        question.choose(replace);
        answer(view, cx);
    }
}

pub fn title(cx: &Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let label = |key: FixedKey| key_label(&key.key(), language);
    let moves = format!(
        "{} / {}",
        label(FixedKey::SettingsPrevious),
        label(FixedKey::SettingsNext)
    );
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(Text::ShortcutsTitle.get(language))
        .child(
            div()
                .debug_selector(|| "shortcut-keys-hint".into())
                .text_xs()
                .text_color(palette.text_muted)
                .child(fill(
                    Text::SettingsKeysHint.get(language),
                    &[
                        ("move", &moves),
                        ("change", &label(FixedKey::SettingsConfirm)),
                        ("reset", &label(FixedKey::SettingsReset)),
                    ],
                )),
        )
}

pub fn section_title(text: Text, cx: &Context<SortieWindow>) -> Div {
    div()
        .text_color(Palette::current(cx).text_muted)
        .child(text.get(Language::current(cx)))
}

pub fn row(
    view: &SortieWindow,
    shortcut: Shortcut,
    window: &Window,
    cx: &mut Context<SortieWindow>,
) -> Div {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let screen = &view.settings_screen;
    let focused = screen.shows_focus(SettingRow::Shortcut(shortcut), window);
    let question = match &screen.edit {
        Edit::Asking(question) if question.change.shortcut == shortcut => {
            Some(question_row(question, cx))
        }
        _ => None,
    };
    let recording_hint = (screen.edit == Edit::Recording(shortcut)).then(|| {
        let close = key_label(&FixedKey::Close.key(), language);
        key_hint(
            palette,
            fill(Text::RecordingHint.get(language), &[("key", &close)]),
        )
    });
    focus_border(div(), palette, focused)
        .debug_selector(move || format!("row-{}", shortcut.stored_name()))
        .max_w(px(ROW_MAX_WIDTH))
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(shortcut_name(shortcut, language)),
                )
                .children(recording_hint)
                .child(key_button(view, shortcut, cx))
                .child(reset_button(view, shortcut, cx)),
        )
        .children(question)
}

fn key_button(
    view: &SortieWindow,
    shortcut: Shortcut,
    cx: &mut Context<SortieWindow>,
) -> Stateful<Div> {
    let language = Language::current(cx);
    let recording = view.settings_screen.edit == Edit::Recording(shortcut);
    let text = if recording {
        Text::PressKey.get(language).to_string()
    } else {
        key_text(shortcut, cx).unwrap_or_else(|| Text::NoKey.get(language).to_string())
    };
    button(
        Palette::current(cx),
        ("shortcut-key", shortcut as usize),
        recording,
    )
    .debug_selector(move || format!("key-{}", shortcut.stored_name()))
    .w(px(KEY_WIDTH))
    .justify_center()
    .child(text)
    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
        start_recording(this, shortcut, cx);
    }))
}

fn reset_button(
    view: &SortieWindow,
    shortcut: Shortcut,
    cx: &mut Context<SortieWindow>,
) -> Stateful<Div> {
    quiet_button(Palette::current(cx), ("shortcut-reset", shortcut as usize))
        .debug_selector(move || format!("reset-{}", shortcut.stored_name()))
        .child(Text::ResetShortcut.get(Language::current(cx)))
        .when(view.shortcuts().is_default(shortcut), |b| {
            b.opacity(UNAVAILABLE_OPACITY)
        })
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            reset(this, shortcut, cx);
        }))
}

fn question_row(question: &Question, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let confirm = key_label(&FixedKey::SettingsConfirm.key(), language);
    let close = key_label(&FixedKey::Close.key(), language);
    let replace = question.can_replace().then(|| {
        button(palette, "shortcut-replace", question.replace)
            .debug_selector(|| "shortcut-replace".into())
            .child(Text::ReplaceShortcut.get(language))
            .when(question.replace, |b| {
                b.child(key_hint(palette, confirm.clone()))
            })
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                click_answer(this, true, cx);
            }))
    });
    let cancel_keys = if question.replace {
        close
    } else {
        format!("{confirm} / {close}")
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            div()
                .debug_selector(|| "shortcut-conflict".into())
                .flex_1()
                .min_w_0()
                .text_color(palette.warning)
                .child(question_text(question, language)),
        )
        .children(replace)
        .child(
            button(palette, "shortcut-cancel", !question.replace)
                .debug_selector(|| "shortcut-cancel".into())
                .child(Text::CancelButton.get(language))
                .child(key_hint(palette, cancel_keys))
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    click_answer(this, false, cx);
                })),
        )
}

fn question_text(question: &Question, language: Language) -> String {
    let key = question
        .change
        .key
        .as_ref()
        .map(|key| key_label(key, language))
        .unwrap_or_default();
    match &question.conflict {
        Conflict::Fixed(place) => fill(
            Text::KeyIsFixed.get(language),
            &[("key", &key), ("place", place_name(*place).get(language))],
        ),
        Conflict::Shortcuts(holders) => {
            let names: Vec<String> = holders
                .iter()
                .map(|holder| shortcut_name(*holder, language))
                .collect();
            fill(
                Text::KeyIsUsed.get(language),
                &[("key", &key), ("names", &names.join(", "))],
            )
        }
    }
}

fn place_name(place: Place) -> Text {
    match place {
        Place::MainWindow => Text::PlaceMainWindow,
        Place::TagBox | Place::EmptyTagBox => Text::PlaceTagBox,
        Place::FolderMenu => Text::PlaceFolderMenu,
        Place::Process => Text::PlaceProcess,
        Place::ShortcutHelp => Text::PlaceShortcutHelp,
        Place::Settings => Text::PlaceSettings,
    }
}

pub fn show_all_row(view: &SortieWindow, window: &Window, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let focused = view
        .settings_screen
        .shows_focus(SettingRow::ShowAllShortcuts, window);
    let key = key_text(Shortcut::ToggleShortcutHelp, cx);
    focus_border(div(), palette, focused)
        .max_w(px(ROW_MAX_WIDTH))
        .flex()
        .flex_row()
        .child(
            button(palette, "shortcuts-show-all", false)
                .debug_selector(|| "shortcuts-show-all".into())
                .child(Text::ShowAllShortcuts.get(Language::current(cx)))
                .children(key.map(|key| key_hint(palette, key)))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.toggle_shortcut_help(window, cx);
                })),
        )
}

pub fn reset_all_row(view: &SortieWindow, window: &Window, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let focused = view
        .settings_screen
        .shows_focus(SettingRow::ResetAll, window);
    let unchanged = all_default(view);
    focus_border(div(), palette, focused)
        .max_w(px(ROW_MAX_WIDTH))
        .flex()
        .flex_row()
        .child(
            button(palette, "shortcuts-reset-all", false)
                .debug_selector(|| "shortcuts-reset-all".into())
                .child(Text::ResetAllShortcuts.get(Language::current(cx)))
                .when(unchanged, |b| b.opacity(UNAVAILABLE_OPACITY))
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    reset_all(this, cx);
                })),
        )
}
