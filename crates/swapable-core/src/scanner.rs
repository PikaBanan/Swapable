//! Параллельный обход папки и сбор информации о фотографиях.

use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use ignore::{DirEntry, WalkBuilder, WalkState};

use crate::error::{Error, Result};
use crate::model::days_from_civil;

pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub rel: String,
    pub mtime: i64,
    pub size: u64,
    pub date: i64,
}

/// Обходит папку и возвращает фотографии, отсортированные по дате снимка.
/// `progress` вызывается из одного потока с числом найденных файлов.
pub fn scan(root: &Path, progress: &dyn Fn(usize)) -> Result<Vec<ScannedFile>> {
    if !root.is_dir() {
        return Err(Error::FolderNotFound(root.display().to_string()));
    }

    let (tx, rx) = channel::<ScannedFile>();
    let root = Arc::new(root.to_path_buf());

    let mut builder = WalkBuilder::new(root.as_ref());
    builder
        .hidden(false)
        .ignore(false)
        .git_ignore(false)
        .git_exclude(false)
        .git_global(false)
        .parents(false)
        .require_git(false)
        .follow_links(false)
        .same_file_system(false);

    // Каждый поток обхода получает замыкание-посетителя и сразу отдаёт найденные файлы в канал.
    let runner = builder.build_parallel();
    runner.run(|| {
        let (tx, root) = (tx.clone(), root.clone());
        Box::new(move |entry: std::result::Result<DirEntry, ignore::Error>| -> WalkState {
            if let Ok(entry) = entry
                && entry.file_type().is_some_and(|t| t.is_file())
                && let Some(file) = inspect(&root, entry.path())
                && tx.send(file).is_err()
            {
                return WalkState::Quit;
            }
            WalkState::Continue
        })
    });
    drop(tx);

    let mut files = Vec::new();
    while let Ok(file) = rx.recv() {
        files.push(file);
        if files.len() % 256 == 0 {
            progress(files.len());
        }
    }
    progress(files.len());
    files.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.rel.cmp(&b.rel)));
    Ok(files)
}

fn inspect(root: &Path, path: &Path) -> Option<ScannedFile> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() == 0 {
        return None;
    }
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    let rel = path.strip_prefix(root).ok()?.to_string_lossy().into_owned();
    let date = if matches!(ext.as_str(), "jpg" | "jpeg") {
        exif_date(path).unwrap_or(mtime)
    } else {
        mtime
    };
    Some(ScannedFile {
        rel,
        mtime,
        size: meta.len(),
        date,
    })
}

/// Дата съёмки из EXIF (unix-время, UTC).
fn exif_date(path: &Path) -> Option<i64> {
    let file = std::fs::File::open(path).ok()?;
    let mut reader = std::io::BufReader::new(file);
    let exif = exif::Reader::new()
        .read_from_container(&mut reader)
        .ok()?;
    let field = exif
        .get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
        .or_else(|| exif.get_field(exif::Tag::DateTimeDigitized, exif::In::PRIMARY))?;
    let exif::Value::Ascii(values) = &field.value else {
        return None;
    };
    parse_exif_datetime(std::str::from_utf8(values.first()?).ok()?)
}

/// Разбирает `2024:03:12 10:11:12`.
fn parse_exif_datetime(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        std::str::from_utf8(&b[r]).ok()?.trim().parse().ok()
    };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, s) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, mo as u32, d as u32) * 86_400 + h * 3600 + mi * 60 + s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn exif_datetime_parses() {
        assert_eq!(parse_exif_datetime("2024:03:12 10:11:12"), Some(1_710_238_272));
        assert_eq!(parse_exif_datetime("bad"), None);
        assert_eq!(parse_exif_datetime("2024:13:12 10:11:12"), None);
    }

    #[test]
    fn scan_filters_and_sorts() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("b.jpg"), b"x");
        write(&dir.path().join("a.png"), b"x");
        write(&dir.path().join("notes.txt"), b"x");
        write(&dir.path().join("empty.jpg"), b"");
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        write(&dir.path().join("sub").join("c.webp"), b"x");

        let seen = std::cell::Cell::new(0);
        let files = scan(dir.path(), &|n| seen.set(n)).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.rel.as_str()).collect();

        // Всё создано в одну секунду: порядок внутри одной даты — по пути.
        assert_eq!(names, ["a.png", "b.jpg", "sub\\c.webp"]);
        assert_eq!(seen.get(), 3);
        assert!(files.iter().all(|f| f.size == 1));
    }

    #[test]
    fn missing_folder_is_an_error() {
        let err = scan(Path::new("Z:/no/such/dir"), &|_| {}).unwrap_err();
        assert!(matches!(err, Error::FolderNotFound(_)));
    }
}
