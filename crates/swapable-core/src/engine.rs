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
use crate::settings::Settings;
use crate::store::{self, FolderRow, Store};
use crate::thumbs::{self, ThumbEvent, ThumbJob, ThumbPool};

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

pub type ScanReport = Arc<dyn Fn(ScanEvent) + Send + Sync + 'static>;
pub type ApplyReportFn = Arc<dyn Fn(ApplyEvent) + Send + Sync + 'static>;

pub struct Engine {
    store: Arc<Mutex<Store>>,
    cache: PathBuf,
    thumbs: Mutex<Option<ThumbPool>>,
}

impl Engine {
    pub fn open() -> Result<Engine> {
        let store = Store::open(&paths::db_path())?;
        Ok(Engine {
            store: Arc::new(Mutex::new(store)),
            cache: paths::cache_dir(),
            thumbs: Mutex::new(None),
        })
    }

    /// Запускает потоки генерации миниатюр. Результаты приходят в `results`.
    pub fn start_thumbs(&self, threads: usize, results: Sender<ThumbEvent>) {
        let pool = ThumbPool::new(threads, results);
        *self.thumbs.lock().unwrap_or_else(|e| e.into_inner()) = Some(pool);
    }

    pub fn request_thumb(&self, root: &Path, item: &MediaItem) {
        let pool = self.thumbs.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pool) = pool.as_ref() else { return };
        pool.submit(ThumbJob {
            id: item.id,
            url: self.thumb_url(item),
            src: item.path(root),
            dst: thumbs::file_for(&self.cache, item.id, item.mtime),
        });
    }

    pub fn thumb_url(&self, item: &MediaItem) -> String {
        thumbs::url_for(item.id, item.mtime)
    }

    /// Файл кэша по пути из запроса `swapable://…` или `None`, если запрос чужой.
    pub fn resolve_thumb(&self, url_path: &str) -> Option<PathBuf> {
        thumbs::resolve(&self.cache, url_path)
    }

    // ---- Настройки и папки --------------------------------------------------

    pub fn settings(&self) -> Settings {
        self.lock_store()
            .and_then(|s| s.get_setting("settings"))
            .ok()
            .flatten()
            .map(|v| Settings::from_json(&v))
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.lock_store()?.set_setting("settings", &settings.to_json())
    }

    pub fn recent_folders(&self) -> Vec<FolderRow> {
        self.lock_store()
            .and_then(|s| s.recent_folders(6))
            .unwrap_or_default()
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
            report(ScanEvent::Failed("не удалось запустить сканирование".into()));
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
                        report(ApplyEvent::Progress { done, total })
                    });
                    let cleanup = store.lock().map_err(|_| store::poisoned()).and_then(|store| {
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
