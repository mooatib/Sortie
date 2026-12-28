use gpui::{ClickEvent, Context, Div, Stateful, deferred, div, prelude::*, px, relative};
use sortie_core::{Counters, Decision, Filter};

use crate::controls::{button, key_hint, primary_button};
use crate::file_list::ViewMode;
use crate::folder_menu::folder_name;
use crate::i18n::{Language, Text, fill, plural};
use crate::theme::{Mode, Palette};
use crate::workspace::SortieWindow;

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
        return bar
            .child(div().flex_1())
            .child(theme_button(cx))
            .child(help_button(cx));
    }
    let decided = counters.kept + counters.rejected > 0;
    bar.child(progress(counters, &filter, view.scanning(), cx))
        .child(div().flex_1())
        .child(filter_button(view.filters_open(), &filter, cx))
        .child(view_switch(mode, cx))
        .child(theme_button(cx))
        .child(help_button(cx))
        .child(process_button(decided, cx))
}

fn process_button(decided: bool, cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let base = if decided {
        primary_button(palette, "open-process")
    } else {
        button(palette, "open-process", false)
    };
    base.debug_selector(|| "open-process".into())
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
        .max_w(px(220.))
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
        .flex()
        .flex_col()
        .gap_1()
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
                .h(px(3.))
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
        .child(Text::Filter.get(language))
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
    div()
        .flex()
        .flex_row()
        .gap_1()
        .children(choices.map(|(id, text, choice)| {
            button(palette, id, mode == choice)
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

fn theme_button(cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let language = Language::current(cx);
    let text = match Mode::current(cx) {
        Mode::Light => Text::ThemeDark,
        Mode::Dark => Text::ThemeLight,
    };
    button(palette, "toggle-theme", false)
        .debug_selector(|| "toggle-theme".into())
        .child(text.get(language))
        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
            this.toggle_theme(cx);
        }))
}

fn help_button(cx: &mut Context<SortieWindow>) -> Stateful<Div> {
    button(Palette::current(cx), "open-help", false)
        .debug_selector(|| "open-help".into())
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
    if errors == 0 && symlinks == 0 && view.notice().is_none() {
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
        .when_some(view.notice(), |row, notice| {
            row.child(div().text_color(palette.error).child(notice.to_string()))
        })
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
