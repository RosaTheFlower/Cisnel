// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

pub(super) fn editor(ui: &mut egui::Ui, setup: &mut Setup, doc: &Doc) {
    ui.collapsing("Ajustes de corte por suporte", |ui| {
        note(ui, "Ao ativar um suporte, os ajustes abaixo substituem os ajustes de corte de cada etapa que usa esse suporte. Desative para voltar aos valores da etapa.");
        let (force, speed) = (force_max(&setup.model), speed_max(&setup.model));
        for index in 0..2 {
            ui.push_id(index, |ui| {
                let mut enabled = setup.holder_profiles[index].is_some();
                if ui.check(&mut enabled, format!("Personalizar suporte {}", index + 1)).changed() {
                    setup.holder_profiles[index] = enabled.then(|| {
                        let mut profile = HolderProfile::from(&setup.current(doc));
                        if index != 0 {
                            profile.auto = false;
                        }
                        profile
                    });
                }
                let Some(profile) = &mut setup.holder_profiles[index] else {
                    return;
                };
                if index == 0 {
                    ui.check(&mut profile.auto, "Lâmina automática (AutoBlade)");
                }
                amount(ui, "Lâmina", &mut profile.blade, 0. ..=10., "", 0);
                amount(ui, "Força", &mut profile.pressure, 1. ..=f64::from(force), "", 0);
                amount(ui, "Velocidade", &mut profile.speed, crate::speed::MIN..=speed, "", 1);
                amount(ui, "Passadas", &mut profile.passes, 1. ..=10., "", 0);
                ui.check(&mut profile.corners, "Levantar nos cantos");
                if profile.corners {
                    crate::ui::num(ui, "Início (mm)", &mut profile.overcut[0], 0., 2.);
                    crate::ui::num(ui, "Fim (mm)", &mut profile.overcut[1], 0., 2.);
                }
            });
        }
    });
}
