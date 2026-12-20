//! Фасад ядра: им пользуется приложение. Долгая работа уходит в фоновые
//! потоки, результаты приходят через переданные замыкания.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use crate::apply::{self, ApplyReport};
use crate::error::{Error, Result};
use crate::model::{Action, MediaItem};
use crate::paths;
use crate::scanner;
use crate::settings::{Settings, ThumbLocation};
use crate::store::{self, FolderRow, Store};
use crate::thumbs::{self, ThumbEvent, ThumbGate, ThumbJob, ThumbPool, ThumbScope};

#[derive(Debug)]
pub enum ScanEvent {
    Progress(usize),
    Done(ScanResult),
    Failed(String),
}

#[derive(Debug)]
pub struct ScanResult {
    pub folder_id: i64,
    pub root: PathBuf,
    pub items: Vec<MediaItem>,
    /// Черновик, оставшийся с прошлого раза.
    pub decisions: Vec<(i64, Action)>,
}

#[derive(Debug)]
pub enum ApplyEvent {
    Progress { done: usize, total: usize },
    Done(ApplyReport),
    Failed(String),
}

/// Итог очистки превью в обоих местах хранения.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClearReport {
    pub files: u64,
    pub bytes: u64,
    /// Сколько папок с фото, где была служебная папка `.swapable-thumbs`, очищено.
    pub folders: usize,
    /// Сколько записей из базы пропущено: папки нет на диске или она недоступна.
    pub skipped: usize,
}

#[derive(Debug)]
pub enum ClearEvent {
    Done(ClearReport),
    Failed(String),
}

pub type ScanReport = Arc<dyn Fn(ScanEvent) + Send + Sync + 'static>;
pub type ApplyReportFn = Arc<dyn Fn(ApplyEvent) + Send + Sync + 'static>;
pub type ClearReportFn = Arc<dyn Fn(ClearEvent) + Send + Sync + 'static>;

pub struct Engine {
    store: Arc<Mutex<Store>>,
    cache: PathBuf,
    thumbs: Mutex<Option<ThumbPool>>,
    /// Текущее поколение кэша и место хранения. Общее с воркерами миниатюр.
    gate: Arc<ThumbGate>,
}

fn read_settings(store: &Store) -> Settings {
    store
        .get_setting("settings")
        .ok()
        .flatten()
        .map(|v| Settings::from_json(&v))
        .unwrap_or_default()
}

impl Engine {
    pub fn open() -> Result<Engine> {
        let store = Store::open(&paths::db_path())?;
        Engine::from_store(store, paths::cache_dir())
    }

    fn from_store(store: Store, cache: PathBuf) -> Result<Engine> {
        let settings = read_settings(&store);
        let gate = Arc::new(ThumbGate::new(
            settings.thumb_epoch,
            settings.thumb_location,
        ));
        Ok(Engine {
            store: Arc::new(Mutex::new(store)),
            cache,
            thumbs: Mutex::new(None),
            gate,
        })
    }

    /// Запускает потоки генерации миниатюр. Результаты приходят в `results`.
    pub fn start_thumbs(&self, threads: usize, results: Sender<ThumbEvent>) {
        let pool = ThumbPool::new(threads, results, self.gate.clone());
        *self.thumbs.lock().unwrap_or_else(|e| e.into_inner()) = Some(pool);
    }

    pub fn request_thumb(&self, folder_id: i64, root: &Path, item: &MediaItem) {
        let pool = self.thumbs.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pool) = pool.as_ref() else { return };
        let config = self.gate.config();
        let (scope, dst, hide_dir) = match config.location {
            ThumbLocation::AppData => (
                thumbs::app_scope().to_string(),
                thumbs::file_for(&self.cache, item.id, item.mtime),
                None,
            ),
            ThumbLocation::Folder => (
                thumbs::folder_scope(folder_id),
                thumbs::folder_file_for(root, item.id, item.mtime),
                Some(thumbs::folder_thumbs_dir(root)),
            ),
        };
        let url = thumbs::url_for(&scope, config.epoch, item.id, item.mtime);
        pool.submit(ThumbJob {
            id: item.id,
            epoch: config.epoch,
            url,
            src: item.path(root),
            dst,
            hide_dir,
        });
    }

    pub fn thumb_url(&self, folder_id: i64, item: &MediaItem) -> String {
        let config = self.gate.config();
        let scope = match config.location {
            ThumbLocation::AppData => thumbs::app_scope().to_string(),
            ThumbLocation::Folder => thumbs::folder_scope(folder_id),
        };
        thumbs::url_for(&scope, config.epoch, item.id, item.mtime)
    }

    /// Файл кэша по пути из запроса `swapable://…` или `None`, если запрос чужой
    /// либо относится к устаревшему поколению.
    pub fn resolve_thumb(&self, url_path: &str) -> Option<PathBuf> {
        let parsed = thumbs::parse_url(url_path)?;
        let config = self.gate.config();
        if parsed.epoch != config.epoch {
            return None;
        }
        match parsed.scope {
            ThumbScope::App => Some(thumbs::app_file_for_ref(&self.cache, &parsed)),
            ThumbScope::Folder(folder_id) => {
                let root = self.lock_store().ok()?.folder_path(folder_id).ok()??;
                Some(thumbs::folder_file_for_ref(&root, &parsed))
            }
        }
    }

    // ---- Настройки и папки --------------------------------------------------

    pub fn settings(&self) -> Settings {
        self.lock_store()
            .map(|store| read_settings(&store))
            .unwrap_or_default()
    }

    /// Атомарно меняет настройки в базе. Смена места превью увеличивает поколение
    /// кэша и обновляет ворота воркеров; UI получает уже новые настройки.
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<Settings> {
        let store = self.lock_store()?;
        let mut settings = read_settings(&store);
        change(&mut settings);
        let mut gate = self.gate.lock();
        let location_changed = settings.thumb_location != gate.location;
        settings.thumb_epoch = if location_changed {
            gate.epoch.wrapping_add(1)
        } else {
            gate.epoch
        };
        store.set_setting("settings", &settings.to_json())?;
        gate.epoch = settings.thumb_epoch;
        gate.location = settings.thumb_location;
        Ok(settings)
    }

    /// Сохраняет снимок настроек целиком (например, `last_folder` после скана).
    /// Служебное поколение ведёт ядро: смена места в снимке тоже увеличит epoch.
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        let store = self.lock_store()?;
        let mut next = settings.clone();
        let mut gate = self.gate.lock();
        let location_changed = next.thumb_location != gate.location;
        next.thumb_epoch = if location_changed {
            gate.epoch.wrapping_add(1)
        } else {
            gate.epoch
        };
        store.set_setting("settings", &next.to_json())?;
        gate.epoch = next.thumb_epoch;
        gate.location = next.thumb_location;
        Ok(())
    }

    pub fn recent_folders(&self) -> Vec<FolderRow> {
        self.lock_store()
            .and_then(|s| s.recent_folders(6))
            .unwrap_or_default()
    }

    // ---- Очистка превью -----------------------------------------------------

    /// Удаляет превью из данных программы и `.swapable-thumbs` во всех папках,
    /// которые когда-либо открывались. Работает в фоне; поколение кэша растёт
    /// до начала удаления, а ворота держатся, пока идёт очистка, поэтому
    /// задачи генерации, оставшиеся в полёте, ничего не запишут после неё.
    pub fn clear_previews(&self, report: ClearReportFn) {
        let store = self.store.clone();
        let cache = self.cache.clone();
        let gate = self.gate.clone();
        let spawned = std::thread::Builder::new()
            .name("swapable-clear-thumbs".into())
            .spawn({
                let report = report.clone();
                move || {
                let prepared = (|| -> Result<Vec<PathBuf>> {
                    let store_guard = store.lock().map_err(|_| store::poisoned())?;
                    let folders = store_guard.all_folders()?;
                    let mut settings = read_settings(&store_guard);
                    let mut gate_guard = gate.lock();
                    settings.thumb_epoch = gate_guard.epoch.wrapping_add(1);
                    store_guard.set_setting("settings", &settings.to_json())?;
                    gate_guard.epoch = settings.thumb_epoch;
                    gate_guard.location = settings.thumb_location;
                    drop(gate_guard);
                    Ok(folders.into_iter().map(|f| f.path).collect())
                })();

                let folders = match prepared {
                    Ok(folders) => folders,
                    Err(e) => {
                        log::warn!("очистка превью не началась: {e}");
                        report(ClearEvent::Failed(e.to_string()));
                        return;
                    }
                };

                // Держим ворота на время удаления: старые воркеры уже отсеяны
                // новым поколением, а новые не смогут писать, пока идёт очистка.
                let _deleting = gate.lock();
                let mut total = ClearReport::default();

                let app_removed = thumbs::remove_tree(&thumbs::app_thumbs_dir(&cache));
                total.files += app_removed.files;
                total.bytes += app_removed.bytes;
                if app_removed.errors > 0 {
                    log::warn!(
                        "очистка превью: {} ошибок в кэше данных программы",
                        app_removed.errors
                    );
                }

                for folder in folders {
                    if !folder.is_dir() {
                        total.skipped += 1;
                        log::info!(
                            "очистка превью: папка недоступна, пропущена: {}",
                            folder.display()
                        );
                        continue;
                    }
                    let dir = thumbs::folder_thumbs_dir(&folder);
                    let removed = thumbs::remove_tree(&dir);
                    if removed.existed {
                        total.files += removed.files;
                        total.bytes += removed.bytes;
                        total.folders += 1;
                        if removed.errors > 0 {
                            log::warn!(
                                "очистка превью: {} ошибок в {}",
                                removed.errors,
                                dir.display()
                            );
                        }
                    }
                }
                drop(_deleting);

                log::info!(
                    "очистка превью: удалено {} файлов ({} байт) в {} папках, пропущено папок: {}",
                    total.files,
                    total.bytes,
                    total.folders,
                    total.skipped
                );
                report(ClearEvent::Done(total));
                }
            });
        if spawned.is_err() {
            report(ClearEvent::Failed(
                "не удалось запустить очистку превью".into(),
            ));
        }
    }

    // ---- Скан ---------------------------------------------------------------

    /// Сканирует папку в фоне и сверяет её с индексом.
    pub fn scan(&self, root: PathBuf, report: ScanReport) {
        let store = self.store.clone();
        let spawned = std::thread::Builder::new()
            .name("swapable-scan".into())
            .spawn({
                let report = report.clone();
                move || {
                    let files = match scanner::scan(&root, &|n| report(ScanEvent::Progress(n))) {
                        Ok(files) => files,
                        Err(e) => return report(ScanEvent::Failed(e.to_string())),
                    };
                    let result = store
                        .lock()
                        .map_err(|_| store::poisoned())
                        .and_then(|store| {
                            let folder_id = store.get_or_create_folder(&root)?;
                            let items = store.sync_files(folder_id, &files)?;
                            let decisions = store.pending_decisions(folder_id)?;
                            store.touch_folder(folder_id)?;
                            Ok(ScanResult {
                                folder_id,
                                root: root.clone(),
                                items,
                                decisions,
                            })
                        });
                    match result {
                        Ok(result) => report(ScanEvent::Done(result)),
                        Err(e) => report(ScanEvent::Failed(e.to_string())),
                    }
                }
            });
        if spawned.is_err() {
            report(ScanEvent::Failed(
                "не удалось запустить сканирование".into(),
            ));
        }
    }

    // ---- Черновик -----------------------------------------------------------

    pub fn record(&self, folder_id: i64, file_id: i64, action: Action) -> Result<()> {
        self.lock_store()?.add_decision(folder_id, file_id, action)
    }

    pub fn undo(&self, folder_id: i64, file_id: i64) -> Result<()> {
        self.lock_store()?.remove_decision(folder_id, file_id)
    }

    pub fn clear_draft(&self, folder_id: i64) -> Result<usize> {
        self.lock_store()?.clear_decisions(folder_id)
    }

    // ---- Применение ---------------------------------------------------------

    /// Применяет черновик в фоне: копирует `copy` в «Лучшее», отправляет `delete`
    /// в корзину и очищает черновик папки. Удалённые файлы убираются из индекса;
    /// в «Отборе» `delete` пуст, поэтому оригиналы остаются нетронутыми.
    pub fn apply(
        &self,
        folder_id: i64,
        root: PathBuf,
        delete: Vec<MediaItem>,
        copy: Vec<MediaItem>,
        report: ApplyReportFn,
    ) {
        let store = self.store.clone();
        let log_dir = paths::log_dir();
        let spawned = std::thread::Builder::new()
            .name("swapable-apply".into())
            .spawn({
                let report = report.clone();
                move || {
                    let gone: Vec<i64> = delete.iter().map(|i| i.id).collect();
                    let result = apply::apply(&root, &delete, &copy, &log_dir, &|done, total| {
                        report(ApplyEvent::Progress { done, total });
                    });
                    let cleanup = store
                        .lock()
                        .map_err(|_| store::poisoned())
                        .and_then(|store| {
                            store.clear_decisions(folder_id)?;
                            store.remove_files(&gone)
                        });
                    if let Err(e) = cleanup {
                        log::warn!("не удалось обновить индекс после применения: {e}");
                    }
                    report(ApplyEvent::Done(result));
                }
            });
        if spawned.is_err() {
            report(ApplyEvent::Failed("не удалось запустить применение".into()));
        }
    }

    fn lock_store(&self) -> std::result::Result<std::sync::MutexGuard<'_, Store>, Error> {
        self.store.lock().map_err(|_| store::poisoned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    use crate::paths::THUMB_DIR;

    fn engine_with(dir: &Path, folders: &[PathBuf], settings: &Settings) -> (Engine, Vec<i64>) {
        let store = Store::open(&dir.join("db.sqlite")).unwrap();
        let ids = folders
            .iter()
            .map(|folder| store.get_or_create_folder(folder).unwrap())
            .collect();
        store.set_setting("settings", &settings.to_json()).unwrap();
        let engine = Engine::from_store(store, dir.join("cache")).unwrap();
        (engine, ids)
    }

    fn media(id: i64, mtime: i64) -> MediaItem {
        MediaItem {
            id,
            name: format!("{id}.jpg"),
            rel: format!("{id}.jpg"),
            date: mtime,
            mtime,
            size: 10,
        }
    }

    fn wait_clear(engine: &Engine) -> ClearReport {
        let (tx, rx) = mpsc::channel();
        engine.clear_previews(Arc::new(move |event| {
            let _ = tx.send(event);
        }));
        match rx
            .recv_timeout(Duration::from_secs(10))
            .expect("очистка не ответила")
        {
            ClearEvent::Done(report) => report,
            ClearEvent::Failed(message) => panic!("очистка не удалась: {message}"),
        }
    }

    #[test]
    fn clear_previews_removes_both_places_and_keeps_originals() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let missing = dir.path().join("missing");
        let c = dir.path().join("c");
        for folder in [&a, &b, &c] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join("original.jpg"), b"original").unwrap();
        }
        std::fs::create_dir_all(cache.join("thumbs").join("01")).unwrap();
        std::fs::write(cache.join("thumbs").join("01").join("1-2.jpg"), b"123").unwrap();
        for (folder, bytes) in [(&a, &b"12345"[..]), (&b, &b"1"[..])] {
            let thumbs = folder.join(THUMB_DIR).join("00");
            std::fs::create_dir_all(&thumbs).unwrap();
            std::fs::write(thumbs.join("2-3.jpg"), bytes).unwrap();
        }

        let (engine, _) = engine_with(
            dir.path(),
            &[a.clone(), b.clone(), missing, c.clone()],
            &Settings::default(),
        );
        let report = wait_clear(&engine);

        assert_eq!(report.files, 3);
        assert_eq!(report.bytes, 9);
        assert_eq!(report.folders, 2);
        assert_eq!(report.skipped, 1);
        assert!(!cache.join("thumbs").exists());
        assert!(!a.join(THUMB_DIR).exists());
        assert!(!b.join(THUMB_DIR).exists());
        for folder in [&a, &b, &c] {
            assert_eq!(
                std::fs::read(folder.join("original.jpg")).unwrap(),
                b"original"
            );
        }
        assert_eq!(engine.settings().thumb_epoch, 1);
    }

    #[test]
    fn folder_scope_uses_id_and_epoch_and_rejects_stale_urls() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("photos");
        std::fs::create_dir_all(&root).unwrap();
        let (engine, ids) = engine_with(dir.path(), &[root.clone()], &Settings::default());
        let folder_id = ids[0];
        let item = media(300, 42);

        let app_url = engine.thumb_url(folder_id, &item);
        assert!(app_url.contains("/app/0/"), "{app_url}");

        let updated = engine
            .update_settings(|s| s.thumb_location = ThumbLocation::Folder)
            .unwrap();
        assert_eq!(updated.thumb_epoch, 1);
        let url = engine.thumb_url(folder_id, &item);
        assert!(url.contains(&format!("/f{folder_id}/1/")), "{url}");

        let path = engine
            .resolve_thumb(&format!("/thumb/f{folder_id}/1/2c/300-42.jpg"))
            .unwrap();
        assert_eq!(path, root.join(THUMB_DIR).join("2c").join("300-42.jpg"));
        // Старое поколение больше не отдаётся.
        assert!(
            engine
                .resolve_thumb(&format!("/thumb/f{folder_id}/0/2c/300-42.jpg"))
                .is_none()
        );
        assert!(engine.resolve_thumb("/thumb/app/0/2c/300-42.jpg").is_none());
    }

    #[test]
    fn folder_mode_worker_writes_thumbnail_next_to_originals() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("photos");
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("7.jpg");
        image::RgbImage::from_fn(64, 48, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 120])
        })
        .save(&src)
        .unwrap();

        let settings = Settings {
            thumb_location: ThumbLocation::Folder,
            ..Settings::default()
        };
        let (engine, ids) = engine_with(dir.path(), &[root.clone()], &settings);
        let folder_id = ids[0];
        let (tx, rx) = mpsc::channel();
        engine.start_thumbs(1, tx);
        let item = media(7, 42);
        engine.request_thumb(folder_id, &root, &item);

        let event = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("миниатюра не готова");
        match event {
            ThumbEvent::Ready { id, epoch, url } => {
                assert_eq!((id, epoch), (7, 0));
                assert!(url.contains(&format!("/f{folder_id}/0/")), "{url}");
            }
            other => panic!("неожиданное событие: {other:?}"),
        }

        let thumb = root.join(THUMB_DIR).join("07").join("7-42.jpg");
        assert!(thumb.is_file());
        assert!(src.is_file(), "оригинал не тронут");
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::fs::MetadataExt;
            let meta = std::fs::metadata(root.join(THUMB_DIR)).unwrap();
            assert_ne!(
                meta.file_attributes() & 0x2,
                0,
                "папка превью должна быть скрытой"
            );
        }

        let report = wait_clear(&engine);
        assert_eq!(report.files, 1);
        assert!(!root.join(THUMB_DIR).exists());
        assert!(src.is_file());
    }

    #[test]
    fn updating_other_settings_keeps_epoch() {
        let dir = tempfile::tempdir().unwrap();
        let (engine, _) = engine_with(dir.path(), &[], &Settings::default());
        let updated = engine.update_settings(|s| s.reduce_motion = true).unwrap();
        assert_eq!(updated.thumb_epoch, 0);
        let updated = engine
            .update_settings(|s| s.thumb_location = ThumbLocation::Folder)
            .unwrap();
        assert_eq!(updated.thumb_epoch, 1);
        let updated = engine.update_settings(|s| s.reduce_motion = false).unwrap();
        assert_eq!(updated.thumb_epoch, 1);
        assert_eq!(updated.thumb_location, ThumbLocation::Folder);
    }
}
