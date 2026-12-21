//! Экран колоды: верхняя карта, стопка позади неё, прогресс и кнопки.
//!
//! Улетающие карты остаются в том же контейнере, что и стопка: так браузер
//! сохраняет тот же узел с инлайн-трансформацией, которую задал слой жестов.

use dioxus::prelude::*;

use crate::logic;
use crate::state::Ui;
use crate::ui::ModeSwitch;
use swapable_core::{Action, CardMode, Direction, MediaItem, WorkMode, format_date, format_size};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardState {
    Top,
    Back(u8),
    Leaving(Direction),
}

/// Одна карточка в стопке: либо лежит в колоде, либо улетает.
/// Улетающие и лежащие карты идут одним ключевым списком, чтобы Dioxus
/// переиспользовал тот же DOM-узел и CSS-анимация вылета играла на нём же.
struct StackEntry {
    item: MediaItem,
    url: Option<String>,
    state: CardState,
    returning: Option<Direction>,
    settling: bool,
}

#[component]
pub fn DeckScreen() -> Element {
    let mut ui = use_context::<Ui>();
    use_effect(move || logic::request_thumbs(ui.state));

    let session = ui.session.read().clone();
    let folder = ui.folder.read().clone();
    let leaving = ui.leaving.read().clone();
    let returning = *ui.returning.read();
    let settling = *ui.settling.read();
    let card_mode = ui.settings.read().card_mode;
    let work_mode = ui.settings.read().mode;
    let keep_label = work_mode.keep_label();
    let keep_counter = work_mode.keep_counter();

    // Карты текущей пачки, которые сейчас улетают (включая отложенные «позже»),
    // не должны попадать в стопку второй раз с тем же ключом. Колода показывает
    // только карты открытой пачки в порядке очереди.
    let leaving_ids: std::collections::HashSet<i64> = leaving.iter().map(|card| card.id).collect();
    let pack_ids: std::collections::HashSet<i64> = ui.pack.read().iter().copied().collect();
    let fresh = *ui.fresh_pack.read() > 0;
    let cards: Vec<MediaItem> = session
        .as_ref()
        .map(|s| s.next_where(3, |id| pack_ids.contains(&id) && !leaving_ids.contains(&id)))
        .unwrap_or_default();

    let select = work_mode == WorkMode::Select;
    let (favorites, kept, marked, remaining, total, history) = session
        .as_ref()
        .map(|s| {
            let favorites = s.count(Action::Favorite);
            // В «Отборе» влево — «пропустить»; старые пометки `Delete` из черновика
            // прежних версий тоже считаем пропуском, но никогда не удаляем.
            let marked = if select {
                s.count(Action::Skip) + s.count(Action::Delete)
            } else {
                s.count(Action::Delete)
            };
            (
                favorites,
                s.count(Action::Keep) + favorites,
                marked,
                s.remaining(),
                s.total(),
                s.history_len(),
            )
        })
        .unwrap_or_default();
    let mark_counter = if select { Action::Skip.counter() } else { Action::Delete.counter() };
    let mark_label = if select { Action::Skip.label() } else { Action::Delete.label() };
    // В «Отборе» пропуск — не удаление, поэтому красную долю прогресса не показываем.
    let delete_share = pct(if select { 0 } else { marked }, total);
    let folder_name = folder
        .as_ref()
        .and_then(|f| f.root.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    // Сначала улетающие карты (выше стопки), затем верх колоды и карты позади неё.
    let thumbs = ui.thumbs.read().clone();
    let mut entries: Vec<StackEntry> = Vec::with_capacity(leaving.len() + 3);
    for card in &leaving {
        if let Some(item) = session.as_ref().and_then(|s| s.item(card.id)) {
            entries.push(StackEntry {
                url: thumbs.get(&item.id).cloned(),
                item,
                state: CardState::Leaving(card.dir),
                returning: None,
                settling: false,
            });
        }
    }
    for (position, item) in cards.into_iter().enumerate() {
        let state = match position {
            0 => CardState::Top,
            1 => CardState::Back(1),
            _ => CardState::Back(2),
        };
        let returning = returning.filter(|r| position == 0 && r.id == item.id).map(|r| r.dir);
        let settling = settling == Some(item.id);
        entries.push(StackEntry {
            url: thumbs.get(&item.id).cloned(),
            item,
            state,
            returning,
            settling,
        });
    }

    rsx! {
        div { class: "topbar",
            div { class: "topbar__folder",
                button {
                    class: "btn btn--ghost",
                    onclick: move |_| logic::pick_folder(ui),
                    "Сменить папку"
                }
                span { class: "topbar__name", "{folder_name}" }
            }
            div { class: "progress",
                div { class: "progress__bar",
                    div { class: "progress__keep", style: "width: {pct(kept, total)}%" }
                    div { class: "progress__delete", style: "width: {delete_share}%" }
                }
                div { class: "progress__text",
                    b { "{kept}" } " {keep_counter}"
                    if favorites > 0 {
                        " · "
                        b { "{favorites}" } " в избранном"
                    }
                    " · "
                    b { "{marked}" } " {mark_counter} · "
                    b { "{remaining}" } " осталось"
                }
            }
            div { class: "topbar__actions",
                ModeSwitch {}
                button {
                    class: "btn btn--icon",
                    title: "Настройки",
                    "aria-label": "Настройки",
                    onclick: move |_| ui.settings_open.set(true),
                    span { class: "icon icon--settings" }
                }
            }
        }

        div {
            class: "deck",
            class: if card_mode == CardMode::Photo { "deck--photo" },
            class: if fresh { "deck--fresh" },

            div { class: "deck__stack",
                for entry in entries {
                    Card {
                        key: "{entry.item.id}",
                        item: entry.item,
                        url: entry.url,
                        state: entry.state,
                        returning: entry.returning,
                        settling: entry.settling,
                        keep_label,
                        mark_label,
                    }
                }
            }
        }

        div { class: "controls",
            button {
                class: "btn btn--icon",
                title: "Отменить (Ctrl+Z)",
                "aria-label": "Отменить",
                disabled: history == 0,
                onclick: move |_| logic::undo(ui.state),
                span { class: "icon icon--undo" }
            }
            button {
                class: "btn btn--icon btn--delete",
                title: "{mark_label} (←)",
                "aria-label": "{mark_label}",
                onclick: move |_| logic::fling(Direction::Left),
                span { class: "icon icon--delete" }
            }
            button {
                class: "btn btn--icon btn--later",
                title: "Позже (↓)",
                "aria-label": "Позже",
                onclick: move |_| logic::fling(Direction::Down),
                span { class: "icon icon--later" }
            }
            button {
                class: "btn btn--icon btn--favorite",
                title: "В избранное (↑)",
                "aria-label": "В избранное",
                onclick: move |_| logic::fling(Direction::Up),
                span { class: "icon icon--favorite" }
            }
            button {
                class: "btn btn--icon btn--keep",
                title: "{keep_label} (→)",
                "aria-label": "{keep_label}",
                onclick: move |_| logic::fling(Direction::Right),
                span { class: "icon icon--keep" }
            }
        }
        div { class: "hint",
            if select {
                "→ — копия в «Лучшее» · ← — пропустить · ↑ — в избранное · ↓ — позже · "
            } else {
                "→ — оставить · ← — удалить · ↑ — в избранное · ↓ — позже · "
            }
            kbd { "Ctrl" } "+" kbd { "Z" } " — отмена · " kbd { "Z" } " — приблизить"
        }
    }
}

fn pct(part: usize, total: usize) -> String {
    if total == 0 {
        return "0".into();
    }
    format!("{:.1}", part as f64 / total as f64 * 100.0)
}

#[derive(Clone, PartialEq, Props)]
struct CardProps {
    item: MediaItem,
    url: Option<String>,
    state: CardState,
    /// Карта возвращается в колоду после отмены — включает анимацию возврата.
    returning: Option<Direction>,
    /// Отложенная карта возвращается в конец колоды (анимация подсадки).
    settling: bool,
    /// Надпись на правом штампе: «Сохранить» или «В «Лучшее»».
    keep_label: &'static str,
    /// Надпись на левом штампе: «Удалить» или «Пропустить».
    mark_label: &'static str,
}

#[component]
fn Card(props: CardProps) -> Element {
    let ui = use_context::<Ui>();
    let item = props.item;
    let position_class = match props.state {
        CardState::Top => "card--top",
        CardState::Back(1) => "card--1",
        CardState::Back(_) => "card--2",
        CardState::Leaving(_) => "card--leaving",
    };
    // Направление вылета читает CSS темы: `.card--leaving[data-dir="up"] { animation: … }`.
    let leave_dir = match props.state {
        CardState::Leaving(dir) => dir.as_str(),
        _ => "",
    };
    let ext = item.name.rsplit('.').next().unwrap_or("").to_ascii_uppercase();
    let parent = item
        .rel
        .rsplit_once(['\\', '/'])
        .map(|(dir, _)| dir.to_string())
        .unwrap_or_default();
    let meta = format!("{ext} · {} · {}", format_size(item.size), format_date(item.date));
    let broken = ui.broken.read().contains(&item.id);

    rsx! {
        div {
            class: "card {position_class}",
            class: if props.returning.is_some() { "card--return" },
            class: if props.returning == Some(Direction::Left) { "card--return-left" },
            class: if props.returning == Some(Direction::Right) { "card--return-right" },
            class: if props.returning == Some(Direction::Up) { "card--return-up" },
            class: if props.settling { "card--settling" },
            "data-id": "{item.id}",
            "data-dir": "{leave_dir}",

            div { class: "card__frame",
                div { class: "card__title", title: "{item.name}", "{item.name}" }
                div { class: "card__art",
                    if let Some(url) = &props.url {
                        img { src: "{url}", alt: "{item.name}", draggable: "false" }
                    } else if broken {
                        div { class: "card__broken", "Не удалось прочитать файл" }
                    } else {
                        div { class: "card__placeholder" }
                    }
                }
                div { class: "card__type", "{meta}" }
                div { class: "card__text", "{parent}" }
            }

            div { class: "stamp stamp--keep", "{props.keep_label}" }
            div { class: "stamp stamp--delete", "{props.mark_label}" }
            div { class: "stamp stamp--favorite", "В избранное" }
            div { class: "stamp stamp--later", "Позже" }

            // Протектор: рукав, в который упаковывается избранная карта.
            div { class: "card__sleeve" }
        }
    }
}
