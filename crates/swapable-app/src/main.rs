//! Swapable — «тиндер для фотографий»: папка превращается в колоду карт,
//! свайп вправо сохраняет кадр, влево — помечает к удалению.

// Оконное приложение: без консольного окна при запуске (и в debug, и в release).
// Журнал пишется в %LOCALAPPDATA%\Swapable\logs\swapable.log, а не в консоль.
#![windows_subsystem = "windows"]

mod app;
mod assets;
mod logic;
mod protocol;
mod state;
mod themes;
mod ui;

use std::sync::Arc;

use dioxus::desktop::tao::platform::windows::WindowBuilderExtWindows;
use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;

use swapable_core::Engine;

fn main() {
    if let Err(e) = swapable_core::logging::init() {
        eprintln!("не удалось открыть журнал: {e}");
    }
    let engine = match Engine::open() {
        Ok(engine) => Arc::new(engine),
        Err(e) => {
            log::error!("не удалось открыть хранилище: {e}");
            rfd::MessageDialog::new()
                .set_title("Swapable")
                .set_description(format!(
                    "Не удалось открыть хранилище данных.\n\n{e}\n\nЖурнал: {}",
                    swapable_core::paths::log_dir().display()
                ))
                .set_level(rfd::MessageLevel::Error)
                .show();
            return;
        }
    };
    protocol::init(engine.clone());

    // `swapable.exe C:\Photos` — открыть папку сразу, без диалога.
    let start_folder = std::env::args()
        .nth(1)
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_dir());

    // Рамку окна рисуем сами (см. `.titlebar` в base.css): системный заголовок скрыт,
    // но тень и невидимая кромка для изменения размера остаются от Windows.
    let window = WindowBuilder::new()
        .with_title("Swapable")
        .with_inner_size(LogicalSize::new(1200.0, 820.0))
        .with_min_inner_size(LogicalSize::new(900.0, 640.0))
        .with_resizable(true)
        .with_decorations(false)
        .with_undecorated_shadow(true);

    LaunchBuilder::new()
        .with_context(engine)
        .with_context(start_folder)
        .with_cfg(
            Config::new()
                .with_window(window)
                .with_background_color((14, 14, 17, 255))
                .with_custom_protocol("swapable", |_webview, request| protocol::respond(request)),
        )
        .launch(app::app);
}
