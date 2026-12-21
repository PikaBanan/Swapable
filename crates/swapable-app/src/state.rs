//! Общее состояние интерфейса, доступное всем компонентам через контекст.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use dioxus::prelude::*;
use serde::Deserialize;

use swapable_core::apply::ApplyReport;
use swapable_core::{ApplyEvent, ClearEvent, ClearReport, Direction, Engine, FolderRow, ScanEvent, Session, Settings};

use crate::themes::ThemeRegistry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Стартовый экран: выбор папки.
    Picker,
    /// Закрытая пачка перед началом новой порции карт.
    Pack,
    /// Колода.
    Deck,
    /// Колода разобрана: итоги и применение черновика.
    Summary,
}

/// Сколько карт в одной пачке.
pub const PACK_SIZE: usize = 12;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanState {
    pub running: bool,
    pub found: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ApplyState {
    Idle,
    Running { done: usize, total: usize },
    Done(ApplyReport),
    Failed(String),
}

impl Default for ApplyState {
    fn default() -> Self {
        ApplyState::Idle
    }
}

/// Состояние фоновой очистки всех превью.
#[derive(Debug, Clone, PartialEq)]
pub enum ClearThumbsState {
    Idle,
    Running,
    Done(ClearReport),
    Failed(String),
}

impl Default for ClearThumbsState {
    fn default() -> Self {
        ClearThumbsState::Idle
    }
}

/// Карта, которая улетает с экрана и ждёт конца анимации.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Leaving {
    pub id: i64,
    pub dir: Direction,
}

/// Карта, возвращающаяся в колоду после отмены.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Returning {
    pub id: i64,
    pub dir: Direction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenFolder {
    pub id: i64,
    pub root: PathBuf,
}

/// Сигналы состояния. Не зависят от каналов, поэтому их можно захватывать
/// в корутинах, которые создают эти каналы.
#[derive(Clone, Copy)]
pub struct State {
    /// Ядро. Ссылка живёт столько же, сколько окно, поэтому её можно свободно копировать.
    pub engine: &'static Arc<Engine>,
    /// Реестр тем (встроенные + пользовательские), загружается один раз при старте.
    pub themes: &'static ThemeRegistry,
    pub screen: Signal<Screen>,
    pub settings: Signal<Settings>,
    pub settings_open: Signal<bool>,
    pub folder: Signal<Option<OpenFolder>>,
    pub session: Signal<Option<Session>>,
    /// id файла → адрес миниатюры.
    pub thumbs: Signal<HashMap<i64, String>>,
    /// Файлы, для которых миниатюру не удалось создать.
    pub broken: Signal<HashSet<i64>>,
    /// Файлы, миниатюры для которых уже запрошены.
    pub requested: Signal<HashSet<i64>>,
    pub leaving: Signal<Vec<Leaving>>,
    pub returning: Signal<Option<Returning>>,
    /// Карта, которая после «позже» возвращается в конец колоды (анимация подсадки).
    pub settling: Signal<Option<i64>>,
    /// Текущая открытая пачка: id карт, которые в неё вошли.
    pub pack: Signal<Vec<i64>>,
    /// Счётчик «пачка только что открыта»: пока он больше нуля, колода
    /// проигрывает анимацию раздачи карт из пачки.
    pub fresh_pack: Signal<u64>,
    /// Открыт ли полноэкранный зум верхней карты (клавиша Z).
    pub zoomed: Signal<bool>,
    pub scan: Signal<ScanState>,
    pub apply: Signal<ApplyState>,
    pub clear_thumbs: Signal<ClearThumbsState>,
    pub recent: Signal<Vec<FolderRow>>,
}

#[derive(Clone, Copy)]
pub struct Ui {
    pub state: State,
    /// Диалог выбора папки (работает в отдельном потоке).
    pub picker: Coroutine<Option<PathBuf>>,
    pub scan_events: Coroutine<ScanEvent>,
    pub apply_events: Coroutine<ApplyEvent>,
    pub clear_events: Coroutine<ClearEvent>,
}

impl std::ops::Deref for Ui {
    type Target = State;

    fn deref(&self) -> &State {
        &self.state
    }
}

impl std::ops::DerefMut for Ui {
    fn deref_mut(&mut self) -> &mut State {
        &mut self.state
    }
}

/// События от слоя жестов в WebView.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GestureEvent {
    #[serde(rename = "swipe")]
    Swipe { dir: String, id: i64 },
    #[serde(rename = "gone")]
    Gone { id: i64 },
    #[serde(rename = "returned")]
    Returned { id: i64 },
    /// Анимация открытия пачки в WebView доиграла — можно раздавать карты.
    #[serde(rename = "packOpened")]
    PackOpened,
    /// Полноэкранный зум фото открыт или закрыт.
    #[serde(rename = "zoom")]
    Zoom { active: bool },
    /// Ошибка из theme.js активной темы (пишется в журнал).
    #[serde(rename = "themeError")]
    ThemeError { message: String },
}

/// Команды своей рамки окна из WebView (жесты заголовка).
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChromeEvent {
    /// `action`: `drag` — начать перемещение окна, `toggleMax` — развернуть/восстановить.
    #[serde(rename = "window")]
    Window { action: String },
}
