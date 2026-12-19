//! Протокол `swapable://…`: отдаёт WebView миниатюры из кэша, а также встроенные
//! ресурсы (шрифты, иконки, ассеты встроенных тем). Никаких чужих файлов по нему
//! получить нельзя: только кэш миниатюр и заранее вшитые в бинарник ресурсы.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use dioxus::desktop::wry::http::{Request, Response};

use swapable_core::Engine;

static ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();
/// Первая успешная отдача миниатюры попадает в журнал — так видно, что протокол жив.
static FIRST_SUCCESS: AtomicBool = AtomicBool::new(true);

pub fn init(engine: Arc<Engine>) {
    let _ = ENGINE.set(engine);
}

type HttpResponse = Response<Cow<'static, [u8]>>;

pub fn respond(request: Request<Vec<u8>>) -> HttpResponse {
    let uri = request.uri().clone();
    // wry на Windows отдаёт запрос как `swapable://thumb/01/1-2.jpg`,
    // где `thumb` — это host. Собираем путь обратно: `/thumb/01/1-2.jpg`.
    let path = match uri.host() {
        Some(host) if !host.is_empty() => format!("/{host}{}", uri.path()),
        _ => uri.path().to_string(),
    };

    let not_found = |why: &str| {
        log::warn!("ресурс не отдан ({why}): {uri}");
        Response::builder()
            .status(404)
            .body(Cow::Borrowed(&b"not found"[..]))
            .expect("статический ответ 404 всегда корректен")
    };

    let ok = |content_type: &str, cache: &str, bytes: Cow<'static, [u8]>| {
        Response::builder()
            .status(200)
            .header("Content-Type", content_type)
            .header("Cache-Control", cache)
            // Шрифты и иконки грузятся с «чужого» origin (страница живёт на dioxus.index.html),
            // поэтому для @font-face нужен CORS-заголовок.
            .header("Access-Control-Allow-Origin", "*")
            .body(bytes)
            .unwrap_or_else(|_| not_found("ответ не собрался"))
    };

    if path.starts_with("/thumb/") {
        let Some(engine) = ENGINE.get() else {
            return not_found("ядро не инициализировано");
        };
        let Some(file) = engine.resolve_thumb(&path) else {
            return not_found("путь не из кэша");
        };
        return match std::fs::read(&file) {
            Ok(bytes) => {
                if FIRST_SUCCESS.swap(false, Ordering::Relaxed) {
                    log::info!("миниатюра отдана: {path} ({} байт)", bytes.len());
                }
                ok("image/jpeg", "public, max-age=31536000, immutable", Cow::Owned(bytes))
            }
            Err(e) => not_found(&format!("файл не читается: {e}")),
        };
    }

    // Ассеты тем: сначала встроенные (вшиты в бинарник), затем пользовательские
    // из папки тем (с проверкой пути и расширения).
    if let Some(rest) = path.strip_prefix("/themes/") {
        if let Some((content_type, bytes)) = crate::assets::embedded(&path) {
            return ok(content_type, "no-cache", Cow::Borrowed(bytes));
        }
        if let Some((style_id, rel)) = rest.split_once('/')
            && let Some((content_type, bytes)) = crate::themes::user_asset(style_id, rel)
        {
            return ok(content_type, "no-cache", Cow::Owned(bytes));
        }
        return not_found("файл темы не найден");
    }

    if let Some((content_type, bytes)) = crate::assets::embedded(&path) {
        return ok(content_type, "public, max-age=3600", Cow::Borrowed(bytes));
    }

    not_found("неизвестный путь")
}
