//! Применение черновика: в «Отборе» — копирование выбранного в «Лучшее»
//! без изменения оригиналов, в «Расхламлении» — удаление помеченных файлов
//! в корзину. Каждая операция пишется в журнал JSONL.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

use crate::model::{Action, MediaItem};
use crate::session::Session;
use crate::settings::WorkMode;

/// Что режим сделает по кнопке «Применить»: `(в корзину, скопировать в «Лучшее»)`.
/// В «Отборе» в корзину не отправляется ничего: оригиналы остаются нетронутыми,
/// а пропущенные карты (включая старые пометки `Delete` из черновика прежних
/// версий) просто игнорируются.
pub fn plan(mode: WorkMode, session: &Session) -> (Vec<MediaItem>, Vec<MediaItem>) {
    match mode {
        WorkMode::Curate => (session.items_with(Action::Delete), Vec::new()),
        WorkMode::Select => {
            let mut copy = session.items_with(Action::Keep);
            copy.extend(session.items_with(Action::Favorite));
            (Vec::new(), copy)
        }
    }
}

/// Папка для отобранных фото: рядом с исходной — `<имя> — Лучшее`.
pub fn best_dir_for(root: &Path) -> PathBuf {
    let Some(name) = root.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return root.join("Лучшее");
    };
    match root.parent() {
        Some(parent) => parent.join(format!("{name} — Лучшее")),
        None => root.join("Лучшее"),
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ApplyReport {
    /// Исходные пути, перемещённые в корзину.
    pub deleted: Vec<String>,
    pub deleted_bytes: u64,
    /// Пары (откуда, куда) для скопированных в «Лучшее» файлов.
    pub copied: Vec<(String, String)>,
    pub copied_bytes: u64,
    /// Куда складывались копии (если копирование вообще было).
    pub best_dir: Option<PathBuf>,
    pub failed: Vec<(String, String)>,
    pub log_path: Option<PathBuf>,
}

impl ApplyReport {
    /// Сколько файлов обработано с ошибкой и без.
    pub fn total(&self) -> usize {
        self.deleted.len() + self.copied.len() + self.failed.len()
    }
}

/// Применяет черновик: сначала копирует `copy` в «Лучшее» (`best_dir_for(root)`),
/// затем отправляет `delete` в корзину. `progress` вызывается после каждого файла.
pub fn apply(
    root: &Path,
    delete: &[MediaItem],
    copy: &[MediaItem],
    log_dir: &Path,
    progress: &dyn Fn(usize, usize),
) -> ApplyReport {
    let mut report = ApplyReport::default();
    let total = delete.len() + copy.len();
    if total == 0 {
        return report;
    }

    let _ = std::fs::create_dir_all(log_dir);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let log_path = log_dir.join(format!("apply-{stamp}.jsonl"));
    let mut log = OpenOptions::new().create(true).append(true).open(&log_path).ok();
    report.log_path = Some(log_path);

    let mut done = 0;

    if !copy.is_empty() {
        let best = best_dir_for(root);
        report.best_dir = Some(best.clone());
        for item in copy {
            let from = item.path(root);
            let shown_from = from.display().to_string();
            let outcome = copy_one(&from, &best, &item.rel);
            let ok = outcome.is_ok();
            let entry = match &outcome {
                Ok((dest, already)) => {
                    let shown_to = dest.display().to_string();
                    if !already {
                        report.copied.push((shown_from.clone(), shown_to.clone()));
                        report.copied_bytes += item.size;
                    }
                    Some((shown_to, already))
                }
                Err(e) => {
                    log::warn!("не удалось скопировать {}: {e}", shown_from);
                    report.failed.push((shown_from.clone(), e.to_string()));
                    None
                }
            };
            if let Some(log) = log.as_mut() {
                let line = json!({
                    "at": stamp,
                    "op": "copy",
                    "path": shown_from,
                    "dest": entry.as_ref().map(|(dest, _)| dest.as_str()),
                    "already": entry.as_ref().map(|(_, already)| *already),
                    "bytes": item.size,
                    "ok": ok,
                    "error": outcome.as_ref().err().map(|e| e.to_string()),
                });
                let _ = writeln!(log, "{line}");
            }
            done += 1;
            progress(done, total);
        }
    }

    for item in delete {
        let path = item.path(root);
        let shown = path.display().to_string();
        let outcome = trash::delete(&path);
        let ok = outcome.is_ok();
        match &outcome {
            Ok(()) => {
                report.deleted.push(shown.clone());
                report.deleted_bytes += item.size;
            }
            Err(e) => {
                log::warn!("не удалось удалить {}: {e}", shown);
                report.failed.push((shown.clone(), e.to_string()));
            }
        }
        if let Some(log) = log.as_mut() {
            let line = json!({
                "at": stamp,
                "op": "trash",
                "path": shown,
                "bytes": item.size,
                "ok": ok,
                "error": outcome.as_ref().err().map(|e| e.to_string()),
            });
            let _ = writeln!(log, "{line}");
        }
        done += 1;
        progress(done, total);
    }
    report
}

/// Копирует один файл в `best/<rel>`. Если там уже лежит файл того же размера,
/// он считается готовой копией (`already = true`). Если имя занято другим
/// файлом, подбирается свободное имя `имя (2).ext`.
fn copy_one(src: &Path, best: &Path, rel: &str) -> std::io::Result<(PathBuf, bool)> {
    let original = src.metadata()?;
    let dest = best.join(rel);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let dest = free_name(&dest, original.len())?;
    if let Some(existing) = dest_existing(&dest) {
        if existing == original.len() {
            return Ok((dest, true));
        }
    }

    // Пишем во временный файл рядом и переименовываем, чтобы в «Лучшем»
    // не осталось недокопированных половинок.
    let tmp = dest.with_file_name(format!(
        ".{}.swapable-tmp",
        dest.file_name().unwrap_or_default().to_string_lossy()
    ));
    let result = std::fs::copy(src, &tmp).and_then(|_| std::fs::rename(&tmp, &dest));
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok((dest, false))
}

/// Свободное имя для копии: само `dest`, либо `имя (2).ext`, `имя (3).ext`…
/// Если на `dest` уже лежит файл того же размера, возвращает его как есть.
fn free_name(dest: &Path, size: u64) -> std::io::Result<PathBuf> {
    if let Some(existing) = dest_existing(dest) {
        if existing == size {
            return Ok(dest.to_path_buf());
        }
        let stem = dest.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let ext = dest.extension().map(|e| e.to_string_lossy().into_owned());
        for n in 2..10_000u32 {
            let name = match &ext {
                Some(ext) => format!("{stem} ({n}).{ext}"),
                None => format!("{stem} ({n})"),
            };
            let candidate = dest.with_file_name(name);
            match dest_existing(&candidate) {
                None => return Ok(candidate),
                Some(existing) if existing == size => return Ok(candidate),
                Some(_) => continue,
            }
        }
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "нет свободного имени для копии"));
    }
    Ok(dest.to_path_buf())
}

fn dest_existing(path: &Path) -> Option<u64> {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => Some(meta.len()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(root: &Path, rel: &str) -> MediaItem {
        let path = root.join(rel);
        let meta = std::fs::metadata(&path).unwrap();
        MediaItem {
            id: 1,
            rel: rel.into(),
            name: rel.rsplit(['\\', '/']).next().unwrap_or(rel).into(),
            date: 0,
            mtime: 0,
            size: meta.len(),
        }
    }

    #[test]
    fn best_dir_sits_next_to_the_folder() {
        assert_eq!(
            best_dir_for(Path::new(r"C:\Photos\Trip")),
            PathBuf::from(r"C:\Photos\Trip — Лучшее")
        );
        assert_eq!(best_dir_for(Path::new("Trip")), PathBuf::from("Trip — Лучшее"));
    }

    #[test]
    fn copies_keep_structure_and_are_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Фото");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("a.jpg"), b"aaaa").unwrap();
        std::fs::write(root.join("sub").join("b.jpg"), b"bbbbbb").unwrap();
        let items = vec![item(&root, "a.jpg"), item(&root, "sub\\b.jpg")];
        let logs = dir.path().join("logs");

        let seen = std::cell::RefCell::new(Vec::new());
        let report = apply(&root, &[], &items, &logs, &|done, total| {
            seen.borrow_mut().push((done, total));
        });

        let best = dir.path().join("Фото — Лучшее");
        assert_eq!(report.best_dir.as_deref(), Some(best.as_path()));
        assert_eq!(report.copied.len(), 2);
        assert_eq!(report.copied_bytes, 10);
        assert!(report.failed.is_empty());
        assert_eq!(std::fs::read(best.join("a.jpg")).unwrap(), b"aaaa");
        assert_eq!(std::fs::read(best.join("sub").join("b.jpg")).unwrap(), b"bbbbbb");
        assert_eq!(*seen.borrow(), vec![(1, 2), (2, 2)]);
        // Исходники остались на месте.
        assert!(root.join("a.jpg").is_file());
        // Журнал содержит обе операции.
        let log = std::fs::read_to_string(report.log_path.unwrap()).unwrap();
        assert_eq!(log.lines().count(), 2);
        assert!(log.contains("\"op\":\"copy\""));

        // Повторное применение не плодит копии.
        let again = apply(&root, &[], &items, &logs, &|_, _| {});
        assert!(again.copied.is_empty());
        assert!(again.failed.is_empty());
        let names: Vec<_> = std::fs::read_dir(&best).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2); // a.jpg и sub
    }

    #[test]
    fn name_conflicts_get_a_suffix() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Фото");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.jpg"), b"new!").unwrap();
        let best = dir.path().join("Фото — Лучшее");
        std::fs::create_dir_all(&best).unwrap();
        std::fs::write(best.join("a.jpg"), b"old file").unwrap();

        let report = apply(&root, &[], &[item(&root, "a.jpg")], &dir.path().join("logs"), &|_, _| {});
        assert_eq!(report.copied.len(), 1);
        assert_eq!(std::fs::read(best.join("a (2).jpg")).unwrap(), b"new!");
        assert_eq!(std::fs::read(best.join("a.jpg")).unwrap(), b"old file");
        // Временных файлов не осталось.
        let leftovers: Vec<_> = std::fs::read_dir(&best)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("swapable-tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn missing_source_is_reported_as_failure() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Фото");
        std::fs::create_dir_all(&root).unwrap();
        let ghost = MediaItem { id: 9, rel: "ghost.jpg".into(), name: "ghost.jpg".into(), date: 0, mtime: 0, size: 4 };
        let report = apply(&root, &[], &[ghost], &dir.path().join("logs"), &|_, _| {});
        assert_eq!(report.failed.len(), 1);
        assert!(report.total() == 1);
    }

    fn item_with_id(root: &Path, id: i64, rel: &str) -> MediaItem {
        MediaItem { id, name: rel.into(), ..item(root, rel) }
    }

    #[test]
    fn select_mode_only_copies_and_never_deletes_originals() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Фото");
        std::fs::create_dir_all(&root).unwrap();
        let names = ["keep.jpg", "fav.jpg", "skip.jpg", "old.jpg"];
        for name in names {
            std::fs::write(root.join(name), name.as_bytes()).unwrap();
        }
        let items: Vec<MediaItem> = names
            .iter()
            .enumerate()
            .map(|(i, name)| item_with_id(&root, i as i64 + 1, name))
            .collect();
        let mut session = Session::new(items, Vec::new());
        assert!(session.decide(1, Action::Keep));
        assert!(session.decide(2, Action::Favorite));
        assert!(session.decide(3, Action::Skip));
        // Старая пометка на удаление из черновика прежней версии «Отбора».
        assert!(session.decide(4, Action::Delete));

        let (delete, copy) = plan(WorkMode::Select, &session);
        assert!(delete.is_empty(), "в «Отборе» в корзину не уходит ничего");
        assert_eq!(copy.iter().map(|i| i.id).collect::<Vec<_>>(), vec![1, 2]);

        let logs = dir.path().join("logs");
        let report = apply(&root, &delete, &copy, &logs, &|_, _| {});
        assert!(report.deleted.is_empty());
        assert!(report.deleted_bytes == 0);
        assert_eq!(report.copied.len(), 2);
        assert!(report.failed.is_empty());
        let best = dir.path().join("Фото — Лучшее");
        assert_eq!(std::fs::read(best.join("keep.jpg")).unwrap(), b"keep.jpg");
        assert_eq!(std::fs::read(best.join("fav.jpg")).unwrap(), b"fav.jpg");
        assert!(!best.join("skip.jpg").exists());
        assert!(!best.join("old.jpg").exists());
        // Все оригиналы на месте и байт в байт не изменились.
        for name in names {
            assert_eq!(std::fs::read(root.join(name)).unwrap(), name.as_bytes());
        }
        let log = std::fs::read_to_string(report.log_path.unwrap()).unwrap();
        assert_eq!(log.lines().count(), 2);
        assert!(!log.contains("\"op\":\"trash\""));

        // В «Расхламлении» тот же черновик удаляет только `Delete`, не трогая `Skip`.
        let (delete, copy) = plan(WorkMode::Curate, &session);
        assert_eq!(delete.iter().map(|i| i.id).collect::<Vec<_>>(), vec![4]);
        assert!(copy.is_empty());
    }
}
