//! Корневой компонент: создаёт состояние, каналы к ядру и экраны.
//! Здесь же подключается тема: её CSS грузится по протоколу `swapable://` из реестра тем
//! (встроенные + пользовательские), а `theme.js` — через мини-рантайм хуков.

use std::sync::Arc;

use dioxus::prelude::*;
use futures_util::StreamExt;

use crate::logic;
use crate::state::{ApplyState, ChromeEvent, GestureEvent, Screen, State, Ui};
use crate::themes::ThemeRegistry;
use crate::ui::{DeckScreen, PackScreen, PickerScreen, SettingsModal, SummaryScreen};
use swapable_core::{ApplyEvent, ClearEvent, Engine, ScanEvent, Settings, ThumbEvent};

const GESTURE_JS: &str = include_str!("../assets/gesture.js");
/// Своя рамка окна: перетаскивание за заголовок и двойной клик по нему.
const CHROME_JS: &str = include_str!("../assets/chrome.js");
/// Мини-рантайм тем: принимает `theme.js` активной темы и раздаёт хуки.
const THEME_RUNTIME_JS: &str = include_str!("../assets/theme_runtime.js");
/// База: раскладка, компоненты, библиотека анимаций `sw-*` и значения по умолчанию.
const BASE_CSS: &str = include_str!("../assets/base.css");

pub fn app() -> Element {
    // Ядро и реестр тем берём из контекста/загружаем один раз за жизнь окна.
    let engine_ctx = use_context::<Arc<Engine>>();
    let engine: &'static Arc<Engine> = use_hook(|| -> &'static Arc<Engine> { Box::leak(Box::new(engine_ctx)) });
    let themes: &'static ThemeRegistry =
        use_hook(|| -> &'static ThemeRegistry { Box::leak(Box::new(ThemeRegistry::load())) });
    // Своя рамка окна: системный заголовок скрыт, окном управляют кнопки в `.titlebar`.
    let desktop = dioxus::desktop::use_window();
    let mut maximized = use_signal(|| desktop.window.is_maximized());
    let mut state = State {
        engine,
        themes,
        screen: use_signal(|| Screen::Picker),
        settings: use_signal(Settings::default),
        settings_open: use_signal(|| false),
        folder: use_signal(|| None),
        session: use_signal(|| None),
        thumbs: use_signal(std::collections::HashMap::new),
        broken: use_signal(std::collections::HashSet::new),
        requested: use_signal(std::collections::HashSet::new),
        leaving: use_signal(Vec::new),
        returning: use_signal(|| None),
        settling: use_signal(|| None),
        pack: use_signal(Vec::new),
        fresh_pack: use_signal(|| 0u64),
        zoomed: use_signal(|| false),
        scan: use_signal(Default::default),
        apply: use_signal(ApplyState::default),
        clear_thumbs: use_signal(Default::default),
        recent: use_signal(Vec::new),
    };

    // Скан папки: ядро работает в фоне, события приходят в корутину.
    let scan_events = use_coroutine(move |mut rx: UnboundedReceiver<ScanEvent>| async move {
        while let Some(event) = rx.next().await {
            logic::on_scan_event(state, event);
        }
    });
    let scan_tx = scan_events.tx().clone();

    let apply_events = use_coroutine(move |mut rx: UnboundedReceiver<ApplyEvent>| async move {
        while let Some(event) = rx.next().await {
            logic::on_apply_event(state, event);
        }
    });

    let clear_events = use_coroutine(move |mut rx: UnboundedReceiver<ClearEvent>| async move {
        while let Some(event) = rx.next().await {
            logic::on_clear_event(state, event);
        }
    });

    // Папка из аргумента командной строки открывается сразу после запуска.
    let start_folder = use_context::<Option<std::path::PathBuf>>();
    let start_path = start_folder.clone();
    let start_tx = scan_tx.clone();
    use_effect(move || {
        if let Some(path) = start_path.clone() {
            logic::open_folder(state, path, start_tx.clone());
        }
    });

    let picker = use_coroutine(move |mut rx: UnboundedReceiver<Option<std::path::PathBuf>>| {
        let scan_tx = scan_tx.clone();
        async move {
            while let Some(Some(path)) = rx.next().await {
                logic::open_folder(state, path, scan_tx.clone());
            }
        }
    });

    // Слой жестов: один eval на всё окно, события приходят от слушателей JS.
    use_coroutine(move |_never: UnboundedReceiver<()>| async move {
        let mut eval = document::eval(GESTURE_JS);
        loop {
            match eval.recv::<GestureEvent>().await {
                Ok(event) => logic::on_gesture(state, event),
                Err(_) => break,
            }
        }
    });

    // Команды своей рамки окна: перетаскивание за заголовок и двойной клик.
    let chrome_desktop = desktop.clone();
    use_coroutine(move |_never: UnboundedReceiver<()>| {
        let desktop = chrome_desktop.clone();
        async move {
            let mut eval = document::eval(CHROME_JS);
            loop {
                match eval.recv::<ChromeEvent>().await {
                    Ok(ChromeEvent::Window { action }) => match action.as_str() {
                        "drag" => desktop.drag(),
                        "toggleMax" => {
                            let next = !desktop.window.is_maximized();
                            desktop.window.set_maximized(next);
                            maximized.set(next);
                        }
                        other => log::warn!("неизвестная команда окна: {other}"),
                    },
                    Err(_) => break,
                }
            }
        }
    });

    // Состояние «развёрнуто» может измениться и без наших кнопок (Win+↑, перетаскивание
    // к краю экрана) — подхватываем его, чтобы иконка кнопки и атрибут окна были верными.
    let poll_desktop = desktop.clone();
    use_coroutine(move |_never: UnboundedReceiver<()>| {
        let desktop = poll_desktop.clone();
        async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(250));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                let actual = desktop.window.is_maximized();
                if *maximized.peek() != actual {
                    maximized.set(actual);
                }
            }
        }
    });

    // Рантайм тем: держит канал открытым и пишет ошибки theme.js в журнал.
    use_coroutine(move |_never: UnboundedReceiver<()>| async move {
        let mut eval = document::eval(THEME_RUNTIME_JS);
        loop {
            match eval.recv::<GestureEvent>().await {
                Ok(GestureEvent::ThemeError { message }) => log::warn!("theme.js: {message}"),
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });

    // Миниатюры: пул потоков ядра пересылает результаты в корутину.
    let thumbs = use_coroutine(move |mut rx: UnboundedReceiver<ThumbEvent>| async move {
        while let Some(event) = rx.next().await {
            let current_epoch = state.settings.read().thumb_epoch;
            match event {
                ThumbEvent::Ready { id, epoch, url } => {
                    // Результаты старого поколения пришли уже после смены места
                    // или очистки — их место заняли новые запросы.
                    if epoch == current_epoch {
                        state.thumbs.write().insert(id, url);
                    }
                }
                ThumbEvent::Failed { id, epoch, message } => {
                    if epoch == current_epoch {
                        state.broken.write().insert(id);
                        log::warn!("миниатюра {id}: {message}");
                    }
                }
            }
        }
    });
    use_hook(|| {
        let (tx, rx) = std::sync::mpsc::channel::<ThumbEvent>();
        engine.start_thumbs(3, tx);
        let forward = thumbs.tx().clone();
        std::thread::spawn(move || {
            while let Ok(event) = rx.recv() {
                let _ = forward.unbounded_send(event);
            }
        });
    });

    // Первая загрузка: настройки и список недавних папок.
    use_effect(move || {
        state.settings.set(engine.settings());
        state.recent.set(engine.recent_folders());
    });

    // theme.js активной темы: загружаем в рантайм при смене темы (повторно — no-op).
    let mut loaded_theme = use_signal(String::new);
    use_effect(move || {
        let requested = state.settings.read().theme.clone();
        let key = state.themes.resolve_key(&requested);
        if *loaded_theme.read() == key {
            return;
        }
        loaded_theme.set(key.clone());
        let Some(style) = state.themes.style_of(&key) else { return };
        let js = style.js.clone();
        if js.trim().is_empty() {
            spawn(async move {
                let _ = document::eval("window.SwapableTheme && window.SwapableTheme.unload()").await;
            });
            return;
        }
        let key_lit = serde_json::to_string(&key).unwrap_or_else(|_| "\"\"".into());
        let src_lit = serde_json::to_string(&js).unwrap_or_else(|_| "\"\"".into());
        // Ждём, пока рантайм тем появится в окне (он грузится параллельно), и отдаём ему theme.js.
        spawn(async move {
            let script = format!(
                "new Promise((resolve) => {{ let n = 0; const tick = () => {{ if (window.SwapableTheme) {{ window.SwapableTheme.load({key_lit}, {src_lit}); resolve(true); }} else if (++n < 150) setTimeout(tick, 40); else resolve(false); }}; tick(); }})"
            );
            let _ = document::eval(&script).await;
        });
    });

    // Сообщаем теме о смене экрана (хук onScreen).
    let screen_for_theme = state.screen;
    use_effect(move || {
        let name = match *screen_for_theme.read() {
            Screen::Picker => "picker",
            Screen::Pack => "pack",
            Screen::Deck => "deck",
            Screen::Summary => "summary",
        };
        spawn(async move {
            let _ = document::eval(&format!(
                "window.SwapableTheme && window.SwapableTheme.emit('screen', {{ screen: '{name}' }})"
            ))
            .await;
        });
    });

    // Фокус на корне, чтобы клавиши работали после любого клика.
    let focus_screen = state.screen;
    use_effect(move || {
        focus_screen();
        spawn(async {
            let _ = document::eval("document.getElementById('app').focus()").await;
        });
    });

    let ui = Ui { state, picker, scan_events, apply_events, clear_events };
    use_context_provider(|| ui);

    let screen = *state.screen.read();
    let settings = state.settings.read().clone();
    let accent = settings.resolved_accent();
    let on_accent = contrast_text(&accent);
    // Неизвестный ключ темы (например, тему удалили) заменяем темой по умолчанию.
    let theme_key = state.themes.resolve_key(&settings.theme);
    let theme_href = state
        .themes
        .style_of(&theme_key)
        .map(|style| style.css_href())
        .unwrap_or_default();
    let threshold = settings.swipe_threshold;
    let motion = if settings.reduce_motion { "reduced" } else { "full" };
    let settings_open = *state.settings_open.read();
    let is_maximized = *maximized.read();
    let max_attr = if is_maximized { "true" } else { "false" };
    let max_title = if is_maximized { "Восстановить" } else { "Развернуть" };
    let max_glyph = if is_maximized { "winbtn__glyph--restore" } else { "winbtn__glyph--max" };
    let desktop_min = desktop.clone();
    let desktop_max = desktop.clone();
    let desktop_close = desktop.clone();
    let mut maximized_click = maximized;

    rsx! {
        div {
            id: "app",
            tabindex: "-1",
            "data-motion": "{motion}",
            "data-theme": "{theme_key}",
            "data-maximized": "{max_attr}",
            style: "--accent: {accent}; --on-accent: {on_accent}; --swipe-threshold: {threshold}",
            onkeydown: move |event| logic::on_key(ui, event),

            style { "{BASE_CSS}" }
            link { rel: "stylesheet", href: "{theme_href}" }

            // Своя рамка окна вместо системного заголовка: бренд слева, кнопки справа.
            div { class: "titlebar",
                div { class: "titlebar__brand",
                    span { class: "titlebar__logo", "aria-hidden": "true" }
                    span { class: "titlebar__title", "Swapable" }
                }
                div { class: "wincontrols",
                    button {
                        class: "winbtn winbtn--min",
                        r#type: "button",
                        title: "Свернуть",
                        "aria-label": "Свернуть",
                        onclick: move |_| desktop_min.window.set_minimized(true),
                        span { class: "winbtn__glyph winbtn__glyph--min" }
                    }
                    button {
                        class: "winbtn winbtn--max",
                        r#type: "button",
                        title: "{max_title}",
                        "aria-label": "{max_title}",
                        onclick: move |_| {
                            let next = !*maximized_click.peek();
                            desktop_max.window.set_maximized(next);
                            maximized_click.set(next);
                        },
                        span { class: "winbtn__glyph {max_glyph}" }
                    }
                    button {
                        class: "winbtn winbtn--close",
                        r#type: "button",
                        title: "Закрыть",
                        "aria-label": "Закрыть",
                        onclick: move |_| desktop_close.close(),
                        span { class: "winbtn__glyph winbtn__glyph--close" }
                    }
                }
            }

            div { class: "app__body",
                match screen {
                    Screen::Picker => rsx! { PickerScreen {} },
                    Screen::Pack => rsx! { PackScreen {} },
                    Screen::Deck => rsx! { DeckScreen {} },
                    Screen::Summary => rsx! { SummaryScreen {} },
                }
            }

            if settings_open {
                SettingsModal {}
            }
        }
    }
}

/// Цвет текста на акцентной плашке: тёмный или светлый — по яркости акцента,
/// чтобы надпись читалась и на пастельных, и на насыщенных цветах.
fn contrast_text(hex: &str) -> &'static str {
    const DARK: &str = "#11111b";
    const LIGHT: &str = "#eff1f5";

    let Some(hex) = hex.strip_prefix('#') else { return DARK };
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return DARK;
    }
    let channel = |range: std::ops::Range<usize>| u8::from_str_radix(&hex[range], 16).unwrap_or(0) as f64 / 255.0;
    let linear = |c: f64| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    let luminance = 0.2126 * linear(channel(0..2)) + 0.7152 * linear(channel(2..4)) + 0.0722 * linear(channel(4..6));
    if luminance > 0.22 { DARK } else { LIGHT }
}
