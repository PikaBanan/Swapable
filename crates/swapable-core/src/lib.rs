//! Ядро Swapable. Не зависит от UI: здесь скан папок, индекс в SQLite,
//! генерация миниатюр, черновик решений и его применение.

pub mod apply;
pub mod engine;
pub mod error;
pub mod logging;
pub mod model;
pub mod paths;
pub mod scanner;
pub mod session;
pub mod settings;
pub mod store;
pub mod thumbs;
#[cfg(target_os = "windows")]
pub mod wic;

pub use engine::{ApplyEvent, ClearEvent, ClearReport, Engine, ScanEvent, ScanResult};
pub use error::{Error, Result};
pub use model::{Action, Direction, MediaItem, format_date, format_datetime, format_size};
pub use session::Session;
pub use settings::{
    ACCENT_ROLES, CardMode, DEFAULT_ACCENT_ROLE, DEFAULT_THEME, Settings, ThumbLocation, WorkMode, accent_color,
    is_theme_key, role_of_hex, theme_flavor,
};
pub use store::{FolderRow, Store};
pub use thumbs::ThumbEvent;
