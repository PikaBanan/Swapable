use std::path::PathBuf;

/// Имя служебной папки с миниатюрами внутри папки с фотографиями.
pub const THUMB_DIR: &str = ".swapable-thumbs";

/// `%LOCALAPPDATA%\Swapable` — база, кэш миниатюр и журналы.
pub fn data_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        if !local.is_empty() {
            return PathBuf::from(local).join("Swapable");
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("Swapable");
        }
    }
    std::env::temp_dir().join("Swapable")
}

pub fn db_path() -> PathBuf {
    data_dir().join("swapable.db")
}

pub fn cache_dir() -> PathBuf {
    data_dir().join("cache")
}

/// Папка кэша миниатюр: `%LOCALAPPDATA%\Swapable\cache\thumbs`.
pub fn thumbs_dir() -> PathBuf {
    cache_dir().join("thumbs")
}

pub fn log_dir() -> PathBuf {
    data_dir().join("logs")
}

/// Папка пользовательских тем: `%LOCALAPPDATA%\Swapable\themes\<стиль>\theme.toml`.
pub fn themes_dir() -> PathBuf {
    data_dir().join("themes")
}
