//! Параллельный обход папки и сбор информации о фотографиях.

use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use ignore::{DirEntry, WalkBuilder, WalkState};

use crate::error::{Error, Result};
use crate::model::days_from_civil;
use crate::paths::THUMB_DIR;

/// Расширения, которые считаются фотографиями. Список широкий: обычные растровые
/// форматы декодирует `image`, а HEIC/HEIF, AVIF, RAW и прочее добирает системный
/// WIC (см. `thumbs::decode`), поэтому сюда входят и они.
pub const IMAGE_EXTENSIONS: &[&str] = &[
    // JPEG и его варианты
    "jpg", "jpeg", "jpe", "jfif", "jfi",
    // PNG, GIF, BMP, значки
    "png", "apng", "gif", "bmp", "dib", "ico",
    // WebP и современные контейнеры
    "webp", "avif", "heic", "heif", "hif", "jxl", "jp2", "j2k", "j2c", "jpx", "jpf",
    // TIFF
    "tif", "tiff",
    // Прочие растровые
    "tga", "dds", "hdr", "exr", "qoi", "pnm", "pbm", "pgm", "ppm", "pam", "pfm", "ff",
    // RAW с камер
    "dng", "cr2", "cr3", "crw", "nef", "nrw", "arw", "srf", "sr2", "raf", "orf", "rw2",
    "raw", "pef", "srw", "x3f", "3fr", "fff", "mef", "mos", "mrw", "erf", "kdc", "dcr",
    "rwl", "iiq", "cap",
];

/// Бывает ли в таком контейнере EXIF с датой съёмки. Для остальных форматов
/// (PNG, GIF, BMP…) лишний раз файл не читаем — датой будет время изменения.
fn reads_exif(ext: &str) -> bool {
    matches!(
        ext,
        "jpg" | "jpeg" | "jpe" | "jfif" | "jfi"
            | "tif" | "tiff"
            | "heic" | "heif" | "hif" | "avif"
            | "dng" | "cr2" | "cr3" | "crw" | "nef" | "nrw" | "arw" | "srf" | "sr2" | "raf"
            | "orf" | "rw2" | "raw" | "pef" | "srw" | "x3f" | "3fr" | "fff" | "mef" | "mos"
            | "mrw" | "erf" | "kdc" | "dcr" | "rwl" | "iiq" | "cap"
    )
}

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
        .same_file_system(false)
        // Служебную папку с миниатюрами не обходим на любой глубине,
        // даже если она скрытая или осталась от прошлого расположения.
        .filter_entry(|entry| {
            !(entry.file_type().is_some_and(|t| t.is_dir())
                && entry.file_name() == std::ffi::OsStr::new(THUMB_DIR))
        });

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
    let date = if reads_exif(&ext) { exif_date(path).unwrap_or(mtime) } else { mtime };
    Some(ScannedFile {
        rel,
        mtime,
        size: meta.len(),
        date,
    })
}

/// Дата съёмки из EXIF (unix-время, UTC).
fn exif_date(path: &Path) -> Option<i64> {
    use std::io::{BufRead, Read};
    let file = std::fs::File::open(path).ok()?;
    let mut reader = std::io::BufReader::new(file);
    let is_tiff = reader
        .fill_buf()
        .map(|b| b.starts_with(b"II*\0") || b.starts_with(b"MM\0*"))
        .unwrap_or(false);
    let exif = if is_tiff {
        // TIFF и RAW на его основе: EXIF лежит в начале, поэтому у 50-мегабайтного
        // RAW читаем только префикс, а целиком — лишь если в префиксе не разобралось.
        const PREFIX: u64 = 16 << 20;
        let mut buf = Vec::new();
        (&mut reader).take(PREFIX).read_to_end(&mut buf).ok()?;
        match exif::Reader::new().read_raw(buf.clone()) {
            Ok(exif) => exif,
            Err(_) => {
                reader.read_to_end(&mut buf).ok()?;
                exif::Reader::new().read_raw(buf).ok()?
            }
        }
    } else {
        exif::Reader::new().read_from_container(&mut reader).ok()?
    };

    // Ищем по номерам тегов: PIL и часть камер кладут DateTimeOriginal прямо
    // в IFD0 TIFF, где крейт не опознаёт тег как DateTimeOriginal.
    // 0x9003 — дата съёмки, 0x9004 — оцифровки, 0x0132 — изменения файла.
    for number in [0x9003u16, 0x9004, 0x0132] {
        for field in exif.fields() {
            if field.tag.number() != number {
                continue;
            }
            let exif::Value::Ascii(values) = &field.value else { continue };
            let Some(raw) = values.first() else { continue };
            let Ok(text) = std::str::from_utf8(raw) else { continue };
            if let Some(date) = parse_exif_datetime(text) {
                return Some(date);
            }
        }
    }
    None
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
    fn tiff_date_original_in_ifd0_is_read() {
        // Минимальный TIFF: DateTimeOriginal лежит прямо в IFD0 (так пишет PIL).
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dated.tif");
        let text = b"2023:05:17 12:34:56\0";
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II*\0");
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x9003u16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&(text.len() as u32).to_le_bytes());
        tiff.extend_from_slice(&26u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(text);
        std::fs::write(&path, tiff).unwrap();

        let files = scan(dir.path(), &|_| {}).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].date, 1_684_326_896);
    }

    #[test]
    fn scan_accepts_wide_format_set() {
        let dir = tempfile::tempdir().unwrap();
        let expected = ["a.heic", "b.heif", "c.avif", "d.tiff", "e.dng", "f.cr3", "g.jxl", "h.tga", "i.qoi"];
        for name in expected {
            write(&dir.path().join(name), b"x");
        }
        write(&dir.path().join("notes.txt"), b"x");

        let files = scan(dir.path(), &|_| {}).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(names.len(), expected.len());
        for name in expected {
            assert!(names.contains(&name), "{name} пропал при сканировании");
        }
    }

    #[test]
    fn scan_skips_thumb_dir_at_any_depth() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("a.jpg"), b"x");
        let root_thumbs = dir.path().join(THUMB_DIR).join("bucket");
        std::fs::create_dir_all(&root_thumbs).unwrap();
        write(&root_thumbs.join("1-1.jpg"), b"x");

        let nested = dir.path().join("sub");
        let nested_thumbs = nested.join(THUMB_DIR).join("bucket");
        std::fs::create_dir_all(&nested_thumbs).unwrap();
        write(&nested.join("b.png"), b"x");
        write(&nested_thumbs.join("2-2.jpg"), b"x");

        let files = scan(dir.path(), &|_| {}).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(names, ["a.jpg", "sub\\b.png"]);
    }

    #[test]
    fn missing_folder_is_an_error() {
        let err = scan(Path::new("Z:/no/such/dir"), &|_| {}).unwrap_err();
        assert!(matches!(err, Error::FolderNotFound(_)));
    }
}
