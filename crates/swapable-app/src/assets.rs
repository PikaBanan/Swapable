//! Встроенные в бинарник ресурсы, которые WebView получает по протоколу `swapable://`:
//! шрифты, базовые иконки и ассеты встроенных тем (`/themes/<id>/…`).
//! Пользовательские темы раздаются из папки тем, см. `themes::user_asset`.

/// Возвращает (Content-Type, содержимое) для встроенного ресурса по пути запроса
/// вида `/fonts/…`, `/icons/…` или `/themes/<id>/…`.
pub fn embedded(path: &str) -> Option<(&'static str, &'static [u8])> {
    const CSS: &str = "text/css; charset=utf-8";
    const JS: &str = "text/javascript; charset=utf-8";
    const SVG: &str = "image/svg+xml";
    const PNG: &str = "image/png";
    const JPG: &str = "image/jpeg";

    if let Some(file) = path.strip_prefix("/fonts/") {
        return match file {
            "nunito-cyrillic.woff2" => Some(("font/woff2", include_bytes!("../assets/fonts/nunito-cyrillic.woff2"))),
            "nunito-latin.woff2" => Some(("font/woff2", include_bytes!("../assets/fonts/nunito-latin.woff2"))),
            _ => None,
        };
    }
    if let Some(file) = path.strip_prefix("/icons/") {
        return match file {
            "undo.svg" => Some((SVG, include_bytes!("../assets/icons/undo.svg"))),
            "delete.svg" => Some((SVG, include_bytes!("../assets/icons/delete.svg"))),
            "later.svg" => Some((SVG, include_bytes!("../assets/icons/later.svg"))),
            "favorite.svg" => Some((SVG, include_bytes!("../assets/icons/favorite.svg"))),
            "keep.svg" => Some((SVG, include_bytes!("../assets/icons/keep.svg"))),
            "settings.svg" => Some((SVG, include_bytes!("../assets/icons/settings.svg"))),
            "star.svg" => Some((SVG, include_bytes!("../assets/icons/star.svg"))),
            _ => None,
        };
    }

    // Ассеты встроенных тем: путь `/themes/<стиль>/<файл>` → assets/themes/<стиль>/<файл>.
    macro_rules! theme_asset {
        ($theme:literal, $rel:literal, $ct:expr) => {
            if path == concat!("/themes/", $theme, "/", $rel) {
                return Some(($ct, &include_bytes!(concat!("../assets/themes/", $theme, "/", $rel))[..]));
            }
        };
    }

    // Catppuccin
    theme_asset!("catppuccin", "theme.css", CSS);
    theme_asset!("catppuccin", "theme.js", JS);
    theme_asset!("catppuccin", "icons/undo.svg", SVG);
    theme_asset!("catppuccin", "icons/delete.svg", SVG);
    theme_asset!("catppuccin", "icons/later.svg", SVG);
    theme_asset!("catppuccin", "icons/favorite.svg", SVG);
    theme_asset!("catppuccin", "icons/keep.svg", SVG);
    theme_asset!("catppuccin", "icons/settings.svg", SVG);
    theme_asset!("catppuccin", "icons/star.svg", SVG);

    // Готика
    theme_asset!("gothic", "theme.css", CSS);
    theme_asset!("gothic", "theme.js", JS);
    theme_asset!("gothic", "icons/pixel/undo.png", PNG);
    theme_asset!("gothic", "icons/pixel/delete.png", PNG);
    theme_asset!("gothic", "icons/pixel/later.png", PNG);
    theme_asset!("gothic", "icons/pixel/favorite.png", PNG);
    theme_asset!("gothic", "icons/pixel/keep.png", PNG);
    theme_asset!("gothic", "icons/pixel/settings.png", PNG);
    theme_asset!("gothic", "icons/pixel/star.png", PNG);
    theme_asset!("gothic", "icons/painted/undo.svg", SVG);
    theme_asset!("gothic", "icons/painted/delete.svg", SVG);
    theme_asset!("gothic", "icons/painted/later.svg", SVG);
    theme_asset!("gothic", "icons/painted/favorite.svg", SVG);
    theme_asset!("gothic", "icons/painted/keep.svg", SVG);
    theme_asset!("gothic", "icons/painted/settings.svg", SVG);
    theme_asset!("gothic", "icons/painted/star.svg", SVG);
    theme_asset!("gothic", "sprites/pixel/frame9.png", PNG);
    theme_asset!("gothic", "sprites/pixel/bat.png", PNG);
    theme_asset!("gothic", "sprites/pixel/bg-stars.png", PNG);
    theme_asset!("gothic", "sprites/painted/frame9.svg", SVG);
    theme_asset!("gothic", "sprites/painted/bat.svg", SVG);
    theme_asset!("gothic", "textures/backdrop-painted.jpg", JPG);

    // Таверна
    theme_asset!("tavern", "theme.css", CSS);
    theme_asset!("tavern", "theme.js", JS);
    theme_asset!("tavern", "icons/pixel/undo.png", PNG);
    theme_asset!("tavern", "icons/pixel/delete.png", PNG);
    theme_asset!("tavern", "icons/pixel/later.png", PNG);
    theme_asset!("tavern", "icons/pixel/favorite.png", PNG);
    theme_asset!("tavern", "icons/pixel/keep.png", PNG);
    theme_asset!("tavern", "icons/pixel/settings.png", PNG);
    theme_asset!("tavern", "icons/pixel/star.png", PNG);
    theme_asset!("tavern", "icons/painted/undo.svg", SVG);
    theme_asset!("tavern", "icons/painted/delete.svg", SVG);
    theme_asset!("tavern", "icons/painted/later.svg", SVG);
    theme_asset!("tavern", "icons/painted/favorite.svg", SVG);
    theme_asset!("tavern", "icons/painted/keep.svg", SVG);
    theme_asset!("tavern", "icons/painted/settings.svg", SVG);
    theme_asset!("tavern", "icons/painted/star.svg", SVG);
    theme_asset!("tavern", "sprites/pixel/frame9.png", PNG);
    theme_asset!("tavern", "sprites/pixel/bg-planks.png", PNG);
    theme_asset!("tavern", "sprites/pixel/flame.png", PNG);
    theme_asset!("tavern", "sprites/painted/frame9.svg", SVG);
    theme_asset!("tavern", "sprites/painted/flame.svg", SVG);
    theme_asset!("tavern", "textures/backdrop-painted.jpg", JPG);

    // Карманные монстры
    theme_asset!("pocket", "theme.css", CSS);
    theme_asset!("pocket", "theme.js", JS);
    theme_asset!("pocket", "icons/pixel/undo.png", PNG);
    theme_asset!("pocket", "icons/pixel/delete.png", PNG);
    theme_asset!("pocket", "icons/pixel/later.png", PNG);
    theme_asset!("pocket", "icons/pixel/favorite.png", PNG);
    theme_asset!("pocket", "icons/pixel/keep.png", PNG);
    theme_asset!("pocket", "icons/pixel/settings.png", PNG);
    theme_asset!("pocket", "icons/pixel/star.png", PNG);
    theme_asset!("pocket", "icons/painted/undo.svg", SVG);
    theme_asset!("pocket", "icons/painted/delete.svg", SVG);
    theme_asset!("pocket", "icons/painted/later.svg", SVG);
    theme_asset!("pocket", "icons/painted/favorite.svg", SVG);
    theme_asset!("pocket", "icons/painted/keep.svg", SVG);
    theme_asset!("pocket", "icons/painted/settings.svg", SVG);
    theme_asset!("pocket", "icons/painted/star.svg", SVG);
    theme_asset!("pocket", "sprites/pixel/frame9.png", PNG);
    theme_asset!("pocket", "sprites/pixel/bg-clouds.png", PNG);
    theme_asset!("pocket", "sprites/pixel/orb.png", PNG);
    theme_asset!("pocket", "sprites/pixel/trash-bin.png", PNG);
    theme_asset!("pocket", "sprites/pixel/trash-lid.png", PNG);
    theme_asset!("pocket", "sprites/painted/frame9.svg", SVG);
    theme_asset!("pocket", "sprites/painted/orb.svg", SVG);
    theme_asset!("pocket", "sprites/painted/trash-bin.svg", SVG);
    theme_asset!("pocket", "sprites/painted/trash-lid.svg", SVG);
    theme_asset!("pocket", "textures/backdrop-painted.jpg", JPG);

    None
}
