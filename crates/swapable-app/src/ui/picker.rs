//! Стартовый экран: выбор папки и список недавних.

use dioxus::prelude::*;

use crate::logic;
use crate::state::Ui;
use crate::ui::ModeSwitch;
use swapable_core::{FolderRow, WorkMode, format_datetime};

#[component]
pub fn PickerScreen() -> Element {
    let ui = use_context::<Ui>();
    let scan = ui.scan.read().clone();
    let recent = ui.recent.read().clone();
    let mode = ui.settings.read().mode;

    rsx! {
        div { class: "picker",
            div { class: "picker__card",
                div { class: "picker__logo", "Swapable" }
                if mode == WorkMode::Select {
                    p { class: "picker__tag", "Отбор: вправо — копия в папку «Лучшее», влево — пропустить. Оригиналы остаются нетронутыми; копирование — по кнопке в конце." }
                } else {
                    p { class: "picker__tag", "Расхламление: вправо — оставить, влево — удалить. Файлы попадут в корзину только после «Применить»." }
                }
                div { class: "picker__mode",
                    ModeSwitch {}
                }

                if let Some(error) = &scan.error {
                    div { class: "picker__error", "{error}" }
                }

                if scan.running {
                    div { class: "picker__scanning",
                        div { class: "spinner" }
                        "Сканирование… найдено файлов: "
                        b { "{scan.found}" }
                    }
                } else {
                    button {
                        class: "btn btn--primary btn--big",
                        onclick: move |_| logic::pick_folder(ui),
                        "Выбрать папку"
                    }
                }

                if !recent.is_empty() {
                    div { class: "picker__recents",
                        div { class: "picker__recent-title", "Недавние папки" }
                        for folder in recent {
                            RecentFolder { key: "{folder.id}", folder }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, PartialEq, Props)]
struct RecentFolderProps {
    folder: FolderRow,
}

#[component]
fn RecentFolder(props: RecentFolderProps) -> Element {
    let ui = use_context::<Ui>();
    let path = props.folder.path.clone();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let shown = path.display().to_string();
    let date = format_datetime(props.folder.last_opened);
    let scan_tx = ui.scan_events.tx().clone();

    rsx! {
        button {
            class: "recent",
            onclick: move |_| logic::open_folder(ui.state, path.clone(), scan_tx.clone()),
            div { class: "recent__body",
                div { class: "recent__name", "{name}" }
                div { class: "recent__path", "{shown}" }
            }
            span { class: "recent__date", "{date}" }
        }
    }
}
