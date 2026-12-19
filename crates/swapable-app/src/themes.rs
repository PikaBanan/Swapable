//! Реестр тем Swapable: встроенные (вшиты в бинарник) и пользовательские
//! (`%LOCALAPPDATA%\Swapable\themes\<стиль>\theme.toml`).
//!
//! Стиль (`id`) может иметь несколько вариантов (например, флейворов палитры).
//! Ключ темы в настройках и в атрибуте `data-theme` — `<id>-<вариант>`
//! (у стиля без вариантов — просто `<id>`).

use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use swapable_core::paths;

const MAX_ASSET_BYTES: u64 = 24 * 1024 * 1024;
const MAX_SCRIPT_BYTES: u64 = 256 * 1024;

/// Описание темы в `theme.toml`.
#[derive(Debug, Clone, Deserialize)]
struct Manifest {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    css: String,
    #[serde(default)]
    js: Option<String>,
    #[serde(default)]
    variants: Vec<VariantDef>,
}

#[derive(Debug, Clone, Deserialize)]
struct VariantDef {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
}

/// Вариант темы: ключ для `data-theme`/настроек и подпись в галерее.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub key: String,
    pub name: String,
}

/// Загруженная тема-стиль.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeStyle {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    /// Относительный путь к CSS внутри папки темы (обычно `theme.css`).
    pub css: String,
    /// Исходник `theme.js` (пустая строка, если скрипта нет).
    pub js: String,
    pub variants: Vec<Variant>,
    pub builtin: bool,
}

impl ThemeStyle {
    pub fn has_variant(&self, key: &str) -> bool {
        self.variants.iter().any(|v| v.key == key)
    }

    /// Адрес CSS темы для `<link rel="stylesheet">` (отдаётся протоколом `swapable://`).
    pub fn css_href(&self) -> String {
        format!("http://swapable.themes/{}/{}", self.id, self.css)
    }
}

pub struct ThemeRegistry {
    styles: Vec<ThemeStyle>,
}

impl ThemeRegistry {
    /// Загружает встроенные темы и пользовательские из папки тем.
    pub fn load() -> ThemeRegistry {
        let mut styles = vec![builtin_catppuccin(), builtin_gothic(), builtin_tavern(), builtin_pocket()];
        let dir = paths::themes_dir();
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|entries| entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect())
            .unwrap_or_default();
        dirs.sort();
        for path in dirs {
            match load_user_style(&path) {
                Ok(style) => {
                    if styles.iter().any(|s| s.id == style.id) {
                        log::warn!("тема {} пропущена: id «{}» уже занят встроенной темой", path.display(), style.id);
                    } else {
                        log::info!("загружена пользовательская тема «{}» ({})", style.id, path.display());
                        styles.push(style);
                    }
                }
                Err(e) => log::warn!("тема {} пропущена: {e}", path.display()),
            }
        }
        ThemeRegistry { styles }
    }

    pub fn styles(&self) -> &[ThemeStyle] {
        &self.styles
    }

    /// Стиль, которому принадлежит ключ темы (`catppuccin-latte` → `catppuccin`).
    pub fn style_of(&self, theme_key: &str) -> Option<&ThemeStyle> {
        self.styles.iter().find(|s| s.has_variant(theme_key))
    }

    /// Ключ темы, который реально существует: если сохранённый ключ неизвестен
    /// (например, тему удалили), возвращается тема по умолчанию.
    pub fn resolve_key(&self, theme_key: &str) -> String {
        if self.style_of(theme_key).is_some() {
            return theme_key.to_string();
        }
        self.styles
            .first()
            .and_then(|s| s.variants.first())
            .map(|v| v.key.clone())
            .unwrap_or_else(|| swapable_core::DEFAULT_THEME.to_string())
    }
}

fn builtin_catppuccin() -> ThemeStyle {
    let manifest: Manifest = toml::from_str(include_str!("../assets/themes/catppuccin/theme.toml"))
        .expect("манифест встроенной темы catppuccin корректен");
    let mut style = style_from_manifest("catppuccin".into(), manifest).expect("встроенная тема catppuccin корректна");
    style.css = "theme.css".into();
    style.js = include_str!("../assets/themes/catppuccin/theme.js").into();
    style.builtin = true;
    style
}

fn builtin_gothic() -> ThemeStyle {
    builtin_style("gothic")
}

fn builtin_tavern() -> ThemeStyle {
    builtin_style("tavern")
}

fn builtin_pocket() -> ThemeStyle {
    builtin_style("pocket")
}

/// Собирает встроенный стиль из папки `assets/themes/<id>/`: манифест, CSS и JS вшиты
/// в бинарник, ассеты отдаются протоколом из `assets::embedded`.
fn builtin_style(id: &'static str) -> ThemeStyle {
    let manifest: Manifest = match id {
        "gothic" => toml::from_str(include_str!("../assets/themes/gothic/theme.toml")),
        "tavern" => toml::from_str(include_str!("../assets/themes/tavern/theme.toml")),
        "pocket" => toml::from_str(include_str!("../assets/themes/pocket/theme.toml")),
        _ => unreachable!("неизвестный встроенный стиль"),
    }
    .unwrap_or_else(|e| panic!("манифест встроенной темы {id} корректен: {e}"));
    let mut style = style_from_manifest(id.into(), manifest).unwrap_or_else(|e| panic!("встроенная тема {id} корректна: {e}"));
    style.css = "theme.css".into();
    style.js = match id {
        "gothic" => include_str!("../assets/themes/gothic/theme.js"),
        "tavern" => include_str!("../assets/themes/tavern/theme.js"),
        "pocket" => include_str!("../assets/themes/pocket/theme.js"),
        _ => unreachable!("неизвестный встроенный стиль"),
    }
    .into();
    style.builtin = true;
    style
}

fn load_user_style(dir: &Path) -> Result<ThemeStyle, String> {
    let folder = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let folder_id = sanitize_id(folder).ok_or("недопустимое имя папки темы (нужны латиница, цифры, «-» и «_»)")?;
    let text = std::fs::read_to_string(dir.join("theme.toml")).map_err(|e| format!("нет theme.toml: {e}"))?;
    let manifest: Manifest = toml::from_str(&text).map_err(|e| format!("ошибка в theme.toml: {e}"))?;
    let manifest_id = manifest.id.trim().to_ascii_lowercase();
    if !manifest_id.is_empty() && manifest_id != folder_id {
        return Err(format!("id «{manifest_id}» в theme.toml не совпадает с именем папки «{folder_id}»"));
    }

    let css = clean_rel(&manifest.css).ok_or("некорректный путь css")?;
    if content_type(&css) != Some("text/css; charset=utf-8") {
        return Err("css должен указывать на .css-файл".into());
    }
    if !dir.join(&css).is_file() {
        return Err(format!("не найден файл стилей «{css}»"));
    }

    let mut js = String::new();
    if let Some(rel) = manifest.js.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let rel = clean_rel(rel).ok_or("некорректный путь js")?;
        let path = dir.join(&rel);
        let meta = std::fs::metadata(&path).map_err(|e| format!("не найден «{rel}»: {e}"))?;
        if meta.len() > MAX_SCRIPT_BYTES {
            return Err(format!("«{rel}» слишком большой (лимит {} КБ)", MAX_SCRIPT_BYTES / 1024));
        }
        js = std::fs::read_to_string(&path).map_err(|e| format!("не читается «{rel}»: {e}"))?;
    }

    let mut style = style_from_manifest(folder_id, manifest)?;
    style.css = css;
    style.js = js;
    Ok(style)
}

fn style_from_manifest(id: String, manifest: Manifest) -> Result<ThemeStyle, String> {
    let name = truncate(nonempty(manifest.name).unwrap_or_else(|| id.clone()), 48);
    let mut variants: Vec<Variant> = Vec::new();
    for v in &manifest.variants {
        let vid = sanitize_id(&v.id).ok_or_else(|| format!("некорректный id варианта «{}»", v.id))?;
        let vname = truncate(nonempty(v.name.clone()).unwrap_or_else(|| vid.clone()), 32);
        let key = format!("{id}-{vid}");
        if !variants.iter().any(|x| x.key == key) {
            variants.push(Variant { key, name: vname });
        }
    }
    if variants.is_empty() {
        variants.push(Variant { key: id.clone(), name: name.clone() });
    }
    if variants.len() > 16 {
        return Err("слишком много вариантов (максимум 16)".into());
    }
    Ok(ThemeStyle {
        id,
        name,
        author: truncate(manifest.author.trim().to_string(), 48),
        version: truncate(manifest.version.trim().to_string(), 24),
        description: truncate(manifest.description.trim().to_string(), 240),
        css: String::new(),
        js: String::new(),
        variants,
        builtin: false,
    })
}

fn nonempty(s: String) -> Option<String> {
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn truncate(mut s: String, max_chars: usize) -> String {
    if let Some((cut, _)) = s.char_indices().nth(max_chars) {
        s.truncate(cut);
        s.push('…');
    }
    s
}

fn sanitize_id(raw: &str) -> Option<String> {
    let id = raw.trim().to_ascii_lowercase();
    (swapable_core::is_theme_key(&id) && !id.starts_with('-')).then_some(id)
}

/// Относительный путь внутри папки темы: только обычные компоненты, без `..`,
/// абсолютных путей и обратных слэшей.
fn clean_rel(rel: &str) -> Option<String> {
    let rel = rel.trim();
    if rel.is_empty() || rel.len() > 200 || rel.contains('\\') || rel.contains(':') || rel.starts_with('/') {
        return None;
    }
    let mut parts = Vec::new();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.chars().any(|c| c.is_control()) {
            return None;
        }
        if !matches!(Path::new(part).components().next(), Some(Component::Normal(_))) {
            return None;
        }
        parts.push(part);
    }
    Some(parts.join("/"))
}

/// Content-Type по расширению файла темы (белый список).
pub fn content_type(rel: &str) -> Option<&'static str> {
    let ext = rel.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => return None,
    })
}

/// Ассет пользовательской темы с диска (`/themes/<id>/<rel>`). Встроенные темы
/// отдаются из `assets::embedded` до вызова этой функции.
pub fn user_asset(style_id: &str, rel: &str) -> Option<(&'static str, Vec<u8>)> {
    if sanitize_id(style_id).as_deref() != Some(style_id) {
        return None;
    }
    let rel = clean_rel(rel)?;
    let content_type = content_type(&rel)?;
    let root = paths::themes_dir().join(style_id);
    if !root.is_dir() {
        return None;
    }
    let path = root.join(rel);
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_ASSET_BYTES {
        return None;
    }
    std::fs::read(&path).ok().map(|bytes| (content_type, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_are_validated() {
        assert_eq!(clean_rel("theme.css").as_deref(), Some("theme.css"));
        assert_eq!(clean_rel("icons/keep.svg").as_deref(), Some("icons/keep.svg"));
        assert!(clean_rel("../secret.css").is_none());
        assert!(clean_rel("icons/../../x.css").is_none());
        assert!(clean_rel("/etc/passwd").is_none());
        assert!(clean_rel("icons\\keep.svg").is_none());
        assert!(clean_rel("C:/x.css").is_none());
        assert!(clean_rel("./theme.css").is_none());
        assert!(clean_rel("").is_none());
    }

    #[test]
    fn content_types_are_whitelisted() {
        assert_eq!(content_type("theme.css"), Some("text/css; charset=utf-8"));
        assert_eq!(content_type("theme.js"), Some("text/javascript; charset=utf-8"));
        assert_eq!(content_type("icons/a.SVG"), Some("image/svg+xml"));
        assert_eq!(content_type("sprites/b.webp"), Some("image/webp"));
        assert!(content_type("secret.toml").is_none());
        assert!(content_type("exe").is_none());
    }

    #[test]
    fn builtin_catppuccin_has_four_variants() {
        let style = builtin_catppuccin();
        let keys: Vec<&str> = style.variants.iter().map(|v| v.key.as_str()).collect();
        assert_eq!(keys, ["catppuccin-mocha", "catppuccin-macchiato", "catppuccin-frappe", "catppuccin-latte"]);
        assert_eq!(style.css_href(), "http://swapable.themes/catppuccin/theme.css");
        assert!(style.js.contains("SwapableTheme.register"));
    }

    #[test]
    fn manifest_gives_variants_and_single_variant_fallback() {
        let manifest: Manifest = toml::from_str(
            r#"
            id = "demo"
            name = "Демо"
            css = "theme.css"
            [[variants]]
            id = "pixel"
            name = "Пиксель"
            [[variants]]
            id = "painted"
            name = "Живописная"
            "#,
        )
        .unwrap();
        let style = style_from_manifest("demo".into(), manifest).unwrap();
        assert_eq!(style.variants, vec![
            Variant { key: "demo-pixel".into(), name: "Пиксель".into() },
            Variant { key: "demo-painted".into(), name: "Живописная".into() },
        ]);

        let single: Manifest = toml::from_str("id = \"solo\"\nname = \"Одиночная\"\ncss = \"theme.css\"").unwrap();
        let style = style_from_manifest("solo".into(), single).unwrap();
        assert_eq!(style.variants, vec![Variant { key: "solo".into(), name: "Одиночная".into() }]);
    }

    #[test]
    fn builtin_gothic_has_two_variants() {
        let style = builtin_gothic();
        let keys: Vec<&str> = style.variants.iter().map(|v| v.key.as_str()).collect();
        assert_eq!(keys, ["gothic-pixel", "gothic-painted"]);
        assert_eq!(style.css_href(), "http://swapable.themes/gothic/theme.css");
        assert!(style.js.contains("SwapableTheme.register"));
    }

    #[test]
    fn builtin_tavern_and_pocket_have_two_variants() {
        let tavern = builtin_tavern();
        assert_eq!(tavern.id, "tavern");
        assert_eq!(tavern.name, "Таверна");
        let keys: Vec<&str> = tavern.variants.iter().map(|v| v.key.as_str()).collect();
        assert_eq!(keys, ["tavern-pixel", "tavern-painted"]);
        assert!(tavern.js.contains("SwapableTheme.register"));
        assert!(tavern.js.contains("fireFromCard"));

        let pocket = builtin_pocket();
        assert_eq!(pocket.id, "pocket");
        assert_eq!(pocket.name, "Карманные монстры");
        let keys: Vec<&str> = pocket.variants.iter().map(|v| v.key.as_str()).collect();
        assert_eq!(keys, ["pocket-pixel", "pocket-painted"]);
        assert!(pocket.js.contains("SwapableTheme.register"));
        assert!(pocket.js.contains("sendToTrash"));
    }

    #[test]
    fn registry_resolves_unknown_keys_to_default() {
        let registry = ThemeRegistry { styles: vec![builtin_catppuccin(), builtin_gothic(), builtin_tavern(), builtin_pocket()] };
        assert_eq!(registry.resolve_key("catppuccin-latte"), "catppuccin-latte");
        assert_eq!(registry.resolve_key("gothic-painted"), "gothic-painted");
        assert_eq!(registry.resolve_key("tavern-painted"), "tavern-painted");
        assert_eq!(registry.resolve_key("pocket-pixel"), "pocket-pixel");
        assert_eq!(registry.resolve_key("no-such-theme"), "catppuccin-mocha");
        assert_eq!(registry.style_of("catppuccin-frappe").unwrap().id, "catppuccin");
        assert_eq!(registry.style_of("gothic-pixel").unwrap().id, "gothic");
        assert_eq!(registry.style_of("tavern-pixel").unwrap().id, "tavern");
        assert_eq!(registry.style_of("pocket-painted").unwrap().id, "pocket");
    }

    #[test]
    fn embedded_theme_assets_exist() {
        for path in [
            "/themes/gothic/theme.css",
            "/themes/gothic/theme.js",
            "/themes/gothic/icons/pixel/keep.png",
            "/themes/gothic/icons/painted/keep.svg",
            "/themes/gothic/sprites/pixel/frame9.png",
            "/themes/gothic/sprites/painted/frame9.svg",
            "/themes/gothic/textures/backdrop-painted.jpg",
            "/themes/tavern/theme.css",
            "/themes/tavern/theme.js",
            "/themes/tavern/icons/pixel/delete.png",
            "/themes/tavern/icons/painted/delete.svg",
            "/themes/tavern/sprites/pixel/frame9.png",
            "/themes/tavern/sprites/pixel/flame.png",
            "/themes/tavern/sprites/painted/frame9.svg",
            "/themes/tavern/sprites/painted/flame.svg",
            "/themes/tavern/textures/backdrop-painted.jpg",
            "/themes/pocket/theme.css",
            "/themes/pocket/theme.js",
            "/themes/pocket/icons/pixel/delete.png",
            "/themes/pocket/icons/painted/delete.svg",
            "/themes/pocket/sprites/pixel/frame9.png",
            "/themes/pocket/sprites/pixel/trash-bin.png",
            "/themes/pocket/sprites/pixel/trash-lid.png",
            "/themes/pocket/sprites/painted/frame9.svg",
            "/themes/pocket/sprites/painted/trash-bin.svg",
            "/themes/pocket/sprites/painted/trash-lid.svg",
            "/themes/pocket/textures/backdrop-painted.jpg",
            "/themes/catppuccin/theme.css",
        ] {
            assert!(crate::assets::embedded(path).is_some(), "нет встроенного ресурса {path}");
        }
        assert!(crate::assets::embedded("/themes/tavern/sprites/pixel/missing.png").is_none());
        assert!(crate::assets::embedded("/themes/gothic/theme.toml").is_none());
        assert!(crate::assets::embedded("/themes/gothic/../catppuccin/theme.css").is_none());
    }
}
