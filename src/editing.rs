// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::curves::{Contour, NodeEdit};
use anyhow::bail;
use geo::{BooleanOps, Buffer, LineString, MultiLineString, MultiPolygon};

#[derive(Clone, Copy)]
enum OffsetCorner {
    Round,
    Miter,
    Bevel,
}

fn styled_offset(input: &[Shape], distance: f64, corner: OffsetCorner) -> Result<Shape> {
    use geo::algorithm::buffer::{BufferStyle, LineJoin};
    ensure!(
        distance.is_finite() && distance != 0.,
        "Informe uma distância maior que zero"
    );
    if matches!(corner, OffsetCorner::Round) {
        return combine(input, "Contorno", distance);
    }
    ensure!(
        !input.is_empty()
            && input
                .iter()
                .all(|s| !s.paths.is_empty() && s.paths.iter().all(closed)),
        "Selecione formas fechadas"
    );
    let mut area = input[0].polygons();
    for s in &input[1..] {
        area = area.union(&s.polygons());
    }
    let join = match corner {
        OffsetCorner::Miter => LineJoin::Miter(0.5),
        OffsetCorner::Bevel => LineJoin::Bevel,
        OffsetCorner::Round => unreachable!(),
    };
    let paths = rings(&area.buffer_with_style(BufferStyle::new(distance).line_join(join)));
    ensure!(!paths.is_empty(), "Contorno vazio. Reduza a distância.");
    let mut result = input[0].drawn().into_owned();
    result.name = "Contorno".into();
    result.paths = paths;
    result.curves.clear();
    result.text = None;
    result.group = 0;
    result.subgroups.clear();
    result.appearance.gradient = None;
    result.appearance.radial_gradient = None;
    result.appearance.gradient_stops.clear();
    result.appearance.gradient_alpha.clear();
    result.fill = false;
    result.color = INK;
    Ok(result)
}

fn pieces(s: &Shape, mask: &MultiPolygon<f64>) -> Vec<Shape> {
    let mut result = vec![];
    let mut open = vec![];
    for path in &s.paths {
        if !closed(path) {
            open.push(LineString::from(path.clone()))
        }
    }
    if !open.is_empty() {
        for line in mask.clip(&MultiLineString(open), true) {
            let mut part = s.clone();
            part.text = None;
            part.curves.clear();
            part.paths = vec![line.0.iter().map(|p| [p.x, p.y]).collect()];
            if part.paths[0].len() >= 2 {
                result.push(part)
            }
        }
    }
    for polygon in s.polygons().difference(mask) {
        let mut part = s.clone();
        part.text = None;
        part.curves.clear();
        part.paths = rings(&MultiPolygon(vec![polygon]));
        if !part.paths.is_empty() {
            result.push(part)
        }
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SketchFill {
    None,
    Grid,
    Stripe,
    Cross,
    Concentric,
    Spiral,
    ZigZag,
    Curly,
    Scribble,
    Charcoal,
}
pub(crate) const SKETCHES: [(SketchFill, &str); 10] = [
    (SketchFill::None, "Nenhum"),
    (SketchFill::Grid, "Xadrez"),
    (SketchFill::Stripe, "Linhas"),
    (SketchFill::Cross, "Cruzado"),
    (SketchFill::Concentric, "Concêntrico"),
    (SketchFill::Spiral, "Espiral"),
    (SketchFill::ZigZag, "Ziguezague"),
    (SketchFill::Curly, "Encaracolado"),
    (SketchFill::Scribble, "Rabisco"),
    (SketchFill::Charcoal, "Carvão"),
];

/// Pontilhado vetorial de uma forma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dots {
    pub step: f64,
    /// Pontos também sobre o contorno.
    pub edge: bool,
    pub pattern: usize,
}
impl Default for Dots {
    fn default() -> Self {
        Self {
            step: 2.5,
            edge: false,
            pattern: 0,
        }
    }
}
pub(crate) const DOTS: [&str; 10] = [
    "Nenhum",
    "Quadrado",
    "Alternado",
    "Diagonal",
    "Linhas",
    "Colunas",
    "Xadrez",
    "Ondas",
    "Círculos",
    "Aleatório",
];
/// Pontos do padrão em um quadrado de lado `side`.
pub(crate) fn dot_sample(pattern: usize, side: f64, step: f64) -> Vec<Pt> {
    let n = (side / step).ceil() as i32 + 1;
    let c = side / 2.;
    let mut out = Vec::new();
    if pattern == 8 {
        out.push([c, c]);
        for ring in 1..=n {
            let r = f64::from(ring) * step;
            let count = (std::f64::consts::TAU * r / step).round();
            for k in 0..count as i32 {
                let (sin, cos) = (std::f64::consts::TAU * f64::from(k) / count).sin_cos();
                out.push([c + r * cos, c + r * sin]);
            }
        }
    }
    // Gerador simples e fixo: a mesma forma dá sempre os mesmos pontos.
    let mut seed = 0x2545_f491_u32;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        f64::from(seed) / f64::from(u32::MAX) - 0.5
    };
    // O dobro do necessário, porque alguns padrões são mais apertados em um eixo.
    let half = n;
    for row in -half..=half {
        for col in -half..=half {
            let (x, y) = (f64::from(col), f64::from(row));
            let odd = f64::from(row.rem_euclid(2));
            let p = match pattern {
                1 => [x, y],
                2 => [x + odd * 0.5, y * 0.866],
                3 => [x + y.rem_euclid(4.) * 0.25, y],
                4 => [x * 0.5, y * 1.6],
                5 => [x * 1.6, y * 0.5],
                6 if (row.div_euclid(2) + col.div_euclid(2)).rem_euclid(2) == 0 => [x, y],
                7 => [x, y + 0.6 * (x * 1.1).sin()],
                9 => [x + random() * 0.85, y + random() * 0.85],
                _ => continue,
            };
            out.push([c + p[0] * step, c + p[1] * step]);
        }
    }
    out.retain(|p| p.iter().all(|v| (-1e-9..=side + 1e-9).contains(v)));
    out
}
pub(crate) fn dotted(s: &Shape, spec: Dots) -> Result<Shape> {
    let s = &*s.drawn();
    ensure!(s.paths.iter().all(closed), "Selecione uma forma fechada");
    ensure!((0.3..=100.).contains(&spec.step), "Verifique o espaçamento");
    let radius = (spec.step * 0.18).min(0.35);
    let b = s.bbox();
    let side = b.size()[0].max(b.size()[1]);
    ensure!(
        (side / spec.step).powi(2) < 120_000.,
        "Aumente o espaçamento dos pontos"
    );
    let origin = b.center().map(|v| v - side / 2.);
    let mut centers: Vec<Pt> = if spec.pattern == 0 {
        vec![]
    } else {
        // Uma folga mantém cada ponto inteiro dentro da forma.
        let gap = if spec.edge { spec.step * 0.6 } else { radius };
        let inside = s.polygons().buffer(-gap);
        dot_sample(spec.pattern, side, spec.step)
            .into_iter()
            .map(|p| [p[0] + origin[0], p[1] + origin[1]])
            .filter(|&[x, y]| {
                use geo::Contains;
                inside.contains(&geo::Point::new(x, y))
            })
            .collect()
    };
    if spec.edge {
        for path in &s.paths {
            let length: f64 = path.windows(2).map(|e| distance(e[0], e[1])).sum();
            let count = (length / spec.step).round().max(1.);
            let gap = length / count;
            let (mut done, mut next) = (0., 0.);
            for e in path.windows(2) {
                let l = distance(e[0], e[1]);
                while next < done + l - 1e-9 && next < length - gap * 0.5 {
                    let t = (next - done) / l;
                    centers.push(std::array::from_fn(|i| e[0][i] + (e[1][i] - e[0][i]) * t));
                    next += gap;
                }
                done += l;
            }
        }
    }
    ensure!(!centers.is_empty(), "Nenhum ponto. Reduza o espaçamento");
    let paths = centers
        .into_iter()
        .map(|[x, y]| {
            (0..=12)
                .map(|k| {
                    let (sin, cos) = (std::f64::consts::TAU * f64::from(k % 12) / 12.).sin_cos();
                    [x + radius * cos, y + radius * sin]
                })
                .collect()
        })
        .collect();
    let mut out = Shape::new("Pontilhado", paths, s.color);
    out.action = Action::Draw;
    out.no_print = true;
    out.layer = s.layer;
    Ok(out)
}

pub(crate) fn sketch(
    s: &Shape,
    fill: SketchFill,
    border: usize,
    step: f64,
    angle: f64,
) -> Result<Shape> {
    let s = &*s.drawn();
    ensure!(!s.paths.is_empty(), "Selecione uma peça");
    ensure!(
        step >= 0.1 && step.is_finite() && angle.is_finite(),
        "Verifique o espaçamento e o ângulo"
    );
    if fill != SketchFill::None || border == 2 {
        ensure!(
            s.paths.iter().all(closed),
            "Feche os caminhos antes de preencher ou criar borda dupla"
        );
    }
    let mut paths = vec![];
    match fill {
        SketchFill::None => {}
        SketchFill::ZigZag | SketchFill::Curly | SketchFill::Scribble | SketchFill::Charcoal => {
            bail!("Use os efeitos de esboço")
        }
        SketchFill::Grid | SketchFill::Stripe | SketchFill::Cross => {
            let base = angle + if fill == SketchFill::Cross { 45. } else { 0. };
            paths.extend(hatch(s, step, base)?.paths);
            if fill != SketchFill::Stripe {
                paths.extend(hatch(s, step, base + 90.)?.paths);
            }
        }
        SketchFill::Concentric => {
            let poly = s.polygons();
            for k in 1..=2000 {
                let ring = rings(&poly.buffer(-step * f64::from(k)));
                if ring.is_empty() {
                    break;
                }
                paths.extend(ring);
            }
            ensure!(
                !paths.is_empty() || border != 0,
                "Reduza o espaçamento para a forma"
            );
        }
        SketchFill::Spiral => {
            use std::f64::consts::TAU;
            let bounds = s.bbox();
            let [cx, cy] = bounds.center();
            let max_radius = distance(bounds.max, [cx, cy]);
            let mut line = Vec::new();
            let mut t = 0.;
            loop {
                let radius = t * step / TAU;
                let (sin, cos) = (t + angle.to_radians()).sin_cos();
                line.push([cx + radius * cos, cy + radius * sin]);
                if radius > max_radius {
                    break;
                }
                ensure!(line.len() < 150_000, "Aumente o espaçamento da espiral");
                // Bound chord error while keeping small turns smooth.
                t += (0.16 / radius.max(0.01)).sqrt().min(0.25);
            }
            let spiral = MultiLineString(vec![LineString::from(line)]);
            for segment in s.polygons().clip(&spiral, false) {
                if segment.0.len() >= 2 {
                    paths.push(segment.points().map(|p| [p.x(), p.y()]).collect());
                }
            }
        }
    }
    if border != 0 {
        paths.extend(s.paths.clone());
        if border == 2 {
            paths.extend(combine(std::slice::from_ref(s), "Contorno", -step)?.paths);
        }
    }
    ensure!(!paths.is_empty(), "Escolha uma borda ou um preenchimento");
    let mut result = Shape::new("Esboço", paths, s.color);
    result.action = Action::Draw;
    result.fill = false;
    result.no_print = true;
    Ok(result)
}

pub fn hatch(s: &Shape, step: f64, angle: f64) -> Result<Shape> {
    let s = &*s.drawn();
    ensure!(
        step >= 0.1 && s.paths.iter().all(closed),
        "Selecione uma forma fechada"
    );
    let center = s.bbox().center();
    let mut item = s.clone();
    item.rotate(center, -angle);
    let b = item.bbox();
    let count = (b.size()[1] / step).ceil() as usize;
    ensure!(count <= 5000, "Aumente o espaçamento das linhas");
    let mut stripes = vec![];
    for i in 0..count {
        let y = b.min[1] + (i as f64 + 0.5) * step;
        stripes.push(LineString::from(vec![
            [b.min[0] - 1., y],
            [b.max[0] + 1., y],
        ]));
    }
    let paths: Vec<Path> = item
        .polygons()
        .clip(&MultiLineString(stripes), false)
        .into_iter()
        .enumerate()
        .map(|(i, line)| {
            let mut path: Path = line.into_iter().map(|p| [p.x, p.y]).collect();
            if i % 2 == 1 {
                path.reverse()
            }
            path
        })
        .filter(|p| p.len() >= 2)
        .collect();
    ensure!(!paths.is_empty(), "Aumente a forma ou reduza o espaçamento");
    let mut result = Shape::new("Hachura", paths, s.color);
    result.rotate(center, angle);
    result.action = Action::Draw;
    result.no_print = true;
    Ok(result)
}

pub fn deform_text(text: &Shape, guide: &Path) -> Result<Shape> {
    ensure!(text.text.is_some(), "Selecione um texto e uma linha guia");
    let b = text.bbox();
    let mut cumulative = vec![0.];
    for segment in guide.windows(2) {
        cumulative.push(cumulative.last().unwrap() + distance(segment[0], segment[1]))
    }
    let len = *cumulative.last().unwrap();
    ensure!(
        len > 0.01 && b.size()[0] > 0.01,
        "Guia ou texto sem largura"
    );
    let mut result = text.clone();
    result.text = None;
    result.curves.clear();
    let scale = (len / b.size()[0]).min(1.);
    let pad = (len - b.size()[0] * scale) / 2.;
    result.transform(|[x, y]| {
        let pos = pad + (x - b.min[0]) * scale;
        let i = cumulative
            .partition_point(|&d| d <= pos)
            .clamp(1, guide.len() - 1);
        let [a, c] = guide[i - 1];
        let length = (cumulative[i] - cumulative[i - 1]).max(1e-7);
        let dx = (guide[i][0] - a) / length;
        let dy = (guide[i][1] - c) / length;
        let height = (y - b.max[1]) * scale;
        [
            a + (pos - cumulative[i - 1]) * dx - height * dy,
            c + (pos - cumulative[i - 1]) * dy + height * dx,
        ]
    });
    Ok(result)
}

/// Área varrida por uma ponta quadrada.
fn square_brush(stroke: &Path, r: f64) -> MultiPolygon<f64> {
    use geo::ConvexHull;
    let parts: Vec<_> = stroke
        .windows(2)
        .map(|e| {
            let corners: Vec<geo::Point<f64>> = e
                .iter()
                .flat_map(|p| {
                    [[-r, -r], [r, -r], [r, r], [-r, r]]
                        .map(|d| geo::Point::new(p[0] + d[0], p[1] + d[1]))
                })
                .collect();
            geo::MultiPoint::from(corners).convex_hull()
        })
        .collect();
    geo::unary_union(&parts)
}
impl App {
    pub fn slice(&mut self, stroke: Path, width: f64) {
        let mask = if self.util.square && self.tool == Tool::Erase {
            square_brush(&stroke, width / 2.)
        } else {
            LineString::from(stroke).buffer(width / 2.)
        };
        use geo::Intersects;
        let mut edits = vec![];
        for (i, s) in self.doc.shapes.iter().enumerate() {
            if s.hidden || s.locked || (!self.sel.is_empty() && !self.sel.contains(&i)) {
                continue;
            }
            let affected = if s.paths.iter().all(closed) {
                mask.intersects(&s.polygons())
            } else {
                s.paths
                    .iter()
                    .any(|p| mask.intersects(&LineString::from(p.clone())))
            };
            if affected {
                let parts = if s.raster.is_some() {
                    match s.split_picture(&mask, self.tool != Tool::Erase) {
                        Ok(parts) => parts,
                        Err(e) => {
                            self.error = Some(e.to_string());
                            return;
                        }
                    }
                } else {
                    pieces(s, &mask)
                };
                edits.push((i, parts));
            }
        }
        if edits.is_empty() {
            self.message = "O traço não atingiu uma peça editável".into();
            return;
        }
        self.checkpoint();
        self.sel.clear();
        for (i, parts) in edits.into_iter().rev() {
            self.doc.shapes.splice(i..=i, parts);
        }
    }
    /// Cria uma linha de corte com o desenho de cada imagem escolhida.
    pub(crate) fn outline_images(&mut self) {
        let list: Vec<Shape> = (self.chosen().iter())
            .filter(|s| s.raster.is_some())
            .map(|s| {
                let mut line = s.drawn().into_owned();
                line.name = format!("Contorno de {}", s.name);
                line.fill = false;
                line.color = INK;
                line.appearance = Default::default();
                line.group = 0;
                line.subgroups.clear();
                line
            })
            .collect();
        self.add(list, false);
    }
    pub(crate) fn finish_pen(&mut self, close: bool) {
        let mut draft = std::mem::take(&mut self.pen.draft);
        self.gesture = None;
        if draft.nodes.len() < 2 {
            return;
        }
        draft.closed = close && draft.can_close();
        draft.trim_ends();
        let mut shape = Shape::from_curves(
            if self.tool == Tool::Polyline {
                "Polilinha"
            } else {
                "Curva Bézier"
            },
            vec![draft],
            self.color,
        );
        if self.settings.outline_only {
            shape.fill = false;
        }
        self.add(vec![shape], false);
        self.tool = Tool::Edit;
        self.pen.selected = None;
    }
    pub(crate) fn selected_node(&self) -> Option<Pt> {
        let (i, j, k) = self.pen.selected?;
        let shape = self.doc.shapes.get(i)?;
        if !self.sel.contains(&i) || shape.hidden || shape.locked || shape.raster.is_some() {
            return None;
        }
        if shape.curves.is_empty() {
            shape.paths.get(j)?.get(k).copied()
        } else {
            Some(shape.curves.get(j)?.nodes.get(k)?.point)
        }
    }
    fn refine_node(&mut self, set_start: bool) {
        let Some((i, j, k)) = self.pen.selected else {
            return;
        };
        if self.selected_node().is_none() {
            return;
        }
        let mut shape = self.doc.shapes[i].clone();
        shape.make_editable();
        let contour = &mut shape.curves[j];
        if k >= contour.nodes.len() {
            return;
        }
        let selected = if set_start {
            if !contour.closed {
                self.message = "Escolha um nó de um contorno fechado".into();
                return;
            }
            if k == 0 {
                return;
            }
            contour.nodes.rotate_left(k);
            0
        } else {
            if !contour.closed && k + 1 == contour.nodes.len() {
                self.message = "Este nó não tem segmento seguinte".into();
                return;
            }
            contour.insert(k, 0.5);
            k + 1
        };
        shape.text = None;
        shape.rebuild_paths();
        self.checkpoint();
        self.doc.shapes[i] = shape;
        self.pen.selected = Some((i, j, selected));
    }

    pub(crate) fn change_node(&mut self, edit: NodeEdit) {
        let Some((i, j, k)) = self.pen.selected else {
            return;
        };
        if self.selected_node().is_none() {
            return;
        }
        let mut shape = self.doc.shapes[i].clone();
        shape.make_editable();
        let contour = &mut shape.curves[j];
        if matches!(edit, NodeEdit::Break) {
            if !contour.closed && (k == 0 || k + 1 == contour.nodes.len()) {
                self.message = "Este nó já é uma extremidade".into();
                return;
            }
            if let Some(right) = contour.break_at(k) {
                shape.curves.insert(j + 1, right);
            }
            shape.fill = false;
            self.pen.selected = None;
        } else if !contour.edit(k, edit) {
            self.message = "Operação indisponível neste nó".into();
            return;
        } else if matches!(edit, NodeEdit::Delete) {
            self.pen.selected = None;
        }
        shape.text = None;
        shape.rebuild_paths();
        if shape != self.doc.shapes[i] {
            self.checkpoint();
            self.doc.shapes[i] = shape;
        }
    }
    pub fn edit_node(&mut self, point: Pt, tolerance: f64, remove: bool) {
        let mut best = None;
        let mut closest = tolerance * tolerance;
        for &i in &self.sel {
            let shape = &self.doc.shapes[i];
            if shape.raster.is_some() || shape.hidden || shape.locked {
                continue;
            }
            for (j, path) in shape.paths.iter().enumerate() {
                let line;
                let contour = if let Some(c) = shape.curves.get(j) {
                    c
                } else {
                    line = Contour::from_path(path);
                    &line
                };
                if remove {
                    for (k, node) in contour.nodes.iter().enumerate() {
                        let d = distance(node.point, point).powi(2);
                        if d < closest {
                            best = Some((i, j, k, 0.));
                            closest = d;
                        }
                    }
                } else if let Some((k, t, d)) = contour.nearest_segment(point, tolerance)
                    && d < closest
                {
                    best = Some((i, j, k, t));
                    closest = d;
                }
            }
        }
        let Some((i, j, k, t)) = best else {
            return;
        };
        if remove {
            self.pen.selected = Some((i, j, k));
            self.change_node(NodeEdit::Delete);
        } else {
            self.checkpoint();
            let shape = &mut self.doc.shapes[i];
            shape.make_editable();
            shape.curves[j].insert(k, t);
            shape.paths[j] = shape.curves[j].flatten();
            shape.text = None;
            self.pen.selected = Some((i, j, k + 1));
        }
    }
    pub fn advanced_edit(&mut self, ui: &mut egui::Ui) {
        use crate::shell::edit_sections::{bar, choice, push, share, title};
        ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
        let cell = share(ui, 2, 30.);
        if matches!(self.tool, Tool::Bezier | Tool::Polyline) {
            crate::ui::heading(ui, "Desenhar com nós");
            crate::ui::note(
                ui,
                if self.tool == Tool::Polyline {
                    "Clique nos vértices. Shift limita a direção a 45°. Duplo clique ou Enter conclui. Clique no início para fechar."
                } else {
                    "Clique para criar um canto ou arraste para criar alças. Clique no primeiro nó para fechar. Enter conclui, Backspace retira o último nó e Esc cancela."
                },
            );
            ui.horizontal_wrapped(|ui| {
                if push(ui, "Concluir", self.pen.draft.nodes.len() >= 2, cell).clicked() {
                    self.finish_pen(false);
                }
                if push(ui, "Fechar curva", self.pen.draft.can_close(), cell).clicked() {
                    self.finish_pen(true);
                }
                if push(ui, "Voltar um nó", true, cell).clicked() {
                    self.pen.draft.nodes.pop();
                }
            });
            return;
        }
        if self.tool == Tool::Edit {
            crate::ui::note(
                ui,
                "Arraste um nó ou uma alça. Alt arrasta as alças de forma independente. Duplo clique insere um nó e botão direito remove.",
            );
            if let Some(mut target) = self.selected_node() {
                ui.horizontal_wrapped(|ui| {
                    let x = crate::ui::num(ui, "X", &mut target[0], -10000., 10000.);
                    let y = crate::ui::num(ui, "Y", &mut target[1], -10000., 10000.);
                    if x || y {
                        self.change_node(NodeEdit::Move(target));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for (label, edit) in [
                        ("Suave", NodeEdit::Smooth),
                        ("Canto", NodeEdit::Corner),
                        ("Quebrar", NodeEdit::Break),
                        ("Excluir nó", NodeEdit::Delete),
                    ] {
                        if push(ui, label, true, cell).clicked() {
                            self.change_node(edit);
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if push(ui, "Começar neste nó", true, cell).clicked() {
                        self.refine_node(true);
                    }
                });
                title(ui, "Trecho depois do nó");
                ui.horizontal_wrapped(|ui| {
                    if push(ui, "Inserir nó", true, cell)
                        .on_hover_text("Divide o segmento em t = 0,5 e preserva a curva")
                        .clicked()
                    {
                        self.refine_node(false);
                    }
                    if push(ui, "Reta", true, cell).clicked() {
                        self.change_node(NodeEdit::Line);
                    }
                    if push(ui, "Curva", true, cell).clicked() {
                        self.change_node(NodeEdit::Curve);
                    }
                });
            }
        }
        if self.tool == Tool::Erase {
            crate::ui::num(ui, "Borracha (mm)", &mut self.eraser, 0.2, 100.);
            choice(
                ui,
                &mut self.util.square,
                &[(false, "Redonda"), (true, "Quadrada")],
            );
        }
        if self.tool == Tool::Knife {
            choice(
                ui,
                &mut self.util.knife,
                &[(0, "Reta"), (1, "Livre"), (2, "Retângulo"), (3, "Elipse")],
            );
            crate::ui::note(
                ui,
                "Arraste a faca de uma borda à outra. A seleção limita o corte.",
            );
        }
        if self.sel.is_empty() {
            return;
        }
        let image = |&i: &usize| self.doc.shapes[i].raster.is_some();
        let image = self.sel.iter().any(image);
        if image && self.tool != Tool::Erase {
            crate::ui::note(
                ui,
                "Uma imagem é feita de pontos, não de nós. Crie o contorno dela para editar os nós. A imagem fica como está.",
            );
            if bar(ui, "Criar contorno da imagem", true).clicked() {
                self.outline_images();
            }
        }
        ui.collapsing("Borda com quinas à escolha", |ui| {
            let mut distance = self.offset.abs();
            if crate::ui::num(ui, "Distância (mm)", &mut distance, 0.01, 100.) {
                self.offset = distance.copysign(self.offset);
            }
            for (label, corner) in [
                ("Quinas redondas", OffsetCorner::Round),
                ("Quinas vivas", OffsetCorner::Miter),
                ("Quinas chanfradas", OffsetCorner::Bevel),
            ] {
                ui.push_id(label, |ui| {
                    title(ui, label);
                    ui.horizontal(|ui| {
                        let cell = share(ui, 2, 30.);
                        for (direction, sign) in [("Por dentro", -1.), ("Por fora", 1.)] {
                            if push(ui, direction, true, cell).clicked() {
                                self.run(|a| {
                                    let shape =
                                        styled_offset(&a.chosen(), sign * distance, corner)?;
                                    a.add(vec![shape], false);
                                    Ok(())
                                });
                            }
                        }
                    });
                });
            }
        });
        if image {
            return;
        }
        ui.collapsing("Caminhos e distribuição", |ui| {
            let cell = share(ui, 2, 30.);
            ui.horizontal_wrapped(|ui| {
                if push(ui, "Inverter sentido", true, cell).clicked() {
                    self.change(|shape| {
                        shape.make_editable();
                        for contour in &mut shape.curves {
                            contour.reverse();
                        }
                        shape.rebuild_paths();
                    });
                    self.pen = Default::default();
                }
                if push(ui, "Juntar caminhos", true, cell).clicked() {
                    let mut data = self.chosen();
                    let mut first = data.remove(0);
                    for other in data {
                        first.append_paths(other);
                    }
                    first.group = 0;
                    first.subgroups.clear();
                    first.text = None;
                    first.fill = first.paths.iter().all(closed) && first.fill;
                    self.add(vec![first], true)
                }
                if push(ui, "Separar caminhos", true, cell).clicked() {
                    let mut items = vec![];
                    for mut item in self.chosen() {
                        item.group = 0;
                        item.subgroups.clear();
                        item.text = None;
                        let mut curves = std::mem::take(&mut item.curves).into_iter();
                        for path in std::mem::take(&mut item.paths) {
                            let mut piece = item.clone();
                            piece.paths = vec![path];
                            piece.curves = curves.next().into_iter().collect();
                            items.push(piece)
                        }
                    }
                    self.add(items, true);
                }
                if push(ui, "Fechar linhas", true, cell).clicked() {
                    self.change(|s| {
                        if !s.curves.is_empty() {
                            for curve in &mut s.curves {
                                if !curve.closed && curve.can_close() {
                                    if curve.nodes.len() > 2
                                        && curve.nodes[0].point == curve.nodes.last().unwrap().point
                                    {
                                        let end = curve.nodes.pop().unwrap();
                                        curve.nodes[0].incoming = end.incoming;
                                    }
                                    curve.closed = true;
                                }
                            }
                            s.text = None;
                            s.rebuild_paths();
                            return;
                        }
                        for path in &mut s.paths {
                            if path.len() > 2 && !closed(path) {
                                path.push(path[0]);
                            }
                        }
                    })
                }
                if push(ui, "Abrir linhas", true, cell).clicked() {
                    self.change(|s| {
                        s.fill = false;
                        s.text = None;
                        if !s.curves.is_empty() {
                            for curve in &mut s.curves {
                                curve.closed = false;
                                curve.trim_ends();
                            }
                            s.rebuild_paths();
                            return;
                        }
                        for path in &mut s.paths {
                            if closed(path) {
                                path.pop();
                            }
                        }
                    })
                }
                if push(ui, "Suavizar", true, cell).clicked() {
                    self.change(|s| {
                        s.text = None;
                        for path in &mut s.paths {
                            if path.len() < 3 || path.len() > 50000 {
                                continue;
                            }
                            let looped = closed(path);
                            let mut pts = vec![];
                            if !looped {
                                pts.push(path[0])
                            }
                            for e in path.windows(2) {
                                for t in [0.25, 0.75] {
                                    pts.push(std::array::from_fn(|i| {
                                        e[0][i] * (1. - t) + e[1][i] * t
                                    }))
                                }
                            }
                            pts.push(if looped {
                                pts[0]
                            } else {
                                *path.last().unwrap()
                            });
                            *path = pts;
                        }
                    })
                }
                for (axis, label) in ["Distribuir na largura", "Distribuir na altura"]
                    .iter()
                    .enumerate()
                {
                    if push(ui, label, self.sel.len() > 2, cell).clicked() {
                        let mut order = self.sel.clone();
                        order.sort_by(|&a, &b| {
                            self.doc.shapes[a].bbox().center()[axis]
                                .total_cmp(&self.doc.shapes[b].bbox().center()[axis])
                        });
                        let start = self.doc.shapes[order[0]].bbox().center()[axis];
                        let end = self.doc.shapes[*order.last().unwrap()].bbox().center()[axis];
                        self.checkpoint();
                        for (k, &i) in order.iter().enumerate() {
                            let mut delta = [0.; 2];
                            let s = &mut self.doc.shapes[i];
                            delta[axis] = start
                                + (end - start) * k as f64 / (order.len() - 1) as f64
                                - s.bbox().center()[axis];
                            s.translate(delta);
                        }
                    }
                }
            });
            if bar(ui, "Texto ao longo da linha", true).clicked() {
                self.run(|a| {
                    ensure!(a.sel.len() == 2, "Selecione o texto e um caminho com Shift");
                    let data = a.chosen();
                    let text = data
                        .iter()
                        .find(|s| s.text.is_some())
                        .context("Selecione um texto editável")?;
                    let guide = data
                        .iter()
                        .find(|s| s.text.is_none())
                        .context("Selecione uma linha guia")?;
                    let result = deform_text(text, &guide.paths[0])?;
                    a.add(vec![result], false);
                    Ok(())
                })
            }
        });
    }
}

#[test]
fn refine_node_preserves_seam_and_history() {
    let mut app = App::default();
    let mut path = Contour::from_path(&Bounds::between([0.; 2], [8.; 2]).rect());
    path.nodes[3].outgoing = Some([4., 8.]);
    path.nodes[0].incoming = Some([4., 0.]);
    let original = Shape::from_curves("Teste", vec![path], INK);
    app.doc.shapes = vec![original.clone()];
    app.sel = vec![0];
    app.pen.selected = Some((0, 0, 3));
    app.refine_node(false);
    assert_eq!(app.selected_node(), Some([3., 4.]));
    let seam = app.doc.shapes[0].curves[0].nodes[4];
    assert!(seam.incoming.is_some() && seam.outgoing.is_some());
    app.refine_node(true);
    assert_eq!(app.doc.shapes[0].curves[0].nodes[0], seam);
    assert_eq!(app.pen.selected, Some((0, 0, 0)));
    app.history(true);
    app.history(true);
    assert_eq!(app.doc.shapes[0], original);
}

#[test]
fn styled_offset_corners() -> Result<()> {
    let square = [Shape::new(
        "Teste",
        vec![Bounds::between([0.; 2], [20.; 2]).rect()],
        INK,
    )];
    let miter = styled_offset(&square, 2., OffsetCorner::Miter)?;
    let bevel = styled_offset(&square, 2., OffsetCorner::Bevel)?;
    let round = styled_offset(&square, 2., OffsetCorner::Round)?;
    let nearest = |shape: &Shape| {
        shape.paths[0]
            .iter()
            .map(|&p| distance(p, [-2.; 2]))
            .fold(f64::INFINITY, f64::min)
    };
    assert!(nearest(&miter) < 0.001);
    assert!((nearest(&bevel) - 2.).abs() < 0.001);
    assert!((0.8..1.).contains(&nearest(&round)));
    assert!(distance(miter.bbox().size(), [24.; 2]) < 0.001);
    let inner = styled_offset(&square, -2., OffsetCorner::Miter)?;
    assert!(distance(inner.bbox().size(), [16.; 2]) < 0.001);
    assert!(styled_offset(&square, -12., OffsetCorner::Bevel).is_err());
    Ok(())
}

#[test]
fn sketch_patterns_clip_holes() -> Result<()> {
    let shape = Shape::new(
        "Teste",
        vec![
            Bounds::between([0.; 2], [20.; 2]).rect(),
            Bounds::between([6.; 2], [14.; 2]).rect(),
        ],
        INK,
    );
    for fill in [
        SketchFill::Grid,
        SketchFill::Stripe,
        SketchFill::Cross,
        SketchFill::Spiral,
    ] {
        let lines = sketch(&shape, fill, 0, 1., 17.)?;
        assert_eq!(lines.action, Action::Draw);
        assert!(lines.no_print && !lines.fill);
        for p in lines.paths {
            for pair in p.windows(2) {
                let mid: Pt = std::array::from_fn(|i| (pair[0][i] + pair[1][i]) * 0.5);
                assert!(!Bounds::between([6.001; 2], [13.999; 2]).contains(mid));
            }
        }
    }
    assert_eq!(sketch(&shape, SketchFill::None, 2, 1., 0.)?.paths.len(), 4);
    assert!(sketch(&shape, SketchFill::None, 0, 1., 0.).is_err());
    Ok(())
}

#[test]
fn dots_stay_inside_and_follow_the_edge() -> Result<()> {
    use geo::Contains;
    let ring = Shape::new(
        "Anel",
        vec![
            Bounds::between([10.; 2], [50.; 2]).rect(),
            Bounds::between([25.; 2], [35.; 2]).rect(),
        ],
        INK,
    );
    let area = ring.polygons();
    for pattern in 1..DOTS.len() {
        let spec = Dots {
            step: 2.5,
            edge: false,
            pattern,
        };
        let dots = dotted(&ring, spec)?;
        // Uma malha cobre a forma toda, até perto das quatro bordas.
        assert!(dots.paths.len() > 80, "{pattern} {}", dots.paths.len());
        let b = dots.bbox();
        assert!(
            b.min.iter().all(|v| *v < 14.5) && b.max.iter().all(|v| *v > 45.5),
            "{pattern} {b:?}"
        );
        for p in dots.paths.iter().flatten() {
            assert!(
                area.contains(&geo::Point::new(p[0], p[1])),
                "{pattern} {p:?}"
            );
        }
    }
    let edge = dotted(
        &ring,
        Dots {
            step: 2.5,
            edge: true,
            pattern: 0,
        },
    )?;
    assert_eq!(edge.paths.len(), 64 + 16);
    let c = sketch(&ring, SketchFill::Concentric, 0, 2., 0.)?;
    assert!(c.paths.len() >= 6);
    Ok(())
}
