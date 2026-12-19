//! Выбор темы: выпадающий список «стиль → варианты» и компактное живое превью
//! текущей темы. Превью — обычные элементы интерфейса внутри контейнера с
//! `data-theme`: CSS темы сам оформляет их по своим правилам.

use dioxus::prelude::*;

use crate::logic;
use crate::state::Ui;

#[component]
pub fn ThemePicker() -> Element {
    let ui = use_context::<Ui>();
    let mut open = use_signal(|| false);

    let settings = ui.settings.read().clone();
    let current_key = ui.themes.resolve_key(&settings.theme);
    let registry = ui.themes;
    // Подпись на кнопке: «Стиль · Вариант» (или просто «Стиль», если вариант один).
    let label = registry
        .style_of(&current_key)
        .map(|style| match style.variants.iter().find(|v| v.key == current_key) {
            Some(variant) if style.variants.len() > 1 => format!("{} · {}", style.name, variant.name),
            _ => style.name.clone(),
        })
        .unwrap_or_else(|| "—".into());

    rsx! {
        div { class: "theme-picker",
            div {
                class: "select",
                "data-open": if open() { "true" } else { "false" },
                button {
                    r#type: "button",
                    class: "select__trigger",
                    "aria-haspopup": "listbox",
                    "aria-expanded": if open() { "true" } else { "false" },
                    onclick: move |_| open.set(!open()),
                    span { class: "select__value", "{label}" }
                    span { class: "select__chevron" }
                }
                if open() {
                    // Клик мимо списка закрывает его.
                    div { class: "select__backdrop", onclick: move |_| open.set(false) }
                    div { class: "select__menu", role: "listbox", "aria-label": "Тема",
                        for style in registry.styles() {
                            div { key: "{style.id}", class: "select__group",
                                div { class: "select__group-head",
                                    span { class: "select__group-name", "{style.name}" }
                                    if !style.builtin { span { class: "badge", "своя" } }
                                }
                                if !style.description.is_empty() {
                                    div { class: "select__group-desc", "{style.description}" }
                                }
                                for variant in style.variants.clone() {
                                    button {
                                        key: "{variant.key}",
                                        r#type: "button",
                                        class: if current_key == variant.key { "select__option is-active" } else { "select__option" },
                                        role: "option",
                                        "aria-selected": if current_key == variant.key { "true" } else { "false" },
                                        "data-theme-key": "{variant.key}",
                                        onclick: move |_| {
                                            let key = variant.key.clone();
                                            logic::update_settings(ui.state, |s| s.switch_theme(key.clone()));
                                            open.set(false);
                                        },
                                        span { class: "select__option-name", "{variant.name}" }
                                        if current_key == variant.key {
                                            span { class: "icon icon--keep select__check" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Компактное превью текущей темы.
            div { class: "theme-preview", "data-theme": "{current_key}",
                div { class: "theme-preview__card",
                    div { class: "theme-preview__art" }
                    div { class: "theme-preview__row",
                        span { class: "icon icon--favorite" }
                        span { class: "icon icon--keep" }
                    }
                }
                div { class: "theme-preview__ui",
                    span { class: "btn btn--primary theme-preview__btn", "Открыть" }
                    div { class: "theme-preview__row",
                        span { class: "btn btn--icon theme-preview__btn theme-preview__icon",
                            span { class: "icon icon--delete" }
                        }
                        span { class: "btn btn--icon theme-preview__btn theme-preview__icon",
                            span { class: "icon icon--favorite" }
                        }
                    }
                    div { class: "progress__bar theme-preview__bar",
                        div { class: "progress__keep", style: "width: 46%" }
                        div { class: "progress__delete", style: "width: 16%" }
                    }
                }
            }
        }
    }
}
