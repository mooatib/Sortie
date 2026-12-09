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

        sortie_ui::bind_keys(cx);
        let db_path = dirs::data_dir().map(|dir| dir.join("Sortie").join("sortie.db"));
        // Thumbnails can always be regenerated, so they go in the cache folder when there is one.
        let thumbnail_dir = dirs::cache_dir()
            .or_else(dirs::data_dir)
            .map(|dir| dir.join("Sortie").join("thumbnails"));

        let bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx: &mut App| {
                cx.new(|cx: &mut Context<SortieWindow>| {
                    SortieWindow::new(window, cx, db_path.clone(), thumbnail_dir.clone())
                })
            },
        );
        match opened {
            Ok(window) => {
                // An optional folder on the command line is scanned straight away.
                if let Some(folder) = std::env::args_os().nth(1) {
                    // A relative path is made absolute, so one folder always has one key.
                    let folder = std::path::PathBuf::from(folder);
                    let folder = std::fs::canonicalize(&folder).unwrap_or(folder);
                    let _ = window.update(cx, |view, _window, cx| view.open_path(folder, cx));
                }
                cx.activate(true);
            }
            Err(err) => {
                eprintln!("could not open the main window: {err:#}");
                cx.quit();
            }
        }
    });
}
