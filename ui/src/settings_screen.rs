use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FocusHandle, KeyContext, KeyDownEvent, KeyUpEvent,
    ScrollHandle, Stateful, Window, div, prelude::*, px, transparent_black,
};
use sortie_core::{FixedKey, Key, KeyModifiers, Shortcut, ThemeChoice, neighbour};

use crate::actions::{
    CloseSettings, ConfirmSetting, NextSetting, NextSettingChoice, PreviousSetting,
    PreviousSettingChoice, ResetSetting,
};
use crate::controls::{button, screen_header, segment, segments};
use crate::i18n::{Language, Text};
use crate::shortcut_help::shortcut_sections;
use crate::shortcut_settings::{self, Edit};
use crate::shortcuts::close_label;
use crate::theme::Palette;
use crate::workspace::SortieWindow;

pub const KEY_CONTEXT: &str = "SettingsScreen";

pub const RECORDER_KEY_CONTEXT: &str = "ShortcutRecorder";

const LABEL_WIDTH: f32 = 140.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingRow {
    Theme,
    ShowAllShortcuts,
    Shortcut(Shortcut),
    ResetAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    ShortcutsTitle,
    SectionTitle(Text),
    Row(SettingRow),
}

fn items() -> Vec<Item> {
    let shortcuts = shortcut_sections().flat_map(|(title, shortcuts)| {
        let rows = shortcuts.map(|shortcut| Item::Row(SettingRow::Shortcut(shortcut)));
        std::iter::once(Item::SectionTitle(title)).chain(rows)
    });
    [
        Item::Row(SettingRow::Theme),
        Item::ShortcutsTitle,
        Item::Row(SettingRow::ShowAllShortcuts),
    ]
    .into_iter()
    .chain(shortcuts)
    .chain([Item::Row(SettingRow::ResetAll)])
    .collect()
}

fn setting_rows() -> Vec<SettingRow> {
    items()
        .into_iter()
        .filter_map(|item| match item {
            Item::Row(row) => Some(row),
            Item::ShortcutsTitle | Item::SectionTitle(_) => None,
        })
        .collect()
}

pub struct SettingsScreen {
    focus: FocusHandle,
    scroll: ScrollHandle,
    row: SettingRow,
    confirm_is_down: bool,
    pub edit: Edit,
}

impl SettingsScreen {
    pub fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            row: SettingRow::Theme,
            confirm_is_down: false,
            edit: Edit::Idle,
        }
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut App) {
        self.edit = Edit::Idle;
        self.release_confirm();
        self.select(SettingRow::Theme);
        window.focus(&self.focus, cx);
    }

    pub fn select(&mut self, row: SettingRow) {
        self.row = row;
        if let Some(position) = items().iter().position(|item| *item == Item::Row(row)) {
            self.scroll.scroll_to_item(position);
        }
    }

    pub fn press_confirm(&mut self) -> bool {
        !std::mem::replace(&mut self.confirm_is_down, true)
    }

    pub fn release_confirm(&mut self) {
        self.confirm_is_down = false;
    }

    pub fn is_recording(&self) -> bool {
        matches!(self.edit, Edit::Recording(_))
    }

    pub fn shows_focus(&self, row: SettingRow, window: &Window) -> bool {
        self.row == row && self.focus.is_focused(window)
    }

    fn key_context(&self) -> KeyContext {
        let mut context = KeyContext::default();
        context.add(KEY_CONTEXT);
        if self.is_recording() {
            context.add(RECORDER_KEY_CONTEXT);
        }
        context
    }
}

pub fn render(
    view: &SortieWindow,
    window: &Window,
    cx: &mut Context<SortieWindow>,
) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let close = button(palette, "settings-close", false)
        .debug_selector(|| "settings-close".into())
        .child(close_label(language))
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.close_settings(window, cx);
        }));
    let screen = &view.settings_screen;
    div()
        .id("settings-screen")
        .debug_selector(|| "settings-screen".into())
        .key_context(screen.key_context())
        .track_focus(&screen.focus)
        .on_action(cx.listener(|this, _: &CloseSettings, window, cx| {
            if matches!(this.settings_screen.edit, Edit::Asking(_)) {
                this.settings_screen.edit = Edit::Idle;
                cx.notify();
            } else {
                this.close_settings(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &NextSetting, _window, cx| {
            move_row(this, true, cx);
        }))
        .on_action(cx.listener(|this, _: &PreviousSetting, _window, cx| {
            move_row(this, false, cx);
        }))
        .on_action(cx.listener(|this, _: &NextSettingChoice, _window, cx| {
            step_choice(this, true, cx);
        }))
        .on_action(cx.listener(|this, _: &PreviousSettingChoice, _window, cx| {
            step_choice(this, false, cx);
        }))
        .on_action(cx.listener(|this, _: &ConfirmSetting, window, cx| {
            confirm(this, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ResetSetting, _window, cx| {
            reset(this, cx);
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
            shortcut_settings::record(this, event, cx);
        }))
        .on_key_up(cx.listener(|this, event: &KeyUpEvent, _window, _cx| {
            if releases_confirm(event) {
                this.settings_screen.release_confirm();
            }
        }))
        .capture_any_mouse_down(cx.listener(|this, _event, _window, cx| {
            shortcut_settings::stop_recording(this, cx);
        }))
        .absolute()
        .size_full()
        .occlude()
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
                .flex_none()
                .px_3()
                .pt_3()
                .text_color(palette.error)
                .child(notice.to_string())
        }))
        .child(
            div()
                .id("settings-rows")
                .debug_selector(|| "settings-rows".into())
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&screen.scroll)
                .flex()
                .flex_col()
                .p_3()
                .children(
                    items()
                        .into_iter()
                        .map(|item| render_item(view, item, window, cx)),
                ),
        )
}

fn render_item(
    view: &SortieWindow,
    item: Item,
    window: &Window,
    cx: &mut Context<SortieWindow>,
) -> AnyElement {
    let item = match item {
        Item::ShortcutsTitle => shortcut_settings::title(cx).px_2().pt_3(),
        Item::SectionTitle(text) => shortcut_settings::section_title(text, cx).px_2().pt_3(),
        Item::Row(SettingRow::Theme) => theme_setting(view, window, cx),
        Item::Row(SettingRow::ShowAllShortcuts) => {
            shortcut_settings::show_all_row(view, window, cx)
        }
        Item::Row(SettingRow::Shortcut(shortcut)) => {
            shortcut_settings::row(view, shortcut, window, cx)
        }
        Item::Row(SettingRow::ResetAll) => {
            shortcut_settings::reset_all_row(view, window, cx).mt_3()
        }
    };
    item.flex_none().into_any_element()
}

pub fn focus_border(row: Div, palette: Palette, focused: bool) -> Div {
    row.px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(if focused {
            palette.accent
        } else {
            transparent_black()
        })
}

fn move_row(view: &mut SortieWindow, forward: bool, cx: &mut Context<SortieWindow>) {
    let screen = &mut view.settings_screen;
    if screen.edit != Edit::Idle {
        return;
    }
    if let Some(row) = neighbour(&setting_rows(), screen.row, forward) {
        screen.select(row);
        cx.notify();
    }
}

fn step_choice(view: &mut SortieWindow, forward: bool, cx: &mut Context<SortieWindow>) {
    if let Edit::Asking(question) = &mut view.settings_screen.edit {
        question.choose(!forward);
        cx.notify();
    } else if view.settings_screen.row == SettingRow::Theme {
        step_theme(view, forward, cx);
    }
}

fn releases_confirm(event: &KeyUpEvent) -> bool {
    let released = Key::new(KeyModifiers::default(), &event.keystroke.key);
    released == Some(FixedKey::SettingsConfirm.key())
}

fn confirm(view: &mut SortieWindow, window: &mut Window, cx: &mut Context<SortieWindow>) {
    if !view.settings_screen.press_confirm() {
        return;
    }
    if matches!(view.settings_screen.edit, Edit::Asking(_)) {
        shortcut_settings::answer(view, cx);
        return;
    }
    match view.settings_screen.row {
        SettingRow::Theme => {}
        SettingRow::ShowAllShortcuts => view.toggle_shortcut_help(window, cx),
        SettingRow::Shortcut(shortcut) => shortcut_settings::start_recording(view, shortcut, cx),
        SettingRow::ResetAll => shortcut_settings::reset_all(view, cx),
    }
}

fn reset(view: &mut SortieWindow, cx: &mut Context<SortieWindow>) {
    if view.settings_screen.edit == Edit::Idle
        && let SettingRow::Shortcut(shortcut) = view.settings_screen.row
    {
        shortcut_settings::reset(view, shortcut, cx);
    }
}

fn theme_setting(view: &SortieWindow, window: &Window, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let chosen = view.theme_choice();
    let focused = view.settings_screen.shows_focus(SettingRow::Theme, window);
    let choices = ThemeChoice::ALL.map(|choice| {
        let (id, text) = theme_option(choice);
        segment(palette, id, choice == chosen)
            .debug_selector(|| id.to_string())
            .child(text.get(language))
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.settings_screen.edit = Edit::Idle;
                this.settings_screen.select(SettingRow::Theme);
                this.choose_theme(choice, cx);
            }))
    });
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .px_2()
        .child(
            div()
                .w(px(LABEL_WIDTH))
                .flex_none()
                .child(Text::ThemeSetting.get(language)),
        )
        .child(
            segments(palette)
                .when(focused, |group| group.border_color(palette.accent))
                .children(choices),
        )
}

fn theme_option(choice: ThemeChoice) -> (&'static str, Text) {
    match choice {
        ThemeChoice::System => ("theme-system", Text::ThemeSystem),
        ThemeChoice::Light => ("theme-light", Text::ThemeLight),
        ThemeChoice::Dark => ("theme-dark", Text::ThemeDark),
    }
}

fn step_theme(view: &mut SortieWindow, forward: bool, cx: &mut Context<SortieWindow>) {
    if let Some(choice) = neighbour(&ThemeChoice::ALL, view.theme_choice(), forward) {
        view.choose_theme(choice, cx);
    }
}
