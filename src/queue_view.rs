// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Destination {
    jobs: Vec<String>,
    errors: Vec<String>,
    paths: usize,
    mm: f64,
    seconds: f64,
}

impl Destination {
    fn duplicate(&self, key: &str) -> bool {
        self.jobs.len() > 1 && !matches!(key, "Simulador" | "Sem destino")
    }
}

fn destination(setup: &Setup) -> String {
    let address = setup.address.trim().to_ascii_uppercase();
    match setup.link.as_str() {
        "Sim" => "Simulador".into(),
        "USB" if !address.is_empty() => format!("USB {address}"),
        "BLE" | "RFCOMM" if !address.is_empty() => {
            format!("Bluetooth {}", address.replace(['-', ':'], ""))
        }
        _ => "Sem destino".into(),
    }
}

fn summarize(batches: &[Batch]) -> BTreeMap<String, Destination> {
    let mut groups = BTreeMap::<String, Destination>::new();
    for (i, batch) in batches.iter().enumerate() {
        let entry = groups.entry(destination(&batch.setup)).or_default();
        entry.jobs.push(format!(
            "{} · {} ({})",
            i + 1,
            batch.name,
            batch.setup.model
        ));
        match job(&batch.doc, &batch.setup, true) {
            Ok(payload) => {
                for op in payload.stages {
                    let (work, _) = op.distances_mm();
                    entry.paths += op.paths.len();
                    entry.mm += work;
                    entry.seconds += work / (10. * op.stage.speed.max(crate::speed::MIN));
                }
            }
            Err(err) => entry.errors.push(format!(
                "Trabalho {} · {}",
                i + 1,
                crate::plain::explain(&err)
            )),
        }
    }
    groups
}

pub(super) fn overview(ui: &mut egui::Ui, fleet: &Fleet) {
    ui.collapsing(format!("Resumo da fila ({})", fleet.batches.len()), |ui| {
        if fleet.batches.is_empty() {
            note(ui, "Fila vazia");
            return;
        }
        for (key, group) in summarize(&fleet.batches) {
            ui.separator();
            ui.strong(format!(
                "{key} • {}",
                crate::ui::count(group.jobs.len(), "trabalho", "trabalhos")
            ));
            if group.duplicate(&key) {
                ui.colored_label(ui.visuals().warn_fg_color, "Há várias folhas para esta máquina. Use Enviar por máquina.");
            } else if key == "Sem destino" {
                ui.colored_label(ui.visuals().warn_fg_color, "Escolha uma máquina antes de enviar.");
            } else if key == "Simulador" {
                note(ui, "Somente simulação");
            }
            for label in &group.jobs {
                ui.label(label);
            }
            for error in &group.errors {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            note(ui, &format!("{} · {:.2} m · ≈ {:.1} s", crate::ui::count(group.paths, "linha", "linhas"), group.mm / 1000., group.seconds));
        }
        note(ui, "Distância e tempo de corte incluem as passadas dos trabalhos válidos. A estimativa exclui pausas e deslocamentos sem corte.");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(link: &str, address: &str) -> Batch {
        let mut doc = Doc::default();
        doc.shapes.push(Shape::new(
            "Linha",
            vec![vec![[20., 20.], [40., 20.]]],
            TEAL,
        ));
        doc.speed = 2.;
        doc.passes = 2;
        Batch {
            name: "Teste".into(),
            doc,
            setup: Setup {
                link: link.into(),
                address: address.into(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn groups_physical_destinations_and_counts_passes() {
        let groups = summarize(&[
            sample("BLE", "AA:bb"),
            sample("RFCOMM", "aa-BB"),
            sample("USB", "AABB"),
        ]);
        assert_eq!(groups.len(), 2);
        let key = "Bluetooth AABB";
        let group = &groups[key];
        assert!(group.duplicate(key));
        assert!(group.errors.is_empty(), "{:?}", group.errors);
        assert_eq!(group.paths, 2);
        assert_eq!(group.mm, 80.);
        assert_eq!(group.seconds, 4.);
    }

    #[test]
    fn invalid_jobs_do_not_add_to_simulated_totals() {
        let mut bad = sample("Sim", "");
        bad.doc.shapes.clear();
        let groups = summarize(&[bad, sample("Sim", ""), sample("USB", "")]);
        let sim = &groups["Simulador"];
        assert!(!sim.duplicate("Simulador"));
        assert_eq!(sim.errors.len(), 1);
        assert_eq!(sim.jobs.len(), 2);
        assert_eq!(sim.paths, 1);
        assert!(groups.contains_key("Sem destino"));
    }
}
