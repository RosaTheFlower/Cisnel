// SPDX-License-Identifier: GPL-3.0-or-later
//! Pasta de dados da pessoa, em `%LOCALAPPDATA%`.
use crate::workspace::recovery::Recovery;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub(crate) const ATUAL: &str = "Cisnel";
/// Nomes usados até as versões 0.4 e 0.2, do mais novo ao mais velho. Lidos só para trazer os dados.
pub(crate) const ANTERIORES: [&str; 2] = ["RustCut", "SilhouetteRust"];

fn root() -> Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .context("Pasta local ausente")
}
pub(crate) fn dir() -> Result<PathBuf> {
    Ok(root()?.join(ATUAL))
}

/// Pasta da versão anterior mais recente que existe.
fn previous(root: &Path) -> Option<PathBuf> {
    let mut dirs = ANTERIORES.iter().map(|name| root.join(name));
    dirs.find(|dir| dir.is_dir())
}

/// Resultado da cópia: o que veio e o que falhou.
#[derive(Default)]
pub(crate) struct Moved {
    pub brought: Vec<String>,
    pub failed: Vec<String>,
}

/// Copia os dados da versão anterior uma única vez. A pasta antiga fica como está.
pub(crate) fn migrate(root: &Path) -> Moved {
    let new = root.join(ATUAL);
    let mut moved = Moved::default();
    if new.join("settings.json").exists() {
        return moved;
    }
    let Some(old) = previous(root) else {
        return moved;
    };
    let mut copy = |name: &str| {
        let (from, to) = (old.join(name), new.join(name));
        if !from.is_file() || to.exists() {
            return;
        }
        match copy_file(&from, &to) {
            Ok(()) => moved.brought.push(name.into()),
            Err(e) => moved.failed.push(format!("{name}: {e:#}")),
        }
    };
    let slots = std::fs::read_dir(old.join("Recovery"))
        .into_iter()
        .flatten();
    for name in slots.filter_map(|e| e.ok()?.file_name().into_string().ok()) {
        let slot = name
            .strip_prefix("sessao-")
            .and_then(|n| n.strip_suffix(".json"))
            .and_then(|n| n.parse().ok());
        // Sem a trava, a sessão pertence a uma janela aberta da versão anterior.
        if let Some(slot) = slot
            && let Ok(Some(_session)) = Recovery::acquire(&old.join("Recovery"), slot)
        {
            copy(&format!("Recovery/{name}"));
        }
    }
    // As preferências vêm por último: a presença delas encerra a migração.
    for name in ["queue-history.json", "components-v1.txt", "settings.json"] {
        copy(name);
    }
    moved
}
fn copy_file(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to.parent().context("Pasta inválida")?)?;
    crate::write_atomic(to, &std::fs::read(from)?)
}

impl crate::App {
    pub(crate) fn bring_old_data(&mut self) {
        if std::env::var_os("CISNEL_PREVIEW").is_some() {
            return;
        }
        let Ok(root) = root() else { return };
        let moved = migrate(&root);
        if !moved.brought.is_empty() {
            self.message = "Preferências e recuperações trazidas da versão anterior.".into();
        }
        if !moved.failed.is_empty() {
            self.error = Some(format!(
                "Parte dos dados da versão anterior não foi copiada. Os originais continuam em {}\n{}",
                previous(&root).unwrap_or(root).display(),
                moved.failed.join("\n")
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn old_profile(root: &Path) -> Result<PathBuf> {
        let old = root.join(ANTERIORES[1]);
        fs::create_dir_all(old.join("Recovery"))?;
        fs::create_dir_all(old.join("components/python"))?;
        for (name, text) in [
            ("settings.json", "{\"unit\":\"Mm\"}"),
            ("queue-history.json", "[]"),
            ("queue-history.lock", ""),
            ("components-v1.txt", "D:/partes"),
            ("components/python/grande", "x"),
            ("Recovery/sessao-0.json", "[]"),
            ("Recovery/sessao-0.lock", ""),
            ("Recovery/sessao-7.json", "{}"),
            ("Recovery/outro.json", "{}"),
        ] {
            fs::write(old.join(name), text)?;
        }
        Ok(old)
    }
    fn files(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                files(&path, base, out)?;
            } else if path.extension().is_none_or(|e| e != "lock") {
                out.push((path.strip_prefix(base)?.into(), fs::read(&path)?));
            }
        }
        out.sort();
        Ok(())
    }
    fn tree(dir: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>> {
        let mut out = Vec::new();
        files(dir, dir, &mut out)?;
        Ok(out)
    }

    #[test]
    fn migration_copies_once_and_keeps_the_old_folder() -> Result<()> {
        let temp = tempfile::tempdir()?;
        assert!(migrate(temp.path()).brought.is_empty());
        let old = old_profile(temp.path())?;
        let before = tree(&old)?;
        let moved = migrate(temp.path());
        assert!(moved.failed.is_empty(), "{:?}", moved.failed);
        assert_eq!(moved.brought.len(), 5);
        assert_eq!(tree(&old)?, before);
        let new = temp.path().join(ATUAL);
        let wanted: Vec<_> = before
            .into_iter()
            .filter(|(p, _)| !p.starts_with("components") && !p.ends_with("outro.json"))
            .collect();
        assert_eq!(tree(&new)?, wanted);
        // O que a versão nova gravar não volta atrás.
        fs::write(new.join("settings.json"), "{}")?;
        fs::remove_file(new.join("Recovery/sessao-0.json"))?;
        assert!(migrate(temp.path()).brought.is_empty());
        assert_eq!(fs::read(new.join("settings.json"))?, b"{}");
        assert!(!new.join("Recovery/sessao-0.json").exists());
        Ok(())
    }

    #[test]
    fn the_newest_old_version_wins() -> Result<()> {
        let temp = tempfile::tempdir()?;
        old_profile(temp.path())?;
        let newest = temp.path().join(ANTERIORES[0]);
        fs::create_dir_all(&newest)?;
        fs::write(newest.join("settings.json"), "{\"unit\":\"Cm\"}")?;
        assert_eq!(migrate(temp.path()).brought, ["settings.json"]);
        let new = temp.path().join(ATUAL);
        assert_eq!(fs::read(new.join("settings.json"))?, b"{\"unit\":\"Cm\"}");
        Ok(())
    }

    #[test]
    fn migration_skips_a_live_session() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let old = old_profile(temp.path())?;
        let live = Recovery::acquire(&old.join("Recovery"), 0)?.unwrap();
        let moved = migrate(temp.path());
        let new = temp.path().join(ATUAL);
        assert!(!new.join("Recovery/sessao-0.json").exists());
        assert!(new.join("Recovery/sessao-7.json").exists());
        assert_eq!(moved.brought.len(), 4);
        drop(live);
        Ok(())
    }

    #[test]
    fn one_failure_does_not_stop_the_others() -> Result<()> {
        let temp = tempfile::tempdir()?;
        old_profile(temp.path())?;
        let new = temp.path().join(ATUAL);
        fs::create_dir_all(&new)?;
        // Um arquivo no lugar da pasta impede só as recuperações.
        fs::write(new.join("Recovery"), "")?;
        let moved = migrate(temp.path());
        assert_eq!((moved.brought.len(), moved.failed.len()), (3, 2));
        assert!(new.join("settings.json").exists());
        Ok(())
    }
}
