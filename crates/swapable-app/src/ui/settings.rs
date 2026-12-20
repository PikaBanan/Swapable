//! Настройки: тема и акцент, чувствительность свайпа, вид карты, превью, журнал, анимации.

use dioxus::prelude::*;

use crate::logic;
use crate::state::{ClearThumbsState, Ui};
use crate::ui::ThemePicker;
use swapable_core::{ACCENT_ROLES, CardMode, ThumbLocation, accent_color, format_size, paths};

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
    let mut confirm_clear = use_signal(|| false);
    let mut log_status = use_signal(String::new);
    let mut copying_log = use_signal(|| false);
    let log_path = swapable_core::logging::log_path().display().to_string();
    let clear_state = ui.clear_thumbs.read().clone();
    let clearing = matches!(clear_state, ClearThumbsState::Running);
    let thumbs_where = match settings.thumb_location {
        ThumbLocation::AppData => paths::thumbs_dir().display().to_string(),
        ThumbLocation::Folder => {
            let open = ui.folder.read().clone();
            match open {
                Some(folder) => folder.root.join(paths::THUMB_DIR).display().to_string(),
                None => std::path::Path::new("<папка с фото>")
                    .join(paths::THUMB_DIR)
                    .display()
                    .to_string(),
            }
        }
    };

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
                    div { class: "field__label", "Превьюшки" }
                    div { class: "seg", "data-seg": "thumb-location",
                        button {
                            class: if settings.thumb_location == ThumbLocation::AppData { "is-active" } else { "" },
                            "aria-pressed": if settings.thumb_location == ThumbLocation::AppData { "true" } else { "false" },
                            onclick: move |_| logic::update_settings(ui.state, |s| s.thumb_location = ThumbLocation::AppData),
                            "В данных программы"
                        }
                        button {
                            class: if settings.thumb_location == ThumbLocation::Folder { "is-active" } else { "" },
                            "aria-pressed": if settings.thumb_location == ThumbLocation::Folder { "true" } else { "false" },
                            onclick: move |_| logic::update_settings(ui.state, |s| s.thumb_location = ThumbLocation::Folder),
                            "В папках с фото"
                        }
                    }
                    div { class: "field__help",
                        "Сейчас: {thumbs_where}. Оригиналы не изменяются; после смены места старые превьюхи можно убрать кнопкой ниже."
                    }
                    if *confirm_clear.read() {
                        div { class: "thumbs-confirm",
                            div { class: "field__help",
                                "Превьюхи пересоздадутся при следующем просмотре. Оригиналы не пострадают"
                            }
                            div { class: "modal__actions",
                                button {
                                    class: "btn",
                                    onclick: move |_| confirm_clear.set(false),
                                    "Отмена"
                                }
                                button {
                                    class: "btn btn--primary",
                                    onclick: move |_| {
                                        confirm_clear.set(false);
                                        logic::clear_previews(ui.state, ui.clear_events.tx().clone());
                                    },
                                    "Удалить"
                                }
                            }
                        }
                    } else {
                        button {
                            class: "btn",
                            disabled: clearing,
                            onclick: move |_| confirm_clear.set(true),
                            if clearing { "Удаление…" } else { "Удалить все превьюшки" }
                        }
                    }
                    match clear_state {
                        ClearThumbsState::Idle | ClearThumbsState::Running => rsx! {},
                        ClearThumbsState::Done(report) => {
                            let folders = if report.folders > 0 {
                                format!(" в {} {}", report.folders, folder_word(report.folders))
                            } else {
                                String::new()
                            };
                            let skipped = if report.skipped > 0 {
                                format!(" Пропущено недоступных папок: {}.", report.skipped)
                            } else {
                                String::new()
                            };
                            let text = format!(
                                "Удалено {} {} ({}){folders}.{skipped}",
                                report.files,
                                file_word(report.files),
                                format_size(report.bytes)
                            );
                            rsx! {
                                div { class: "field__help", "{text}" }
                            }
                        }
                        ClearThumbsState::Failed(message) => rsx! {
                            div { class: "field__help", "Не удалось удалить превью: {message}" }
                        },
                    }
                }

                div { class: "field",
                    div { class: "field__label", "Журнал" }
                    div { class: "field__help",
                        "Подробный журнал работы приложения (до 2 МБ): {log_path}"
                    }
                    button {
                        class: "btn",
                        disabled: *copying_log.read(),
                        onclick: move |_| {
                            match swapable_core::logging::read_log() {
                                Ok(text) => {
                                    copying_log.set(true);
                                    log_status.set(String::new());
                                    spawn(async move {
                                        let result = logic::copy_text(&text).await;
                                        copying_log.set(false);
                                        match result {
                                            Ok(()) => log_status.set("Журнал скопирован".into()),
                                            Err(e) => {
                                                log::warn!("не удалось скопировать журнал: {e}");
                                                log_status.set(format!("Не удалось скопировать журнал: {e}"));
                                            }
                                        }
                                    });
                                }
                                Err(e) => {
                                    log::warn!("не удалось прочитать журнал: {e}");
                                    log_status.set(format!("Не удалось прочитать журнал: {e}"));
                                }
                            }
                        },
                        if *copying_log.read() { "Копирование…" } else { "Скопировать журнал" }
                    }
                    if !log_status.read().is_empty() {
                        div { class: "field__help", "{log_status}" }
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

fn plural(n: u64, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    let n100 = n % 100;
    let n10 = n % 10;
    if (11..=14).contains(&n100) {
        many
    } else if n10 == 1 {
        one
    } else if (2..=4).contains(&n10) {
        few
    } else {
        many
    }
}

fn file_word(n: u64) -> &'static str {
    plural(n, "файл", "файла", "файлов")
}

fn folder_word(n: usize) -> &'static str {
    plural(n as u64, "папке", "папках", "папках")
}
