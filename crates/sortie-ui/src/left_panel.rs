//! Left column: folder picker, subfolder toggle, decision filter, counters and messages.

use gpui::{ClickEvent, Context, Div, Stateful, div, prelude::*, px, rgb};
use sortie_core::format::format_size;
use sortie_core::{Decision, Filter};

use crate::workspace::SortieWindow;

/// Draws the left column from the window state.
pub fn render(view: &SortieWindow, cx: &mut Context<SortieWindow>) -> impl IntoElement {
    let list = view.list().read(cx);
    let counters = list.session().counters();
    let total_size: u64 = list.session().rows().iter().map(|r| r.entry.size).sum();
    let filter = list.filter();

    let folder_label = match view.folder() {
        Some(folder) => folder.display().to_string(),
        None => "No folder open".to_string(),
    };
    let status = if view.scanning() {
        "Scanning…".to_string()
    } else {
        let count = counters.total;
        format!(
            "{count} {}, {}",
            plural(count, "file", "files"),
            format_size(total_size)
        )
    };

    div()
        .w(px(260.))
        .h_full()
        .flex()
        .flex_col()
        .gap_3()
        .p_3()
        .border_r_1()
        .border_color(rgb(0x333333))
        .child(button("open-folder", "Open folder…").on_click(cx.listener(
            |this, _: &ClickEvent, window, cx| {
                this.open_folder(window, cx);
            },
        )))
        .child(
            button(
                "toggle-subfolders",
                checkbox_label(view.include_subfolders()),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.toggle_subfolders(cx);
            })),
        )
        .child(
            div()
                .text_sm()
                .text_color(rgb(0x999999))
                .child(folder_label),
        )
        .child(div().child(status))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .text_sm()
                .child(format!("Keep: {}", counters.kept))
                .child(format!("Reject: {}", counters.rejected))
                .child(format!("Undecided: {}", counters.undecided)),
        )
        .child(filter_bar(filter, cx))
        .when(view.error_count() > 0, |panel| {
            panel.child(div().text_sm().text_color(rgb(0xe0a040)).child(format!(
                "{} {} could not be read",
                view.error_count(),
                plural(view.error_count(), "item", "items")
            )))
        })
        .when(view.skipped_symlinks() > 0, |panel| {
            panel.child(div().text_sm().text_color(rgb(0x999999)).child(format!(
                "{} {} skipped",
                view.skipped_symlinks(),
                plural(view.skipped_symlinks(), "symlink", "symlinks")
            )))
        })
        .when_some(view.notice(), |panel, notice| {
            panel.child(
                div()
                    .text_sm()
                    .text_color(rgb(0xe06060))
                    .child(notice.to_string()),
            )
        })
}

/// Picks the singular or plural noun for `count`.
fn plural<'a>(count: usize, singular: &'a str, many: &'a str) -> &'a str {
    if count == 1 { singular } else { many }
}

/// One button per filter; the active one is highlighted.
fn filter_bar(active: Filter, cx: &mut Context<SortieWindow>) -> Div {
    let choices = [
        ("filter-all", "All", Filter::All),
        ("filter-keep", "Keep", Filter::Only(Decision::Keep)),
        ("filter-reject", "Reject", Filter::Only(Decision::Reject)),
        (
            "filter-undecided",
            "Undecided",
            Filter::Only(Decision::Undecided),
        ),
    ];
    let mut bar = div().flex().flex_col().gap_1();
    for (id, label, filter) in choices {
        let is_active = active == filter;
        let item = button(id, label)
            .when(is_active, |item| item.bg(rgb(0x2d4f7c)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.set_filter(filter, cx);
            }));
        bar = bar.child(item);
    }
    bar
}

fn checkbox_label(checked: bool) -> String {
    let mark = if checked { "x" } else { " " };
    format!("[{mark}] Include subfolders")
}

/// A plain clickable box. No component library: see CLAUDE.md.
fn button(id: &'static str, label: impl Into<String>) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_2()
        .rounded_md()
        .bg(rgb(0x2d2d2d))
        .cursor_pointer()
        .hover(|b| b.bg(rgb(0x3a3a3a)))
        .child(label.into())
}
