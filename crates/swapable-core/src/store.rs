//! SQLite-хранилище: папки, индекс файлов, черновик решений, настройки.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Transaction};

use crate::error::{Error, Result};
use crate::model::{Action, MediaItem};
use crate::scanner::ScannedFile;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS folders (
    id          INTEGER PRIMARY KEY,
    path        TEXT NOT NULL UNIQUE,
    last_opened INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS files (
    id         INTEGER PRIMARY KEY,
    folder_id  INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    rel        TEXT NOT NULL,
    mtime      INTEGER NOT NULL,
    size       INTEGER NOT NULL,
    UNIQUE (folder_id, rel)
);
CREATE INDEX IF NOT EXISTS files_folder ON files(folder_id);
CREATE TABLE IF NOT EXISTS decisions (
    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    file_id   INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    action    TEXT NOT NULL,
    pos       INTEGER NOT NULL,
    at        INTEGER NOT NULL,
    PRIMARY KEY (folder_id, file_id)
);
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRow {
    pub id: i64,
    pub path: PathBuf,
    pub last_opened: i64,
}

pub struct Store {
    conn: Connection,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn file_name(rel: &str) -> String {
    rel.rsplit(['\\', '/']).next().unwrap_or(rel).to_string()
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Store { conn })
    }

    // ---- Папки -------------------------------------------------------------

    pub fn get_or_create_folder(&self, path: &Path) -> Result<i64> {
        let p = path.to_string_lossy().into_owned();
        self.conn.execute(
            "INSERT OR IGNORE INTO folders (path) VALUES (?1)",
            params![p],
        )?;
        Ok(self.conn.query_row(
            "SELECT id FROM folders WHERE path = ?1",
            params![p],
            |r| r.get(0),
        )?)
    }

    pub fn touch_folder(&self, id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE folders SET last_opened = ?1 WHERE id = ?2",
            params![now(), id],
        )?;
        Ok(())
    }

    pub fn recent_folders(&self, limit: usize) -> Result<Vec<FolderRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, path, last_opened FROM folders ORDER BY last_opened DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(FolderRow {
                id: r.get(0)?,
                path: PathBuf::from(r.get::<_, String>(1)?),
                last_opened: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Все известные папки в детерминированном порядке (по id).
    pub fn all_folders(&self) -> Result<Vec<FolderRow>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, path, last_opened FROM folders ORDER BY id ASC")?;
        let rows = stmt.query_map([], |r| {
            Ok(FolderRow {
                id: r.get(0)?,
                path: PathBuf::from(r.get::<_, String>(1)?),
                last_opened: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Путь папки по id или `None`, если записи нет.
    pub fn folder_path(&self, id: i64) -> Result<Option<PathBuf>> {
        Ok(self
            .conn
            .query_row(
                "SELECT path FROM folders WHERE id = ?1",
                params![id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .map(PathBuf::from))
    }

    // ---- Файлы -------------------------------------------------------------

    /// Сверяет индекс папки с содержимым диска и возвращает элементы в порядке `files`.
    pub fn sync_files(&self, folder_id: i64, files: &[ScannedFile]) -> Result<Vec<MediaItem>> {
        let tx = self.conn.unchecked_transaction()?;

        let mut existing: HashMap<String, (i64, i64, i64)> = HashMap::new();
        {
            let mut stmt = tx.prepare("SELECT id, rel, mtime, size FROM files WHERE folder_id = ?1")?;
            let rows = stmt.query_map(params![folder_id], |r| {
                Ok((
                    r.get::<_, String>(1)?,
                    (r.get::<_, i64>(0)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?),
                ))
            })?;
            for row in rows {
                let (rel, value) = row?;
                existing.insert(rel, value);
            }
        }

        let mut items = Vec::with_capacity(files.len());
        {
            let mut insert = tx
                .prepare("INSERT INTO files (folder_id, rel, mtime, size) VALUES (?1, ?2, ?3, ?4)")?;
            let mut update = tx.prepare("UPDATE files SET mtime = ?2, size = ?3 WHERE id = ?1")?;
            for file in files {
                let id = match existing.remove(&file.rel) {
                    Some((id, mtime, size)) => {
                        if mtime != file.mtime || size != file.size as i64 {
                            update.execute(params![id, file.mtime, file.size as i64])?;
                        }
                        id
                    }
                    None => {
                        insert.execute(params![
                            folder_id,
                            file.rel,
                            file.mtime,
                            file.size as i64
                        ])?;
                        tx.last_insert_rowid()
                    }
                };
                items.push(MediaItem {
                    id,
                    name: file_name(&file.rel),
                    rel: file.rel.clone(),
                    date: file.date,
                    mtime: file.mtime,
                    size: file.size,
                });
            }
        }

        let vanished: Vec<i64> = existing.values().map(|(id, _, _)| *id).collect();
        delete_files(&tx, &vanished)?;

        tx.commit()?;
        Ok(items)
    }

    pub fn remove_files(&self, ids: &[i64]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        delete_files(&tx, ids)?;
        tx.commit()?;
        Ok(())
    }

    // ---- Черновик решений ---------------------------------------------------

    /// Решения в порядке их принятия (последнее — в конце).
    pub fn pending_decisions(&self, folder_id: i64) -> Result<Vec<(i64, Action)>> {
        let mut stmt = self.conn.prepare(
            "SELECT file_id, action FROM decisions WHERE folder_id = ?1 ORDER BY pos ASC",
        )?;
        let rows = stmt.query_map(params![folder_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, action) = row?;
            if let Some(action) = Action::parse(&action) {
                out.push((id, action));
            }
        }
        Ok(out)
    }

    pub fn add_decision(&self, folder_id: i64, file_id: i64, action: Action) -> Result<()> {
        let pos: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(pos), 0) + 1 FROM decisions WHERE folder_id = ?1",
            params![folder_id],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "INSERT OR REPLACE INTO decisions (folder_id, file_id, action, pos, at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![folder_id, file_id, action.as_str(), pos, now()],
        )?;
        Ok(())
    }

    pub fn remove_decision(&self, folder_id: i64, file_id: i64) -> Result<()> {
        self.conn.execute(
            "DELETE FROM decisions WHERE folder_id = ?1 AND file_id = ?2",
            params![folder_id, file_id],
        )?;
        Ok(())
    }

    pub fn clear_decisions(&self, folder_id: i64) -> Result<usize> {
        Ok(self.conn.execute(
            "DELETE FROM decisions WHERE folder_id = ?1",
            params![folder_id],
        )?)
    }

    // ---- Настройки ---------------------------------------------------------

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        ).optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }
}

fn delete_files(tx: &Transaction<'_>, ids: &[i64]) -> Result<()> {
    for chunk in ids.chunks(500) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!("DELETE FROM files WHERE id IN ({placeholders})");
        tx.execute(&sql, rusqlite::params_from_iter(chunk.iter()))?;
    }
    Ok(())
}

/// Сообщение для пользователя, если хранилище недоступно из-за паники в другом потоке.
pub fn poisoned() -> Error {
    Error::Internal("хранилище недоступно".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(rel: &str, mtime: i64) -> ScannedFile {
        ScannedFile { rel: rel.into(), mtime, size: 10, date: mtime }
    }

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("db.sqlite")).unwrap();
        (dir, store)
    }

    #[test]
    fn sync_assigns_stable_ids_and_drops_vanished() {
        let (_dir, store) = open();
        let folder = store.get_or_create_folder(Path::new("C:/photos")).unwrap();
        assert_eq!(folder, store.get_or_create_folder(Path::new("C:/photos")).unwrap());

        let first = store.sync_files(folder, &[file("a.jpg", 1), file("b.jpg", 1)]).unwrap();
        assert_eq!(first.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["a.jpg", "b.jpg"]);

        let second = store.sync_files(folder, &[file("a.jpg", 2), file("c.jpg", 1)]).unwrap();
        assert_eq!(second[0].id, first[0].id, "id файла не меняется между сканами");
        assert_eq!(second[0].mtime, 2);
        assert_eq!(second[1].name, "c.jpg");

        let count: i64 = store.conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 2, "исчезнувший файл удаляется из индекса");
    }

    #[test]
    fn decisions_are_ordered_and_undoable() {
        let (_dir, store) = open();
        let folder = store.get_or_create_folder(Path::new("C:/photos")).unwrap();
        let items = store.sync_files(folder, &[file("a.jpg", 1), file("b.jpg", 1)]).unwrap();
        let (a, b) = (items[0].id, items[1].id);

        store.add_decision(folder, a, Action::Delete).unwrap();
        store.add_decision(folder, b, Action::Keep).unwrap();
        assert_eq!(
            store.pending_decisions(folder).unwrap(),
            vec![(a, Action::Delete), (b, Action::Keep)]
        );

        store.remove_decision(folder, a).unwrap();
        assert_eq!(store.pending_decisions(folder).unwrap(), vec![(b, Action::Keep)]);

        assert_eq!(store.clear_decisions(folder).unwrap(), 1);
        assert!(store.pending_decisions(folder).unwrap().is_empty());
    }

    #[test]
    fn removing_a_file_drops_its_decision() {
        let (_dir, store) = open();
        let folder = store.get_or_create_folder(Path::new("C:/photos")).unwrap();
        let items = store.sync_files(folder, &[file("a.jpg", 1)]).unwrap();
        store.add_decision(folder, items[0].id, Action::Delete).unwrap();
        store.remove_files(&[items[0].id]).unwrap();
        assert!(store.pending_decisions(folder).unwrap().is_empty());
    }

    #[test]
    fn settings_roundtrip() {
        let (_dir, store) = open();
        assert_eq!(store.get_setting("x").unwrap(), None);
        store.set_setting("x", "1").unwrap();
        store.set_setting("x", "2").unwrap();
        assert_eq!(store.get_setting("x").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn all_folders_returns_every_folder() {
        let (_dir, store) = open();
        for i in 0..9 {
            store.get_or_create_folder(Path::new(&format!("C:/f{i}"))).unwrap();
        }
        let all = store.all_folders().unwrap();
        assert_eq!(all.len(), 9);
        assert_eq!(all.iter().map(|f| f.path.to_string_lossy().into_owned()).collect::<Vec<_>>(), (0..9).map(|i| format!("C:/f{i}")).collect::<Vec<_>>());
    }

    #[test]
    fn folder_path_finds_existing_and_missing() {
        let (_dir, store) = open();
        let id = store.get_or_create_folder(Path::new("C:/photos")).unwrap();
        assert_eq!(store.folder_path(id).unwrap(), Some(PathBuf::from("C:/photos")));
        assert_eq!(store.folder_path(id + 100).unwrap(), None);
    }

    #[test]
    fn recent_folders_are_newest_first() {
        let (_dir, store) = open();
        let a = store.get_or_create_folder(Path::new("C:/a")).unwrap();
        let b = store.get_or_create_folder(Path::new("C:/b")).unwrap();
        store.touch_folder(a).unwrap();
        store.touch_folder(b).unwrap();
        let recent = store.recent_folders(5).unwrap();
        assert_eq!(recent.iter().map(|f| f.path.to_str().unwrap()).collect::<Vec<_>>(), ["C:/b", "C:/a"]);
    }
}
