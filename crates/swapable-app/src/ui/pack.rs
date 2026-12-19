//! Экран закрытой пачки: коробка с колодой фотокарт, которую нужно открыть.
//! Клик по коробке или «Пробел» запускают анимацию в WebView: крышка на шарнире
//! откидывается назад, бустер выезжает из проёма и выпускает мини-карты; когда
//! сцена доигрывает (animationend «клока»), приходит `packOpened` и Rust раздаёт карты.

use dioxus::prelude::*;

use crate::logic;
use crate::state::{PACK_SIZE, Ui};

#[component]
pub fn PackScreen() -> Element {
    let ui = use_context::<Ui>();
    let session = ui.session.read().clone();
    let folder = ui.folder.read().clone();

    let Some(session) = session else {
        return rsx! {};
    };
    let remaining = session.remaining();
    let total = session.total();
    let decided = total - remaining;
    let cards = remaining.min(PACK_SIZE);
    let packs_total = total.div_ceil(PACK_SIZE).max(1);
    let pack_no = (decided / PACK_SIZE + 1).min(packs_total);
    let word = plural_cards(cards);
    let folder_name = folder
        .as_ref()
        .and_then(|f| f.root.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    rsx! {
        div { class: "pack-screen",
            div {
                class: "pack-scene",
                title: "Открыть пачку",
                onclick: move |_| logic::open_pack(ui),

                div { class: "pack-scene__glow" }

                div { class: "pack-box",
                    // Дальний борт и тёмный проём коробки.
                    div { class: "pack-box__back" }
                    div { class: "pack-box__cavity" }

                    // Крышка на шарнире у задней кромки: откидывается назад и остаётся открытой.
                    div { class: "pack-box__lid" }

                    // Бустер: спрятан в коробке и выезжает из открытого проёма.
                    div { class: "pack-box__well",
                        div { class: "pack",
                            div { class: "pack__crimp" }
                            div { class: "pack__art",
                                div { class: "pack__brand", "SWAPABLE" }
                                span { class: "icon icon--star pack__star" }
                                div { class: "pack__kind", "Фотокарты" }
                                div { class: "pack__count", "{cards} {word}" }
                            }
                            div { class: "pack__crimp" }
                        }
                    }

                    // Мини-карты, вылетающие из бустера в момент раскрытия.
                    div { class: "pack__burst",
                        span { class: "pack__mini pack__mini--1" }
                        span { class: "pack__mini pack__mini--2" }
                        span { class: "pack__mini pack__mini--3" }
                    }

                    // Передняя стенка коробки: закрывает нижнюю часть бустера.
                    div { class: "pack-box__front",
                        span { class: "icon icon--star pack-box__emblem" }
                        div { class: "pack-box__label", "SWAPABLE" }
                        div { class: "pack-box__sub", "колода фотокарт" }
                    }
                }

                // Невидимый «клок» всей сцены открытия (анимация sw-pack-open).
                div { class: "pack-scene__clock" }
            }

            div { class: "pack-screen__info",
                div { class: "pack-screen__eyebrow", "Пачка {pack_no} из {packs_total}" }
                h2 { class: "pack-screen__title", "Новая пачка" }
                p { class: "pack-screen__sub", "{folder_name} · решено {decided} из {total}" }
                button {
                    class: "btn btn--primary btn--big",
                    onclick: move |_| logic::open_pack(ui),
                    "Открыть пачку"
                }
                div { class: "field__help", "или нажми " kbd { "Пробел" } }
            }
        }
    }
}

fn plural_cards(n: usize) -> &'static str {
    let (n100, n10) = (n % 100, n % 10);
    if (11..=14).contains(&n100) {
        "карт"
    } else if n10 == 1 {
        "карта"
    } else if (2..=4).contains(&n10) {
        "карты"
    } else {
        "карт"
    }
}
