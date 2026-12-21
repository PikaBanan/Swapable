//! Действия пользователя: выбор папки, решения по картам, отмена, применение.
//! Здесь сходятся сигналы интерфейса и ядро.

use std::path::PathBuf;
use std::sync::Arc;

use dioxus::prelude::*;

use crate::state::{
    ApplyState, ClearThumbsState, GestureEvent, Leaving, OpenFolder, Returning, ScanState, Screen, State, Ui, PACK_SIZE,
};
use swapable_core::{ApplyEvent, ClearEvent, Direction, ScanEvent, ScanResult, Session, Settings, WorkMode};

/// Открывает системный диалог выбора папки в отдельном потоке.
pub fn pick_folder(ui: Ui) {
    let tx = ui.picker.tx().clone();
    let start = ui.settings.read().last_folder.clone();
    std::thread::spawn(move || {
        let mut dialog = rfd::FileDialog::new();
        if let Some(dir) = start.filter(|d| PathBuf::from(d).is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        let choice = dialog.pick_folder();
        let _ = tx.unbounded_send(choice);
    });
}

// ---- Скан ------------------------------------------------------------------

pub fn open_folder(mut state: State, root: PathBuf, scan_tx: UnboundedSender<ScanEvent>) {
    state.settings_open.set(false);
    exit_zoom();
    log::info!("открывается папка: {}", root.display());
    state.scan.set(ScanState { running: true, found: 0, error: None });
    state.screen.set(Screen::Picker);
    state.engine.scan(root, Arc::new(move |event| {
        let _ = scan_tx.unbounded_send(event);
    }));
}

pub fn on_scan_event(mut state: State, event: ScanEvent) {
    match event {
        ScanEvent::Progress(found) => {
            state.scan.write().found = found;
        }
        ScanEvent::Failed(message) => {
            log::error!("сканирование не удалось: {message}");
            state.scan.set(ScanState { error: Some(message), ..ScanState::default() });
        }
        ScanEvent::Done(result) => finish_scan(state, result),
    }
}

fn finish_scan(mut state: State, result: ScanResult) {
    let session = Session::new(result.items, result.decisions);
    let (total, decided) = (session.total(), session.total() - session.remaining());
    let remaining = session.remaining();
    let last_folder = result.root.to_string_lossy().into_owned();

    reset_thumbs(state);
    state.leaving.write().clear();
    state.returning.set(None);
    state.pack.write().clear();
    state.fresh_pack.set(0);
    state.settling.set(None);
    state.folder.set(Some(OpenFolder { id: result.folder_id, root: result.root }));
    log::info!("папка открыта: {total} файлов, решено {decided}, осталось {remaining}");
    state.session.set(Some(session));
    state.scan.set(ScanState::default());
    state.recent.set(state.engine.recent_folders());

    let settings = state.settings.read().clone();
    if settings.last_folder.as_deref() != Some(last_folder.as_str()) {
        match state.engine.update_settings(|s| s.last_folder = Some(last_folder.clone())) {
            Ok(settings) => state.settings.set(settings),
            Err(e) => log::warn!("не удалось сохранить настройки: {e}"),
        }
    }

    // Если остались неразобранные карты — начинаем с закрытой пачки.
    state.screen.set(if remaining == 0 { Screen::Summary } else { Screen::Pack });
}

// ---- Пачки ------------------------------------------------------------------

/// Просит слой жестов проиграть открытие пачки. Когда анимация доиграет,
/// из WebView придёт событие `packOpened`.
pub fn open_pack(ui: Ui) {
    if *ui.screen.read() != Screen::Pack {
        return;
    }
    spawn(async move {
        let _ = document::eval("window.__swapable && window.__swapable.openPack()").await;
    });
}

/// Пачка открыта: берём до `PACK_SIZE` следующих карт очереди и раздаём их.
pub fn pack_opened(mut state: State) {
    if *state.screen.read() != Screen::Pack {
        return;
    }
    let ids: Vec<i64> = state
        .session
        .read()
        .as_ref()
        .map(|s| s.next(PACK_SIZE).into_iter().map(|item| item.id).collect())
        .unwrap_or_default();
    if ids.is_empty() {
        // Открывать нечего (все карты уже решены) — сразу к итогам.
        state.screen.set(Screen::Summary);
        return;
    }
    log::info!("открыта пачка: {} карт", ids.len());
    state.pack.set(ids);
    state.settling.set(None);
    state.screen.set(Screen::Deck);
    deal_cards(state);
}

/// Включает анимацию раздачи карт из пачки и снимает флаг, когда она закончилась.
fn deal_cards(mut state: State) {
    let token = { *state.fresh_pack.read() + 1 };
    state.fresh_pack.set(token);
    let wait = if state.settings.read().reduce_motion { 280 } else { 850 };
    // spawn_forever, а не spawn: раздача запускается и из обработчиков экранов, которые
    // тут же размонтируются («Сбросить черновик» на итогах). Обычная задача компонента
    // отменилась бы вместе с ним, и флаг .deck--fresh завис бы навсегда — карта перестала
    // бы двигаться, потому что её transform держит анимация sw-deal с fill: both.
    dioxus::core::spawn_forever(async move {
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        let still = { *state.fresh_pack.read() == token };
        if still {
            state.fresh_pack.set(0);
        }
    });
}

/// Сбрасывает in-memory список превью, чтобы ближайшие карты запросили их заново.
fn reset_thumbs(mut state: State) {
    state.thumbs.write().clear();
    state.broken.write().clear();
    state.requested.write().clear();
}

/// Заказывает миниатюры для ближайших карт колоды.
pub fn request_thumbs(mut state: State) {
    let Some(folder) = state.folder.read().clone() else { return };
    let wanted = state.session.read().as_ref().map(|s| s.next(6)).unwrap_or_default();

    let thumbs = state.thumbs.read();
    let broken = state.broken.read();
    let mut requested = state.requested.write();
    for item in wanted {
        if !thumbs.contains_key(&item.id) && !broken.contains(&item.id) && requested.insert(item.id) {
            state.engine.request_thumb(folder.id, &folder.root, &item);
        }
    }
}

// ---- Решения ---------------------------------------------------------------

pub fn on_gesture(mut state: State, event: GestureEvent) {
    match event {
        GestureEvent::Swipe { dir, id } => match Direction::parse(&dir) {
            Some(dir) => {
                let mode = state.settings.read().mode;
                match dir.action_for(mode) {
                    Some(action) => swipe(state, action, id, dir),
                    None => later(state, id),
                }
            }
            None => log::warn!("неизвестное направление свайпа: {dir}"),
        },
        GestureEvent::Gone { id } => {
            // Отложенная карта не удаляется из колоды, а возвращается в её конец:
            // помечаем её «подсаживающейся», чтобы тема проиграла анимацию возврата в стопку.
            let mut was_later = false;
            state.leaving.write().retain(|card| {
                if card.id == id {
                    was_later = card.dir == Direction::Down;
                }
                card.id != id
            });
            if was_later {
                state.settling.set(Some(id));
            }
            if state.leaving.read().is_empty() {
                maybe_finish(state);
            }
        }
        GestureEvent::Returned { id } => {
            state.returning.write().take_if(|card| card.id == id);
            state.settling.write().take_if(|card| *card == id);
        }
        GestureEvent::PackOpened => pack_opened(state),
        GestureEvent::Zoom { active } => {
            state.zoomed.set(active);
            log::debug!("зум фото: {}", if active { "открыт" } else { "закрыт" });
        }
        GestureEvent::ThemeError { message } => log::warn!("theme.js: {message}"),
    }
}

fn swipe(mut state: State, action: swapable_core::Action, id: i64, dir: Direction) {
    let Some(folder) = state.folder.read().clone() else { return };
    {
        let Ok(mut session) = state.session.try_write() else { return };
        let Some(session) = (&mut *session).as_mut() else { return };
        // Реагируем только на верхнюю карту: события от уже улетевших карточек игнорируются.
        if session.top().map(|card| card.id) != Some(id) || !session.decide(id, action) {
            return;
        }
    }

    if let Err(e) = state.engine.record(folder.id, id, action) {
        log::error!("не удалось сохранить решение: {e}");
    }
    state.leaving.write().push(Leaving { id, dir });
}

/// «Позже»: верхняя карта уходит в конец текущей пачки. Решение не записывается.
fn later(mut state: State, id: i64) {
    let pack = state.pack.read().clone();
    {
        let Ok(mut session) = state.session.try_write() else { return };
        let Some(session) = (&mut *session).as_mut() else { return };
        if session.top().map(|card| card.id) != Some(id) || !session.later(id, &pack) {
            return;
        }
    }
    state.leaving.write().push(Leaving { id, dir: Direction::Down });
}

/// Переключает экран, когда последняя карта пачки долетела: либо следующая
/// закрытая пачка, либо итоги, если карты в папке закончились.
fn maybe_finish(mut state: State) {
    if *state.screen.read() != Screen::Deck || !state.leaving.read().is_empty() {
        return;
    }
    let Some(session) = state.session.read().clone() else { return };
    if session.remaining() == 0 {
        state.screen.set(Screen::Summary);
        return;
    }
    let pack = state.pack.read().clone();
    let pack_left = pack.iter().any(|id| !session.is_decided(*id));
    if !pack_left {
        state.screen.set(Screen::Pack);
    }
}

pub fn undo(mut state: State) {
    let Some(folder) = state.folder.read().clone() else { return };
    let undone = {
        let Ok(mut session) = state.session.try_write() else { return };
        let Some(session) = (&mut *session).as_mut() else { return };
        session.undo()
    };
    let Some((item, action)) = undone else { return };

    if let Err(e) = state.engine.undo(folder.id, item.id) {
        log::error!("не удалось отменить решение: {e}");
    }
    // Если карта ещё улетает, она тут же возвращается на место.
    state.leaving.write().retain(|card| card.id != item.id);
    // Отменённая карта могла быть из прошлой пачки — возвращаем её в текущую,
    // чтобы она показалась наверху колоды.
    {
        let mut pack = state.pack.write();
        if !pack.contains(&item.id) {
            pack.insert(0, item.id);
        }
    }
    state.returning.set(Some(Returning { id: item.id, dir: Direction::of_action(action) }));
    state.settling.set(None);

    // С итогов или с экрана пачки отмена возвращает прямо в колоду.
    let back_to_deck = matches!(*state.screen.read(), Screen::Summary | Screen::Pack);
    if back_to_deck {
        state.screen.set(Screen::Deck);
    }
    state.fresh_pack.set(0);
}

/// Сбрасывает весь черновик: все карты возвращаются в колоду первой пачкой.
pub fn clear_draft(mut state: State) {
    let Some(folder) = state.folder.read().clone() else { return };
    let ids: Vec<i64> = {
        let Ok(mut session) = state.session.try_write() else { return };
        let Some(session) = (&mut *session).as_mut() else { return };
        session.clear();
        session.next(PACK_SIZE).into_iter().map(|item| item.id).collect()
    };
    state.leaving.write().clear();
    state.returning.set(None);
    state.settling.set(None);
    state.pack.set(ids);
    if let Err(e) = state.engine.clear_draft(folder.id) {
        log::error!("не удалось сбросить черновик: {e}");
    }
    state.screen.set(Screen::Deck);
    // Колода собирается заново — раздаём карты первой пачки с анимацией.
    deal_cards(state);
}

// ---- Применение ------------------------------------------------------------

pub fn start_apply(mut state: State, apply_tx: UnboundedSender<ApplyEvent>) {
    let (Some(folder), Some(session)) = (state.folder.read().clone(), state.session.read().clone()) else {
        return;
    };
    let mode = state.settings.read().mode;
    // План зависит от режима: «Отбор» только копирует выбранное в «Лучшее»
    // и никогда ничего не удаляет, «Расхламление» только отправляет помеченное в корзину.
    let (delete, copy) = swapable_core::apply::plan(mode, &session);
    let total = delete.len() + copy.len();
    if total == 0 {
        finish_without_delete(state);
        return;
    }
    match mode {
        WorkMode::Select => log::info!(
            "отбор: скопировать {} в «Лучшее» ({}), оригиналы остаются на месте",
            copy.len(),
            swapable_core::format_size(copy.iter().map(|i| i.size).sum())
        ),
        WorkMode::Curate => log::info!("расхламление: удалить {} в корзину", delete.len()),
    }
    state.apply.set(ApplyState::Running { done: 0, total });
    state.engine.apply(folder.id, folder.root, delete, copy, Arc::new(move |event| {
        let _ = apply_tx.unbounded_send(event);
    }));
}

/// Применять нечего (ни копий, ни удалений) — просто закрыть папку и забыть черновик.
pub fn finish_without_delete(state: State) {
    if let Some(folder) = state.folder.read().clone()
        && let Err(e) = state.engine.clear_draft(folder.id)
    {
        log::error!("не удалось очистить черновик: {e}");
    }
    close_folder(state);
}

pub fn on_apply_event(mut state: State, event: ApplyEvent) {
    match event {
        ApplyEvent::Progress { done, total } => state.apply.set(ApplyState::Running { done, total }),
        ApplyEvent::Done(report) => state.apply.set(ApplyState::Done(report)),
        ApplyEvent::Failed(message) => {
            log::error!("применение не удалось: {message}");
            state.apply.set(ApplyState::Failed(message));
        }
    }
}

pub fn close_folder(mut state: State) {
    exit_zoom();
    state.apply.set(ApplyState::Idle);
    state.session.set(None);
    state.folder.set(None);
    state.leaving.write().clear();
    state.returning.set(None);
    state.pack.write().clear();
    state.fresh_pack.set(0);
    state.settling.set(None);
    reset_thumbs(state);
    state.recent.set(state.engine.recent_folders());
    state.screen.set(Screen::Picker);
}

// ---- Очистка превью --------------------------------------------------------

/// Запускает фоновую очистку превью в обоих местах хранения.
pub fn clear_previews(mut state: State, clear_tx: UnboundedSender<ClearEvent>) {
    if matches!(*state.clear_thumbs.read(), ClearThumbsState::Running) {
        return;
    }
    state.clear_thumbs.set(ClearThumbsState::Running);
    log::info!("запущена очистка всех превью");
    state.engine.clear_previews(Arc::new(move |event| {
        let _ = clear_tx.unbounded_send(event);
    }));
}

pub fn on_clear_event(mut state: State, event: ClearEvent) {
    match event {
        ClearEvent::Done(report) => {
            log::info!(
                "превью очищены: {} файлов, {} байт, {} папок, пропущено {}",
                report.files,
                report.bytes,
                report.folders,
                report.skipped
            );
            // Ядро уже увеличило поколение и сохранило его в настройках —
            // подтягиваем их, чтобы новые адреса и фильтр событий были актуальны.
            let settings = state.engine.settings();
            state.settings.set(settings);
            reset_thumbs(state);
            state.clear_thumbs.set(ClearThumbsState::Done(report));
            // Если колода открыта, ближайшие карты сразу пересоздадут превью.
            if *state.screen.read() == Screen::Deck {
                request_thumbs(state);
            }
        }
        ClearEvent::Failed(message) => {
            log::error!("очистка превью не удалась: {message}");
            state.clear_thumbs.set(ClearThumbsState::Failed(message));
        }
    }
}

// ---- Клавиатура и настройки ------------------------------------------------

pub fn on_key(mut ui: Ui, event: Event<KeyboardData>) {
    use dioxus::html::input_data::keyboard_types::Code;

    let code = event.data().code();
    let ctrl = event.data().modifiers().ctrl();
    let undo_key = (code == Code::KeyZ && ctrl) || code == Code::Backspace;
    let to_right = matches!(code, Code::ArrowRight | Code::KeyD);
    let to_left = matches!(code, Code::ArrowLeft | Code::KeyA);
    let to_up = matches!(code, Code::ArrowUp | Code::KeyW);
    let to_down = matches!(code, Code::ArrowDown | Code::KeyS);

    if *ui.settings_open.read() {
        if code == Code::Escape {
            ui.settings_open.set(false);
        }
        return;
    }

    let screen = *ui.screen.read();
    let on_pack = screen == Screen::Pack;
    let on_deck = screen == Screen::Deck;

    // В зуме работает только Z (вернуть) и Esc; остальные действия колоды заблокированы.
    if *ui.zoomed.read() {
        if code == Code::KeyZ && !ctrl {
            event.prevent_default();
            toggle_zoom();
        } else if code == Code::Escape {
            event.prevent_default();
            exit_zoom();
        } else if undo_key
            || to_right
            || to_left
            || to_up
            || to_down
            || matches!(code, Code::Space | Code::Enter | Code::NumpadEnter)
        {
            event.prevent_default();
        }
        return;
    }

    // Обычный Z на колоде — приблизить верхнюю фотографию.
    if on_deck && code == Code::KeyZ && !ctrl {
        event.prevent_default();
        toggle_zoom();
        return;
    }

    // На экране пачки «Пробел» или «Enter» открывают её.
    if on_pack && matches!(code, Code::Space | Code::Enter | Code::NumpadEnter) {
        event.prevent_default();
        open_pack(ui);
        return;
    }

    if on_deck && (to_right || to_left || to_up || to_down) {
        event.prevent_default();
        let dir = if to_right {
            Direction::Right
        } else if to_left {
            Direction::Left
        } else if to_up {
            Direction::Up
        } else {
            Direction::Down
        };
        fling(dir);
    } else if undo_key && screen != Screen::Picker {
        event.prevent_default();
        undo(ui.state);
    }
}

/// Переключает полноэкранный зум верхней карты (клавиша Z).
pub fn toggle_zoom() {
    spawn(async move {
        let _ = document::eval("window.__swapable && window.__swapable.toggleZoom()").await;
    });
}

/// Закрывает полноэкранный зум, если он открыт.
pub fn exit_zoom() {
    spawn(async move {
        let _ = document::eval("window.__swapable && window.__swapable.exitZoom()").await;
    });
}

/// Просит слой жестов улететь верхнюю карту в сторону `dir`.
pub fn fling(dir: Direction) {
    let dir = dir.as_str();
    spawn(async move {
        let _ = document::eval(&format!("window.__swapable && window.__swapable.fling('{dir}')")).await;
    });
}

/// Копирует текст в буфер обмена через WebView: сначала Clipboard API,
/// а если он недоступен (нестандартный origin) — скрытой textarea и execCommand.
pub async fn copy_text(text: &str) -> Result<(), String> {
    let json = serde_json::to_string(text).map_err(|e| e.to_string())?;
    let script = format!(
        r#"
        (() => {{
            const text = {json};
            const send = (ok, err) => dioxus.send(ok ? 'ok' : ('err:' + (err || 'copy failed')));
            const fallback = () => {{
                try {{
                    const ta = document.createElement('textarea');
                    ta.value = text;
                    ta.setAttribute('readonly', '');
                    ta.style.position = 'fixed';
                    ta.style.opacity = '0';
                    document.body.appendChild(ta);
                    ta.select();
                    const ok = document.execCommand('copy');
                    ta.remove();
                    send(ok, ok ? '' : 'execCommand');
                }} catch (e) {{ send(false, String(e)); }}
            }};
            try {{
                if (navigator.clipboard && navigator.clipboard.writeText) {{
                    navigator.clipboard.writeText(text).then(() => send(true, ''), () => fallback());
                }} else {{
                    fallback();
                }}
            }} catch (e) {{ fallback(); }}
        }})()
        "#
    );
    let mut eval = document::eval(&script);
    match eval.recv::<String>().await {
        Ok(reply) if reply == "ok" => Ok(()),
        Ok(reply) => Err(reply.strip_prefix("err:").unwrap_or(&reply).to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// Открывает папку пользовательских тем в проводнике (создаёт её, если ещё нет).
pub fn open_themes_dir() {
    let dir = swapable_core::paths::themes_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::warn!("не удалось создать папку тем {}: {e}", dir.display());
        return;
    }
    #[cfg(target_os = "windows")]
    if let Err(e) = std::process::Command::new("explorer").arg(&dir).spawn() {
        log::warn!("не удалось открыть папку тем {}: {e}", dir.display());
    }
    #[cfg(not(target_os = "windows"))]
    let _ = &dir;
}

/// Меняет одну настройку и сохраняет её в базе. Смена места хранения превью
/// применяется сразу: старые адреса в памяти сбрасываются, ближайшие карты
/// запрашиваются уже из нового места (старые файлы не переносятся).
pub fn update_settings(mut state: State, change: impl FnOnce(&mut Settings)) {
    let previous_location = state.settings.read().thumb_location;
    match state.engine.update_settings(change) {
        Ok(settings) => {
            let location_changed = settings.thumb_location != previous_location;
            state.settings.set(settings);
            if location_changed {
                log::info!("место хранения превью изменено");
                reset_thumbs(state);
                if *state.screen.read() == Screen::Deck {
                    request_thumbs(state);
                }
            }
        }
        Err(e) => log::warn!("не удалось сохранить настройки: {e}"),
    }
}
