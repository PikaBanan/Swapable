//! Миниатюры: генерация, кэш на диске и пул рабочих потоков.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use image::codecs::jpeg::JpegEncoder;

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
    pub url: String,
    pub src: PathBuf,
    pub dst: PathBuf,
}

#[derive(Debug, Clone)]
pub enum ThumbEvent {
    Ready { id: i64, url: String },
    Failed { id: i64, message: String },
}

pub fn bucket(id: i64) -> String {
    format!("{:02x}", (id % 256) as u8)
}

fn file_name(id: i64, mtime: i64) -> String {
    format!("{id}-{mtime}.jpg")
}

pub fn file_for(cache: &Path, id: i64, mtime: i64) -> PathBuf {
    cache.join("thumbs").join(bucket(id)).join(file_name(id, mtime))
}

/// Адрес миниатюры для WebView.
///
/// На Windows (WebView2) нестандартные схемы работают только через обходной путь
/// wry: `swapable://thumb/…` превращается в `http://swapable.thumb/…`, иначе
/// браузер считает схему неизвестной и рисует заглушку битой картинки.
#[cfg(target_os = "windows")]
pub fn url_for(id: i64, mtime: i64) -> String {
    format!("http://{SCHEME}.thumb/{}/{}", bucket(id), file_name(id, mtime))
}

#[cfg(not(target_os = "windows"))]
pub fn url_for(id: i64, mtime: i64) -> String {
    format!("{SCHEME}://thumb/{}/{}", bucket(id), file_name(id, mtime))
}

/// Превращает путь из запроса (`/thumb/ab/12-1734000000.jpg`) в файл кэша.
pub fn resolve(cache: &Path, url_path: &str) -> Option<PathBuf> {
    let rel = url_path.trim_start_matches('/');
    let mut parts = rel.split('/');
    let (head, bucket, name) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || head != "thumb" || bucket.len() != 2 || !bucket.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let (id, mtime) = name.strip_suffix(".jpg")?.split_once('-')?;
    if id.is_empty() || mtime.is_empty() || !id.bytes().chain(mtime.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(cache.join("thumbs").join(bucket).join(name))
}

/// Пул потоков, генерирующих миниатюры. Готовые файлы отдаются сразу из кэша.
pub struct ThumbPool {
    tx: mpsc::Sender<ThumbJob>,
}

impl ThumbPool {
    pub fn new(threads: usize, results: Sender<ThumbEvent>) -> ThumbPool {
        let (tx, rx) = mpsc::channel::<ThumbJob>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..threads.max(1) {
            let (rx, results) = (rx.clone(), results.clone());
            std::thread::Builder::new()
                .name("swapable-thumb".into())
                .spawn(move || worker(rx, results))
                .expect("не удалось запустить поток миниатюр");
        }
        ThumbPool { tx }
    }

    pub fn submit(&self, job: ThumbJob) {
        let _ = self.tx.send(job);
    }
}

fn worker(rx: Arc<Mutex<Receiver<ThumbJob>>>, results: Sender<ThumbEvent>) {
    loop {
        let job = match rx.lock() {
            Ok(guard) => guard.recv(),
            Err(_) => break,
        };
        let Ok(job) = job else { break };

        if !job.dst.is_file() {
            let event = match generate(&job.src, &job.dst) {
                Ok(_) => ThumbEvent::Ready { id: job.id, url: job.url.clone() },
                Err(message) => {
                    log::warn!("миниатюра не создана ({}): {message}", job.src.display());
                    ThumbEvent::Failed { id: job.id, message }
                }
            };
            if results.send(event).is_err() {
                break;
            }
        } else if results
            .send(ThumbEvent::Ready { id: job.id, url: job.url.clone() })
            .is_err()
        {
            break;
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

/// Декодирует изображение, учитывает поворот из EXIF и записывает JPEG в `dst`.
pub fn generate(src: &Path, dst: &Path) -> Result<(u32, u32), String> {
    let started = Instant::now();
    let image = decode(src)?;
    let (width, height) = (image.width(), image.height());

    let thumb = image.thumbnail(EDGE, EDGE).to_rgb8();
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = dst.with_extension(format!(
        "{}.tmp",
        TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut out = BufWriter::new(File::create(&tmp).map_err(|e| format!("не удалось создать файл: {e}"))?);
    thumb
        .write_with_encoder(JpegEncoder::new_with_quality(&mut out, QUALITY))
        .map_err(|e| format!("не удалось сохранить: {e}"))?;
    out.flush().map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dst).map_err(|e| format!("не удалось сохранить: {e}"))?;

    log::debug!(
        "миниатюра {} {}x{} за {} мс",
        src.file_name().unwrap_or_default().to_string_lossy(),
        width,
        height,
        started.elapsed().as_millis()
    );
    Ok((width, height))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_and_file_agree() {
        let cache = Path::new("C:/cache");
        #[cfg(target_os = "windows")]
        assert_eq!(url_for(300, 42), "http://swapable.thumb/2c/300-42.jpg");
        #[cfg(not(target_os = "windows"))]
        assert_eq!(url_for(300, 42), "swapable://thumb/2c/300-42.jpg");
        assert_eq!(
            resolve(cache, "/thumb/2c/300-42.jpg").unwrap(),
            file_for(cache, 300, 42)
        );
    }

    #[test]
    fn resolve_rejects_foreign_paths() {
        let cache = Path::new("C:/cache");
        assert!(resolve(cache, "/thumb/zz/1-2.jpg").is_none());
        assert!(resolve(cache, "/thumb/ab/../1-2.jpg").is_none());
        assert!(resolve(cache, "/thumb/ab/1.jpg").is_none());
        assert!(resolve(cache, "/other/ab/1-2.jpg").is_none());
        assert!(resolve(cache, "/thumb/ab/1-2.jpg/extra").is_none());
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
