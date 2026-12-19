use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::settings::WorkMode;

/// Решение по одной карте. `Keep` оставляет файл на месте (в «Отборе» —
/// копирует в «Лучшее»), `Favorite` — то же самое, но с пометкой «избранное»,
/// `Skip` пропускает карту (в «Отборе» файл не попадёт в «Лучшее», оригинал
/// останется на месте), `Delete` помечает файл на удаление в «Расхламлении»
/// (только в черновике, до «Применить»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Keep,
    Favorite,
    Delete,
    Skip,
}

impl Action {
    pub const fn as_str(self) -> &'static str {
        match self {
            Action::Keep => "keep",
            Action::Favorite => "favorite",
            Action::Delete => "delete",
            Action::Skip => "skip",
        }
    }

    pub fn parse(s: &str) -> Option<Action> {
        match s {
            "keep" => Some(Action::Keep),
            "favorite" => Some(Action::Favorite),
            "delete" => Some(Action::Delete),
            "skip" => Some(Action::Skip),
            _ => None,
        }
    }

    /// Надпись на кнопке.
    pub const fn label(self) -> &'static str {
        match self {
            Action::Keep => "Сохранить",
            Action::Favorite => "В избранное",
            Action::Delete => "Удалить",
            Action::Skip => "Пропустить",
        }
    }

    /// Надпись в счётчике.
    pub const fn counter(self) -> &'static str {
        match self {
            Action::Keep => "сохранено",
            Action::Favorite => "в избранном",
            Action::Delete => "помечено",
            Action::Skip => "пропущено",
        }
    }
}

/// Направление свайпа: вправо — сохранить, влево — удалить (в «Отборе» —
/// пропустить), вверх — в избранное, вниз — отложить на потом.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub fn parse(s: &str) -> Option<Direction> {
        match s {
            "left" => Some(Direction::Left),
            "right" => Some(Direction::Right),
            "up" => Some(Direction::Up),
            "down" => Some(Direction::Down),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Direction::Left => "left",
            Direction::Right => "right",
            Direction::Up => "up",
            Direction::Down => "down",
        }
    }

    /// Решение, которое записывает свайп в данном режиме. В «Отборе» влево —
    /// это «пропустить», а не удалить: оригиналы там не трогаются. У «позже»
    /// решения нет — карта просто возвращается в конец колоды.
    pub const fn action_for(self, mode: WorkMode) -> Option<Action> {
        match (self, mode) {
            (Direction::Left, WorkMode::Curate) => Some(Action::Delete),
            (Direction::Left, WorkMode::Select) => Some(Action::Skip),
            (Direction::Right, _) => Some(Action::Keep),
            (Direction::Up, _) => Some(Action::Favorite),
            (Direction::Down, _) => None,
        }
    }

    /// Направление, которым карта с таким решением улетает с экрана (для отмены).
    pub const fn of_action(action: Action) -> Direction {
        match action {
            Action::Delete | Action::Skip => Direction::Left,
            Action::Keep => Direction::Right,
            Action::Favorite => Direction::Up,
        }
    }
}

/// Одна фотография в папке.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaItem {
    pub id: i64,
    /// Путь относительно корня папки.
    pub rel: String,
    pub name: String,
    /// Дата снимка из EXIF или время изменения файла (unix, секунды).
    pub date: i64,
    pub mtime: i64,
    pub size: u64,
}

impl MediaItem {
    pub fn path(&self, root: &Path) -> PathBuf {
        root.join(&self.rel)
    }
}

/// Человекочитаемый размер: `12 МБ`. Дробная часть отбрасывается, если она нулевая.
pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{} ГБ", trim_zero(b / GB))
    } else if b >= MB {
        format!("{} МБ", trim_zero(b / MB))
    } else if b >= KB {
        format!("{:.0} КБ", b / KB)
    } else {
        format!("{bytes} Б")
    }
}

fn trim_zero(v: f64) -> String {
    let s = format!("{v:.1}");
    let s = s.trim_end_matches(".0").trim_end_matches('.');
    s.replace('.', ",")
}

const MONTHS: [&str; 12] = [
    "янв", "фев", "мар", "апр", "май", "июн", "июл", "авг", "сен", "окт", "ноя", "дек",
];

/// Дата вида `12 мар 2024`. Время интерпретируется как UTC: нужна только сортировка и показ.
pub fn format_date(unix: i64) -> String {
    let (y, m, d) = civil_from_days(unix.div_euclid(86_400));
    let month = MONTHS[(m - 1) as usize];
    format!("{d} {month} {y}")
}

/// Дата и время вида `12 мар 2024, 14:05`.
pub fn format_datetime(unix: i64) -> String {
    let (y, m, d) = civil_from_days(unix.div_euclid(86_400));
    let secs_of_day = unix.rem_euclid(86_400);
    let (hh, mm) = (secs_of_day / 3600, (secs_of_day % 3600) / 60);
    let month = MONTHS[(m - 1) as usize];
    format!("{d} {month} {y}, {hh:02}:{mm:02}")
}

/// Переводит unix-время в (год, месяц, день). Алгоритм Говарда Хиннанта.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (y + i64::from(m <= 2), m, d)
}

/// Переводит (год, месяц, день) в число дней с 1970-01-01.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let doy = (153 * u64::from(if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + u64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_roundtrip() {
        for days in [-10_000i64, -1, 0, 1, 19_000, 20_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
    }

    #[test]
    fn actions_roundtrip_and_swipes_depend_on_mode() {
        for action in [Action::Keep, Action::Favorite, Action::Delete, Action::Skip] {
            assert_eq!(Action::parse(action.as_str()), Some(action));
            assert!(matches!(action, Action::Skip) == (action.label() == "Пропустить"));
        }
        // В «Расхламлении» влево — удалить, в «Отборе» — пропустить.
        assert_eq!(Direction::Left.action_for(WorkMode::Curate), Some(Action::Delete));
        assert_eq!(Direction::Left.action_for(WorkMode::Select), Some(Action::Skip));
        assert_eq!(Direction::Right.action_for(WorkMode::Select), Some(Action::Keep));
        assert_eq!(Direction::Up.action_for(WorkMode::Select), Some(Action::Favorite));
        assert_eq!(Direction::Down.action_for(WorkMode::Select), None);
        assert_eq!(Direction::of_action(Action::Skip), Direction::Left);
        assert_eq!(Action::Skip.counter(), "пропущено");
    }

    #[test]
    fn known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(format_date(1_710_211_200), "12 мар 2024");
    }

    #[test]
    fn sizes() {
        assert_eq!(format_size(512), "512 Б");
        assert_eq!(format_size(2_048), "2 КБ");
        assert_eq!(format_size(5 * 1024 * 1024), "5 МБ");
        assert_eq!(format_size(1_500_000_000), "1,4 ГБ");
    }
}
