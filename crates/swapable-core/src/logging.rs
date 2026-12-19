//! Простейший журнал в файл: у оконного приложения нет консоли,
//! а ошибки нужно где-то видеть.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::Mutex;

use crate::model::format_datetime;

static LOGGER: FileLogger = FileLogger;
static LOG_FILE: Mutex<Option<File>> = Mutex::new(None);

pub fn init() -> std::io::Result<()> {
    let dir = crate::paths::log_dir();
    std::fs::create_dir_all(&dir)?;
    let file = OpenOptions::new().create(true).append(true).open(dir.join("swapable.log"))?;
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);

    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Info));
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("паника: {info}");
        previous(info);
    }));
    log::info!("--- Swapable запущен ---");
    Ok(())
}

struct FileLogger;

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let line = format!(
            "{} [{}] [{}] {}\n",
            format_datetime(now),
            record.level(),
            record.target(),
            record.args()
        );
        if let Ok(mut guard) = LOG_FILE.lock()
            && let Some(file) = guard.as_mut()
        {
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {
        if let Ok(mut guard) = LOG_FILE.lock()
            && let Some(file) = guard.as_mut()
        {
            let _ = file.flush();
        }
    }
}
