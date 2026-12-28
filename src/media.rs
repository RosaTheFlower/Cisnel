// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::shell::edit_sections::{bar, entry, icon_tile, push, share};
use crate::ui::{heading, note, num};

#[derive(Clone, PartialEq)]
struct Options {
    size: Pt,
    gap: f64,
    margin: f64,
    cols: usize,
    rows: usize,
    pack: bool,
    nest: NestOptions,
    gap_y: f64,
    selection: bool,
    inside: bool,
    border: bool,
    weed: f64,
    local_cuts: bool,
    horizontal: bool,
    vertical: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            size: [304.8; 2],
            gap: 2.,
            margin: 5.,
            cols: 1,
            rows: 1,
            pack: false,
            nest: Default::default(),
            gap_y: 2.,
            selection: false,
            inside: false,
            border: false,
            weed: 2.,
            local_cuts: true,
            horizontal: false,
            vertical: false,
        }
    }
}
#[derive(Default)]
pub struct Media {
    pub split: bool,
    pub tiled: bool,
    pub zoom: f32,
    pub pan: Vec2,
    opts: Options,
    panels: Option<(tiles::Layout, Pt, f64)>,
    draft: Option<(Options, Doc, Vec<usize>, Option<Doc>)>,
    cache: Option<(Options, Doc, Vec<usize>, Result<Doc>)>,
}

// Subdivide only along clear corridors. A local cut always ends on an earlier
// cut or the outer frame, never on the artwork.
fn weed_grid(
    shapes: &[Shape],
    edge: Bounds,
    axes: [bool; 2],
    local: bool,
    lines: &mut Vec<Path>,
) -> Result<()> {
    let mut boxes = Vec::new();
    for s in shapes {
        if local {
            for path in s.art_paths().iter() {
                if let Some(&point) = path.first() {
                    let mut b = Bounds {
                        min: point,
                        max: point,
                    };
                    for p in path {
                        for (k, &v) in p.iter().enumerate() {
                            b.min[k] = b.min[k].min(v);
                            b.max[k] = b.max[k].max(v);
                        }
                    }
                    boxes.push(b);
                }
            }
        } else {
            boxes.push(s.bbox());
        }
    }
    ensure!(
        boxes.len() <= 20000,
        "Reduza o número de contornos para a depilação interna."
    );
    let mut pending = vec![(edge, boxes)];
    while let Some((frame, mut pieces)) = pending.pop() {
        if pieces.len() < 2 {
            continue;
        }
        let mut gaps = [vec![], vec![]];
        for axis in 0..2 {
            if !axes[axis] {
                continue;
            }
            pieces.sort_by(|a, b| a.min[axis].total_cmp(&b.min[axis]));
            let mut end = pieces[0].max[axis];
            for b in &pieces {
                if b.min[axis] - end > 1e-6 {
                    let mid = (end + b.min[axis]) * 0.5;
                    gaps[axis].push(mid);
                    let mut a = frame.min;
                    let mut z = frame.max;
                    a[axis] = mid;
                    z[axis] = mid;
                    lines.push(vec![a, z]);
                }
                end = end.max(b.max[axis]);
            }
        }
        if !local || gaps.iter().all(Vec::is_empty) {
            continue;
        }
        let mut groups = std::collections::BTreeMap::<[usize; 2], Vec<Bounds>>::new();
        for b in pieces {
            let key = std::array::from_fn(|i| gaps[i].partition_point(|&v| v < b.min[i]));
            groups.entry(key).or_default().push(b);
        }
        for (key, group) in groups {
            if group.len() < 2 {
                continue;
            }
            let mut cell = frame;
            for i in 0..2 {
                if key[i] > 0 {
                    cell.min[i] = gaps[i][key[i] - 1];
                }
                if let Some(&v) = gaps[i].get(key[i]) {
                    cell.max[i] = v;
                }
            }
            pending.push((cell, group));
        }
    }
    Ok(())
}

impl Options {
    fn source<'a>(&self, doc: &'a Doc, sel: &[usize]) -> Vec<&'a Shape> {
        doc.shapes
            .iter()
            .enumerate()
            .filter(|(i, s)| !s.hidden && (!self.selection || sel.contains(i)))
            .filter(|(_, s)| {
                !self.inside || {
                    let b = s.bbox();
                    (0..2).all(|i| b.min[i] >= 0. && b.max[i] <= self.size[i])
                }
            })
            .map(|(_, s)| s)
            .collect()
    }
    fn fit_matrix(&mut self, doc: &Doc, sel: &[usize], fill: bool) -> Result<()> {
        let source = self.source(doc, sel);
        let b = bounds(source.iter().copied()).context("Inclua pelo menos uma peça visível.")?;
        let points: usize = source.iter().flat_map(|s| &s.paths).map(Vec::len).sum();
        let capacity = (2000 / source.len()).min(2_000_000 / points.max(1));
        ensure!(
            capacity > 0,
            "Simplifique os caminhos antes de criar a matriz."
        );
        let mut counts = if fill {
            [100; 2]
        } else {
            [self.cols, self.rows]
        };
        for (i, spacing) in [self.gap, self.gap_y].into_iter().enumerate() {
            let available = self.size[i] - 2. * self.margin;
            let length = b.size()[i];
            ensure!(
                available + 1e-6 >= length,
                "Uma cópia não cabe na folha com essas margens."
            );
            let stride = length + spacing;
            let limit = if stride <= 0. {
                1
            } else {
                ((available + spacing + 1e-6) / stride).floor() as usize
            };
            counts[i] = counts[i].min(limit);
        }
        counts[0] = counts[0].min(capacity);
        counts[1] = counts[1].min(capacity / counts[0]);
        [self.cols, self.rows] = counts;
        Ok(())
    }
    /// As cópias no lugar, mesmo que não caibam na folha.
    fn assemble(&self, doc: &Doc, sel: &[usize]) -> Result<Doc> {
        // A arte da prancheta entra como mais uma imagem, embaixo das peças.
        let whole = doc.with_art();
        let shift: Vec<_> = sel
            .iter()
            .map(|i| i + whole.shapes.len() - doc.shapes.len())
            .collect();
        let (doc, sel) = (&*whole, &shift[..]);
        let source = self.source(doc, sel);
        let b = bounds(source.iter().copied()).context("Inclua pelo menos uma peça visível.")?;
        let copies = self.cols * self.rows;
        ensure!(
            source.len() * copies <= 2000,
            "Limite de 2.000 objetos na prévia"
        );
        let points: usize = source.iter().flat_map(|s| &s.paths).map(Vec::len).sum();
        ensure!(
            points * copies <= 2_000_000,
            "Reduza as cópias ou simplifique os caminhos."
        );
        let mut out = Doc {
            size: self.size,
            shapes: vec![],
            marks: false,
            boards: Default::default(),
            ..doc.clone()
        };
        let mut id = 0;
        for row in 0..self.rows {
            for col in 0..self.cols {
                let mut groups = std::collections::BTreeMap::new();
                for &s in &source {
                    let mut item = s.clone();
                    if item.group != 0 {
                        item.group = *groups.entry(item.group).or_insert_with(|| {
                            id += 1;
                            id
                        });
                    }
                    if !self.pack {
                        item.translate(std::array::from_fn(|i| {
                            self.margin - b.min[i]
                                + [col, row][i] as f64 * (b.size()[i] + [self.gap, self.gap_y][i])
                        }));
                    }
                    out.shapes.push(item);
                }
            }
        }
        Ok(out)
    }
    /// A montagem conferida, com encaixe, limites da folha e depilação.
    fn layout(&self, doc: &Doc, sel: &[usize]) -> Result<Doc> {
        let mut out = self.assemble(doc, sel)?;
        if self.pack {
            let page = self.size.map(|x| x - 2. * (self.margin - self.gap));
            arrange_options(&mut out.shapes, page, self.gap, &self.nest)?;
            for s in &mut out.shapes {
                s.translate([self.margin - self.gap; 2]);
            }
        }
        let ext = bounds(&out.shapes).context("Sem geometria")?;
        ensure!(
            (0..2).all(|i| ext.min[i] >= self.margin - 1e-6
                && ext.max[i] <= self.size[i] - self.margin + 1e-6),
            "Falta espaço na folha. Reduza as cópias ou aumente a folha."
        );
        if self.border || self.horizontal || self.vertical {
            let edge = ext.pad(self.weed);
            ensure!(
                (0..2).all(|a| edge.min[a] >= -1e-6 && edge.max[a] <= self.size[a] + 1e-6),
                "Aumente a margem da folha para acomodar a depilação."
            );
            let mut lines = vec![];
            if self.border {
                lines.push(edge.rect());
            }
            weed_grid(
                &out.shapes,
                edge,
                [self.vertical, self.horizontal],
                self.local_cuts,
                &mut lines,
            )?;
            if !lines.is_empty() {
                let mut cut = Shape::new("Depilação", lines, [0, 153, 230]);
                cut.fill = false;
                cut.no_print = true;
                out.shapes.push(cut);
            }
        }
        out.validate()?;
        Ok(out)
    }
}

impl App {
    pub fn media_panel(&mut self, ui: &mut egui::Ui) {
        let split = self.media.split;
        let Media {
            opts: o,
            cache,
            panels,
            tiled,
            ..
        } = &mut self.media;
        num(ui, "Largura (mm)", &mut o.size[0], 1., 10000.);
        num(ui, "Altura (mm)", &mut o.size[1], 1., 10000.);
        if bar(ui, "Usar o tamanho do desenho", true).clicked() {
            o.size = self.doc.size;
        }
        num(ui, "Margem (mm)", &mut o.margin, 0., 500.);
        if o.pack {
            num(ui, "Espaço (mm)", &mut o.gap, 0., 500.);
        } else {
            num(ui, "Espaço X (mm)", &mut o.gap, 0., 500.);
            num(ui, "Espaço Y (mm)", &mut o.gap_y, 0., 500.);
        }
        ui.check(&mut o.selection, "Somente seleção");
        ui.check(&mut o.inside, "Só peças dentro da folha");
        heading(ui, "Repetir em grade");
        entry(ui, "Colunas", &mut o.cols, 1. ..=100., "", 0);
        entry(ui, "Linhas", &mut o.rows, 1. ..=100., "", 0);
        if !o.pack {
            ui.horizontal(|ui| {
                let size = share(ui, 2, 30.);
                for (label, fill, tip) in [
                    (
                        "Limitar à folha",
                        false,
                        "Remover somente as cópias excedentes",
                    ),
                    (
                        "Encher a folha",
                        true,
                        "Calcular quantas cópias cabem na área disponível",
                    ),
                ] {
                    if push(ui, label, true, size).on_hover_text(tip).clicked()
                        && let Err(e) = o.fit_matrix(&self.doc, &self.sel, fill)
                    {
                        self.error = Some(crate::plain::explain(&e));
                    }
                }
            });
        }
        ui.check(&mut o.pack, "Encaixar peças");
        if o.pack {
            o.nest.ui(ui);
            note(
                ui,
                "Redistribui as cópias com rotação. Agrupe peças para mantê-las juntas.",
            );
        }
        ui.collapsing("Depilação automática", |ui| {
            ui.check(&mut o.border, "Borda de depilação");
            num(ui, "Margem da borda (mm)", &mut o.weed, 0.1, 100.);
            ui.check(&mut o.horizontal, "Linhas horizontais");
            ui.check(&mut o.vertical, "Linhas verticais");
            ui.check(&mut o.local_cuts, "Divisões internas entre letras e peças");
            note(
                ui,
                "Ative as duas direções para separar fileiras com espaçamentos diferentes.",
            );
        });
        if self.doc.marks {
            note(ui, "A folha nova ficará sem marcas de registro.");
        }
        if !matches!(cache,Some((prev,d,s,_)) if *prev==*o && *d==self.doc && *s==self.sel) {
            *cache = Some((
                o.clone(),
                self.doc.clone(),
                self.sel.clone(),
                o.layout(&self.doc, &self.sel),
            ));
        }
        let doc = match &cache.as_ref().unwrap().3 {
            Ok(d) => d,
            Err(e) => {
                note(ui, &e.to_string());
                return;
            }
        };
        if !split {
            let [w, h] = doc.size.map(|v| v as f32);
            let scale = (ui.available_width() / w).min(160. / h);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h) * scale, egui::Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 0., theme::CLARO.painel);
            for s in &doc.shapes {
                if tiles::paint_bitmap(&self.images, &p, s, |[x, y]| {
                    rect.min + Vec2::new(x as f32, y as f32) * scale
                }) {
                    continue;
                }
                let [r, g, b] = s.color;
                for path in &s.paths {
                    let pts = path
                        .iter()
                        .map(|&[x, y]| rect.min + Vec2::new(x as f32, y as f32) * scale)
                        .collect();
                    p.add(egui::Shape::line(
                        pts,
                        egui::Stroke::new(
                            1_f32,
                            // Cor da peça, escurecida para aparecer no papel.
                            egui::Color32::from_rgb(r.min(210), g.min(210), b.min(210)),
                        ),
                    ));
                }
            }
        }
        let copies = o.rows * o.cols;
        let count = doc.shapes.len();
        ui.label(format!(
            "{copies} {} · {count} {}",
            if copies == 1 { "cópia" } else { "cópias" },
            if count == 1 { "objeto" } else { "objetos" }
        ));
        let mut action = None;
        if split {
            ui.check(tiled, "Ativar divisão em painéis");
            if *tiled {
                note(
                    ui,
                    "Clique nas áreas numeradas para incluir ou excluir. Use Adicionar painéis à fila para preparar a sequência ou Enviar para abrir em abas.",
                );
                let (grid, size, overlap) = panels
                    .get_or_insert_with(|| (tiles::Layout::default(), self.tile, self.overlap));
                action = grid.controls(ui, doc, &self.images, size, overlap);
            } else {
                note(
                    ui,
                    "Enviar abre a composição em outra aba. O desenho original permanece aberto.",
                );
            }
        } else {
            ui.collapsing("Dividir a folha em painéis", |ui| {
                let (grid, size, overlap) = panels
                    .get_or_insert_with(|| (tiles::Layout::default(), self.tile, self.overlap));
                action = grid.controls(ui, doc, &self.images, size, overlap);
            });
        }
        if let Some(action) = action {
            let (grid, size, overlap) = panels.as_ref().unwrap();
            match action {
                tiles::TileAction::Queue => {
                    let pages = grid.named_pages(doc, *size, *overlap);
                    self.run(|a| a.enqueue_panels(pages?));
                }
                tiles::TileAction::Open => match grid.pages(doc, *size, *overlap) {
                    Ok(pages) => self.open_pages(pages),
                    Err(e) => self.error = Some(crate::plain::explain(&e)),
                },
                tiles::TileAction::Zip => {
                    if let Some(mut path) = rfd::FileDialog::new()
                        .add_filter("ZIP", &["zip"])
                        .set_file_name("folhas.zip")
                        .save_file()
                    {
                        if path.extension().is_none() {
                            path.set_extension("zip");
                        }
                        if !path
                            .extension()
                            .unwrap_or_default()
                            .eq_ignore_ascii_case("zip")
                        {
                            self.error = Some("Use a extensão .zip".into());
                            return;
                        }
                        match grid
                            .archive(doc, *size, *overlap)
                            .and_then(|data| write_atomic(&path, &data))
                        {
                            Ok(()) => self.message = format!("Salvo em {}", path.display()),
                            Err(e) => self.error = Some(crate::plain::explain(&e)),
                        }
                    }
                }
            }
            return;
        }
        if bar(ui, "Abrir a montagem em nova aba", true).clicked() {
            let layout = doc.clone();
            *cache = None;
            let setup = self.fleet.setup.clone();
            self.new_tab(self.doc.clone(), None);
            self.fleet.setup = setup;
            self.checkpoint();
            self.doc = layout;
            self.fit();
        }
    }
}

#[test]
fn media_matrix_and_pack() {
    let mut piece = Shape::new(
        "Teste",
        vec![
            Bounds {
                min: [12., 10.],
                max: [22., 20.],
            }
            .rect(),
        ],
        INK,
    );
    piece.group = 3;
    let src = Doc {
        shapes: vec![piece],
        ..Default::default()
    };
    let mut o = Options {
        cols: 2,
        rows: 2,
        size: [32.; 2],
        ..Default::default()
    };
    let d = o.layout(&src, &[]).unwrap();
    assert_eq!(d.shapes.len(), 4);
    assert_ne!(d.shapes[0].group, d.shapes[1].group);
    assert_eq!(d.shapes[3].bbox().min, [17.; 2]);
    assert_eq!(src.shapes[0].bbox().min, [12., 10.]);
    o.gap_y = 1.;
    assert_eq!(
        o.layout(&src, &[]).unwrap().shapes[3].bbox().min,
        [17., 16.]
    );
    o.gap_y = 2.;
    o.border = true;
    o.vertical = true;
    o.horizontal = true;
    o.size = [36.; 2];
    let layout = o.layout(&src, &[]).unwrap();
    let cuts = &layout.shapes[4];
    assert!(cuts.no_print);
    assert_eq!(cuts.paths.len(), 3);
    assert_eq!(cuts.paths[1], vec![[16., 3.], [16., 29.]]);
    assert_eq!(cuts.paths[2], vec![[3., 16.], [29., 16.]]);
    o.inside = true;
    o.size = [21.; 2];
    assert!(o.layout(&src, &[]).is_err());
    o = Options {
        cols: 2,
        rows: 2,
        size: [32.; 2],
        ..Default::default()
    };
    o.pack = true;
    let packed = o.layout(&src, &[]).unwrap();
    assert_eq!(packed.shapes.len(), 4);
    let panels = tiles::Layout::default()
        .pages(&packed, [16., 16.], 0.)
        .unwrap();
    assert_eq!(panels.len(), 4);
    assert!(panels.iter().all(|d| d.shapes.len() == 1));
    o.size = [20.; 2];
    assert!(o.layout(&src, &[]).is_err());
}

#[test]
fn weed_staggered_rows() -> Result<()> {
    let rect = |min, max| Bounds { min, max }.rect();
    let art = Shape::new(
        "Letras",
        vec![
            rect([0., 0.], [8., 8.]),
            rect([2., 2.], [4., 4.]),
            rect([12., 0.], [20., 8.]),
            rect([0., 12.], [20., 20.]),
        ],
        INK,
    );
    let frame = art.bbox().pad(2.);
    let mut lines = vec![];
    weed_grid(&[art], frame, [true, true], true, &mut lines)?;
    assert_eq!(
        lines,
        vec![vec![[-2., 10.], [22., 10.]], vec![[10., -2.], [10., 10.]]]
    );
    Ok(())
}

/// Aviso vermelho no meio da borda de baixo, com o motivo.
fn media_alert(p: &egui::Painter, rect: egui::Rect, problem: &str) {
    let c = theme::of(p.ctx());
    let ink = egui::Color32::WHITE;
    let wide = (rect.width() - 48.).max(120.);
    let head = p.layout(
        "Revise os ajustes no painel à direita".into(),
        theme::titulo(13.5),
        ink,
        wide,
    );
    let why = p.layout(problem.into(), egui::FontId::proportional(12.), ink, wide);
    let size = egui::vec2(
        head.size().x.max(why.size().x) + 28.,
        head.size().y + why.size().y + 20.,
    );
    let at = rect.center_bottom() - egui::vec2(size.x / 2., size.y + 16.);
    let r = egui::Rect::from_min_size(at, size);
    p.rect_filled(r, theme::RAIO, c.primaria);
    let middle = |g: &std::sync::Arc<egui::Galley>| r.center().x - g.size().x / 2.;
    let (x, y) = (middle(&head), r.top() + 9.);
    let next = y + head.size().y + 2.;
    p.galley(egui::pos2(x, y), head, ink);
    p.galley(egui::pos2(middle(&why), next), why, ink);
}
impl App {
    /// A montagem sem as conferências, para mostrar onde está o problema.
    fn media_draft(&mut self) {
        let m = &mut self.media;
        if !matches!(&m.draft, Some((o, d, s, _)) if *o == m.opts && *d == self.doc && *s == self.sel)
        {
            m.draft = Some((
                m.opts.clone(),
                self.doc.clone(),
                self.sel.clone(),
                m.opts.assemble(&self.doc, &self.sel).ok(),
            ));
        }
    }
    pub fn media_result(&mut self) -> Result<&Doc> {
        let m = &mut self.media;
        if !matches!(&m.cache,Some((o,d,s,_)) if *o==m.opts && *d==self.doc && *s==self.sel) {
            m.cache = Some((
                m.opts.clone(),
                self.doc.clone(),
                self.sel.clone(),
                m.opts.layout(&self.doc, &self.sel),
            ));
        }
        m.cache
            .as_ref()
            .unwrap()
            .3
            .as_ref()
            .map_err(|e| anyhow::anyhow!("{e}"))
    }
    pub fn prepare_media_cut(&mut self) -> Result<()> {
        let result = self.media_result()?.clone();
        ensure!(!result.shapes.is_empty(), "A folha está vazia.");
        let pages = if self.media.tiled {
            let (grid, size, overlap) = self
                .media
                .panels
                .as_ref()
                .context("Configure os painéis antes de enviar.")?;
            grid.pages(&result, *size, *overlap)?
        } else {
            vec![result]
        };
        let n = pages.len();
        self.open_pages(pages);
        if n > 1 {
            self.message = format!("{n} painéis em abas. Envie cada aba separadamente.");
        }
        self.sel = (0..self.doc.shapes.len())
            .filter(|&i| !self.doc.shapes[i].hidden && !self.doc.shapes[i].locked)
            .collect();
        self.media.split = false;
        self.fit();
        Ok(())
    }
    pub fn media_workspace(&mut self, ctx: &egui::Context) {
        let c = theme::of(ctx);
        egui::SidePanel::right("media-settings")
            .default_width(286.)
            .width_range(230.0..=400.)
            .frame(egui::Frame::new().fill(theme::faixa()).inner_margin(10))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
                ui.horizontal(|ui| {
                    let title = egui::RichText::new("Montagem da folha");
                    ui.label(title.font(theme::titulo(15.)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (icon, size) = (crate::icons::Icon::Close, egui::vec2(28., 26.));
                        if icon_tile(ui, icon, "Voltar ao desenho", true, false, size) {
                            self.desktop.inspector = false;
                            self.media.split = false;
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("media-settings-scroll")
                    .show(ui, |ui| {
                        // Folga para a barra de rolagem não cobrir os botões.
                        ui.set_max_width(ui.available_width() - 6.);
                        self.media_panel(ui);
                        crate::theme::follow_focus(ui);
                    });
            });
        if self.panel != Panel::Media || !self.media.split {
            return;
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::area()))
            .show(ctx, |ui| {
                if self.media.tiled {
                    self.tile_workspace(ui);
                    return;
                }
                ui.columns(2, |cols| {
                    if side_title(&mut cols[0], "Desenho") {
                        self.fit();
                    }
                    self.canvas(&mut cols[0]);
                    let ui = &mut cols[1];
                    if side_title(ui, "Folha montada") {
                        self.media.zoom = 1.;
                        self.media.pan = Vec2::ZERO;
                    }
                    let (response, p) =
                        ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
                    let rect = response.rect;
                    p.rect_filled(rect, 0., c.area);
                    let problem = self.media_result().err().map(|e| e.to_string());
                    if problem.is_some() {
                        self.media_draft();
                    }
                    let m = &mut self.media;
                    if m.zoom == 0. {
                        m.zoom = 1.;
                    }
                    if let Some(pointer) = response.hover_pos() {
                        crate::canvas::wheel_navigation(
                            ui,
                            pointer - rect.center(),
                            &mut m.pan,
                            &mut m.zoom,
                            self.settings.wheel_zoom,
                        );
                    }
                    if response.dragged() {
                        m.pan += response.drag_delta();
                    }
                    let made = m.cache.as_ref().and_then(|c| c.3.as_ref().ok());
                    let empty = Doc {
                        size: m.opts.size,
                        shapes: vec![],
                        ..Doc::default()
                    };
                    // Com erro, aparece a montagem como ela sairia, passando da folha.
                    let draft = m.draft.as_ref().and_then(|d| d.3.as_ref());
                    let doc = made.or(draft).unwrap_or(&empty);
                    let [w, h] = doc.size.map(|v| v as f32);
                    let k = ((rect.width() - 42.) / w)
                        .min((rect.height() - 62.) / h)
                        .max(0.001)
                        * m.zoom;
                    let page =
                        egui::Rect::from_center_size(rect.center() + m.pan, Vec2::new(w, h) * k);
                    p.rect_filled(
                        page.translate(Vec2::splat(3.)),
                        0.,
                        egui::Color32::from_black_alpha(45),
                    );
                    p.rect_filled(page, 0., theme::CLARO.painel);
                    let project = |[x, y]: Pt| page.min + Vec2::new(x as f32, y as f32) * k;
                    let clipped = p.with_clip_rect(if problem.is_some() {
                        rect
                    } else {
                        rect.intersect(page)
                    });
                    for s in doc.visible() {
                        if tiles::paint_bitmap(&self.images, &clipped, s, project) {
                            continue;
                        }
                        for path in &s.paths {
                            clipped.add(egui::Shape::line(
                                path.iter().copied().map(project).collect(),
                                egui::Stroke::new(1.25_f32, crate::ui::rgb(s.color)),
                            ));
                        }
                    }
                    p.text(
                        page.center_bottom() + Vec2::new(0., 6.),
                        egui::Align2::CENTER_TOP,
                        format!(
                            "{w:.1} × {h:.1} mm • {}",
                            crate::ui::count(doc.shapes.len(), "peça", "peças")
                        )
                        .replace('.', ","),
                        egui::FontId::proportional(12.),
                        c.tinta,
                    );
                    if let Some(problem) = problem {
                        media_alert(&p, rect, &problem);
                    }
                });
            });
    }
}
#[test]
fn production_page_preserves_design() -> Result<()> {
    let mut app = App::default();
    app.doc.shapes.push(Shape::new(
        "Original",
        vec![Bounds::between([35., 35.], [55., 55.]).rect()],
        INK,
    ));
    app.media.opts.cols = 2;
    app.media.split = true;
    assert_eq!(app.media_result()?.shapes.len(), 2);
    app.doc.shapes[0].color = TEAL;
    assert_eq!(app.media_result()?.shapes[1].color, TEAL);
    let source = app.doc.clone();
    app.prepare_media_cut()?;
    assert_eq!(app.doc.shapes.len(), 2);
    assert_eq!(app.sel.len(), 2);
    app.activate(0);
    assert_eq!(app.doc, source);
    app.media.opts.size = [5.; 2];
    assert!(app.prepare_media_cut().is_err());
    assert_eq!(app.doc, source);
    Ok(())
}

/// Título de uma das metades, com o botão de enquadrar ao lado.
fn side_title(ui: &mut egui::Ui, name: &str) -> bool {
    ui.horizontal(|ui| {
        ui.add_space(8.);
        ui.label(egui::RichText::new(name).font(theme::titulo(14.)));
        let (icon, size) = (crate::icons::Icon::Fit, egui::vec2(28., 26.));
        icon_tile(ui, icon, "Enquadrar", true, false, size)
    })
    .inner
}
fn paint_sheet(ui: &egui::Ui, doc: &Doc, images: &images::Images, b: Bounds, page: egui::Rect) {
    let p = ui.painter_at(page);
    p.rect_filled(page, 0., theme::CLARO.painel);
    let k = page.width() / b.size()[0] as f32;
    let project =
        |[x, y]: Pt| page.min + Vec2::new((x - b.min[0]) as f32, (y - b.min[1]) as f32) * k;
    for shape in doc.visible() {
        let bounds = shape.bbox();
        if (0..2).any(|a| bounds.max[a] < b.min[a] || bounds.min[a] > b.max[a]) {
            continue;
        }
        if tiles::paint_bitmap(images, &p, shape, project) {
            continue;
        }
        let color = crate::ui::rgb(shape.color.map(|v| v.min(220)));
        for path in &shape.paths {
            p.add(egui::Shape::line(
                path.iter().copied().map(project).collect(),
                egui::Stroke::new(1.25_f32, color),
            ));
        }
    }
}

impl App {
    fn tile_workspace(&mut self, ui: &mut egui::Ui) {
        if let Err(error) = self.media_result() {
            ui.label(error.to_string());
            return;
        }
        let m = &mut self.media;
        let doc = m.cache.as_ref().unwrap().3.as_ref().unwrap();
        let Some((grid, size, overlap)) = &mut m.panels else {
            return;
        };
        let frames = match grid.frames(doc.size, *size, *overlap) {
            Ok(v) => v,
            Err(e) => {
                ui.label(e.to_string());
                return;
            }
        };
        self.images.sync(ui.ctx(), doc);
        let mut clicked = None;
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            heading(ui, "Divisões");
            let (rect, r) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click());
            let [w, h] = doc.size.map(|n| n as f32);
            let scale = ((rect.width() - 32.) / w)
                .min((rect.height() - 32.) / h)
                .max(0.001);
            let page = egui::Rect::from_center_size(rect.center(), Vec2::new(w, h) * scale);
            paint_sheet(
                ui,
                doc,
                &self.images,
                Bounds::between([0.; 2], doc.size),
                page,
            );
            let p = ui.painter_at(rect);
            let project = |[x, y]: Pt| page.min + Vec2::new(x as f32, y as f32) * scale;
            for (id, b) in frames.iter().enumerate() {
                let area = egui::Rect::from_min_max(project(b.min), project(b.max));
                let off = grid.is_excluded(id);
                if r.clicked() && r.interact_pointer_pos().is_some_and(|pt| area.contains(pt)) {
                    clicked = Some(id);
                }
                let c = if off {
                    theme::CLARO.apoio
                } else {
                    theme::CLARO.primaria
                };
                p.rect_filled(
                    area,
                    0.,
                    if off {
                        egui::Color32::from_black_alpha(110)
                    } else {
                        c.gamma_multiply(0.12)
                    },
                );
                p.rect_stroke(
                    area,
                    0.,
                    egui::Stroke::new(1.5_f32, c),
                    egui::StrokeKind::Inside,
                );
                if area.width() > 22. && area.height() > 22. {
                    p.circle_filled(area.center(), 12., c);
                    p.text(
                        area.center(),
                        egui::Align2::CENTER_CENTER,
                        (id + 1).to_string(),
                        egui::FontId::proportional(12.),
                        theme::CLARO.sobre_primaria,
                    );
                }
            }
            let ui = &mut cols[1];
            let selected: Vec<_> = frames
                .iter()
                .enumerate()
                .filter(|(id, _)| !grid.is_excluded(*id))
                .collect();
            let title = format!("Folhas escolhidas • {} de {}", selected.len(), frames.len());
            heading(ui, &title);
            if selected.is_empty() {
                ui.label("Selecione uma área numerada à esquerda.");
                return;
            }
            let width = (ui.available_width() - 28.).max(10.);
            let height = (ui.available_height() * 0.46).max(110.);
            let max = selected.iter().fold([1_f32; 2], |v, (_, b)| {
                [v[0].max(b.size()[0] as f32), v[1].max(b.size()[1] as f32)]
            });
            let scale = (width / max[0]).min((height - 34.) / max[1]);
            egui::ScrollArea::vertical()
                .id_salt("media-output")
                .show_rows(ui, height, selected.len(), |ui, rows| {
                    for i in rows {
                        let (id, b) = selected[i];
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
                        let [w, h] = b.size();
                        ui.painter().text(
                            rect.center_top(),
                            egui::Align2::CENTER_TOP,
                            format!("Folha {} • {w:.1} × {h:.1} mm", id + 1),
                            egui::FontId::proportional(13.),
                            theme::t(ui).tinta,
                        );
                        let area = egui::Rect::from_center_size(
                            rect.center() + Vec2::new(0., 10.),
                            Vec2::new(w as f32, h as f32) * scale,
                        );
                        paint_sheet(ui, doc, &self.images, *b, area);
                    }
                });
        });
        if let Some(i) = clicked {
            grid.toggle(i);
            ui.ctx().request_repaint();
        }
    }
}

#[test]
fn media_cut_respects_panel_selection() -> Result<()> {
    let mut app = App::default();
    app.doc.shapes.push(Shape::new(
        "Peça",
        vec![Bounds::between([0.; 2], [80., 30.]).rect()],
        INK,
    ));
    let source = app.doc.clone();
    app.media.opts.size = [90., 40.];
    app.media.tiled = true;
    let mut grid = tiles::Layout::default();
    grid.toggle(0);
    grid.toggle(1);
    app.media.panels = Some((grid, [45., 40.], 0.));
    assert!(app.prepare_media_cut().is_err());
    assert_eq!(app.doc, source);
    app.media.panels.as_mut().unwrap().0.toggle(1);
    app.prepare_media_cut()?;
    assert_eq!(app.doc.size, [45., 40.]);
    assert_eq!(app.workspace.current, 1);
    assert!(app.doc.shapes[0].bbox().min[0].abs() < 0.001);
    app.activate(0);
    assert_eq!(app.doc, source);
    Ok(())
}

#[test]
fn limit_matrix_only_reduces_requested_counts() -> Result<()> {
    let mut doc = Doc::default();
    for size in [10., 70.] {
        doc.shapes.push(Shape::new(
            "Item",
            vec![Bounds::between([0., 0.], [size, size]).rect()],
            INK,
        ));
    }
    let mut opts = Options {
        size: [44., 35.],
        cols: 2,
        rows: 8,
        selection: true,
        gap: 2.,
        gap_y: 5.,
        border: true,
        ..Default::default()
    };
    opts.fit_matrix(&doc, &[0], false)?;
    assert_eq!([opts.cols, opts.rows], [2, 2]);
    let layout = opts.layout(&doc, &[0])?;
    assert_eq!(layout.shapes.len(), 5);
    let cut = &layout.shapes[4];
    assert!(cut.no_print && cut.color[2] > cut.color[0]);
    opts.fit_matrix(&doc, &[0], true)?;
    assert_eq!([opts.cols, opts.rows], [3, 2]);
    assert_eq!(opts.layout(&doc, &[0])?.shapes.len(), 7);
    opts.cols = 8;
    opts.rows = 1;
    opts.fit_matrix(&doc, &[0], false)?;
    assert_eq!([opts.cols, opts.rows], [3, 1]);
    assert!(opts.fit_matrix(&doc, &[1], false).is_err());
    assert_eq!([opts.cols, opts.rows], [3, 1]);
    assert_eq!(doc.shapes.len(), 2);
    Ok(())
}
