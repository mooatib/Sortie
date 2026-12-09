//! The main window: left panel, viewer and right panel. Owns the scan and save lifecycle.

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    Context, Entity, FocusHandle, Focusable, PathPromptOptions, Subscription, Task, Window, div,
    prelude::*, px, rgb,
};
use sortie_core::db::{self, load::pair_rows, load::states_for, writer::write_changes};
use sortie_core::{
    Change, CivilDate, Decision, Filter, Label, Metadata, Rating, ScanOptions, Session, SortKey,
    SortOrder, keep_items, normalize_tag, read_metadata, scan,
};

use crate::actions::{
    ClearLabel, ExtendDown, ExtendNext, ExtendPrevious, ExtendUp, FitToPanel, FocusTagInput,
    MarkKeep, MarkReject, MarkUndecided, OpenFolder, SelectAll, SelectDown, SelectNext,
    SelectPrevious, SelectUp, SetLabelBlue, SetLabelGreen, SetLabelPurple, SetLabelRed,
    SetLabelYellow, SetRating0, SetRating1, SetRating2, SetRating3, SetRating4, SetRating5,
    ShowProcess, SortByModified, SortByName, SortBySize, SortByType, ToggleGrid, ToggleSubfolders,
    ZoomIn, ZoomOut, ZoomToActual,
};
use crate::file_list::{FileListView, SelectionChanged, ViewMode};
use crate::process_panel::{CloseRequested, ProcessPanel};
use crate::tag_input::{MAX_SUGGESTIONS, TagInput, TagInputEvent};
use crate::viewer::ViewerView;
use crate::{left_panel, right_panel};

/// How long decisions are batched before they are written to the database.
const FLUSH_DELAY: Duration = Duration::from_millis(500);

/// How many files on each side of the selection the viewer decodes in advance.
const PREFETCH_RADIUS: usize = 1;

/// Height of the list strip under the viewer, in logical pixels.
const LIST_STRIP_HEIGHT: f32 = 240.0;

/// Height of the strip when it shows the thumbnail grid: room for two rows of tiles.
const GRID_STRIP_HEIGHT: f32 = 300.0;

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
    /// A short message for the user: a picker failure, a save or load problem.
    notice: Option<String>,
    /// True while the folder picker is open, so a second request is ignored.
    picker_open: bool,
    /// Where decisions are stored. `None` means persistence is off.
    db_path: Option<PathBuf>,
    /// True while a debounced save is waiting to run.
    flush_scheduled: bool,
    list: Entity<FileListView>,
    viewer: Entity<ViewerView>,
    /// The tag text field in the right panel.
    tag_input: Entity<TagInput>,
    /// Metadata of the selected file, with the path it belongs to. `None` while it is loading.
    info: Option<(PathBuf, Metadata)>,
    /// Incremented for every selection. A metadata read from an older selection is dropped.
    info_generation: u64,
    /// The Process preview, while it is open. It covers the other views.
    process: Option<Entity<ProcessPanel>>,
    focus: FocusHandle,
    /// Saves pending decisions when the app quits.
    _quit_hook: Subscription,
    /// Shows the newly selected file whenever the list reports a selection change.
    _selection_hook: Subscription,
    /// Reacts to what the user does in the tag input.
    _tag_input_hook: Subscription,
    /// Refreshes the autocomplete list when the tag input gains focus.
    _tag_focus_hook: Subscription,
}

impl SortieWindow {
    /// Creates the window state and gives keyboard focus to the root.
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        db_path: Option<PathBuf>,
        thumbnail_dir: Option<PathBuf>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        // On quit, write whatever is still waiting for the debounce timer.
        let quit_hook = cx.on_app_quit(|this, cx| {
            let save = this.save_pending(cx);
            async move {
                // The window is going away, so a failure can only go to the terminal.
                if let Some(Err((_, message))) = match save {
                    Some(save) => Some(save.await),
                    None => None,
                } {
                    eprintln!("could not save decisions on quit: {message}");
                }
            }
        });

        let notice = match db_path {
            Some(_) => None,
            None => Some("No data folder found: decisions will not be saved.".to_string()),
        };
        let list = cx.new(|_cx| FileListView::new(thumbnail_dir));
        let viewer = cx.new(|_cx| ViewerView::new());
        let selection_hook = cx.subscribe_in(
            &list,
            window,
            |this, _list, _event: &SelectionChanged, window, cx| {
                this.show_selection(window, cx);
            },
        );
        let tag_input = cx.new(TagInput::new);
        let tag_input_hook = cx.subscribe_in(
            &tag_input,
            window,
            |this, _input, event: &TagInputEvent, window, cx| match event {
                TagInputEvent::NeedsSuggestions => this.refresh_suggestions(cx),
                TagInputEvent::Submitted(text) => this.add_tag(text, cx),
                TagInputEvent::Cancelled => window.focus(&this.focus, cx),
            },
        );
        let tag_focus = tag_input.focus_handle(cx);
        let tag_focus_hook = cx.on_focus(&tag_focus, window, |this, _window, cx| {
            this.refresh_suggestions(cx);
        });
        Self {
            folder: None,
            include_subfolders: false,
            scan_generation: 0,
            scanning: false,
            error_count: 0,
            skipped_symlinks: 0,
            notice,
            db_path,
            flush_scheduled: false,
            picker_open: false,
            list,
            viewer,
            tag_input,
            info: None,
            info_generation: 0,
            process: None,
            focus,
            _quit_hook: quit_hook,
            _selection_hook: selection_hook,
            _tag_input_hook: tag_input_hook,
            _tag_focus_hook: tag_focus_hook,
        }
    }

    /// Opens the Process preview for the files marked Keep, if it is not open already.
    fn show_process(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(root), None) = (self.folder.clone(), &self.process) else {
            return;
        };
        // Dates start as the file's modification time (memory only); the panel reads EXIF
        // dates in the background.
        let items = keep_items(self.list.read(cx).session().rows(), |row| {
            row.entry.modified.and_then(CivilDate::from_system_time)
        });
        let panel = cx.new(|cx| ProcessPanel::new(root, items, cx));
        cx.subscribe_in(
            &panel,
            window,
            |this, _panel, _event: &CloseRequested, window, cx| {
                this.process = None;
                window.focus(&this.focus, cx);
                cx.notify();
            },
        )
        .detach();
        let handle = panel.focus_handle(cx);
        window.focus(&handle, cx);
        self.process = Some(panel);
        cx.notify();
    }

    /// Shows the selected file in the viewer, with its neighbours decoded in advance.
    fn show_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (selected, neighbours) = {
            let list = self.list.read(cx);
            (
                list.selected_entry(),
                list.neighbour_entries(PREFETCH_RADIUS),
            )
        };
        let selected_path = selected.as_ref().map(|entry| entry.path.clone());
        self.viewer.update(cx, |viewer, cx| {
            viewer.show(selected, neighbours, window, cx)
        });
        self.load_info(selected_path, cx);
    }

    /// Reads the metadata of the selected file on a background executor and shows it when ready.
    fn load_info(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        self.info_generation += 1;
        let generation = self.info_generation;
        self.info = None;
        let Some(path) = path else {
            cx.notify();
            return;
        };
        cx.spawn(async move |this, cx| {
            let task_path = path.clone();
            let result = cx
                .background_spawn(async move { read_metadata(&task_path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.info_generation {
                    return;
                }
                // A file that cannot be read shows no metadata; the rest of the panel still works.
                this.info = result.ok().map(|metadata| (path, metadata));
                cx.notify();
            });
        })
        .detach();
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

    /// Sets the decision of the selected file and queues a save.
    fn mark(&mut self, decision: Decision, cx: &mut Context<Self>) {
        let changed = self
            .list
            .update(cx, |list, cx| list.mark_selected(decision, cx));
        if changed {
            self.schedule_save(cx);
        }
    }

    /// Gives every selected file `rating` and queues a save.
    fn set_rating(&mut self, stars: u8, cx: &mut Context<Self>) {
        let Ok(rating) = Rating::new(stars) else {
            return;
        };
        let changed = self.list.update(cx, |list, cx| {
            list.edit_selection(cx, |session, rows| session.set_rating_many(rows, rating))
        });
        self.after_edit(changed, cx);
    }

    /// Gives every selected file the colour `label` and queues a save.
    fn set_label(&mut self, label: Label, cx: &mut Context<Self>) {
        let changed = self.list.update(cx, |list, cx| {
            list.edit_selection(cx, |session, rows| session.set_label_many(rows, label))
        });
        self.after_edit(changed, cx);
    }

    /// Adds the typed tag to every selected file. A name that is empty or too long is
    /// reported to the user and nothing changes.
    fn add_tag(&mut self, text: &str, cx: &mut Context<Self>) {
        let name = match normalize_tag(text) {
            Ok(name) => name,
            Err(error) => {
                self.show_notice(format!("Tag not added: {error}"), cx);
                return;
            }
        };
        let changed = self.list.update(cx, |list, cx| {
            list.edit_selection(cx, |session, rows| {
                // `name` is already normalised, so this cannot fail; 0 would mean "no change".
                session.add_tag_many(rows, &name).unwrap_or(0)
            })
        });
        self.after_edit(changed, cx);
    }

    /// Removes a tag from every selected file that has it.
    pub(crate) fn remove_tag(&mut self, name: &str, cx: &mut Context<Self>) {
        let changed = self.list.update(cx, |list, cx| {
            list.edit_selection(cx, |session, rows| session.remove_tag_many(rows, name))
        });
        self.after_edit(changed, cx);
    }

    /// Queues a save if `changed` files were edited, and redraws.
    fn after_edit(&mut self, changed: usize, cx: &mut Context<Self>) {
        if changed > 0 {
            self.schedule_save(cx);
        }
        self.refresh_suggestions(cx);
        cx.notify();
    }

    /// Recomputes the autocomplete list for what is typed in the tag input. The tags come from
    /// memory (the session), so this does no I/O.
    fn refresh_suggestions(&mut self, cx: &mut Context<Self>) {
        let prefix = self.tag_input.read(cx).text().to_string();
        let suggestions = self
            .list
            .read(cx)
            .session()
            .tag_suggestions(&prefix, MAX_SUGGESTIONS);
        self.tag_input
            .update(cx, |input, cx| input.set_suggestions(suggestions, cx));
    }

    /// Shows only the files that pass `filter` (the default filter shows all of them).
    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| list.set_filter(filter, cx));
    }

    /// Starts a background scan, then loads the stored decisions for the folder.
    ///
    /// Decisions still waiting to be saved are written first, by the same background task,
    /// so the load cannot miss them. The sort the list shows is applied to the new rows.
    fn start_scan(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        // An open preview describes the old folder; drop it rather than leave it stale.
        self.process = None;
        self.scan_generation += 1;
        let generation = self.scan_generation;
        let options = ScanOptions {
            include_subfolders: self.include_subfolders,
        };
        let (key, order) = self.list.read(cx).sort_state();
        let previous_root = self.list.read(cx).session().root().to_path_buf();
        let pending = self.list.update(cx, |list, _| list.take_pending());
        let db_path = self.db_path.clone();
        self.folder = Some(folder.clone());
        self.scanning = true;
        self.notice = None;
        // Clear the previous folder's rows and counts, so none of them show under the new name.
        // `previous_root` and `pending` were taken above, so nothing is lost here.
        self.error_count = 0;
        self.skipped_symlinks = 0;
        self.list.update(cx, |list, cx| {
            list.set_session(Session::new(folder.clone(), Vec::new()), cx)
        });
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_spawn(async move {
                    let mut save_error = None;
                    if let Some(db) = db_path.as_deref().filter(|_| !pending.is_empty())
                        && let Err(message) = save_changes(db, &previous_root, &pending)
                    {
                        save_error = Some(message);
                    }
                    let mut result = scan(&folder, options);
                    let entries = std::mem::take(&mut result.entries);
                    let (loaded, load_error) = states_for(db_path.as_deref(), &folder, &entries);
                    let mut session = Session::new(folder, pair_rows(entries, loaded.states))
                        .with_known_tags(loaded.known_tags);
                    session.sort(key, order);
                    ScanOutcome {
                        session,
                        errors: result.errors.len(),
                        skipped_symlinks: result.skipped_symlinks,
                        notice: save_error
                            .map(|e| format!("Could not save earlier decisions: {e}"))
                            .or_else(|| {
                                load_error.map(|e| format!("Decisions could not be loaded: {e}"))
                            }),
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.apply_scan(generation, outcome, (key, order), cx)
            });
        })
        .detach();
    }

    /// Applies a finished scan, unless a newer scan has started since. `used` is the sort the
    /// scan was ordered with; if the user has changed the sort since, the rows are re-sorted.
    fn apply_scan(
        &mut self,
        generation: u64,
        mut outcome: ScanOutcome,
        used: (SortKey, SortOrder),
        cx: &mut Context<Self>,
    ) {
        if generation != self.scan_generation {
            return;
        }
        self.scanning = false;
        self.error_count = outcome.errors;
        self.skipped_symlinks = outcome.skipped_symlinks;
        self.notice = outcome.notice;
        let current = self.list.read(cx).sort_state();
        if current != used {
            outcome.session.sort(current.0, current.1);
        }
        self.list
            .update(cx, |list, cx| list.set_session(outcome.session, cx));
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

    /// Starts a debounced save. Several decisions within `FLUSH_DELAY` share one write.
    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        if self.flush_scheduled || self.db_path.is_none() {
            return;
        }
        self.flush_scheduled = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLUSH_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.flush_scheduled = false;
                if let Some(save) = this.save_pending(cx) {
                    this.finish_save(save, cx);
                }
            });
        })
        .detach();
    }

    /// Takes the queued changes and starts writing them in the background. The task returns
    /// the changes back on failure, so they are not lost.
    fn save_pending(&mut self, cx: &mut Context<Self>) -> Option<Task<SaveResult>> {
        let db_path = self.db_path.clone()?;
        let (changes, root) = self.list.update(cx, |list, _| {
            let changes = list.take_pending();
            (changes, list.session().root().to_path_buf())
        });
        if changes.is_empty() {
            return None;
        }
        Some(cx.background_spawn(async move {
            save_changes(&db_path, &root, &changes).map_err(|message| (changes, message))
        }))
    }

    /// Waits for a save and, if it failed, puts its changes back and tells the user.
    fn finish_save(&mut self, save: Task<SaveResult>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            if let Err((changes, message)) = save.await {
                let _ = this.update(cx, |this, cx| {
                    this.list
                        .update(cx, |list, _| list.restore_pending(changes));
                    this.show_notice(format!("Could not save changes: {message}"), cx);
                });
            }
        })
        .detach();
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

/// What a background scan hands back to the window.
struct ScanOutcome {
    session: Session,
    errors: usize,
    skipped_symlinks: usize,
    notice: Option<String>,
}

/// `Ok` when saved; `Err` carries the changes back with a message.
type SaveResult = Result<(), (Vec<Change>, String)>;

/// Opens the database and writes `changes` for `root`. Messages are plain text for the UI.
fn save_changes(
    db_path: &std::path::Path,
    root: &std::path::Path,
    changes: &[Change],
) -> Result<(), String> {
    let mut conn = db::open(db_path).map_err(|e| e.to_string())?;
    write_changes(&mut conn, root, changes).map_err(|e| e.to_string())
}

impl Render for SortieWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (selected, summary) = {
            let list = self.list.read(cx);
            (list.selected().cloned(), list.selection_summary())
        };
        // Only show metadata that belongs to the file that is selected now.
        let info = self
            .info
            .as_ref()
            .filter(|(path, _)| selected.as_ref().is_some_and(|row| &row.entry.path == path))
            .map(|(_, metadata)| metadata);
        let strip_height = match self.list.read(cx).view_mode() {
            ViewMode::List => LIST_STRIP_HEIGHT,
            ViewMode::Grid => GRID_STRIP_HEIGHT,
        };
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
            .on_action(cx.listener(|this, _: &ShowProcess, window, cx| {
                this.show_process(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSubfolders, _window, cx| {
                this.toggle_subfolders(cx);
            }))
            .on_action(cx.listener(|this, _: &SelectNext, _window, cx| {
                this.list.update(cx, |list, cx| list.select_next(cx));
            }))
            .on_action(cx.listener(|this, _: &SelectDown, _window, cx| {
                this.list.update(cx, |list, cx| list.select_down(cx));
            }))
            .on_action(cx.listener(|this, _: &SelectUp, _window, cx| {
                this.list.update(cx, |list, cx| list.select_up(cx));
            }))
            .on_action(cx.listener(|this, _: &ToggleGrid, _window, cx| {
                this.list.update(cx, |list, cx| list.toggle_view_mode(cx));
            }))
            .on_action(cx.listener(|this, _: &SelectPrevious, _window, cx| {
                this.list.update(cx, |list, cx| list.select_previous(cx));
            }))
            .on_action(cx.listener(|this, _: &ExtendDown, _window, cx| {
                this.list.update(cx, |list, cx| list.extend_down(cx));
            }))
            .on_action(cx.listener(|this, _: &ExtendUp, _window, cx| {
                this.list.update(cx, |list, cx| list.extend_up(cx));
            }))
            .on_action(cx.listener(|this, _: &ExtendNext, _window, cx| {
                this.list.update(cx, |list, cx| list.extend_next(cx));
            }))
            .on_action(cx.listener(|this, _: &ExtendPrevious, _window, cx| {
                this.list.update(cx, |list, cx| list.extend_previous(cx));
            }))
            .on_action(cx.listener(|this, _: &SelectAll, _window, cx| {
                this.list.update(cx, |list, cx| list.select_all(cx));
            }))
            .on_action(cx.listener(|this, _: &SetRating0, _window, cx| this.set_rating(0, cx)))
            .on_action(cx.listener(|this, _: &SetRating1, _window, cx| this.set_rating(1, cx)))
            .on_action(cx.listener(|this, _: &SetRating2, _window, cx| this.set_rating(2, cx)))
            .on_action(cx.listener(|this, _: &SetRating3, _window, cx| this.set_rating(3, cx)))
            .on_action(cx.listener(|this, _: &SetRating4, _window, cx| this.set_rating(4, cx)))
            .on_action(cx.listener(|this, _: &SetRating5, _window, cx| this.set_rating(5, cx)))
            .on_action(cx.listener(|this, _: &SetLabelRed, _window, cx| {
                this.set_label(Label::Red, cx);
            }))
            .on_action(cx.listener(|this, _: &SetLabelYellow, _window, cx| {
                this.set_label(Label::Yellow, cx);
            }))
            .on_action(cx.listener(|this, _: &SetLabelGreen, _window, cx| {
                this.set_label(Label::Green, cx);
            }))
            .on_action(cx.listener(|this, _: &SetLabelBlue, _window, cx| {
                this.set_label(Label::Blue, cx);
            }))
            .on_action(cx.listener(|this, _: &SetLabelPurple, _window, cx| {
                this.set_label(Label::Purple, cx);
            }))
            .on_action(cx.listener(|this, _: &ClearLabel, _window, cx| {
                this.set_label(Label::None, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusTagInput, window, cx| {
                let handle = this.tag_input.focus_handle(cx);
                window.focus(&handle, cx);
            }))
            .on_action(cx.listener(|this, _: &MarkKeep, _window, cx| {
                this.mark(Decision::Keep, cx);
            }))
            .on_action(cx.listener(|this, _: &MarkReject, _window, cx| {
                this.mark(Decision::Reject, cx);
            }))
            .on_action(cx.listener(|this, _: &MarkUndecided, _window, cx| {
                this.mark(Decision::Undecided, cx);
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
            .on_action(cx.listener(|this, _: &ZoomToActual, _window, cx| {
                this.viewer
                    .update(cx, |viewer, cx| viewer.zoom_to_actual(cx));
            }))
            .on_action(cx.listener(|this, _: &FitToPanel, _window, cx| {
                this.viewer.update(cx, |viewer, cx| viewer.fit_to_panel(cx));
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| {
                this.viewer
                    .update(cx, |viewer, cx| viewer.zoom_in(window, cx));
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.viewer
                    .update(cx, |viewer, cx| viewer.zoom_out(window, cx));
            }))
            .child(left_panel::render(self, cx))
            // The viewer takes the rest of the column; the list runs as a strip below it.
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().flex_1().min_h_0().child(self.viewer.clone()))
                    .child(
                        div()
                            .h(px(strip_height))
                            .w_full()
                            .border_t_1()
                            .border_color(rgb(0x333333))
                            .child(self.list.clone()),
                    ),
            )
            .child(right_panel::render(
                selected,
                summary,
                info,
                &self.tag_input,
                cx,
            ))
            .children(self.process.clone())
    }
}
