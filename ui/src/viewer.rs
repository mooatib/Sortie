use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    AnyElement, Bounds, Context, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, Render, RenderImage, ScrollEvent, Window, canvas, div, img, point, prelude::*, px,
};
use image::Frame;
use sortie_core::FileEntry;
use sortie_core::preview::cache::DEFAULT_BUDGET;
use sortie_core::preview::{PreviewCache, decode, is_supported};

use crate::i18n::{Language, Text};
use crate::theme::Palette;

const MIN_ZOOM: f32 = 0.02;

const MAX_ZOOM: f32 = 16.0;

const ZOOM_STEP: f32 = 1.25;

const LINE_HEIGHT: f32 = 20.0;

#[derive(Clone)]
struct Shown {
    image: Arc<RenderImage>,
    width: u32,
    height: u32,
    stamp: (u64, i64),
}

enum Status {
    Empty,
    Loading,
    NoPreview,
    Failed(String),
    Ready,
}

pub struct ViewerView {
    cache: PreviewCache<Shown>,
    in_flight: HashSet<PathBuf>,
    current: Option<Shown>,
    status: Status,
    zoom: Option<f32>,
    pan: Point<Pixels>,
    panel: Option<Bounds<Pixels>>,
    drag_from: Option<Point<Pixels>>,
    generation: u64,
}

impl ViewerView {
    pub fn new() -> Self {
        Self {
            cache: PreviewCache::new(DEFAULT_BUDGET),
            in_flight: HashSet::new(),
            current: None,
            status: Status::Empty,
            zoom: None,
            pan: Point::default(),
            panel: None,
            drag_from: None,
            generation: 0,
        }
    }

    pub fn show(
        &mut self,
        selected: Option<FileEntry>,
        neighbours: Vec<FileEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.generation += 1;
        let generation = self.generation;
        self.zoom = None;
        self.pan = Point::default();
        self.drag_from = None;
        self.current = None;

        match selected {
            None => self.status = Status::Empty,
            Some(entry) if !is_image(&entry.path) => self.status = Status::NoPreview,
            Some(entry) => match self.fresh_cached(&entry) {
                Some(shown) => {
                    self.current = Some(shown);
                    self.status = Status::Ready;
                }
                None => {
                    self.status = Status::Loading;
                    self.decode_in_background(entry, Some(generation), window, cx);
                }
            },
        }

        let to_prefetch: Vec<FileEntry> = neighbours
            .into_iter()
            .filter(|entry| {
                is_image(&entry.path)
                    && !self.in_flight.contains(&entry.path)
                    && self.fresh_cached(entry).is_none()
            })
            .collect();
        for entry in to_prefetch {
            self.decode_in_background(entry, None, window, cx);
        }
        cx.notify();
    }

    pub fn fit_to_panel(&mut self, cx: &mut Context<Self>) {
        self.zoom = None;
        self.pan = Point::default();
        cx.notify();
    }

    pub fn zoom_to_actual(&mut self, cx: &mut Context<Self>) {
        self.zoom = Some(1.0);
        self.pan = Point::default();
        cx.notify();
    }

    pub fn zoom_in(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.zoom_by(ZOOM_STEP, None, window, cx);
    }

    pub fn zoom_out(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.zoom_by(1.0 / ZOOM_STEP, None, window, cx);
    }

    fn decode_in_background(
        &mut self,
        entry: FileEntry,
        generation: Option<u64>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let path = entry.path.clone();
        let stamp = stamp_of(&entry);
        let language = Language::current(cx);
        self.in_flight.insert(path.clone());
        cx.spawn_in(window, async move |this, cx| {
            let task_path = path.clone();
            let result = cx
                .background_spawn(async move { load_for_display(&task_path, stamp, language) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_decode(path, generation, result, window, cx)
            });
        })
        .detach();
    }

    fn fresh_cached(&mut self, entry: &FileEntry) -> Option<Shown> {
        let stamp = stamp_of(entry);
        self.cache
            .get(&entry.path)
            .filter(|shown| shown.stamp == stamp)
            .cloned()
    }

    fn finish_decode(
        &mut self,
        path: PathBuf,
        generation: Option<u64>,
        result: Result<(Shown, usize), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.in_flight.remove(&path);
        let is_current = generation == Some(self.generation);
        match result {
            Ok((shown, bytes)) => {
                if is_current {
                    self.current = Some(shown.clone());
                    self.status = Status::Ready;
                }
                self.store(path, shown, bytes, window);
            }
            Err(message) => {
                if is_current {
                    self.status = Status::Failed(message);
                }
            }
        }
        cx.notify();
    }

    fn store(&mut self, path: PathBuf, shown: Shown, bytes: usize, window: &mut Window) {
        for removed in self.cache.insert(path, shown, bytes) {
            let _ = window.drop_image(removed.image);
        }
    }

    pub fn zoom_percent(&self) -> Option<u32> {
        self.zoom.map(|zoom| (zoom * 100.0).round() as u32)
    }

    fn effective_zoom(&self, window: &Window) -> Option<f32> {
        if let Some(zoom) = self.zoom {
            return Some(zoom);
        }
        let shown = self.current.as_ref()?;
        let panel = self.panel?;
        let actual = actual_size(shown, window.scale_factor());
        Some(fit_zoom(
            (panel.size.width.into(), panel.size.height.into()),
            actual,
        ))
    }

    fn zoom_by(
        &mut self,
        factor: f32,
        around: Option<Point<Pixels>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self.effective_zoom(window) else {
            return;
        };
        let new_zoom = (current * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if let Some((cursor, panel)) = around.zip(self.panel) {
            let relative = point(
                cursor.x - panel.origin.x - panel.size.width / 2.0,
                cursor.y - panel.origin.y - panel.size.height / 2.0,
            );
            let offset_from_image = relative - self.pan;
            let ratio = new_zoom / current;
            self.pan += offset_from_image * (1.0 - ratio);
        }
        self.zoom = Some(new_zoom);
        cx.notify();
    }

    fn record_panel(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.panel != Some(bounds) {
            self.panel = Some(bounds);
            cx.notify();
        }
    }

    fn handle_scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let dy: f32 = event.delta.pixel_delta(px(LINE_HEIGHT)).y.into();
        if dy == 0.0 {
            return;
        }
        let factor = if dy > 0.0 { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
        self.zoom_by(factor, Some(event.position), window, cx);
    }

    fn handle_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.drag_from = Some(event.position);
    }

    fn handle_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !event.dragging() {
            self.drag_from = None;
            return;
        }
        if let Some(last) = self.drag_from {
            self.pan += event.position - last;
            cx.notify();
        }
        self.drag_from = Some(event.position);
    }

    fn image_element(&self, shown: &Shown, window: &Window) -> AnyElement {
        let Some(panel) = self.panel else {
            return img(shown.image.clone()).size_full().into_any_element();
        };
        let zoom = self.effective_zoom(window).unwrap_or(1.0);
        let (actual_width, actual_height) = actual_size(shown, window.scale_factor());
        let width = actual_width * zoom;
        let height = actual_height * zoom;
        let left = (panel.size.width - px(width)) / 2.0 + self.pan.x;
        let top = (panel.size.height - px(height)) / 2.0 + self.pan.y;
        div()
            .debug_selector(|| "viewer-photo".into())
            .absolute()
            .left(left)
            .top(top)
            .w(px(width))
            .h(px(height))
            .child(img(shown.image.clone()).size_full())
            .into_any_element()
    }
}

impl Render for ViewerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let palette = Palette::current(cx);
        let measure = canvas(
            move |bounds, window, cx| {
                window.defer(cx, move |_window, cx| {
                    entity.update(cx, |viewer, cx| viewer.record_panel(bounds, cx));
                });
            },
            |_bounds, _state, _window, _cx| {},
        )
        .absolute()
        .size_full();

        let lang = Language::current(cx);
        let body = match (&self.status, &self.current) {
            (Status::Ready, Some(shown)) => self.image_element(shown, window),
            (status, _) => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(status_text(status, lang))
                .into_any_element(),
        };

        div()
            .id("viewer")
            .debug_selector(|| "viewer".into())
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(palette.well_bg)
            .text_color(palette.text_muted)
            .on_scroll(cx.listener(Self::handle_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::handle_mouse_down))
            .on_mouse_move(cx.listener(Self::handle_mouse_move))
            .child(measure)
            .child(body)
    }
}

fn status_text(status: &Status, language: Language) -> String {
    match status {
        Status::Empty => Text::NoFileSelected.get(language).to_string(),
        Status::Loading => Text::Loading.get(language).to_string(),
        Status::NoPreview => Text::NoPreview.get(language).to_string(),
        Status::Failed(message) => message.clone(),
        Status::Ready => String::new(),
    }
}

fn is_image(path: &Path) -> bool {
    is_supported(path)
}

fn stamp_of(entry: &FileEntry) -> (u64, i64) {
    (entry.size, entry.mtime_ns())
}

fn actual_size(shown: &Shown, scale_factor: f32) -> (f32, f32) {
    (
        shown.width as f32 / scale_factor,
        shown.height as f32 / scale_factor,
    )
}

fn fit_zoom(panel: (f32, f32), actual: (f32, f32)) -> f32 {
    let (panel_width, panel_height) = panel;
    let (width, height) = actual;
    if width <= 0.0 || height <= 0.0 {
        return 1.0;
    }
    (panel_width / width).min(panel_height / height).min(1.0)
}

fn load_for_display(
    path: &Path,
    stamp: (u64, i64),
    language: Language,
) -> Result<(Shown, usize), String> {
    let pixels = decode(path).map_err(|error| error.to_string())?;
    let (width, height) = (pixels.width, pixels.height);
    let bytes = pixels.rgba.len();
    let mut rgba = pixels.rgba;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| Text::PixelMismatch.get(language).to_string())?;
    let render = RenderImage::new([Frame::new(buffer)]);
    let shown = Shown {
        image: Arc::new(render),
        width,
        height,
        stamp,
    };
    Ok((shown, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_zoom_shrinks_large_images_and_never_enlarges_small_ones() {
        assert_eq!(fit_zoom((500.0, 500.0), (2000.0, 1000.0)), 0.25);
        assert_eq!(fit_zoom((500.0, 500.0), (100.0, 100.0)), 1.0);
        assert_eq!(fit_zoom((400.0, 100.0), (200.0, 200.0)), 0.5);
    }
}
