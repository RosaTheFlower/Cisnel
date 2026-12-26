// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use settings::Settings;

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct LibraryCollection {
    pub(super) root: PathBuf,
    name: String,
    pub(super) files: std::collections::BTreeSet<PathBuf>,
}

impl Workspace {
    pub(super) fn current_collection<'a>(
        &self,
        settings: &'a Settings,
    ) -> Option<&'a LibraryCollection> {
        let name = self.collection.as_ref()?;
        settings
            .collections
            .iter()
            .find(|c| self.folder.as_ref() == Some(&c.root) && &c.name == name)
    }

    fn edit_collection(
        &mut self,
        settings: &mut Settings,
        previous: Option<&str>,
        next: Option<&str>,
    ) {
        let Some(root) = &self.folder else { return };
        let next = next.map(str::trim);
        if let Some(name) = next
            && (name.is_empty()
                || settings.collections.iter().any(|c| {
                    c.root == *root
                        && Some(c.name.as_str()) != previous
                        && c.name.to_lowercase() == name.to_lowercase()
                }))
        {
            return;
        }
        if let Some(old) = previous {
            let Some(index) = settings
                .collections
                .iter()
                .position(|c| c.root == *root && c.name == old)
            else {
                return;
            };
            if let Some(name) = next {
                settings.collections[index].name = name.into();
            } else {
                settings.collections.remove(index);
            }
            for filter in &mut settings.library_filters {
                if filter.root == *root && filter.collection.as_deref() == Some(old) {
                    filter.collection = next.map(str::to_owned);
                }
            }
            if self.collection.as_deref() == Some(old) {
                self.collection = next.map(str::to_owned);
            }
        } else if let Some(name) = next {
            settings.collections.push(LibraryCollection {
                root: root.clone(),
                name: name.into(),
                files: Default::default(),
            });
        }
        self.collection_name.clear();
    }

    fn missing_members(&self, settings: &Settings) -> Vec<PathBuf> {
        use std::collections::BTreeSet;
        let indexed: BTreeSet<_> = self.files.iter().map(|file| &file.path).collect();
        settings
            .collections
            .iter()
            .filter(|group| Some(&group.root) == self.folder.as_ref())
            .flat_map(|group| group.files.iter())
            .filter(|path| !indexed.contains(path))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn relink_member(
        &mut self,
        settings: &mut Settings,
        old: &std::path::Path,
        new: PathBuf,
    ) -> Result<()> {
        let root = self.folder.clone().context("Abra uma biblioteca")?;
        ensure!(
            old.starts_with(&root) && !old.try_exists()?,
            "O caminho antigo não está ausente. Atualize a biblioteca."
        );
        ensure!(
            new.symlink_metadata()?.is_file(),
            "Selecione um arquivo local."
        );
        let canonical_root = root.canonicalize()?;
        let canonical_new = new.canonicalize()?;
        let relative = canonical_new
            .strip_prefix(&canonical_root)
            .context("Selecione um arquivo dentro da biblioteca atual.")?;
        let target = root.join(relative);
        let affected = |c: &LibraryCollection| c.root == root && c.files.contains(old);
        ensure!(
            settings.collections.iter().any(&affected),
            "Referência não encontrada."
        );
        ensure!(
            !settings
                .collections
                .iter()
                .any(|c| affected(c) && c.files.contains(&target)),
            "O arquivo já pertence a uma das coleções afetadas."
        );
        self.list(root.clone())?;
        ensure!(
            self.files.iter().any(|file| file.path == target),
            "Arquivo não indexado. Confira o formato e as permissões."
        );
        for group in &mut settings.collections {
            if affected(group) {
                group.files.remove(old);
                group.files.insert(target.clone());
            }
        }
        // Metadata belongs to the path, so transfer it once after all checks.
        if settings.favorites.remove(old) {
            settings.favorites.insert(target.clone());
        }
        if let Some(source) = settings.tags.remove(old)
            && let Some(merged) = tags::merge_tags(
                settings.tags.get(&target).map_or("", String::as_str),
                &source,
            )
        {
            settings.tags.insert(target, merged);
        }
        Ok(())
    }

    fn missing_menu(&mut self, ui: &mut egui::Ui, settings: &mut Settings) {
        ui.menu_button("Itens ausentes…", |ui| {
            ui.set_max_width(360.);
            ui.label("Atualize após mover arquivos. A reassociação atualiza todas as coleções desta biblioteca, mantém os favoritos e combina as palavras-chave sem mover arquivos.");
            if crate::shell::edit_sections::act(ui, "Atualizar biblioteca").clicked()
                && let Some(root) = self.folder.clone()
                && let Err(err) = self.list(root)
            {
                self.collection_notice = format!("Falha na atualização: {err}");
            }
            let missing = self.missing_members(settings);
            ui.label(format!("Itens ausentes no índice: {}", missing.len()));
            egui::ScrollArea::vertical().id_salt("missing_members").max_height(240.).show(ui, |ui| {
                for old in missing {
                    ui.push_id(&old, |ui| {
                        ui.separator();
                        ui.label(old.display().to_string());
                        let names = settings.collections.iter()
                            .filter(|c| Some(&c.root) == self.folder.as_ref() && c.files.contains(&old))
                            .map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ");
                        ui.label(names);
                        if crate::shell::edit_sections::act(ui, "Reassociar arquivo…").clicked()
                            && let Some(root) = self.folder.clone()
                            && let Some(new) = rfd::FileDialog::new().set_directory(root)
                                .add_filter("Biblioteca", LIBRARY_EXTENSIONS).pick_file()
                        {
                            self.collection_notice = match self.relink_member(settings, &old, new) {
                                Ok(()) => "Referência atualizada nas coleções.".into(),
                                Err(err) => format!("Não foi possível reassociar: {err:#}"),
                            };
                        }
                    });
                };
crate::theme::follow_focus(ui);
});
            if !self.collection_notice.is_empty() {
                ui.label(&self.collection_notice);
            }
        });
    }

    pub(super) fn collections_menu(&mut self, ui: &mut egui::Ui, settings: &mut Settings) {
        let title = self
            .collection
            .as_ref()
            .map_or_else(|| "Coleções".into(), |s| format!("Coleção: {s}"));
        ui.menu_button(title, |ui| {
            ui.selectable_value(&mut self.collection, None, "Todas as artes");
            self.missing_menu(ui, settings);
            egui::ScrollArea::vertical().id_salt("library_collections").max_height(180.).show(ui, |ui| {
                for c in &settings.collections {
                    if Some(&c.root) == self.folder.as_ref() {
                        ui.selectable_value(&mut self.collection, Some(c.name.clone()), format!("{} ({})", c.name, c.files.len()));
                    }
                };
crate::theme::follow_focus(ui);
});
            ui.separator();
            ui.add(egui::TextEdit::singleline(&mut self.collection_name).hint_text("Nome da coleção").desired_width(190.));
            let name = self.collection_name.trim().to_owned();
            let duplicate = settings.collections.iter().any(|c| Some(&c.root) == self.folder.as_ref() && c.name.to_lowercase() == name.to_lowercase());
            let valid = !name.is_empty() && !duplicate;
            if duplicate {
                ui.label("Já existe uma coleção com esse nome.");
            }
            if crate::shell::edit_sections::act_on(ui, valid, "Criar coleção").clicked() {
                self.edit_collection(settings, None, Some(&name));
            }
            if let Some(old) = self.collection.clone() {
                if crate::shell::edit_sections::act_on(ui, valid, "Renomear coleção ativa").clicked() {
                    self.edit_collection(settings, Some(&old), Some(&name));
                }
                ui.menu_button("Excluir coleção ativa…", |ui| {
                    ui.label("Os arquivos serão mantidos. Filtros salvos deixarão de restringir por esta coleção.");
                    if ui.button(format!("Excluir “{old}”")).clicked() {
                        self.edit_collection(settings, Some(&old), None);
                        ui.close_menu();
                    }
                });
            }
            ui.label("Use Ações em lote para adicionar ou remover artes sem mover arquivos.");
        });
    }

    fn update_members(&mut self, group: &mut LibraryCollection, active: &[usize], add: bool) {
        if self.folder.as_ref() != Some(&group.root) {
            return;
        }
        for &i in active {
            let file = &mut self.files[i];
            if !file.marked {
                continue;
            }
            if add {
                group.files.insert(file.path.clone());
            } else {
                group.files.remove(&file.path);
            }
            file.marked = false;
        }
    }

    pub(super) fn collection_actions(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        active: &[usize],
        count: usize,
    ) {
        ui.add_enabled_ui(count > 0, |ui| {
            ui.menu_button("Coleções da seleção", |ui| {
                let mut found = false;
                for group in &mut settings.collections {
                    if self.folder.as_ref() != Some(&group.root) {
                        continue;
                    }
                    found = true;
                    ui.horizontal(|ui| {
                        ui.label(&group.name);
                        for (label, add) in [("Adicionar", true), ("Remover", false)] {
                            if ui.button(label).clicked() {
                                self.update_members(group, active, add);
                                ui.close_menu();
                            }
                        }
                    });
                }
                if !found {
                    ui.label("Crie uma coleção no menu Coleções.");
                }
            });
        });
    }
}

#[test]
fn manual_collections_are_virtual_scoped_and_persistent() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let other = tempfile::tempdir()?;
    let mut w = Workspace::default();
    let mut prefs: Settings = serde_json::from_str("{}")?;
    for name in ["A.svg", "B.svg", "C.png"] {
        fs::write(root.join(name), "original")?;
    }
    w.list(root.to_owned())?;
    w.edit_collection(&mut prefs, None, Some("Flor"));
    w.edit_collection(&mut prefs, None, Some(" flor "));
    assert_eq!(prefs.collections.len(), 1);
    w.file_type = Some("SVG".into());
    for file in &mut w.files {
        file.marked = file.name != "B.svg";
    }
    let active = w.filtered(&prefs);
    w.update_members(&mut prefs.collections[0], &active, true);
    w.file_type = None;
    w.collection = Some("Flor".into());
    w.filter_name = "Seleção".into();
    w.store_filter(&mut prefs);
    w.edit_collection(&mut prefs, Some("Flor"), Some("Rosas"));
    let mut prefs: Settings = serde_json::from_slice(&serde_json::to_vec(&prefs)?)?;
    assert_eq!(
        prefs.library_filters[0].collection.as_deref(),
        Some("Rosas")
    );
    w.list(other.path().to_owned())?;
    assert!(w.collection.is_none());
    w.edit_collection(&mut prefs, None, Some("Rosas"));
    assert_eq!(prefs.collections.len(), 2);
    w.list(root.to_owned())?;
    w.apply_filter(&prefs.library_filters[0]);
    let active = w.filtered(&prefs);
    assert_eq!(active.len(), 1);
    assert_eq!(w.files[active[0]].name, "A.svg");
    w.files[active[0]].marked = true;
    w.update_members(&mut prefs.collections[0], &active, false);
    assert!(w.filtered(&prefs).is_empty());
    w.edit_collection(&mut prefs, Some("Rosas"), None);
    assert!(prefs.library_filters[0].collection.is_none());
    assert_eq!(prefs.collections.len(), 1);
    assert_eq!(w.filtered(&prefs).len(), 3);
    assert_eq!(fs::read_to_string(root.join("A.svg"))?, "original");
    Ok(())
}

#[test]
fn external_move_relinks_all_local_collections_only() -> Result<()> {
    let root = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    let mut settings = Settings::default();
    let mut w = Workspace::default();
    let old = root.path().join("A.svg");
    let new = root.path().join("sub/B.svg");
    fs::create_dir(root.path().join("sub"))?;
    fs::write(&old, "arte")?;
    w.list(root.path().to_owned())?;
    for name in ["Flor", "Papel"] {
        w.edit_collection(&mut settings, None, Some(name));
        settings
            .collections
            .last_mut()
            .unwrap()
            .files
            .insert(old.clone());
    }
    settings.collections.push(LibraryCollection {
        root: other.path().to_owned(),
        name: "Outra".into(),
        files: [other.path().join("C.svg")].into(),
    });
    assert!(w.missing_members(&settings).is_empty());
    fs::rename(&old, &new)?;
    w.list(root.path().to_owned())?;
    assert_eq!(w.missing_members(&settings), vec![old.clone()]);
    w.relink_member(&mut settings, &old, new.clone())?;
    assert!(w.missing_members(&settings).is_empty());
    for c in &settings.collections[..2] {
        assert!(c.files.contains(&new) && !c.files.contains(&old));
    }
    assert!(
        settings.collections[2]
            .files
            .contains(&other.path().join("C.svg"))
    );
    assert_eq!(fs::read_to_string(&new)?, "arte");
    assert!(!old.exists());
    Ok(())
}

#[test]
fn relink_rejects_invalid_targets_without_changing_membership() -> Result<()> {
    let root = tempfile::tempdir()?;
    let outside = tempfile::tempdir()?;
    let mut settings = Settings::default();
    let mut w = Workspace::default();
    w.list(root.path().to_owned())?;
    let old = root.path().join("missing.svg");
    let member = root.path().join("used.svg");
    let unsupported = root.path().join("notes.txt");
    let foreign = outside.path().join("art.svg");
    w.edit_collection(&mut settings, None, Some("Coleção"));
    settings.collections[0].files = [old.clone(), member.clone()].into();
    let before = settings.collections[0].files.clone();
    for target in [foreign, unsupported, member] {
        fs::write(&target, "original")?;
        assert!(
            w.relink_member(&mut settings, &old, target.clone())
                .is_err()
        );
        assert_eq!(settings.collections[0].files, before);
        assert_eq!(fs::read_to_string(target)?, "original");
    }
    fs::write(&old, "restaurado")?;
    let target = root.path().join("valid.svg");
    fs::write(&target, "arte")?;
    assert!(w.relink_member(&mut settings, &old, target).is_err());
    assert_eq!(settings.collections[0].files, before);
    Ok(())
}

#[test]
fn relink_combines_metadata_preserving_destination_spelling_and_order() -> Result<()> {
    for (source_star, target_star) in [(true, false), (false, true), (true, true), (false, false)] {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let old = root.join("antes.svg");
        let target = root.join("depois.svg");
        fs::write(&target, "original")?;
        let mut settings = Settings::default();
        let mut w = Workspace::default();
        w.list(root.to_owned())?;
        w.edit_collection(&mut settings, None, Some("Flores"));
        settings.collections[0].files.insert(old.clone());
        settings
            .tags
            .insert(old.clone(), " FÉRIAS, Rosa, , rosa, Flor azul".into());
        settings
            .tags
            .insert(target.clone(), "Rosa clara, Férias".into());
        if source_star {
            settings.favorites.insert(old.clone());
        }
        if target_star {
            settings.favorites.insert(target.clone());
        }
        w.relink_member(&mut settings, &old, target.clone())?;
        assert_eq!(
            settings.tags[&target],
            "Rosa clara, Férias, Rosa, Flor azul"
        );
        assert!(!settings.tags.contains_key(&old));
        assert_eq!(
            settings.favorites.contains(&target),
            source_star || target_star
        );
        assert!(!settings.favorites.contains(&old));
        assert_eq!(fs::read_to_string(&target)?, "original");
    }
    Ok(())
}

#[test]
fn relink_duplicate_keeps_metadata_on_both_paths() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let old = root.join("missing.svg");
    let target = root.join("existing.svg");
    fs::write(&target, "arte")?;
    let mut settings = Settings::default();
    let mut w = Workspace::default();
    w.list(root.to_owned())?;
    w.edit_collection(&mut settings, None, Some("Teste"));
    settings.collections[0].files = [old.clone(), target.clone()].into();
    settings.tags.insert(old.clone(), "A".into());
    settings.tags.insert(target.clone(), "B".into());
    settings.favorites.insert(old.clone());
    let before = serde_json::to_value(&settings)?;
    assert!(w.relink_member(&mut settings, &old, target).is_err());
    assert_eq!(serde_json::to_value(&settings)?, before);
    Ok(())
}
