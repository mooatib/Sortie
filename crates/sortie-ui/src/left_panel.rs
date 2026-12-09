//! Left column: folder picker, subfolder toggle, decision filter, counters and messages.

use gpui::{ClickEvent, Context, Div, ElementId, Stateful, div, prelude::*, px, rgb};
use sortie_core::format::format_size;
use sortie_core::{Decision, Filter, Label, Rating};

use crate::workspace::SortieWindow;

/// Draws the left column from the window state.
pub fn render(view: &SortieWindow, cx: &mut Context<SortieWindow>) -> impl IntoElement {
    let list = view.list().read(cx);
    let counters = list.session().counters();
    let total_size: u64 = list.session().rows().iter().map(|r| r.entry.size).sum();
    // Cloned because `filter_section` needs `cx` mutably (for click listeners) while `list`
    // still borrows `cx` immutably; an owned copy ends that borrow.
    let filter = list.filter().clone();
    let tags = list.session().tags_in_use();
    let shown = list.visible_count();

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
        .child(filter_section(&filter, &tags, shown, counters.total, cx))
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

/// Most tags the picker lists, so a folder with hundreds of tags does not overflow the panel.
const MAX_TAG_CHOICES: usize = 8;

/// The whole filter section: one row of buttons per filter part, plus a clear button and the
/// "N of M" count while a filter is active. Each button changes one part and keeps the rest.
fn filter_section(
    filter: &Filter,
    tags: &[String],
    shown: usize,
    total: usize,
    cx: &mut Context<SortieWindow>,
) -> Div {
    let mut section = div().flex().flex_col().gap_1().child(heading("Filter"));

    // Decision.
    let mut decisions = row_box().child(choice(
        ("filter-decision", 0),
        "All",
        filter.decision.is_none(),
        filter.clone().with_decision(None),
        cx,
    ));
    for (ix, (label, decision)) in [
        ("Keep", Decision::Keep),
        ("Reject", Decision::Reject),
        ("Undecided", Decision::Undecided),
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

    // Minimum rating.
    let mut ratings = row_box().child(small_label("Rating"));
    for stars in 0..=Rating::MAX {
        let rating = Rating::new(stars).unwrap_or_default();
        let text = if stars == 0 {
            "Any".to_string()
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

    // Colour label: Any, None (unlabelled only), then the colours.
    let mut labels = row_box().child(small_label("Label")).child(choice(
        ("filter-label", 0),
        "Any",
        filter.label.is_none(),
        filter.clone().with_label(None),
        cx,
    ));
    for (ix, label) in std::iter::once(Label::None)
        .chain(Label::COLOURS)
        .enumerate()
    {
        let text = if label == Label::None {
            "None"
        } else {
            // Short names keep six buttons on one line. `chars().next()` is safe for any name.
            label
                .name()
                .get(..label.name().chars().next().map_or(0, char::len_utf8))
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

    // Tags: Any, then the most used ones. The active tag is always listed.
    let mut tag_row = row_box().child(small_label("Tag")).child(choice(
        ("filter-tag", 0),
        "Any",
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
    // The active tag is always shown, even if this folder has no file with it.
    if let Some(active) = filter.tag.as_deref()
        && !listed.iter().any(|name| is_active_name(name))
    {
        listed.push(active.to_string());
    }
    for name in listed {
        // Key the element on the tag, not its position, so ids stay put when counts reorder.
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
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0x999999))
                    .child(format!("{shown} of {total} files")),
            )
            .child(
                button("filter-clear", "Clear filters").on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.set_filter(Filter::default(), cx);
                    },
                )),
            );
    }
    section
}

/// A stable numeric id for a tag's button (hash of its case-insensitive key).
fn tag_element_id(name: &str) -> usize {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    sortie_core::tags::tag_key(name).hash(&mut hasher);
    // Truncating on 32-bit targets is fine: it is only an element id.
    hasher.finish() as usize
}

/// A wrapping row of small controls.
fn row_box() -> Div {
    div().flex().flex_wrap().items_center().gap_1()
}

fn heading(text: &'static str) -> Div {
    div().text_sm().text_color(rgb(0x999999)).child(text)
}

fn small_label(text: &'static str) -> Div {
    div().text_xs().text_color(rgb(0x999999)).child(text)
}

/// One small button that replaces the window's filter with `next` when clicked. `next` is owned
/// by the click closure (`move`), because the closure outlives this function call.
fn choice(
    id: (&'static str, usize),
    text: impl Into<String>,
    active: bool,
    next: Filter,
    cx: &mut Context<SortieWindow>,
) -> Stateful<Div> {
    button(id, text)
        .px_2()
        .py_1()
        .text_sm()
        .when(active, |item| item.bg(rgb(0x2d4f7c)))
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            this.set_filter(next.clone(), cx);
        }))
}

fn checkbox_label(checked: bool) -> String {
    let mark = if checked { "x" } else { " " };
    format!("[{mark}] Include subfolders")
}

/// A plain clickable box. No component library: see CLAUDE.md.
fn button(id: impl Into<ElementId>, label: impl Into<String>) -> Stateful<Div> {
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
