// SPDX-License-Identifier: GPL-3.0-or-later
use base64::{Engine, engine::general_purpose::STANDARD};

fn crop_raster(part: &mut Shape, frame: Bounds) -> Result<bool> {
    let b = part.bbox();
    let area = Bounds {
        min: std::array::from_fn(|i| b.min[i].max(frame.min[i])),
        max: std::array::from_fn(|i| b.max[i].min(frame.max[i])),
    };
    let [width, height] = area.size();
    if width <= 0. || height <= 0. {
        return Ok(false);
    }
    let path = &part.paths[0];
    ensure!(path.len() >= 4, "Quadro de imagem inválido");
    let [x, y] = path[0];
    let [a, b] = [path[1][0] - x, path[1][1] - y];
    let [c, d] = [path[3][0] - x, path[3][1] - y];
    let det = a * d - b * c;
    ensure!(det.abs() > 1e-12, "Imagem sem área");
    let data = STANDARD.decode(part.raster.as_ref().unwrap().as_bytes())?;
    let src = image::load_from_memory_with_format(&data, image::ImageFormat::Png)?.into_rgba8();
    let sx = src.width() as f64;
    let sy = src.height() as f64;
    // Inverse affine transform maps panel pixel centers into the original PNG.
    let nx = (width * (d * sx).hypot(b * sy) / det.abs()).round().max(1.) as u32;
    let ny = (height * (c * sx).hypot(a * sy) / det.abs())
        .round()
        .max(1.) as u32;
    ensure!(
        nx as u64 * ny as u64 <= 64000000,
        "Recorte excede 64 megapixels"
    );
    let mut visible = false;
    let out = image::RgbaImage::from_fn(nx, ny, |i, j| {
        let dx = area.min[0] - x + width * (i as f64 + 0.5) / nx as f64;
        let dy = area.min[1] - y + height * (j as f64 + 0.5) / ny as f64;
        let u = (dx * d - dy * c) / det;
        let v = (dy * a - dx * b) / det;
        if !(0.0..=1.).contains(&u) || !(0.0..=1.).contains(&v) {
            return image::Rgba([0; 4]);
        }
        let px = (u * sx - 0.5).clamp(0., sx - 1.) as f32;
        let py = (v * sy - 0.5).clamp(0., sy - 1.) as f32;
        let pixel =
            image::imageops::interpolate_bilinear(&src, px, py).unwrap_or(image::Rgba([0; 4]));
        visible |= pixel[3] > 0;
        pixel
    });
    if !visible {
        return Ok(false);
    }
    let mut png = Cursor::new(vec![]);
    out.write_to(&mut png, image::ImageFormat::Png)?;
    part.raster = Some(std::sync::Arc::new(STANDARD.encode(png.into_inner())));
    part.paths = vec![area.rect()];
    Ok(true)
}

use super::*;
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui, vec2};
use geo::{BooleanOps, LineString, MultiLineString, Polygon};
use std::{
    collections::BTreeSet,
    io::{Cursor, Write},
};

#[path = "tile_map.rs"]
mod tile_map;
#[path = "tile_order.rs"]
mod tile_order;
#[derive(Default)]
pub struct Layout {
    /// Tipo de marca da página ou, sem marcas, o da máquina escolhida.
    four: bool,
    registration: Option<Registration>,
    order: tile_order::Order,
    include_map: bool,
    manual: Option<[Vec<f64>; 2]>,
    excluded: BTreeSet<usize>,
    all_panels: bool,
    regular: bool,
    dimensions: bool,
    lock: bool,
    gap: f32,
    include_pdf: bool,
    include_png: bool,
    include_project: bool,
    png_dpi: Option<u32>,
}
fn divisions(page: Pt, size: Pt, overlap: f64) -> Result<[Vec<f64>; 2]> {
    ensure!(
        overlap >= 0. && size.iter().all(|n| n.is_finite() && *n > overlap),
        "A sobreposição precisa ser menor que cada dimensão."
    );
    let count: [usize; 2] = std::array::from_fn(|i| {
        ((page[i] - overlap) / (size[i] - overlap)).ceil().max(1.) as usize
    });
    ensure!(
        count[0].saturating_mul(count[1]) <= 400,
        "Limite de 400 painéis"
    );
    Ok(std::array::from_fn(|i| {
        let step = size[i] - overlap;
        let mut edges: Vec<_> = (0..count[i]).map(|n| n as f64 * step).collect();
        edges.push(page[i]);
        edges
    }))
}
fn move_divisions(edges: &mut [Vec<f64>; 2], indices: [Option<usize>; 2], pos: Pt) {
    for (axis, index) in indices.into_iter().enumerate() {
        let Some(i) = index else { continue };
        let points = &mut edges[axis];
        let lo = points[i - 1] + 1.;
        let hi = points[i + 1] - 1.;
        if lo < hi {
            points[i] = pos[axis].clamp(lo, hi);
        }
    }
}

#[cfg(test)]
fn clipped(doc: &Doc, frame: Bounds) -> Result<Doc> {
    Layout::default().panel(doc, frame, frame.size())
}

impl Layout {
    fn printable(&self, size: Pt) -> Result<Bounds> {
        let Some(settings) = self.registration else {
            return Ok(Bounds {
                min: [0.; 2],
                max: size,
            });
        };
        let sheet = Doc {
            size,
            marks: true,
            registration_settings: settings,
            ..Default::default()
        };
        ensure!(
            sheet.registration_valid(),
            "A folha não comporta as marcas de registro."
        );
        let bounds = sheet.registration_bounds();
        ensure!(
            bounds.size().iter().all(|v| *v > 40.),
            "A área entre marcas deve superar 40 mm em cada eixo."
        );
        // Keep the whole printed strip between the protected corner zones.
        // Symmetric side clearances also allow horizontal transfer mirroring.
        let zones = sheet.registration_zones();
        let side = settings.inset[0].max(settings.inset[2]) + 1.;
        let area = Bounds {
            min: [side, zones[0].max[1].max(zones[1].max[1]) + 1.],
            max: [size[0] - side, zones[2].min[1] - 1.],
        };
        ensure!(
            area.size().iter().all(|n| *n >= 1.),
            "Aumente a folha para reservar espaço para a arte entre as marcas."
        );
        Ok(area)
    }

    fn panel(&self, doc: &Doc, frame: Bounds, size: Pt) -> Result<Doc> {
        let area = self.printable(size)?;
        if self.registration.is_some() {
            ensure!(
                (0..2).all(|i| frame.size()[i] <= area.size()[i] + 1e-7),
                "Painel maior que a área útil entre marcas. Recalcule a grade ou ajuste as divisões."
            );
        }
        let clip = Polygon::new(LineString::from(frame.rect()), vec![]);
        let whole = doc.with_art();
        let doc = &*whole;
        let mut page = Doc {
            shapes: vec![],
            boards: Default::default(),
            ..doc.clone()
        };
        if let Some(settings) = self.registration {
            page.size = size;
            page.marks = true;
            page.registration_settings = settings;
        } else {
            page.size = frame.size();
            page.marks = false;
        }

        for s in doc.visible() {
            let b = s.bbox();
            if (0..2).any(|i| b.min[i] > frame.max[i] || b.max[i] < frame.min[i]) {
                continue;
            }
            let mut part = s.clone();
            if s.raster.is_some() {
                if !(frame.contains(b.min) && frame.contains(b.max))
                    && !crop_raster(&mut part, frame)?
                {
                    continue;
                }
            } else if !(frame.contains(b.min) && frame.contains(b.max)) {
                let filled = s.fill && s.paths.iter().all(closed);
                let exact = if !s.curves.is_empty() && (!filled || s.curves.len() == 1) {
                    s.curves
                        .iter()
                        .map(|c| c.clipped_to(frame, filled))
                        .collect::<Option<Vec<_>>>()
                } else {
                    None
                };
                if let Some(parts) = exact {
                    part.curves = parts.into_iter().flatten().collect();
                    if part.curves.is_empty() {
                        continue;
                    }
                    part.text = None;
                    part.rebuild_paths();
                } else {
                    part.curves.clear();
                    part.text = None;
                    part.paths = if s.fill && s.paths.iter().all(closed) {
                        rings(&s.polygons().intersection(&clip))
                    } else {
                        let lines = MultiLineString(
                            s.paths.iter().cloned().map(LineString::from).collect(),
                        );
                        clip.clip(&lines, false)
                            .0
                            .iter()
                            .map(|l| l.0.iter().map(|c| [c.x, c.y]).collect())
                            .collect()
                    };
                    part.paths.retain(|p| p.len() > 1);
                    if part.paths.is_empty() {
                        continue;
                    }
                }
            }
            part.translate(std::array::from_fn(|i| area.min[i] - frame.min[i]));
            page.shapes.push(part);
        }
        page.validate()?;
        Ok(page)
    }
}
impl Layout {
    fn edges(&self, page: Pt, size: Pt, overlap: f64) -> Result<[Vec<f64>; 2]> {
        if let Some(edges) = &self.manual {
            ensure!(
                (0..2).all(|i| edges[i].last() == Some(&page[i])),
                "Tamanho da página mudou. Refaça a grade."
            );
            return Ok(edges.clone());
        }
        let mut edges = divisions(page, self.printable(size)?.size(), overlap)?;
        if self.regular {
            for (axis, points) in edges.iter_mut().enumerate() {
                let count = points.len() - 1;
                let step = (page[axis] - overlap) / count as f64;
                for (index, point) in points.iter_mut().enumerate().take(count).skip(1) {
                    *point = index as f64 * step;
                }
            }
        }
        Ok(edges)
    }
    pub(crate) fn is_excluded(&self, index: usize) -> bool {
        !self.all_panels && self.excluded.contains(&index)
    }
    pub(crate) fn toggle(&mut self, index: usize) {
        if self.all_panels {
            self.all_panels = false;
            self.excluded.clear();
        }
        if !self.excluded.remove(&index) {
            self.excluded.insert(index);
        }
    }
    fn invert(&mut self, count: usize) {
        self.excluded = (0..count).filter(|&i| !self.is_excluded(i)).collect();
        self.all_panels = false;
    }
    fn reset_grid(&mut self) {
        self.manual = None;
        self.excluded.clear();
    }
    pub(crate) fn frames(&self, page: Pt, size: Pt, overlap: f64) -> Result<Vec<Bounds>> {
        let [xs, ys] = self.edges(page, size, overlap)?;
        let mut frames = vec![];
        for y in ys.windows(2) {
            for x in xs.windows(2) {
                frames.push(Bounds {
                    min: [x[0], y[0]],
                    max: [(x[1] + overlap).min(page[0]), (y[1] + overlap).min(page[1])],
                });
            }
        }
        Ok(frames)
    }
    pub fn archive(&self, doc: &Doc, size: Pt, overlap: f64) -> Result<Vec<u8>> {
        let cols = self.edges(doc.size, size, overlap)?[0].len() - 1;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let frames = self.frames(doc.size, size, overlap)?;
        let mut included = BTreeSet::new();
        for i in self.order.indices(frames.len(), cols) {
            let frame = frames[i];
            if self.is_excluded(i) {
                continue;
            }
            let page = self.panel(doc, frame, size)?;
            if page.shapes.is_empty() {
                continue;
            }
            zip.start_file(
                format!("painel-{:02}-{:02}.svg", i / cols + 1, i % cols + 1),
                zip::write::SimpleFileOptions::default(),
            )?;
            zip.write_all(output::svg(&page).as_bytes())?;
            for (enabled, ext) in [
                (self.include_pdf, "pdf"),
                (self.include_png, "png"),
                (self.include_project, output::PROJECT_EXT),
            ] {
                if enabled {
                    let name = format!("painel-{:02}-{:02}.{ext}", i / cols + 1, i % cols + 1);
                    let data = output::encode(&page, ext, self.png_dpi.unwrap_or(300))
                        .map_err(|e| anyhow::anyhow!("{name} • {e}"))?;
                    zip.start_file(name, zip::write::SimpleFileOptions::default())?;
                    zip.write_all(&data)?;
                }
            }
            included.insert(i);
        }
        ensure!(
            !included.is_empty(),
            "Selecione pelo menos um painel com arte."
        );
        if self.include_map {
            zip.start_file(
                "mapa-de-montagem.svg",
                zip::write::SimpleFileOptions::default(),
            )?;
            zip.write_all(tile_map::assembly_svg(doc, &frames, cols, &included).as_bytes())?;
            let mut list = String::from("ordem;painel;x_mm;y_mm;largura_mm;altura_mm\r\n");
            for (n, i) in self
                .order
                .indices(frames.len(), cols)
                .into_iter()
                .filter(|i| included.contains(i))
                .enumerate()
            {
                let f = frames[i];
                let [w, h] = f.size();
                list.push_str(&format!(
                    "{};painel-{:02}-{:02};{:.3};{:.3};{w:.3};{h:.3}\r\n",
                    n + 1,
                    i / cols + 1,
                    i % cols + 1,
                    f.min[0],
                    f.min[1]
                ));
            }
            zip.start_file("ordem.csv", zip::write::SimpleFileOptions::default())?;
            zip.write_all(list.as_bytes())?;
        }
        Ok(zip.finish()?.into_inner())
    }
}
impl Layout {
    pub(crate) fn controls(
        &mut self,
        ui: &mut Ui,
        doc: &Doc,
        images: &images::Images,
        tile: &mut Pt,
        overlap: &mut f64,
    ) -> Option<TileAction> {
        let before = (*tile, *overlap);
        let ratio = tile[0] / tile[1];
        ui.check(&mut self.lock, "Manter proporção");
        ui.horizontal(|ui| {
            crate::ui::num(ui, "L", &mut tile[0], 10., 3000.);
            crate::ui::num(ui, "A", &mut tile[1], 10., 3000.);
            ui.label("mm");
        });
        if self.lock {
            if before.0[0] != tile[0] {
                tile[1] = (tile[0] / ratio).clamp(10., 3000.)
            } else if before.0[1] != tile[1] {
                tile[0] = (tile[1] * ratio).clamp(10., 3000.)
            }
        }
        crate::ui::num(ui, "Sobreposição", overlap, 0., 100.);
        let mut marked = self.registration.is_some();
        ui.check(&mut marked, "Marcas de registro por painel");
        let registration = marked.then_some(Registration {
            four: self.four,
            ..doc.registration_settings
        });
        if self.registration != registration {
            self.registration = registration;
            self.reset_grid();
        }
        if let Some(settings) = registration {
            if let Ok(area) = self.printable(*tile) {
                let [w, h] = area.size();
                ui.label(format!("Área útil de arte • {w:.2} × {h:.2} mm"));
            }
            if settings.length != 20. || settings.width != 0.5 {
                ui.label("Para enviar à máquina, use marcas de 20 mm com espessura de 0,5 mm.");
            }
        }
        let layout = self;
        let regular_changed = ui
            .check(&mut layout.regular, "Grade regular")
            .on_hover_text(
                "Distribuir o espaço em painéis de dimensões iguais, respeitando a sobreposição.",
            )
            .changed();
        let recalculate = ui.button("Recalcular grade automática").clicked();
        if before != (*tile, *overlap) || regular_changed || recalculate {
            layout.reset_grid();
        }
        let mut edges = match layout.edges(doc.size, *tile, *overlap) {
            Ok(e) => e,
            Err(e) => {
                ui.label(e.to_string());
                return None;
            }
        };
        ui.collapsing("Personalizar divisões", |ui| {
            for (i, axis) in edges.iter_mut().enumerate() {
                for j in 1..axis.len() - 1 {
                    let min = axis[j - 1] + 0.01;
                    let max = axis[j + 1] - 0.01;
                    if min < max {
                        let label = format!("{} {j} (mm)", if i == 0 { "X" } else { "Y" });
                        if crate::ui::num(ui, &label, &mut axis[j], min, max) {
                            layout.manual = Some([vec![], vec![]]);
                        }
                    }
                }
            }
        });
        if layout.manual.is_some() {
            layout.manual = Some(edges.clone());
        }
        ui.check(&mut layout.all_panels, "Incluir todos os painéis")
            .on_hover_text("Desmarque para recuperar a seleção anterior. Editar a seleção inicia uma nova a partir de todos os painéis.");
        ui.check(&mut layout.dimensions, "Mostrar dimensões");
        crate::shell::edit_sections::amount(
            ui,
            "Separação na tela",
            &mut layout.gap,
            0. ..=8.,
            "",
            1,
        );
        let Ok(frames) = layout.frames(doc.size, *tile, *overlap) else {
            return None;
        };
        let scale = (ui.available_width() / doc.size[0] as f32).min(215. / doc.size[1] as f32);
        let (area, _) = ui.allocate_exact_size(
            vec2(doc.size[0] as f32, doc.size[1] as f32) * scale,
            Sense::hover(),
        );
        let screen = |p: Pt| area.min + vec2(p[0] as f32, p[1] as f32) * scale;
        let paint = ui.painter_at(area);
        // Miniatura da folha: papel branco nos dois temas.
        let c = &crate::theme::CLARO;
        paint.rect_filled(area, 0., c.painel);
        for shape in doc.visible() {
            if paint_bitmap(images, &paint, shape, screen) {
                continue;
            }
            for path in &shape.paths {
                paint.add(egui::Shape::line(
                    path.iter().copied().map(screen).collect(),
                    Stroke::new(1_f32, crate::ui::rgb(shape.color)),
                ));
            }
        }
        for (id, frame) in frames.iter().enumerate() {
            let raw = Rect::from_min_max(screen(frame.min), screen(frame.max));
            let rect = raw.shrink(layout.gap.min(raw.width().min(raw.height()) * 0.3));
            if ui
                .interact(rect, ui.id().with(("tile", id)), Sense::click())
                .on_hover_text(format!(
                    "Painel {} • {:.2} × {:.2} mm",
                    id + 1,
                    frame.size()[0],
                    frame.size()[1]
                ))
                .clicked()
            {
                layout.toggle(id);
            }
            let excluded = layout.is_excluded(id);
            paint.rect_filled(
                rect,
                0.,
                if excluded {
                    Color32::from_black_alpha(120)
                } else {
                    c.primaria.gamma_multiply(0.12)
                },
            );
            paint.rect_stroke(rect, 0., Stroke::new(1_f32, c.primaria), StrokeKind::Inside);
            let label = if layout.dimensions {
                format!(
                    "{}\n{:.1} × {:.1}",
                    id + 1,
                    frame.size()[0],
                    frame.size()[1]
                )
            } else {
                (id + 1).to_string()
            };
            paint.with_clip_rect(rect).text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.),
                if excluded { c.painel } else { c.tinta },
            );
        }
        let mut moving = [None; 2];
        for (axis, points) in edges.iter().enumerate() {
            for (index, &point) in points.iter().enumerate().take(points.len() - 1).skip(1) {
                let mut p = area.min;
                p[axis] += point as f32 * scale;
                let mut q = p;
                q[1 - axis] = area.max[1 - axis];
                let hit = Rect::from_two_pos(p, q).expand(3.);
                let drag = ui
                    .interact(hit, ui.id().with(("seam", axis, index)), Sense::drag())
                    .on_hover_cursor(if axis == 0 {
                        egui::CursorIcon::ResizeHorizontal
                    } else {
                        egui::CursorIcon::ResizeVertical
                    });
                if drag.hovered() || drag.dragged() {
                    paint.line_segment([p, q], Stroke::new(2_f32, c.tinta));
                }
                if drag.dragged() {
                    moving[axis] = Some(index);
                }
            }
        }
        // Register intersections last so they take priority over individual seams.
        for x in 1..edges[0].len() - 1 {
            for y in 1..edges[1].len() - 1 {
                let center = screen([edges[0][x], edges[1][y]]);
                let drag = ui
                    .interact(
                        Rect::from_center_size(center, vec2(10., 10.)),
                        ui.id().with(("intersection", x, y)),
                        Sense::drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Move);
                if drag.hovered() || drag.dragged() {
                    paint.circle_filled(center, 4., c.tinta);
                }
                if drag.dragged() {
                    moving = [Some(x), Some(y)];
                }
            }
        }
        if moving != [None; 2]
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        {
            let offset = (pos - area.min) / scale;
            move_divisions(&mut edges, moving, [offset.x as f64, offset.y as f64]);
            layout.manual = Some(edges);
        } else if layout.manual.is_some() {
            layout.manual = Some(edges);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Todos").clicked() {
                layout.all_panels = false;
                layout.excluded.clear()
            }
            if ui.button("Nenhum").clicked() {
                layout.all_panels = false;
                layout.excluded = (0..frames.len()).collect()
            }
            if ui.button("Inverter").clicked() {
                layout.invert(frames.len());
            }
            ui.label(format!(
                "{} de {}",
                (0..frames.len())
                    .filter(|&i| !layout.is_excluded(i))
                    .count(),
                frames.len()
            ));
        });
        layout.order.controls(ui);
        ui.check(
            &mut layout.include_map,
            "Mapa de montagem e ordem de produção no ZIP",
        );
        ui.label("Além do SVG, incluir por painel");
        ui.horizontal_wrapped(|ui| {
            ui.check(&mut layout.include_pdf, "PDF");
            ui.check(&mut layout.include_png, "PNG");
            ui.check(&mut layout.include_project, "CISNEL");
        });
        if layout.include_png {
            ui.add(
                egui::DragValue::new(layout.png_dpi.get_or_insert(300))
                    .range(72..=1200)
                    .suffix(" dpi • PNG"),
            );
        }
        if ui.button("Exportar painéis (.zip)").clicked() {
            return Some(TileAction::Zip);
        }
        if ui.button("Abrir painéis em abas").clicked() {
            return Some(TileAction::Open);
        }
        if doc.marks && !marked {
            ui.label("Os painéis recortados não incluem as marcas de registro originais.");
        }
        if ui
            .button("Adicionar painéis à fila")
            .on_hover_text(
                "Usa a configuração atual de Enviar. Confira as folhas antes da produção.",
            )
            .clicked()
        {
            return Some(TileAction::Queue);
        }
        None
    }
    pub(crate) fn pages(&self, doc: &Doc, size: Pt, overlap: f64) -> Result<Vec<Doc>> {
        Ok(self
            .named_pages(doc, size, overlap)?
            .into_iter()
            .map(|(_, page)| page)
            .collect())
    }
    pub(crate) fn named_pages(
        &self,
        doc: &Doc,
        size: Pt,
        overlap: f64,
    ) -> Result<Vec<(String, Doc)>> {
        let cols = self.edges(doc.size, size, overlap)?[0].len() - 1;
        let frames = self.frames(doc.size, size, overlap)?;
        let mut pages = vec![];
        for i in self.order.indices(frames.len(), cols) {
            let f = frames[i];
            if self.is_excluded(i) {
                continue;
            }
            let page = self.panel(doc, f, size)?;
            if !page.shapes.is_empty() {
                pages.push((
                    format!("Painel {:02}-{:02}", i / cols + 1, i % cols + 1),
                    page,
                ));
            }
        }
        ensure!(!pages.is_empty(), "Escolha painéis com arte.");
        Ok(pages)
    }
}
pub(crate) enum TileAction {
    Queue,
    Zip,
    Open,
}
impl App {
    pub fn tile_panel(&mut self, ui: &mut Ui) {
        self.layout.four = if self.doc.marks {
            self.doc.registration_settings.four
        } else {
            crate::plotter::four_marks(&self.fleet.setup.model)
        };
        if let Some(action) = self.layout.controls(
            ui,
            &self.doc,
            &self.images,
            &mut self.tile,
            &mut self.overlap,
        ) {
            match action {
                TileAction::Queue => self.run(|a| {
                    let pages = a.layout.named_pages(&a.doc, a.tile, a.overlap)?;
                    a.enqueue_panels(pages)
                }),
                TileAction::Zip => self.run(|a| a.save("zip", true)),
                TileAction::Open => self.run(|a| {
                    let pages = a.layout.pages(&a.doc, a.tile, a.overlap)?;
                    a.open_pages(pages);
                    Ok(())
                }),
            }
        }
    }
    pub(crate) fn enqueue_panels(&mut self, pages: Vec<(String, Doc)>) -> Result<()> {
        let total = pages.len();
        let count = self.fleet.queue_tiles(pages)?;
        self.message = format!(
            "{count} de {total} painéis com arte adicionados à fila. Confira em Enviar, na aba Corte."
        );
        Ok(())
    }
    pub(crate) fn open_pages(&mut self, pages: Vec<Doc>) {
        let setup = self.fleet.setup.clone();
        for page in pages {
            self.new_tab(page, None);
            self.saved = Doc::default();
            self.fleet.setup = setup.clone();
        }
    }
}

#[test]
fn raster_tiles_crop_and_rotate() -> Result<()> {
    let input = image::RgbaImage::from_fn(4, 2, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
    let mut png = Cursor::new(vec![]);
    input.write_to(&mut png, image::ImageFormat::Png)?;
    let mut shape = images::bitmap(png.get_ref(), 40., "Foto")?;
    shape.translate([-10., -10.]);
    let mut doc = Doc {
        size: [40., 20.],
        shapes: vec![shape],
        ..Default::default()
    };
    let source = doc.clone();
    let panel = clipped(
        &doc,
        Bounds {
            min: [20., 0.],
            max: [40., 20.],
        },
    )?;
    assert_eq!(panel.shapes[0].bbox().min, [0., 0.]);
    let decode = |s: &Shape| {
        image::load_from_memory(
            &STANDARD
                .decode(s.raster.as_ref().unwrap().as_bytes())
                .unwrap(),
        )
        .unwrap()
        .into_rgba8()
    };
    let crop = decode(&panel.shapes[0]);
    assert_eq!(crop.dimensions(), (2, 2));
    assert_eq!(crop.get_pixel(0, 1), input.get_pixel(2, 1));
    assert_eq!(doc, source);
    doc.shapes[0].rotate([20., 10.], 90.);
    let panel = clipped(
        &doc,
        Bounds {
            min: [10., 0.],
            max: [30., 20.],
        },
    )?;
    let crop = decode(&panel.shapes[0]);
    assert_eq!(crop.dimensions(), (2, 2));
    assert_eq!(crop.get_pixel(0, 0), input.get_pixel(1, 1));
    Ok(())
}
#[test]
fn regular_grid_balances_overlap() -> Result<()> {
    let layout = Layout {
        regular: true,
        ..Default::default()
    };
    let frames = layout.frames([100., 80.], [46., 50.], 4.)?;
    assert_eq!(frames.len(), 6);
    assert!(frames.iter().all(|frame| frame.size() == [36., 42.]));
    assert_eq!(frames[1].min, [32., 0.]);
    assert_eq!(frames[5].max, [100., 80.]);
    Ok(())
}

#[test]
fn drag_intersection_and_single_seam() -> Result<()> {
    let mut edges = divisions([120., 80.], [40., 40.], 0.)?;
    move_divisions(&mut edges, [Some(2), Some(1)], [67., 32.]);
    assert_eq!(edges, [vec![0., 40., 67., 120.], vec![0., 32., 80.]]);
    move_divisions(&mut edges, [Some(2), Some(1)], [12., 100.]);
    assert_eq!(edges, [vec![0., 40., 41., 120.], vec![0., 79., 80.]]);
    move_divisions(&mut edges, [None, Some(1)], [60., 45.]);
    assert_eq!(edges, [vec![0., 40., 41., 120.], vec![0., 45., 80.]]);
    Ok(())
}

#[test]
fn selection_after_resize() -> Result<()> {
    let mut layout = Layout::default();
    let page = [100., 80.];
    layout.manual = Some(divisions(page, [25., 80.], 0.)?);
    layout.toggle(1);
    layout.invert(4);
    assert_eq!(layout.excluded, BTreeSet::from([0, 2, 3]));
    layout.reset_grid();
    let frames = layout.frames(page, [50., 80.], 0.)?;
    assert_eq!(frames.len(), 2);
    assert!(layout.excluded.is_empty());
    layout.toggle(0);
    layout.invert(frames.len());
    assert_eq!(layout.excluded, BTreeSet::from([1]));
    Ok(())
}

#[test]
fn all_panels_restores_selection() -> Result<()> {
    let mut layout = Layout::default();
    let doc = Doc {
        size: [100., 80.],
        shapes: vec![Shape::new("Linha", vec![vec![[5., 20.], [95., 20.]]], INK)],
        ..Default::default()
    };
    let size = [50., 80.];
    layout.toggle(0);
    layout.all_panels = true;
    assert_eq!(layout.pages(&doc, size, 0.)?.len(), 2);
    let zip = layout.archive(&doc, size, 0.)?;
    assert_eq!(zip::ZipArchive::new(Cursor::new(zip))?.len(), 2);
    layout.all_panels = false;
    assert!(layout.is_excluded(0));
    assert_eq!(layout.pages(&doc, size, 0.)?.len(), 1);
    layout.all_panels = true;
    layout.toggle(1);
    assert!(!layout.is_excluded(0));
    assert!(layout.is_excluded(1));
    Ok(())
}

#[test]
fn panel_order_roundtrip() -> Result<()> {
    use std::io::Read;
    let mut layout = Layout {
        include_map: true,
        order: tile_order::Order::HorizontalSnake,
        ..Default::default()
    };
    layout.excluded.insert(1);
    let mut doc = Doc {
        size: [120., 80.],
        ..Default::default()
    };
    for y in [10., 50.] {
        doc.shapes
            .push(Shape::new("Linha", vec![vec![[1., y], [99., y]]], INK));
    }
    let size = [40., 40.];
    let pages = layout.named_pages(&doc, size, 0.)?;
    assert_eq!(
        pages.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(),
        [
            "Painel 01-01",
            "Painel 01-03",
            "Painel 02-03",
            "Painel 02-02",
            "Painel 02-01"
        ]
    );
    let tabs = layout.pages(&doc, size, 0.)?;
    assert!(tabs.iter().zip(&pages).all(|(tab, (_, doc))| tab == doc));
    let mut app = App::default();
    app.enqueue_panels(pages.clone())?;
    assert_eq!(
        app.fleet
            .batches
            .iter()
            .map(|b| &b.name)
            .collect::<Vec<_>>(),
        pages.iter().map(|p| &p.0).collect::<Vec<_>>()
    );
    let mut zip = zip::ZipArchive::new(Cursor::new(layout.archive(&doc, size, 0.)?))?;
    assert!(zip.by_name("mapa-de-montagem.svg").is_ok());
    let mut csv = String::new();
    zip.by_name("ordem.csv")?.read_to_string(&mut csv)?;
    assert_eq!(csv.lines().count(), 6);
    assert!(
        csv.lines()
            .nth(3)
            .unwrap()
            .starts_with("3;painel-02-03;80.000;40.000;")
    );
    assert!(zip.by_name("painel-01-02.svg").is_err());
    Ok(())
}

#[test]
fn selected_tiles() {
    let mut layout = Layout::default();
    let frames = layout.frames([100., 80.], [52., 80.], 4.).unwrap();
    assert_eq!(frames[1].min, [48., 0.]);
    let mut doc = Doc {
        size: [100., 80.],
        ..Default::default()
    };
    doc.shapes
        .push(Shape::new("Linha", vec![vec![[0., 20.], [95., 20.]]], INK));
    layout.excluded.insert(0);
    let zip = layout.archive(&doc, [52., 80.], 4.).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
    assert_eq!(archive.len(), 1);
    assert!(archive.by_name("painel-01-02.svg").is_ok());
    layout.include_pdf = true;
    layout.include_png = true;
    layout.include_project = true;
    layout.png_dpi = Some(254);
    let zip = layout.archive(&doc, [52., 80.], 4.).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
    assert_eq!(archive.len(), 4);
    let mut read = |ext: &str| {
        use std::io::Read;
        let mut bytes = Vec::new();
        archive
            .by_name(&format!("painel-01-02.{ext}"))
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        bytes
    };
    assert!(read("pdf").starts_with(b"%PDF"));
    assert_eq!(image::load_from_memory(&read("png")).unwrap().width(), 520);
    let panel: Doc = serde_json::from_slice(&read("cisnel")).unwrap();
    panel.validate().unwrap();
    assert_eq!(panel.size, [52., 80.]);
    assert_eq!(read("svg"), output::svg(&panel).as_bytes());
}

pub(crate) fn paint_bitmap(
    images: &images::Images,
    paint: &egui::Painter,
    s: &Shape,
    screen: impl Fn(Pt) -> egui::Pos2,
) -> bool {
    let Some(id) = s.raster.as_ref().and_then(|data| images.texture(data)) else {
        return false;
    };
    if s.paths.first().is_none_or(|p| p.len() < 4) {
        return false;
    }
    let mut mesh = egui::Mesh::with_texture(id);
    for (&pt, uv) in s.paths[0]
        .iter()
        .zip([[0., 0.], [1., 0.], [1., 1.], [0., 1.]])
    {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: screen(pt),
            uv: uv.into(),
            color: Color32::WHITE.gamma_multiply(s.appearance.opacity as f32 / 100.),
        });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    paint.add(egui::Shape::mesh(mesh));
    true
}

#[test]
fn editable_curve_across_panels() -> Result<()> {
    let mut c = crate::curves::Contour::from_path(&vec![[0., 20.], [96., 20.]]);
    c.nodes[0].outgoing = Some([32., 60.]);
    c.nodes[1].incoming = Some([64., 60.]);
    let doc = Doc {
        size: [96., 80.],
        shapes: vec![Shape::from_curves("Arco", vec![c], INK)],
        ..Doc::default()
    };
    let pages = Layout::default().pages(&doc, [48., 80.], 0.)?;
    assert_eq!(pages.len(), 2);
    for (i, page) in pages.iter().enumerate() {
        let nodes = &page.shapes[0].curves[0].nodes;
        assert!(nodes[0].outgoing.is_some() && nodes[1].incoming.is_some());
        assert!(distance(nodes[1 - i].point, [48. * (1 - i) as f64, 50.]) < 1e-6);
    }
    Ok(())
}

#[test]
fn registered_panels_preserve_scale_and_overlap() -> Result<()> {
    let mut doc = Doc {
        size: [150., 30.],
        ..Default::default()
    };
    doc.registration_settings.inset = [8., 9., 10., 11.];
    doc.shapes
        .push(Shape::new("Linha", vec![vec![[0., 15.], [150., 15.]]], INK));
    let original = doc.clone();
    let layout = Layout {
        registration: Some(doc.registration_settings),
        ..Default::default()
    };
    let size = [100., 100.];
    let pages = layout.pages(&doc, size, 6.)?;
    assert_eq!(pages.len(), 2);
    for page in pages {
        assert_eq!(page.size, size);
        assert!(page.marks && page.registration_valid());
        assert_eq!(page.registration().len(), 2);
        assert_eq!(page.registration_settings, doc.registration_settings);
        let b = page.shapes[0].bbox();
        assert!((b.min[0] - 11.).abs() < 1e-5 && (b.max[0] - 89.).abs() < 1e-5);
        assert!((b.min[1] - 47.).abs() < 1e-5);
        for zone in page.registration_zones() {
            assert!(b.min[1] > zone.max[1] || b.max[1] < zone.min[1]);
        }
    }
    assert_eq!(doc, original);
    Ok(())
}

#[test]
fn registered_panels_reject_unsafe_fit() {
    let mut layout = Layout {
        registration: Some(Registration::default()),
        ..Default::default()
    };
    assert!(layout.frames([100.; 2], [60.; 2], 0.).is_err());
    assert!(layout.frames([100.; 2], [100.; 2], 34.).is_err());
    layout.manual = Some([vec![0., 100.], vec![0., 100.]]);
    let doc = Doc {
        size: [100.; 2],
        ..Default::default()
    };
    assert!(
        layout
            .panel(
                &doc,
                layout.frames(doc.size, [100.; 2], 0.).unwrap()[0],
                [100.; 2]
            )
            .is_err()
    );
}
