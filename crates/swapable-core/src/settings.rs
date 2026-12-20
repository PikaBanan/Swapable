use serde::{Deserialize, Serialize};

/// Вид карты: с рамкой и подписями или только фото.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CardMode {
    #[default]
    Framed,
    Photo,
}

/// Режим работы с папкой.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkMode {
    /// Расхламление: вправо — оставить файл на месте, влево — удалить в корзину.
    #[default]
    Curate,
    /// Отбор: вправо — сохранить копию в папку «Лучшее», влево — пропустить.
    /// Оригиналы в этом режиме не изменяются и не удаляются.
    Select,
}

/// Где хранить миниатюры: в кэше приложения или в служебной папке внутри папки с фото.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThumbLocation {
    /// `%LOCALAPPDATA%\Swapable\cache\thumbs`.
    #[default]
    AppData,
    /// Служебная папка `.swapable-thumbs` рядом с фотографиями.
    Folder,
}

impl WorkMode {
    pub const fn label(self) -> &'static str {
        match self {
            WorkMode::Curate => "Расхламление",
            WorkMode::Select => "Отбор",
        }
    }

    /// Что делает свайп вправо.
    pub const fn keep_label(self) -> &'static str {
        match self {
            WorkMode::Curate => "Сохранить",
            WorkMode::Select => "В «Лучшее»",
        }
    }

    /// Что делает свайп вправо — подпись в счётчике.
    pub const fn keep_counter(self) -> &'static str {
        match self {
            WorkMode::Curate => "сохранено",
            WorkMode::Select => "в «Лучшее»",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Свой акцентный цвет (`#rrggbb`). Используется, когда `accent_role` не задан.
    #[serde(default)]
    pub accent: String,
    /// Акцент как роль палитры Catppuccin (`peach`, `mauve`, …). Если задан,
    /// цвет берётся из палитры текущего флейвора и следует за её сменой.
    /// По умолчанию (в старых настройках) не задан — тогда работает `accent`.
    #[serde(default)]
    pub accent_role: Option<String>,
    /// Идентификатор темы оформления (см. `BUILTIN_THEMES`).
    #[serde(default)]
    pub theme: String,
    /// Какую часть ширины окна нужно протащить карту, чтобы она улетела (0.1–0.8).
    #[serde(default = "default_swipe_threshold")]
    pub swipe_threshold: f32,
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default)]
    pub card_mode: CardMode,
    #[serde(default)]
    pub mode: WorkMode,
    #[serde(default)]
    pub last_folder: Option<String>,
    /// Где хранить миниатюры (в старых настройках — кэш приложения).
    #[serde(default)]
    pub thumb_location: ThumbLocation,
    /// Поколение кэша миниатюр: растёт при смене расположения или очистке,
    /// чтобы старые файлы не считались актуальными.
    #[serde(default)]
    pub thumb_epoch: u64,
}

fn default_swipe_threshold() -> f32 {
    0.22
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            accent: accent_color(DEFAULT_ACCENT_ROLE, DEFAULT_THEME).into(),
            accent_role: Some(DEFAULT_ACCENT_ROLE.into()),
            theme: DEFAULT_THEME.into(),
            swipe_threshold: 0.22,
            reduce_motion: false,
            card_mode: CardMode::Framed,
            mode: WorkMode::Curate,
            last_folder: None,
            thumb_location: ThumbLocation::AppData,
            thumb_epoch: 0,
        }
    }
}

impl Settings {
    /// Исправляет значения, которые могли испортиться в базе или быть заданы извне.
    pub fn sanitized(mut self) -> Settings {
        // Ключ темы — `<стиль>-<вариант>` (или просто `<стиль>`); есть ли такая тема
        // на самом деле, решает реестр тем приложения (встроенные + пользовательские).
        if !is_theme_key(&self.theme) {
            self.theme = DEFAULT_THEME.into();
        }
        let role_ok = self
            .accent_role
            .as_deref()
            .is_some_and(|role| ACCENT_ROLES.iter().any(|(id, _)| *id == role));
        if !role_ok {
            self.accent_role = None;
        }
        if self.accent_role.is_none() {
            if !is_hex_color(&self.accent) {
                self.accent = accent_color(DEFAULT_ACCENT_ROLE, &self.theme).into();
                self.accent_role = Some(DEFAULT_ACCENT_ROLE.into());
            } else if let Some(role) = role_of_hex(&self.accent) {
                // Старые настройки с цветом из палитры переводим на роль,
                // чтобы акцент следовал за сменой флейвора.
                self.accent_role = Some(role.into());
            }
        }
        if let Some(role) = self.accent_role.clone() {
            self.accent = accent_color(&role, &self.theme).into();
        }
        if !self.swipe_threshold.is_finite() {
            self.swipe_threshold = Settings::default().swipe_threshold;
        }
        self.swipe_threshold = self.swipe_threshold.clamp(0.1, 0.8);
        self
    }

    /// Акцентный цвет с учётом темы: роль палитры или свой hex.
    pub fn resolved_accent(&self) -> String {
        match &self.accent_role {
            Some(role) => accent_color(role, &self.theme).to_string(),
            None => self.accent.clone(),
        }
    }

    /// Меняет тему. Если акцент был из палитры (или совпадает с её цветом),
    /// он остаётся той же ролью и получает цвет нового флейвора.
    pub fn switch_theme(&mut self, theme: String) {
        if self.accent_role.is_none()
            && let Some(role) = role_of_hex(&self.accent)
        {
            self.accent_role = Some(role.into());
        }
        self.theme = theme;
        if let Some(role) = &self.accent_role {
            self.accent = accent_color(role, &self.theme).into();
        }
    }

    /// Сдвигает поколение кэша миниатюр (например, после смены расположения).
    pub fn bump_thumb_epoch(&mut self) {
        self.thumb_epoch = self.thumb_epoch.wrapping_add(1);
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn from_json(value: &str) -> Settings {
        serde_json::from_str::<Settings>(value)
            .unwrap_or_default()
            .sanitized()
    }
}

/// Тема по умолчанию.
pub const DEFAULT_THEME: &str = "catppuccin-mocha";

/// Допустимый ключ темы: латиница в нижнем регистре, цифры, дефис и подчёркивание.
pub fn is_theme_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Роли акцентных цветов Catppuccin: идентификатор и подпись в интерфейсе.
pub const ACCENT_ROLES: [(&str, &str); 14] = [
    ("rosewater", "Розовая вода"),
    ("flamingo", "Фламинго"),
    ("pink", "Розовый"),
    ("mauve", "Лиловый"),
    ("red", "Красный"),
    ("maroon", "Бордовый"),
    ("peach", "Персиковый"),
    ("yellow", "Жёлтый"),
    ("green", "Зелёный"),
    ("teal", "Бирюзовый"),
    ("sky", "Небесный"),
    ("sapphire", "Сапфировый"),
    ("blue", "Синий"),
    ("lavender", "Лавандовый"),
];

/// Акцент по умолчанию — кораллово-персиковый.
pub const DEFAULT_ACCENT_ROLE: &str = "peach";

/// Палитры всех флейворов Catppuccin. Порядок цветов совпадает с `ACCENT_ROLES`.
const FLAVORS: [(&str, [&str; 14]); 4] = [
    (
        "mocha",
        [
            "#f5e0dc", "#f2cdcd", "#f5c2e7", "#cba6f7", "#f38ba8", "#eba0ac", "#fab387", "#f9e2af", "#a6e3a1",
            "#94e2d5", "#89dceb", "#74c7ec", "#89b4fa", "#b4befe",
        ],
    ),
    (
        "macchiato",
        [
            "#f4dbd6", "#f0c6c6", "#f5bde6", "#c6a0f6", "#ed8796", "#ee99a0", "#f5a97f", "#eed49f", "#a6da95",
            "#8bd5ca", "#91d7e3", "#7dc4e4", "#8aadf4", "#b7bdf8",
        ],
    ),
    (
        "frappe",
        [
            "#f2d5cf", "#eebebe", "#f4b8e4", "#ca9ee6", "#e78284", "#ea999c", "#ef9f76", "#e5c890", "#a6d189",
            "#81c8be", "#99d1db", "#85c1dc", "#8caaee", "#babbf1",
        ],
    ),
    (
        "latte",
        [
            "#dc8a78", "#dd7878", "#ea76cb", "#8839ef", "#d20f39", "#e64553", "#fe640b", "#df8e1d", "#40a02b",
            "#179299", "#04a5e5", "#209fb5", "#1e66f5", "#7287fd",
        ],
    ),
];

/// Флейвор Catppuccin для идентификатора темы.
pub fn theme_flavor(theme: &str) -> &'static str {
    match theme {
        "catppuccin-macchiato" => "macchiato",
        "catppuccin-frappe" => "frappe",
        "catppuccin-latte" => "latte",
        _ => "mocha",
    }
}

/// Цвет роли палитры (`peach`, `mauve`, …) в теме с данным флейвором.
pub fn accent_color(role: &str, theme: &str) -> &'static str {
    let flavor = theme_flavor(theme);
    let palette = FLAVORS
        .iter()
        .find(|(name, _)| *name == flavor)
        .map(|(_, colors)| colors)
        .unwrap_or(&FLAVORS[0].1);
    let index = ACCENT_ROLES.iter().position(|(id, _)| *id == role).unwrap_or(6);
    palette[index]
}

/// Роль палитры, которой соответствует hex-цвет (в любом из флейворов).
pub fn role_of_hex(hex: &str) -> Option<&'static str> {
    let hex = hex.to_ascii_lowercase();
    for (_, palette) in &FLAVORS {
        if let Some(index) = palette.iter().position(|color| *color == hex.as_str()) {
            return Some(ACCENT_ROLES[index].0);
        }
    }
    None
}

fn is_hex_color(s: &str) -> bool {
    let Some(hex) = s.strip_prefix('#') else { return false };
    hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip() {
        let s = Settings::default();
        assert_eq!(Settings::from_json(&s.to_json()), s);
        assert_eq!(Settings::from_json("not json"), Settings::default());
        assert_eq!(s.theme, "catppuccin-mocha");
        assert_eq!(s.accent_role.as_deref(), Some("peach"));
        assert_eq!(s.resolved_accent(), "#fab387");
    }

    #[test]
    fn broken_values_are_fixed() {
        let s = Settings::from_json(r##"{"accent":"red","swipe_threshold":99}"##);
        assert_eq!(s.accent, Settings::default().accent);
        assert_eq!(s.accent_role.as_deref(), Some("peach"));
        assert_eq!(s.swipe_threshold, 0.8);
        assert_eq!(s.mode, WorkMode::Curate, "старые настройки без режима открываются в расхламлении");
        assert!(ACCENT_ROLES.iter().all(|(_, label)| !label.is_empty()));
    }

    #[test]
    fn work_mode_roundtrips() {
        let mut s = Settings { mode: WorkMode::Select, ..Settings::default() };
        s.accent_role = None;
        s.accent = "#7fd1c8".into();
        assert_eq!(Settings::from_json(&s.to_json()), s);
        assert_eq!(WorkMode::Select.keep_label(), "В «Лучшее»");
        assert_eq!(WorkMode::Curate.keep_label(), "Сохранить");
    }

    #[test]
    fn theme_defaults_and_fallbacks() {
        // Старые настройки без темы открываются в теме по умолчанию.
        let s = Settings::from_json(r##"{"accent":"#89b4fa"}"##);
        assert_eq!(s.theme, DEFAULT_THEME);
        // #89b4fa — это blue из Mocha: становится ролью палитры.
        assert_eq!(s.accent_role.as_deref(), Some("blue"));
        assert_eq!(s.resolved_accent(), "#89b4fa");

        // Неподходящий ключ темы заменяется на тему по умолчанию, а
        // пользовательский ключ (например, `my-theme-cozy`) сохраняется.
        let s = Settings::from_json(r#"{"theme":"no-such-theme","accent_role":"neon"}"#);
        assert_eq!(s.theme, "no-such-theme");
        assert_eq!(s.accent_role.as_deref(), Some("peach"));
        let s = Settings::from_json(r#"{"theme":"Bad Key!"}"#);
        assert_eq!(s.theme, DEFAULT_THEME);

        // Известный вариант сохраняется.
        let mut s = Settings::default();
        s.switch_theme("catppuccin-latte".into());
        assert_eq!(Settings::from_json(&s.to_json()), s);
        assert_eq!(s.resolved_accent(), "#fe640b", "peach в Latte");
    }

    #[test]
    fn accent_role_follows_flavor() {
        let mut s = Settings::default();
        s.switch_theme("catppuccin-latte".into());
        assert_eq!(s.accent_role.as_deref(), Some("peach"));
        assert_eq!(s.resolved_accent(), "#fe640b");
        s.accent_role = Some("rosewater".into());
        s.switch_theme("catppuccin-mocha".into());
        assert_eq!(s.resolved_accent(), "#f5e0dc");
        assert_eq!(accent_color("rosewater", "catppuccin-frappe"), "#f2d5cf");
        assert_eq!(accent_color("mauve", "catppuccin-macchiato"), "#c6a0f6");
    }

    #[test]
    fn old_settings_default_thumb_location_and_epoch() {
        let s = Settings::from_json(r#"{"theme":"catppuccin-mocha"}"#);
        assert_eq!(s.thumb_location, ThumbLocation::AppData);
        assert_eq!(s.thumb_epoch, 0);
    }

    #[test]
    fn thumb_location_roundtrips() {
        let mut s = Settings { thumb_location: ThumbLocation::Folder, thumb_epoch: 7, ..Settings::default() };
        assert_eq!(Settings::from_json(&s.to_json()), s);
        let json = s.to_json();
        assert!(json.contains(r#""thumb_location":"folder""#));
        assert!(json.contains(r#""thumb_epoch":7"#));
        assert_eq!(Settings::from_json(r#"{"thumb_location":"appdata"}"#).thumb_location, ThumbLocation::AppData);
        s.thumb_location = ThumbLocation::AppData;
        s.bump_thumb_epoch();
        assert_eq!(s.thumb_epoch, 8);
        s.thumb_epoch = 42;
        assert_eq!(Settings::from_json(&s.to_json()).thumb_epoch, 42, "sanitized не сбрасывает epoch");
    }

    #[test]
    fn custom_hex_stays_custom() {
        let mut s = Settings::default();
        s.accent_role = None;
        s.accent = "#123456".into();
        s.switch_theme("catppuccin-latte".into());
        assert_eq!(s.accent_role, None);
        assert_eq!(s.resolved_accent(), "#123456");
        assert_eq!(role_of_hex("#fab387"), Some("peach"));
        assert_eq!(role_of_hex("#123456"), None);
    }
}
