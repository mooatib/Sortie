use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, TryRecvError, channel};
use std::time::Duration;

use gpui::{
    ClickEvent, Context, Div, EventEmitter, FocusHandle, Focusable, PathPromptOptions, Stateful,
    Window, div, prelude::*, px, rgb, uniform_list,
};
use sortie_core::db;
use sortie_core::{
    CancelFlag, CivilDate, FolderPattern, Journal, OpKind, OperationPlan, OsTrash, OutputSettings,
    PatternInput, PlanError, PlanItem, PlannedOp, Progress, RunReport, SkipReason, Strategy,
    UndoReport, build_plan, execute, read_metadata, undo_run,
};

use crate::actions::CloseProcess;

pub const KEY_CONTEXT: &str = "ProcessPanel";

const ROW_HEIGHT: f32 = 24.0;

const MAX_SKIPPED_SHOWN: usize = 200;

const PRESETS: [(&str, &str); 5] = [
    ("Year / Month-Day Tag", FolderPattern::DEFAULT_TEXT),
    ("Year / Month-Day", "{year}/{month}-{day}"),
    ("Year-Month-Day", "{year}-{month}-{day}"),
    ("Tag", "{tag}"),
    ("No folders", ""),
];

const BACKUPS_DIR: &str = "sidecar-backups";

const POLL_INTERVAL: Duration = Duration::from_millis(100);

const MAX_ERRORS_SHOWN: usize = 200;

enum RunStatus {
    Idle,
    Running {
        cancel: CancelFlag,
        progress: Option<Progress>,
    },
    Finished(RunReport),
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
) -> Result<RunReport, String> {
    let conn = db::open(db_path).map_err(|err| err.to_string())?;
    let backups = backups_dir(db_path);
    std::fs::create_dir_all(&backups)
        .map_err(|err| format!("cannot create {}: {err}", backups.display()))?;
    execute(plan, &conn, &OsTrash, &backups, cancel, &mut |progress| {
        let _ = sender.send(RunMessage::Progress(progress));
    })
    .map_err(|err| err.to_string())
}

fn undo_last(db_path: &Path, run_id: i64) -> Result<UndoReport, String> {
    let conn = db::open(db_path).map_err(|err| err.to_string())?;
    undo_run(run_id, &conn, &OsTrash).map_err(|err| err.to_string())
}

fn find_undoable_run(db_path: &Path) -> Option<i64> {
    let conn = db::open(db_path).ok()?;
    Journal::new(&conn).last_undoable_run().ok().flatten()
}

pub struct CloseRequested;

pub struct ProcessPanel {
    root: PathBuf,
    items: Vec<PlanItem>,
    rejects: Vec<PlanItem>,
    dates_ready: bool,
    settings: OutputSettings,
    preset: usize,
    picker_open: bool,
    plan: Option<Result<OperationPlan, PlanError>>,
    generation: u64,
    notice: Option<String>,
    db_path: Option<PathBuf>,
    run: RunStatus,
    undo: UndoStatus,
    undo_target: Option<i64>,
    plan_consumed: bool,
    sources_moved: bool,
    focus: FocusHandle,
}

impl EventEmitter<CloseRequested> for ProcessPanel {}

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
            generation: 0,
            notice: None,
            db_path,
            run: RunStatus::Idle,
            undo: UndoStatus::Idle,
            undo_target: None,
            plan_consumed: false,
            sources_moved: false,
            focus: cx.focus_handle(),
        };
        panel.load_dates(cx);
        panel.refresh_undo_target(cx);
        panel
    }

    fn load_dates(&self, cx: &mut Context<Self>) {
        let mut items = self.items.clone();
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
            let plan = cx
                .background_spawn(async move { build_plan(&items, &rejects, &root, &settings) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if generation == this.generation {
                    this.plan = Some(plan);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn busy(&self) -> bool {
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
        let cancel = CancelFlag::new();
        self.run = RunStatus::Running {
            cancel: cancel.clone(),
            progress: None,
        };
        self.undo = UndoStatus::Idle;
        cx.notify();
        let (sender, receiver) = channel();
        cx.background_spawn(async move {
            let result = run_copy(&db_path, &plan, &cancel, &sender);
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
                            outcome = Some(Err("the run stopped unexpectedly".to_string()));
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
                let did_work =
                    matches!(&result, Ok(report) if report.done > 0 || report.sidecars > 0);
                match result {
                    Ok(report) => self.run = RunStatus::Finished(report),
                    Err(message) => self.run = RunStatus::Failed(message),
                }
                let moved =
                    did_work && matches!(&self.plan, Some(Ok(plan)) if plan.move_count() > 0);
                if run_generation == self.generation && moved {
                    self.sources_moved = true;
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
        self.undo = UndoStatus::Working;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { undo_last(&db_path, run_id) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.undo = match result {
                    Ok(report) => UndoStatus::Done(report),
                    Err(message) => UndoStatus::Failed(message),
                };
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
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose target folder".into()),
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
                        this.notice = Some(format!("Could not open the folder picker: {err}"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.cancel_run(cx);
        cx.emit(CloseRequested);
    }

    fn op_rows(&self, range: Range<usize>, plan: &OperationPlan) -> Vec<Stateful<Div>> {
        range
            .filter_map(|ix| {
                let op = plan.operations.get(ix)?;
                Some(op_row(ix, op))
            })
            .collect()
    }

    fn run_section(&self, cx: &mut Context<Self>) -> Div {
        let can_run = self.can_run();
        let busy = self.busy();
        let running = matches!(self.run, RunStatus::Running { .. });
        let mut buttons = div().flex().flex_row().gap_2().items_center().child(
            button("process-run", "Run")
                .when(!can_run, |b| b.opacity(0.4))
                .when(can_run, |b| b.bg(rgb(0x2d6a3d)))
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| this.start_run(cx))),
        );
        if running {
            buttons = buttons
                .child(button("process-cancel", "Cancel").on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.cancel_run(cx)),
                ));
        }
        if let Some(run_id) = self.undo_target {
            buttons = buttons.child(
                button("process-undo", "Undo last run")
                    .when(busy, |b| b.opacity(0.4))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.start_undo(cx);
                    })),
            );
            buttons = buttons.child(
                div()
                    .text_sm()
                    .text_color(rgb(0x888888))
                    .child(format!("run #{run_id}")),
            );
        }

        let mut section = div().flex().flex_col().gap_1().child(buttons);
        if self.db_path.is_none() {
            section = section.child(div().text_sm().text_color(rgb(0xe0a030)).child(
                "No data folder found: a run cannot be journaled, so it cannot be started.",
            ));
        } else if self.sources_moved {
            section = section.child(
                div()
                    .text_sm()
                    .text_color(rgb(0x888888))
                    .child("Files were moved. Reopen the folder to plan again."),
            );
        } else if self.plan_consumed {
            section = section.child(
                div()
                    .text_sm()
                    .text_color(rgb(0x888888))
                    .child("This plan has run. Change a setting to plan again."),
            );
        }
        section = match &self.run {
            RunStatus::Idle => section,
            RunStatus::Running { progress, .. } => {
                section.child(div().text_sm().child(match progress {
                    Some(p) => format!(
                        "{} {} of {}: {}",
                        self.settings.strategy.verb(),
                        p.finished + 1,
                        p.total,
                        p.current.display()
                    ),
                    None => "Starting…".to_string(),
                }))
            }
            RunStatus::Finished(report) => {
                let head = format!(
                    "{} {} {}, {} {} written, {} failed{}",
                    report.done,
                    plural(report.done),
                    self.settings.strategy.past(),
                    report.sidecars,
                    sidecar_noun(report.sidecars),
                    report.failed.len(),
                    if report.cancelled { ", cancelled" } else { "" }
                );
                section
                    .child(div().text_sm().child(head))
                    .when(!report.failed.is_empty(), |s| {
                        s.child(error_list("run-errors", &report.failed))
                    })
            }
            RunStatus::Failed(message) => section.child(
                div()
                    .text_sm()
                    .text_color(rgb(0xe0a030))
                    .child(format!("The run failed: {message}")),
            ),
        };
        section = match &self.undo {
            UndoStatus::Idle => section,
            UndoStatus::Working => section.child(div().text_sm().child("Undoing…")),
            UndoStatus::Done(report) => section
                .child(div().text_sm().child(format!(
                    "Undo of run #{}: {} {} undone, {} left alone",
                    report.run_id,
                    report.undone,
                    plural(report.undone),
                    report.problems.len()
                )))
                .when(!report.problems.is_empty(), |s| {
                    s.child(error_list("undo-problems", &report.problems))
                }),
            UndoStatus::Failed(message) => section.child(
                div()
                    .text_sm()
                    .text_color(rgb(0xe0a030))
                    .child(format!("Undo failed: {message}")),
            ),
        };
        section
    }

    fn controls(&self, cx: &mut Context<Self>) -> Div {
        let strategies = [
            ("strategy-copy", "Copy", Strategy::Copy),
            ("strategy-move", "Move", Strategy::Move),
            (
                "strategy-in-place",
                "Organize in place",
                Strategy::OrganizeInPlace,
            ),
        ];
        let mut strategy_row = div().flex().flex_row().gap_2().items_center();
        strategy_row = strategy_row.child(div().w(px(80.)).child("Output"));
        for (id, label, strategy) in strategies {
            let active = self.settings.strategy == strategy;
            strategy_row = strategy_row.child(
                button(id, label)
                    .when(active, |b| b.bg(rgb(0x2d4f7c)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.set_strategy(strategy, cx);
                    })),
            );
        }

        let move_rejected = self.settings.move_rejected;
        let rejected_row = div()
            .flex()
            .flex_row()
            .gap_2()
            .items_center()
            .child(div().w(px(80.)).child("Rejected"))
            .child(
                button("toggle-move-rejected", "Move rejected to _rejected")
                    .when(move_rejected, |b| b.bg(rgb(0x2d4f7c)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.toggle_move_rejected(cx);
                    })),
            );

        let write_sidecars = self.settings.write_sidecars;
        let sidecars_row = div()
            .flex()
            .flex_row()
            .gap_2()
            .items_center()
            .child(div().w(px(80.)).child("Tags"))
            .child(
                button("toggle-write-sidecars", "Write tags as XMP sidecars")
                    .when(write_sidecars, |b| b.bg(rgb(0x2d4f7c)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.toggle_write_sidecars(cx);
                    })),
            );

        let target_text = match (self.settings.strategy, &self.settings.target) {
            (Strategy::OrganizeInPlace, _) => {
                format!("inside {}", self.root.display())
            }
            (_, Some(target)) => target.display().to_string(),
            (_, None) => "no folder chosen".to_string(),
        };
        let in_place = self.settings.strategy == Strategy::OrganizeInPlace;
        let target_row = div()
            .flex()
            .flex_row()
            .gap_2()
            .items_center()
            .child(div().w(px(80.)).child("Target"))
            .child(
                button("pick-target", "Choose folder…")
                    .when(in_place, |b| b.opacity(0.4))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        if this.settings.strategy != Strategy::OrganizeInPlace {
                            this.pick_target(cx);
                        }
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_color(rgb(0xaaaaaa))
                    .child(target_text),
            );

        let mut pattern_row = div().flex().flex_row().gap_2().items_center();
        pattern_row = pattern_row.child(div().w(px(80.)).child("Folders"));
        for (index, (label, _)) in PRESETS.iter().enumerate() {
            let active = self.preset == index;
            pattern_row = pattern_row.child(
                button(("preset", index), *label)
                    .when(active, |b| b.bg(rgb(0x2d4f7c)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.set_preset(index, cx);
                    })),
            );
        }
        let example = self
            .items
            .first()
            .map(|item| {
                let path = self.settings.pattern.render(&PatternInput {
                    date: item.date,
                    tags: &item.tags,
                });
                if path.as_os_str().is_empty() {
                    "Example: files go straight into the base folder".to_string()
                } else {
                    format!("Example: {}", path.display())
                }
            })
            .unwrap_or_default();

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(strategy_row)
            .child(target_row)
            .child(pattern_row)
            .child(rejected_row)
            .child(sidecars_row)
            .child(
                div()
                    .pl(px(88.))
                    .text_sm()
                    .text_color(rgb(0x888888))
                    .child(format!(
                        "Preset patterns for now; a free-text pattern comes later. {example}"
                    )),
            )
    }
}

fn error_list(id: &'static str, errors: &[(PathBuf, String)]) -> Stateful<Div> {
    let mut list = div()
        .id(id)
        .max_h(px(140.))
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
                .child(div().flex_1().truncate().child(path.display().to_string()))
                .child(div().text_color(rgb(0xe0a030)).child(message.clone())),
        );
    }
    if errors.len() > MAX_ERRORS_SHOWN {
        list = list.child(
            div()
                .text_color(rgb(0x888888))
                .child(format!("and {} more", errors.len() - MAX_ERRORS_SHOWN)),
        );
    }
    list
}

trait StrategyText {
    fn verb(self) -> &'static str;
    fn past(self) -> &'static str;
}

impl StrategyText for Strategy {
    fn verb(self) -> &'static str {
        match self {
            Strategy::Copy => "Copying",
            Strategy::Move | Strategy::OrganizeInPlace => "Moving",
        }
    }

    fn past(self) -> &'static str {
        match self {
            Strategy::Copy => "copied",
            Strategy::Move | Strategy::OrganizeInPlace => "moved",
        }
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "file" } else { "files" }
}

fn sidecar_noun(count: usize) -> &'static str {
    if count == 1 { "sidecar" } else { "sidecars" }
}

fn summary_text(plan: &OperationPlan) -> String {
    let mut parts = Vec::new();
    if plan.copy_count() > 0 {
        parts.push(format!("{} to copy", plan.copy_count()));
    }
    if plan.move_count() > 0 {
        parts.push(format!("{} to move", plan.move_count()));
    }
    if parts.is_empty() {
        parts.push("nothing to do".to_string());
    }
    parts.push(format!("{} folders to create", plan.dirs_to_create.len()));
    parts.push(format!(
        "{} renamed to avoid a clash",
        plan.collision_count()
    ));
    if plan.sidecar_count() > 0 {
        parts.push(format!(
            "{} XMP {} to write ({} merged into an existing one)",
            plan.sidecar_count(),
            sidecar_noun(plan.sidecar_count()),
            plan.sidecar_merge_count()
        ));
    }
    parts.push(format!("{} skipped", plan.skipped.len()));
    parts.join(", ")
}

fn op_row(ix: usize, op: &PlannedOp) -> Stateful<Div> {
    let kind = match op.kind {
        OpKind::Copy => "Copy",
        OpKind::Move => "Move",
    };
    div()
        .id(("op", ix))
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .h(px(ROW_HEIGHT))
        .px_2()
        .text_sm()
        .child(div().w(px(40.)).text_color(rgb(0x88aacc)).child(kind))
        .child(
            div()
                .flex_1()
                .truncate()
                .child(op.source.display().to_string()),
        )
        .child(div().text_color(rgb(0x888888)).child("->"))
        .child(
            div()
                .flex_1()
                .truncate()
                .child(op.destination.display().to_string()),
        )
        .child(
            div()
                .w(px(80.))
                .text_color(rgb(0xe0a030))
                .child(if op.collision_suffixed { "renamed" } else { "" }),
        )
}

fn skip_text(reason: &SkipReason) -> String {
    reason.to_string()
}

fn button(id: impl Into<gpui::ElementId>, label: impl Into<String>) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(0x2d2d2d))
        .cursor_pointer()
        .hover(|b| b.bg(rgb(0x3a3a3a)))
        .child(label.into())
}

impl Render for ProcessPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let controls = self.controls(cx);
        let run_section = self.run_section(cx);
        let body = match &self.plan {
            None => div()
                .p_3()
                .text_color(rgb(0x888888))
                .child(if self.dates_ready {
                    "Planning…"
                } else {
                    "Reading dates…"
                })
                .into_any_element(),
            Some(Err(PlanError::NoTarget)) => div()
                .p_3()
                .text_color(rgb(0xe0a030))
                .child("Choose a target folder to see the plan.")
                .into_any_element(),
            Some(Ok(plan)) => {
                let rows_plan = plan.clone();
                let rows = cx.processor(move |this: &mut Self, range, _window, _cx| {
                    this.op_rows(range, &rows_plan)
                });
                let mut skipped = div().flex().flex_col().px_2().text_sm();
                for (ix, skip) in plan.skipped.iter().take(MAX_SKIPPED_SHOWN).enumerate() {
                    skipped = skipped.child(
                        div()
                            .id(("skip", ix))
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .child(skip.source.display().to_string()),
                            )
                            .child(
                                div()
                                    .text_color(rgb(0xe0a030))
                                    .child(skip_text(&skip.reason)),
                            ),
                    );
                }
                if plan.skipped.len() > MAX_SKIPPED_SHOWN {
                    skipped = skipped.child(div().text_color(rgb(0x888888)).child(format!(
                        "and {} more",
                        plan.skipped.len() - MAX_SKIPPED_SHOWN
                    )));
                }
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(div().px_3().py_2().child(summary_text(plan)))
                    .child(uniform_list("process-ops", plan.operations.len(), rows).flex_1())
                    .when(!plan.skipped.is_empty(), |col| {
                        col.child(
                            div()
                                .id("process-skipped")
                                .max_h(px(160.))
                                .overflow_y_scroll()
                                .border_t_1()
                                .border_color(rgb(0x333333))
                                .child(
                                    div()
                                        .px_3()
                                        .py_1()
                                        .child(format!("Skipped ({})", plan.skipped.len())),
                                )
                                .child(skipped),
                        )
                    })
                    .into_any_element()
            }
        };
        let kept = self.items.len();
        let rejected = if self.settings.move_rejected {
            self.rejects.len()
        } else {
            0
        };
        div()
            .id("process-panel")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &CloseProcess, _window, cx| this.close(cx)))
            .absolute()
            .size_full()
            .occlude()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .bg(rgb(0x1e1e1e))
            .text_color(rgb(0xdddddd))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(div().text_lg().child("Process"))
                    .child(div().flex_1().text_color(rgb(0x888888)).child(format!(
                        "{kept} kept {}, {rejected} rejected {} to move. Review the preview, then run.",
                        if kept == 1 { "file" } else { "files" },
                        if rejected == 1 { "file" } else { "files" }
                    )))
                    .child(
                        button("process-close", "Close (Esc)").on_click(
                            cx.listener(|this, _: &ClickEvent, _window, cx| this.close(cx)),
                        ),
                    ),
            )
            .child(controls)
            .child(run_section)
            .when_some(self.notice.clone(), |col, notice| {
                col.child(div().text_color(rgb(0xe0a030)).child(notice))
            })
            .child(div().border_t_1().border_color(rgb(0x333333)))
            .child(body)
    }
}
