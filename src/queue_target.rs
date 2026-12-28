// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn assign(batch: &mut Batch, target: &Setup) -> Result<()> {
    ensure!(
        matches!(target.link.as_str(), "USB" | "BLE" | "RFCOMM")
            && !target.address.trim().is_empty(),
        "Conecte uma máquina antes de atribuir o trabalho a ela."
    );
    let mut next = batch.setup.clone();
    next.model.clone_from(&target.model);
    next.link.clone_from(&target.link);
    next.address = target.address.trim().to_owned();
    let [w, h] = crate::canvas::mat_size(&next.mat, batch.doc.size);
    let max_width = match next.model.as_str() {
        "Cameo4_Pro" | "Cameo_Pro_MK-II" => 609.6,
        model if model.ends_with("_Plus") => 381.,
        "Portrait4" => 215.9,
        model if model.starts_with("Portrait") => 203.2,
        _ => 304.8,
    };
    ensure!(
        w <= max_width,
        "A base ou a folha deste trabalho é mais larga que a máquina."
    );
    ensure!(
        batch.doc.size[0] <= w && batch.doc.size[1] <= h,
        "A folha deste trabalho é maior que a base."
    );
    job(&batch.doc, &next, true)?;
    batch.setup = next;
    Ok(())
}

pub(super) fn retarget(ui: &mut egui::Ui, batch: &mut Batch, setup: &Setup) {
    let id = ui.make_persistent_id((
        "queue_target",
        &batch.name,
        batch.setup.machine_key(),
        &batch.setup.model,
        &setup.model,
        setup.machine_key(),
    ));
    let mut pending = ui.data(|d| d.get_temp::<String>(id));
    if pending.is_none() {
        let enabled = setup.link != "Sim"
            && !setup.address.trim().is_empty()
            && (setup.machine_key() != batch.setup.machine_key()
                || setup.model != batch.setup.model);
        if crate::shell::edit_sections::act_on(ui, enabled, "Atribuir máquina atual").clicked() {
            pending = Some(String::new());
        }
    }
    if let Some(error) = pending.as_ref() {
        ui.label(format!(
            "Atribuir “{}” a {} • {} • {}?",
            batch.name,
            setup.model,
            setup.link,
            setup.address.trim()
        ));
        note(
            ui,
            "A arte e a base serão mantidas. Nenhum comando será enviado.",
        );
        if !error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        ui.horizontal(|ui| {
            if crate::shell::edit_sections::act(ui, "Confirmar").clicked() {
                pending = assign(batch, setup).err().map(|e| e.to_string());
            }
            if crate::shell::edit_sections::act(ui, "Cancelar").clicked() {
                pending = None;
            }
        });
        ui.data_mut(|d| {
            if let Some(value) = pending {
                d.insert_temp(id, value)
            } else {
                d.remove::<String>(id)
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Batch, Setup) {
        let mut doc = Doc::default();
        doc.shapes
            .push(Shape::new("Linha", vec![vec![[10., 10.], [25., 25.]]], INK));
        let batch = Batch {
            name: "Fila".into(),
            doc,
            setup: Setup {
                mirror_x: true,
                ..Default::default()
            },
        };
        let target = Setup {
            model: "Cameo5".into(),
            link: "USB".into(),
            address: "local".into(),
            mat: "no_mat".into(),
            ..Default::default()
        };
        (batch, target)
    }

    #[test]
    fn only_changes_destination() -> Result<()> {
        let (mut batch, target) = fixture();
        let mut expected = batch.clone();
        expected.setup.model.clone_from(&target.model);
        expected.setup.link.clone_from(&target.link);
        expected.setup.address.clone_from(&target.address);
        assign(&mut batch, &target)?;
        assert_eq!(
            serde_json::to_value(batch)?,
            serde_json::to_value(expected)?
        );
        Ok(())
    }

    #[test]
    fn invalid_target_or_job_keeps_original() -> Result<()> {
        let (batch, target) = fixture();
        for case in 0..3 {
            let mut work = batch.clone();
            let mut machine = target.clone();
            match case {
                0 => machine.address.clear(),
                1 => machine.model = "Portrait4".into(),
                _ => work.doc.shapes.clear(),
            }
            let before = serde_json::to_value(&work)?;
            assert!(assign(&mut work, &machine).is_err());
            assert_eq!(serde_json::to_value(work)?, before);
        }
        Ok(())
    }
}
