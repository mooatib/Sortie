use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, TryRecvError, channel};
use std::time::Duration;

use gpui::{
    ClickEvent, Context, Div, ElementId, EventEmitter, FocusHandle, Focusable, Hsla,
    PathPromptOptions, Stateful, Window, div, prelude::*, px, uniform_list,
};
use sortie_core::db;
use sortie_core::{
    Anchor, CancelFlag, CivilDate, DestinationGroup, FolderPattern, Journal, OpKind, OperationPlan,
    OutputSettings, PatternInput, PlanError, PlanItem, PlanPreview, PlannedOp, PreviewRow,
    Progress, RunReport, SkipReason, Skipped, Strategy, Trash, UndoReport, build_plan, execute,
    path_within, read_metadata, sweep_backups, undo_run,
};

use crate::actions::{CloseProcess, RunProcess, UndoLastRun};
use crate::controls::{
    UNAVAILABLE_OPACITY, button, check_column, checkbox, menu_row, primary_button,
};
use crate::i18n::{Language, Text, fill, plural};
use crate::shortcuts::close_label;
use crate::theme::Palette;
use crate::trash::TrashHandle;

pub const KEY_CONTEXT: &str = "ProcessPanel";

const ROW_HEIGHT: f32 = 24.0;

const SETTINGS_WIDTH: f32 = 300.0;

const PROBLEMS_MAX_HEIGHT: f32 = 160.0;

const ERRORS_MAX_HEIGHT: f32 = 140.0;

const MAX_SKIPPED_SHOWN: usize = 200;

const PRESETS: [(Text, &str); 5] = [
    (Text::PresetDateTag, FolderPattern::DEFAULT_TEXT),
    (Text::PresetDate, "{year}/{month}-{day}"),
    (Text::PresetYmd, "{year}-{month}-{day}"),
    (Text::Tag, "{tag}"),
    (Text::PresetNone, ""),
];

const BACKUPS_DIR: &str = "sidecar-backups";

const POLL_INTERVAL: Duration = Duration::from_millis(100);

const MAX_ERRORS_SHOWN: usize = 200;

enum RunStatus {
    Idle,
    Running {
        cancel: CancelFlag,
        progress: Option<Progress>,
        strategy: Strategy,
    },
    Finished {
        report: RunReport,
        strategy: Strategy,
    },
    Failed(String),
}

enum UndoStatus {
    Idle,
    Working,
    Done(UndoReport),
    Failed(String),
}

enum RunMessage {
    Progress(Progress),
    Finished(Result<RunReport, String>),
}

fn backups_dir(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join(BACKUPS_DIR)
}

fn run_copy(
    db_path: &Path,
    plan: &OperationPlan,
    cancel: &CancelFlag,
    sender: &Sender<RunMessage>,
    language: Language,
    trash: &dyn Trash,
) -> Result<RunReport, String> {
    let conn = db::open(db_path).map_err(|err| err.to_string())?;
    let backups = backups_dir(db_path);
    std::fs::create_dir_all(&backups).map_err(|err| {
        fill(
            Text::CannotCreate.get(language),
            &[
                ("path", &backups.display().to_string()),
                ("error", &err.to_string()),
            ],
        )
    })?;
    let report = execute(plan, &conn, trash, &backups, cancel, &mut |progress| {
        let _ = sender.send(RunMessage::Progress(progress));
    })
    .map_err(|err| err.to_string())?;
    let _ = sweep_backups(&conn, &backups, trash);
    Ok(report)
}

fn undo_last(db_path: &Path, run_id: i64, trash: &dyn Trash) -> Result<UndoReport, String> {
    let conn = db::open(db_path).map_err(|err| err.to_string())?;
    let report = undo_run(run_id, &conn, trash).map_err(|err| err.to_string())?;
    let _ = sweep_backups(&conn, &backups_dir(db_path), trash);
    Ok(report)
}

fn find_undoable_run(db_path: &Path) -> Option<i64> {
    let conn = db::open(db_path).ok()?;
    Journal::new(&conn).last_undoable_run().ok().flatten()
}

pub struct CloseRequested;

pub struct SourcesChanged;

pub struct ProcessPanel {
    root: PathBuf,
    items: Vec<PlanItem>,
    rejects: Vec<PlanItem>,
    dates_ready: bool,
    settings: OutputSettings,
    preset: usize,
    picker_open: bool,
    plan: Option<Result<OperationPlan, PlanError>>,
    preview: PlanPreview,
    generation: u64,
    notice: Option<String>,
    db_path: Option<PathBuf>,
    run: RunStatus,
    undo: UndoStatus,
    undo_target: Option<i64>,
    plan_consumed: bool,
    sources_moved: bool,
    items_epoch: u64,
    focus: FocusHandle,
}

impl EventEmitter<CloseRequested> for ProcessPanel {}

impl EventEmitter<SourcesChanged> for ProcessPanel {}

impl Focusable for ProcessPanel {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ProcessPanel {
    pub fn new(
        root: PathBuf,
        items: Vec<PlanItem>,
        rejects: Vec<PlanItem>,
        db_path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Self {
        let panel = Self {
            root,
            items,
            rejects,
            dates_ready: false,
            settings: OutputSettings::default(),
            preset: 0,
            picker_open: false,
            plan: None,
            preview: PlanPreview::default(),
            generation: 0,
            notice: None,
            db_path,
            run: RunStatus::Idle,
            undo: UndoStatus::Idle,
            undo_target: None,
            plan_consumed: false,
            sources_moved: false,
            items_epoch: 0,
            focus: cx.focus_handle(),
        };
        panel.load_dates(cx);
        panel.refresh_undo_target(cx);
        panel
    }

    pub fn set_items(
        &mut self,
        items: Vec<PlanItem>,
        rejects: Vec<PlanItem>,
        cx: &mut Context<Self>,
    ) {
        self.items = items;
        self.rejects = rejects;
        self.items_epoch += 1;
        self.dates_ready = false;
        self.generation += 1;
        self.plan = None;
        self.plan_consumed = false;
        self.sources_moved = false;
        self.load_dates(cx);
        cx.notify();
    }

    fn load_dates(&self, cx: &mut Context<Self>) {
        let mut items = self.items.clone();
        let epoch = self.items_epoch;
        cx.spawn(async move |this, cx| {
            let items = cx
                .background_spawn(async move {
                    for item in &mut items {
                        let exif = read_metadata(&item.path)
                            .ok()
                            .and_then(|meta| meta.capture_time)
                            .and_then(|text| CivilDate::from_exif(&text));
                        if exif.is_some() {
                            item.date = exif;
                        }
                    }
                    items
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if epoch != this.items_epoch {
                    return;
                }
                this.items = items;
                this.dates_ready = true;
                this.replan(cx);
            });
        })
        .detach();
    }

    fn replan(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.plan_consumed = false;
        let generation = self.generation;
        self.plan = None;
        cx.notify();
        if !self.dates_ready {
            return;
        }
        let items = self.items.clone();
        let rejects = self.rejects.clone();
        let root = self.root.clone();
        let settings = self.settings.clone();
        cx.spawn(async move |this, cx| {
            let (plan, preview) = cx
                .background_spawn(async move {
                    let plan = build_plan(&items, &rejects, &root, &settings);
                    let target = match settings.strategy {
                        Strategy::Copy | Strategy::Move => settings.target.as_deref(),
                        Strategy::OrganizeInPlace => None,
                    };
                    let preview = plan
                        .as_ref()
                        .map(|plan| PlanPreview::new(&plan.operations, &root, target))
                        .unwrap_or_default();
                    (plan, preview)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if generation == this.generation {
                    this.plan = Some(plan);
                    this.preview = preview;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    #[cfg(test)]
    pub(crate) fn finished_head(&self, language: Language) -> Option<String> {
        match &self.run {
            RunStatus::Finished { report, strategy } => {
                Some(past_word(*strategy, report.done, language).to_string())
            }
            _ => None,
        }
    }

    pub(crate) fn busy(&self) -> bool {
        matches!(self.run, RunStatus::Running { .. }) || matches!(self.undo, UndoStatus::Working)
    }

    fn can_run(&self) -> bool {
        let has_work = matches!(
            &self.plan,
            Some(Ok(plan)) if !plan.operations.is_empty() || !plan.sidecars.is_empty()
        );
        has_work && self.db_path.is_some() && !self.plan_consumed && !self.busy()
    }

    fn refresh_undo_target(&self, cx: &mut Context<Self>) {
        let Some(db_path) = self.db_path.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move { find_undoable_run(&db_path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.undo_target = found;
                cx.notify();
            });
        })
        .detach();
    }

    fn start_run(&mut self, cx: &mut Context<Self>) {
        if !self.can_run() {
            return;
        }
        let (Some(db_path), Some(Ok(plan))) = (self.db_path.clone(), &self.plan) else {
            return;
        };
        let plan = plan.clone();
        let run_generation = self.generation;
        let language = Language::current(cx);
        let Some(trash) = TrashHandle::current(cx) else {
            return;
        };
        let cancel = CancelFlag::new();
        let strategy = self.settings.strategy;
        self.run = RunStatus::Running {
            cancel: cancel.clone(),
            progress: None,
            strategy,
        };
        self.undo = UndoStatus::Idle;
        cx.notify();
        let (sender, receiver) = channel();
        cx.background_spawn(async move {
            let result = run_copy(&db_path, &plan, &cancel, &sender, language, &trash);
            let _ = sender.send(RunMessage::Finished(result));
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                let mut latest = None;
                let mut outcome = None;
                loop {
                    match receiver.try_recv() {
                        Ok(RunMessage::Progress(progress)) => latest = Some(progress),
                        Ok(RunMessage::Finished(result)) => {
                            outcome = Some(result);
                            break;
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            outcome =
                                Some(Err(Text::RunStoppedUnexpectedly.get(language).to_string()));
                            break;
                        }
                    }
                }
                let done = outcome.is_some();
                let updated = this.update(cx, |this, cx| {
                    this.apply_run_update(latest, outcome, run_generation, cx)
                });
                if done || updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply_run_update(
        &mut self,
        latest: Option<Progress>,
        outcome: Option<Result<RunReport, String>>,
        run_generation: u64,
        cx: &mut Context<Self>,
    ) {
        if let (Some(progress), RunStatus::Running { progress: slot, .. }) = (latest, &mut self.run)
        {
            *slot = Some(progress);
        }
        match outcome {
            None => {}
            Some(result) => {
                self.notice = None;
                let strategy = match &self.run {
                    RunStatus::Running { strategy, .. } => *strategy,
                    _ => self.settings.strategy,
                };
                let did_work =
                    matches!(&result, Ok(report) if report.done > 0 || report.sidecars > 0);
                match result {
                    Ok(report) => self.run = RunStatus::Finished { report, strategy },
                    Err(message) => self.run = RunStatus::Failed(message),
                }
                let moved =
                    did_work && matches!(&self.plan, Some(Ok(plan)) if plan.move_count() > 0);
                if run_generation == self.generation && moved {
                    self.sources_moved = true;
                }
                if moved {
                    cx.emit(SourcesChanged);
                }
                if run_generation == self.generation {
                    self.plan_consumed = true;
                }
                self.refresh_undo_target(cx);
            }
        }
        cx.notify();
    }

    fn cancel_run(&mut self, cx: &mut Context<Self>) {
        if let RunStatus::Running { cancel, .. } = &self.run {
            cancel.cancel();
            cx.notify();
        }
    }

    fn start_undo(&mut self, cx: &mut Context<Self>) {
        let (Some(db_path), Some(run_id)) = (self.db_path.clone(), self.undo_target) else {
            return;
        };
        if self.busy() {
            return;
        }
        let Some(trash) = TrashHandle::current(cx) else {
            return;
        };
        self.undo = UndoStatus::Working;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { undo_last(&db_path, run_id, &trash) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.notice = None;
                let restored = result.is_ok();
                this.undo = match result {
                    Ok(report) => UndoStatus::Done(report),
                    Err(message) => UndoStatus::Failed(message),
                };
                if restored {
                    cx.emit(SourcesChanged);
                }
                this.run = RunStatus::Idle;
                this.sources_moved = false;
                this.refresh_undo_target(cx);
                this.replan(cx);
            });
        })
        .detach();
    }

    fn set_strategy(&mut self, strategy: Strategy, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        if self.settings.strategy != strategy {
            self.settings.strategy = strategy;
            self.replan(cx);
        }
    }

    fn toggle_move_rejected(&mut self, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        self.settings.move_rejected = !self.settings.move_rejected;
        self.replan(cx);
    }

    fn toggle_write_sidecars(&mut self, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        self.settings.write_sidecars = !self.settings.write_sidecars;
        self.replan(cx);
    }

    fn set_preset(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let Some((_, text)) = PRESETS.get(index) else {
            return;
        };
        if let Ok(pattern) = FolderPattern::parse(text) {
            self.preset = index;
            self.settings.pattern = pattern;
            self.replan(cx);
        }
    }

    fn pick_target(&mut self, cx: &mut Context<Self>) {
        if self.picker_open || self.busy() {
            return;
        }
        self.picker_open = true;
        let language = Language::current(cx);
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(Text::ChooseTargetPrompt.get(language).into()),
        });
        cx.spawn(async move |this, cx| {
            let answer = picked.await;
            let _ = this.update(cx, |this, cx| {
                this.picker_open = false;
                match answer {
                    Ok(Ok(Some(paths))) => {
                        if let Some(folder) = paths.into_iter().next() {
                            this.settings.target = Some(folder);
                            this.notice = None;
                            this.replan(cx);
                        }
                    }
                    Ok(Ok(None)) | Err(_) => {}
                    Ok(Err(err)) => {
                        this.notice = Some(fill(
                            Text::FolderPickerFailed.get(language),
                            &[("error", &err.to_string())],
                        ));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.busy() {
            self.notice = Some(Text::CloseWhileBusy.get(Language::current(cx)).to_string());
            cx.notify();
            return;
        }
        cx.emit(CloseRequested);
    }

    fn preview_rows(
        &self,
        range: Range<usize>,
        language: Language,
        palette: Palette,
    ) -> Vec<Stateful<Div>> {
        let Some(Ok(plan)) = &self.plan else {
            return Vec::new();
        };
        range
            .filter_map(|ix| match *self.preview.rows.get(ix)? {
                PreviewRow::Group(group) => {
                    let group = self.preview.groups.get(group)?;
                    Some(group_row(ix, group, language, palette))
                }
                PreviewRow::Operation { group, index } => {
                    let group = self.preview.groups.get(group)?;
                    let op = plan.operations.get(index)?;
                    Some(op_row(ix, op, group, &self.root, language, palette))
                }
            })
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn preview_lines(&self, language: Language) -> Vec<String> {
        let Some(Ok(plan)) = &self.plan else {
            return Vec::new();
        };
        self.preview
            .rows
            .iter()
            .filter_map(|row| match *row {
                PreviewRow::Group(group) => {
                    let group = self.preview.groups.get(group)?;
                    let folder = group.folder.display().to_string();
                    let heading: Vec<&str> = group_label(group, language)
                        .into_iter()
                        .chain(Some(folder.as_str()).filter(|folder| !folder.is_empty()))
                        .collect();
                    Some(format!(
                        "{} ({})",
                        heading.join(" "),
                        group_count(group, language)
                    ))
                }
                PreviewRow::Operation { group, index } => {
                    let group = self.preview.groups.get(group)?;
                    let op = plan.operations.get(index)?;
                    Some(format!(
                        "{} -> {}",
                        source_label(&op.source, &self.root),
                        destination_label(group, op)
                    ))
                }
            })
            .collect()
    }

    pub(crate) fn run_label(&self, language: Language) -> String {
        match &self.plan {
            Some(Ok(plan)) => plan_action(plan, language),
            _ => None,
        }
        .unwrap_or_else(|| strategy_name(self.settings.strategy, language).to_string())
    }

    pub(crate) fn summary(&self, language: Language) -> String {
        match &self.plan {
            Some(Ok(plan)) => summary_text(plan, language),
            _ => String::new(),
        }
    }

    pub(crate) fn needs_target(&self) -> bool {
        matches!(self.plan, Some(Err(PlanError::NoTarget)))
    }

    fn action_bar(&self, cx: &mut Context<Self>) -> Div {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        let can_run = self.can_run();
        let busy = self.busy();
        let running = matches!(self.run, RunStatus::Running { .. });
        let run_button = if can_run {
            primary_button(palette, "process-run")
        } else {
            button(palette, "process-run", false).opacity(UNAVAILABLE_OPACITY)
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .debug_selector(|| "process-summary".into())
                    .flex_1()
                    .min_w_0()
                    .child(self.summary(language)),
            )
            .when_some(self.undo_target, |bar, run_id| {
                bar.child(
                    button(palette, "process-undo", false)
                        .debug_selector(|| "process-undo".into())
                        .child(Text::UndoLastRun.get(language))
                        .child(div().text_color(palette.text_muted).child(fill(
                            Text::RunNumber.get(language),
                            &[("run", &run_id.to_string())],
                        )))
                        .when(busy, |b| b.opacity(UNAVAILABLE_OPACITY))
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.start_undo(cx);
                        })),
                )
            })
            .when(running, |bar| {
                bar.child(
                    button(palette, "process-cancel", false)
                        .debug_selector(|| "process-cancel".into())
                        .child(Text::CancelButton.get(language))
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.cancel_run(cx);
                        })),
                )
            })
            .child(
                run_button
                    .debug_selector(|| "process-run".into())
                    .child(self.run_label(language))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| this.start_run(cx))),
            )
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let palette = Palette::current(cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(palette.divider)
            .text_sm()
            .child(self.status(cx))
            .when_some(self.notice.clone(), |footer, notice| {
                footer.child(div().text_color(palette.warning).child(notice))
            })
            .child(self.action_bar(cx))
    }

    fn status(&self, cx: &mut Context<Self>) -> Div {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        let mut section = div().flex().flex_col().gap_1();
        if self.db_path.is_none() {
            section = section.child(
                div()
                    .text_sm()
                    .text_color(palette.warning)
                    .child(Text::NoDataFolderRun.get(language)),
            );
        } else if self.sources_moved {
            section = section.child(
                div()
                    .text_sm()
                    .text_color(palette.text_muted)
                    .child(Text::FilesMoved.get(language)),
            );
        } else if self.plan_consumed {
            section = section.child(
                div()
                    .text_sm()
                    .text_color(palette.text_muted)
                    .child(Text::PlanRan.get(language)),
            );
        }
        section = match &self.run {
            RunStatus::Idle => section,
            RunStatus::Running {
                progress, strategy, ..
            } => section.child(div().text_sm().child(match progress {
                Some(p) => fill(
                    Text::RunProgress.get(language),
                    &[
                        ("verb", strategy_verb(*strategy, language)),
                        ("done", &(p.finished + 1).to_string()),
                        ("total", &p.total.to_string()),
                        ("current", &p.current.display().to_string()),
                    ],
                ),
                None => Text::Starting.get(language).to_string(),
            })),
            RunStatus::Finished { report, strategy } => {
                let head = format!(
                    "{} {} {}, {} {} {}, {} {}{}",
                    report.done,
                    plural(report.done, Text::FileOne, Text::FileMany, language),
                    past_word(*strategy, report.done, language),
                    report.sidecars,
                    plural(
                        report.sidecars,
                        Text::SidecarOne,
                        Text::SidecarMany,
                        language
                    ),
                    plural(
                        report.sidecars,
                        Text::WrittenOne,
                        Text::WrittenMany,
                        language
                    ),
                    report.failed.len(),
                    Text::FailedWord.get(language),
                    if report.cancelled {
                        Text::Cancelled.get(language)
                    } else {
                        ""
                    }
                );
                section
                    .child(div().text_sm().child(head))
                    .when(!report.failed.is_empty(), |s| {
                        s.child(error_list(
                            "run-errors",
                            &report.failed,
                            palette.error,
                            language,
                            palette,
                        ))
                    })
            }
            RunStatus::Failed(message) => {
                section.child(div().text_sm().text_color(palette.error).child(fill(
                    Text::RunFailed.get(language),
                    &[("message", message.as_str())],
                )))
            }
        };
        section = match &self.undo {
            UndoStatus::Idle => section,
            UndoStatus::Working => {
                section.child(div().text_sm().child(Text::UndoingNow.get(language)))
            }
            UndoStatus::Done(report) => section
                .child(div().text_sm().child(fill(
                    Text::UndoDone.get(language),
                    &[
                        ("run", &report.run_id.to_string()),
                        ("undone", &report.undone.to_string()),
                        (
                            "file",
                            plural(report.undone, Text::FileOne, Text::FileMany, language),
                        ),
                        (
                            "undone_word",
                            plural(report.undone, Text::UndoneOne, Text::UndoneMany, language),
                        ),
                        ("alone", &report.problems.len().to_string()),
                    ],
                )))
                .when(!report.problems.is_empty(), |s| {
                    s.child(error_list(
                        "undo-problems",
                        &report.problems,
                        palette.warning,
                        language,
                        palette,
                    ))
                }),
            UndoStatus::Failed(message) => {
                section.child(div().text_sm().text_color(palette.error).child(fill(
                    Text::UndoFailed.get(language),
                    &[("message", message.as_str())],
                )))
            }
        };
        section
    }

    fn example(&self, language: Language) -> Option<String> {
        let item = self.items.first()?;
        let path = self.settings.pattern.render(&PatternInput {
            date: item.date,
            tags: &item.tags,
        });
        Some(if path.as_os_str().is_empty() {
            Text::ExampleBase.get(language).to_string()
        } else {
            fill(
                Text::ExamplePath.get(language),
                &[("path", &path.display().to_string())],
            )
        })
    }

    fn output_section(&self, cx: &mut Context<Self>) -> Div {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        let choices = [
            ("strategy-copy", Strategy::Copy),
            ("strategy-move", Strategy::Move),
            ("strategy-in-place", Strategy::OrganizeInPlace),
        ];
        section(Text::OutputLabel.get(language), palette).children(choices.map(|(id, strategy)| {
            choice(
                palette,
                id,
                self.settings.strategy == strategy,
                strategy_name(strategy, language),
            )
            .debug_selector(|| format!("process-{id}"))
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.set_strategy(strategy, cx);
            }))
        }))
    }

    fn target_section(&self, cx: &mut Context<Self>) -> Div {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        let in_place = self.settings.strategy == Strategy::OrganizeInPlace;
        let shown = match (in_place, &self.settings.target) {
            (true, _) => fill(
                Text::InsideFolder.get(language),
                &[("path", &self.root.display().to_string())],
            ),
            (false, Some(target)) => target.display().to_string(),
            (false, None) => Text::NoFolderChosen.get(language).to_string(),
        };
        let pick = if self.needs_target() {
            primary_button(palette, "pick-target")
        } else {
            button(palette, "pick-target", false)
        };
        section(Text::Target.get(language), palette)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .px_2()
                    .text_color(palette.text_muted)
                    .child(path_cell(shown)),
            )
            .child(
                div().flex().flex_row().px_2().child(
                    pick.debug_selector(|| "process-choose-target".into())
                        .child(Text::ChooseFolder.get(language))
                        .when(in_place, |b| b.opacity(UNAVAILABLE_OPACITY))
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            if this.settings.strategy != Strategy::OrganizeInPlace {
                                this.pick_target(cx);
                            }
                        })),
                ),
            )
    }

    fn folders_section(&self, cx: &mut Context<Self>) -> Div {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        section(Text::Folders.get(language), palette)
            .children(PRESETS.iter().enumerate().map(|(index, (label, _))| {
                choice(
                    palette,
                    ("preset", index),
                    self.preset == index,
                    label.get(language),
                )
                .debug_selector(|| format!("process-preset-{index}"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.set_preset(index, cx);
                }))
            }))
            .children(
                self.example(language)
                    .map(|example| div().px_2().text_color(palette.text_muted).child(example)),
            )
    }

    fn options_section(&self, cx: &mut Context<Self>) -> Div {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        section(Text::OptionsLabel.get(language), palette)
            .child(
                checkbox(
                    palette,
                    "toggle-move-rejected",
                    self.settings.move_rejected,
                    Text::MoveRejected.get(language),
                )
                .debug_selector(|| "process-move-rejected".into())
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.toggle_move_rejected(cx);
                })),
            )
            .child(
                checkbox(
                    palette,
                    "toggle-write-sidecars",
                    self.settings.write_sidecars,
                    Text::WriteSidecars.get(language),
                )
                .debug_selector(|| "process-write-sidecars".into())
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.toggle_write_sidecars(cx);
                })),
            )
    }

    fn settings_column(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = Palette::current(cx);
        div()
            .id("process-settings")
            .debug_selector(|| "process-settings".into())
            .w(px(SETTINGS_WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap_4()
            .p_3()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(palette.divider)
            .text_sm()
            .when(self.busy(), |column| column.opacity(UNAVAILABLE_OPACITY))
            .child(self.output_section(cx))
            .child(self.target_section(cx))
            .child(self.folders_section(cx))
            .child(self.options_section(cx))
    }

    fn plan_column(&self, cx: &mut Context<Self>) -> Div {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        let column = div()
            .debug_selector(|| "process-plan".into())
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col();
        let plan = match &self.plan {
            None => {
                let waiting = if self.dates_ready {
                    Text::PlanningNow
                } else {
                    Text::ReadingDates
                };
                return column.child(
                    div()
                        .p_3()
                        .text_color(palette.text_muted)
                        .child(waiting.get(language)),
                );
            }
            Some(Err(PlanError::NoTarget)) => {
                return column.child(
                    div()
                        .p_3()
                        .text_color(palette.warning)
                        .child(Text::ChooseTargetPlan.get(language)),
                );
            }
            Some(Ok(plan)) => plan,
        };
        let rows = cx.processor(move |this: &mut Self, range, _window, _cx| {
            this.preview_rows(range, language, palette)
        });
        let problems = [
            (
                "process-skipped",
                "skip",
                Text::SkippedHeading,
                &plan.skipped,
            ),
            (
                "process-sidecar-problems",
                "sidecar-problem",
                Text::SidecarProblemsHeading,
                &plan.sidecar_problems,
            ),
        ];
        column
            .child(uniform_list("process-ops", self.preview.rows.len(), rows).flex_1())
            .children(
                problems
                    .into_iter()
                    .filter(|(_, _, _, entries)| !entries.is_empty())
                    .map(|(id, row_id, heading, entries)| {
                        let rows = problem_rows(row_id, entries, &self.root, language, palette);
                        problem_section(id, heading, entries.len(), rows, language, palette)
                    }),
            )
    }
}

fn section(label: &'static str, palette: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_1()
        .child(div().px_2().text_color(palette.text_muted).child(label))
}

fn choice(
    palette: Palette,
    id: impl Into<ElementId>,
    chosen: bool,
    label: &'static str,
) -> Stateful<Div> {
    menu_row(palette, id, chosen)
        .child(check_column(chosen))
        .child(div().flex_1().min_w_0().child(label))
}

fn strategy_name(strategy: Strategy, language: Language) -> &'static str {
    match strategy {
        Strategy::Copy => Text::Copy,
        Strategy::Move => Text::Move,
        Strategy::OrganizeInPlace => Text::OrganizeInPlace,
    }
    .get(language)
}

fn plan_action(plan: &OperationPlan, language: Language) -> Option<String> {
    let named = |template: Text, count: usize| {
        fill(
            template.get(language),
            &[
                ("count", &count.to_string()),
                (
                    "file",
                    plural(count, Text::FileOne, Text::FileMany, language),
                ),
                (
                    "sidecar",
                    plural(count, Text::SidecarOne, Text::SidecarMany, language),
                ),
            ],
        )
    };
    match (plan.copy_count(), plan.move_count(), plan.sidecar_count()) {
        (0, 0, 0) => None,
        (0, 0, sidecars) => Some(named(Text::RunSidecars, sidecars)),
        (copied, 0, _) => Some(named(Text::RunCopy, copied)),
        (0, moved, _) => Some(named(Text::RunMove, moved)),
        (copied, moved, _) => Some(fill(
            Text::RunCopyAndMove.get(language),
            &[
                ("copied", &copied.to_string()),
                ("moved", &moved.to_string()),
            ],
        )),
    }
}

fn error_list(
    id: &'static str,
    errors: &[(PathBuf, String)],
    message_color: Hsla,
    language: Language,
    palette: Palette,
) -> Stateful<Div> {
    let mut list = div()
        .id(id)
        .max_h(px(ERRORS_MAX_HEIGHT))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .px_2()
        .text_sm();
    for (ix, (path, message)) in errors.iter().take(MAX_ERRORS_SHOWN).enumerate() {
        list = list.child(
            div()
                .id((id, ix))
                .flex()
                .flex_row()
                .gap_2()
                .child(path_cell(path.display().to_string()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(message_color)
                        .child(message.clone()),
                ),
        );
    }
    if errors.len() > MAX_ERRORS_SHOWN {
        list = list.child(div().text_color(palette.text_muted).child(fill(
            Text::MoreCount.get(language),
            &[("count", &(errors.len() - MAX_ERRORS_SHOWN).to_string())],
        )));
    }
    list
}

fn strategy_verb(strategy: Strategy, language: Language) -> &'static str {
    match strategy {
        Strategy::Copy => Text::VerbCopying,
        Strategy::Move | Strategy::OrganizeInPlace => Text::VerbMoving,
    }
    .get(language)
}

fn past_word(strategy: Strategy, count: usize, language: Language) -> &'static str {
    match strategy {
        Strategy::Copy => plural(count, Text::PastCopiedOne, Text::PastCopiedMany, language),
        Strategy::Move | Strategy::OrganizeInPlace => {
            plural(count, Text::PastMovedOne, Text::PastMovedMany, language)
        }
    }
}

fn counted_by(one: Text, many: Text, count: usize, language: Language) -> Option<String> {
    let template = plural(count, one, many, language);
    (count > 0).then(|| fill(template, &[("count", &count.to_string())]))
}

fn summary_text(plan: &OperationPlan, language: Language) -> String {
    let sidecars = plan.sidecar_count();
    let sidecar_word = plural(sidecars, Text::SidecarOne, Text::SidecarMany, language);
    let work: Vec<String> = [
        counted_by(Text::ToCopy, Text::ToCopy, plan.copy_count(), language),
        counted_by(Text::ToMove, Text::ToMove, plan.move_count(), language),
        counted_by(
            Text::FolderToCreateOne,
            Text::FolderToCreateMany,
            plan.dirs_to_create.len(),
            language,
        ),
        counted_by(
            Text::RenamedClashOne,
            Text::RenamedClashMany,
            plan.collision_count(),
            language,
        ),
        (sidecars > 0).then(|| {
            fill(
                Text::SidecarsToWrite.get(language),
                &[("count", &sidecars.to_string()), ("sidecar", sidecar_word)],
            )
        }),
        counted_by(
            Text::SidecarsMerged,
            Text::SidecarsMerged,
            plan.sidecar_merge_count(),
            language,
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    let problems = [
        counted_by(
            Text::SkippedOne,
            Text::SkippedMany,
            plan.skipped.len(),
            language,
        ),
        counted_by(
            Text::SidecarProblemOne,
            Text::SidecarProblemMany,
            plan.sidecar_problems.len(),
            language,
        ),
    ];
    let nothing = work
        .is_empty()
        .then(|| Text::NothingToDo.get(language).to_string());
    nothing
        .into_iter()
        .chain(work)
        .chain(problems.into_iter().flatten())
        .collect::<Vec<_>>()
        .join(", ")
}

fn group_label(group: &DestinationGroup, language: Language) -> Option<&'static str> {
    let at_root = group.folder.as_os_str().is_empty();
    let text = match group.anchor {
        Anchor::Source if at_root => Text::SourceFolderRoot,
        Anchor::Target if at_root => Text::TargetFolderRoot,
        Anchor::Source => Text::InSourceFolder,
        Anchor::Target => Text::InTargetFolder,
        Anchor::Outside => return None,
    };
    Some(text.get(language))
}

fn group_count(group: &DestinationGroup, language: Language) -> String {
    let count = group.operations.len();
    format!(
        "{count} {}",
        plural(count, Text::FileOne, Text::FileMany, language)
    )
}

fn source_label(source: &Path, root: &Path) -> String {
    path_within(source, root).display().to_string()
}

fn destination_label(group: &DestinationGroup, op: &PlannedOp) -> String {
    op.destination
        .file_name()
        .map_or_else(|| op.destination.clone(), |name| group.folder.join(name))
        .display()
        .to_string()
}

fn path_cell(text: String) -> Div {
    div()
        .flex_1()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis_start()
        .child(text)
}

fn preview_row(ix: usize) -> Stateful<Div> {
    div()
        .id(("preview-row", ix))
        .debug_selector(|| format!("process-row-{ix}"))
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .h(px(ROW_HEIGHT))
        .px_2()
        .text_sm()
}

fn group_row(
    ix: usize,
    group: &DestinationGroup,
    language: Language,
    palette: Palette,
) -> Stateful<Div> {
    preview_row(ix)
        .border_b_1()
        .border_color(palette.divider)
        .children(group_label(group, language).map(|label| div().flex_none().child(label)))
        .child(path_cell(group.folder.display().to_string()))
        .child(
            div()
                .text_color(palette.text_muted)
                .child(group_count(group, language)),
        )
}

fn op_row(
    ix: usize,
    op: &PlannedOp,
    group: &DestinationGroup,
    root: &Path,
    language: Language,
    palette: Palette,
) -> Stateful<Div> {
    let kind = match op.kind {
        OpKind::Copy => Text::Copy,
        OpKind::Move => Text::Move,
    }
    .get(language);
    preview_row(ix)
        .child(
            div()
                .w(px(40.))
                .text_color(palette.operation_label)
                .child(kind),
        )
        .child(path_cell(source_label(&op.source, root)))
        .child(div().text_color(palette.text_muted).child("->"))
        .child(path_cell(destination_label(group, op)))
        .child(
            div()
                .w(px(80.))
                .text_color(palette.warning)
                .child(if op.collision_suffixed {
                    Text::Renamed.get(language)
                } else {
                    ""
                }),
        )
}

fn problem_rows(
    id: &'static str,
    entries: &[Skipped],
    root: &Path,
    language: Language,
    palette: Palette,
) -> Div {
    let mut rows = div().flex().flex_col().px_2().text_sm();
    for (ix, entry) in entries.iter().take(MAX_SKIPPED_SHOWN).enumerate() {
        rows = rows.child(
            div()
                .id((id, ix))
                .flex()
                .flex_row()
                .gap_2()
                .child(path_cell(source_label(&entry.source, root)))
                .child(
                    div()
                        .debug_selector(|| format!("process-{id}-reason-{ix}"))
                        .flex_1()
                        .min_w_0()
                        .text_color(palette.warning)
                        .child(skip_text(&entry.reason)),
                ),
        );
    }
    if entries.len() > MAX_SKIPPED_SHOWN {
        rows = rows.child(div().text_color(palette.text_muted).child(fill(
            Text::MoreCount.get(language),
            &[("count", &(entries.len() - MAX_SKIPPED_SHOWN).to_string())],
        )));
    }
    rows
}

fn problem_section(
    id: &'static str,
    heading: Text,
    count: usize,
    rows: Div,
    language: Language,
    palette: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .max_h(px(PROBLEMS_MAX_HEIGHT))
        .overflow_y_scroll()
        .border_t_1()
        .border_color(palette.divider)
        .child(div().px_3().py_1().child(fill(
            heading.get(language),
            &[("count", &count.to_string())],
        )))
        .child(rows)
}

fn skip_text(reason: &SkipReason) -> String {
    reason.to_string()
}

impl Render for ProcessPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let language = Language::current(cx);
        let palette = Palette::current(cx);
        div()
            .id("process-panel")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &CloseProcess, _window, cx| this.close(cx)))
            .on_action(cx.listener(|this, _: &RunProcess, _window, cx| this.start_run(cx)))
            .on_action(cx.listener(|this, _: &UndoLastRun, _window, cx| this.start_undo(cx)))
            .absolute()
            .size_full()
            .occlude()
            .flex()
            .flex_col()
            .bg(palette.root_bg)
            .text_color(palette.text)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .p_3()
                    .border_b_1()
                    .border_color(palette.divider)
                    .child(div().text_lg().child(Text::ProcessTitle.get(language)))
                    .child(
                        button(palette, "process-close", false)
                            .debug_selector(|| "process-close".into())
                            .child(close_label(language))
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _window, cx| this.close(cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .child(self.settings_column(cx))
                    .child(self.plan_column(cx)),
            )
            .child(self.footer(cx))
    }
}
