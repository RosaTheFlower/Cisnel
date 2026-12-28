// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::arte::{Art, pixels::Tile};
use serde::{Deserialize, Serialize};
use std::{
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
struct Draft {
    doc: Doc,
    zoom: f32,
    pan: [f32; 2],
    turns: u8,
    layer: u32,
    setup: plotter::Setup,
    active: bool,
    #[serde(default)]
    undo: Vec<Arc<Doc>>,
    #[serde(default)]
    redo: Vec<Arc<Doc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    drafts: Vec<Draft>,
    queue: Vec<plotter::Batch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    images: Vec<Arc<crate::picture::Picture>>,
    /// Ladrilhos das camadas, cada um uma vez só.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tiles: Vec<Arc<Tile>>,
}

fn others(doc: &Doc) -> impl Iterator<Item = &Arc<crate::boards::Sheet>> {
    doc.boards.list.iter().filter_map(|b| b.sheet.as_ref())
}
impl Snapshot {
    fn capture(app: &App) -> Self {
        Self {
            drafts: Draft::capture(app),
            queue: app.fleet.batches.clone(),
            images: Vec::new(),
            tiles: Vec::new(),
        }
    }

    fn read(path: &std::path::Path) -> Result<Self> {
        use std::io::{BufRead, BufReader};
        let mut input = BufReader::new(fs::File::open(path)?);
        // Releases before queue recovery stored a bare list of drafts.
        if input.fill_buf()?.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'[') {
            return Ok(Self {
                drafts: serde_json::from_reader(input)?,
                queue: Vec::new(),
                images: Vec::new(),
                tiles: Vec::new(),
            });
        }
        let mut snapshot: Self = serde_json::from_reader(input)?;
        let images = std::mem::take(&mut snapshot.images);
        if !images.is_empty() {
            snapshot.map_images(|data| {
                let index = data
                    .strip_prefix('@')
                    .and_then(|s| s.parse::<usize>().ok())
                    .context("Referência de imagem inválida na recuperação")?;
                images
                    .get(index)
                    .cloned()
                    .context("Imagem ausente na recuperação")
            })?;
        }
        let tiles = std::mem::take(&mut snapshot.tiles);
        snapshot.map_tiles(|t| t.follow(&tiles))?;
        Ok(snapshot)
    }

    fn restore(self, app: &mut App) -> Result<()> {
        plotter::validate_recovery(&self.queue)?;
        if !self.drafts.is_empty() {
            Draft::restore(app, self.drafts)?;
        }
        app.fleet.batches.extend(self.queue);
        Ok(())
    }

    fn map_images(
        &mut self,
        mut map: impl FnMut(&Arc<crate::picture::Picture>) -> Result<Arc<crate::picture::Picture>>,
    ) -> Result<()> {
        let has = |list: &[Shape]| list.iter().any(|s| s.raster.is_some());
        self.docs(
            |doc| has(&doc.shapes) || others(doc).any(|s| has(&s.shapes)),
            |doc| {
                let mut visit = |list: &mut Vec<Shape>| -> Result<()> {
                    for image in list.iter_mut().filter_map(|s| s.raster.as_mut()) {
                        *image = map(image)?;
                    }
                    Ok(())
                };
                visit(&mut doc.shapes)?;
                for sheet in doc.boards.list.iter_mut().filter_map(|b| b.sheet.as_mut()) {
                    if has(&sheet.shapes) {
                        visit(&mut Arc::make_mut(sheet).shapes)?;
                    }
                }
                Ok(())
            },
        )
    }
    fn map_tiles(&mut self, mut map: impl FnMut(&Arc<Tile>) -> Result<Arc<Tile>>) -> Result<()> {
        self.docs(
            |doc| doc.art.is_some() || others(doc).any(|s| s.art.is_some()),
            |doc| {
                let mut visit = |art: &mut Arc<Art>| -> Result<()> {
                    for l in &mut Arc::make_mut(art).layers {
                        l.pixels.map_tiles(&mut map)?;
                        if let Some(m) = &mut l.mask {
                            m.pixels.map_tiles(&mut map)?;
                        }
                    }
                    Ok(())
                };
                if let Some(art) = &mut doc.art {
                    visit(art)?;
                }
                for sheet in doc.boards.list.iter_mut().filter_map(|b| b.sheet.as_mut()) {
                    if sheet.art.is_some()
                        && let Some(art) = &mut Arc::make_mut(sheet).art
                    {
                        visit(art)?;
                    }
                }
                Ok(())
            },
        )
    }
    /// Passa por todo documento guardado, também os do histórico, que interessa.
    fn docs(
        &mut self,
        wanted: impl Fn(&Doc) -> bool,
        mut visit: impl FnMut(&mut Doc) -> Result<()>,
    ) -> Result<()> {
        for draft in &mut self.drafts {
            visit(&mut draft.doc)?;
            for doc in draft.undo.iter_mut().chain(&mut draft.redo) {
                if wanted(doc) {
                    visit(Arc::make_mut(doc))?;
                }
            }
        }
        for batch in &mut self.queue {
            visit(&mut batch.doc)?;
        }
        Ok(())
    }

    fn persist(mut self, path: &std::path::Path) -> Result<()> {
        use std::io::{BufWriter, Write};
        if self.drafts.is_empty() && self.queue.is_empty() {
            if path.exists() {
                fs::remove_file(path)?;
            }
            return Ok(());
        }
        // Every edit shares the original Arc. Keep it alive in the table until
        // serialization completes so its address cannot be reused for a new image.
        let mut ids = std::collections::HashMap::new();
        let mut images = Vec::new();
        self.map_images(|data| {
            let id = ids.entry(Arc::as_ptr(data)).or_insert_with(|| {
                images.push(data.clone());
                Arc::new(crate::picture::Picture::from_code(format!(
                    "@{}",
                    images.len() - 1
                )))
            });
            Ok(id.clone())
        })?;
        self.images = images;
        let mut ids = std::collections::HashMap::new();
        let mut tiles = Vec::new();
        self.map_tiles(|t| {
            let id = ids.entry(Arc::as_ptr(t)).or_insert_with(|| {
                tiles.push(t.clone());
                Tile::pointer(tiles.len() - 1)
            });
            Ok(id.clone())
        })?;
        self.tiles = tiles;
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("Pasta inválida")?)?;
        {
            let mut writer = BufWriter::new(&mut tmp);
            serde_json::to_writer(&mut writer, &self)?;
            writer.flush()?;
        }
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}

impl Draft {
    fn capture(app: &App) -> Vec<Self> {
        let mut result = Vec::new();
        let mut inactive = app.workspace.tabs.iter();
        for index in 0..=app.workspace.tabs.len() {
            let active = index == app.workspace.current;
            let (doc, saved, zoom, pan, turns, layer, setup, undo, redo) = if active {
                (
                    &app.doc,
                    &app.saved,
                    app.zoom,
                    app.pan,
                    app.desktop.view_turns,
                    app.layer,
                    &app.fleet.setup,
                    &app.undo,
                    &app.redo,
                )
            } else {
                let tab = inactive.next().unwrap();
                (
                    &tab.doc,
                    &tab.saved,
                    tab.zoom,
                    tab.pan,
                    tab.view_turns,
                    tab.layer,
                    &tab.setup,
                    &tab.undo,
                    &tab.redo,
                )
            };
            if doc != saved {
                result.push(Self {
                    doc: doc.clone(),
                    zoom,
                    pan: [pan.x, pan.y],
                    turns,
                    layer,
                    setup: setup.clone(),
                    undo: undo.clone(),
                    redo: redo.clone(),
                    active,
                    name: if active {
                        app.document_name()
                    } else {
                        app.workspace.tabs[if index > app.workspace.current {
                            index - 1
                        } else {
                            index
                        }]
                        .name()
                    },
                });
            }
        }
        result
    }

    fn restore(app: &mut App, drafts: Vec<Self>) -> Result<()> {
        for d in &drafts {
            d.doc.validate()?;
            for previous in d.undo.iter().chain(&d.redo) {
                previous.validate()?;
            }
            ensure!(
                (0.15..=24.).contains(&d.zoom) && d.pan.iter().all(|v| v.is_finite()),
                "Câmera da recuperação inválida"
            );
        }
        let mut focus = None;
        for d in drafts {
            if app.pristine() {
                app.reset(d.doc, None)
            } else {
                app.new_tab(d.doc, None)
            }
            // A recovered copy always prompts for a new destination, even if the original changed.
            app.saved = Doc::default();
            if app.saved == app.doc {
                app.saved.material.push(' ');
            }
            app.import_name = d.name;
            app.undo = d.undo;
            app.redo = d.redo;
            app.zoom = d.zoom;
            app.pan = d.pan.into();
            app.desktop.view_turns = d.turns % 4;
            app.layer = d.layer;
            app.fleet.setup = d.setup;
            if d.active {
                focus = Some(app.workspace.current);
            }
        }
        if let Some(index) = focus {
            app.activate(index);
        }
        app.desktop.home = false;
        Ok(())
    }
}

pub(crate) struct Recovery {
    _lock: fs::File,
    path: PathBuf,
    checked: Instant,
    worker: Option<JoinHandle<Result<()>>>,
}

impl Recovery {
    pub(crate) fn acquire(dir: &std::path::Path, slot: u32) -> Result<Option<Self>> {
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join(format!("sessao-{slot}.lock")))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Self {
                _lock: lock,
                path: dir.join(format!("sessao-{slot}.json")),
                checked: Instant::now(),
                worker: None,
            })),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }

    fn finish(&mut self) -> Result<()> {
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("Gravação da recuperação interrompida"))??;
        }
        Ok(())
    }

    fn write(&mut self, snapshot: Snapshot) {
        let path = self.path.clone();
        self.worker = Some(std::thread::spawn(move || snapshot.persist(&path)));
    }
}

impl App {
    pub(crate) fn start_recovery(&mut self) -> Result<()> {
        self.find_recovery(false)
    }
    /// Com `asked`, mantém a sessão atual se não houver outra para recuperar.
    pub(crate) fn find_recovery(&mut self, asked: bool) -> Result<()> {
        if std::env::var_os("CISNEL_PREVIEW").is_some() {
            return Ok(());
        }
        let dir = crate::data_dir::dir()?.join("Recovery");
        fs::create_dir_all(&dir)?;
        let mut slots = fs::read_dir(&dir)?
            .filter_map(|entry| {
                let name = entry.ok()?.file_name();
                name.to_str()?
                    .strip_prefix("sessao-")?
                    .strip_suffix(".json")?
                    .parse::<u32>()
                    .ok()
            })
            .collect::<Vec<_>>();
        slots.sort_unstable();
        for slot in slots {
            let Some(session) = Recovery::acquire(&dir, slot)? else {
                continue;
            };
            if !session.path.exists() {
                continue;
            }
            let result = Snapshot::read(&session.path);
            match result {
                Ok(snapshot) => {
                    let restore=rfd::MessageDialog::new().set_title("Recuperar projetos")
                        .set_description(format!("Abas com edições pendentes • {}\nTrabalhos na fila • {}\nRecuperar agora? As abas serão abertas como cópias. Escolha Não para adiar.",snapshot.drafts.len(),snapshot.queue.len()))
                        .set_buttons(rfd::MessageButtons::YesNo).show();
                    if restore == rfd::MessageDialogResult::Yes {
                        if let Err(e) = snapshot.restore(self) {
                            self.error = Some(crate::plain::explain(&e));
                            continue;
                        }
                        if let Some(old) = self.recovery.take() {
                            // As abas atuais passam a ser guardadas na sessão recuperada.
                            let _ = fs::remove_file(&old.path);
                        }
                        self.recovery = Some(session);
                        self.message =
                            "Sessão recuperada. Confira a fila antes de enviar e salve as cópias."
                                .into();
                        return Ok(());
                    }
                }
                Err(e) => {
                    self.error = Some(format!(
                        "Recuperação preservada em {} • {e}",
                        session.path.display()
                    ))
                }
            }
        }
        if asked && self.recovery.is_some() {
            self.message = "Nenhuma outra sessão para recuperar".into();
            return Ok(());
        }
        for slot in 0..u32::MAX {
            if let Some(session) = Recovery::acquire(&dir, slot)?
                && !session.path.exists()
            {
                self.recovery = Some(session);
                return Ok(());
            }
        }
        anyhow::bail!("Sem espaço para uma sessão de recuperação")
    }

    pub(crate) fn tick_recovery(&mut self, ctx: &egui::Context) {
        let Some(session) = self.recovery.as_mut() else {
            return;
        };
        let interval = Duration::from_secs(20);
        ctx.request_repaint_after(
            interval
                .saturating_sub(session.checked.elapsed())
                .max(Duration::from_secs(1)),
        );
        if session.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            return;
        }
        if let Err(e) = session.finish() {
            self.message = format!("Falha na recuperação • {e}");
        }
        if session.checked.elapsed() < interval || self.gesture.is_some() {
            return;
        }
        session.checked = Instant::now();
        if !session.path.exists()
            && self.fleet.batches.is_empty()
            && self.doc == self.saved
            && self.workspace.tabs.iter().all(|t| t.doc == t.saved)
        {
            return;
        }
        let drafts = Snapshot::capture(self);
        self.recovery.as_mut().unwrap().write(drafts);
    }

    pub(crate) fn end_recovery(&mut self) {
        if let Some(mut session) = self.recovery.take() {
            let _ = session.finish();
            if self.confirm_exit && session.path.exists() {
                let _ = fs::remove_file(&session.path);
            }
        }
    }
}

#[test]
fn shared_raster_saved_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("imagens.json");
    let mut app = App::default();
    let mut shape = Shape::new(
        "Imagem",
        vec![
            Bounds {
                min: [0., 0.],
                max: [30., 40.],
            }
            .rect(),
        ],
        TEAL,
    );
    shape.action = Action::Print;
    shape.raster = Some(Arc::new(crate::picture::Picture::from_code(
        "AQID".repeat(262144),
    )));
    app.doc.shapes.push(shape);
    for step in 0..10 {
        app.checkpoint();
        app.doc.material = format!("Edição {step}");
    }
    app.fleet.batches.push(plotter::Batch {
        name: "Imagem".into(),
        doc: app.doc.clone(),
        setup: app.fleet.setup.clone(),
    });
    Snapshot::capture(&app).persist(&path)?;
    let bytes = fs::metadata(&path)?.len();
    println!("Recuperação com 12 referências de 1 MiB: {bytes} bytes");
    assert!(bytes < 1_200_000);
    let state = Snapshot::read(&path)?;
    let mut restored = App::default();
    state.restore(&mut restored)?;
    assert_eq!(restored.doc, app.doc);
    let data = restored.doc.shapes[0].raster.as_ref().unwrap();
    assert!(Arc::ptr_eq(
        data,
        restored.fleet.batches[0].doc.shapes[0]
            .raster
            .as_ref()
            .unwrap()
    ));
    assert!(
        restored
            .undo
            .iter()
            .all(|d| Arc::ptr_eq(data, d.shapes[0].raster.as_ref().unwrap()))
    );
    let raw = fs::read_to_string(&path)?;
    fs::write(&path, raw.replacen("\"@0\"", "\"@9\"", 1))?;
    assert!(Snapshot::read(&path).is_err());
    Ok(())
}

#[test]
fn legacy_and_queue_only() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("old.json");
    let mut app = App::default();
    app.doc.material = "Antigo".into();
    let mut legacy = serde_json::to_value(Draft::capture(&app))?;
    let obj = legacy[0].as_object_mut().unwrap();
    obj.remove("undo");
    obj.remove("redo");
    fs::write(&path, serde_json::to_vec(&legacy)?)?;
    let mut restored = App::default();
    Snapshot::read(&path)?.restore(&mut restored)?;
    assert_eq!(restored.doc.material, "Antigo");
    assert!(restored.undo.is_empty() && restored.redo.is_empty());
    let mut queue = App::default();
    queue.fleet.batches.push(plotter::Batch {
        name: "Pendente".into(),
        doc: app.doc.clone(),
        setup: app.fleet.setup.clone(),
    });
    Snapshot::capture(&queue).persist(&path)?;
    let saved = Snapshot::read(&path)?;
    assert!(saved.drafts.is_empty());
    saved.restore(&mut restored)?;
    assert_eq!(restored.fleet.batches.len(), 1);
    assert_eq!(restored.doc.material, "Antigo");
    Ok(())
}

#[test]
fn corrupt_history_restores_no_tabs() {
    let mut app = App::default();
    app.doc.material = "Primeira".into();
    app.new_design();
    app.doc.material = "Outra".into();
    let mut invalid = app.doc.clone();
    invalid.size[0] = 0.;
    app.undo.push(Arc::new(invalid));
    let mut target = App::default();
    assert!(Snapshot::capture(&app).restore(&mut target).is_err());
    assert!(target.workspace.tabs.is_empty());
    assert_eq!(target.doc, target.saved);
}

#[test]
fn recovery_after_interruption() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::default();
    app.doc.material = "Primeira".into();
    app.zoom = 2.;
    app.pan = Vec2::new(4., -17.);
    app.new_design();
    app.doc.material = "Segunda".into();
    app.activate(0);
    let mut session = Recovery::acquire(dir.path(), 0)?.unwrap();
    assert!(Recovery::acquire(dir.path(), 0)?.is_none());
    app.checkpoint();
    app.doc.material = "Alterada".into();
    app.history(true);
    app.fleet.batches.push(plotter::Batch {
        name: "Lote".into(),
        doc: app.doc.clone(),
        setup: app.fleet.setup.clone(),
    });
    session.write(Snapshot::capture(&app));
    session.finish()?;
    drop(session);
    let session = Recovery::acquire(dir.path(), 0)?.unwrap();
    let mut restored = App::default();
    Snapshot::read(&session.path)?.restore(&mut restored)?;
    assert_eq!(restored.fleet.batches[0].name, "Lote");
    restored.history(false);
    assert_eq!(restored.doc.material, "Alterada");
    restored.history(true);
    assert_eq!(restored.doc.material, "Primeira");
    assert_eq!(restored.pan, app.pan);
    assert_eq!(restored.zoom, 2.);
    assert_ne!(restored.doc, restored.saved);
    restored.activate(1);
    assert_eq!(restored.doc.material, "Segunda");
    assert!(restored.file.is_none());
    let path = session.path.clone();
    restored.recovery = Some(session);
    restored.confirm_exit = true;
    restored.end_recovery();
    assert!(!path.exists());
    Ok(())
}
#[test]
fn queued_areas_survive_a_crash_and_the_open_project_starts_without_them() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("areas.json");
    let mut app = App::default();
    let art = Bounds::between([10.; 2], [30.; 2]).rect();
    app.doc.shapes.push(Shape::new("Peça", vec![art], TEAL));
    let board = app.sheet_id();
    app.areas.open = true;
    app.sel = vec![0];
    app.add_area_here();
    app.areas.turn(board, true);
    let job = |b: &plotter::Batch| -> Result<serde_json::Value> {
        Ok(serde_json::to_value(plotter::job(&b.doc, &b.setup, true)?)?)
    };
    let setup = app.send_setup().into_owned();
    let batch = plotter::Batch {
        name: "Fila".into(),
        doc: app.doc.clone(),
        setup,
    };
    let sent = job(&batch)?;
    app.fleet.batches.push(batch);
    Snapshot::capture(&app).persist(&path)?;
    let mut back = App::default();
    Snapshot::read(&path)?.restore(&mut back)?;
    assert_eq!(back.doc.shapes.len(), 1);
    assert!(back.areas.list(board).is_empty() && !back.areas.is_on(board));
    let kept = serde_json::to_value(&back.fleet.batches[0].setup)?;
    assert_eq!(kept["areas"].as_array().map(Vec::len), Some(1));
    assert_eq!(job(&back.fleet.batches[0])?, sent);
    Ok(())
}
