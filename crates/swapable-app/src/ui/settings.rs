//! Настройки: тема и акцент, чувствительность свайпа, вид карты, анимации.

use dioxus::prelude::*;

use crate::logic;
use crate::state::Ui;
use crate::ui::ThemePicker;
use swapable_core::{ACCENT_ROLES, CardMode, accent_color};

#[component]
pub fn SettingsModal() -> Element {
    let mut ui = use_context::<Ui>();
    let settings = ui.settings.read().clone();
    let accent = settings.resolved_accent();

    // Ползунок «Чувствительность»: вправо — чувствительнее. На шкале 12…60:
    // значение = (0.72 − порог) × 100, где порог — доля от базы 430 px.
    let sens = ((0.72 - settings.swipe_threshold) * 100.0).round().clamp(12.0, 60.0);
    let sens_value = format!("{sens:.0}");
    let threshold_px = (settings.swipe_threshold * 430.0).round() as i32;

    rsx! {
        div {
            class: "modal",
            onclick: move |_| ui.settings_open.set(false),
            div {
                class: "modal__card",
                onclick: move |event| event.stop_propagation(),

                div { class: "modal__head",
                    h3 { class: "modal__title", "Настройки" }
                    button {
                        class: "btn modal__close",
                        title: "Закрыть (Esc)",
                        "aria-label": "Закрыть",
                        onclick: move |_| ui.settings_open.set(false),
                        span { class: "icon icon--close" }
                    }
                }

                div { class: "field",
                    div { class: "field__label", "Тема" }
                    ThemePicker {}
                    div { class: "field__help", "Своя тема — папка с theme.toml, theme.css и ассетами в «%LOCALAPPDATA%\\Swapable\\themes». Формат описан в THEMES.md." }
                    button {
                        class: "btn btn--ghost themes__open",
                        onclick: move |_| logic::open_themes_dir(),
                        "Открыть папку тем"
                    }
                }

                div { class: "field",
                    div { class: "field__label", "Акцентный цвет" }
                    div { class: "swatches",
                        for (role, name) in ACCENT_ROLES {
                            button {
                                key: "{role}",
                                class: if settings.accent_role.as_deref() == Some(role) { "swatch is-active" } else { "swatch" },
                                style: "background: {accent_color(role, &settings.theme)}",
                                title: "{name}",
                                "aria-label": "{name}",
                                onclick: move |_| logic::update_settings(ui.state, |s| {
                                    s.accent_role = Some(role.to_string());
                                    s.accent = accent_color(role, &s.theme).to_string();
                                }),
                            }
                        }
                        input {
                            type: "color",
                            value: "{accent}",
                            title: "Свой цвет",
                            oninput: move |event| {
                                let value = event.data().value();
                                if value.len() == 7 {
                                    logic::update_settings(ui.state, |s| {
                                        s.accent_role = None;
                                        s.accent = value.clone();
                                    });
                                }
                            },
                        }
                    }
                }

                div { class: "field",
                    div { class: "field__label", "Чувствительность" }
                    input {
                        type: "range",
                        min: "12",
                        max: "60",
                        step: "2",
                        value: "{sens_value}",
                        oninput: move |event| {
                            if let Ok(value) = event.data().value().parse::<f32>() {
                                let threshold = ((72.0 - value) / 100.0).clamp(0.12, 0.6);
                                logic::update_settings(ui.state, |s| s.swipe_threshold = threshold);
                            }
                        },
                    }
                    div { class: "field__scale",
                        span { "Строже" }
                        span { class: "field__scale-value", "≈ {threshold_px} px" }
                        span { "Чувствительнее" }
                    }
                    div { class: "field__help", "Свайп срабатывает, когда карту сдвинули примерно на {threshold_px} px (одинаково в обоих видах карты) или резко бросили её." }
                }

                div { class: "field",
                    div { class: "field__label", "Вид карты" }
                    div { class: "seg", "data-seg": "card-mode",
                        button {
                            class: if settings.card_mode == CardMode::Framed { "is-active" } else { "" },
                            "aria-pressed": if settings.card_mode == CardMode::Framed { "true" } else { "false" },
                            onclick: move |_| logic::update_settings(ui.state, |s| s.card_mode = CardMode::Framed),
                            "С рамкой"
                        }
                        button {
                            class: if settings.card_mode == CardMode::Photo { "is-active" } else { "" },
                            "aria-pressed": if settings.card_mode == CardMode::Photo { "true" } else { "false" },
                            onclick: move |_| logic::update_settings(ui.state, |s| s.card_mode = CardMode::Photo),
                            "Только фото"
                        }
                    }
                }

                div { class: "field",
                    div { class: "field__label", "Анимации" }
                    div { class: "seg", "data-seg": "motion",
                        button {
                            class: if !settings.reduce_motion { "is-active" } else { "" },
                            "aria-pressed": if !settings.reduce_motion { "true" } else { "false" },
                            onclick: move |_| logic::update_settings(ui.state, |s| s.reduce_motion = false),
                            "Полные"
                        }
                        button {
                            class: if settings.reduce_motion { "is-active" } else { "" },
                            "aria-pressed": if settings.reduce_motion { "true" } else { "false" },
                            onclick: move |_| logic::update_settings(ui.state, |s| s.reduce_motion = true),
                            "Сокращённые"
                        }
                    }
                }
            }
        }
    }
}
