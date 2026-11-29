//! The main window: left panel, viewer and right panel. Owns the scan lifecycle.

use std::path::PathBuf;

use gpui::{Context, Entity, FocusHandle, PathPromptOptions, Window, div, prelude::*, rgb};
use sortie_core::sort::{SortOrder, sort_entries};
use sortie_core::{ScanOptions, ScanResult, SortKey, scan};

use crate::actions::{
    OpenFolder, SelectNext, SelectPrevious, SortByModified, SortByName, SortBySize, SortByType,
    ToggleSubfolders,
};
use crate::file_list::FileListView;
use crate::{left_panel, right_panel};

/// Root view of the main window. Three columns; the viewer takes the remaining width.
pub struct SortieWindow {
    /// The folder currently shown, if one was picked.
    folder: Option<PathBuf>,
    /// Whether the scan descends into subfolders.
    include_subfolders: bool,
    /// Incremented for every scan. A scan result from an older generation is dropped.
    scan_generation: u64,
    /// True while a scan is running in the background.
    scanning: bool,
    /// Number of unreadable items in the last scan.
    error_count: usize,
    /// Number of symlinks skipped in the last scan.
    skipped_symlinks: usize,
    /// A short message for the user, such as a picker failure.
    notice: Option<String>,
    /// True while the folder picker is open, so a second request is ignored.
    picker_open: bool,
    list: Entity<FileListView>,
    focus: FocusHandle,
}

impl SortieWindow {
    /// Creates the window state and gives keyboard focus to the root.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            folder: None,
            include_subfolders: false,
            scan_generation: 0,
            scanning: false,
            error_count: 0,
            skipped_symlinks: 0,
            notice: None,
            picker_open: false,
            list: cx.new(|_cx| FileListView::new()),
            focus,
        }
    }

    /// Asks the user for a folder and scans it.
    pub fn open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker_open {
            return;
        }
        self.picker_open = true;
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = picked.await;
            let _ = this.update(cx, |this, _cx| this.picker_open = false);
            let folder = match answer {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => None, // The user cancelled.
                Ok(Err(err)) => {
                    let message = format!("Could not open the folder picker: {err}");
                    let _ = this.update(cx, |this, cx| this.show_notice(message, cx));
                    return;
                }
                Err(_) => return, // The picker was dropped before it answered.
            };
            if let Some(folder) = folder {
                let _ = this.update(cx, |this, cx| this.start_scan(folder, cx));
            }
        })
        .detach();
    }

    /// Scans `folder` directly, without the picker (used when a path is given on the command line).
    pub fn open_path(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.start_scan(folder, cx);
    }

    /// Flips "include subfolders" and rescans the current folder, if there is one.
    pub fn toggle_subfolders(&mut self, cx: &mut Context<Self>) {
        self.include_subfolders = !self.include_subfolders;
        if let Some(folder) = self.folder.clone() {
            self.start_scan(folder, cx);
        } else {
            cx.notify();
        }
    }

    /// Starts a background scan. Sorting also happens on the background thread, using the
    /// sort the list currently shows.
    fn start_scan(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.scan_generation += 1;
        let generation = self.scan_generation;
        let options = ScanOptions {
            include_subfolders: self.include_subfolders,
        };
        let (key, order) = self.list.read(cx).sort_state();
        self.folder = Some(folder.clone());
        self.scanning = true;
        self.notice = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let mut result: ScanResult = scan(&folder, options);
                    sort_entries(&mut result.entries, key, order);
                    result
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.apply_scan(generation, result, (key, order), cx)
            });
        })
        .detach();
    }

    /// Applies a finished scan, unless a newer scan has started since. `used` is the sort the
    /// scan was ordered with; if the user has changed the sort since, the rows are re-sorted.
    fn apply_scan(
        &mut self,
        generation: u64,
        mut result: ScanResult,
        used: (SortKey, SortOrder),
        cx: &mut Context<Self>,
    ) {
        if generation != self.scan_generation {
            return;
        }
        self.scanning = false;
        self.error_count = result.errors.len();
        self.skipped_symlinks = result.skipped_symlinks;
        let current = self.list.read(cx).sort_state();
        if current != used {
            sort_entries(&mut result.entries, current.0, current.1);
        }
        self.list
            .update(cx, |list, cx| list.set_entries(result.entries, cx));
        cx.notify();
    }

    fn show_notice(&mut self, message: String, cx: &mut Context<Self>) {
        self.notice = Some(message);
        cx.notify();
    }

    /// Sorts the list by `key`. Used by the sort actions.
    fn sort_by(&mut self, key: SortKey, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| list.sort_by(key, cx));
    }

    pub(crate) fn folder(&self) -> Option<&PathBuf> {
        self.folder.as_ref()
    }

    pub(crate) fn include_subfolders(&self) -> bool {
        self.include_subfolders
    }

    pub(crate) fn scanning(&self) -> bool {
        self.scanning
    }

    pub(crate) fn error_count(&self) -> usize {
        self.error_count
    }

    pub(crate) fn skipped_symlinks(&self) -> usize {
        self.skipped_symlinks
    }

    pub(crate) fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub(crate) fn list(&self) -> &Entity<FileListView> {
        &self.list
    }
}

impl Render for SortieWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.list.read(cx).selected_entry().cloned();
        div()
            .id("sortie-window")
            .key_context("SortieWindow")
            .track_focus(&self.focus)
            .flex()
            .flex_row()
            .size_full()
            .bg(rgb(0x1e1e1e))
            .text_color(rgb(0xdddddd))
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| {
                this.open_folder(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSubfolders, _window, cx| {
                this.toggle_subfolders(cx);
            }))
            .on_action(cx.listener(|this, _: &SelectNext, _window, cx| {
                this.list.update(cx, |list, cx| list.select_next(cx));
            }))
            .on_action(cx.listener(|this, _: &SelectPrevious, _window, cx| {
                this.list.update(cx, |list, cx| list.select_previous(cx));
            }))
            .on_action(cx.listener(|this, _: &SortByName, _window, cx| {
                this.sort_by(SortKey::Name, cx);
            }))
            .on_action(cx.listener(|this, _: &SortBySize, _window, cx| {
                this.sort_by(SortKey::Size, cx);
            }))
            .on_action(cx.listener(|this, _: &SortByType, _window, cx| {
                this.sort_by(SortKey::Type, cx);
            }))
            .on_action(cx.listener(|this, _: &SortByModified, _window, cx| {
                this.sort_by(SortKey::Modified, cx);
            }))
            .child(left_panel::render(self, cx))
            .child(div().flex_1().h_full().min_w_0().child(self.list.clone()))
            .child(right_panel::render(selected.as_ref()))
    }
}
