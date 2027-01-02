use gpui::{ClickEvent, Context, Div, Stateful, deferred, div, prelude::*, px, relative};
use sortie_core::{Counters, Decision, Filter};

use crate::controls::{button, hint, key_hint, primary_button, quiet_button, segment, segments};
use crate::file_list::ViewMode;
use crate::folder_menu::folder_name;
use crate::i18n::{Language, Text, fill, plural};
use crate::theme::Palette;
use crate::workspace::SortieWindow;

const CONTROL_HEIGHT: f32 = 40.0;

const PROGRESS_BAR_HEIGHT: f32 = 4.0;

const FOLDER_MAX_WIDTH: f32 = 240.0;

const OPTION_ICON_SIZE: f32 = 14.0;

const SLIDER_KNOB_SIZE: f32 = 4.0;

const SLIDER_TRACK_HEIGHT: f32 = 1.0;

const SLIDER_KNOB_POSITIONS: [f32; 3] = [0.6, 0.15, 0.45];

pub fn render(view: &SortieWindow, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let list = view.list().read(cx);
    let counters = list.session().counters();
    let filter = list.filter().clone();
    let mode = list.view_mode();
    let bar = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .flex_none()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(palette.divider)
        .child(folder_button(view, cx));
    if view.folder().is_none() {
        return bar.child(options(cx).ml_auto());
    }
    let decided = counters.kept + counters.rejected > 0;
    bar.child(
        cluster()
            .gap_2()
            .child(progress(counters, &filter, view.scanning(), cx))
            .child(filter_button(view.filters_open(), &filter, cx)),
    )
    .child(
        cluster()
            .ml_auto()
            .gap_3()
            .child(view_switch(mode, cx))
            .child(process_button(decided, cx))
            .child(separator(Palette::current(cx)))
            .child(options(cx)),
    )
}

fn cluster() -> Div {
    div().flex().flex_row().flex_none().items_center()
}

fn separator(palette: Palette) -> Div {
    div()
        .flex_none()
        .w(px(1.))
        .h(px(CONTROL_HEIGHT / 2.))
        .bg(palette.divider)
}

fn options(cx: &mut Context<SortieWindow>) -> Div {
    cluster()
        .gap_1()
        .child(theme_button(cx))
        .child(settings_button(cx))
        .child(help_button(cx))
}

fn process_button(decided: bool, cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let base = if decided {
        primary_button(palette, "open-process")
    } else {
        button(palette, "open-process", false)
    };
    base.debug_selector(|| "open-process".into())
        .h(px(CONTROL_HEIGHT))
        .px_4()
        .child(Text::ProcessButton.get(Language::current(cx)))
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.show_process(window, cx);
        }))
}

fn folder_button(view: &SortieWindow, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let label = match view.folder() {
        Some(folder) => folder_name(folder),
        None => Text::OpenFolder.get(Language::current(cx)).to_string(),
    };
    let menu = view.folder_menu().cloned();
    let trigger = button(palette, "folder-menu-button", menu.is_some())
        .debug_selector(|| "folder-menu-button".into())
        .h(px(CONTROL_HEIGHT))
        .px_3()
        .max_w(px(FOLDER_MAX_WIDTH))
        .child(div().min_w_0().truncate().child(label))
        .child(
            div()
                .flex_none()
                .text_xs()
                .text_color(palette.text_muted)
                .child("▼"),
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.toggle_folder_menu(window, cx);
        }));
    div().relative().flex_none().child(trigger).children(
        menu.map(|menu| deferred(div().absolute().top_full().left_0().mt_1().child(menu))),
    )
}

fn progress(
    counters: Counters,
    filter: &Filter,
    scanning: bool,
    cx: &mut Context<SortieWindow>,
) -> Div {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    if scanning {
        return div()
            .text_sm()
            .text_color(palette.text_muted)
            .child(Text::Scanning.get(language));
    }
    let share = |count: usize| relative(count as f32 / counters.total.max(1) as f32);
    let choices = [
        (
            "count-all",
            Text::FilterAll,
            counters.total,
            None,
            palette.text,
        ),
        (
            "count-keep",
            Text::DecisionKeep,
            counters.kept,
            Some(Decision::Keep),
            palette.decision_keep,
        ),
        (
            "count-reject",
            Text::DecisionReject,
            counters.rejected,
            Some(Decision::Reject),
            palette.decision_reject,
        ),
        (
            "count-undecided",
            Text::DecisionUndecided,
            counters.undecided,
            Some(Decision::Undecided),
            palette.text,
        ),
    ];
    div()
        .debug_selector(|| "progress".into())
        .flex()
        .flex_col()
        .justify_between()
        .h(px(CONTROL_HEIGHT))
        .child(div().flex().flex_row().gap_1().children(choices.map(
            |(id, text, count, decision, color)| {
                let next = filter.clone().with_decision(decision);
                button(palette, id, filter.decision == decision)
                    .debug_selector(|| id.to_string())
                    .text_color(color)
                    .child(format!("{} {count}", text.get(language)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.set_filter(next.clone(), cx);
                    }))
            },
        )))
        .child(
            div()
                .flex()
                .flex_row()
                .w_full()
                .h(px(PROGRESS_BAR_HEIGHT))
                .bg(palette.divider)
                .child(
                    div()
                        .h_full()
                        .w(share(counters.kept))
                        .bg(palette.decision_keep),
                )
                .child(
                    div()
                        .h_full()
                        .w(share(counters.rejected))
                        .bg(palette.decision_reject),
                ),
        )
}

fn filter_button(open: bool, filter: &Filter, cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let extra = filter.clone().with_decision(None).is_active();
    button(palette, "toggle-filters", open || extra)
        .debug_selector(|| "toggle-filters".into())
        .h(px(CONTROL_HEIGHT))
        .px_3()
        .child(Text::Filter.get(language))
        .child(
            div()
                .text_xs()
                .text_color(palette.text_muted)
                .child(if open { "▲" } else { "▼" }),
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
            this.toggle_filters(cx);
        }))
}

fn view_switch(mode: ViewMode, cx: &mut Context<SortieWindow>) -> Div {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let choices = [
        ("view-photo", Text::ViewPhoto, ViewMode::Photo),
        ("view-grid", Text::ViewGrid, ViewMode::Grid),
        ("view-list", Text::ViewList, ViewMode::List),
    ];
    segments(palette)
        .h(px(CONTROL_HEIGHT))
        .children(choices.map(|(id, text, choice)| {
            segment(palette, id, mode == choice)
                .debug_selector(|| id.to_string())
                .child(text.get(language))
                .when(choice == ViewMode::Grid, |b| {
                    b.child(key_hint(palette, "G"))
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.set_view_mode(choice, cx);
                }))
        }))
}

fn option_button(palette: Palette, id: &'static str) -> Stateful<Div> {
    quiet_button(palette, id)
        .debug_selector(|| id.to_string())
        .size(px(CONTROL_HEIGHT))
        .justify_center()
}

fn theme_icon(palette: Palette) -> Div {
    div()
        .flex()
        .flex_row()
        .size(px(OPTION_ICON_SIZE))
        .rounded_full()
        .border_1()
        .border_color(palette.text)
        .child(
            div()
                .h_full()
                .w(relative(0.5))
                .rounded_l_full()
                .bg(palette.text),
        )
}

fn theme_button(cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    option_button(palette, "toggle-theme")
        .tooltip(hint(Text::SwitchTheme.get(language)))
        .child(theme_icon(palette))
        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
            this.toggle_theme(cx);
        }))
}

fn settings_icon(palette: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .justify_between()
        .size(px(OPTION_ICON_SIZE))
        .children(SLIDER_KNOB_POSITIONS.map(|position| {
            div()
                .relative()
                .flex()
                .items_center()
                .w_full()
                .h(px(SLIDER_KNOB_SIZE))
                .child(div().w_full().h(px(SLIDER_TRACK_HEIGHT)).bg(palette.text))
                .child(
                    div()
                        .absolute()
                        .left(relative(position))
                        .size(px(SLIDER_KNOB_SIZE))
                        .rounded_full()
                        .bg(palette.text),
                )
        }))
}

fn settings_button(cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    let palette = Palette::current(cx);
    option_button(palette, "open-settings")
        .tooltip(hint(Text::SettingsTitle.get(Language::current(cx))))
        .child(settings_icon(palette))
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.show_settings(window, cx);
        }))
}

fn help_button(cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    option_button(Palette::current(cx), "open-help")
        .tooltip(hint(Text::ShortcutsTitle.get(Language::current(cx))))
        .child("?")
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.toggle_shortcut_help(window, cx);
        }))
}

pub fn notices(view: &SortieWindow, cx: &mut Context<SortieWindow>) -> Option<Div> {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let errors = view.error_count();
    let symlinks = view.skipped_symlinks();
    if errors == 0 && symlinks == 0 && view.notices().next().is_none() {
        return None;
    }
    let row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .flex_none()
        .gap_4()
        .px_3()
        .py_1()
        .text_sm()
        .border_b_1()
        .border_color(palette.divider)
        .children(
            view.notices()
                .map(|notice| div().text_color(palette.error).child(notice.to_string())),
        )
        .when(errors > 0, |row| {
            row.child(div().text_color(palette.warning_unread).child(fill(
                Text::UnreadItems.get(language),
                &[
                    ("count", &errors.to_string()),
                    (
                        "item",
                        plural(errors, Text::ItemOne, Text::ItemMany, language),
                    ),
                ],
            )))
        })
        .when(symlinks > 0, |row| {
            row.child(div().text_color(palette.text_muted).child(fill(
                Text::SkippedSymlinks.get(language),
                &[
                    ("count", &symlinks.to_string()),
                    (
                        "symlink",
                        plural(symlinks, Text::SymlinkOne, Text::SymlinkMany, language),
                    ),
                ],
            )))
        });
    Some(row)
}
