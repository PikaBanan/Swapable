//! Миниатюры: генерация, кэш на диске и пул рабочих потоков.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};

use crate::paths::THUMB_DIR;
use crate::settings::ThumbLocation;

/// Длинная сторона миниатюры в пикселях.
pub const EDGE: u32 = 1600;
/// Схема, по которой WebView получает файлы из кэша.
pub const SCHEME: &str = "swapable";
const QUALITY: u8 = 86;
/// Счётчик временных файлов, чтобы параллельные потоки не писали в один файл.
static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct ThumbJob {
    pub id: i64,
    /// Поколение кэша на момент постановки задачи. Задача старого поколения
    /// не должна ничего записать после смены места или очистки.
    pub epoch: u64,
    pub url: String,
    pub src: PathBuf,
    pub dst: PathBuf,
    /// Корень `.swapable-thumbs` для папочного режима — ему ставится атрибут «скрытый».
    pub hide_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub enum ThumbEvent {
    Ready { id: i64, epoch: u64, url: String },
    Failed { id: i64, epoch: u64, message: String },
}

pub fn bucket(id: i64) -> String {
    format!("{:02x}", (id % 256) as u8)
}

fn file_name(id: i64, mtime: i64) -> String {
    format!("{id}-{mtime}.jpg")
}

/// Папка кэша в данных программы: `%LOCALAPPDATA%\Swapable\cache\thumbs`.
pub fn app_thumbs_dir(cache: &Path) -> PathBuf {
    cache.join("thumbs")
}

/// Файл кэша в данных программы.
pub fn file_for(cache: &Path, id: i64, mtime: i64) -> PathBuf {
    app_thumbs_dir(cache).join(bucket(id)).join(file_name(id, mtime))
}

/// Служебная папка рядом с фотографиями: `<папка с фото>\.swapable-thumbs`.
pub fn folder_thumbs_dir(root: &Path) -> PathBuf {
    root.join(THUMB_DIR)
}

/// Файл миниатюры рядом с оригиналом.
pub fn folder_file_for(root: &Path, id: i64, mtime: i64) -> PathBuf {
    folder_thumbs_dir(root).join(bucket(id)).join(file_name(id, mtime))
}

/// Область хранения из URL миниатюры.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThumbScope {
    App,
    Folder(i64),
}

impl ThumbScope {
    pub fn label(&self) -> String {
        match self {
            ThumbScope::App => app_scope().to_string(),
            ThumbScope::Folder(id) => folder_scope(*id),
        }
    }
}

/// Разобранный путь запроса `/thumb/<scope>/<epoch>/<bucket>/<id>-<mtime>.jpg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbRef {
    pub scope: ThumbScope,
    pub epoch: u64,
    pub bucket: String,
    pub name: String,
}

pub fn app_scope() -> &'static str {
    "app"
}

pub fn folder_scope(folder_id: i64) -> String {
    format!("f{folder_id}")
}

/// Адрес миниатюры для WebView.
///
/// На Windows (WebView2) нестандартные схемы работают только через обходной путь
/// wry: `swapable://thumb/…` превращается в `http://swapable.thumb/…`, иначе
/// браузер считает схему неизвестной и рисует заглушку битой картинки.
#[cfg(target_os = "windows")]
pub fn url_for(scope: &str, epoch: u64, id: i64, mtime: i64) -> String {
    format!(
        "http://{SCHEME}.thumb/{scope}/{epoch}/{}/{}",
        bucket(id),
        file_name(id, mtime)
    )
}

#[cfg(not(target_os = "windows"))]
pub fn url_for(scope: &str, epoch: u64, id: i64, mtime: i64) -> String {
    format!(
        "{SCHEME}://thumb/{scope}/{epoch}/{}/{}",
        bucket(id),
        file_name(id, mtime)
    )
}

/// Разбирает путь запроса миниатюры. Принимает только строго заданный формат,
/// чтобы через протокол нельзя было вытащить чужой файл.
pub fn parse_url(url_path: &str) -> Option<ThumbRef> {
    let rel = url_path.trim_start_matches('/');
    let mut parts = rel.split('/');
    let (head, scope, epoch, bucket, name) = (
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
    );
    if parts.next().is_some() || head != "thumb" || bucket.len() != 2 || !bucket.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }

    let scope = if scope == "app" {
        ThumbScope::App
    } else {
        let rest = scope.strip_prefix('f')?;
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let id: i64 = rest.parse().ok()?;
        if id <= 0 {
            return None;
        }
        ThumbScope::Folder(id)
    };

    if epoch.is_empty() || !epoch.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let epoch: u64 = epoch.parse().ok()?;

    let (id, mtime) = name.strip_suffix(".jpg")?.split_once('-')?;
    if id.is_empty() || mtime.is_empty() || !id.bytes().chain(mtime.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }

    Some(ThumbRef {
        scope,
        epoch,
        bucket: bucket.to_string(),
        name: name.to_string(),
    })
}

/// Путь файла в кэше данных программы по разобранному запросу.
pub fn app_file_for_ref(cache: &Path, thumb: &ThumbRef) -> PathBuf {
    app_thumbs_dir(cache).join(&thumb.bucket).join(&thumb.name)
}

/// Путь файла в `.swapable-thumbs` папки с фото по разобранному запросу.
pub fn folder_file_for_ref(root: &Path, thumb: &ThumbRef) -> PathBuf {
    folder_thumbs_dir(root).join(&thumb.bucket).join(&thumb.name)
}

/// Превращает путь из запроса (`/thumb/app/3/ab/12-1734000000.jpg`) в файл кэша
/// данных программы. Папочный scope здесь не разрешается — им занимается `Engine`,
/// которому доступен путь папки из SQLite.
pub fn resolve(cache: &Path, url_path: &str) -> Option<PathBuf> {
    let thumb = parse_url(url_path)?;
    match thumb.scope {
        ThumbScope::App => Some(app_file_for_ref(cache, &thumb)),
        ThumbScope::Folder(_) => None,
    }
}

/// Ставит каталогу атрибут «скрытый» на Windows. На остальных системах — no-op.
#[cfg(target_os = "windows")]
pub fn mark_hidden(dir: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_FLAGS_AND_ATTRIBUTES,
    };

    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    unsafe {
        let attrs = GetFileAttributesW(PCWSTR(wide.as_ptr()));
        if attrs == u32::MAX {
            return Err(std::io::Error::last_os_error());
        }
        let flags = FILE_FLAGS_AND_ATTRIBUTES(attrs | FILE_ATTRIBUTE_HIDDEN.0);
        SetFileAttributesW(PCWSTR(wide.as_ptr()), flags)
            .map_err(|e| std::io::Error::from_raw_os_error(e.code().0))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn mark_hidden(_dir: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Текущее место и поколение кэша. Живёт в `Engine`, общий для воркеров.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThumbConfig {
    pub epoch: u64,
    pub location: ThumbLocation,
}

/// Ворота генерации: воркер записывает готовую миниатюру только под этим мьютексом
/// и только если его поколение всё ещё актуально. Очистка держит те же ворота,
/// пока удаляет файлы, поэтому старая задача не успеет ничего создать после очистки.
pub struct ThumbGate {
    inner: Mutex<ThumbConfig>,
}

impl ThumbGate {
    pub fn new(epoch: u64, location: ThumbLocation) -> ThumbGate {
        ThumbGate {
            inner: Mutex::new(ThumbConfig { epoch, location }),
        }
    }

    pub fn config(&self) -> ThumbConfig {
        *self.lock()
    }

    pub fn lock(&self) -> MutexGuard<'_, ThumbConfig> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Записывает готовый JPEG, если поколение совпадает с текущим.
    fn commit(&self, epoch: u64, dst: &Path, bytes: &[u8], hide_dir: Option<&Path>) -> Commit {
        let config = self.lock();
        if config.epoch != epoch {
            return Commit::Stale;
        }
        if dst.is_file() {
            return Commit::Already;
        }
        match write_atomic(dst, bytes, hide_dir) {
            Ok(()) => Commit::Written,
            Err(e) => Commit::Failed(e.to_string()),
        }
    }
}

enum Commit {
    Written,
    Already,
    Stale,
    Failed(String),
}

/// Пул потоков, генерирующих миниатюры. Готовые файлы отдаются сразу из кэша.
pub struct ThumbPool {
    tx: mpsc::Sender<ThumbJob>,
}

impl ThumbPool {
    pub fn new(threads: usize, results: Sender<ThumbEvent>, gate: Arc<ThumbGate>) -> ThumbPool {
        let (tx, rx) = mpsc::channel::<ThumbJob>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..threads.max(1) {
            let (rx, results, gate) = (rx.clone(), results.clone(), gate.clone());
            std::thread::Builder::new()
                .name("swapable-thumb".into())
                .spawn(move || worker(rx, results, gate))
                .expect("не удалось запустить поток миниатюр");
        }
        ThumbPool { tx }
    }

    pub fn submit(&self, job: ThumbJob) {
        let _ = self.tx.send(job);
    }
}

fn worker(rx: Arc<Mutex<Receiver<ThumbJob>>>, results: Sender<ThumbEvent>, gate: Arc<ThumbGate>) {
    loop {
        let job = match rx.lock() {
            Ok(guard) => guard.recv(),
            Err(_) => break,
        };
        let Ok(job) = job else { break };

        // Задача старого поколения не должна даже начинать декодирование.
        if gate.config().epoch != job.epoch {
            continue;
        }

        if job.dst.is_file() {
            if gate.config().epoch == job.epoch
                && results
                    .send(ThumbEvent::Ready {
                        id: job.id,
                        epoch: job.epoch,
                        url: job.url.clone(),
                    })
                    .is_err()
            {
                break;
            }
            continue;
        }

        // Декодируем и кодируем в память: на диск ничего не пишется до проверки поколения.
        let encoded = match encode(&job.src) {
            Ok(encoded) => encoded,
            Err(message) => {
                if gate.config().epoch == job.epoch {
                    log::warn!("миниатюра не создана ({}): {message}", job.src.display());
                    if results
                        .send(ThumbEvent::Failed {
                            id: job.id,
                            epoch: job.epoch,
                            message,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                continue;
            }
        };

        match gate.commit(job.epoch, &job.dst, &encoded.bytes, job.hide_dir.as_deref()) {
            Commit::Written | Commit::Already => {
                if results
                    .send(ThumbEvent::Ready {
                        id: job.id,
                        epoch: job.epoch,
                        url: job.url.clone(),
                    })
                    .is_err()
                {
                    break;
                }
            }
            Commit::Stale => {
                log::debug!("миниатюра устаревшего поколения отброшена: {}", job.dst.display());
            }
            Commit::Failed(message) => {
                // Если за время генерации прошла очистка/смена места — просто молчим:
                // новая задача этого же файла уже поставлена заново.
                if gate.config().epoch == job.epoch {
                    log::warn!("миниатюра не сохранена ({}): {message}", job.dst.display());
                    if results
                        .send(ThumbEvent::Failed {
                            id: job.id,
                            epoch: job.epoch,
                            message,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    }
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(30_000);
    limits.max_image_height = Some(30_000);
    limits.max_alloc = Some(1 << 30);
    limits
}

/// Декодирует файл: сначала встроенные декодеры `image` (JPEG, PNG, WebP, GIF,
/// BMP, TIFF, TGA, QOI, HDR, EXR, DDS, PNM…), а если формат им не по зубам —
/// системный WIC (HEIC/HEIF, AVIF, RAW и прочие кодеки Windows).
fn decode(src: &Path) -> Result<DynamicImage, String> {
    match decode_builtin(src) {
        Ok(image) => Ok(apply_orientation(src, image)),
        Err(builtin) => {
            #[cfg(target_os = "windows")]
            {
                match crate::wic::decode(src, EDGE) {
                    // WIC сам применяет поворот из контейнера HEIF/AVIF (irot/imir),
                    // поэтому EXIF-ориентацию для таких файлов второй раз не крутим.
                    Ok(image) if is_isobmff(src) => Ok(image),
                    Ok(image) => Ok(apply_orientation(src, image)),
                    Err(wic) => Err(format!("{builtin}; WIC: {wic}")),
                }
            }
            #[cfg(not(target_os = "windows"))]
            Err(builtin)
        }
    }
}

fn decode_builtin(src: &Path) -> Result<DynamicImage, String> {
    let reader = ImageReader::open(src)
        .map_err(|e| format!("не удалось открыть: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("не удалось определить формат: {e}"))?;
    let mut decoder = reader.into_decoder().map_err(|e| format!("не удалось прочитать: {e}"))?;
    decoder.set_limits(limits()).map_err(|e| format!("слишком большой файл: {e}"))?;
    DynamicImage::from_decoder(decoder).map_err(|e| format!("не удалось декодировать: {e}"))
}

/// ISO BMFF-контейнер (`ftyp`): HEIC/HEIF, AVIF, CR3 и т. п.
fn is_isobmff(src: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 12];
    File::open(src)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head[4..8] == b"ftyp"
}

struct EncodedThumb {
    bytes: Vec<u8>,
    width: u32,
    height: u32,
}

/// Декодирует изображение, учитывает поворот из EXIF и кодирует JPEG в память.
fn encode(src: &Path) -> Result<EncodedThumb, String> {
    let started = Instant::now();
    let image = decode(src)?;
    let (width, height) = (image.width(), image.height());

    let thumb = image.thumbnail(EDGE, EDGE).to_rgb8();
    let mut bytes = Vec::new();
    thumb
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, QUALITY))
        .map_err(|e| format!("не удалось сохранить: {e}"))?;

    log::debug!(
        "миниатюра {} {}x{} за {} мс",
        src.file_name().unwrap_or_default().to_string_lossy(),
        width,
        height,
        started.elapsed().as_millis()
    );
    Ok(EncodedThumb { bytes, width, height })
}

/// Атомарно пишет байты в `dst` через временный файл рядом. Для папочного режима
/// ставит служебной папке атрибут «скрытый» (ошибка атрибута не отменяет запись).
fn write_atomic(dst: &Path, bytes: &[u8], hide_dir: Option<&Path>) -> std::io::Result<()> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if let Some(dir) = hide_dir
        && let Err(e) = mark_hidden(dir)
    {
        log::warn!("не удалось скрыть папку превью {}: {e}", dir.display());
    }
    let tmp = dst.with_extension(format!(
        "{}.tmp",
        TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let result = (|| -> std::io::Result<()> {
        let mut out = BufWriter::new(File::create(&tmp)?);
        out.write_all(bytes)?;
        out.flush()?;
        drop(out);
        std::fs::rename(&tmp, dst)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Декодирует изображение, учитывает поворот из EXIF и записывает JPEG в `dst`.
pub fn generate(src: &Path, dst: &Path) -> Result<(u32, u32), String> {
    let encoded = encode(src)?;
    write_atomic(dst, &encoded.bytes, None).map_err(|e| format!("не удалось сохранить: {e}"))?;
    Ok((encoded.width, encoded.height))
}

fn apply_orientation(src: &Path, image: DynamicImage) -> DynamicImage {
    match read_orientation(src) {
        Some(2) => image.fliph(),
        Some(3) => image.rotate180(),
        Some(4) => image.flipv(),
        Some(5) => image.rotate90().fliph(),
        Some(6) => image.rotate90(),
        Some(7) => image.rotate90().flipv(),
        Some(8) => image.rotate270(),
        _ => image,
    }
}

fn read_orientation(src: &Path) -> Option<u32> {
    let file = File::open(src).ok()?;
    let mut reader = std::io::BufReader::new(file);
    let exif = exif::Reader::new().read_from_container(&mut reader).ok()?;
    let field = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?;
    let exif::Value::Short(values) = &field.value else { return None };
    values.first().map(|v| u32::from(*v))
}

/// Что осталось после удаления дерева каталогов.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Removed {
    pub files: u64,
    pub bytes: u64,
    pub errors: usize,
    /// Существовал ли каталог до очистки.
    pub existed: bool,
}

/// Удаляет каталог со всем содержимым, считая удалённые файлы и байты.
/// Несуществующий каталог — не ошибка. Симлинки не раскрываются: удаляется сама ссылка.
pub fn remove_tree(dir: &Path) -> Removed {
    let mut out = Removed::default();
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            out.existed = true;
            if meta.is_dir() {
                remove_dir_recursive(dir, &mut out);
            } else {
                remove_file_counted(dir, &meta, &mut out);
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            log::warn!("не удалось прочитать {}: {e}", dir.display());
            out.errors += 1;
        }
    }
    out
}

fn remove_dir_recursive(dir: &Path, out: &mut Removed) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            log::warn!("не удалось открыть {}: {e}", dir.display());
            out.errors += 1;
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                log::warn!("не удалось прочитать элемент в {}: {e}", dir.display());
                out.errors += 1;
                continue;
            }
        };
        let path = entry.path();
        match entry.file_type() {
            Ok(ft) if ft.is_dir() => remove_dir_recursive(&path, out),
            Ok(_) => match std::fs::symlink_metadata(&path) {
                Ok(meta) => remove_file_counted(&path, &meta, out),
                Err(e) => {
                    log::warn!("не удалось прочитать {}: {e}", path.display());
                    out.errors += 1;
                }
            },
            Err(e) => {
                log::warn!("не удалось определить тип {}: {e}", path.display());
                out.errors += 1;
            }
        }
    }
    if let Err(e) = std::fs::remove_dir(dir)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("не удалось удалить папку {}: {e}", dir.display());
        out.errors += 1;
    }
}

fn remove_file_counted(path: &Path, meta: &std::fs::Metadata, out: &mut Removed) {
    match std::fs::remove_file(path) {
        Ok(()) => {
            out.files += 1;
            out.bytes += meta.len();
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            log::warn!("не удалось удалить {}: {e}", path.display());
            out.errors += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_and_file_agree() {
        let cache = Path::new("C:/cache");
        let root = Path::new("D:/photos");
        #[cfg(target_os = "windows")]
        {
            assert_eq!(
                url_for("app", 3, 300, 42),
                "http://swapable.thumb/app/3/2c/300-42.jpg"
            );
            assert_eq!(
                url_for("f7", 3, 300, 42),
                "http://swapable.thumb/f7/3/2c/300-42.jpg"
            );
        }
        #[cfg(not(target_os = "windows"))]
        {
            assert_eq!(url_for("app", 3, 300, 42), "swapable://thumb/app/3/2c/300-42.jpg");
            assert_eq!(url_for("f7", 3, 300, 42), "swapable://thumb/f7/3/2c/300-42.jpg");
        }
        assert_eq!(
            resolve(cache, "/thumb/app/3/2c/300-42.jpg").unwrap(),
            file_for(cache, 300, 42)
        );
        let parsed = parse_url("/thumb/f12/9/2c/300-42.jpg").unwrap();
        assert_eq!(parsed.scope, ThumbScope::Folder(12));
        assert_eq!(parsed.epoch, 9);
        assert_eq!(
            folder_file_for_ref(root, &parsed),
            root.join(THUMB_DIR).join("2c").join("300-42.jpg")
        );
        assert_eq!(
            folder_file_for(root, 300, 42),
            root.join(THUMB_DIR).join("2c").join("300-42.jpg")
        );
        assert!(resolve(cache, "/thumb/f12/9/2c/300-42.jpg").is_none());
    }

    #[test]
    fn resolve_rejects_foreign_paths() {
        let cache = Path::new("C:/cache");
        assert!(parse_url("/thumb/zz/1/2/1-2.jpg").is_none());
        assert!(parse_url("/thumb/app/1/ab/../1-2.jpg").is_none());
        assert!(parse_url("/thumb/app/1/ab/1.jpg").is_none());
        assert!(parse_url("/other/app/1/ab/1-2.jpg").is_none());
        assert!(parse_url("/thumb/app/1/ab/1-2.jpg/extra").is_none());
        // Старый формат без scope и epoch больше не принимается.
        assert!(parse_url("/thumb/ab/1-2.jpg").is_none());
        assert!(parse_url("/thumb/app/x/ab/1-2.jpg").is_none());
        assert!(parse_url("/thumb/app//ab/1-2.jpg").is_none());
        assert!(parse_url("/thumb/f0/1/ab/1-2.jpg").is_none());
        assert!(parse_url("/thumb/f-1/1/ab/1-2.jpg").is_none());
        assert!(parse_url("/thumb/fabc/1/ab/1-2.jpg").is_none());
        assert!(parse_url("/thumb/x7/1/ab/1-2.jpg").is_none());
        assert!(resolve(cache, "/thumb/app/1/ab/1-2.jpg").is_some());
        assert!(resolve(cache, "/thumb/f1/1/ab/1-2.jpg").is_none());
    }

    #[test]
    fn gate_drops_stale_generations() {
        let dir = tempfile::tempdir().unwrap();
        let gate = ThumbGate::new(5, ThumbLocation::AppData);
        let dst = dir.path().join("a.jpg");

        assert!(matches!(gate.commit(4, &dst, b"old", None), Commit::Stale));
        assert!(!dst.exists());

        assert!(matches!(gate.commit(5, &dst, b"fresh", None), Commit::Written));
        assert_eq!(std::fs::read(&dst).unwrap(), b"fresh");

        gate.lock().epoch = 6;
        let other = dir.path().join("b.jpg");
        assert!(matches!(gate.commit(5, &other, b"old", None), Commit::Stale));
        assert!(!other.exists());
    }

    #[test]
    fn remove_tree_counts_only_removed_and_keeps_originals() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("photos");
        let thumbs = folder_thumbs_dir(&root);
        std::fs::create_dir_all(thumbs.join("01")).unwrap();
        std::fs::write(thumbs.join("01").join("1-2.jpg"), b"12345").unwrap();
        std::fs::write(thumbs.join("01").join("2-2.jpg"), b"12").unwrap();
        std::fs::write(root.join("original.jpg"), b"original").unwrap();

        let removed = remove_tree(&thumbs);
        assert!(removed.existed);
        assert_eq!(removed.files, 2);
        assert_eq!(removed.bytes, 7);
        assert_eq!(removed.errors, 0);
        assert!(!thumbs.exists());
        assert_eq!(std::fs::read(root.join("original.jpg")).unwrap(), b"original");
        assert_eq!(remove_tree(&thumbs), Removed::default());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn hidden_attribute_is_set() {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;

        let dir = tempfile::tempdir().unwrap();
        let hidden = dir.path().join(THUMB_DIR);
        std::fs::create_dir_all(&hidden).unwrap();
        mark_hidden(&hidden).unwrap();
        let meta = std::fs::metadata(&hidden).unwrap();
        assert_ne!(meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN, 0);
    }

    #[test]
    fn generate_writes_a_bounded_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("big.png");
        let dst = dir.path().join("nested").join("out.jpg");
        image::RgbImage::from_fn(4000, 3000, |x, _| image::Rgb([(x % 256) as u8, 80, 120]))
            .save(&src)
            .unwrap();

        let (w, h) = generate(&src, &dst).unwrap();
        assert_eq!((w, h), (4000, 3000));
        let thumb = image::open(&dst).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (EDGE, 1200));
        assert!(!dir.path().join("nested").join("out.0.tmp").exists());
    }

    #[test]
    fn generate_reports_broken_files() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("broken.jpg");
        std::fs::write(&src, b"not an image").unwrap();
        assert!(generate(&src, &dir.path().join("out.jpg")).is_err());
    }

    #[test]
    fn generate_handles_wide_format_set() {
        let dir = tempfile::tempdir().unwrap();
        // 240×160: ICO умеет хранить только картинки до 256 px по стороне.
        let rgb = image::RgbImage::from_fn(240, 160, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 140]));
        let hdr = image::Rgb32FImage::from_fn(64, 40, |x, y| {
            image::Rgb([x as f32 / 64.0, y as f32 / 40.0, 0.5])
        });

        let cases: Vec<(&str, &str)> = vec![
            ("a.tiff", "tiff"),
            ("b.tga", "tga"),
            ("c.ico", "ico"),
            ("d.ppm", "pnm"),
            ("e.qoi", "qoi"),
            ("f.webp", "webp"),
            ("g.gif", "gif"),
            ("h.bmp", "bmp"),
            ("i.hdr", "hdr"),
            ("j.exr", "exr"),
        ];
        for (name, _) in &cases {
            if name.ends_with(".ico") {
                // ICO с PNG-содержимым требует RGBA.
                image::RgbaImage::from_fn(64, 64, |x, y| image::Rgba([x as u8, y as u8, 200, 255]))
                    .save(dir.path().join(name))
                    .unwrap();
            } else if name.ends_with(".hdr") || name.ends_with(".exr") {
                // HDR и OpenEXR хранят float-пиксели.
                hdr.save(dir.path().join(name)).unwrap();
            } else {
                DynamicImage::ImageRgb8(rgb.clone()).save(dir.path().join(name)).unwrap();
            }
        }

        for (name, kind) in cases {
            let src = dir.path().join(name);
            let dst = dir.path().join(format!("out-{kind}.jpg"));
            let result = generate(&src, &dst);
            assert!(result.is_ok(), "{name}: {result:?}");
            let saved = image::open(&dst).unwrap();
            assert!(saved.width() <= EDGE && saved.height() <= EDGE, "{name}");
            assert!(dst.is_file(), "{name}");
        }
    }
}
