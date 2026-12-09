use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    ClickEvent, Context, Div, EventEmitter, FocusHandle, Focusable, PathPromptOptions, Stateful,
    Window, div, prelude::*, px, rgb, uniform_list,
};
use sortie_core::{
    CivilDate, FolderPattern, OpKind, OperationPlan, OutputSettings, PatternInput, PlanError,
    PlanItem, PlannedOp, SkipReason, Strategy, build_plan, read_metadata,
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

pub struct CloseRequested;

pub struct ProcessPanel {
    root: PathBuf,
    items: Vec<PlanItem>,
    dates_ready: bool,
    settings: OutputSettings,
    preset: usize,
    picker_open: bool,
    plan: Option<Result<OperationPlan, PlanError>>,
    generation: u64,
    notice: Option<String>,
    focus: FocusHandle,
}

impl EventEmitter<CloseRequested> for ProcessPanel {}

impl Focusable for ProcessPanel {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ProcessPanel {
    pub fn new(root: PathBuf, items: Vec<PlanItem>, cx: &mut Context<Self>) -> Self {
        let panel = Self {
            root,
            items,
            dates_ready: false,
            settings: OutputSettings::default(),
            preset: 0,
            picker_open: false,
            plan: None,
            generation: 0,
            notice: None,
            focus: cx.focus_handle(),
        };
        panel.load_dates(cx);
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
        let generation = self.generation;
        self.plan = None;
        cx.notify();
        if !self.dates_ready {
            return;
        }
        let items = self.items.clone();
        let root = self.root.clone();
        let settings = self.settings.clone();
        cx.spawn(async move |this, cx| {
            let plan = cx
                .background_spawn(async move { build_plan(&items, &root, &settings) })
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

    fn set_strategy(&mut self, strategy: Strategy, cx: &mut Context<Self>) {
        if self.settings.strategy != strategy {
            self.settings.strategy = strategy;
            self.replan(cx);
        }
    }

    fn set_preset(&mut self, index: usize, cx: &mut Context<Self>) {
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
        if self.picker_open {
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
        let count = self.items.len();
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
                        "{count} kept {}. Preview only: nothing is copied or moved.",
                        if count == 1 { "file" } else { "files" }
                    )))
                    .child(
                        button("process-close", "Close (Esc)").on_click(
                            cx.listener(|this, _: &ClickEvent, _window, cx| this.close(cx)),
                        ),
                    ),
            )
            .child(controls)
            .when_some(self.notice.clone(), |col, notice| {
                col.child(div().text_color(rgb(0xe0a030)).child(notice))
            })
            .child(div().border_t_1().border_color(rgb(0x333333)))
            .child(body)
    }
}
