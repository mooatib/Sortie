//! The viewer: shows the selected image fitted to the panel, with zoom and pan.
//! Decoding runs on a background thread. This view only places the result and draws it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    AnyElement, Bounds, Context, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, Render, RenderImage, ScrollEvent, Window, canvas, div, img, point, prelude::*, px, rgb,
};
use image::Frame;
use sortie_core::FileEntry;
use sortie_core::preview::cache::DEFAULT_BUDGET;
use sortie_core::preview::{PreviewCache, decode, is_supported};

/// Smallest zoom the viewer allows, as a fraction of actual size.
const MIN_ZOOM: f32 = 0.02;

/// Largest zoom the viewer allows, as a multiple of actual size.
const MAX_ZOOM: f32 = 16.0;

/// Zoom factor for one wheel notch or one zoom key press.
const ZOOM_STEP: f32 = 1.25;

/// Pixels per wheel line, for wheel events that report lines instead of pixels.
const LINE_HEIGHT: f32 = 20.0;

/// Background colour behind the image.
const BACKGROUND: u32 = 0x161616;

/// A decoded image ready to draw, with its size in image pixels.
#[derive(Clone)]
struct Shown {
    image: Arc<RenderImage>,
    width: u32,
    height: u32,
    /// Size and modification time of the file when it was decoded. A file overwritten on
    /// disk has a different stamp, so its cached image is not shown.
    stamp: (u64, i64),
}

/// Where the viewer is in showing the selected file.
enum Status {
    /// Nothing is selected.
    Empty,
    /// The file is being decoded.
    Loading,
    /// The file type has no decoder yet (RAW, video, other).
    NoPreview,
    /// Decoding failed. The message is shown in place of the image.
    Failed(String),
    /// The image is on screen.
    Ready,
}

/// Shows the selected file: fitted to the panel by default, with zoom and pan.
pub struct ViewerView {
    /// Decoded images, so moving back to a file shows it at once.
    cache: PreviewCache<Shown>,
    /// Files being decoded right now, so the same file is not decoded twice.
    in_flight: HashSet<PathBuf>,
    /// The image on screen. Set only when `status` is `Ready`.
    current: Option<Shown>,
    status: Status,
    /// Zoom where 1.0 is actual size. `None` means fit the image to the panel.
    zoom: Option<f32>,
    /// How far the image is dragged from its centred position, in logical pixels.
    pan: Point<Pixels>,
    /// Size of the panel, measured at paint time. `None` until the first paint.
    panel: Option<Bounds<Pixels>>,
    /// Pointer position at the last drag event. `None` when no drag is running.
    drag_from: Option<Point<Pixels>>,
    /// Incremented for every selection change. A decode started for an older selection
    /// does not change what is on screen.
    generation: u64,
}

impl ViewerView {
    /// An empty viewer with the default cache budget.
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

    /// Shows `selected` and starts decoding the `neighbours` in the background, so that
    /// stepping to them is instant. Called when the selection changes.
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

        // Collect first: starting a decode needs `&mut self`, which the filter would block.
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

    /// Fits the image to the panel again.
    pub fn fit_to_panel(&mut self, cx: &mut Context<Self>) {
        self.zoom = None;
        self.pan = Point::default();
        cx.notify();
    }

    /// Shows the image at actual size: one image pixel per screen pixel.
    pub fn zoom_to_actual(&mut self, cx: &mut Context<Self>) {
        self.zoom = Some(1.0);
        self.pan = Point::default();
        cx.notify();
    }

    /// Zooms in around the centre of the panel.
    pub fn zoom_in(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.zoom_by(ZOOM_STEP, None, window, cx);
    }

    /// Zooms out around the centre of the panel.
    pub fn zoom_out(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.zoom_by(1.0 / ZOOM_STEP, None, window, cx);
    }

    /// Decodes `path` on a background thread. A selection (`generation` is `Some`) is shown
    /// when it finishes, if the selection has not moved on. Every result goes into the cache.
    fn decode_in_background(
        &mut self,
        entry: FileEntry,
        generation: Option<u64>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let path = entry.path.clone();
        let stamp = stamp_of(&entry);
        self.in_flight.insert(path.clone());
        cx.spawn_in(window, async move |this, cx| {
            let task_path = path.clone();
            let result = cx
                .background_spawn(async move { load_for_display(&task_path, stamp) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_decode(path, generation, result, window, cx)
            });
        })
        .detach();
    }

    /// The cached image for `entry`, if it is still the file that was decoded.
    fn fresh_cached(&mut self, entry: &FileEntry) -> Option<Shown> {
        let stamp = stamp_of(entry);
        self.cache
            .get(&entry.path)
            .filter(|shown| shown.stamp == stamp)
            .cloned()
    }

    /// Stores a finished decode and, if it is for the current selection, shows it.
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

    /// Adds an image to the cache. Images the cache lets go of are freed on the GPU.
    fn store(&mut self, path: PathBuf, shown: Shown, bytes: usize, window: &mut Window) {
        for removed in self.cache.insert(path, shown, bytes) {
            // An image the GPU no longer holds can be dropped again without harm,
            // so a failure here is not worth reporting.
            let _ = window.drop_image(removed.image);
        }
    }

    /// The zoom in use now. With no zoom set, it is the zoom that fits the image to the panel.
    /// `None` when that is unknown: nothing is shown yet, or the panel is not measured.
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

    /// Multiplies the zoom by `factor`. With `around` set, the image point under it stays
    /// under it, so wheel zoom follows the cursor.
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
            // Measured from the middle of the panel, which is where the image is centred.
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

    /// Records the panel size each time it is painted. A change in size needs a redraw,
    /// because the fit zoom depends on it.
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
        // Scrolling up zooms in, as in most image viewers.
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

    /// The image, placed in the panel at its zoom and pan.
    fn image_element(&self, shown: &Shown, window: &Window) -> AnyElement {
        let Some(panel) = self.panel else {
            // The panel is not measured yet. Show the image in whatever box GPUI gives it.
            return img(shown.image.clone()).size_full().into_any_element();
        };
        let zoom = self.effective_zoom(window).unwrap_or(1.0);
        let (actual_width, actual_height) = actual_size(shown, window.scale_factor());
        let width = actual_width * zoom;
        let height = actual_height * zoom;
        let left = (panel.size.width - px(width)) / 2.0 + self.pan.x;
        let top = (panel.size.height - px(height)) / 2.0 + self.pan.y;
        div()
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
        // An invisible canvas whose only job is to report the panel size when it is painted.
        let measure = canvas(
            move |bounds, _window, cx| {
                entity.update(cx, |viewer, cx| viewer.record_panel(bounds, cx));
            },
            |_bounds, _state, _window, _cx| {},
        )
        .absolute()
        .size_full();

        let body = match (&self.status, &self.current) {
            (Status::Ready, Some(shown)) => self.image_element(shown, window),
            (status, _) => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(status_text(status))
                .into_any_element(),
        };

        div()
            .id("viewer")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(0x999999))
            .on_scroll(cx.listener(Self::handle_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::handle_mouse_down))
            .on_mouse_move(cx.listener(Self::handle_mouse_move))
            .child(measure)
            .child(body)
    }
}

/// The text shown in place of an image.
fn status_text(status: &Status) -> String {
    match status {
        Status::Empty => "No file selected".to_string(),
        Status::Loading => "Loading…".to_string(),
        Status::NoPreview => "No preview".to_string(),
        Status::Failed(message) => message.clone(),
        Status::Ready => String::new(),
    }
}

/// True for files the viewer can decode today.
fn is_image(path: &Path) -> bool {
    is_supported(path)
}

/// Size and modification time of a file, as the list shows them.
fn stamp_of(entry: &FileEntry) -> (u64, i64) {
    (entry.size, entry.mtime_ns())
}

/// Size of the image in logical pixels at actual size (one image pixel per screen pixel).
fn actual_size(shown: &Shown, scale_factor: f32) -> (f32, f32) {
    (
        shown.width as f32 / scale_factor,
        shown.height as f32 / scale_factor,
    )
}

/// The zoom that fits an image of `actual` size inside `panel`. Never enlarges the image,
/// so a small picture is shown at actual size rather than stretched.
fn fit_zoom(panel: (f32, f32), actual: (f32, f32)) -> f32 {
    let (panel_width, panel_height) = panel;
    let (width, height) = actual;
    if width <= 0.0 || height <= 0.0 {
        return 1.0;
    }
    (panel_width / width).min(panel_height / height).min(1.0)
}

/// Decodes a file and converts it for GPUI. Runs on a background thread. Returns the image
/// and the number of bytes it takes up in the cache.
fn load_for_display(path: &Path, stamp: (u64, i64)) -> Result<(Shown, usize), String> {
    let pixels = decode(path).map_err(|error| error.to_string())?;
    let (width, height) = (pixels.width, pixels.height);
    let bytes = pixels.rgba.len();
    let mut rgba = pixels.rgba;
    // GPUI draws BGRA, so the red and blue channels of every pixel are swapped.
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| "decoded pixels do not match the image size".to_string())?;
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
        // A 2000 x 1000 image in a 500 x 500 panel is scaled to a quarter.
        assert_eq!(fit_zoom((500.0, 500.0), (2000.0, 1000.0)), 0.25);
        // A 100 x 100 image in a 500 x 500 panel stays at actual size.
        assert_eq!(fit_zoom((500.0, 500.0), (100.0, 100.0)), 1.0);
        // The tighter of the two sides decides.
        assert_eq!(fit_zoom((400.0, 100.0), (200.0, 200.0)), 0.5);
    }
}
