//! Экран итогов: что решено, применение черновика и отчёт об операции.

use dioxus::prelude::*;

use crate::logic;
use crate::state::{ApplyState, Ui};
use swapable_core::{Action, WorkMode, apply::best_dir_for, apply::ApplyReport, format_size};

#[component]
pub fn SummaryScreen() -> Element {
    let ui = use_context::<Ui>();

    let Some(session) = ui.session.read().clone() else {
        return rsx! {};
    };
    let folder = ui.folder.read().clone();
    let mode = ui.settings.read().mode;
    let select = mode == WorkMode::Select;
    let favorites = session.count(Action::Favorite);
    let kept = session.count(Action::Keep) + favorites;
    // В «Отборе» слева — «пропустить»; старые пометки `Delete` из черновика
    // прежних версий тоже считаются пропуском и не приводят к удалению.
    let muted = if select {
        let mut items = session.items_with(Action::Skip);
        items.extend(session.items_with(Action::Delete));
        items
    } else {
        session.items_with(Action::Delete)
    };
    let muted_bytes: u64 = muted.iter().map(|item| item.size).sum();
    let kept_bytes: u64 = session.size_of(Action::Keep) + session.size_of(Action::Favorite);
    let best_dir = folder.as_ref().map(|f| best_dir_for(&f.root));
    let history = session.history_len();
    let apply = ui.apply.read().clone();
    let busy = matches!(apply, ApplyState::Running { .. });

    // (заголовок кнопки применения, есть ли что применять)
    let (apply_label, has_work) = if select {
        if kept == 0 {
            ("Завершить".to_string(), false)
        } else {
            (format!("Скопировать {kept} в «Лучшее»"), true)
        }
    } else if muted.is_empty() {
        ("Завершить".to_string(), false)
    } else {
        (format!("Удалить {} в корзину", muted.len()), true)
    };
    let subtitle = if select {
        "В «Лучшее» попадут только выбранные кадры. Оригиналы останутся нетронутыми."
    } else {
        "Файлы пока на месте: изменения применятся только после нажатия кнопки."
    };

    rsx! {
        div { class: "summary",
            div { class: "summary__card",
                h2 { class: "summary__title", "Колода разобрана" }
                p { class: "summary__sub", "{subtitle}" }

                div { class: "summary__stats",
                    Stat { tone: "stat--keep", value: "{kept}", label: mode.keep_counter() }
                    if favorites > 0 {
                        Stat { tone: "stat--favorite", value: "{favorites}", label: "в избранном" }
                    }
                    if select {
                        Stat { tone: "", value: "{muted.len()}", label: "пропущено" }
                        Stat { tone: "", value: "{format_size(kept_bytes)}", label: "будет скопировано" }
                    } else {
                        Stat { tone: "stat--delete", value: "{muted.len()}", label: "помечено" }
                        Stat { tone: "", value: "{format_size(muted_bytes)}", label: "освободится" }
                    }
                }

                if let (true, Some(dir)) = (select && kept > 0, &best_dir) {
                    div { class: "summary__target",
                        div { class: "summary__target-title", "Куда попадут копии ({format_size(kept_bytes)})" }
                        div { class: "summary__target-path", "{dir.display()}" }
                        div { class: "field__help", "Структура подпапок сохранится. Оригиналы останутся на месте без изменений." }
                    }
                }

                div { class: "summary__actions",
                    button {
                        class: "btn btn--primary btn--big",
                        disabled: busy,
                        onclick: move |_| {
                            if has_work {
                                logic::start_apply(ui.state, ui.apply_events.tx().clone());
                            } else {
                                logic::finish_without_delete(ui.state);
                            }
                        },
                        "{apply_label}"
                    }
                    button {
                        class: "btn",
                        disabled: history == 0 || busy,
                        onclick: move |_| logic::undo(ui.state),
                        "↶ Отменить последнее решение"
                    }
                    button {
                        class: "btn btn--ghost",
                        disabled: busy,
                        onclick: move |_| logic::clear_draft(ui.state),
                        "Сбросить черновик и посмотреть заново"
                    }
                }
            }
        }

        match &apply {
            ApplyState::Running { done, total } => rsx! {
                div { class: "modal",
                    div { class: "modal__card",
                        h3 { class: "modal__title", "Применение…" }
                        div { class: "progress", style: "width: 100%",
                            div { class: "progress__bar",
                                div { class: "progress__delete", style: "width: {share(*done, *total)}%" }
                            }
                        }
                        p { class: "field__help", "Обработано: {done} из {total}" }
                    }
                }
            },
            ApplyState::Done(report) => rsx! { ReportModal { report: report.clone() } },
            ApplyState::Failed(message) => rsx! {
                div { class: "modal",
                    div { class: "modal__card",
                        h3 { class: "modal__title", "Не удалось применить черновик" }
                        div { class: "picker__error", "{message}" }
                        div { class: "modal__actions",
                            button { class: "btn btn--primary", onclick: move |_| logic::close_folder(ui.state), "Закрыть" }
                        }
                    }
                }
            },
            ApplyState::Idle => rsx! {},
        }
    }
}

fn share(done: usize, total: usize) -> String {
    if total == 0 {
        return "0".into();
    }
    format!("{:.1}", done as f64 / total as f64 * 100.0)
}

#[derive(Clone, PartialEq, Props)]
struct StatProps {
    tone: &'static str,
    value: String,
    label: &'static str,
}

#[component]
fn Stat(props: StatProps) -> Element {
    rsx! {
        div { class: "stat {props.tone}",
            div { class: "stat__value", "{props.value}" }
            div { class: "stat__label", "{props.label}" }
        }
    }
}

#[derive(Clone, PartialEq, Props)]
struct ReportProps {
    report: ApplyReport,
}

#[component]
fn ReportModal(props: ReportProps) -> Element {
    let ui = use_context::<Ui>();
    let report = props.report;

    rsx! {
        div { class: "modal",
            div { class: "modal__card",
                h3 { class: "modal__title", "Готово" }
                if !report.copied.is_empty() {
                    p { class: "report__ok", "Скопировано в «Лучшее»: {report.copied.len()} ({format_size(report.copied_bytes)})." }
                    if let Some(dir) = &report.best_dir {
                        div { class: "summary__target",
                            div { class: "summary__target-title", "Папка «Лучшее»" }
                            div { class: "summary__target-path", "{dir.display()}" }
                        }
                    }
                    if report.deleted.is_empty() {
                        p { class: "field__help", "Оригиналы остались в исходной папке без изменений." }
                    }
                }
                if !report.deleted.is_empty() {
                    p { class: "report__ok", "Удалено в корзину: {report.deleted.len()} ({format_size(report.deleted_bytes)}). Файлы можно вернуть из корзины Windows." }
                }
                if !report.failed.is_empty() {
                    p { class: "report__fail", "Не удалось обработать: {report.failed.len()}" }
                    ul { class: "report",
                        for (path, error) in &report.failed {
                            li { key: "{path}", "{path} — {error}" }
                        }
                    }
                }
                if let Some(log) = &report.log_path {
                    p { class: "field__help", "Журнал операций: {log.display()}" }
                }
                div { class: "modal__actions",
                    button {
                        class: "btn btn--primary",
                        onclick: move |_| logic::close_folder(ui.state),
                        "Закрыть"
                    }
                }
            }
        }
    }
}
