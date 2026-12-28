use std::path::{Path, PathBuf};

use gpui::{
    App, ClickEvent, Context, Div, EventEmitter, FocusHandle, Focusable, ScrollHandle, Stateful,
    Window, div, prelude::*, px,
};
use sortie_core::db::{self, recent::recent_folders};

use crate::actions::{ConfirmFolderChoice, NextFolderChoice, PreviousFolderChoice};
use crate::controls::key_hint;
use crate::i18n::{Language, Text};
use crate::theme::Palette;

pub const KEY_CONTEXT: &str = "FolderMenu";

const MENU_WIDTH: f32 = 340.0;

const SPACE_AROUND_RECENT: f32 = 200.0;

const MIN_RECENT_HEIGHT: f32 = 60.0;

#[cfg(target_os = "macos")]
const BROWSE_KEY_HINT: &str = "Cmd+O";
#[cfg(not(target_os = "macos"))]
const BROWSE_KEY_HINT: &str = "Ctrl+O";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderChoice {
    Browse,
    ToggleSubfolders,
    Recent(PathBuf),
}

pub struct FolderMenu {
    recent: Option<Vec<PathBuf>>,
    include_subfolders: bool,
    highlight: Option<usize>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<FolderChoice> for FolderMenu {}

impl Focusable for FolderMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FolderMenu {
    pub fn new(
        current: Option<PathBuf>,
        include_subfolders: bool,
        db_path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            let recent = cx
                .background_spawn(
                    async move { load_recent(db_path.as_deref(), current.as_deref()) },
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                this.recent = Some(recent);
                cx.notify();
            });
        })
        .detach();
        Self {
            recent: None,
            include_subfolders,
            highlight: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    pub fn set_include_subfolders(&mut self, include: bool, cx: &mut Context<Self>) {
        self.include_subfolders = include;
        cx.notify();
    }

    fn choices(&self) -> Vec<FolderChoice> {
        [FolderChoice::Browse, FolderChoice::ToggleSubfolders]
            .into_iter()
            .chain(
                self.recent
                    .iter()
                    .flatten()
                    .cloned()
                    .map(FolderChoice::Recent),
            )
            .collect()
    }

    fn move_highlight(&mut self, forward: bool, cx: &mut Context<Self>) {
        let choices = self.choices();
        let last = choices.len() - 1;
        let next = match (self.highlight, forward) {
            (None, true) => 0,
            (None, false) => last,
            (Some(ix), true) if ix >= last => 0,
            (Some(ix), true) => ix + 1,
            (Some(0), false) => last,
            (Some(ix), false) => ix - 1,
        };
        self.highlight = Some(next);
        let fixed = choices.len() - self.recent.as_ref().map_or(0, Vec::len);
        if let Some(recent_ix) = next.checked_sub(fixed) {
            self.scroll.scroll_to_item(recent_ix);
        }
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if let Some(choice) = self
            .highlight
            .and_then(|ix| self.choices().into_iter().nth(ix))
        {
            cx.emit(choice);
        }
    }

    fn row(&self, ix: usize, choice: FolderChoice, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = Palette::current(cx);
        let language = Language::current(cx);
        let row = div()
            .id(("folder-choice", ix))
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|row| row.bg(palette.button_hover))
            .when(self.highlight == Some(ix), |row| row.bg(palette.selection));
        let row = match &choice {
            FolderChoice::Browse => row
                .debug_selector(|| "folder-browse".into())
                .child(check_column(false))
                .child(div().flex_1().child(Text::OpenFolderButton.get(language)))
                .child(key_hint(palette, BROWSE_KEY_HINT)),
            FolderChoice::ToggleSubfolders => row
                .debug_selector(|| "toggle-subfolders".into())
                .child(check_column(self.include_subfolders))
                .child(Text::IncludeSubfolders.get(language)),
            FolderChoice::Recent(folder) => {
                let name = folder_name(folder);
                let selector = format!("recent-folder-{name}");
                row.debug_selector(move || selector)
                    .child(check_column(false))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(name))
                            .children(folder.parent().map(|parent| {
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis_start()
                                    .text_xs()
                                    .text_color(palette.text_muted)
                                    .child(parent.to_string_lossy().into_owned())
                            })),
                    )
            }
        };
        row.on_click(cx.listener(move |_this, _: &ClickEvent, _window, cx| {
            cx.emit(choice.clone());
        }))
    }
}

pub fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .unwrap_or(folder.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn check_column(checked: bool) -> Div {
    div()
        .w(px(16.))
        .flex_none()
        .when(checked, |column| column.child("✓"))
}

fn load_recent(db_path: Option<&Path>, current: Option<&Path>) -> Vec<PathBuf> {
    let Some(db_path) = db_path else {
        return Vec::new();
    };
    db::open(db_path)
        .and_then(|conn| recent_folders(&conn, current))
        .unwrap_or_else(|err| {
            eprintln!("could not load recent folders: {err}");
            Vec::new()
        })
}

impl Render for FolderMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(cx);
        let language = Language::current(cx);
        let mut fixed = Vec::new();
        let mut recent = Vec::new();
        for (ix, choice) in self.choices().into_iter().enumerate() {
            let is_recent = matches!(choice, FolderChoice::Recent(_));
            let row = self.row(ix, choice, cx);
            if is_recent {
                recent.push(row);
            } else {
                fixed.push(row);
            }
        }
        let none_found = self.recent.as_ref().is_some_and(Vec::is_empty);
        let recent_height =
            (window.viewport_size().height - px(SPACE_AROUND_RECENT)).max(px(MIN_RECENT_HEIGHT));
        div()
            .debug_selector(|| "folder-menu".into())
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NextFolderChoice, _window, cx| {
                this.move_highlight(true, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousFolderChoice, _window, cx| {
                this.move_highlight(false, cx);
            }))
            .on_action(cx.listener(|this, _: &ConfirmFolderChoice, _window, cx| {
                this.confirm(cx);
            }))
            .occlude()
            .w(px(MENU_WIDTH))
            .p_1()
            .flex()
            .flex_col()
            .rounded_md()
            .text_sm()
            .text_color(palette.text)
            .bg(palette.dropdown_bg)
            .border_1()
            .border_color(palette.dropdown_border)
            .children(fixed)
            .child(div().h(px(1.)).my_1().bg(palette.divider))
            .child(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(palette.text_muted)
                    .child(Text::RecentFolders.get(language)),
            )
            .when(none_found, |menu| {
                menu.child(
                    div()
                        .debug_selector(|| "no-recent-folders".into())
                        .px_2()
                        .py_1()
                        .text_color(palette.text_muted)
                        .child(Text::NoRecentFolders.get(language)),
                )
            })
            .child(
                div()
                    .id("recent-folders")
                    .flex()
                    .flex_col()
                    .max_h(recent_height)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(recent),
            )
    }
}
