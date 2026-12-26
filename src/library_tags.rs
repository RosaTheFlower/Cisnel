// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use settings::Settings;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum TagAction {
    Add,
    Remove,
}

impl TagAction {
    fn label(self) -> &'static str {
        match self {
            Self::Add => "Adicionar palavras-chave",
            Self::Remove => "Remover palavras-chave",
        }
    }
}

#[derive(PartialEq)]
struct Change {
    path: PathBuf,
    before: String,
    after: String,
}

#[derive(PartialEq)]
pub(super) struct TagPreview {
    action: TagAction,
    selected: usize,
    changes: Vec<Change>,
}

// Preserve the spelling and order of existing tags, including on reassociation.
pub(super) fn merge_tags(current: &str, additions: &str) -> Option<String> {
    let mut seen: HashSet<_> = keywords(current).map(str::to_lowercase).collect();
    let mut fresh = keywords(additions).filter(|tag| seen.insert(tag.to_lowercase()));
    let first = fresh.next()?;
    let mut result = current.to_owned();
    if !result.is_empty() {
        result.push_str(", ");
    }
    result.push_str(first);
    for tag in fresh {
        result.push_str(", ");
        result.push_str(tag);
    }
    Some(result)
}

impl Workspace {
    pub(super) fn tag_preview(
        &self,
        active: &[usize],
        settings: &Settings,
        action: TagAction,
    ) -> TagPreview {
        let mut preview = TagPreview {
            action,
            selected: 0,
            changes: Vec::new(),
        };
        let remove: HashSet<_> = if action == TagAction::Remove {
            keywords(&self.batch_tags).map(str::to_lowercase).collect()
        } else {
            HashSet::new()
        };
        for &index in active {
            let file = &self.files[index];
            if !file.marked {
                continue;
            }
            preview.selected += 1;
            let before = settings.tags.get(&file.path).map_or("", String::as_str);
            let after = match action {
                TagAction::Add => {
                    let Some(tags) = merge_tags(before, &self.batch_tags) else {
                        continue;
                    };
                    tags
                }
                TagAction::Remove => {
                    let matches = |tag: &str| remove.contains(&tag.to_lowercase());
                    if !keywords(before).any(matches) {
                        continue;
                    }
                    keywords(before)
                        .filter(|tag| !matches(tag))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            };
            preview.changes.push(Change {
                path: file.path.clone(),
                before: before.to_owned(),
                after,
            });
        }
        preview
    }

    pub(super) fn confirm_tags(&mut self, active: &[usize], settings: &mut Settings) {
        let Some(preview) = self.pending_tags.take() else {
            return;
        };
        // Never commit a different set of edits from the one reviewed.
        let current = self.tag_preview(active, settings, preview.action);
        if current != preview {
            self.pending_tags = Some(current);
            return;
        }
        if preview.changes.is_empty() {
            return;
        }
        for change in preview.changes {
            if change.after.is_empty() {
                settings.tags.remove(&change.path);
            } else {
                settings.tags.insert(change.path, change.after);
            }
        }
        for &index in active {
            self.files[index].marked = false;
        }
        self.batch_tags.clear();
    }

    pub(super) fn tag_buttons(
        &mut self,
        ui: &mut egui::Ui,
        active: &[usize],
        settings: &Settings,
        count: usize,
    ) {
        let valid = count > 0 && keywords(&self.batch_tags).next().is_some();
        for action in [TagAction::Add, TagAction::Remove] {
            if ui
                .add_enabled(valid, egui::Button::new(format!("{}…", action.label())))
                .clicked()
            {
                self.pending_tags = Some(self.tag_preview(active, settings, action));
            }
        }
    }

    pub(super) fn show_tag_preview(
        &mut self,
        ctx: &egui::Context,
        active: &[usize],
        settings: &mut Settings,
    ) {
        let Some(preview) = &self.pending_tags else {
            return;
        };
        let mut cancel = false;
        let mut confirm = false;
        let dialog = egui::Modal::new(egui::Id::new("library_tag_preview")).show(ctx, |ui| {
            ui.set_width(560_f32.min(ctx.screen_rect().width() * 0.85));
            ui.heading(preview.action.label());
            ui.add(egui::Label::new(&self.batch_tags).truncate())
                .on_hover_text(&self.batch_tags);
            let changed = preview.changes.len();
            ui.label(format!(
                "Selecionados: {}    Com alterações: {changed}    Sem alterações: {}",
                preview.selected,
                preview.selected - changed
            ));
            ui.separator();
            if changed == 0 {
                ui.label("Nenhum arquivo precisa de alteração.");
            } else {
                let height = ui.text_style_height(&egui::TextStyle::Body);
                let row = 3. * height + 2. * ui.spacing().item_spacing.y;
                ScrollArea::vertical()
                    .id_salt("tag_changes")
                    .max_height(ctx.screen_rect().height() * 0.45)
                    .show_rows(ui, row, changed, |ui, rows| {
                        for i in rows {
                            let change = &preview.changes[i];
                            let path = self
                                .folder
                                .as_ref()
                                .and_then(|root| change.path.strip_prefix(root).ok())
                                .unwrap_or(&change.path);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(path.display().to_string()).strong(),
                                )
                                .truncate(),
                            )
                            .on_hover_text(change.path.display().to_string());
                            for (label, tags) in
                                [("Antes", &change.before), ("Depois", &change.after)]
                            {
                                let text = if tags.is_empty() {
                                    "Sem palavras-chave"
                                } else {
                                    tags.as_str()
                                };
                                ui.add(egui::Label::new(format!("{label} · {text}")).truncate())
                                    .on_hover_text(text);
                            }
                        }
                    });
            }
            ui.separator();
            ui.horizontal(|ui| {
                cancel = crate::shell::edit_sections::act(ui, "Cancelar").clicked();
                if changed > 0 {
                    confirm = primary(ui, "Confirmar alterações");
                }
            });
        });
        if cancel || dialog.should_close() {
            self.pending_tags = None;
        } else if confirm {
            self.confirm_tags(active, settings);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_preview_requires_confirmation_and_refreshes_stale_changes() -> Result<()> {
        let root = tempfile::tempdir()?;
        let a = root.path().join("A.svg");
        let b = root.path().join("B.svg");
        fs::write(&a, "arte")?;
        fs::write(&b, "arte")?;
        let mut w = Workspace::default();
        w.list(root.path().to_owned())?;
        let mut settings = Settings::default();
        settings.favorites.insert(a.clone());
        settings.tags.insert(a.clone(), "FÉRIAS, azul".into());
        settings.tags.insert(b.clone(), "Verão".into());
        for file in &mut w.files {
            file.marked = true;
        }
        w.batch_tags = " férias, , FÉRIAS".into();
        let active = w.filtered(&settings);
        let preview = w.tag_preview(&active, &settings, TagAction::Add);
        assert_eq!(preview.selected, 2);
        assert_eq!(preview.changes.len(), 1);
        assert_eq!(preview.changes[0].path, b);
        assert_eq!(preview.changes[0].before, "Verão");
        assert_eq!(preview.changes[0].after, "Verão, férias");
        assert_eq!(settings.tags[&b], "Verão");
        w.pending_tags = Some(preview);
        settings.tags.insert(a.clone(), "Azul".into());
        w.confirm_tags(&active, &mut settings);
        assert_eq!(settings.tags[&b], "Verão");
        assert_eq!(w.pending_tags.as_ref().unwrap().changes.len(), 2);
        w.confirm_tags(&active, &mut settings);
        assert_eq!(settings.tags[&a], "Azul, férias");
        assert_eq!(settings.tags[&b], "Verão, férias");
        assert!(settings.favorites.contains(&a));
        assert!(w.pending_tags.is_none());
        w.files[0].marked = true;
        w.batch_tags = " FÉRIAS".into();
        assert!(
            w.tag_preview(&active, &settings, TagAction::Add)
                .changes
                .is_empty()
        );
        w.batch_tags = "féria".into();
        assert!(
            w.tag_preview(&active, &settings, TagAction::Remove)
                .changes
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn batch_preview_escape_keeps_selection_input_and_metadata() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Flor.svg");
        fs::write(&path, "arte")?;
        let mut app = App::default();
        app.desktop.home = false;
        app.workspace.library = true;
        app.workspace.list(root.path().to_owned())?;
        app.settings.tags.insert(path.clone(), "Rosa".into());
        let w = &mut app.workspace;
        w.list_view = true;
        w.tagging = true;
        w.files[0].marked = true;
        w.batch_tags = "rosa".into();
        w.pending_tags = Some(w.tag_preview(&[0], &app.settings, TagAction::Remove));
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        for events in [
            vec![],
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.shortcuts(ctx);
                    if app.workspace.library {
                        app.library(ctx);
                    }
                },
            );
        }
        assert!(app.workspace.library);
        assert!(app.workspace.pending_tags.is_none());
        assert!(app.workspace.files[0].marked);
        assert_eq!(app.workspace.batch_tags, "rosa");
        assert_eq!(app.settings.tags[&path], "Rosa");
        Ok(())
    }
}
