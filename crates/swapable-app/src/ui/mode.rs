//! Переключатель режима: «Расхламление» или «Отбор».

use dioxus::prelude::*;

use crate::logic;
use crate::state::Ui;
use swapable_core::WorkMode;

#[component]
pub fn ModeSwitch() -> Element {
    let ui = use_context::<Ui>();
    let mode = ui.settings.read().mode;

    rsx! {
        div {
            class: "seg seg--mode",
            "data-seg": "mode",
            title: "Расхламление: → оставить, ← удалить в корзину. Отбор: → копия в «Лучшее», ← пропустить; оригиналы остаются нетронутыми.",
            button {
                class: if mode == WorkMode::Curate { "is-active" } else { "" },
                "aria-pressed": if mode == WorkMode::Curate { "true" } else { "false" },
                onclick: move |_| logic::update_settings(ui.state, |s| s.mode = WorkMode::Curate),
                "{WorkMode::Curate.label()}"
            }
            button {
                class: if mode == WorkMode::Select { "is-active" } else { "" },
                "aria-pressed": if mode == WorkMode::Select { "true" } else { "false" },
                onclick: move |_| logic::update_settings(ui.state, |s| s.mode = WorkMode::Select),
                "{WorkMode::Select.label()}"
            }
        }
    }
}
