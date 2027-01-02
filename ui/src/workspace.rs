use std::future::{Future, poll_fn};
use std::path::PathBuf;
use std::pin::Pin;
use std::task::Poll;
use std::time::{Duration, SystemTime};

use gpui::{
    BackgroundExecutor, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, FutureExt,
    MouseButton, PathPromptOptions, Subscription, Task, Window, WindowAppearance, div, prelude::*,
    px,
};
use sortie_core::db::{
    self, DbError, load::pair_rows, load::states_for, recent::record_opened,
    settings::load_settings, settings::save_settings, writer::write_changes,
};
use sortie_core::{CancelFlag, InstanceLock, recover_interrupted};
use sortie_core::{
    Change, CivilDate, Decision, Filter, Label, Metadata, Rating, ScanOptions, Session, Setting,
    Settings, ShortcutChange, Shortcuts, SortKey, SortOrder, ThemeChoice, TrackedSettings,
    keep_items, normalize_tag, read_metadata, reject_items, scan, with_newer,
};

use crate::actions::{
    ClearLabel, CloseShortcutHelp, ExtendDown, ExtendNext, ExtendPrevious, ExtendUp, FitToPanel,
    FocusTagInput, MarkKeep, MarkReject, MarkUndecided, OpenFolder, OpenPhoto, SelectAll,
    SelectDown, SelectNext, SelectPrevious, SelectUp, SetLabelBlue, SetLabelGreen, SetLabelPurple,
    SetLabelRed, SetLabelYellow, SetRating0, SetRating1, SetRating2, SetRating3, SetRating4,
    SetRating5, ShowProcess, ShowSettings, SortByModified, SortByName, SortBySize, SortByType,
    ToggleFolderMenu, ToggleGrid, ToggleShortcutHelp, ToggleSubfolders, UndoEdit, ZoomIn, ZoomOut,
    ZoomToActual,
};
use crate::controls::primary_button;
use crate::file_list::{FILMSTRIP_HEIGHT, FileListView, SelectionChanged, ViewMode};
use crate::folder_menu::{FolderChoice, FolderMenu};
use crate::i18n::{Language, Text, fill};
use crate::process_panel::{CloseRequested, ProcessPanel, SourcesChanged};
use crate::settings_screen::SettingsScreen;
use crate::shortcut_help;
use crate::shortcuts::use_shortcuts;
use crate::tag_input::{MAX_SUGGESTIONS, TagInput, TagInputEvent};
use crate::theme::{Mode, Palette};
use crate::viewer::ViewerView;
use crate::{decision_bar, filter_row, right_panel, settings_screen, top_bar};

const FLUSH_DELAY: Duration = Duration::from_millis(500);

const PRELOAD_LIMIT: Duration = Duration::from_millis(500);

const PREFETCH_RADIUS: usize = 1;

pub struct SortieWindow {
    folder: Option<PathBuf>,
    include_subfolders: bool,
    scan_generation: u64,
    scan_cancel: CancelFlag,
    scanning: bool,
    error_count: usize,
    skipped_symlinks: usize,
    notice: Option<String>,
    picker_open: bool,
    db_path: Option<PathBuf>,
    database_starting: bool,
    flush_scheduled: bool,
    settings: TrackedSettings,
    system_mode: Mode,
    settings_write: Option<Task<Result<(), FailedSave>>>,
    storage_notice: Option<String>,
    list: Entity<FileListView>,
    viewer: Entity<ViewerView>,
    tag_input: Entity<TagInput>,
    info: Option<(PathBuf, Metadata)>,
    info_generation: u64,
    pub(crate) process: Option<Entity<ProcessPanel>>,
    pub(crate) shortcut_help: bool,
    folder_menu: Option<Entity<FolderMenu>>,
    filters_open: bool,
    details_open: bool,
    shortcut_help_focus: FocusHandle,
    settings_open: bool,
    pub(crate) settings_screen: SettingsScreen,
    focus: FocusHandle,
    _appearance_hook: Subscription,
    _activation_hook: Subscription,
    _quit_hook: Subscription,
    _instance_lock: Option<InstanceLock>,
    _selection_hook: Subscription,
    _tag_input_hook: Subscription,
    _tag_focus_hook: Subscription,
}

impl SortieWindow {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        db_path: Option<PathBuf>,
        thumbnail_dir: Option<PathBuf>,
    ) -> Self {
        let settings = TrackedSettings::default();
        let system_mode = Mode::from_appearance(window.appearance());
        cx.set_global(Mode::resolve(settings.current().theme, system_mode));
        let appearance_hook = cx.observe_window_appearance(window, |this, window, cx| {
            this.system_appearance_changed(window.appearance(), cx);
        });
        let activation_hook = cx.observe_window_activation(window, |this, _window, _cx| {
            this.settings_screen.release_confirm();
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let quit_hook = cx.on_app_quit(|this, cx| {
            let save = this.save_pending(cx);
            let settings = this.save_settings_on_quit(cx);
            async move {
                if let Err(message) = settings.await {
                    eprintln!("could not save settings on quit: {message}");
                }
                if let Some(Err((_, message))) = match save {
                    Some(save) => Some(save.await),
                    None => None,
                } {
                    eprintln!("could not save decisions on quit: {message}");
                }
            }
        });

        if let Some(path) = db_path.clone() {
            cx.spawn(async move |this, cx| {
                let database = path.clone();
                let (lock, settings) = cx
                    .background_spawn(async move { prepare_database(&database) })
                    .await;
                let holds_lock = lock.is_some();
                let started = this.update(cx, |this, cx| this.finish_startup(lock, settings, cx));
                if holds_lock && started.is_ok() {
                    cx.background_spawn(async move { recover_database(&path) })
                        .await;
                }
            })
            .detach();
        }

        let storage_notice = match db_path {
            Some(_) => None,
            None => Some(Text::NoDataFolder.get(Language::current(cx)).to_string()),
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
            scan_cancel: CancelFlag::new(),
            scanning: false,
            error_count: 0,
            skipped_symlinks: 0,
            notice: None,
            database_starting: db_path.is_some(),
            db_path,
            flush_scheduled: false,
            settings,
            system_mode,
            settings_write: None,
            storage_notice,
            picker_open: false,
            list,
            viewer,
            tag_input,
            info: None,
            info_generation: 0,
            process: None,
            shortcut_help: false,
            folder_menu: None,
            filters_open: false,
            details_open: false,
            shortcut_help_focus: cx.focus_handle(),
            settings_open: false,
            settings_screen: SettingsScreen::new(cx),
            focus,
            _appearance_hook: appearance_hook,
            _activation_hook: activation_hook,
            _quit_hook: quit_hook,
            _instance_lock: None,
            _selection_hook: selection_hook,
            _tag_input_hook: tag_input_hook,
            _tag_focus_hook: tag_focus_hook,
        }
    }

    pub(crate) fn show_process(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(root), None) = (self.folder.clone(), &self.process) else {
            return;
        };
        self.clear_overlays();
        let rows = self.list.read(cx).session().rows();
        let items = keep_items(rows, |row| {
            row.entry.modified.and_then(CivilDate::from_system_time)
        });
        let rejects = reject_items(rows, |row| {
            row.entry.modified.and_then(CivilDate::from_system_time)
        });
        let db_path = self.db_path.clone();
        let panel = cx.new(|cx| ProcessPanel::new(root, items, rejects, db_path, cx));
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
        cx.subscribe(&panel, |this, _panel, _event: &SourcesChanged, cx| {
            if let Some(folder) = this.folder.clone() {
                this.scan(folder, cx);
            }
        })
        .detach();
        let handle = panel.focus_handle(cx);
        window.focus(&handle, cx);
        self.process = Some(panel);
        cx.notify();
    }

    pub(crate) fn toggle_shortcut_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shortcut_help {
            self.close_shortcut_help(window, cx);
        } else {
            self.clear_overlays();
            self.shortcut_help = true;
            window.focus(&self.shortcut_help_focus, cx);
            cx.notify();
        }
    }

    fn close_shortcut_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shortcut_help {
            return;
        }
        self.shortcut_help = false;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn clear_overlays(&mut self) {
        self.shortcut_help = false;
        self.settings_open = false;
        self.folder_menu = None;
    }

    pub(crate) fn show_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.process.is_some() {
            return;
        }
        self.clear_overlays();
        self.settings_open = true;
        self.settings_screen.open(window, cx);
        cx.notify();
    }

    pub(crate) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings_open {
            return;
        }
        self.settings_open = false;
        window.focus(&self.focus, cx);
        cx.notify();
    }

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
                this.info = result.ok().map(|metadata| (path, metadata));
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker_open {
            return;
        }
        self.close_folder_menu(window, cx);
        self.picker_open = true;
        let language = Language::current(cx);
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(Text::OpenFolder.get(language).into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = picked.await;
            let _ = this.update(cx, |this, _cx| this.picker_open = false);
            let folder = match answer {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => None,
                Ok(Err(err)) => {
                    let message = fill(
                        Text::FolderPickerFailed.get(language),
                        &[("error", &err.to_string())],
                    );
                    let _ = this.update(cx, |this, cx| this.show_notice(message, cx));
                    return;
                }
                Err(_) => return,
            };
            if let Some(folder) = folder {
                let _ = this.update(cx, |this, cx| this.start_scan(folder, cx));
            }
        })
        .detach();
    }

    pub fn open_path(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.start_scan(folder, cx);
    }

    pub fn toggle_subfolders(&mut self, cx: &mut Context<Self>) {
        self.include_subfolders = !self.include_subfolders;
        let include = self.include_subfolders;
        if let Some(menu) = &self.folder_menu {
            menu.update(cx, |menu, cx| menu.set_include_subfolders(include, cx));
        }
        if let Some(folder) = self.folder.clone() {
            self.start_scan(folder, cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn toggle_folder_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder_menu.is_some() {
            self.close_folder_menu(window, cx);
            return;
        }
        let folder = self.folder.clone();
        let include = self.include_subfolders;
        let db_path = self.db_path.clone();
        let menu = cx.new(|cx| FolderMenu::new(folder, include, db_path, cx));
        cx.subscribe_in(
            &menu,
            window,
            |this, _menu, choice: &FolderChoice, window, cx| match choice {
                FolderChoice::Browse => this.open_folder(window, cx),
                FolderChoice::ToggleSubfolders => this.toggle_subfolders(cx),
                FolderChoice::Recent(folder) => {
                    this.close_folder_menu(window, cx);
                    this.open_path(folder.clone(), cx);
                }
            },
        )
        .detach();
        let handle = menu.focus_handle(cx);
        window.focus(&handle, cx);
        self.folder_menu = Some(menu);
        cx.notify();
    }

    fn close_folder_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder_menu.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    pub(crate) fn toggle_filters(&mut self, cx: &mut Context<Self>) {
        self.filters_open = !self.filters_open;
        cx.notify();
    }

    pub(crate) fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.details_open = !self.details_open;
        cx.notify();
    }

    pub(crate) fn choose_theme(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
        self.settings.change(Setting::Theme(choice));
        self.apply_theme(cx);
        self.save_settings(cx);
        cx.notify();
    }

    pub(crate) fn change_shortcut(&mut self, change: ShortcutChange, cx: &mut Context<Self>) {
        self.settings.change(Setting::Shortcut(change));
        self.shortcuts_changed(cx);
    }

    pub(crate) fn reset_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.settings.reset_shortcuts();
        self.shortcuts_changed(cx);
    }

    fn shortcuts_changed(&mut self, cx: &mut Context<Self>) {
        use_shortcuts(self.shortcuts(), cx);
        self.save_settings(cx);
        cx.notify();
    }

    pub(crate) fn system_appearance_changed(
        &mut self,
        appearance: WindowAppearance,
        cx: &mut Context<Self>,
    ) {
        self.system_mode = Mode::from_appearance(appearance);
        self.apply_theme(cx);
    }

    fn apply_theme(&mut self, cx: &mut Context<Self>) {
        let mode = Mode::resolve(self.settings.current().theme, self.system_mode);
        if mode != Mode::current(cx) {
            cx.set_global(mode);
            cx.notify();
        }
    }

    pub fn use_preloaded_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        self.settings.finish_loading(settings);
        self.apply_theme(cx);
        use_shortcuts(self.shortcuts(), cx);
    }

    pub(crate) fn set_view_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        self.list
            .update(cx, |list, cx| list.set_view_mode(mode, cx));
        cx.notify();
    }

    fn zoom(&mut self, closer: bool, window: &mut Window, cx: &mut Context<Self>) {
        match (self.list.read(cx).view_mode(), closer) {
            (ViewMode::Photo, true) => self
                .viewer
                .update(cx, |viewer, cx| viewer.zoom_in(window, cx)),
            (ViewMode::Photo, false) => self
                .viewer
                .update(cx, |viewer, cx| viewer.zoom_out(window, cx)),
            (ViewMode::Grid, true) => self.list.update(cx, |list, cx| list.enlarge_tiles(cx)),
            (ViewMode::Grid, false) => self.list.update(cx, |list, cx| list.shrink_tiles(cx)),
            (ViewMode::List, _) => {}
        }
    }

    pub(crate) fn mark(&mut self, decision: Decision, cx: &mut Context<Self>) {
        let changed = self
            .list
            .update(cx, |list, cx| list.mark_selected(decision, cx));
        if changed {
            self.schedule_save(cx);
        }
    }

    pub(crate) fn set_rating(&mut self, stars: u8, cx: &mut Context<Self>) {
        let Ok(rating) = Rating::new(stars) else {
            return;
        };
        let changed = self
            .list
            .update(cx, |list, cx| list.rate_selected(rating, cx));
        self.after_edit(usize::from(changed), cx);
    }

    pub(crate) fn set_label(&mut self, label: Label, cx: &mut Context<Self>) {
        let changed = self.list.update(cx, |list, cx| {
            list.edit_selection(cx, |session, rows| session.set_label_many(rows, label))
        });
        self.after_edit(changed, cx);
    }

    fn add_tag(&mut self, text: &str, cx: &mut Context<Self>) {
        let name = match normalize_tag(text) {
            Ok(name) => name,
            Err(error) => {
                let message = fill(
                    Text::TagNotAdded.get(Language::current(cx)),
                    &[("error", &error.to_string())],
                );
                self.show_notice(message, cx);
                return;
            }
        };
        let changed = self.list.update(cx, |list, cx| {
            list.edit_selection(cx, |session, rows| {
                session.add_tag_many(rows, &name).unwrap_or(0)
            })
        });
        self.after_edit(changed, cx);
    }

    pub(crate) fn remove_tag(&mut self, name: &str, cx: &mut Context<Self>) {
        let changed = self.list.update(cx, |list, cx| {
            list.edit_selection(cx, |session, rows| session.remove_tag_many(rows, name))
        });
        self.after_edit(changed, cx);
    }

    fn undo_edit(&mut self, cx: &mut Context<Self>) {
        let changed = self.list.update(cx, |list, cx| list.undo_edit(cx));
        self.after_edit(usize::from(changed), cx);
    }

    fn after_edit(&mut self, changed: usize, cx: &mut Context<Self>) {
        if changed > 0 {
            self.schedule_save(cx);
        }
        self.refresh_suggestions(cx);
        cx.notify();
    }

    fn refresh_suggestions(&mut self, cx: &mut Context<Self>) {
        let prefix = self.tag_input.read(cx).text().to_string();
        let suggestions = if prefix.trim().is_empty() {
            Vec::new()
        } else {
            self.list
                .read(cx)
                .session()
                .tag_suggestions(&prefix, MAX_SUGGESTIONS)
        };
        self.tag_input
            .update(cx, |input, cx| input.set_suggestions(suggestions, cx));
    }

    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| list.set_filter(filter, cx));
    }

    fn start_scan(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.process = None;
        self.scan(folder, cx);
    }

    fn finish_startup(
        &mut self,
        lock: Option<InstanceLock>,
        settings: Result<Settings, String>,
        cx: &mut Context<Self>,
    ) {
        self._instance_lock = lock;
        self.database_starting = false;
        match settings {
            Ok(settings) => self.settings.finish_loading(settings),
            Err(message) => {
                self.storage_notice = Some(fill(
                    Text::SettingsNotLoaded.get(Language::current(cx)),
                    &[("error", message.as_str())],
                ));
            }
        }
        self.apply_theme(cx);
        use_shortcuts(self.shortcuts(), cx);
        cx.notify();
        self.save_settings(cx);
        if let Some(folder) = self.folder.clone() {
            self.scan(folder, cx);
        }
    }

    fn scan(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if self.database_starting {
            self.folder = Some(folder);
            self.scanning = true;
            cx.notify();
            return;
        }
        self.scan_cancel.cancel();
        self.scan_cancel = CancelFlag::new();
        let cancel = self.scan_cancel.clone();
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
        self.error_count = 0;
        self.skipped_symlinks = 0;
        self.list.update(cx, |list, cx| {
            list.set_session(Session::new(folder.clone(), Vec::new()), cx)
        });
        cx.notify();

        let language = Language::current(cx);
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_spawn(async move {
                    let mut save_error = None;
                    if let Some(db) = db_path.as_deref().filter(|_| !pending.is_empty())
                        && let Err(message) = save_changes(db, &previous_root, &pending)
                    {
                        save_error = Some(message);
                    }
                    if let Some(db) = db_path.as_deref()
                        && let Err(message) = remember_folder(db, &folder)
                    {
                        eprintln!("could not remember the opened folder: {message}");
                    }
                    let mut result = scan(&folder, options, &cancel);
                    if result.cancelled {
                        return ScanOutcome {
                            session: Session::new(folder, Vec::new()),
                            errors: 0,
                            skipped_symlinks: 0,
                            notice: None,
                        };
                    }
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
                            .map(|e| {
                                fill(
                                    Text::SaveEarlierFailed.get(language),
                                    &[("error", e.as_str())],
                                )
                            })
                            .or_else(|| {
                                load_error.map(|e| {
                                    fill(
                                        Text::DecisionsNotLoaded.get(language),
                                        &[("error", &e.to_string())],
                                    )
                                })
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

    fn apply_scan(
        &mut self,
        generation: u64,
        outcome: ScanOutcome,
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
        if let Some(panel) = self.process.clone() {
            let rows = outcome.session.rows();
            let items = keep_items(rows, |row| {
                row.entry.modified.and_then(CivilDate::from_system_time)
            });
            let rejects = reject_items(rows, |row| {
                row.entry.modified.and_then(CivilDate::from_system_time)
            });
            panel.update(cx, |panel, cx| panel.set_items(items, rejects, cx));
        }
        self.list.update(cx, |list, cx| {
            list.set_session(outcome.session, cx);
            if current != used {
                list.resort(cx);
            }
        });
        cx.notify();
    }

    fn show_notice(&mut self, message: String, cx: &mut Context<Self>) {
        self.notice = Some(message);
        cx.notify();
    }

    fn sort_by(&mut self, key: SortKey, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| list.sort_by(key, cx));
    }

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

    fn finish_save(&mut self, save: Task<SaveResult>, cx: &mut Context<Self>) {
        let language = Language::current(cx);
        cx.spawn(async move |this, cx| {
            if let Err((changes, message)) = save.await {
                let _ = this.update(cx, |this, cx| {
                    this.list
                        .update(cx, |list, _| list.restore_pending(changes));
                    let notice = fill(
                        Text::SaveChangesFailed.get(language),
                        &[("error", message.as_str())],
                    );
                    this.show_notice(notice, cx);
                });
            }
        })
        .detach();
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        if self.database_starting || self.settings_write.is_some() {
            return;
        }
        let Some(db_path) = self.db_path.clone() else {
            return;
        };
        let unsaved = self.settings.take_unsaved();
        if unsaved.is_empty() {
            return;
        }
        self.settings_write =
            Some(cx.background_spawn(async move { store_settings(&db_path, unsaved) }));
        cx.spawn(async move |this, cx| {
            let finished = poll_fn(|task_cx| {
                this.update(cx, |this, _| match &mut this.settings_write {
                    Some(write) => Pin::new(write).poll(task_cx).map(Some),
                    None => Poll::Ready(None),
                })
                .unwrap_or(Poll::Ready(None))
            })
            .await;
            if let Some(result) = finished {
                let _ = this.update(cx, |this, cx| this.finish_settings_write(result, cx));
            }
        })
        .detach();
    }

    fn finish_settings_write(&mut self, result: Result<(), FailedSave>, cx: &mut Context<Self>) {
        self.settings_write = None;
        let changed_during_write = self.settings.has_unsaved();
        self.storage_notice = result.err().map(|failed| {
            self.settings.save_failed(failed.settings);
            fill(
                Text::SaveSettingsFailed.get(Language::current(cx)),
                &[("error", failed.message.as_str())],
            )
        });
        cx.notify();
        if changed_during_write {
            self.save_settings(cx);
        }
    }

    fn save_settings_on_quit(&mut self, cx: &mut Context<Self>) -> Task<Result<(), String>> {
        let Some(db_path) = self.db_path.clone() else {
            return Task::ready(Ok(()));
        };
        let in_flight = self.settings_write.take();
        let unsaved = self.settings.take_unsaved();
        cx.background_spawn(async move {
            let failed = match in_flight {
                Some(write) => write.await.err().map(|failed| failed.settings),
                None => None,
            };
            let unsaved = with_newer(failed.unwrap_or_default(), unsaved);
            if unsaved.is_empty() {
                return Ok(());
            }
            store_settings(&db_path, unsaved).map_err(|failed| failed.message)
        })
    }

    pub(crate) fn folder(&self) -> Option<&PathBuf> {
        self.folder.as_ref()
    }

    pub(crate) fn folder_menu(&self) -> Option<&Entity<FolderMenu>> {
        self.folder_menu.as_ref()
    }

    pub(crate) fn scanning(&self) -> bool {
        self.scanning
    }

    pub(crate) fn filters_open(&self) -> bool {
        self.filters_open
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

    pub(crate) fn notices(&self) -> impl Iterator<Item = &str> {
        self.notice().into_iter().chain(self.storage_notice())
    }

    pub(crate) fn storage_notice(&self) -> Option<&str> {
        self.storage_notice.as_deref()
    }

    pub(crate) fn theme_choice(&self) -> ThemeChoice {
        self.settings.current().theme
    }

    pub(crate) fn shortcuts(&self) -> &Shortcuts {
        &self.settings.current().shortcuts
    }

    #[cfg(test)]
    pub(crate) fn tag_input(&self) -> &Entity<TagInput> {
        &self.tag_input
    }

    pub(crate) fn list(&self) -> &Entity<FileListView> {
        &self.list
    }
}

struct ScanOutcome {
    session: Session,
    errors: usize,
    skipped_symlinks: usize,
    notice: Option<String>,
}

type SaveResult = Result<(), (Vec<Change>, String)>;

fn prepare_database(db_path: &std::path::Path) -> (Option<InstanceLock>, Result<Settings, String>) {
    let lock = InstanceLock::try_acquire(db_path).unwrap_or_else(|err| {
        eprintln!("could not take the instance lock: {err}");
        None
    });
    (lock, read_settings(db_path))
}

fn read_settings(db_path: &std::path::Path) -> Result<Settings, String> {
    db::open(db_path)
        .and_then(|conn| load_settings(&conn))
        .map_err(|err| err.to_string())
}

pub async fn preload_settings(db_path: PathBuf, executor: &BackgroundExecutor) -> Option<Settings> {
    let read = executor.spawn(async move { read_settings(&db_path).ok() });
    within_preload_limit(read, executor).await
}

pub(crate) async fn within_preload_limit(
    read: impl Future<Output = Option<Settings>>,
    executor: &BackgroundExecutor,
) -> Option<Settings> {
    read.with_timeout(PRELOAD_LIMIT, executor)
        .await
        .ok()
        .flatten()
}

struct FailedSave {
    settings: Vec<Setting>,
    message: String,
}

fn store_settings(db_path: &std::path::Path, changed: Vec<Setting>) -> Result<(), FailedSave> {
    write_settings(db_path, &changed).map_err(|err| FailedSave {
        settings: changed,
        message: err.to_string(),
    })
}

fn write_settings(db_path: &std::path::Path, changed: &[Setting]) -> Result<(), DbError> {
    let mut conn = db::open(db_path)?;
    save_settings(&mut conn, changed)
}

fn recover_database(db_path: &std::path::Path) {
    let recovered = db::open(db_path)
        .map_err(|err| err.to_string())
        .and_then(|conn| recover_interrupted(&conn).map_err(|err| err.to_string()));
    if let Err(message) = recovered {
        eprintln!("could not recover interrupted runs: {message}");
    }
}

fn save_changes(
    db_path: &std::path::Path,
    root: &std::path::Path,
    changes: &[Change],
) -> Result<(), String> {
    let mut conn = db::open(db_path).map_err(|e| e.to_string())?;
    write_changes(&mut conn, root, changes).map_err(|e| e.to_string())
}

fn remember_folder(db_path: &std::path::Path, folder: &std::path::Path) -> Result<(), DbError> {
    let conn = db::open(db_path)?;
    record_opened(&conn, folder, SystemTime::now())
}

impl SortieWindow {
    fn folder_menu_backdrop(&self, cx: &mut Context<Self>) -> Div {
        div().absolute().size_full().occlude().on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _event, window, cx| {
                this.close_folder_menu(window, cx);
                cx.stop_propagation();
            }),
        )
    }

    fn welcome(&self, cx: &mut Context<Self>) -> Div {
        let palette = Palette::current(cx);
        let language = Language::current(cx);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(palette.well_bg)
            .child(div().text_xl().child(Text::WelcomeTitle.get(language)))
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_color(palette.text_muted)
                    .child(Text::WelcomeHint.get(language)),
            )
            .child(
                primary_button(palette, "welcome-open")
                    .debug_selector(|| "welcome-open".into())
                    .px_4()
                    .py_2()
                    .text_base()
                    .child(Text::OpenFolderButton.get(language))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_folder(window, cx);
                    })),
            )
    }

    fn photo_place(&self, cx: &Context<Self>) -> Option<String> {
        let language = Language::current(cx);
        let list = self.list.read(cx);
        let position = list.position()? + 1;
        let zoom = match self.viewer.read(cx).zoom_percent() {
            Some(percent) => format!("{percent}%"),
            None => Text::ZoomFit.get(language).to_string(),
        };
        let place = fill(
            Text::PhotoPosition.get(language),
            &[
                ("position", &position.to_string()),
                ("total", &list.visible_count().to_string()),
            ],
        );
        Some(format!("{place} · {zoom}"))
    }

    fn photo(&self, cx: &mut Context<Self>) -> Div {
        let palette = Palette::current(cx);
        let language = Language::current(cx);
        let mark = match self.list.read(cx).selected().map(|row| row.decision) {
            Some(Decision::Keep) => Some((Text::DecisionKeep, palette.decision_keep)),
            Some(Decision::Reject) => Some((Text::DecisionReject, palette.decision_reject)),
            Some(Decision::Undecided) | None => None,
        };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.viewer.clone())
            .children(mark.map(|(text, color)| {
                photo_note(palette)
                    .left_2()
                    .text_color(color)
                    .child(text.get(language))
            }))
            .children(self.photo_place(cx).map(|place| {
                photo_note(palette)
                    .right_2()
                    .text_color(palette.text_muted)
                    .child(place)
            }))
    }

    fn browser(&self, cx: &mut Context<Self>) -> Div {
        let palette = Palette::current(cx);
        let (selected, summary, mode) = {
            let list = self.list.read(cx);
            (
                list.selected().cloned(),
                list.selection_summary(),
                list.view_mode(),
            )
        };
        let info = self
            .info
            .as_ref()
            .filter(|(path, _)| selected.as_ref().is_some_and(|row| &row.entry.path == path))
            .map(|(_, metadata)| metadata);
        let centre = div().flex_1().h_full().min_w_0().flex().flex_col();
        let bar = decision_bar::render(&summary, cx);
        let centre = match mode {
            ViewMode::Photo => centre.child(self.photo(cx)).child(bar).child(
                div()
                    .h(px(FILMSTRIP_HEIGHT))
                    .w_full()
                    .flex_none()
                    .border_t_1()
                    .border_color(palette.divider)
                    .child(self.list.clone()),
            ),
            ViewMode::Grid | ViewMode::List => centre
                .child(div().flex_1().min_h_0().child(self.list.clone()))
                .child(bar),
        };
        let details_open = self.details_open;
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            .child(centre)
            .children(selected.map(|row| {
                right_panel::render(&row, &summary, info, details_open, &self.tag_input, cx)
            }))
    }
}

fn photo_note(palette: Palette) -> Div {
    div()
        .absolute()
        .top_2()
        .px_2()
        .py_1()
        .rounded_md()
        .text_sm()
        .bg(palette.overlay_bg)
}

impl Render for SortieWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(cx);
        div()
            .id("sortie-window")
            .key_context("SortieWindow")
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .bg(palette.root_bg)
            .text_color(palette.text)
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| {
                this.open_folder(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowProcess, window, cx| {
                this.show_process(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowSettings, window, cx| {
                this.show_settings(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleShortcutHelp, window, cx| {
                this.toggle_shortcut_help(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseShortcutHelp, window, cx| {
                this.close_shortcut_help(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSubfolders, _window, cx| {
                this.toggle_subfolders(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleFolderMenu, window, cx| {
                this.toggle_folder_menu(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenPhoto, _window, cx| {
                this.set_view_mode(ViewMode::Photo, cx);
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
                if this.list.read(cx).selected().is_some() {
                    let handle = this.tag_input.focus_handle(cx);
                    window.focus(&handle, cx);
                }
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
            .on_action(cx.listener(|this, _: &UndoEdit, _window, cx| this.undo_edit(cx)))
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
                this.zoom(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.zoom(false, window, cx);
            }))
            .child(top_bar::render(self, cx))
            .when(self.folder.is_some() && self.filters_open, |root| {
                root.child(filter_row::render(self, cx))
            })
            .children(top_bar::notices(self, cx))
            .child(match self.folder {
                Some(_) => self.browser(cx),
                None => self.welcome(cx),
            })
            .when(self.folder_menu.is_some(), |root| {
                root.child(self.folder_menu_backdrop(cx))
            })
            .children(self.process.clone())
            .when(self.settings_open, |root| {
                root.child(settings_screen::render(self, window, cx))
            })
            .when(self.shortcut_help, |root| {
                root.child(shortcut_help::overlay(&self.shortcut_help_focus, cx))
            })
    }
}
