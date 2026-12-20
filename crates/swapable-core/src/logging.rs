//! Простейший журнал в файл: у оконного приложения нет консоли,
//! а ошибки нужно где-то видеть. Файл ограничен 2 МиБ: при переполнении
//! старые записи отбрасываются, остаётся хвост с самыми свежими.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::model::format_datetime;

/// Максимальный размер файла журнала — 2 МиБ.
pub const LOG_LIMIT: u64 = 2 * 1024 * 1024;
const LOG_FILE_NAME: &str = "swapable.log";

static LOGGER: FileLogger = FileLogger;
static LOG_FILE: Mutex<Option<File>> = Mutex::new(None);

/// Путь к актуальному файлу журнала.
pub fn log_path() -> PathBuf {
    crate::paths::log_dir().join(LOG_FILE_NAME)
}

/// Читает актуальный файл журнала. Если файла ещё нет — пустая строка.
pub fn read_log() -> std::io::Result<String> {
    let mut guard = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(file) = guard.as_mut() {
        let _ = file.flush();
    }
    read_log_from(&log_path())
}

fn read_log_from(path: &Path) -> std::io::Result<String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

pub fn init() -> std::io::Result<()> {
    let dir = crate::paths::log_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(LOG_FILE_NAME);
    // Открываем без append: при обрезке нужно перезаписывать файл с начала.
    let mut file = OpenOptions::new().create(true).read(true).write(true).open(&path)?;
    // Файл от старой версии мог уже превысить лимит — подрезаем сразу.
    if file.metadata()?.len() > LOG_LIMIT {
        let _ = trim_to_tail(&mut file, LOG_LIMIT / 2);
    }
    let _ = file.seek(SeekFrom::End(0));
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);

    // Подробный журнал: пишем и отладочные записи (например, время генерации
    // каждой миниатюры) — лимит в 2 МиБ не даст файлу разрастись.
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Debug));
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("паника: {info}");
        previous(info);
    }));
    log::info!("--- Swapable запущен (v{}) ---", env!("CARGO_PKG_VERSION"));
    Ok(())
}

/// Обрезает строку до лимита по границе символа, оставляя перевод строки.
fn fit_line(line: &str, limit: u64) -> Vec<u8> {
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    if line.len() <= limit {
        return line.as_bytes().to_vec();
    }
    let mut end = limit.saturating_sub(1);
    while end > 0 && !line.is_char_boundary(end) {
        end -= 1;
    }
    let mut bytes = line.as_bytes()[..end].to_vec();
    bytes.push(b'\n');
    bytes
}

/// Оставляет в файле только хвост длиной не более `keep` байт,
/// начиная с границы строки (или UTF-8-символа, если границы строки нет).
fn trim_to_tail(file: &mut File, keep: u64) -> std::io::Result<()> {
    let len = file.metadata()?.len();
    if len <= keep {
        file.seek(SeekFrom::End(0))?;
        return Ok(());
    }
    if keep == 0 {
        file.set_len(0)?;
        file.seek(SeekFrom::Start(0))?;
        return Ok(());
    }
    let start = len - keep;
    let tail_len = usize::try_from(len - start).unwrap_or(usize::MAX);
    let mut tail = vec![0u8; tail_len];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut tail)?;

    let mut begin = 0;
    if start > 0 {
        let mut prev = [0u8; 1];
        file.seek(SeekFrom::Start(start - 1))?;
        file.read_exact(&mut prev)?;
        if prev[0] != b'\n' {
            if let Some(pos) = tail.iter().position(|&b| b == b'\n') {
                begin = pos + 1;
            } else {
                // Нет границы строки (например, старая версия писала одну огромную
                // строку) — отступаем до начала UTF-8-символа, чтобы не разрезать его.
                begin = tail.iter().position(|&b| (b & 0xC0) != 0x80).unwrap_or(tail.len());
            }
        }
    }
    if begin >= tail.len() {
        // Целых строк в хвосте не осталось — оставляем его целиком с начала символа.
        begin = tail.iter().position(|&b| (b & 0xC0) != 0x80).unwrap_or(tail.len());
    }
    let kept = &tail[begin..];

    file.seek(SeekFrom::Start(0))?;
    file.write_all(kept)?;
    file.set_len(kept.len() as u64)?;
    file.seek(SeekFrom::End(0))?;
    Ok(())
}

/// Дописывает строку в открытый файл, не давая файлу превысить `limit` байт.
/// При переполнении оставляет хвост примерно в половину лимита; текущая
/// запись не теряется, даже если она сама почти равна лимиту.
fn append_to_file(file: &mut File, line: &str, limit: u64) -> std::io::Result<()> {
    if limit == 0 {
        return Ok(());
    }
    let bytes = fit_line(line, limit);
    let len = file.metadata()?.len();
    let line_len = bytes.len() as u64;
    if len.saturating_add(line_len) > limit {
        // Освобождаем место до записи, чтобы файл не превысил лимит даже на мгновение.
        let keep = (limit / 2).min(limit - line_len);
        trim_to_tail(file, keep)?;
    }
    file.seek(SeekFrom::End(0))?;
    file.write_all(&bytes)?;
    file.flush()
}

/// Удобная обёртка для тестов: открывает файл и дописывает строку с лимитом.
#[cfg(test)]
fn append_limited(path: &Path, line: &str, limit: u64) -> std::io::Result<()> {
    let mut file = OpenOptions::new().create(true).read(true).write(true).open(path)?;
    append_to_file(&mut file, line, limit)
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
            let _ = append_to_file(file, &line, LOG_LIMIT);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_keeps_fresh_and_drops_old() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.log");
        let limit = 128;
        for i in 0..100 {
            append_limited(&path, &format!("line-{i:04}\n"), limit).unwrap();
            let len = std::fs::metadata(&path).unwrap().len();
            assert!(len <= limit, "файл вырос до {len} при лимите {limit}");
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("line-0099\n"));
        assert!(!text.contains("line-0000\n"));
        // Все строки целые: каждая начинается с line- и заканчивается переводом строки.
        assert!(text.ends_with('\n'));
        for line in text.lines() {
            assert!(line.starts_with("line-"), "обрезанная строка: {line:?}");
            assert_eq!(line.len(), 9);
        }
    }

    #[test]
    fn oversized_existing_file_is_trimmed_on_append() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.log");
        let old: String = (0..200).map(|i| format!("old-{i:04}\n")).collect();
        assert!(old.len() > 120);
        std::fs::write(&path, &old).unwrap();

        let limit = 120;
        append_limited(&path, "fresh\n", limit).unwrap();
        let len = std::fs::metadata(&path).unwrap().len();
        assert!(len <= limit, "файл не подрезан: {len} > {limit}");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("fresh\n"));
        assert!(!text.contains("old-0000\n"));
        assert!(text.ends_with("fresh\n"));
    }

    #[test]
    fn utf8_is_not_broken() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("utf8.log");
        let limit = 64;
        for i in 0..30 {
            let line = format!("строка-{i:02}: привет, мир! 🚀\n");
            append_limited(&path, &line, limit).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            assert!(bytes.len() as u64 <= limit);
            assert!(std::str::from_utf8(&bytes).is_ok(), "сломан UTF-8");
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("строка-29"));
    }

    #[test]
    fn single_line_longer_than_limit_is_truncated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.log");
        let limit = 32;
        let long = format!("{}{}\n", "Привет, мир! ".repeat(20), "хвост");
        append_limited(&path, &long, limit).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() as u64 <= limit);
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.ends_with('\n'));
        assert!(text.starts_with("Привет"));
    }

    #[test]
    fn read_log_reads_content_and_handles_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("read.log");
        assert_eq!(read_log_from(&path).unwrap(), "");
        std::fs::write(&path, "первая\nвторая\n").unwrap();
        assert_eq!(read_log_from(&path).unwrap(), "первая\nвторая\n");
        assert!(log_path().ends_with("swapable.log"));
    }

    #[test]
    fn real_limit_is_respected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("real.log");
        let mut file = OpenOptions::new().create(true).read(true).write(true).open(&path).unwrap();
        let chunk = format!("{}\n", "x".repeat(60_000));
        for i in 0..40 {
            let line = format!("{i:04} {chunk}");
            append_to_file(&mut file, &line, LOG_LIMIT).unwrap();
        }
        let len = std::fs::metadata(&path).unwrap().len();
        assert!(len <= LOG_LIMIT, "файл вырос до {len}");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("0039 "));
        assert!(!text.contains("0000 "));
    }
}
