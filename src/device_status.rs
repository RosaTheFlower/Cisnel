// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn status_label(value: &str) -> &'static str {
    match value {
        "ready" => "Pronta",
        "moving" => "Em movimento",
        "unloaded" => "Sem material carregado",
        _ => "Estado desconhecido",
    }
}

pub(super) fn panel(ui: &mut egui::Ui, fleet: &mut Fleet) {
    let key = format!("{}:{}", fleet.setup.machine_key(), fleet.setup.model);
    if fleet.status_key != key {
        // Keep the old worker until it exits, even if the user switches back.
        fleet.status_key.clear();
        fleet.status_text.clear();
    }
    if fleet
        .status_task
        .as_ref()
        .is_some_and(|task| task.is_finished())
    {
        let result = fleet.status_task.take().unwrap().join();
        if fleet.status_key == key {
            fleet.status_text = match result {
                Ok(Ok(value)) => status_label(&value).into(),
                Ok(Err(err)) => format!("Falha na consulta USB: {err:#}"),
                Err(_) => "A consulta USB foi interrompida".into(),
            };
        }
    }
    if fleet.status_task.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(150));
    }
    if fleet.setup.link != "USB" {
        return;
    }
    let available = !fleet.busy()
        && fleet.scan.is_none()
        && fleet.status_task.is_none()
        && !fleet.setup.address.trim().is_empty();
    if ui
        .add_enabled(available, egui::Button::new("Consultar estado USB"))
        .on_disabled_hover_text(
            "Selecione a máquina USB e aguarde o fim das operações em andamento.",
        )
        .clicked()
    {
        let request = serde_json::json!({
            "status": "USB",
            "address": fleet.setup.address,
            "model": format!("Silhouette_{}", fleet.setup.model),
        });
        fleet.status_key = key;
        fleet.status_text = "Consultando…".into();
        fleet.status_task = Some(std::thread::spawn(move || {
            Ok(serde_json::from_value::<String>(driver(&request)?)?)
        }));
        ui.ctx().request_repaint();
    }
    if !fleet.status_text.is_empty() {
        note(ui, &fleet.status_text);
    }
}

#[test]
fn translates_usb_status_without_hardware() {
    assert_eq!(status_label("ready"), "Pronta");
    assert_eq!(status_label("moving"), "Em movimento");
    assert_eq!(status_label("unloaded"), "Sem material carregado");
    assert_eq!(status_label("unknown"), "Estado desconhecido");
    assert_eq!(status_label("unexpected"), status_label("unknown"));
}
