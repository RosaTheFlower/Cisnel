// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

// Recovery can include unfinished work. Never plan paths or contact a device here.
pub(crate) fn validate_recovery(list: &[Batch]) -> Result<()> {
    for (index, batch) in list.iter().enumerate() {
        validate_snapshot(batch)
            .with_context(|| format!("Trabalho {} da fila: {}", index + 1, batch.name))?;
    }
    Ok(())
}

fn validate_snapshot(batch: &Batch) -> Result<()> {
    batch.doc.validate()?;
    ensure!(
        matches!(batch.setup.link.as_str(), "Sim" | "USB" | "BLE" | "RFCOMM"),
        "Tipo de conexão desconhecido"
    );
    ensure!(
        MODELS.contains(&batch.setup.model.as_str()),
        "O modelo de máquina deste trabalho não existe nesta versão"
    );
    // Includes disabled stages and both holder profiles.
    CutPreset::capture(&batch.doc, &batch.setup).validate()?;
    cut_areas::validate(&batch.doc, &batch.setup)
}

fn validate(list: &[Batch]) -> Result<()> {
    validate_recovery(list)?;
    for (index, batch) in list.iter().enumerate() {
        job(&batch.doc, &batch.setup, batch.setup.link == "Sim")
            .with_context(|| format!("Trabalho {} da fila: {}", index + 1, batch.name))?;
    }
    Ok(())
}

/// Uma fila com áreas é gravada assim, e não como lista. As versões que não conhecem as
/// áreas recusam o arquivo, em vez de cortar tudo com os ajustes gerais.
#[derive(Serialize, Deserialize)]
struct WithAreas<L> {
    with_areas: L,
}

pub(super) fn load(path: &std::path::Path) -> Result<Vec<Batch>> {
    let bytes = std::fs::read(path)?;
    let list: Vec<Batch> = if bytes.trim_ascii_start().starts_with(b"{") {
        serde_json::from_slice::<WithAreas<_>>(&bytes)?.with_areas
    } else {
        serde_json::from_slice(&bytes)?
    };
    validate(&list)?;
    Ok(list)
}

pub(super) fn save(path: &std::path::Path, list: &[Batch]) -> Result<()> {
    validate(list)?;
    let bytes = if list.iter().all(|b| b.setup.areas.is_empty()) {
        serde_json::to_vec(list)?
    } else {
        serde_json::to_vec(&WithAreas { with_areas: list })?
    };
    crate::write_atomic(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Batch {
        let mut doc = Doc {
            marks: false,
            ..Default::default()
        };
        doc.shapes
            .push(Shape::new("Linha", vec![vec![[10., 10.], [20., 10.]]], INK));
        Batch {
            name: "Produção".into(),
            doc,
            setup: Setup::default(),
        }
    }

    #[test]
    fn recovery_accepts_incomplete_jobs_without_relaxing_queue_files() -> Result<()> {
        let mut batch = sample();
        batch.setup.link = "USB".into();
        batch.setup.address.clear();
        validate_recovery(std::slice::from_ref(&batch))?;
        assert!(validate(std::slice::from_ref(&batch)).is_err());
        batch.setup.link = "Sim".into();
        batch.doc.shapes.clear();
        validate_recovery(std::slice::from_ref(&batch))?;
        assert!(validate(&[batch]).is_err());
        Ok(())
    }

    #[test]
    fn recovery_checks_inactive_stages_and_holder_limits() {
        let mut inactive = sample();
        let mut stage = inactive.setup.current(&inactive.doc);
        stage.disabled = true;
        stage.pressure = 41;
        inactive.setup.stages.push(stage);
        let mut holder = sample();
        let mut profile = HolderProfile::from(&holder.setup.current(&holder.doc));
        profile.overcut[1] = 2.1;
        holder.setup.holder_profiles[1] = Some(profile);
        for invalid in [inactive, holder] {
            let err = validate_recovery(&[sample(), invalid]).unwrap_err();
            assert!(err.to_string().contains("Trabalho 2"));
        }
    }

    #[test]
    fn legacy_queue_roundtrip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("fila.srqueue");
        let mut legacy = serde_json::to_value([sample()])?;
        legacy[0]["setup"]
            .as_object_mut()
            .unwrap()
            .remove("holder_profiles");
        std::fs::write(&path, serde_json::to_vec(&legacy)?)?;
        let list = load(&path)?;
        save(&path, &list)?;
        assert_eq!(
            serde_json::to_value(load(&path)?)?,
            serde_json::to_value([sample()])?
        );
        Ok(())
    }

    #[test]
    fn invalid_queue_is_rejected_before_replacement() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("fila.srqueue");
        let bad = dir.path().join("invalida.srqueue");
        save(&path, &[sample()])?;
        let original = std::fs::read(&path)?;
        let mut art = sample();
        art.doc.size[0] = -1.;
        let mut settings = sample();
        settings.setup.finishing.feed_margin = 101.;
        let mut device = sample();
        device.setup.link = "indefinido".into();
        for invalid in [art, settings, device] {
            let list = [sample(), invalid];
            assert!(validate_recovery(&list).is_err());
            std::fs::write(&bad, serde_json::to_vec(&list)?)?;
            assert!(load(&bad).is_err());
            assert!(save(&path, &list).is_err());
            assert_eq!(std::fs::read(&path)?, original);
        }
        Ok(())
    }
}
