// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::collections::{BTreeSet, VecDeque};

pub(super) enum Finish {
    Sent(String),
    Simulated(String),
    Cancelled(String),
}

const LIMIT: usize = 100;
const SIMULATION: &str = "Simulações";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    // Equal labels can still represent distinct runs after the queue reaches LIMIT.
    #[serde(default)]
    event_id: String,
    destination: String,
    line: String,
    failed: bool,
}

#[derive(Default)]
pub(super) struct History {
    entries: VecDeque<Entry>,
    pending: VecDeque<Entry>,
    destination: Option<String>,
    errors_only: bool,
    loaded: bool,
    path: Option<PathBuf>,
    blocked: bool,
    warning: Option<String>,
    confirm_clear: bool,
}

impl History {
    fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        if cfg!(test) || std::env::var_os("CISNEL_PREVIEW").is_some() {
            return;
        }
        if let Ok(dir) = crate::data_dir::dir() {
            self.open_profile(&dir);
        } else {
            self.warning = Some("Pasta local indisponível. Histórico apenas nesta sessão.".into());
        }
    }

    fn open_profile(&mut self, dir: &std::path::Path) {
        self.loaded = true;
        let path = dir.join("queue-history.json");
        match Self::read(&path) {
            Ok(entries) => self.entries = entries,
            Err(e) => {
                self.blocked = true;
                self.warning = Some(format!("Histórico ilegível. Arquivo preservado. {e}"));
            }
        }
        self.path = Some(path);
    }

    fn read(path: &std::path::Path) -> Result<VecDeque<Entry>> {
        match std::fs::read(path) {
            Ok(bytes) => {
                let mut entries: VecDeque<Entry> = serde_json::from_slice(&bytes)?;
                entries.truncate(LIMIT);
                Ok(entries)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(VecDeque::new()),
            Err(e) => Err(e.into()),
        }
    }

    // Lock a stable sibling because write_atomic replaces the JSON file itself.
    fn lock(path: &std::path::Path) -> Result<std::fs::File> {
        std::fs::create_dir_all(path.parent().context("Pasta do histórico ausente")?)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        file.lock()?;
        Ok(file)
    }

    fn flush_pending(&mut self, path: &std::path::Path) -> Result<()> {
        let _lock = Self::lock(path)?;
        let mut merged = Self::read(path)?;
        // Never replay the cached history: another instance may have cleared it.
        for entry in self.pending.iter().rev() {
            merged.push_front(entry.clone());
        }
        merged.truncate(LIMIT);
        crate::write_atomic(path, &serde_json::to_vec(&merged)?)?;
        self.entries = merged;
        self.pending.clear();
        self.blocked = false;
        Ok(())
    }

    fn clear(&mut self) -> Result<()> {
        self.confirm_clear = false;
        if let Some(path) = &self.path {
            let _lock = Self::lock(path)?;
            let mut latest = Self::read(path)?;
            for entry in self.pending.iter().rev() {
                latest.push_front(entry.clone());
            }
            latest.truncate(LIMIT);
            if self.blocked || latest != self.entries {
                self.entries = latest;
                self.destination = None;
                self.errors_only = false;
                self.blocked = false;
                anyhow::bail!("O histórico mudou. Confira os resultados e confirme novamente.");
            }
            crate::write_atomic(path, b"[]")?;
        }
        self.pending.clear();
        self.entries.clear();
        self.destination = None;
        self.errors_only = false;
        self.blocked = false;
        if self.path.is_some() {
            self.warning = None;
        }
        Ok(())
    }

    pub(super) fn record(
        &mut self,
        device: String,
        label: String,
        result: Result<Finish>,
    ) -> String {
        self.ensure_loaded();
        self.confirm_clear = false;
        let failed = result.is_err();
        let destination = if device.starts_with("Sim ") {
            SIMULATION.into()
        } else {
            device
        };
        let detail = match result {
            Ok(Finish::Simulated(text)) => {
                format!("Simulação concluída. Nada foi cortado • {text}")
            }
            Ok(Finish::Sent(text)) => format!("Trabalho terminado • {text}"),
            Ok(Finish::Cancelled(text)) => format!("Cancelado por você • {text}"),
            Err(error) => format!("Não deu certo • {}", crate::plain::explain(&error)),
        };
        let line = format!("{label} • {detail}");
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        self.entries.push_front(Entry {
            event_id: format!("{}-{now}-{sequence}", std::process::id()),
            destination,
            line: line.clone(),
            failed,
        });
        self.entries.truncate(LIMIT);
        if let Some(path) = self.path.clone() {
            self.pending.push_front(self.entries[0].clone());
            self.pending.truncate(LIMIT);
            self.warning = self
                .flush_pending(&path)
                .err()
                .map(|e| format!("Histórico em memória. Arquivo preservado. {e}"));
        }
        if self
            .destination
            .as_ref()
            .is_some_and(|d| !self.entries.iter().any(|e| &e.destination == d))
        {
            self.destination = None;
        }
        line
    }

    fn visible(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| {
            (!self.errors_only || entry.failed)
                && self
                    .destination
                    .as_ref()
                    .is_none_or(|d| d == &entry.destination)
        })
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, recent: &mut Vec<String>) {
        self.ensure_loaded();
        ui.collapsing("Histórico por destino", |ui| {
            if let Some(warning) = &self.warning {
                ui.colored_label(ui.visuals().error_fg_color, warning);
            }
            if self.confirm_clear {
                ui.label(
                    "Apagar todo o histórico local, incluindo os destinos ocultos pelos filtros?",
                );
                ui.horizontal(|ui| {
                    if crate::shell::edit_sections::act(ui, "Apagar histórico").clicked() {
                        match self.clear() {
                            Ok(()) => recent.clear(),
                            Err(e) => {
                                self.warning =
                                    Some(format!("Não foi possível limpar o histórico. {e}"))
                            }
                        }
                    }
                    if crate::shell::edit_sections::act(ui, "Cancelar").clicked() {
                        self.confirm_clear = false;
                    }
                });
            } else if (!self.entries.is_empty() || self.blocked)
                && crate::shell::edit_sections::act(ui, "Limpar histórico…").clicked()
            {
                self.confirm_clear = true;
            }
            if self.entries.is_empty() {
                ui.weak("Nenhum resultado registrado.");
                return;
            }
            ui.weak(format!(
                "Até {LIMIT} resultados locais, do mais recente ao mais antigo."
            ));
            let destinations: BTreeSet<_> = self
                .entries
                .iter()
                .map(|e| e.destination.as_str())
                .collect();
            egui::ComboBox::from_id_salt("queue_history_destination")
                .selected_text(self.destination.as_deref().unwrap_or("Todos os destinos"))
                .width(ui.available_width())
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.destination, None, "Todos os destinos");
                    for name in destinations {
                        ui.selectable_value(&mut self.destination, Some(name.to_owned()), name);
                    }
                });
            ui.check(&mut self.errors_only, "Somente falhas");
            egui::ScrollArea::vertical()
                .id_salt("queue_history_entries")
                .max_height(240.)
                .show(ui, |ui| {
                    let mut rows = self.visible().peekable();
                    if rows.peek().is_none() {
                        ui.weak("Nenhuma falha neste destino.");
                    }
                    for entry in rows {
                        ui.strong(&entry.destination);
                        let mut text = egui::RichText::new(&entry.line);
                        if entry.failed {
                            text = text.color(ui.visuals().error_fg_color);
                        }
                        ui.add(egui::Label::new(text).wrap().selectable(true));
                        ui.separator();
                    }
                    crate::theme::follow_focus(ui);
                });
        });
    }
}

#[test]
fn filters_failures_without_mixing_destinations_or_cancellations() {
    let mut history = History::default();
    history.record(
        "USB A".into(),
        "Primeiro".into(),
        Ok(Finish::Sent("ok".into())),
    );
    history.record(
        "USB B".into(),
        "Segundo".into(),
        Err(anyhow::anyhow!("cabo").context("Folha 2")),
    );
    history.record(
        "USB B".into(),
        "Terceiro".into(),
        Ok(Finish::Cancelled("troca".into())),
    );
    history.record(
        "Sim 1 A".into(),
        "Teste".into(),
        Err(anyhow::anyhow!("prévia")),
    );
    assert_eq!(history.visible().next().unwrap().destination, SIMULATION);
    history.destination = Some("USB B".into());
    assert_eq!(history.visible().count(), 2);
    history.errors_only = true;
    let errors = history.visible().collect::<Vec<_>>();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].line.contains("Folha 2: cabo"));
}

#[test]
fn expires_old_destinations_without_leaving_a_stale_filter() {
    let mut history = History::default();
    history.record(
        "USB A".into(),
        "Antigo".into(),
        Err(anyhow::anyhow!("erro")),
    );
    history.destination = Some("USB A".into());
    for i in 0..LIMIT {
        history.record(
            format!("Sim {i}"),
            i.to_string(),
            Ok(Finish::Simulated("ok".into())),
        );
    }
    assert!(history.destination.is_none());
    assert_eq!(history.visible().count(), LIMIT);
    assert!(history.visible().all(|e| e.destination == SIMULATION));
}

#[test]
fn local_history_survives_restart_and_clears_only_this_profile() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    let mut history = History::default();
    history.open_profile(dir.path());
    for i in 0..=LIMIT {
        history.record("USB A".into(), i.to_string(), Err(anyhow::anyhow!("cabo")));
    }
    let mut second = History::default();
    second.open_profile(other.path());
    assert!(second.entries.is_empty());
    second.record(
        "USB B".into(),
        "Outro".into(),
        Ok(Finish::Sent("ok".into())),
    );
    let mut restored = History::default();
    restored.open_profile(dir.path());
    assert_eq!(restored.entries.len(), LIMIT);
    assert!(restored.entries.front().unwrap().line.starts_with("100 •"));
    assert!(restored.entries.back().unwrap().line.starts_with("1 •"));
    assert!(
        restored
            .entries
            .iter()
            .all(|e| e.failed && e.destination == "USB A")
    );
    restored.clear()?;
    let mut check = History::default();
    check.open_profile(dir.path());
    assert!(check.entries.is_empty() && !check.blocked);
    check.open_profile(other.path());
    assert_eq!(check.entries[0].destination, "USB B");
    Ok(())
}

#[test]
fn malformed_history_preserved_even_on_clear() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("queue-history.json");
    std::fs::write(&path, b"broken")?;
    let mut history = History::default();
    history.open_profile(dir.path());
    history.record(
        "USB A".into(),
        "Teste".into(),
        Err(anyhow::anyhow!("falha")),
    );
    assert!(history.blocked && history.warning.is_some());
    assert_eq!(std::fs::read(&path)?, b"broken");
    assert!(history.clear().is_err());
    assert_eq!(std::fs::read(&path)?, b"broken");
    assert_eq!(history.entries.len(), 1);
    Ok(())
}

#[test]
fn stale_clear_requires_review_and_append_does_not_revive_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut a = History::default();
    let mut b = History::default();
    a.open_profile(dir.path());
    b.open_profile(dir.path());
    a.record("A".into(), "1".into(), Ok(Finish::Sent("ok".into())));
    b.record("B".into(), "2".into(), Ok(Finish::Sent("ok".into())));
    assert!(a.clear().is_err());
    assert_eq!(a.entries.len(), 2);
    assert_eq!(
        History::read(&dir.path().join("queue-history.json"))?.len(),
        2
    );
    a.clear()?;
    b.record("B".into(), "3".into(), Ok(Finish::Sent("ok".into())));
    assert_eq!(b.entries.len(), 1);
    assert!(b.entries[0].line.starts_with("3 •"));
    Ok(())
}

#[test]
fn simultaneous_writers_keep_every_result() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let gate = std::sync::Arc::new(std::sync::Barrier::new(2));
    std::thread::scope(|scope| {
        for device in ["A", "B"] {
            let gate = gate.clone();
            let path = dir.path();
            scope.spawn(move || {
                let mut history = History::default();
                history.open_profile(path);
                gate.wait();
                for i in 0..10 {
                    history.record(device.into(), i.to_string(), Ok(Finish::Sent("ok".into())));
                }
                assert!(history.warning.is_none());
            });
        }
    });
    let rows = History::read(&dir.path().join("queue-history.json"))?;
    for device in ["A", "B"] {
        let labels: BTreeSet<_> = rows
            .iter()
            .filter(|e| e.destination == device)
            .map(|e| &e.line)
            .collect();
        assert_eq!(labels.len(), 10);
    }
    Ok(())
}

#[test]
fn identical_results_at_capacity_still_invalidate_clear() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("queue-history.json");
    let legacy = serde_json::json!({"destination":"A", "line":"1 • Envio • ok", "failed":false});
    std::fs::write(&path, serde_json::to_vec(&vec![legacy; LIMIT])?)?;
    let mut a = History::default();
    let mut b = History::default();
    a.open_profile(dir.path());
    b.open_profile(dir.path());
    b.record("A".into(), "1".into(), Ok(Finish::Sent("ok".into())));
    assert!(a.clear().is_err());
    assert_eq!(History::read(&path)?.len(), LIMIT);
    Ok(())
}
