use std::ffi::OsString;
use std::path::PathBuf;

use gpui::{App, AppContext, AsyncApp, Bounds, Context, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;
use sortie_ui::{Language, SortieWindow, preload_settings};

fn main() {
    application().run(|cx: &mut App| {
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        cx.set_global(Language::from_env());
        sortie_ui::install_os_trash(cx);
        sortie_ui::bind_keys(cx);
        let db_path = dirs::data_dir().map(|dir| dir.join("Sortie").join("sortie.db"));
        let thumbnail_dir = dirs::cache_dir()
            .or_else(dirs::data_dir)
            .map(|dir| dir.join("Sortie").join("thumbnails"));

        let folder = std::env::args_os().nth(1);
        cx.spawn(async move |cx| open_main_window(db_path, thumbnail_dir, folder, cx).await)
            .detach();
    });
}

fn absolute_folder(folder: PathBuf) -> PathBuf {
    std::fs::canonicalize(&folder).unwrap_or(folder)
}

async fn open_main_window(
    db_path: Option<PathBuf>,
    thumbnail_dir: Option<PathBuf>,
    folder: Option<OsString>,
    cx: &mut AsyncApp,
) {
    let saved = match db_path.clone() {
        Some(path) => preload_settings(path, cx.background_executor()).await,
        None => None,
    };
    let folder = match folder {
        Some(folder) => Some(
            cx.background_spawn(async move { absolute_folder(PathBuf::from(folder)) })
                .await,
        ),
        None => None,
    };
    cx.update(|cx| {
        let bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx: &mut App| {
                cx.new(|cx: &mut Context<SortieWindow>| {
                    let mut view = SortieWindow::new(window, cx, db_path, thumbnail_dir);
                    if let Some(settings) = saved {
                        view.use_preloaded_settings(settings, cx);
                    }
                    view
                })
            },
        );
        match opened {
            Ok(window) => {
                if let Some(folder) = folder {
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
