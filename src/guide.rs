// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[derive(Default)]
struct MachineGuide {
    bluetooth: bool,
    scan: Option<JoinHandle<Result<DeviceList>>>,
    devices: DeviceList,
    selected: String,
    diagnostic: String,
    started: bool,
}

impl App {
    pub(crate) fn machine_guide(&mut self, ui: &mut egui::Ui) {
        if self.on_cricut() {
            self.cricut_steps(ui);
            return;
        }
        use crate::shell::edit_sections::{bar, choice};
        let c = crate::theme::t(ui);
        let fleet = &mut self.fleet;
        let id = ui.id().with("machine_guide");
        let state = ui.data_mut(|data| {
            data.get_temp_mut_or_default::<std::sync::Arc<std::sync::Mutex<MachineGuide>>>(id)
                .clone()
        });
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        let guide = &mut *guard;
        let allowed = !cfg!(test) && std::env::var_os("CISNEL_PREVIEW").is_none();
        let transport = if guide.bluetooth { "Bluetooth" } else { "USB" };
        if guide.scan.as_ref().is_some_and(|task| task.is_finished()) {
            let task = guide.scan.take().unwrap();
            match task
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Busca interrompida")))
            {
                Ok(devices) => {
                    guide.devices = devices;
                    if guide.devices.is_empty() {
                        guide.diagnostic = if guide.bluetooth {
                            "Nenhuma máquina encontrada por Bluetooth. Ligue a máquina, chegue mais perto e procure de novo.".into()
                        } else {
                            "Nenhuma máquina encontrada no USB. Ligue a máquina, confira o cabo e procure de novo.".into()
                        };
                    }
                }
                Err(error) => {
                    guide.diagnostic = format!(
                        "A busca por {transport} não deu certo. {}",
                        crate::plain::explain(&error)
                    )
                }
            }
        }
        let idle = fleet.scan.is_none() && !fleet.busy();
        ui.label(egui::RichText::new("Escolha a máquina").font(crate::theme::titulo(17.)));
        let mut bluetooth = guide.bluetooth;
        ui.add_enabled_ui(guide.scan.is_none(), |ui| {
            choice(ui, &mut bluetooth, &[(false, "USB"), (true, "Bluetooth")]);
        });
        if bluetooth != guide.bluetooth {
            *guide = MachineGuide {
                bluetooth,
                ..Default::default()
            };
        }
        note(
            ui,
            if guide.bluetooth {
                "Ligue o Bluetooth do computador e deixe a máquina ligada por perto."
            } else {
                "Ligue a máquina e confira o cabo USB. Se ela não aparecer, procure de novo."
            },
        );
        // Os dois botões ficam no pé; a lista ocupa o que sobra.
        let height = (ui.available_height() - 92.).max(44.);
        egui::Frame::new()
            .fill(c.elevado)
            .stroke(egui::Stroke::new(1_f32, c.borda))
            .corner_radius(crate::theme::RAIO)
            .inner_margin(8)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("maquinas")
                    .auto_shrink([false, false])
                    .max_height(height - 18.)
                    .min_scrolled_height(height - 18.)
                    .show(ui, |ui| {
                        if guide.scan.is_some() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(format!("Procurando por {transport}…"));
                            });
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(150));
                            return;
                        }
                        if !guide.diagnostic.is_empty() {
                            ui.label(&guide.diagnostic);
                        }
                        for (address, name) in &guide.devices {
                            let on = guide.selected == *address;
                            let model = model_name(name.trim_start_matches("Silhouette_"));
                            let text = format!("{model} • {address}");
                            let size = egui::vec2(ui.available_width(), 34.);
                            if ui
                                .add_sized(size, crate::ui::option(ui, text, on))
                                .clicked()
                            {
                                guide.selected.clone_from(address);
                            }
                        }
                    });
            });
        let link = if guide.bluetooth { "BLE" } else { "USB" };
        let can_scan = allowed && idle && guide.scan.is_none();
        let rescan = bar(ui, "Procurar de novo", can_scan).clicked();
        if can_scan && (!guide.started || rescan) {
            guide.started = true;
            guide.selected.clear();
            guide.devices.clear();
            guide.diagnostic.clear();
            guide.scan = Some(std::thread::spawn(move || {
                Ok(serde_json::from_value(driver(
                    &serde_json::json!({"scan":link}),
                )?)?)
            }));
            ui.ctx().request_repaint();
        }

        let selected = guide
            .devices
            .iter()
            .find(|(address, _)| !address.is_empty() && *address == guide.selected);
        let ready = idle && guide.scan.is_none() && selected.is_some();
        let connect = ui
            .add_enabled_ui(ready, |ui| crate::ui::primary(ui, "Conectar"))
            .inner;
        if connect && let Some((address, name)) = selected {
            fleet.setup.link = link.into();
            fleet.setup.address.clone_from(address);
            fleet.setup.model = name.trim_start_matches("Silhouette_").into();
            self.settings.last_machine = Some(fleet.setup.model.clone());
            self.settings.fixed_machine = false;
            fleet.devices.clone_from(&guide.devices);
            fleet.diagnostic.clear();
            self.desktop.send_standard = true;
            *guide = MachineGuide::default();
        }
    }
}
