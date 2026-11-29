//! Sortie desktop application entry point.

use gpui::{App, AppContext, Bounds, Context, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;
use sortie_ui::SortieWindow;

fn main() {
    application().run(|cx: &mut App| {
        // Closing the last window quits the app (on_window_close_quit.rs pattern).
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_window, cx: &mut App| cx.new(|_cx: &mut Context<SortieWindow>| SortieWindow),
        );
        match opened {
            Ok(_) => cx.activate(true),
            Err(err) => {
                eprintln!("could not open the main window: {err:#}");
                cx.quit();
            }
        }
    });
}
