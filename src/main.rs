// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod about;
mod arte;
mod background;
mod board_map;
mod boards;
mod border;
mod camera;
mod canvas;
mod check_window;
mod clip;
mod codes;
mod combine;
mod commands;
mod components;
mod convert;
mod convert_window;
mod cricut;
mod curves;
mod cut_check;
mod data;
mod data_dir;
mod dialog;
mod editing;
mod embroidery;
mod figures;
// Só o Windows usa o registro. Nos outros sistemas ficam os testes.
#[cfg_attr(not(windows), allow(dead_code))]
mod file_type;
mod finder;
mod font_maker;
mod freehand;
mod gems;
mod glass;
mod help;
mod home;
mod icons;
mod image_effects;
mod images;
mod import;
mod keys;
mod line_tools;
mod lines;
mod live;
mod logo;
mod look_bar;
mod looks;
mod marks_guard;
mod media;
mod model;
mod motion;
mod nest;
mod nest_window;
mod object_ops;
mod origin;
mod output;
mod paper;
mod pdf;
mod photo_info;
mod picture;
mod plain;
mod plotter;
mod portable_check;
mod printing;
mod production;
mod rails;
mod reshape;
mod sections;
mod send_actions;
mod send_stage;
mod settings;
mod shadow;
mod shape_lab;
mod shell;
mod silhouette;
mod sketch_fx;
mod smart_cut;
mod speed;
mod spelling;
mod stroke_mesh;
#[cfg(test)]
mod studio3_samples;
#[cfg(test)]
mod tests;
mod theme;
mod thumbs;
mod tiles;
mod typography;
mod ui;
mod update;
mod vision;
mod warp;
mod window_icon;
mod work;
mod workspace;
use anyhow::{Context, Result, ensure};
use eframe::egui::{self, Vec2};
use model::*;
use std::{fs, path::PathBuf, sync::Arc};
use ui::Check;

#[derive(Default, Clone, Copy, PartialEq)]
enum Tool {
    #[default]
    Select,
    Edit,
    Rect,
    Rounded,
    Arc,
    /// Arco por três pontos.
    ArcBend,
    Wave,
    Zigzag,
    Polyline,
    Text,
    Ellipse,
    Star,
    Polygon,
    /// Uma das outras formas prontas: `App::figure` diz qual.
    Figure,
    Line,
    Bezier,
    Pencil,
    Erase,
    Knife,
    Pan,
    ZoomBox,
    ZoomDrag,
    Smooth,
    Lasso,
    Dropper,
    Magnet,
}
#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Page,
    Grid,
    Marks,
    Paint,
    Paths,
    Image,
    Text,
    Tiles,
    Media,
    Effects,
    Rhinestones,
    Warp,
    Replicate,
    Data,
    Design,
    Layers,
    Pro,
    Utility,
    Cut,
}
enum Gesture {
    Guide(usize, Option<usize>),
    Draw(Pt, Path),
    /// Origem, peças, contornos que servem de referência ao encaixe e se falta deixar uma
    /// cópia no lugar.
    Move(Pt, Vec<Shape>, Vec<Bounds>, bool),
    Pan(egui::Pos2, egui::PointerButton),
    Zoom(egui::Pos2, egui::Rect, f32, Vec2),
    Lasso(Path),
    Select(Pt),
    Pen,
    Node(usize, usize, usize, curves::Handle),
    /// Alça do Transformar, o ponto do começo e como ele estava.
    Turn(usize, Pt, Box<arte::turn::Turn>),
    /// O ponto central, dentro destas medidas.
    Center(Bounds),
    /// Marcar os pontos de um arco.
    Stake,
    /// Alça de um arco pronto e o arco de agora.
    Bow(usize, line_tools::Arc),
    /// Linhas soltas: onde a mão começou e como cada uma era.
    Lines(Pt, Vec<(lines::LineId, curves::Contour)>),
    Resize(Bounds, usize, Vec<Shape>),
    Rotate(Pt, f64, Vec<Shape>),
    /// Ponto anterior ao arrastar a sombra viva.
    Shadow(Pt),
    /// Ponto anterior ao arrastar a forma de teste do Enviar.
    Sample(Pt),
    /// Ponto do começo, papel de antes e o que a alça muda.
    Paper(Pt, Box<paper::Paper>, paper::Grip),
}
/// O que havia em um arquivo aberto.
enum Content {
    Project(Box<Doc>),
    /// STUDIO3 com o projeto auxiliar ao lado.
    Companion(Box<Doc>),
    Art(Box<Art>),
}
struct Art {
    items: Vec<Shape>,
    names: std::collections::BTreeMap<u32, String>,
    page: Option<Pt>,
    /// Nomes dos grupos, só quando a arte ocupa uma aba nova.
    groups: arte::objects::Names,
    report: import::studio3::Report,
    /// O que o arquivo tinha e não entrou, em uma frase.
    missed: String,
}
impl Content {
    fn read(
        path: &std::path::Path,
        fonts: &resvg::usvg::Options,
        width: f64,
        color: Color,
    ) -> Result<Self> {
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if output::is_project(&ext) {
            let doc: Doc = serde_json::from_slice(&fs::read(path)?)?;
            doc.validate()?;
            return Ok(Self::Project(Box::new(doc)));
        }
        let mut art = Art {
            items: Vec::new(),
            names: Default::default(),
            page: None,
            groups: Default::default(),
            report: Default::default(),
            missed: String::new(),
        };
        if embroidery::supported(&ext) {
            art.items = embroidery::load(path)?;
        } else if ext == "studio3" {
            ensure!(fs::metadata(path)?.len() < 256_000_000, "Limite de 256 MB");
            let data = fs::read(path)?;
            if let Some(doc) = import::load_companion(path, &data) {
                return Ok(Self::Companion(Box::new(doc)));
            }
            art.page = import::studio_page(&data);
            match import::studio3::studio_read(&data, &mut art.names) {
                Ok((items, found)) => (art.items, art.report) = (items, found),
                Err(_) => {
                    let width = art.page.map_or(width, |p| p[0]) * 0.65;
                    art.items = vec![images::studio_preview(&data, width)?];
                }
            }
        } else if arte::layered::EXTS.contains(&ext.as_str()) {
            ensure!(fs::metadata(path)?.len() < 1_000_000_000, "Limite de 1 GB");
            let (doc, missed) = arte::layered::open(&fs::read(path)?, &ext)?;
            if !missed.is_empty() {
                art.missed = format!("Aberto em parte • sem par aqui: {missed}");
            }
            art.page = Some(doc.size);
            art.groups = doc.group_names;
            art.items = doc.shapes;
            for s in &mut art.items {
                s.layer = s.layer.max(1);
            }
        } else {
            (art.items, art.names) =
                import::import_with_layers(path, fonts, 0., width * 0.65, color)?;
            if matches!(ext.as_str(), "pdf" | "ai") {
                let pages = pdf::count(fs::read(path)?);
                if pages > 1 {
                    art.missed = format!(
                        "Aberta a página 1 de {pages}. Para as outras, use o Conversor de Arquivos"
                    );
                }
            }
        }
        Ok(Self::Art(Box::new(art)))
    }
}
struct App {
    update: update::Update,
    /// Ao fechar para trocar de versão, o programa abre de novo.
    restart: bool,
    work: work::Work,
    /// Vista mostrada, que alcança `zoom` e `pan` aos poucos.
    glide: canvas::Glide,
    finder: finder::Finder,
    settings: settings::Settings,
    pen: curves::Pen,
    text_style: typography::TextStyle,
    desktop: shell::Desktop,
    util: shell::utilities::State,
    /// Pasta inicial da próxima janela de salvar.
    save_dir: Option<PathBuf>,
    fx: shell::effects_panel::State,
    edit: shell::edit_sections::State,
    workspace: workspace::Workspace,
    recovery: Option<workspace::recovery::Recovery>,
    doc: Doc,
    pages: board_map::Pages,
    guard: marks_guard::Guard,
    photo: photo_info::Info,
    help: help::Help,
    /// Transformar em curso no Desenhar.
    reshape: Option<Box<reshape::Reshape>>,
    arte: arte::Studio,
    converter: convert_window::Converter,
    start: home::Start,
    nesting: nest_window::Nesting,
    checker: check_window::Checker,
    saved: Doc,
    file: Option<PathBuf>,
    /// Nome da arte importada; só vale enquanto não há projeto .cisnel.
    import_name: Option<String>,
    /// Peça tocada com Shift, que sai da seleção se não houver arraste.
    tapped: Option<usize>,
    /// Peças com imagens reduzidas, enquanto um canto é puxado com Ctrl.
    bent: Vec<Shape>,
    live: live::Live,
    stage: send_stage::Stage,
    undo: Vec<Arc<Doc>>,
    redo: Vec<Arc<Doc>>,
    /// Botão do mouse pressionado neste quadro.
    pressing: bool,
    /// O arraste em curso já tem seu ponto de desfazer.
    held: bool,
    sel: Vec<usize>,
    clipboard: Vec<Shape>,
    clip: clip::Clip,
    fonts: Arc<resvg::usvg::Options<'static>>,
    data_task: Option<data::Task>,
    tab_token: Arc<()>,
    panel: Panel,
    tool: Tool,
    gesture: Option<Gesture>,
    zoom: f32,
    pan: Vec2,
    grid: bool,
    snap: bool,
    step: f64,
    color: Color,
    text: String,
    inline: Option<canvas::Inline>,
    font_filter: String,
    font: String,
    height: f64,
    /// Corpo da letra em pontos.
    pt: f64,
    angle: f64,
    offset: f64,
    gap: f64,
    diameter: f64,
    gems: gems::Pattern,
    table: data::Table,
    /// Forma pronta da ferramenta e os valores de cada uma.
    figure: u8,
    figures: Vec<[f64; 3]>,
    cols: usize,
    rows: usize,
    media: media::Media,
    layout: tiles::Layout,
    tile: Pt,
    overlap: f64,
    threshold: f64,
    eraser: f64,
    images: images::Images,
    background: background::State,
    dpi: u32,
    message: String,
    error: Option<String>,
    preview: f32,
    layer: u32,
    ratio: bool,
    warp: f64,
    fleet: plotter::Fleet,
    /// Áreas de corte deste arquivo. Não são gravadas.
    areas: plotter::Areas,
    jobs_log: Vec<String>,
    station: String,
    materials: Vec<import::Material>,
    /// Máquina dos perfis de material. Vazio acompanha a máquina atual.
    machine: String,
    confirm_exit: bool,
    /// Laços e ganchos na tela, com a assinatura do que os gerou.
    smart: (u64, Arc<(Vec<Path>, usize)>),
}
/// Grava o desenho, ou só as peças de `sel`. Devolve o aviso de pronto.
fn export(
    doc: &Doc,
    sel: Option<&[usize]>,
    ext: &str,
    dpi: u32,
    path: &std::path::Path,
) -> Result<String> {
    let bytes = match sel {
        Some(sel) => output::encode_selection(doc, sel, ext, dpi)?,
        None => output::encode(doc, ext, dpi)?,
    };
    write_atomic(path, &bytes)?;
    if sel.is_some() {
        return Ok(format!("Seleção salva em {}", path.display()));
    }
    if ext == "studio3" {
        let aux = import::save_companion(path, &bytes, doc)
            .context("STUDIO3 salvo, falha ao gravar projeto auxiliar")?;
        return Ok(format!(
            "Arquivo STUDIO3 e projeto auxiliar salvos em {}",
            aux.display()
        ));
    }
    Ok(format!("Salvo em {}", path.display()))
}
impl Default for App {
    fn default() -> Self {
        Self {
            work: Default::default(),
            tapped: None,
            bent: vec![],
            live: Default::default(),
            stage: Default::default(),
            settings: settings::Settings::outline_defaults(),
            pen: Default::default(),
            text_style: Default::default(),
            desktop: Default::default(),
            util: Default::default(),
            save_dir: None,
            fx: Default::default(),
            edit: Default::default(),
            workspace: Default::default(),
            recovery: None,
            doc: Doc::default(),
            pages: Default::default(),
            guard: Default::default(),
            photo: Default::default(),
            arte: Default::default(),
            converter: Default::default(),
            start: Default::default(),
            nesting: Default::default(),
            checker: Default::default(),
            help: Default::default(),
            reshape: None,
            saved: Doc::default(),
            file: None,
            import_name: None,
            undo: vec![],
            redo: vec![],
            sel: vec![],
            clipboard: vec![],
            clip: Default::default(),
            fonts: Arc::new(import::fonts()),
            data_task: None,
            glide: Default::default(),
            finder: Default::default(),
            tab_token: Arc::default(),
            panel: Panel::Page,
            tool: Tool::Select,
            gesture: None,
            zoom: 1.,
            pan: Vec2::ZERO,
            grid: false,
            snap: false,
            step: 5.,
            color: [166, 63, 126],
            text: "Minha arte".into(),
            inline: None,
            font_filter: String::new(),
            font: "Arial".into(),
            height: 18.,
            pt: 72.,
            angle: 15.,
            offset: 2.,
            gap: 3.,
            diameter: 3.,
            gems: Default::default(),
            table: Default::default(),
            figure: 3,
            figures: (0..figures::KINDS.len() as u8)
                .map(figures::usual)
                .collect(),
            cols: 3,
            rows: 2,
            media: Default::default(),
            layout: Default::default(),
            tile: [210., 297.],
            overlap: 5.,
            threshold: 150.,
            eraser: 5.,
            images: Default::default(),
            background: Default::default(),
            dpi: 300,
            message: "Pronto".into(),
            error: None,
            preview: 1.,
            layer: 1,
            ratio: true,
            warp: 12.,
            fleet: Default::default(),
            jobs_log: vec![],
            station: "Mesa 1".into(),
            materials: import::materials(),
            machine: String::new(),
            confirm_exit: false,
            update: Default::default(),
            restart: false,
            smart: Default::default(),
            areas: Default::default(),
            pressing: false,
            held: false,
        }
    }
}
impl App {
    /// Guarda o documento para desfazer. Um arraste inteiro vale um passo só.
    fn checkpoint(&mut self) {
        if self.live.running() {
            return;
        }
        self.live.end();
        self.redo.clear();
        if std::mem::replace(&mut self.held, self.pressing) && self.pressing {
            return;
        }
        if self.undo.last().map(Arc::as_ref) != Some(&self.doc) {
            self.undo.push(Arc::new(self.doc.clone()));
        }
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
    }
    fn history(&mut self, back: bool) {
        if self.areas_history(back) {
            return;
        }
        self.live.end();
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let mut found = None;
        while let Some(next) = from.pop() {
            if *next != self.doc {
                to.push(Arc::new(self.doc.clone()));
                found = Some(Arc::unwrap_or_clone(next));
                break;
            }
        }
        // O passo pode ter sido em outra prancheta. A vista vai junto, sem pular.
        if let Some(doc) = found {
            if doc.board_id(doc.board()) == self.doc.board_id(self.doc.board()) {
                self.doc = doc;
            } else {
                self.outside_studio(|a| a.keep_view(|a| a.doc = doc));
            }
        }
        self.held = false;
        self.sel.clear();
        self.gesture = None;
        self.pen = Default::default();
    }
    fn chosen(&self) -> Vec<Shape> {
        self.sel
            .iter()
            .map(|&i| self.doc.shapes[i].clone())
            .collect()
    }
    /// A seleção em vetores. Uma imagem entra pelo contorno do desenho dela.
    fn chosen_drawn(&self) -> Vec<Shape> {
        self.sel
            .iter()
            .map(|&i| self.doc.shapes[i].drawn().into_owned())
            .collect()
    }
    fn bbox(&self) -> Option<Bounds> {
        bounds(self.sel.iter().map(|&i| &self.doc.shapes[i]))
    }
    fn choose(&mut self, i: usize, shift: bool) {
        let group = self.doc.shapes[i].group;
        let remove = shift && self.sel.contains(&i);
        if !shift {
            self.sel.clear()
        }
        for (j, s) in self.doc.shapes.iter().enumerate() {
            if (j == i || group != 0 && s.group == group) && !s.locked && !s.hidden {
                self.sel.retain(|&k| k != j);
                if !remove {
                    self.sel.push(j)
                }
            }
        }
        self.sel.sort_unstable();
    }
    fn all(&mut self) {
        self.sel = self
            .doc
            .shapes
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (!s.hidden && !s.locked).then_some(i))
            .collect()
    }
    fn change(&mut self, f: impl Fn(&mut Shape)) {
        if self.sel.is_empty() {
            return;
        }
        self.checkpoint();
        for &i in &self.sel {
            f(&mut self.doc.shapes[i])
        }
    }
    fn add(&mut self, mut items: Vec<Shape>, replace: bool) {
        if items.is_empty() {
            return;
        }
        self.checkpoint();
        if replace {
            self.remove_selected()
        }
        let start = self.doc.shapes.len();
        for s in &mut items {
            s.layer = self.layer
        }
        self.doc.shapes.extend(items);
        self.sel = (start..self.doc.shapes.len()).collect();
        self.tool = Tool::Select;
        self.message = ui::count(self.sel.len(), "peça adicionada", "peças adicionadas");
    }
    fn remove_selected(&mut self) {
        self.sel.sort_unstable();
        self.sel.dedup();
        for i in self.sel.drain(..).rev() {
            self.doc.shapes.remove(i);
        }
    }
    fn delete(&mut self) {
        if !self.sel.is_empty() {
            self.checkpoint();
            self.remove_selected()
        }
    }
    fn available_groups(&self) -> impl Iterator<Item = u32> + use<> {
        let used = self
            .doc
            .shapes
            .iter()
            .map(|s| s.group)
            .collect::<std::collections::BTreeSet<_>>();
        (1..=u32::MAX).filter(move |id| !used.contains(id))
    }
    fn regroup(&mut self, join: bool) {
        if self.sel.is_empty() {
            return;
        }
        let mut ids = self.available_groups();
        if join {
            let first = self.doc.shapes[self.sel[0]].group;
            if self.sel.len() < 2
                || (first != 0 && self.sel.iter().all(|&i| self.doc.shapes[i].group == first))
            {
                return;
            }
            if self
                .sel
                .iter()
                .any(|&i| self.doc.shapes[i].subgroups.len() >= 63)
            {
                self.message = "Limite de 64 níveis de grupos".into();
                return;
            }
            let id = ids.next().unwrap();
            self.change(|s| {
                if s.group != 0 {
                    s.subgroups.insert(0, s.group)
                } else {
                    s.subgroups.clear()
                }
                s.group = id;
            });
        } else if self.sel.iter().any(|&i| self.doc.shapes[i].group != 0) {
            self.checkpoint();
            let mut children = std::collections::BTreeMap::new();
            for &i in &self.sel {
                let s = &mut self.doc.shapes[i];
                if s.group == 0 {
                    continue;
                }
                s.group = if s.subgroups.is_empty() {
                    0
                } else {
                    let child = s.subgroups.remove(0);
                    *children
                        .entry((s.group, child))
                        .or_insert_with(|| ids.next().unwrap())
                };
            }
            // Fora do grupo não há mais forma que mande na peça.
            for &i in &self.sel {
                let s = &mut self.doc.shapes[i];
                s.inside &= s.group != 0;
            }
        }
    }
    fn paste(&mut self, mut items: Vec<Shape>) {
        let mut ids = self.available_groups();
        let mut copies = std::collections::BTreeMap::new();
        for s in &mut items {
            s.translate([5., 5.]);
            if s.group != 0 {
                s.group = *copies.entry(s.group).or_insert_with(|| ids.next().unwrap());
            }
        }
        self.add(items, false)
    }
    fn replace(&mut self, items: Vec<Shape>) {
        self.checkpoint();
        for (&i, s) in self.sel.iter().zip(items) {
            self.doc.shapes[i] = s
        }
    }
    fn fit(&mut self) {
        self.zoom = 1.;
        self.pan = Vec2::ZERO;
        self.glide.fit = true;
    }
    fn reset(&mut self, doc: Doc, path: Option<PathBuf>) {
        self.close_studio();
        self.arte.leave_board();
        self.tab_token = Arc::default();
        self.areas = Default::default();
        self.undo.clear();
        self.redo.clear();
        self.sel.clear();
        self.gesture = None;
        self.pen = Default::default();
        self.fit();
        self.images.calibration = None;
        self.util.magnet = None;
        self.saved = doc.clone();
        self.doc = doc;
        self.file = path;
        self.import_name = None;
        self.pages.show_all = self.doc.board_count() > 1;
        self.restore_view();
        self.layer = 1;
        self.tool = Tool::Select;
        self.panel = Panel::Page;
    }
    fn discard(&self) -> bool {
        self.doc == self.saved
            || rfd::MessageDialog::new()
                .set_title("Alterações pendentes")
                .set_description("Descartar alterações deste projeto?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }
    /// Abre agora, esperando a leitura.
    fn open(&mut self, path: PathBuf) -> Result<()> {
        let content = self.reader(&path)()?;
        self.take_file(path, content)
    }
    /// Leitura do arquivo, sem tocar no programa: pode correr fora da tela.
    fn reader(&self, path: &std::path::Path) -> impl FnOnce() -> Result<Content> + Send + 'static {
        let (path, fonts) = (path.to_owned(), self.fonts.clone());
        let (width, color) = (self.doc.size[0], self.color);
        move || Content::read(&path, &fonts, width, color)
    }
    fn take_file(&mut self, path: PathBuf, content: Content) -> Result<()> {
        // Só a arte que ocupa uma aba nova dá nome a ela.
        let names_tab = self.pristine() && self.redo.is_empty();
        if names_tab {
            self.areas = Default::default();
        }
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string());
        self.desktop.home = false;
        self.workspace.library = false;
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if let Content::Project(doc) = content {
            if let Some(index) = self.other_file(&path) {
                self.activate(index)
            } else if self.file.as_ref().and_then(|p| p.canonicalize().ok())
                != Some(path.canonicalize()?)
            {
                if self.pristine() {
                    self.reset(*doc, Some(path.clone()))
                } else {
                    self.new_tab(*doc, Some(path.clone()))
                }
                self.message = "Projeto aberto".into();
            }
        } else {
            let missed;
            let (mut items, names, page, groups, report) = match content {
                Content::Project(doc) | Content::Companion(doc) => {
                    if self.pristine() {
                        self.checkpoint();
                        self.doc = *doc;
                        self.sel.clear();
                        self.fit();
                    } else {
                        self.merge_document(*doc)?;
                    }
                    self.message = "STUDIO3 restaurado com projeto auxiliar".into();
                    if names_tab {
                        self.import_name = stem;
                    }
                    self.remember_file(&path);
                    return Ok(());
                }
                Content::Art(art) => {
                    missed = art.missed;
                    (art.items, art.names, art.page, art.groups, art.report)
                }
            };
            let page = page.filter(|_| self.pristine());
            let max = self.doc.shapes.iter().map(|s| s.group).max().unwrap_or(0);
            for item in &mut items {
                if item.group > 0 {
                    item.group = item.group.checked_add(max).context("Grupos demais")?;
                }
            }
            if ext == "studio3" && items.is_empty() {
                self.checkpoint();
                self.sel.clear();
            }
            let threads: Vec<_> = items.iter().map(|s| s.layer).collect();
            self.add(items, false);
            for (id, name) in names {
                self.doc.layer_names.entry(id).or_insert(name);
            }
            if embroidery::supported(&ext)
                || matches!(ext.as_str(), "dxf" | "svg" | "svgz" | "studio3")
            {
                for (&i, layer) in self.sel.iter().zip(threads) {
                    self.doc.shapes[i].layer = if embroidery::supported(&ext) {
                        layer.saturating_add(self.layer.saturating_sub(1))
                    } else {
                        layer
                    };
                }
                self.panel = Panel::Layers;
                self.desktop.inspector = true;
            }
            if let Some(size) = page {
                self.doc.group_names = groups;
                self.doc.size = size;
                self.fit()
            }
            if ext == "studio3" {
                let preview = |i: &usize| self.doc.shapes[*i].name == "Prévia STUDIO3";
                let missing = report.describe();
                self.message = if self.sel.is_empty() {
                    "STUDIO3 • página vazia".into()
                } else if self.sel.len() == 1 && self.sel.iter().any(preview) {
                    "STUDIO3 • só a imagem da prévia, sem os contornos".into()
                } else if missing.is_empty() {
                    let check = if report.redrawn > 0 {
                        "efeitos refeitos, confira as linhas"
                    } else {
                        "confira a escala antes do corte"
                    };
                    format!("STUDIO3 aberto com {} peças • {check}", self.sel.len())
                } else {
                    format!("STUDIO3 aberto em parte • {missing}")
                };
            }
            if !missed.is_empty() {
                self.message = missed;
            }
            if names_tab {
                self.import_name = stem;
            }
        }
        self.workspace.library = false;
        self.remember_file(&path);
        Ok(())
    }
    fn browse(&mut self) -> Result<()> {
        self.pick(false)
    }
    fn pick(&mut self, merge: bool) -> Result<()> {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Projetos e arte", import::ART)
            .pick_file()
        {
            self.load_later(path, merge)?
        }
        Ok(())
    }
    fn merge_document(&mut self, doc: Doc) -> Result<()> {
        doc.validate()?;
        // A prancheta ativa entra nesta página. As outras, e a que tem camadas, vêm inteiras.
        let whole = |i: usize| i != doc.board();
        let rest: Vec<_> = (0..doc.board_count())
            .filter(|&i| whole(i))
            .map(|i| (doc.board_sheet(i), doc.board_name(i)))
            .collect();
        let doc = doc.settled().into_owned();
        let max = self.doc.shapes.iter().map(|s| s.group).max().unwrap_or(0);
        let mut items = doc.shapes;
        for s in &mut items {
            if s.group > 0 {
                s.group = s.group.checked_add(max).context("Grupos demais")?;
            }
        }
        if !items.is_empty() || !doc.layer_names.is_empty() {
            self.checkpoint();
            for (id, name) in doc.layer_names {
                self.doc.layer_names.entry(id).or_insert(name);
            }
            let start = self.doc.shapes.len();
            self.doc.shapes.extend(items);
            self.sel = (start..self.doc.shapes.len())
                .filter(|&i| !self.doc.shapes[i].locked && !self.doc.shapes[i].hidden)
                .collect();
        }
        if !rest.is_empty() {
            self.checkpoint();
            for (sheet, name) in rest {
                self.doc.add_board(sheet, name)?;
            }
        }
        self.panel = Panel::Page;
        self.workspace.library = false;
        self.desktop.home = false;
        Ok(())
    }
    #[cfg(test)]
    fn load_art(&mut self, path: PathBuf, merge: bool) -> Result<()> {
        let content = self.reader(&path)()?;
        self.take_art(path, merge, content)
    }
    /// Abre sem parar a janela.
    fn load_later(&mut self, path: PathBuf, merge: bool) -> Result<()> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let label = format!("Abrindo {name}");
        if self.work.doing(&label) {
            return Ok(());
        }
        let (read, tab) = (self.reader(&path), self.tab_token.clone());
        self.work(&label, move || {
            let content = read()?;
            Ok(Box::new(move |a: &mut App| {
                // Quem mudou de aba nesse meio tempo recebe a arte em uma aba só dela.
                let merge = merge && Arc::ptr_eq(&tab, &a.tab_token);
                a.take_art(path, merge, content)
            }))
        })
    }
    fn take_art(&mut self, path: PathBuf, merge: bool, content: Content) -> Result<()> {
        let project = matches!(content, Content::Project(_));
        let content = match content {
            Content::Project(doc) if merge => return self.merge_document(*doc),
            other => other,
        };
        let create = !project
            && !merge
            && (self.file.is_some()
                || !self.pristine()
                || !self.undo.is_empty()
                || !self.redo.is_empty());
        let previous = self.workspace.current;
        let name = self.import_name.clone();
        if create {
            self.new_tab(Doc::default(), None);
        }
        let result = self.take_file(path, content);
        if create && result.is_err() {
            self.close_tab();
            self.activate(previous);
        } else if merge {
            // Mesclar não renomeia o desenho que recebe a arte.
            self.import_name = name;
        }
        result
    }
    fn save(&mut self, ext: &str, ask: bool) -> Result<()> {
        self.export_file(ext, ask, false)
    }
    fn export_file(&mut self, ext: &str, ask: bool, only_selected: bool) -> Result<()> {
        let project = output::is_project(ext);
        if ext == "pdf" && !only_selected && self.marks_stop(marks_guard::Next::Pdf) {
            return Ok(());
        }
        let file = if ask || only_selected || !project || self.file.is_none() {
            let dialog = rfd::FileDialog::new();
            let mut dialog = if project {
                dialog.add_filter(
                    "Projeto Cisnel",
                    &[
                        output::PROJECT_EXT,
                        output::OLD_PROJECT_EXTS[0],
                        output::OLD_PROJECT_EXTS[1],
                    ],
                )
            } else {
                dialog.add_filter(ext.to_uppercase(), &[ext])
            }
            .set_file_name(format!("{}.{ext}", self.title()));
            if let Some(dir) = self.save_dir.take() {
                dialog = dialog.set_directory(dir);
            }
            dialog.save_file()
        } else {
            self.file.clone()
        };
        match file {
            // Projeto e ZIP são gravados na hora. O resto pode levar segundos.
            Some(path) if !project && ext != "zip" => self.export_later(path, ext, only_selected),
            Some(path) => self.export_to(path, ext, only_selected),
            None => Ok(()),
        }
    }
    /// Confere o nome escolhido e completa a extensão.
    fn export_path(&self, mut path: PathBuf, ext: &str) -> Result<PathBuf> {
        let project = output::is_project(ext);
        if path.extension().is_none() {
            path.set_extension(ext);
        }
        let chosen = path.extension().unwrap_or_default().to_string_lossy();
        ensure!(
            chosen.eq_ignore_ascii_case(ext) || project && output::is_project(&chosen),
            "Use a extensão .{ext}"
        );
        ensure!(
            self.other_file(&path).is_none(),
            "Este projeto está aberto em outra aba"
        );
        Ok(path)
    }
    /// Exporta sem parar a janela.
    fn export_later(&mut self, path: PathBuf, ext: &str, only_selected: bool) -> Result<()> {
        let path = self.export_path(path, ext)?;
        let (doc, dpi, ext) = (self.doc.clone(), self.dpi, ext.to_owned());
        let sel = only_selected.then(|| self.sel.clone());
        self.work(&format!("Exportando {}", ext.to_uppercase()), move || {
            let message = export(&doc, sel.as_deref(), &ext, dpi, &path)?;
            Ok(Box::new(move |a: &mut App| {
                a.message = message;
                Ok(())
            }))
        })
    }
    fn export_to(&mut self, path: PathBuf, ext: &str, only_selected: bool) -> Result<()> {
        let path = self.export_path(path, ext)?;
        if ext == "zip" && !only_selected {
            let bytes = self.layout.archive(&self.doc, self.tile, self.overlap)?;
            write_atomic(&path, &bytes)?;
            self.message = format!("Salvo em {}", path.display());
            return Ok(());
        }
        let sel = only_selected.then_some(&self.sel[..]);
        self.message = export(&self.doc, sel, ext, self.dpi, &path)?;
        if output::is_project(ext) && !only_selected {
            self.remember_file(&path);
            self.file = Some(path);
            self.saved = self.doc.clone()
        }
        Ok(())
    }
    fn title(&self) -> String {
        self.document_name().unwrap_or("Sem título".into())
    }
    fn document_name(&self) -> Option<String> {
        self.file
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .or_else(|| self.import_name.clone())
    }
    fn run(&mut self, action: impl FnOnce(&mut Self) -> Result<()>) {
        if let Err(e) = action(self) {
            self.error = Some(plain::explain(&e))
        }
    }
    fn resize(&mut self, b: Bounds, size: Pt) {
        let old = b.size();
        self.change(|s| {
            s.transform(|p| {
                std::array::from_fn(|i| {
                    if old[i] < 1e-7 {
                        p[i]
                    } else {
                        b.min[i] + (p[i] - b.min[i]) * size[i] / old[i]
                    }
                })
            })
        });
    }
    fn repeat(&mut self, b: Bounds) -> Result<()> {
        let mut copies = vec![];
        let [w, h] = b.size();
        ensure!(
            self.cols * self.rows * self.sel.len() <= 5000,
            "Limite de 5.000 peças"
        );
        let mut ids = self.available_groups();
        for x in 0..self.cols {
            for y in 0..self.rows {
                if x + y == 0 {
                    continue;
                }
                let mut map = std::collections::BTreeMap::new();
                for mut s in self.chosen() {
                    s.translate([x as f64 * (w + self.gap), y as f64 * (h + self.gap)]);
                    if s.group != 0 {
                        s.group = *map.entry(s.group).or_insert_with(|| ids.next().unwrap());
                    }
                    copies.push(s)
                }
            }
        }
        self.add(copies, false);
        Ok(())
    }
}
fn main() -> eframe::Result {
    if let Some(code) = file_type::asked(std::env::args_os().nth(1).as_deref()) {
        std::process::exit(code);
    }
    let runtime = components::Session;
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--verificar-portatil")) {
        let result = portable_check::verify();
        let log = std::env::temp_dir().join(format!("Cisnel-{}.log", std::process::id()));
        let report = match &result {
            Ok(()) => "OK".to_owned(),
            Err(e) => crate::plain::explain(e),
        };
        if let Ok(mut file) = fs::File::create_new(log) {
            let _ = std::io::Write::write_all(&mut file, report.as_bytes());
        }
        drop(runtime);
        std::process::exit(i32::from(result.is_err()));
    }
    let mut app = App::default();
    app.bring_old_data();
    app.restore_preferences();
    #[cfg(feature = "ui-preview")]
    if let Ok(size) = std::env::var("CISNEL_PREVIEW")
        && let Some([w, h]) = match size.as_str() {
            "1366x768" => Some([1366., 768.]),
            "1920x1080" => Some([1920., 1080.]),
            _ => None,
        }
    {
        app.settings.window_size = Some([w, h]);
        app.settings.maximized = Some(false);
    }
    let mut viewport = egui::ViewportBuilder::default().with_icon(window_icon::mark());
    if let Some(size) = app.settings.window_size {
        viewport = viewport.with_inner_size(size);
    }
    if let Some(position) = app.settings.window_position {
        viewport = viewport.with_position(position);
    }
    let opts = eframe::NativeOptions {
        viewport: viewport
            .with_maximized(app.settings.maximized.unwrap_or(true))
            .with_min_inner_size([780., 480.]),
        ..Default::default()
    };
    let closed = eframe::run_native(
        "Cisnel",
        opts,
        Box::new(move |cc| {
            ui::style(&cc.egui_ctx);
            std::thread::spawn(shell::figures_panel::warm);
            app.reset(app.blank_doc(), None);
            app.desktop.home = std::env::var_os("CISNEL_PREVIEW").is_none();
            if let Some(c) = app.settings.default_color {
                app.color = c;
            }
            if let Some(file) = std::env::args_os().nth(1) {
                app.run(|a| a.open(file.into()));
            }
            app.run(App::start_recovery);
            app.greet_projects();
            app.greet_updates(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    );
    drop(runtime);
    update::finish();
    closed
}
fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("Pasta inválida")?)?;
    std::io::Write::write_all(&mut tmp, bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

#[test]
fn custom_print_registration() -> Result<()> {
    let mut d = Doc {
        size: [210., 297.],
        marks: true,
        ..Default::default()
    };
    d.registration_settings.inset = [11., 12., 13., 14.];
    d.registration_settings.length = 16.;
    d.registration_settings.width = 0.6;
    let marks = d.registration();
    assert_eq!(
        marks[0].paths[0],
        vec![[181., 12.], [197., 12.], [197., 28.]]
    );
    assert_eq!(marks[0].paths[1][1], [11., 283.]);
    assert_eq!(marks[1].bbox().min, [11., 12.]);
    assert!(output::cut_paths(&d).is_empty());
    assert!(output::svg(&d).contains("stroke-width=\"0.6\""));
    #[cfg(windows)]
    assert!(printing::print_page(&d, 72, None, true)?);
    d.registration_settings.inset = [110.; 4];
    assert!(output::encode(&d, "png", 72).is_err());
    assert!(output::encode(&d, output::PROJECT_EXT, 72).is_ok());
    Ok(())
}

#[test]
fn bleed_follows_the_outer_color_of_shapes_and_links() -> Result<()> {
    let square = |a: f64, b: f64, color: Color, fill: bool| {
        let mut s = Shape::new("R", vec![Bounds::between([a; 2], [b; 2]).rect()], color);
        s.fill = fill;
        s
    };
    let (red, blue, green) = ([255, 0, 0], [0, 0, 255], [0, 200, 0]);
    let mut doc = Doc {
        size: [50., 50.],
        bleed: Some(2.),
        ..Default::default()
    };
    let at = |doc: &Doc, mm: f64| -> Result<[u8; 4]> {
        let img = image::load_from_memory(&output::encode(&doc.for_print(), "png", 254)?)?;
        Ok(img.to_rgba8().get_pixel((mm * 10.) as u32, 250).0)
    };
    // Forma pintada com contorno: por fora sai a cor do contorno, e nunca a de dentro.
    let mut s = square(20., 30., red, true);
    s.appearance.edge = Some(blue);
    s.appearance.width = 1.;
    // Com um papel de fundo vale o mesmo, que é o caso da imagem vinculada a uma forma.
    let mut linked = s.clone();
    linked.paper = Some(Arc::new(paper::Paper::pattern(0, green, green, s.bbox())?));
    for piece in [s.clone(), linked.clone()] {
        doc.shapes = vec![piece];
        assert_eq!(at(&doc, 18.5)?, [0, 0, 255, 255]);
        assert_eq!(at(&doc, 17.5)?[3], 0);
        assert_eq!(output::cut_paths(&doc).len(), 1);
    }
    linked.appearance.edge = None;
    doc.shapes = vec![linked];
    assert_eq!(at(&doc, 18.5)?, [0, 200, 0, 255]);
    // Forma vazia: um contorno desenhado cresce só para fora, e a linha fina de corte não.
    let mut ring = square(20., 30., red, false);
    ring.appearance.width = 1.;
    doc.shapes = vec![ring.clone()];
    assert_eq!(at(&doc, 18.5)?, [255, 0, 0, 255]);
    assert_eq!(at(&doc, 25.)?[3], 0);
    ring.appearance.width = 0.2;
    doc.shapes = vec![ring];
    assert!(doc.bleed_shapes().is_empty());
    // O que está vinculado dentro de uma forma pintada não sai por fora dela.
    let mut host = square(20., 30., red, true);
    host.group = 1;
    let mut item = square(20.5, 29.5, green, true);
    (item.group, item.inside) = (1, true);
    doc.shapes = vec![host, item];
    let bled = doc.bleed_shapes();
    assert_eq!((bled.len(), bled[0].0), (1, 0));
    // Sem a opção, as formas ficam de fora. Os ajustes continuam com a sangria desligada.
    doc.bleed_keep = Bleed {
        width: 2.,
        shapes: false,
    };
    assert!(doc.bleed_shapes().is_empty());
    doc.bleed = None;
    let back: Doc = serde_json::from_str(&serde_json::to_string(&doc)?)?;
    assert_eq!((back.bleed, back.bleed_keep), (None, doc.bleed_keep));
    assert!(back == doc);
    Ok(())
}

#[test]
fn bleed_grows_the_print_and_keeps_the_cut() -> Result<()> {
    let mut doc = Doc {
        size: [50., 50.],
        ..Default::default()
    };
    let mut s = Shape::new(
        "R",
        vec![Bounds::between([20.; 2], [30.; 2]).rect()],
        [255, 0, 0],
    );
    s.fill = true;
    doc.shapes.push(s);
    let old = serde_json::to_string(&doc)?;
    assert!(!old.contains("bleed"));
    let pixel = |doc: &Doc, mm: f64| -> Result<[u8; 4]> {
        let img = image::load_from_memory(&output::encode(&doc.for_print(), "png", 254)?)?;
        Ok(img.to_rgba8().get_pixel((mm * 10.) as u32, 250).0)
    };
    assert_ne!(pixel(&doc, 19.)?[..3], [255, 0, 0]);
    doc.bleed = Some(1.27);
    assert_eq!(pixel(&doc, 19.)?, [255, 0, 0, 255]);
    assert_ne!(pixel(&doc, 18.5)?, [255, 0, 0, 255]);
    let cut = output::cut_paths(&doc);
    assert_eq!((cut.len(), doc.shapes[0].bbox().size()), (1, [10., 10.]));
    let back: Doc = serde_json::from_str(&serde_json::to_string(&doc)?)?;
    assert!(back == doc);
    Ok(())
}
