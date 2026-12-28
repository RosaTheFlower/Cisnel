// SPDX-License-Identifier: GPL-3.0-or-later
#[path = "paper_canvas.rs"]
mod paper_canvas;
use crate::curves::{Contour, Handle, Node};
use crate::theme::{self, CLARO, ENCAIXE, GUIA, GUIA_ATIVA, SELECAO, t, tag};
use crate::ui::rgb;
use crate::{App, Gesture, Panel, Tool, freehand, model::*};
use anyhow::Context;
use eframe::egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, Sense, Stroke, Vec2, vec2};

fn constrain_line(a: Pt, b: Pt) -> Pt {
    let theta = (b[1] - a[1]).atan2(b[0] - a[0]);
    let step = std::f64::consts::FRAC_PI_4;
    let (sin, cos) = ((theta / step).round() * step).sin_cos();
    let length = distance(a, b);
    [a[0] + length * cos, a[1] + length * sin]
}
pub(crate) fn arc(b: Bounds, start: f64, sweep: f64) -> Contour {
    let center = b.center();
    let [x, y] = b.size().map(|v| v * 0.5);
    let steps = (sweep.abs() / 90.).ceil().max(1.) as usize;
    let step = sweep.to_radians() / steps as f64;
    let k = 4. / 3. * (step / 4.).tan();
    let mut nodes = Vec::new();
    for i in 0..=steps {
        let (sn, cs) = (start.to_radians() + step * i as f64).sin_cos();
        let [u, v] = [center[0] + x * cs, center[1] + y * sn];
        nodes.push(Node {
            point: [u, v],
            incoming: (i > 0).then_some([u + x * k * sn, v - y * k * cs]),
            outgoing: (i < steps).then_some([u - x * k * sn, v + y * k * cs]),
            look: 0,
        });
    }
    let closed = sweep.abs() == 360.;
    if closed {
        nodes[0].incoming = nodes.pop().unwrap().incoming;
    }
    Contour { nodes, closed }
}
pub(crate) fn rounded(b: Bounds, radius: f64) -> Contour {
    let [x, y] = b.min;
    let [u, v] = b.max;
    let r = radius.min((u - x) * 0.5).min((v - y) * 0.5);
    let mut nodes: Vec<Node> = vec![];
    for (i, c) in [
        [u - r, y + r],
        [u - r, v - r],
        [x + r, v - r],
        [x + r, y + r],
    ]
    .into_iter()
    .enumerate()
    {
        let corner = arc(Bounds::between(c, c).pad(r), 90. * i as f64 - 90., 90.);
        let mut pair = corner.nodes.into_iter();
        let start = pair.next().unwrap();
        if let Some(last) = nodes
            .last_mut()
            .filter(|n| distance(n.point, start.point) < 1e-8)
        {
            last.outgoing = start.outgoing;
        } else {
            nodes.push(start);
        }
        nodes.push(pair.next().unwrap());
    }
    if distance(nodes[0].point, nodes.last().unwrap().point) < 1e-8 {
        nodes[0].incoming = nodes.pop().unwrap().incoming;
    }
    Contour {
        nodes,
        closed: true,
    }
}
pub(crate) struct Inline {
    origin: Pt,
    index: Option<usize>,
    rect: Rect,
    focus: bool,
    previous: String,
}

impl App {
    pub(crate) fn begin_inline(&mut self, at: Pt, index: Option<usize>) {
        self.gesture = None;
        self.panel = Panel::Text;
        self.desktop.inspector = true;
        self.tool = Tool::Text;
        self.sel.clear();
        let previous = std::mem::take(&mut self.text);
        let mut origin = at;
        if let Some(i) = index
            && let Some(settings) = self.doc.shapes[i].text.clone()
        {
            self.sel.push(i);
            self.load_lettering(&settings);
            origin = self.doc.shapes[i].bbox().min;
        }
        self.inline = Some(Inline {
            origin,
            index,
            rect: Rect::NOTHING,
            focus: true,
            previous,
        });
    }
    pub(crate) fn finish_inline(&mut self, cancel: bool) {
        let Some(edit) = self.inline.take() else {
            return;
        };
        self.tool = Tool::Select;
        self.gesture = None;
        if cancel || self.text.trim().is_empty() {
            self.text = edit.previous;
            return;
        }
        self.run(|a| {
            if let Some(i) = edit.index {
                let mut s = a.doc.shapes.get(i).cloned().context("Texto removido")?;
                if s.text.as_ref().is_some_and(|old| old.content == a.text) {
                    return Ok(());
                }
                a.update_text(&mut s)?;
                a.checkpoint();
                a.doc.shapes[i] = s;
                a.sel = vec![i];
            } else {
                let mut s = a.styled_text(&a.text, a.color)?;
                let b = s.bbox().min;
                s.translate([edit.origin[0] - b[0], edit.origin[1] - b[1]]);
                a.add(vec![s], false);
            }
            Ok(())
        });
    }
    pub(crate) fn inline_keys(&mut self, ctx: &egui::Context) -> bool {
        let Some(edit) = &self.inline else {
            return false;
        };
        let (esc, done, save) = ctx.input(|i| {
            let save = i.modifiers.command && i.key_pressed(egui::Key::S);
            (
                i.key_pressed(egui::Key::Escape),
                save || !i.raw.dropped_files.is_empty()
                    || (i.modifiers.command && i.key_pressed(egui::Key::Enter))
                    || (i.pointer.any_pressed()
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| !edit.rect.contains(p))),
                save,
            )
        });
        if esc || done {
            ctx.memory_mut(|m| m.surrender_focus(egui::Id::new("inline_text")));
            self.finish_inline(esc);
            if save {
                self.run(|a| a.save(crate::output::PROJECT_EXT, false));
            }
        }
        true
    }
    fn inline_widget(&mut self, ui: &mut egui::Ui, view: &View, canvas: Rect) {
        let Some(edit) = &mut self.inline else {
            return;
        };
        let pos = view.screen(edit.origin);
        let size = ((self.pt * 25.4 / 72.) as f32 * view.k).clamp(14., 72.);
        let width = (self
            .text
            .lines()
            .map(|s| s.chars().count())
            .max()
            .unwrap_or(0) as f32
            * size
            * 0.76
            + size * 2.)
            .max(180.)
            .min(canvas.width().max(1.));
        let height = (size * 1.35 * (self.text.lines().count() + 1) as f32 + 8.)
            .min(canvas.height().max(1.));
        let rect = Rect::from_min_size(
            egui::pos2(
                pos.x.min(canvas.right() - width).max(canvas.left()),
                pos.y.min(canvas.bottom() - height).max(canvas.top()),
            ),
            vec2(width, height),
        );
        let id = egui::Id::new("inline_text");
        ui.scope(|ui| {
            // O texto é digitado no papel, que é claro nos dois temas.
            let look = ui.visuals_mut();
            look.extreme_bg_color = CLARO.painel;
            look.override_text_color = Some(CLARO.tinta);
            look.text_cursor.stroke.color = SELECAO;
            look.selection.bg_fill = CLARO.tinta_ativa;
            look.selection.stroke = Stroke::new(1_f32, SELECAO);
            let response = ui.put(
                rect,
                egui::TextEdit::multiline(&mut self.text)
                    .id(id)
                    .font(FontId::proportional(size))
                    .desired_width(width)
                    .desired_rows(1)
                    .hint_text("Digite aqui"),
            );
            edit.rect = response.rect;
            if edit.focus {
                response.request_focus();
                edit.focus = false;
            }
        });
    }
}
/// Vista em movimento. O zoom e a posição de verdade mudam na hora. Só o desenho
/// chega depois, e o clique vale para o que está na tela.
#[derive(Default)]
pub(crate) struct Glide {
    /// Projeto de `at`. Ao trocar, a vista não desliza.
    owner: usize,
    at: Option<(Vec2, f32)>,
    pub fit: bool,
    moving: bool,
}
impl Glide {
    pub(crate) fn step(
        &mut self,
        ctx: &egui::Context,
        owner: usize,
        held: bool,
        to: (Vec2, f32),
    ) -> (Vec2, f32) {
        let fit = std::mem::take(&mut self.fit);
        let now = self
            .at
            .filter(|_| self.owner == owner && !held && crate::motion::on(ctx));
        self.owner = owner;
        let (pan, zoom) = now.unwrap_or(to);
        // Rolar ou arrastar segue a mão. Mudar o zoom ou enquadrar desliza.
        self.moving = now.is_some() && (self.moving || fit || zoom != to.1) && (pan, zoom) != to;
        if !self.moving {
            self.at = Some(to);
            return to;
        }
        let time = ctx.input(|i| i.stable_dt).min(0.05);
        let k = 1. - (-time / 0.045).exp();
        let next = zoom * (to.1 / zoom).powf(k);
        // Com o zoom mudando, a posição acompanha em linha reta e o ponto fixo não foge.
        let span = to.1 - zoom;
        let share = if span.abs() > 1e-4 {
            (next - zoom) / span
        } else {
            k
        };
        let at = pan + (to.0 - pan) * share;
        let near = (to.1 / next).ln().abs() < 0.002 && (to.0 - at).length() < 0.5;
        let at = if near { to } else { (at, next) };
        self.at = Some(at);
        self.moving = !near;
        ctx.request_repaint();
        at
    }
    /// Muda a vista sem deslizar, quando o desenho não deve se mexer na tela.
    pub(crate) fn jump(&mut self, pan: Vec2, zoom: f32) {
        self.at = Some((pan, zoom));
        self.moving = false;
    }
}
impl App {
    pub(crate) fn zoom_center(&mut self, factor: f32) {
        let next = (self.zoom * factor).clamp(0.15, 24.);
        self.pan *= next / self.zoom;
        self.zoom = next;
    }
    fn zoom_region(&mut self, rect: Rect, area: Rect) {
        let center = rect.center();
        let factor = if area.width() < 4. || area.height() < 4. {
            1.5
        } else {
            ((rect.width() - 32.) / area.width()).min((rect.height() - 42.) / area.height())
        };
        let next = (self.zoom * factor).clamp(0.15, 24.);
        self.pan = (center + self.pan - area.center()) * (next / self.zoom);
        self.zoom = next;
    }
}
// Consume the current pass in document units, before mirroring and zoom.
fn preview_segment(path: &[Pt], remaining: &mut f64) -> Option<(usize, Pt)> {
    if *remaining <= 0. {
        return None;
    }
    for (i, pair) in path.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let length = distance(a, b);
        if length <= 0. {
            continue;
        }
        if *remaining <= length {
            let t = *remaining / length;
            *remaining = 0.;
            return Some((i + 1, std::array::from_fn(|j| a[j] + t * (b[j] - a[j]))));
        }
        *remaining -= length;
    }
    (path.len() >= 2).then(|| (path.len() - 1, path[path.len() - 1]))
}

fn holder_color(active: u8) -> Color32 {
    if active == 2 {
        CLARO.suporte2
    } else {
        CLARO.suporte1
    }
}

pub(crate) const SCROLL_WIDTH: f32 = 10.;

// Use the current event rather than smoothed deltas that can keep drifting after release.
pub(crate) fn wheel_navigation(
    ui: &egui::Ui,
    anchor: Vec2,
    pan: &mut Vec2,
    zoom: &mut f32,
    wheel_zoom: bool,
) {
    let (mut scroll, pinch, ctrl) = ui.input(|input| {
        let mut pinch = 1.;
        let mut ctrl = input.modifiers.command || input.modifiers.ctrl;
        for event in &input.events {
            match event {
                egui::Event::Zoom(factor) => pinch *= *factor,
                egui::Event::MouseWheel { modifiers, .. } => {
                    ctrl = modifiers.command || modifiers.ctrl
                }
                _ => {}
            }
        }
        (input.raw_scroll_delta, pinch, ctrl)
    });
    // egui has already converted Shift + wheel into a horizontal displacement.
    let factor = if ctrl != wheel_zoom {
        let amount = scroll.y;
        scroll.y = 0.;
        (amount * 0.002).exp()
    } else {
        1.
    };
    *pan += scroll;
    let next = (*zoom * factor * pinch).clamp(0.15, 24.);
    if next.is_finite() && next != *zoom {
        *pan = anchor - (anchor - *pan) * (next / *zoom);
        *zoom = next;
    }
}

fn scroll_canvas(ui: &mut egui::Ui, rect: Rect, extent: Vec2, pan: &mut Vec2) {
    // O trilho é a própria área de desenho; só a alça aparece.
    let track = theme::area();
    let thumb = t(ui).contorno;
    ui.painter().rect_filled(
        Rect::from_min_size(rect.max, Vec2::splat(SCROLL_WIDTH)),
        0.,
        track,
    );
    for axis in 0..2 {
        let length = rect.size()[axis];
        if length <= 4. {
            continue;
        }
        let mut rail = rect;
        rail.min[1 - axis] = rect.max[1 - axis];
        rail.max[1 - axis] += SCROLL_WIDTH;
        ui.painter().rect_filled(rail, 0., track);
        let response = ui.interact(
            rail,
            ui.id().with(("canvas_scroll", axis)),
            Sense::click_and_drag(),
        );
        // Leave more space for artwork to the right and below the cutting mat.
        let page = extent[axis];
        let dimension = if axis == 0 {
            (length * 0.212 + page * 2.55).max(length * 0.65)
        } else {
            length * 0.25 + page * 2.39
        };
        let origin = if length < 900. {
            0.5
        } else if axis == 0 {
            0.35
        } else {
            0.336
        };
        let before = (dimension * 2. * origin).max(pan[axis]);
        let after = (dimension * 2. * (1. - origin)).max(-pan[axis]);
        let range = (before + after) / 2.;
        let mut handle = rail;
        let size = (handle.size()[axis] * length / (length + 2. * range))
            .max(24.)
            .min(handle.size()[axis]);
        let travel = handle.size()[axis] - size;
        let start = handle.min[axis];
        let offset = |v: f32| start + travel * ((before - v) / (2. * range));
        if travel > 0.
            && let Some(pos) = response.interact_pointer_pos()
        {
            let id = response.id;
            if response.is_pointer_button_down_on() || response.drag_stopped() {
                let origin = response
                    .ctx
                    .input(|i| i.pointer.press_origin())
                    .unwrap_or(pos);
                let grab = ui.data_mut(|d| {
                    *d.get_temp_mut_or_insert_with(id, || {
                        let dist = origin[axis] - offset(pan[axis]);
                        if (0. ..=size).contains(&dist) {
                            dist
                        } else {
                            size / 2.
                        }
                    })
                });
                pan[axis] =
                    before - 2. * ((pos[axis] - start - grab) / travel).clamp(0., 1.) * range;
            }
        }
        if !response.is_pointer_button_down_on() {
            ui.data_mut(|d| d.remove::<f32>(response.id));
        }
        handle.min[axis] = offset(pan[axis]);
        handle.max[axis] = handle.min[axis] + size;
        // A alça fica fina até o ponteiro chegar perto.
        let held = response.hovered() || response.is_pointer_button_down_on();
        let near = crate::motion::fade(ui.ctx(), response.id.with("alça"), held);
        let mut thin = handle;
        thin.min[1 - axis] += 4. - 2. * near;
        thin.max[1 - axis] -= 2.;
        ui.painter().rect_filled(thin, 4., thumb);
    }
}

/// Junta ao traço todos os pontos que o mouse informou desde o quadro anterior.
fn hand_points(events: &[egui::Event], view: &View, trail: &mut Path) {
    let press = |e: &egui::Event| {
        matches!(
            e,
            egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                pressed: true,
                ..
            }
        )
    };
    // O que veio antes do clique não é do traço.
    let from = events.iter().rposition(press).map_or(0, |i| i + 1);
    for event in &events[from..] {
        match event {
            egui::Event::PointerMoved(pos) => {
                let at = view.world(*pos);
                if trail.last() != Some(&at) {
                    trail.push(at);
                }
            }
            egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                pressed: false,
                ..
            } => break,
            _ => {}
        }
    }
}

/// Menor ajuste que alinha uma borda ou o centro a uma peça vizinha ou à página.
fn smart_align(
    targets: &[Bounds],
    axis: usize,
    edges: &[f64; 3],
    tol: f64,
) -> Option<(f64, f64, Bounds)> {
    targets
        .iter()
        .flat_map(|t| [t.min[axis], t.center()[axis], t.max[axis]].map(|at| (at, *t)))
        .flat_map(|(at, t)| edges.map(|edge| (at - edge, at, t)))
        .filter(|(d, ..)| d.abs() <= tol)
        .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
}

const MAT_MARGIN: Vec2 = vec2(10.16, 20.1);

fn canvas_fit(area: Vec2, page: Vec2, turns: u8, mat: bool) -> f32 {
    let extent = turn(page + if mat { MAT_MARGIN * 2. } else { Vec2::ZERO }, turns).abs();
    // Leave room around the mat for the rulers and work surface.
    ((area.x * 0.908).min(area.x - 40.) / extent.x)
        .min((area.y * 0.908).min(area.y - 40.) / extent.y)
        .max(0.001)
}

pub(crate) fn turn(v: Vec2, turns: u8) -> Vec2 {
    match turns % 4 {
        1 => vec2(-v.y, v.x),
        2 => -v,
        3 => vec2(v.y, -v.x),
        _ => v,
    }
}
pub(crate) fn unturn([x, y]: Pt, turns: u8) -> Pt {
    match turns % 4 {
        1 => [y, -x],
        2 => [-x, -y],
        3 => [-y, x],
        _ => [x, y],
    }
}
/// Linha escura com um fio claro por baixo: aparece no papel, nas peças e na área escura.
pub(crate) fn seen_line(p: &egui::Painter, points: Vec<Pos2>, wide: f32) {
    p.add(egui::Shape::line(
        points.clone(),
        Stroke::new(wide + 2.25, CLARO.painel),
    ));
    p.add(egui::Shape::line(points, Stroke::new(wide, SELECAO)));
}
/// A área que o mouse está pegando. O cinza médio clareia o escuro e escurece o claro.
pub(crate) fn seen_area(p: &egui::Painter, r: Rect) {
    p.rect_filled(r, 0., Color32::from_rgba_premultiplied(34, 35, 38, 62));
    p.rect_stroke(
        r,
        0.,
        Stroke::new(3.5_f32, CLARO.painel),
        egui::StrokeKind::Middle,
    );
    p.rect_stroke(
        r,
        0.,
        Stroke::new(1.5_f32, SELECAO),
        egui::StrokeKind::Middle,
    );
}
fn dash_preview(points: &[Pos2], stroke: Stroke, pattern: &[f32], scale: f32) -> Vec<egui::Shape> {
    let period = pattern.iter().sum::<f32>() * scale;
    let length = points.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
    // Bound the preview cost and avoid stalled f32 steps on long segments.
    if period < 0.5
        || length / period * pattern.len() as f32 > 100000.
        || pattern
            .iter()
            .any(|&v| !v.is_finite() || v * scale <= length * f32::EPSILON)
    {
        return vec![egui::Shape::line(points.to_vec(), stroke)];
    }
    let (dashes, gaps): (Vec<_>, Vec<_>) = pattern
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0] * scale, pair[1] * scale))
        .unzip();
    let mut lines = Vec::new();
    egui::Shape::dashed_line_many_with_offset(points, stroke, &dashes, &gaps, 0., &mut lines);
    lines
}
// Clip a triangle to a linear-gradient band before interpolating vertex colors.
fn clip_band(input: &[(Pos2, f32)], out: &mut Vec<(Pos2, f32)>, level: f32, above: bool) {
    out.clear();
    let Some(&last) = input.last() else {
        return;
    };
    let mut prev = last;
    let inside = |t: f32| if above { t >= level } else { t <= level };
    for &next in input {
        if inside(prev.1) != inside(next.1) {
            out.push((
                prev.0.lerp(next.0, (level - prev.1) / (next.1 - prev.1)),
                level,
            ));
        }
        if inside(next.1) {
            out.push(next);
        }
        prev = next;
    }
}
fn gradient_mesh(
    mesh: &mut Mesh,
    vertices: &[(Pos2, f32)],
    indices: &[usize],
    stops: &[(f32, Color)],
    opacity: &[u8],
    alpha: f32,
) {
    let mut first = Vec::with_capacity(6);
    let mut second = Vec::with_capacity(6);
    for triangle in indices.as_chunks::<3>().0 {
        let input = triangle.map(|i| vertices[i]);
        let lo = input.iter().map(|v| v.1).fold(1., f32::min);
        let hi = input.iter().map(|v| v.1).fold(0., f32::max);
        for (index, band) in stops.windows(2).enumerate() {
            let opacity_at = |i: usize| opacity.get(i).copied().unwrap_or(100) as f32 / 100.;
            let (a0, a1) = (opacity_at(index), opacity_at(index + 1));
            let [(left, a), (right, b)] = [band[0], band[1]];
            if left >= right || lo > right || hi < left {
                continue;
            }
            clip_band(&input, &mut first, left, true);
            clip_band(&first, &mut second, right, false);
            if second.len() < 3 {
                continue;
            }
            let base = mesh.vertices.len() as u32;
            for &(pos, value) in &second {
                let t = ((value - left) / (right - left)).clamp(0., 1.);
                let c = std::array::from_fn(|i| {
                    (a[i] as f32 * (1. - t) + b[i] as f32 * t).round() as u8
                });
                mesh.colored_vertex(pos, rgb(c).gamma_multiply(alpha * (a0 * (1. - t) + a1 * t)));
            }
            for j in 2..second.len() as u32 {
                mesh.indices.extend([base, base + j - 1, base + j]);
            }
        }
    }
}
fn radial_image(s: &Shape, end: Color) -> egui::ColorImage {
    let stops = std::iter::once((0., s.color))
        .chain(s.appearance.gradient_stops.iter().copied())
        .chain([(1., end)])
        .collect::<Vec<_>>();
    let mut image = egui::ColorImage::new([257, 257], Color32::TRANSPARENT);
    for y in 0..=256 {
        for x in 0..=256 {
            let t = (x as f32 - 128.).hypot(y as f32 - 128.) / 128.;
            let j = stops
                .partition_point(|&(offset, _)| offset <= t)
                .min(stops.len() - 1);
            let (a, c) = stops[j - 1];
            let (b, d) = stops[j];
            let f = if b > a {
                ((t - a) / (b - a)).clamp(0., 1.)
            } else {
                1.
            };
            let mix = |x: u8, y: u8| (x as f32 * (1. - f) + y as f32 * f).round() as u8;
            let color = std::array::from_fn(|i| mix(c[i], d[i]));
            image[(x, y)] = rgb(color).gamma_multiply(
                mix(s.appearance.stop_alpha(j - 1), s.appearance.stop_alpha(j)) as f32 / 100.,
            );
        }
    }
    image
}
#[derive(Clone, Default)]
struct RadialCache {
    pass: u64,
    textures: std::collections::HashMap<egui::Id, (u64, egui::TextureHandle)>,
}
fn radial_texture(ctx: &egui::Context, s: &Shape, end: Color) -> egui::TextureId {
    let pass = ctx.cumulative_pass_nr();
    let cache_id = egui::Id::new("radial-fill-cache");
    let key = egui::Id::new((
        s.color,
        end,
        &s.appearance.gradient_alpha,
        s.appearance
            .gradient_stops
            .iter()
            .map(|(t, c)| (t.to_bits(), c))
            .collect::<Vec<_>>(),
    ));
    let hit = ctx.data_mut(|data| {
        let cache = data.get_temp_mut_or_default::<RadialCache>(cache_id);
        if cache.pass != pass {
            cache
                .textures
                .retain(|_, (last, _)| pass.saturating_sub(*last) <= 1);
            cache.pass = pass;
        }
        cache.textures.get_mut(&key).map(|(last, texture)| {
            *last = pass;
            texture.id()
        })
    });
    if let Some(id) = hit {
        return id;
    }
    let texture = ctx.load_texture("radial", radial_image(s, end), egui::TextureOptions::LINEAR);
    let id = texture.id();
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<RadialCache>(cache_id)
            .textures
            .insert(key, (pass, texture));
    });
    id
}
/// Só os pontos que se distinguem na tela. Milhares de pedras pequenas têm muitos por ponto
/// de tela, e desenhar todos deixa a vista pesada.
fn seen(points: impl Iterator<Item = Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = vec![];
    let mut last = None;
    for p in points {
        if out.last().is_none_or(|q| q.distance_sq(p) > 0.5) {
            out.push(p);
            last = None;
        } else {
            last = Some(p);
        }
    }
    out.extend(last);
    out
}
/// Uma peça com a textura dela, quando é imagem.
fn paint_shape(
    p: &egui::Painter,
    view: &View,
    images: &crate::images::Images,
    s: &Shape,
    shade: bool,
) {
    let Some(data) = &s.raster else {
        let paper = (s.paper.as_ref()).filter(|_| s.fill && !shade);
        let paper = paper.and_then(|paper| Some((&**paper, images.texture(&paper.shown())?)));
        return view.draw_with(p, s, paper);
    };
    if let Some(id) = images.texture(data)
        && p.clip_rect().intersects(view.rect(s.frame()).expand(2.))
    {
        let [r, g, b] = if shade { s.color } else { [255; 3] };
        picture(p, view, s, id, Color32::from_rgb(r, g, b));
    }
}
pub(crate) struct View {
    turns: u8,
    origin: Pos2,
    pub(crate) k: f32,
}
impl View {
    pub(crate) fn screen(&self, [x, y]: Pt) -> Pos2 {
        self.origin + turn(vec2(x as f32, y as f32), self.turns) * self.k
    }
    pub(crate) fn world(&self, p: Pos2) -> Pt {
        let d = (p - self.origin) / self.k;
        unturn([d.x as f64, d.y as f64], self.turns)
    }
    fn axis(&self, axis: usize) -> usize {
        axis ^ usize::from(self.turns & 1)
    }
    pub(crate) fn rect(&self, b: Bounds) -> Rect {
        Rect::from_two_pos(self.screen(b.min), self.screen(b.max))
    }
    fn visible_bounds(&self, clip: Rect, s: &Shape) -> Option<(Bounds, bool)> {
        let bounds = bounds([s])?;
        let rect = self.rect(bounds);
        let fill_visible = clip.intersects(rect.expand(2.));
        // Allow for stroke joins and antialiasing even when the fill is offscreen.
        let stroke_visible = !s.fill || s.appearance.edge.is_some() || !s.looks.is_empty();
        let wide = (s.looks.iter().map(|l| l.width)).fold(s.appearance.width, f32::max);
        let margin = (wide * self.k).max(1.1) + 2.;
        (fill_visible || (stroke_visible && clip.intersects(rect.expand(margin))))
            .then_some((bounds, fill_visible))
    }

    fn draw(&self, p: &egui::Painter, s: &Shape) {
        self.draw_with(p, s, None);
    }
    fn draw_with(
        &self,
        p: &egui::Painter,
        s: &Shape,
        paper: Option<(&crate::paper::Paper, egui::TextureId)>,
    ) {
        let Some((bounds, fill_visible)) = self.visible_bounds(p.clip_rect(), s) else {
            return;
        };
        if s.appearance.behind {
            self.outline(p, s);
        }
        if s.fill && fill_visible {
            self.fill(p, s, bounds);
            if let Some((paper, id)) = paper {
                self.paper(p, s, paper, id);
            }
        }
        if !s.appearance.behind {
            self.outline(p, s);
        }
    }
    /// O papel de fundo, só dentro da forma.
    fn paper(
        &self,
        p: &egui::Painter,
        s: &Shape,
        paper: &crate::paper::Paper,
        id: egui::TextureId,
    ) {
        let alpha = f32::from(paper.opacity) * f32::from(s.appearance.opacity) / 10_000.;
        let ink = Color32::WHITE.gamma_multiply(alpha);
        let uv = paper.uv();
        // Longe da origem o número grande perderia a parte quebrada em 32 bits.
        let base = if paper.repeat {
            uv(s.bbox().center()).map(f64::floor)
        } else {
            [0.; 2]
        };
        let mut mesh = Mesh::with_texture(id);
        for t in crate::stroke_mesh::fill(p.ctx(), s).iter() {
            let offset = mesh.vertices.len() as u32;
            for &v in t.vertices.as_chunks::<2>().0 {
                let at = uv(v);
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: self.screen(v),
                    uv: egui::pos2((at[0] - base[0]) as f32, (at[1] - base[1]) as f32),
                    color: ink,
                });
            }
            let turns = t.triangle_indices.iter();
            mesh.indices.extend(turns.map(|&i| offset + i as u32));
        }
        if !mesh.indices.is_empty() {
            p.add(egui::Shape::mesh(mesh));
        }
    }
    fn fill(&self, p: &egui::Painter, s: &Shape, bounds: Bounds) {
        let alpha = s.appearance.paint_alpha(true) as f32 / 100.;
        let color = rgb(s.color).gamma_multiply(alpha);
        let [a, b] = s.appearance.gradient_axis(bounds);
        let d = [b[0] - a[0], b[1] - a[1]];
        let norm = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let radial = s.appearance.gradient.zip(s.appearance.radial_gradient);
        let mut mesh = radial.map_or_else(Mesh::default, |(end, _)| {
            Mesh::with_texture(radial_texture(p.ctx(), s, end))
        });
        for t in crate::stroke_mesh::fill(p.ctx(), s).iter() {
            if let Some((_, params)) = radial {
                let offset = mesh.vertices.len() as u32;
                let size = bounds.size();
                for &v in t.vertices.as_chunks::<2>().0 {
                    let uv: [f32; 2] = std::array::from_fn(|i| {
                        let local = (v[i] - bounds.min[i]) / size[i].max(1e-12);
                        (0.5 + (local - params[i]) * 128. / (257. * params[i + 2])) as f32
                    });
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: self.screen(v),
                        uv: uv.into(),
                        color: Color32::WHITE.gamma_multiply(alpha),
                    });
                }
                mesh.indices
                    .extend(t.triangle_indices.iter().map(|&i| offset + i as u32));
                continue;
            }
            if let Some(end) = s.appearance.gradient
                && (!s.appearance.gradient_stops.is_empty()
                    || !s.appearance.gradient_alpha.is_empty())
            {
                let stops = std::iter::once((0., s.color))
                    .chain(s.appearance.gradient_stops.iter().copied())
                    .chain([(1., end)])
                    .collect::<Vec<_>>();
                let vertices = t
                    .vertices
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&v| {
                        let value =
                            (((v[0] - a[0]) * d[0] + (v[1] - a[1]) * d[1]) / norm).clamp(0., 1.);
                        (self.screen(v), value as f32)
                    })
                    .collect::<Vec<_>>();
                gradient_mesh(
                    &mut mesh,
                    &vertices,
                    &t.triangle_indices,
                    &stops,
                    &s.appearance.gradient_alpha,
                    alpha,
                );
                continue;
            }
            let offset = mesh.vertices.len() as u32;
            for v in t.vertices.as_chunks::<2>().0 {
                let vertex_color = if let Some(end) = s.appearance.gradient {
                    let t = (((v[0] - a[0]) * d[0] + (v[1] - a[1]) * d[1]) / norm).clamp(0., 1.);
                    rgb(std::array::from_fn(|i| {
                        (s.color[i] as f64 * (1. - t) + end[i] as f64 * t).round() as u8
                    }))
                    .gamma_multiply(alpha)
                } else {
                    color
                };
                mesh.colored_vertex(self.screen([v[0], v[1]]), vertex_color)
            }
            mesh.indices
                .extend(t.triangle_indices.iter().map(|&i| offset + i as u32));
        }
        if !mesh.indices.is_empty() {
            p.add(egui::Shape::mesh(mesh));
        }
    }
    fn outline(&self, p: &egui::Painter, s: &Shape) {
        if s.mixed() {
            for line in s.parts().iter().filter(|l| !l.fill) {
                self.outline(p, line);
            }
            return;
        }
        if s.fill && s.appearance.edge.is_none() {
            return;
        }
        let stroke = Stroke::new(
            (s.appearance.width * self.k).max(1.1),
            rgb(if s.fill {
                s.appearance.edge.unwrap_or(s.color)
            } else {
                s.color
            })
            .gamma_multiply(s.appearance.paint_alpha(false) as f32 / 100.),
        );
        let pattern = s.appearance.dashed.then(|| s.appearance.dash_pattern());
        // Traço grosso mostra as quinas e as pontas. No fino elas não aparecem.
        let many = pattern.as_ref().is_some_and(|pattern| {
            let long: f64 = s
                .paths
                .iter()
                .flat_map(|p| p.windows(2))
                .map(|e| distance(e[0], e[1]))
                .sum();
            let turns = long / f64::from(pattern.iter().sum::<f32>()).max(1e-6);
            turns * pattern.len() as f64 > 4000.
        });
        if stroke.width >= 2. && !many && crate::stroke_mesh::shaped(s) {
            let area = crate::stroke_mesh::area(p.ctx(), s, f64::from(s.appearance.width));
            p.add(egui::Shape::mesh(
                area.mesh(|pt| self.screen(pt), stroke.color),
            ));
            return;
        }
        for path in &s.paths {
            let points: Vec<_> = path.iter().map(|&pt| self.screen(pt)).collect();
            if let Some(pattern) = &pattern {
                p.extend(dash_preview(&points, stroke, pattern, self.k));
            } else if closed(path) && points.len() > 3 {
                // Começa no meio de um lado, para a emenda não cair numa quina.
                let mid = points[0].lerp(points[1], 0.5);
                let mut turn = vec![mid];
                turn.extend(&points[1..]);
                turn.push(mid);
                p.add(egui::Shape::line(turn, stroke));
            } else {
                p.add(egui::Shape::line(points, stroke));
            }
        }
    }
    /// Lado da base que entra primeiro na máquina, na margem de cima.
    fn entry_edge(&self, p: &egui::Painter, base: Pt, ink: Color32) {
        let center = self.screen([base[0] / 2., -11.]);
        let at = |x: f32, y: f32| center + turn(vec2(x, y), self.turns);
        let font = FontId::proportional((6. * self.k).clamp(8.5, 15.));
        let text = p.layout_no_wrap("Entra primeiro".into(), font, ink);
        let half = text.size() / 2.;
        let mut gap = 0.;
        // Com a base muito pequena na tela ficam só as duas pontas.
        if self.k > 0.55 {
            gap = half.x + 8.;
            let angle = f32::from(self.turns) * std::f32::consts::FRAC_PI_2;
            let shape = egui::epaint::TextShape::new(at(-half.x, -half.y), text, ink);
            p.add(shape.with_angle(angle));
        }
        let u = (2. * self.k).clamp(2., 5.);
        for side in [-1., 1.] {
            let x = side * (gap + 2. * u);
            let points = [(-2. * u, u), (0., -u), (2. * u, u)].map(|(dx, y)| at(x + dx, y));
            p.line(points.to_vec(), Stroke::new(1.75_f32, ink));
        }
    }
    fn grid(&self, p: &egui::Painter, rect: Rect, app: &App, base: Pt) {
        let size = app.doc.size;
        let page = Rect::from_two_pos(self.origin, self.screen(size));
        let cut = app.panel == Panel::Cut;
        let c = theme::of(p.ctx());
        p.rect_filled(rect, 0., theme::area());
        let line = c.base_tinta;
        // Com várias pranchetas, a base cobriria as vizinhas. Ela aparece no Enviar.
        if app.fleet.setup.mat != "no_mat" && (cut || app.doc.board_count() < 2) {
            let grid = Rect::from_two_pos(self.origin, self.screen(base));
            let mat = grid.expand2(turn(MAT_MARGIN, self.turns).abs() * self.k);
            let radius = 6. * self.k;
            p.rect_filled(mat, radius, c.base);
            p.rect_stroke(
                mat,
                radius,
                Stroke::new(1_f32, c.contorno),
                egui::StrokeKind::Inside,
            );
            self.entry_edge(p, base, line);
            if !cut {
                let steps = base.map(|v| (v / 25.4).round() as usize);
                let thin = Stroke::new(1_f32, line.gamma_multiply(0.6));
                let arm = (self.k as f64).max(2.) / self.k as f64;
                let segment = |a: Pt, b: Pt| p.line_segment([self.screen(a), self.screen(b)], thin);
                // Uma cruz a cada polegada, em vez da malha inteira.
                for x in (1..steps[0]).map(|i| 25.4 * i as f64) {
                    for y in (1..steps[1]).map(|i| 25.4 * i as f64) {
                        segment([x - arm, y], [x + arm, y]);
                        segment([x, y - arm], [x, y + arm]);
                    }
                }
                for axis in 0..2 {
                    for i in 1..=steps[axis] {
                        let along = 25.4 * i as f64;
                        let at = |across: f64| {
                            let mut q = [across; 2];
                            q[axis] = along;
                            q
                        };
                        if i < steps[axis] {
                            let far = base[1 - axis];
                            segment(at(0.), at(2. * arm));
                            segment(at(far), at(far - 2. * arm));
                        }
                        if self.k > 0.6 {
                            let offset = if axis == 0 {
                                vec2(-8., 8.)
                            } else {
                                vec2(8., -8.)
                            };
                            p.text(
                                self.screen(at(0.)) + turn(offset, self.turns),
                                Align2::CENTER_CENTER,
                                i.to_string(),
                                FontId::proportional(9.),
                                line,
                            );
                        }
                    }
                }
                p.rect_stroke(grid, 0., thin, egui::StrokeKind::Inside);
            }
        }
        let [r, g, b] = if cut { [255; 3] } else { app.desktop.paper };
        p.rect_filled(
            page,
            0.,
            // A folha tem a cor escolhida pela pessoa.
            Color32::from_rgba_unmultiplied(
                r,
                g,
                b,
                if cut {
                    255
                } else {
                    (255. * (1. - app.desktop.reveal as f32 / 100.)) as u8
                },
            ),
        );
        // Sobre papel escuro, as linhas de apoio usam os tons claros.
        let dark = [r, g, b].iter().map(|&v| u32::from(v)).sum::<u32>() < 300;
        let on_paper = if dark { &theme::ESCURO } else { &CLARO };
        p.rect_stroke(
            page,
            0.,
            Stroke::new(1_f32, c.borda),
            egui::StrokeKind::Outside,
        );
        if app.desktop.print_border && !cut {
            let area = page.shrink(app.desktop.print_margin as f32 * self.k);
            if area.is_positive() {
                let ring = [
                    area.left_top(),
                    area.right_top(),
                    area.right_bottom(),
                    area.left_bottom(),
                    area.left_top(),
                ];
                p.extend(egui::Shape::dotted_line(&ring, on_paper.apoio, 5., 0.9));
            }
        }
        let [r, g, b] = app.desktop.grid_color;
        let ink_of = |alpha: u8| Color32::from_rgba_unmultiplied(r, g, b, alpha);
        if app.grid && app.desktop.isometric && !cut {
            let clip = p.with_clip_rect(page.intersect(p.clip_rect()));
            let mut step = app.step;
            while step * (self.k as f64) < 9. {
                step *= 2.;
            }
            let ink = Stroke::new(1_f32, ink_of(70));
            let tan = 30f64.to_radians().tan();
            let rise = size[0] * tan;
            let pitch = step / 30f64.to_radians().cos();
            for i in 0..=(size[0] / step).floor() as usize {
                let x = i as f64 * step;
                clip.line_segment([self.screen([x, 0.]), self.screen([x, size[1]])], ink);
            }
            for i in -((rise / pitch).ceil() as i64)..=((size[1] + rise) / pitch).ceil() as i64 {
                let y = i as f64 * pitch;
                clip.line_segment(
                    [self.screen([0., y]), self.screen([size[0], y + rise])],
                    ink,
                );
                clip.line_segment(
                    [self.screen([0., y]), self.screen([size[0], y - rise])],
                    ink,
                );
            }
        } else if app.grid && !cut {
            let parts = usize::from(app.desktop.grid_parts.max(1));
            for axis in 0..2 {
                // As divisões somem primeiro quando o zoom diminui.
                let fine = app.step / parts as f64 * f64::from(self.k) >= 5.;
                let parts = if fine { parts } else { 1 };
                let mut step = app.step / parts as f64;
                while step * (self.k as f64) < 5. {
                    step *= 2.
                }
                for i in 0..=(size[axis] / step).floor() as usize {
                    let mut a = [0.; 2];
                    let mut b = size;
                    a[axis] = step * i as f64;
                    b[axis] = a[axis];
                    p.line_segment(
                        [self.screen(a), self.screen(b)],
                        Stroke::new(1_f32, ink_of(if i % parts == 0 { 105 } else { 40 })),
                    );
                }
            }
        }
        if cut || app.desktop.border {
            let border = page.shrink((1.5 * self.k).min(page.width().min(page.height()) * 0.45));
            let ink = on_paper.apoio;
            let arm = (8. * self.k).min(border.width().min(border.height()) * 0.3);
            let corners = [
                border.left_top(),
                border.right_top(),
                border.right_bottom(),
                border.left_bottom(),
            ];
            for i in 0..4 {
                let (a, b) = (corners[i], corners[(i + 1) % 4]);
                let along = (b - a).normalized() * arm;
                for (from, to) in [(a, a + along), (b - along, b)] {
                    p.line_segment([from, to], Stroke::new(1.75_f32, ink));
                }
                let thin = Stroke::new(1_f32, ink.gamma_multiply(0.6));
                p.extend(egui::Shape::dashed_line(
                    &[a + along, b - along],
                    thin,
                    4.,
                    4.,
                ));
            }
        }
    }
    /// As réguas ficam por cima das peças e das guias.
    fn rulers(&self, p: &egui::Painter, rect: Rect, app: &App) {
        let sign = turn(vec2(1., 1.), self.turns);
        rulers(p, rect, self.origin, self.k, sign, app.settings.unit);
    }
}
/// Réguas em cima e à direita, para o Desenhar e o Avançado.
/// `k` diz quantos pontos da tela valem 1 mm.
pub(crate) fn rulers(
    p: &egui::Painter,
    rect: Rect,
    origin: Pos2,
    k: f32,
    sign: Vec2,
    unit: crate::settings::Unit,
) {
    let c = theme::of(p.ctx());
    let mut scale = match unit {
        crate::settings::Unit::Inch => 25.4 / 10.,
        _ => 1.,
    };
    while scale * k < 4. {
        scale *= 2.;
    }
    let pitch = scale * k;
    for axis in 0..2 {
        let (lo, hi, zero) = if axis == 0 {
            (rect.left(), rect.right(), origin.x)
        } else {
            (rect.top(), rect.bottom(), origin.y)
        };
        let strip = if axis == 0 {
            Rect::from_min_max(rect.left_top(), rect.right_top() + vec2(0., 17.))
        } else {
            Rect::from_min_max(rect.right_top() - vec2(20., 0.), rect.right_bottom())
        };
        p.rect_filled(strip, 0., c.painel);
        for i in ((lo - zero) / pitch).floor() as i32..=((hi - zero) / pitch).ceil() as i32 {
            let mark = zero + i as f32 * pitch;
            let len = if i % 10 == 0 {
                6.
            } else if i % 5 == 0 {
                4.
            } else {
                2.
            };
            let (a, d, t) = if axis == 0 {
                (
                    egui::pos2(mark, strip.bottom()),
                    vec2(0., -len),
                    egui::pos2(mark, strip.top() + 6.),
                )
            } else {
                (
                    egui::pos2(strip.left(), mark),
                    vec2(len, 0.),
                    egui::pos2(strip.right() - 9., mark),
                )
            };
            p.line_segment([a, a + d], Stroke::new(1_f32, c.apoio));
            if i % 10 == 0 {
                let value = sign[axis] * scale * i as f32 / unit.factor() as f32;
                p.text(
                    t,
                    Align2::CENTER_CENTER,
                    format!("{value:.0}"),
                    FontId::proportional(9.),
                    c.tinta,
                );
            }
        }
    }
}
pub(crate) fn mat_size(mat: &str, page: Pt) -> Pt {
    match mat {
        "cameo_12x12" => [304.8; 2],
        "cameo_12x24" => [304.8, 609.6],
        "cameo_plus_15x15" => [381.; 2],
        "cameo_pro_24x24" => [609.6; 2],
        "portrait_8x12" => [203.2, 304.8],
        "portrait_8_5x12" | "joy_xtra_8_5x12" => [215.9, 304.8],
        "joy_4_5x6_5" => [114.3, 165.1],
        "joy_4_5x12" => [114.3, 304.8],
        "cricut_12x12" => [304.8; 2],
        "cricut_12x24" => [304.8, 609.6],
        _ => page,
    }
}
fn anchors(b: Bounds) -> [Pt; 8] {
    let [x, y] = b.min;
    let [u, v] = b.max;
    let [cx, cy] = b.center();
    [
        [x, y],
        [cx, y],
        [u, y],
        [u, cy],
        [u, v],
        [cx, v],
        [x, v],
        [x, cy],
    ]
}
/// Quanto de `all` cabe em `b`, de 0 a 1. Uma linha reta conta pelo comprimento.
fn inside(b: Bounds, all: Bounds) -> f64 {
    (0..2)
        .map(|i| {
            let size = all.max[i] - all.min[i];
            let part = b.max[i].min(all.max[i]) - b.min[i].max(all.min[i]);
            if size < 1e-6 {
                f64::from(u8::from(part >= 0.))
            } else {
                (part / size).clamp(0., 1.)
            }
        })
        .product()
}
fn angle(center: Pt, at: Pt) -> f64 {
    (at[1] - center[1]).atan2(at[0] - center[0]).to_degrees()
}
/// Ponto parado e escala de um arraste. Com `middle`, o centro fica parado.
/// Passar do outro lado espelha a peça.
fn resize_coords(b: Bounds, index: usize, at: Pt, lock: bool, middle: bool) -> (Pt, Pt) {
    let handles = anchors(b);
    let anchor = if middle {
        b.center()
    } else {
        handles[(index + 4) % 8]
    };
    let least = |v: f64| {
        if v.abs() < 0.001 {
            0.001_f64.copysign(v)
        } else {
            v
        }
    };
    let handle = handles[index];
    let mut scale: Pt = std::array::from_fn(|i| {
        let span = handle[i] - anchor[i];
        if span.abs() < 1e-6 {
            1.
        } else {
            least((at[i] - anchor[i]) / span)
        }
    });
    if lock {
        let mut num = 0.;
        let mut den = 0.;
        for i in 0..2 {
            let d = handle[i] - anchor[i];
            num += d * (at[i] - anchor[i]);
            den += d * d;
        }
        if den > 1e-9 {
            scale = [least(num / den); 2]
        }
    }
    (anchor, scale)
}
impl App {
    pub(crate) fn drawing(&self, a: Pt, b: Pt, trail: &Path, shift: bool, alt: bool) -> Shape {
        let mut s = self.build_drawing(a, b, trail, shift, alt);
        if self.settings.outline_only {
            s.fill = false;
        }
        self.dress(&mut s);
        s
    }
    /// Traço e cor das novas formas.
    pub(crate) fn dress(&self, s: &mut Shape) {
        if s.fill {
            s.appearance.edge = (!self.desktop.line_off).then_some(self.desktop.line_color)
        } else {
            s.color = self.desktop.line_color;
        }
        s.appearance.width = self.desktop.line_pt * 25.4 / 72.;
        s.appearance.set_dashes(&self.desktop.line_dash);
    }
    fn build_drawing(&self, a: Pt, mut b: Pt, trail: &Path, shift: bool, alt: bool) -> Shape {
        if shift && matches!(self.tool, Tool::Line | Tool::Wave | Tool::Zigzag) {
            b = constrain_line(a, b);
        }
        let from_center = matches!(
            self.tool,
            Tool::Rect | Tool::Rounded | Tool::Ellipse | Tool::Star | Tool::Polygon | Tool::Figure
        );
        if shift && from_center {
            let side = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
            b = std::array::from_fn(|i| a[i] + side.copysign(b[i] - a[i]));
        }
        let bounds = Bounds::between(
            if alt && from_center {
                [2. * a[0] - b[0], 2. * a[1] - b[1]]
            } else {
                a
            },
            b,
        );
        if let Some(kind) = self.figure_tool()
            && bounds.size().iter().all(|v| *v > 1e-6)
        {
            let values = self.figures[usize::from(kind)];
            return crate::figures::Figure::new(kind, values, bounds).shape(self.color);
        }
        let (name, path) = match self.tool {
            Tool::Rect => ("Retângulo", bounds.rect()),
            Tool::Ellipse => {
                return Shape::from_curves("Elipse", vec![arc(bounds, -90., 360.)], self.color);
            }
            Tool::Wave | Tool::Zigzag => {
                use crate::line_tools::{WAVE, ZIGZAG, wave};
                let sharp = self.tool == Tool::Zigzag;
                let name = if sharp { ZIGZAG } else { WAVE };
                let line = wave(a, b, self.util.wave, sharp);
                return Shape::from_curves(name, vec![line], self.color);
            }
            Tool::Pencil | Tool::Erase | Tool::Smooth => ("Traço", trail.clone()),
            Tool::Knife if self.util.knife == 1 => ("Corte", trail.clone()),
            Tool::Knife if self.util.knife == 2 => ("Corte", bounds.rect()),
            Tool::Knife if self.util.knife == 3 => ("Corte", radial(bounds, 96, false)),
            _ => ("Linha", vec![a, b]),
        };
        Shape::new(name, vec![path], self.color)
    }
    /// Ferramentas que seguem a mão, e não a grade.
    fn by_hand(&self) -> bool {
        matches!(self.tool, Tool::Pencil | Tool::Smooth | Tool::Erase)
            || self.tool == Tool::Knife && self.util.knife == 1
    }
    fn start_gesture(&mut self, at: Pt, snap: Pt, view: &View, m: egui::Modifiers) {
        if self.reshape_press(at, view) {
            return;
        }
        let (shift, copy) = (self.settings.picks(m), self.settings.copies(m));
        let tol = 7. / view.k as f64;
        if matches!(self.tool, Tool::Bezier | Tool::Polyline) {
            let draft = &mut self.pen.draft;
            if draft.can_close() && distance(draft.nodes[0].point, at) < tol {
                self.finish_pen(true);
            } else if draft.nodes.last().is_none_or(|n| n.point != snap) {
                draft.nodes.push(Node::corner(snap));
                self.pen.press = (self.tool == Tool::Bezier).then_some(at);
                self.gesture = Some(Gesture::Pen);
            }
            return;
        }
        if self.staking() {
            self.stake_press(snap, m.shift);
            if self.staking() {
                self.gesture = Some(Gesture::Stake);
            }
            return;
        }
        if self.images.pick_area
            && self.tool == Tool::Select
            && self.panel == Panel::Image
            && self.desktop.inspector
        {
            self.gesture = Some(Gesture::Select(at));
            return;
        }
        if self.tool == Tool::Lasso {
            if !shift {
                self.sel.clear();
            }
            self.gesture = Some(Gesture::Lasso(vec![at]));
            return;
        }
        if self.tool == Tool::Magnet {
            self.magnet_click(at);
            return;
        }
        if self.tool == Tool::Dropper {
            self.pick_look(at, tol * 0.7);
            return;
        }
        if self.tool == Tool::Edit {
            self.pen.selected = None;
            self.pen.press = None;
            if let Some((i, j, k, h)) = self.node_at(at, tol, view.k) {
                if !shift && !self.pen.lines.contains(&(i, j)) {
                    self.pen.lines = vec![(i, j)];
                }
                self.pen.selected = Some((i, j, k));
                self.gesture = Some(Gesture::Node(i, j, k, h));
                return;
            }
            if let Some(line) = self.line_at(at, tol * 0.7) {
                if shift || !self.pen.lines.contains(&line) {
                    self.pick_line(line, shift);
                }
                let lines = self.picked_lines();
                if !lines.is_empty() {
                    let was = |l: &crate::lines::LineId| (*l, self.contour(*l).into_owned());
                    self.gesture = Some(Gesture::Lines(snap, lines.iter().map(was).collect()));
                }
                return;
            }
            self.pen.lines.clear();
        }
        if matches!(self.tool, Tool::Select | Tool::Edit) {
            if let Some(knob) = self.shadow_knob()
                && distance(at, knob) < tol * 1.5
            {
                self.checkpoint();
                self.gesture = Some(Gesture::Shadow(at));
                return;
            }
            if self.tool == Tool::Select && self.grab_paper(at, view) {
                return;
            }
            if self.tool == Tool::Select
                && let Some((grip, arc)) = self.arc_grip(at, tol)
            {
                self.checkpoint();
                self.gesture = Some(Gesture::Bow(grip, arc));
                return;
            }
            if self.tool == Tool::Select
                && let Some(b) = self.bbox()
            {
                if self.settings.show_pivot && distance(self.pivot(b), at) < tol {
                    self.gesture = Some(Gesture::Center(b));
                    return;
                }
                let rotation = view.world(view.rect(b).center_top() - vec2(0., 24.));
                if distance(at, rotation) < tol {
                    self.checkpoint();
                    let center = self.pivot(b);
                    self.gesture = Some(Gesture::Rotate(center, angle(center, at), self.chosen()));
                    return;
                }
                if let Some(index) = anchors(b).iter().position(|&pt| distance(pt, at) < tol) {
                    self.checkpoint();
                    self.gesture = Some(Gesture::Resize(b, index, self.chosen()));
                    return;
                }
            }
            let hit = self
                .doc
                .shapes
                .iter()
                .rposition(|s| !s.hidden && !s.locked && s.hit(at, tol * 0.7));
            if let Some(i) = hit {
                self.tapped = (shift && self.sel.contains(&i)).then_some(i);
                if !self.sel.contains(&i) {
                    self.choose(i, shift)
                }
                if !self.sel.is_empty() {
                    let targets = self.snap_targets();
                    self.gesture = Some(Gesture::Move(snap, self.chosen(), targets, copy))
                }
            } else {
                if !shift {
                    self.sel.clear()
                }
                self.gesture = Some(Gesture::Select(at))
            }
        } else {
            let from = if self.by_hand() { at } else { snap };
            self.gesture = Some(Gesture::Draw(from, vec![from]))
        }
    }
    fn drag(
        &mut self,
        snap: Pt,
        at: Pt,
        delta: Vec2,
        release: bool,
        view: &View,
        p: &egui::Painter,
    ) {
        let Some(mut gesture) = self.gesture.take() else {
            return;
        };
        match &mut gesture {
            Gesture::Zoom(origin, rect, start_zoom, start_pan) => {
                let pointer = p
                    .ctx()
                    .input(|i| i.pointer.interact_pos())
                    .unwrap_or(*origin);
                if self.tool == Tool::ZoomDrag {
                    let rel = *origin - rect.center();
                    self.zoom =
                        (*start_zoom * ((origin.y - pointer.y) * 0.009).exp()).clamp(0.15, 24.);
                    self.pan = rel - (rel - *start_pan) * (self.zoom / *start_zoom);
                } else if self.tool == Tool::ZoomBox {
                    let area = Rect::from_two_pos(*origin, rect.clamp(pointer));
                    if release {
                        self.zoom_region(*rect, area);
                        self.tool = Tool::Select;
                    } else {
                        seen_area(p, area);
                    }
                }
                p.ctx().request_repaint();
            }
            Gesture::Guide(_, _) => {}
            Gesture::Pan(previous, button) => {
                // On a short drag, press and release may arrive in one frame.
                // Ignore pointer movement after the captured button was released.
                let (pos, down) = p.ctx().input(|i| {
                    let released_at = i.events.iter().find_map(|e| match e {
                        egui::Event::PointerButton {
                            pos,
                            button: b,
                            pressed: false,
                            ..
                        } if b == button => Some(*pos),
                        _ => None,
                    });
                    (
                        released_at.or_else(|| i.pointer.interact_pos()),
                        i.pointer.button_down(*button),
                    )
                });
                if let Some(pos) = pos
                    && pos != *previous
                {
                    self.pan += pos - *previous;
                    *previous = pos;
                    p.ctx().request_repaint();
                }
                if !down {
                    return;
                }
                p.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            Gesture::Move(start, items, targets, copy) => {
                if *copy && delta.length() >= 3. {
                    // Só quando a mão anda: um clique com a tecla não duplica nada.
                    *copy = false;
                    self.tapped = None;
                    self.copy_in_place();
                }
                let mut shift = [snap[0] - start[0], snap[1] - start[1]];
                if release && shift == [0.; 2] && self.chosen() == *items {
                    // Clique com Shift em uma peça escolhida: ela sai da seleção.
                    if let Some(i) = self.tapped.take().filter(|&i| i < self.doc.shapes.len()) {
                        self.choose(i, true);
                    }
                    return;
                }
                if p.ctx().input(|i| i.modifiers.shift) {
                    // Shift prende em uma direção só, também durante o arraste.
                    let less = usize::from(shift[0].abs() > shift[1].abs());
                    shift[less] = 0.;
                }
                let mut smart = Vec::new();
                if !self.settings.loose(p.ctx().input(|i| i.modifiers))
                    && shift != [0.; 2]
                    && let Some(b) = bounds(items.iter())
                {
                    for (axis, delta) in shift.iter_mut().enumerate() {
                        let edges =
                            [b.min[axis], b.center()[axis], b.max[axis]].map(|v| v + *delta);
                        let tol = 5. / view.k as f64;
                        let near = self.desktop.tolerance;
                        if let Some(d) = self.doc.guides.align(axis, &edges, tol) {
                            *delta += d;
                        } else if let Some((d, at, target)) =
                            smart_align(targets, axis, &edges, near)
                        {
                            *delta += d;
                            smart.push((axis, at, target));
                        }
                    }
                }
                if shift != [0.; 2] || self.chosen() != *items {
                    if self.chosen() == *items {
                        self.checkpoint()
                    }
                    for (&i, item) in self.sel.iter().zip(items) {
                        let mut s = item.clone();
                        s.translate(shift);
                        self.doc.shapes[i] = s;
                    }
                }
                if shift != [0.; 2]
                    && let Some(host) = self.drop_target(p, view, at)
                    && release
                {
                    let items = self.sel.clone();
                    self.run(|a| a.link(host, &items));
                    return;
                }
                if !release && let Some(b) = self.bbox() {
                    for (axis, at, target) in smart {
                        let mut ends = [[at; 2]; 2];
                        // Passa das peças para não sumir sob o contorno da seleção.
                        let over = 14. / view.k as f64;
                        ends[0][1 - axis] = b.min[1 - axis].min(target.min[1 - axis]) - over;
                        ends[1][1 - axis] = b.max[1 - axis].max(target.max[1 - axis]) + over;
                        p.line_segment(ends.map(|pt| view.screen(pt)), Stroke::new(1_f32, ENCAIXE));
                    }
                }
            }
            Gesture::Pen => {
                if self
                    .pen
                    .press
                    .is_some_and(|start| distance(at, start) * view.k as f64 > 3.)
                    && let Some(n) = self.pen.draft.nodes.last_mut()
                {
                    n.drag(Handle::Symmetric, snap, true);
                }
                if release {
                    self.pen.press = None;
                }
            }
            Gesture::Turn(handle, from, start) => {
                let m = p.ctx().input(|i| i.modifiers);
                self.reshape_drag(*handle, *from, start, at, m);
            }
            Gesture::Center(b) => {
                self.drag_center(*b, at, p.ctx().input(|i| i.modifiers.alt));
            }
            Gesture::Stake => {
                if release {
                    self.stake_release(snap, p.ctx().input(|i| i.modifiers.shift));
                }
            }
            Gesture::Bow(grip, arc) => {
                self.drag_arc(*grip, arc, snap, p.ctx().input(|i| i.modifiers.shift));
            }
            Gesture::Node(i, j, k, h) => {
                if self.pen.press.is_none() {
                    if delta.length() < 2. {
                        if !release {
                            self.gesture = Some(gesture);
                        }
                        return;
                    }
                    self.checkpoint();
                    self.pen.press = Some(at);
                }
                let shape = &mut self.doc.shapes[*i];
                shape.make_editable();
                let c = &mut shape.curves[*j];
                c.nodes[*k].drag(*h, snap, !p.ctx().input(|i| i.modifiers.alt));
                shape.text = None;
                shape.paths[*j] = c.flatten();
                if release {
                    self.pen.press = None;
                }
            }
            Gesture::Lines(from, was) => {
                if self.pen.press.is_none() {
                    if delta.length() < 2. {
                        if !release {
                            self.gesture = Some(gesture);
                        }
                        return;
                    }
                    self.checkpoint();
                    self.pen.press = Some(at);
                    if self.settings.copies(p.ctx().input(|i| i.modifiers)) {
                        self.copy_lines([0.; 2]);
                        let copies = self.picked_lines();
                        was.iter_mut().zip(copies).for_each(|(w, c)| w.0 = c);
                    }
                }
                let mut by = [snap[0] - from[0], snap[1] - from[1]];
                if p.ctx().input(|i| i.modifiers.shift) {
                    by[usize::from(by[0].abs() > by[1].abs())] = 0.;
                }
                for ((i, j), old) in was.iter() {
                    let shape = &mut self.doc.shapes[*i];
                    shape.make_editable();
                    let mut c = old.clone();
                    c.shift(by);
                    shape.paths[*j] = c.flatten();
                    shape.curves[*j] = c;
                    shape.text = None;
                }
                if release {
                    self.pen.press = None;
                }
            }
            Gesture::Shadow(last) => {
                let step = [at[0] - last[0], at[1] - last[1]];
                *last = at;
                for &i in &self.sel {
                    let s = &mut self.doc.shapes[i];
                    if let Some(w) = &mut s.appearance.shadow {
                        let [x, y] = w.at(s.angle);
                        w.put([x + step[0], y + step[1]], s.angle);
                    }
                }
            }
            Gesture::Paper(start, before, grip) => {
                let straight = p.ctx().input(|i| i.modifiers.shift);
                self.drag_paper(*start, before, *grip, at, straight);
            }
            Gesture::Sample(last) => {
                let by = [at[0] - last[0], at[1] - last[1]];
                *last = at;
                self.drag_sample(by);
            }
            Gesture::Rotate(center, start, items) => {
                let mut degrees = angle(*center, at) - *start;
                if p.ctx().input(|i| i.modifiers.shift) {
                    degrees = (degrees / 15.).round() * 15.;
                }
                for (&i, item) in self.sel.iter().zip(items) {
                    let mut s = item.clone();
                    s.rotate(*center, degrees);
                    self.doc.shapes[i] = s;
                }
                tag(
                    p,
                    view.screen(at) + vec2(12., -8.),
                    Align2::LEFT_BOTTOM,
                    format!("{degrees:.1}°"),
                    FontId::proportional(13.),
                );
            }
            Gesture::Resize(b, index, items) => {
                let m = p.ctx().input(|i| i.modifiers);
                if m.ctrl || m.command {
                    self.bend_selection(*b, *index, at, items, release);
                    if !release {
                        self.gesture = Some(gesture);
                    }
                    return;
                }
                // Como no Avançado: os cantos guardam a proporção, Shift solta e Alt usa o centro.
                let corner = index.is_multiple_of(2);
                let lock = (corner || self.ratio) && !m.shift;
                let (origin, scale) = resize_coords(*b, *index, snap, lock, m.alt);
                for (&i, item) in self.sel.iter().zip(items) {
                    let mut s = item.clone();
                    s.transform(|pt| {
                        std::array::from_fn(|j| origin[j] + scale[j] * (pt[j] - origin[j]))
                    });
                    self.doc.shapes[i] = s
                }
            }
            Gesture::Lasso(trail) => {
                if distance(*trail.last().unwrap(), at) * view.k as f64 > 2. {
                    trail.push(at);
                }
                let turn = trail.iter().chain(trail.first());
                seen_line(p, turn.map(|&pt| view.screen(pt)).collect(), 1.5);
                if release && trail.len() > 2 {
                    self.lasso_select(trail);
                }
            }
            Gesture::Select(start) => {
                let b = Bounds::between(*start, at);
                seen_area(p, view.rect(b));
                if release && self.images.pick_area {
                    self.images.pick_area = false;
                    self.images.area = (b.size().iter().all(|v| *v > 0.5)).then_some(b);
                } else if release {
                    let b = if self.panel == Panel::Cut {
                        let setup = &self.fleet.setup;
                        let width = self.doc.size[0];
                        Bounds::between(
                            setup.output_point(b.min, width),
                            setup.output_point(b.max, width),
                        )
                    } else {
                        b
                    };
                    self.marquee_select(b);
                }
            }
            Gesture::Draw(start, trail) => {
                let dot = 1. / f64::from(view.k);
                let free = self.by_hand();
                // À mão livre vale cada aviso do mouse, sem grade nem encaixe.
                let end = if free { at } else { snap };
                if free {
                    let last = trail.len();
                    p.ctx().input(|i| hand_points(&i.events, view, trail));
                    if trail.len() == last && trail.last() != Some(&at) {
                        trail.push(at);
                    }
                } else if distance(*trail.last().unwrap(), snap) > 0.25 {
                    trail.push(snap)
                }
                let hand = match self.tool {
                    Tool::Pencil => Some(freehand::TRUE),
                    Tool::Smooth => Some(freehand::SOFT),
                    _ => None,
                };
                let shown = hand
                    .filter(|_| !release)
                    .map(|hand| freehand::line(trail, dot, hand));
                let mut s = self.drawing(
                    *start,
                    end,
                    shown.as_ref().unwrap_or(trail),
                    p.ctx().input(|i| i.modifiers.shift),
                    p.ctx().input(|i| i.modifiers.alt),
                );
                if release {
                    if s.paths[0].len() >= 2 && (distance(*start, end) > 0.1 || trail.len() > 3) {
                        if let Some(hand) = hand {
                            s.curves = vec![freehand::curve(trail, dot, hand)];
                            s.rebuild_paths();
                        }
                        let tool = self.tool;
                        match tool {
                            Tool::Knife => self.slice(s.paths[0].clone(), 0.02),
                            Tool::Erase => self.slice(trail.clone(), self.eraser),
                            _ => self.add(vec![s], false),
                        }
                        // Quem desenha à mão faz vários traços seguidos.
                        let keep = hand.is_some() || self.settings.keep_tool == Some(true);
                        if keep && !matches!(tool, Tool::Knife | Tool::Erase) {
                            self.tool = tool;
                            self.sel.clear();
                        }
                    }
                } else {
                    if self.tool == Tool::Erase {
                        // Rastro translúcido, para ver o que será apagado.
                        p.add(egui::Shape::line(
                            trail.iter().map(|&pt| view.screen(pt)).collect(),
                            Stroke::new(view.k * self.eraser as f32, Color32::from_black_alpha(50)),
                        ));
                    } else {
                        view.draw(p, &s);
                        if matches!(self.tool, Tool::Line | Tool::Wave | Tool::Zigzag) {
                            let (a, b) = (s.paths[0][0], *s.paths[0].last().unwrap());
                            self.paint_measure(p, view, a, b);
                        }
                    }
                }
            }
        }
        if !release {
            self.gesture = Some(gesture)
        }
    }
    /// Os pontos da linha estão juntos demais nesta vista para pegar um só. Eles aparecem
    /// como marcas, e o arraste move a linha. Aproximar a vista resolve.
    fn crowded(&self, (i, j): crate::lines::LineId, k: f32) -> bool {
        let path = &self.doc.shapes[i].paths[j];
        let long: f64 = path.windows(2).map(|e| distance(e[0], e[1])).sum();
        long * f64::from(k) < 9. * self.line_points((i, j)) as f64
    }
    /// O ponto ou a alça sob o ponteiro, entre os que aparecem.
    fn node_at(&self, at: Pt, tol: f64, k: f32) -> Option<(usize, usize, usize, Handle)> {
        for (i, j) in self.lines_in_use() {
            if self.crowded((i, j), k) {
                continue;
            }
            for (k, n) in self.contour((i, j)).nodes.iter().enumerate() {
                for (pt, h) in [
                    (Some(n.point), Handle::Anchor),
                    (n.incoming, Handle::Incoming),
                    (n.outgoing, Handle::Outgoing),
                ] {
                    if pt.is_some_and(|v| distance(v, at) < tol) {
                        return Some((i, j, k, h));
                    }
                }
            }
        }
        None
    }
    /// Deixa uma cópia no lugar e passa a mexer nela.
    fn copy_in_place(&mut self) {
        self.checkpoint();
        let mut ids = self.available_groups();
        let mut map = std::collections::BTreeMap::new();
        let mut items = self.chosen();
        for s in items.iter_mut().filter(|s| s.group != 0) {
            let new = map
                .entry(s.group)
                .or_insert_with(|| ids.next().unwrap_or(0));
            s.group = *new;
        }
        let start = self.doc.shapes.len();
        self.doc.shapes.extend(items);
        self.sel = (start..self.doc.shapes.len()).collect();
    }
    /// Ctrl nas alças: os lados inclinam e os cantos vão para onde a pessoa quiser.
    fn bend_selection(&mut self, b: Bounds, index: usize, at: Pt, items: &[Shape], last: bool) {
        let size = b.size().map(|v| v.max(1e-6));
        if index.is_multiple_of(2) {
            let mut quad = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
            quad[index / 2] = std::array::from_fn(|i| (at[i] - b.min[i]) / size[i]);
            if last || self.bent.len() != items.len() {
                self.bent = if last {
                    items.to_vec()
                } else {
                    items.iter().map(crate::live::lighter).collect()
                };
            }
            // Um canto que cruza os vizinhos não tem resultado. A peça fica como estava.
            let warp = crate::warp::Warp::Perspective(quad);
            if let Ok(made) = crate::warp::apply(&self.bent, &warp) {
                for (&i, s) in self.sel.iter().zip(made) {
                    self.doc.shapes[i] = s;
                }
            }
        } else {
            let start = anchors(b)[index];
            // Os lados de cima e de baixo andam na horizontal; os outros, na vertical.
            let along = usize::from(matches!(index, 3 | 7));
            let across = 1 - along;
            let d = at[along] - start[along];
            let near = matches!(index, 1 | 7);
            for (&i, item) in self.sel.iter().zip(items) {
                let mut s = item.clone();
                s.transform(|mut p| {
                    let k = (p[across] - b.min[across]) / size[across];
                    p[along] += d * if near { 1. - k } else { k };
                    p
                });
                self.doc.shapes[i] = s;
            }
        }
        if last {
            self.bent.clear();
        }
    }
    /// Seleciona as peças com metade ou mais dentro do retângulo. Um grupo conta inteiro.
    fn marquee_select(&mut self, b: Bounds) {
        let mut groups = std::collections::BTreeMap::<u32, Bounds>::new();
        for s in self.doc.shapes.iter().filter(|s| s.group != 0 && !s.hidden) {
            let own = s.bbox();
            let all = groups.entry(s.group).or_insert(own);
            *all = all.with(own.min).with(own.max);
        }
        for (i, s) in self.doc.shapes.iter().enumerate() {
            if s.hidden || s.locked || self.sel.contains(&i) {
                continue;
            }
            let all = groups.get(&s.group).copied().unwrap_or_else(|| s.bbox());
            if inside(b, all) >= 0.5 - 1e-6 {
                self.sel.push(i)
            }
        }
    }
    /// Seleciona as peças com metade ou mais dentro do laço, com o grupo.
    fn lasso_select(&mut self, trail: &Path) {
        use geo::{Area, BooleanOps, Contains};
        let area = geo::Polygon::new(geo::LineString::from(trail.clone()), vec![]);
        let within = |s: &Shape| {
            let shape = s.polygons();
            let whole = shape.unsigned_area();
            if s.fill && whole > 1e-9 {
                return shape.intersection(&area).unsigned_area() / whole;
            }
            let points = s.paths.iter().flatten();
            let count = points.clone().count().max(1);
            let hits = points.filter(|p| area.contains(&geo::Point::new(p[0], p[1])));
            hits.count() as f64 / count as f64
        };
        let hits: Vec<usize> = (0..self.doc.shapes.len())
            .filter(|&i| {
                let s = &self.doc.shapes[i];
                !s.hidden && !s.locked && within(s) >= 0.5 - 1e-6
            })
            .collect();
        for i in hits {
            if !self.sel.contains(&i) {
                self.choose(i, true);
            }
        }
    }
    /// Copia cor, linha e ação da peça clicada para a seleção.
    fn pick_look(&mut self, at: Pt, tol: f64) {
        let Some(i) = self
            .doc
            .shapes
            .iter()
            .rposition(|s| !s.hidden && s.hit(at, tol))
        else {
            self.message = "Clique em uma peça para copiar a aparência".into();
            return;
        };
        // Em uma imagem vale a cor do ponto clicado, e a seleção recebe só a cor.
        if let Some(data) = &self.doc.shapes[i].raster
            && let Ok([u, v]) = crate::images::uv(&self.doc.shapes[i].paths[0], at)
            && let Ok(img) = data.image()
        {
            let [w, h] = [img.width(), img.height()];
            let spot = |t: f64, side: u32| ((t * f64::from(side)) as u32).min(side - 1);
            let [r, g, b, a] = img.get_pixel(spot(u, w), spot(v, h)).0;
            if a > 0 {
                self.color = [r, g, b];
                let color = self.color;
                let mut kept = self.sel.clone();
                kept.retain(|&k| k != i && self.doc.shapes[k].raster.is_none());
                self.message = format!("Cor #{r:02X}{g:02X}{b:02X} copiada");
                if !kept.is_empty() {
                    self.checkpoint();
                    for k in kept {
                        self.doc.shapes[k].color = color;
                    }
                }
                return;
            }
        }
        let source = self.doc.shapes[i].drawn().into_owned();
        self.color = source.color;
        if self.sel.iter().any(|&k| k != i) {
            self.change(|s| {
                s.appearance = source.appearance.clone();
                s.color = source.color;
                s.action = source.action;
                if s.raster.is_none() {
                    s.fill = source.fill && s.paths.iter().all(closed);
                }
            });
            self.message = "Aparência copiada".into();
        } else {
            let [r, g, b] = self.color;
            self.message = format!("Cor #{r:02X}{g:02X}{b:02X} copiada para as próximas formas");
        }
    }
    /// Apertar em outra prancheta passa a trabalhar nela, no mesmo gesto.
    fn press_board(&mut self, ui: &egui::Ui, rect: Rect, response: &egui::Response) {
        let (pressed, pointer, space) = ui.input(|i| {
            let down = i.pointer.primary_pressed() || i.pointer.secondary_pressed();
            (down, i.pointer.interact_pos(), i.key_down(egui::Key::Space))
        });
        let looking = matches!(self.tool, Tool::Pan | Tool::ZoomBox | Tool::ZoomDrag) || space;
        let (Some(pointer), true) = (pointer, pressed && response.hovered()) else {
            return;
        };
        if self.doc.board_count() < 2
            || self.panel == Panel::Cut
            || looking
            || self.inline.is_some()
            || !self.pen.draft.nodes.is_empty()
            || !self.pen.stakes.is_empty()
            || self.reshape.is_some()
        {
            return;
        }
        let ([w, h], fit) = self.page_fit(rect.size());
        let k = fit * self.zoom;
        let turns = self.desktop.view_turns;
        let view = View {
            origin: rect.center() + self.pan - turn(vec2(w as f32, h as f32), turns) * k / 2.,
            turns,
            k,
        };
        let at = view.world(pointer);
        let tol = 7. / f64::from(k);
        // Alças e peças que passam da borda continuam na mão da ativa.
        let own = self.tool == Tool::Select
            && (self.bbox().is_some_and(|b| {
                let knob = view.world(view.rect(b).center_top() - vec2(0., 24.));
                b.pad(tol).contains(at) || distance(at, knob) < tol * 1.5
            }) || (self.doc.shapes.iter())
                .any(|s| !s.hidden && !s.locked && s.hit(at, tol * 0.7)));
        let under = match self.doc.board_under(at) {
            // Fora das folhas, o clique em uma peça solta passa para a prancheta dona dela.
            None if self.tool == Tool::Select => (0..self.doc.board_count()).rev().find(|&i| {
                let [dx, dy] = self.doc.board_offset(i);
                let at = [at[0] - dx, at[1] - dy];
                (self.doc.board_shapes(i).iter())
                    .any(|s| !s.hidden && !s.locked && s.hit(at, tol * 0.7))
            }),
            found => found,
        };
        if let Some(i) = under
            && i != self.doc.board()
            && !own
        {
            self.go_board(i);
        }
    }
    /// Peças soltas em cima de outra prancheta passam a ser dela.
    fn drop_on_board(&mut self) {
        let Some(to) = crate::boards::middle(&self.doc.shapes, &self.sel)
            .and_then(|c| self.doc.board_under(c))
            .filter(|&i| i != self.doc.board())
        else {
            return;
        };
        let picks = std::mem::take(&mut self.sel);
        let mut now = vec![];
        self.keep_view(|a| now = a.doc.send_to_board(&picks, to));
        self.sel = now;
        self.message = format!("Peças levadas para {}", self.doc.board_name(to));
    }
    fn snap_targets(&self) -> Vec<Bounds> {
        if !self.desktop.smart {
            return Vec::new();
        }
        // Calculado uma vez por arraste, para não percorrer todos os nós a cada quadro.
        let selected: std::collections::HashSet<_> = self.sel.iter().copied().collect();
        self.doc
            .shapes
            .iter()
            .enumerate()
            .filter(|(i, s)| !s.hidden && !selected.contains(i))
            .map(|(_, s)| s.bbox())
            .chain([Bounds::between([0.; 2], self.doc.size)])
            .collect()
    }
    /// Área que a vista enquadra e quantos pontos de tela vale um milímetro nela.
    pub(crate) fn page_fit(&self, area: Vec2) -> (Pt, f32) {
        let base = mat_size(&self.fleet.setup.mat, self.doc.size);
        let [w, h] = [base[0].max(self.doc.size[0]), base[1].max(self.doc.size[1])];
        let fit = canvas_fit(
            area,
            vec2(w as f32, h as f32),
            self.desktop.view_turns,
            self.fleet.setup.mat != "no_mat",
        ) * if self.panel == Panel::Cut {
            0.894 / 0.908
        } else {
            1.
        };
        ([w, h], fit)
    }
    #[cfg(test)]
    pub(crate) fn page_fit_for_tests(&self) -> (Pt, f32) {
        self.page_fit(self.pages.area)
    }
    /// Troca de prancheta sem que nada saia do lugar na tela.
    pub(crate) fn go_board(&mut self, index: usize) {
        if index == self.doc.board() || index >= self.doc.board_count() {
            return;
        }
        if self.inline.is_some() {
            self.finish_inline(false);
        }
        if matches!(self.tool, Tool::Bezier | Tool::Polyline) {
            self.finish_pen(false);
        }
        self.keep_view(|a| a.doc.use_board(index));
    }
    /// Faz uma mudança que pode trocar a prancheta ativa e corrige a vista.
    pub(crate) fn keep_view(&mut self, change: impl FnOnce(&mut Self)) {
        let area = self.pages.area;
        let mark = |a: &Self| {
            let ([w, h], fit) = a.page_fit(area);
            let [x, y] = a.doc.board_at(a.doc.board());
            (a.doc.board_id(a.doc.board()), [x + w / 2., y + h / 2.], fit)
        };
        let (id, center, fit) = mark(self);
        change(self);
        if self.doc.board_id(self.doc.board()) == id {
            return;
        }
        self.sel.clear();
        self.gesture = None;
        self.pen = Default::default();
        self.images.calibration = None;
        self.util.magnet = None;
        self.layer = 1;
        self.arte.leave_board();
        if area == Vec2::ZERO {
            return;
        }
        self.follow_mat();
        let (_, now, next) = mark(self);
        let k = fit * self.zoom;
        self.zoom = (k / next).clamp(0.15, 24.);
        let d = vec2((now[0] - center[0]) as f32, (now[1] - center[1]) as f32);
        self.pan += turn(d, self.desktop.view_turns) * k;
        self.glide.jump(self.pan, self.zoom);
    }
    /// Enquadra todas as pranchetas.
    pub(crate) fn fit_boards(&mut self) {
        let area = self.pages.area;
        if self.doc.board_count() < 2 {
            return self.fit();
        }
        self.pages.show_all = area == Vec2::ZERO;
        if self.pages.show_all {
            return;
        }
        let turns = self.desktop.view_turns;
        let all = self.doc.all_boards().pad(12.);
        let size = turn(vec2(all.size()[0] as f32, all.size()[1] as f32), turns).abs();
        let k = ((area.x - 40.) / size.x).min((area.y - 60.) / size.y);
        let ([w, h], fit) = self.page_fit(area);
        self.zoom = (k / fit).clamp(0.15, 24.);
        let c = all.center();
        let off = vec2((w / 2. - c[0]) as f32, (h / 2. - c[1]) as f32);
        self.pan = turn(off, turns) * fit * self.zoom;
        self.glide.fit = true;
    }
    /// Leva a vista até um ponto da prancheta, com `span` mm em volta à mostra.
    pub(crate) fn look_at(&mut self, at: Pt, span: f64) {
        let area = self.pages.area;
        let ([w, h], fit) = self.page_fit(area);
        self.pages.show_all = false;
        self.zoom = (area.min_elem() / (span as f32 * fit)).clamp(1., 24.);
        let off = vec2((w / 2. - at[0]) as f32, (h / 2. - at[1]) as f32);
        self.pan = turn(off, self.desktop.view_turns) * fit * self.zoom;
    }
    /// Anéis em volta do que o Verificador achou.
    fn paint_issues(&self, p: &egui::Painter, view: &View) {
        if !self.checker.open && self.panel != Panel::Cut {
            return;
        }
        for issue in &self.checker.issues {
            let ink = match issue.kind.weight() {
                crate::cut_check::Weight::Bad => CLARO.erro,
                crate::cut_check::Weight::Watch => CLARO.aviso,
                crate::cut_check::Weight::Hint => continue,
            };
            let at = view.screen(issue.at);
            p.circle_stroke(at, 11., Stroke::new(4_f32, Color32::from_white_alpha(170)));
            p.circle_stroke(at, 11., Stroke::new(2_f32, ink));
        }
    }
    fn sync_images(&mut self, ctx: &egui::Context) {
        self.sync_mixes(ctx);
        if self.gesture.is_none() {
            self.sync_bleed(ctx);
        }
        self.images.sync(ctx, &self.doc);
    }
    fn paint_pieces(&self, p: &egui::Painter, view: &View, index: usize) {
        for s in self.doc.board_shapes(index).iter().filter(|s| !s.hidden) {
            if let Some(made) = self.mixed_view(s) {
                if let Some(s) = made {
                    paint_shape(p, view, &self.images, s, false);
                }
                continue;
            }
            if let Some(shade) = s.shadow_view() {
                paint_shape(p, view, &self.images, &shade, true);
            }
            paint_shape(p, view, &self.images, s, false);
        }
    }
    /// Papel, arte e peças de uma prancheta.
    fn paint_board(&mut self, p: &egui::Painter, view: &View, index: usize) {
        let page = view.rect(Bounds::between([0.; 2], self.doc.board_size(index)));
        let [r, g, b] = self.desktop.paper;
        p.rect_filled(page, 0., Color32::from_rgb(r, g, b));
        let edge = Stroke::new(1_f32, theme::of(p.ctx()).borda);
        p.rect_stroke(page, 0., edge, egui::StrokeKind::Outside);
        self.paint_art(p, view, index);
        self.paint_pieces(p, view, index);
    }
    /// As camadas da prancheta aberta no Avançado.
    fn paint_art(&mut self, p: &egui::Painter, view: &View, index: usize) {
        if let Some(art) = self.doc.board_art(index).cloned() {
            self.paint_layers(p, view, index, &art);
        }
    }
    fn paint_layers(
        &mut self,
        p: &egui::Painter,
        view: &View,
        index: usize,
        art: &std::sync::Arc<crate::arte::Art>,
    ) {
        let size = self.doc.board_size(index);
        let canvas = art.canvas(size);
        let unit: Pt = std::array::from_fn(|i| size[i] / f64::from(canvas[i]));
        let clip = p.clip_rect();
        let (a, b) = (view.world(clip.min), view.world(clip.max));
        let px = |v: f64, axis: usize| (v / unit[axis]).clamp(-1e6, 1e6) as i32;
        let seen = crate::arte::pixels::Area::new(
            px(a[0].min(b[0]), 0) - 1,
            px(a[1].min(b[1]), 1) - 1,
            px(a[0].max(b[0]), 0) + 2,
            px(a[1].max(b[1]), 1) + 2,
        );
        let key = (
            std::sync::Arc::as_ptr(&self.tab_token) as usize,
            self.doc.board_id(index),
        );
        self.arte.stage.sync(p.ctx(), key, art, size, seen);
        self.arte.stage.paint(p, key, |[x, y]| {
            view.screen([f64::from(x) * unit[0], f64::from(y) * unit[1]])
        });
    }
    /// Miniatura de uma prancheta dentro de `area`. Devolve onde a folha ficou.
    pub(crate) fn board_picture(&mut self, p: &egui::Painter, area: Rect, index: usize) -> Rect {
        self.sync_images(p.ctx());
        let [w, h] = self.doc.board_size(index);
        let k = (area.width() / w as f32).min(area.height() / h as f32);
        let page = Rect::from_center_size(area.center(), vec2(w as f32, h as f32) * k);
        let view = View {
            turns: 0,
            origin: page.min,
            k,
        };
        let p = p.with_clip_rect(p.clip_rect().intersect(page.expand(1.)));
        self.paint_board(&p, &view, index);
        page
    }
    /// Pranchetas em volta da ativa e o nome de cada uma, que serve de alça.
    fn board_labels(&mut self, ui: &mut egui::Ui, rect: Rect, view: &View) {
        let count = self.doc.board_count();
        if count < 2 {
            return;
        }
        let p = ui.painter_at(rect);
        let c = theme::of(ui.ctx());
        let mut go = None;
        let mut moved = None;
        for i in 0..count {
            let [x, y] = self.doc.board_offset(i);
            let [w, h] = self.doc.board_size(i);
            let page = view.rect(Bounds::between([x, y], [x + w, y + h]));
            if !rect.expand(30.).intersects(page) {
                continue;
            }
            let on = i == self.doc.board();
            let font = if on {
                theme::titulo(12.)
            } else {
                FontId::proportional(12.)
            };
            let ink = if on { c.sobre_primaria } else { c.tinta };
            let mut job =
                egui::text::LayoutJob::simple_singleline(self.doc.board_name(i), font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(page.width().max(60.) - 16.);
            let text = p.layout_job(job);
            let size = text.size() + vec2(16., 6.);
            let r = Rect::from_min_size(page.left_top() - vec2(0., size.y + 6.), size);
            let id = ui.id().with(("nome da prancheta", self.doc.board_id(i)));
            let res = ui.interact(r.intersect(rect), id, Sense::click_and_drag());
            crate::help::info(&res, || {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    on,
                    self.doc.board_name(i),
                )
            });
            let hot = crate::motion::fade(ui.ctx(), id, res.hovered() || res.dragged());
            let fill = if on {
                c.primaria
            } else {
                c.painel.lerp_to_gamma(c.tinta_ativa, hot)
            };
            let edge = Stroke::new(1_f32, if on { c.primaria } else { c.contorno });
            p.rect(r, theme::RAIO - 3, fill, edge, egui::StrokeKind::Inside);
            p.galley(r.min + vec2(8., 3.), text, ink);
            if on {
                p.rect_stroke(
                    page,
                    0.,
                    Stroke::new(1.5_f32, c.primaria),
                    egui::StrokeKind::Outside,
                );
            }
            if res.dragged() {
                moved = Some((i, res.drag_delta(), res.drag_started()));
            }
            if res.clicked() {
                go = Some(i);
            }
            let res = res.on_hover_cursor(egui::CursorIcon::Grab);
            if !res.dragged() {
                res.on_hover_text("Clique para usar • Arraste para mudar de lugar");
            }
        }
        if let Some((i, by, start)) = moved.filter(|m| m.1 != Vec2::ZERO || m.2) {
            if start {
                self.checkpoint();
            }
            let d = unturn(
                [f64::from(by.x / view.k), f64::from(by.y / view.k)],
                view.turns,
            );
            let at = self.doc.board_at(i);
            self.doc.place_board(i, [at[0] + d[0], at[1] + d[1]]);
            if i == self.doc.board() {
                // A vista gira em torno da ativa, então ela anda com a mão.
                self.pan += by;
                self.glide.jump(self.pan, self.zoom);
            }
        }
        if let Some(i) = go {
            self.go_board(i);
        }
    }
    pub fn canvas(&mut self, ui: &mut egui::Ui) {
        let (id, full) = ui.allocate_space(ui.available_size());
        let rect = Rect::from_min_size(
            full.min,
            (full.size() - Vec2::splat(SCROLL_WIDTH)).max(Vec2::ZERO),
        );
        let response = ui.interact(rect, id, Sense::click_and_drag());
        crate::ui::marca(ui, "área", rect);
        let p = ui.painter_at(rect);
        self.pages.area = rect.size();
        self.steady_view(rect.size());
        if self.pages.show_all && self.panel != Panel::Cut {
            self.fit_boards();
        }
        self.press_board(ui, rect, &response);
        let base = mat_size(&self.fleet.setup.mat, self.doc.size);
        let turns = self.desktop.view_turns;
        let ([w, h], fit) = self.page_fit(rect.size());
        let pointer = ui
            .input(|i| i.pointer.interact_pos())
            .unwrap_or(rect.center());
        if response.hovered() {
            wheel_navigation(
                ui,
                pointer - rect.center(),
                &mut self.pan,
                &mut self.zoom,
                self.settings.wheel_zoom,
            );
        }
        let k = fit * self.zoom;
        scroll_canvas(
            ui,
            rect,
            turn(vec2(w as f32, h as f32), turns).abs() * k,
            &mut self.pan,
        );
        let held = self.gesture.is_some();
        let owner = std::sync::Arc::as_ptr(&self.tab_token) as usize;
        let (pan, zoom) = self
            .glide
            .step(ui.ctx(), owner, held, (self.pan, self.zoom));
        let k = fit * zoom;
        let view = View {
            origin: rect.center() + pan - turn(vec2(w as f32, h as f32), turns) * k / 2.,
            turns,
            k,
        };
        let at = view.world(pointer);
        let keys = ui.input(|i| i.modifiers);
        let alt = match &self.gesture {
            Some(Gesture::Move(..) | Gesture::Lines(..)) => self.settings.loose(keys),
            None if matches!(self.tool, Tool::Select | Tool::Edit) => self.settings.loose(keys),
            _ => keys.alt,
        };
        let mut snap = if self.snap && !alt {
            at.map(|x| (x / self.step).round() * self.step)
        } else {
            at
        };
        if !alt
            && (self.tool != Tool::Select || matches!(self.gesture, Some(Gesture::Resize(..))))
            && !matches!(self.gesture, Some(Gesture::Move(..)))
        {
            for axis in 0..2 {
                if let Some(delta) = self.doc.guides.align(axis, &[at[axis]], 5. / k as f64) {
                    snap[axis] = at[axis] + delta;
                }
            }
        }
        let ruler = if self.panel == Panel::Cut || !self.desktop.rulers {
            None
        } else if pointer.y <= rect.top() + 17. {
            Some(1)
        } else if pointer.x >= rect.right() - 20. {
            Some(0)
        } else {
            None
        };
        let guide_hit = if self.panel != Panel::Cut
            && !self.doc.guides.locked
            && !self.doc.guides.hidden
            && !alt
            && self.images.calibration.is_none()
        {
            ruler.map(|axis| (view.axis(axis), None)).or_else(|| {
                if self.tool != Tool::Select {
                    return None;
                }
                (0..2).find_map(|axis| {
                    self.doc
                        .guides
                        .closest(axis, at[axis], 3. / k as f64)
                        .map(|(i, _)| (axis, Some(i)))
                })
            })
        } else {
            None
        };
        view.grid(&p, rect, self, base);
        if self.panel != Panel::Cut {
            self.sync_images(ui.ctx());
            for i in 0..self.doc.board_count() {
                if i == self.doc.board() {
                    continue;
                }
                let [x, y] = self.doc.board_offset(i);
                let near = View {
                    turns,
                    origin: view.screen([x, y]),
                    k,
                };
                let [w, h] = self.doc.board_size(i);
                let page = near.rect(Bounds::between([0.; 2], [w, h]));
                if rect.intersects(page) {
                    self.paint_board(&p, &near, i);
                }
            }
        }
        crate::ui::marca(
            ui,
            "papel",
            view.rect(Bounds::between([0.; 2], self.doc.size)),
        );
        let adding = self.settings.picks(keys);
        let (pressed, shift, pan, released, delta) = ui.input(|i| {
            let m = &i.pointer;
            (
                m.primary_pressed() || m.button_pressed(egui::PointerButton::Middle),
                i.modifiers.shift,
                i.key_down(egui::Key::Space)
                    || m.button_pressed(egui::PointerButton::Middle)
                    || m.button_down(egui::PointerButton::Middle),
                !m.primary_down() && !m.button_down(egui::PointerButton::Middle),
                pointer - m.press_origin().unwrap_or(pointer),
            )
        });
        if self.tool == Tool::Polyline
            && shift
            && let Some(n) = self.pen.draft.nodes.last()
        {
            snap = constrain_line(n.point, snap);
        }
        if matches!(self.tool, Tool::Polyline | Tool::Bezier)
            && response.double_clicked()
            && self.pen.draft.nodes.len() >= 2
        {
            let nodes = &mut self.pen.draft.nodes;
            if nodes.len() > 2
                && distance(nodes[nodes.len() - 1].point, nodes[nodes.len() - 2].point)
                    < 3. / k as f64
            {
                nodes.pop();
            }
            self.finish_pen(false);
        } else if self.tool == Tool::Edit
            && self.panel != Panel::Cut
            && (response.double_clicked() || response.secondary_clicked())
        {
            self.gesture = None;
            self.edit_node(at, 7. / k as f64, response.secondary_clicked());
        }
        if self.tool == Tool::Select && self.panel != Panel::Cut && self.inline.is_none() {
            if response.secondary_clicked() {
                self.aim(at, 7. / k as f64);
            }
            response.context_menu(|ui| self.canvas_menu(ui));
        }
        let text_hit = (pressed || response.double_clicked())
            .then(|| {
                self.doc.shapes.iter().rposition(|s| {
                    s.text.is_some() && !s.locked && !s.hidden && s.bbox().contains(at)
                })
            })
            .flatten();
        if self.inline.is_none()
            && self.panel != Panel::Cut
            && self.tool == Tool::Select
            && response.double_clicked()
            && let Some(i) = text_hit
        {
            self.begin_inline(at, Some(i));
        }
        if self.inline.is_none() && response.hovered() && pressed && (pan || self.tool == Tool::Pan)
        {
            let (origin, button) = ui.input(|i| {
                let button = if i.pointer.button_pressed(egui::PointerButton::Middle) {
                    egui::PointerButton::Middle
                } else {
                    egui::PointerButton::Primary
                };
                let start = i.events.iter().find_map(|event| match event {
                    egui::Event::PointerButton {
                        pos,
                        button: b,
                        pressed: true,
                        ..
                    } if *b == button => Some(*pos),
                    _ => None,
                });
                (start.unwrap_or(pointer), button)
            });
            if rect.contains(origin) {
                self.gesture = Some(Gesture::Pan(origin, button));
            }
        } else if self.inline.is_none()
            && response.hovered()
            && pressed
            && matches!(self.tool, Tool::ZoomBox | Tool::ZoomDrag)
        {
            self.gesture = Some(Gesture::Zoom(pointer, rect, self.zoom, self.pan));
        } else if self.inline.is_none() && response.hovered() && pressed && self.panel != Panel::Cut
        {
            if self.tool == Tool::Text && !pan {
                self.begin_inline(snap, text_hit);
            } else if let Some((axis, index)) = guide_hit
                && !pan
            {
                self.gesture = Some(Gesture::Guide(axis, index));
            } else if self.images.calibration.is_some() && !pan {
                self.calibration_click(at)
            } else {
                self.start_gesture(at, snap, &view, ui.input(|i| i.modifiers))
            }
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(match self.tool {
                Tool::Text => egui::CursorIcon::Text,
                Tool::ZoomBox => egui::CursorIcon::ZoomIn,
                Tool::ZoomDrag => egui::CursorIcon::ResizeVertical,
                Tool::Pan => egui::CursorIcon::Grab,
                Tool::Select => egui::CursorIcon::Default,
                _ => egui::CursorIcon::Crosshair,
            })
        }
        if self.panel == Panel::Cut {
            // Com as áreas abertas, o arraste é delas, e não das peças nem do Teste.
            let areas = self.areas_mode();
            if areas && !pan {
                self.drag_areas(ui, &response, &view, adding);
            } else if self.tool == Tool::Select
                && !pan
                && response.drag_started_by(egui::PointerButton::Primary)
                && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            {
                self.tapped = None;
                let from = view.world(origin);
                let tol = 5. / k as f64;
                let sample = self.stage.sample.map(|s| s.shape());
                let piece = self.stage_hit(self.stage_point(from), tol);
                if sample.is_some_and(|s| s.bbox().pad(2.4 * tol).contains(from)) {
                    self.gesture = Some(Gesture::Sample(from));
                } else if let Some(i) = piece.filter(|_| self.stage.sample.is_none()) {
                    if !self.sel.contains(&i) {
                        self.choose(i, adding);
                    }
                    let start = self.stage_point(from);
                    self.gesture = Some(Gesture::Move(
                        start,
                        self.chosen(),
                        self.snap_targets(),
                        false,
                    ));
                } else {
                    if !adding {
                        self.sel.clear();
                    }
                    self.gesture = Some(Gesture::Select(from));
                }
            }
            match self.gesture {
                Some(
                    Gesture::Zoom(..) | Gesture::Pan(..) | Gesture::Select(_) | Gesture::Sample(_),
                ) => self.drag(snap, at, delta, released, &view, &p),
                Some(Gesture::Move(..)) => {
                    // Com a saída espelhada, a peça anda para o lado em que o cursor vai.
                    let to = self.stage_point(at);
                    self.drag(to, to, delta, released, &view, &p);
                }
                _ => {}
            }
            if response.clicked() && self.tool == Tool::Select && !pan && !areas {
                let point = self.stage_point(at);
                if let Some(i) = self.stage_hit(point, 5. / k as f64) {
                    self.choose(i, adding);
                } else if !adding {
                    self.sel.clear();
                }
            }
            if self.gesture.is_none() {
                self.sync_bleed(ui.ctx());
            }
            let turning = self.smart_view();
            let screen = |pt| view.screen(self.fleet.setup.output_point(pt, self.doc.size[0]));
            let clip = p.clip_rect().expand(5.);
            let on_screen = |shape: &Shape| {
                let b = shape.bbox();
                clip.intersects(Rect::from_two_pos(screen(b.min), screen(b.max)))
            };
            self.images.sync(ui.ctx(), &self.doc);
            if self.stage.images {
                // A sangria vai embaixo de tudo, como na folha impressa.
                let bled = if self.gesture.is_none() {
                    self.bleed_preview()
                } else {
                    Default::default()
                };
                let printed = self.doc.shapes.iter().filter(|s| !s.hidden && !s.no_print);
                for s in bled.iter().chain(printed) {
                    if (s.raster.is_none() && !s.fill) || !on_screen(s) {
                        continue;
                    }
                    let mut seen = s.clone();
                    let full = f64::from(s.appearance.opacity);
                    seen.appearance.opacity = (full * self.stage.opacity / 100.).round() as u8;
                    seen.appearance.shadow = None;
                    // Uma linha fina ficaria por cima da linha de corte.
                    if s.raster.is_none() && s.appearance.width < 0.5 {
                        seen.appearance.edge = None;
                    }
                    let width = self.doc.size[0];
                    if self.fleet.setup.mirror_x {
                        let setup = &self.fleet.setup;
                        seen.transform(|pt| setup.output_point(pt, width));
                    }
                    paint_shape(&p, &view, &self.images, &seen, false);
                }
            }
            let testing = self.stage.sample.is_some();
            for (index, shape) in self
                .doc
                .shapes
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.hidden && on_screen(s))
            {
                let stroke = if self.sel.contains(&index) {
                    Stroke::new(4_f32, SELECAO.gamma_multiply(0.4))
                } else {
                    Stroke::new(1_f32, CLARO.borda)
                };
                // De uma imagem aparece o contorno do desenho, e não o quadro.
                let ready = shape
                    .raster
                    .as_ref()
                    .is_none_or(|r| r.outline_ready().is_some());
                let lines = if ready {
                    shape.art_paths()
                } else {
                    std::borrow::Cow::Borrowed(&shape.paths[..])
                };
                for path in lines.iter().filter(|path| path.len() > 1) {
                    let points = path.iter().map(|&pt| {
                        view.screen(self.fleet.setup.output_point(pt, self.doc.size[0]))
                    });
                    p.add(egui::Shape::line(seen(points), stroke));
                }
            }
            let seen_areas = self.paint_areas(&p, &view);
            let (cut_doc, cut_setup) = self.stage_view();
            let paths = crate::plotter::preview_passes(&cut_doc, &cut_setup);
            let screen = |pt| {
                if testing { view.screen(pt) } else { screen(pt) }
            };
            let on_screen = |s: &Shape| testing || on_screen(s);
            let total: f64 = paths
                .iter()
                .flat_map(|(_, _, path)| path.windows(2))
                .map(|pair| distance(pair[0], pair[1]))
                .sum();
            let mut remaining = total * f64::from(self.preview.clamp(0., 1.));
            let mut tip = None;
            let mut visibility = std::collections::HashMap::new();
            for (holder, shape, path) in paths {
                let Some((n, end)) = preview_segment(path, &mut remaining) else {
                    continue;
                };
                if *visibility
                    .entry(std::ptr::from_ref(shape))
                    .or_insert_with(|| on_screen(shape))
                {
                    p.add(egui::Shape::line(
                        seen(path[..n].iter().copied().chain([end]).map(screen)),
                        Stroke::new(1.7_f32, holder_color(holder)),
                    ));
                }
                tip = Some(screen(end));
                if remaining == 0. {
                    break;
                }
            }
            for path in turning.0.iter().filter(|_| !testing) {
                p.add(egui::Shape::line(
                    path.iter().copied().map(screen).collect(),
                    Stroke::new(1.2_f32, CLARO.giro),
                ));
            }
            if let Some(point) = tip.filter(|q| self.preview < 1. && clip.contains(*q)) {
                p.circle_filled(point, 4., CLARO.tinta);
            }
            self.paint_area_marks(&p, &view, pointer);
            self.areas.seen = seen_areas;
            if let Some(sample) = self.stage.sample {
                crate::send_stage::sample_label(&p, view.rect(sample.shape().bbox()));
            }
        } else {
            if self.gesture.is_none() {
                for s in self.bleed_preview().iter() {
                    paint_shape(&p, &view, &self.images, s, false);
                }
            }
            let glow = self.afterglow();
            if let Some(art) = &glow {
                self.paint_layers(&p, &view, self.doc.board(), art);
            }
            for s in self
                .doc
                .shapes
                .iter()
                .filter(|s| !s.hidden && glow.is_none())
            {
                if let Some(made) = self.mixed_view(s) {
                    if let Some(data) = made.and_then(|m| m.raster.as_ref())
                        && let Some(id) = self.images.texture(data)
                        && let Some(m) = made
                    {
                        picture(&p, &view, m, id, Color32::WHITE);
                    }
                    continue;
                }
                if let Some(shade) = s.shadow_view() {
                    if let Some(data) = &shade.raster {
                        if let Some(id) = self.images.texture(data) {
                            let [r, g, b] = shade.color;
                            picture(&p, &view, &shade, id, Color32::from_rgb(r, g, b));
                        }
                    } else {
                        view.draw(&p, &shade);
                    }
                }
                if let Some(data) = &s.raster {
                    if !p.clip_rect().intersects(view.rect(s.frame()).expand(2.)) {
                        continue;
                    }
                    if let Some(id) = self.images.texture(data) {
                        let line = s.picture_line(false);
                        if let Some(line) = line.as_ref().filter(|_| s.appearance.behind) {
                            view.outline(&p, line);
                        }
                        picture(&p, &view, s, id, Color32::WHITE);
                        if let Some(line) = line.filter(|_| !s.appearance.behind) {
                            view.outline(&p, &line);
                        }
                    }
                } else {
                    paint_shape(&p, &view, &self.images, s, false);
                }
            }
            if let Some((_, points)) = &self.images.calibration {
                for (i, &pt) in points.iter().enumerate() {
                    p.circle_filled(view.screen(pt), 10., SELECAO);
                    p.text(
                        view.screen(pt),
                        Align2::CENTER_CENTER,
                        (i + 1).to_string(),
                        FontId::proportional(13.),
                        CLARO.painel,
                    );
                }
            }
            if let Some(knob) = self.shadow_knob() {
                let c = view.screen(knob);
                p.circle(c, 8., CLARO.painel, Stroke::new(2_f32, SELECAO));
                for d in [vec2(4., 0.), vec2(0., 4.)] {
                    p.line_segment([c - d, c + d], Stroke::new(1.4_f32, SELECAO));
                }
            }
            if self.gesture.is_none() {
                // Onde a peça acaba de verdade. A linha é só da tela.
                for edge in self.bleed_edges().iter() {
                    let line: Vec<_> = edge.iter().map(|&q| view.screen(q)).collect();
                    if p.clip_rect().intersects(Rect::from_points(&line)) {
                        let under = Stroke::new(2_f32, Color32::from_black_alpha(70));
                        p.add(egui::Shape::line(line.clone(), under));
                        p.add(egui::Shape::line(line, Stroke::new(1_f32, Color32::WHITE)));
                    }
                }
            }
            if self.panel != Panel::Cut && !self.doc.guides.hidden {
                let active = match self.gesture {
                    Some(Gesture::Guide(axis, index)) => Some((axis, index)),
                    _ => None,
                };
                if let Some((axis, _)) = active.or(guide_hit.filter(|_| response.hovered() && !pan))
                {
                    ui.ctx().set_cursor_icon(if view.axis(axis) == 0 {
                        egui::CursorIcon::ResizeHorizontal
                    } else {
                        egui::CursorIcon::ResizeVertical
                    });
                }
                let paint = |axis: usize, value: f64, highlight: bool| {
                    let mut a = rect.min;
                    let mut b = rect.max;
                    let axis = view.axis(axis);
                    a[axis] = view.screen([value; 2])[axis];
                    b[axis] = a[axis];
                    p.line_segment(
                        [a, b],
                        Stroke::new(
                            if highlight { 2_f32 } else { 1_f32 },
                            if highlight { GUIA_ATIVA } else { GUIA },
                        ),
                    );
                };
                for (axis, lines) in self.doc.guides.lines.iter().enumerate() {
                    for (i, &value) in lines.iter().enumerate() {
                        if active != Some((axis, Some(i))) {
                            paint(axis, value, false);
                        }
                    }
                }
                if let Some((axis, index)) = active {
                    let value = at[axis].clamp(-10000., 10000.);
                    paint(axis, value, true);
                    tag(
                        &p,
                        pointer + vec2(10., 12.),
                        Align2::LEFT_TOP,
                        self.settings.unit.format(value),
                        FontId::monospace(13.),
                    );
                    if released {
                        self.gesture = None;
                        let mut guides = self.doc.guides.clone();
                        let lines = &mut guides.lines[axis];
                        if let Some(i) = index.filter(|&i| i < lines.len()) {
                            if ruler.is_some() {
                                lines.remove(i);
                            } else if rect.contains(pointer) {
                                lines[i] = value;
                            }
                        } else if index.is_none() && ruler.is_none() && rect.contains(pointer) {
                            lines.push(value);
                        }
                        if guides != self.doc.guides {
                            self.checkpoint();
                            self.doc.guides = guides;
                        }
                    }
                }
            }
            self.paper_ghost(&p, &view);
            let moving = matches!(self.gesture, Some(Gesture::Move(..)));
            self.drag(snap, at, delta, released, &view, &p);
            if moving && self.gesture.is_none() {
                self.drop_on_board();
            }
            for s in self.ghost() {
                let trace = self.ghost_is_trace();
                let mut s = Shape {
                    color: if trace { [242, 183, 5] } else { theme::PREVIA },
                    fill: trace && !self.trace_outline(),
                    ..s.clone()
                };
                if trace {
                    s.appearance = Appearance {
                        fill_opacity: 65,
                        edge: s.fill.then_some([138, 83, 0]),
                        width: 0.35,
                        ..Default::default()
                    };
                }
                view.draw(&p, &s);
            }
            if let Some(area) = self.images.area.filter(|_| {
                self.panel == Panel::Image
                    && self.desktop.inspector
                    && self.desktop.section.is_none()
            }) {
                p.rect_stroke(
                    view.rect(area),
                    0.,
                    Stroke::new(1.5_f32, ENCAIXE),
                    egui::StrokeKind::Middle,
                );
            }
            if let Some(m) = &self.util.magnet
                && let Some(s) = self.doc.shapes.get(m.index).filter(|s| s.raster.is_some())
            {
                let line = m
                    .trail
                    .iter()
                    .map(|&q| view.screen(m.point(s, q)))
                    .collect();
                p.add(egui::Shape::line(line, Stroke::new(2_f32, ENCAIXE)));
                for &q in &m.anchors {
                    p.circle(
                        view.screen(m.point(s, q)),
                        4.,
                        CLARO.painel,
                        Stroke::new(1.5_f32, ENCAIXE),
                    );
                }
            }
            if self.desktop.crosshair && response.hovered() {
                // Meio-tom que aparece no papel e na área dos dois temas.
                let ink = Stroke::new(1_f32, CLARO.borda_forte);
                p.line_segment(
                    [
                        egui::pos2(rect.left(), pointer.y),
                        egui::pos2(rect.right(), pointer.y),
                    ],
                    ink,
                );
                p.line_segment(
                    [
                        egui::pos2(pointer.x, rect.top()),
                        egui::pos2(pointer.x, rect.bottom()),
                    ],
                    ink,
                );
            }
            let paint_node = |n: &Node, selected: bool| {
                let pos = view.screen(n.point);
                for h in [n.incoming, n.outgoing].into_iter().flatten() {
                    seen_line(&p, vec![pos, view.screen(h)], 1.);
                    p.circle_filled(view.screen(h), 3., CLARO.tinta);
                }
                p.circle(
                    pos,
                    4.,
                    if selected { SELECAO } else { CLARO.painel },
                    Stroke::new(1_f32, SELECAO),
                );
            };
            if self.staking() && response.hovered() {
                let straight = ui.input(|i| i.modifiers.shift);
                self.paint_stakes(&p, &view, snap, straight);
            }
            if matches!(self.tool, Tool::Bezier | Tool::Polyline)
                && let Some(last) = self.pen.draft.nodes.last()
            {
                if response.hovered() && released {
                    self.paint_measure(&p, &view, last.point, snap);
                }
                let mut preview = self.pen.draft.clone();
                if response.hovered() && released {
                    preview.nodes.push(Node::corner(snap));
                }
                if preview.nodes.len() > 1 {
                    let line = preview.flatten().into_iter();
                    seen_line(&p, line.map(|pt| view.screen(pt)).collect(), 1.5);
                }
                for node in &self.pen.draft.nodes {
                    paint_node(node, false);
                }
            }
            self.paint_reshape(ui, &p, &view, rect);
            if let Some(b) = self.bbox().filter(|_| self.reshape.is_none()) {
                let r = view.rect(b);
                // Um fio claro em volta separa a seleção de peças da mesma cor e do fundo escuro.
                p.rect_stroke(
                    r.expand(1.5),
                    0.,
                    Stroke::new(2_f32, CLARO.painel),
                    egui::StrokeKind::Outside,
                );
                p.rect_stroke(
                    r,
                    0.,
                    Stroke::new(1.5_f32, SELECAO),
                    egui::StrokeKind::Outside,
                );
                if self.tool == Tool::Edit {
                    for (i, j) in self.picked_lines() {
                        let path = &self.doc.shapes[i].paths[j];
                        let line: Vec<_> = path.iter().map(|&q| view.screen(q)).collect();
                        // Um fio claro por baixo mostra a linha sobre qualquer cor.
                        p.add(egui::Shape::line(
                            line.clone(),
                            Stroke::new(5_f32, CLARO.painel),
                        ));
                        p.add(egui::Shape::line(
                            line,
                            Stroke::new(2.5_f32, CLARO.primaria),
                        ));
                    }
                    let room = rect.expand(8.);
                    for line in self.lines_in_use() {
                        let c = self.contour(line);
                        let tight = self.crowded(line, k);
                        for (at, n) in c.nodes.iter().enumerate() {
                            let pos = view.screen(n.point);
                            if !room.contains(pos) {
                                continue;
                            }
                            let on = self.pen.selected == Some((line.0, line.1, at));
                            if tight && !on {
                                let r = Rect::from_center_size(pos, Vec2::splat(3.));
                                p.rect_filled(r.expand(0.75), 0., CLARO.painel);
                                p.rect_filled(r, 0., SELECAO);
                            } else {
                                paint_node(n, on);
                            }
                        }
                    }
                } else if !self.paper_open() {
                    let shade = SELECAO;
                    let pivot = r.center_top() - vec2(0., 24.);
                    seen_line(&p, vec![r.center_top() - vec2(0., 3.), pivot], 1.25);
                    p.circle(
                        pivot,
                        5.,
                        CLARO.primaria,
                        Stroke::new(1.5_f32, CLARO.painel),
                    );
                    for point in anchors(b) {
                        let halo = Rect::from_center_size(view.screen(point), Vec2::splat(10.));
                        p.rect_filled(halo, 2., CLARO.painel);
                        p.rect(
                            Rect::from_center_size(view.screen(point), Vec2::splat(8.)),
                            1.,
                            CLARO.painel,
                            Stroke::new(1.5_f32, shade),
                            egui::StrokeKind::Inside,
                        );
                    }
                    self.paint_arc_grips(&p, &view);
                    self.paint_center(&p, &view, b);
                    let [w, h] = [b.size()[view.axis(0)], b.size()[view.axis(1)]];
                    for (loc, anchor, dimension) in [
                        (r.center_bottom() + vec2(0., 7.), Align2::CENTER_TOP, w),
                        (r.left_center() - vec2(7., 0.), Align2::RIGHT_CENTER, h),
                    ] {
                        tag(
                            &p,
                            loc,
                            anchor,
                            self.settings.unit.format(dimension),
                            FontId::proportional(11.),
                        );
                    }
                }
            }
        }
        if self.doc.marks && self.doc.registration_valid() {
            for zone in self.doc.registration_zones() {
                let area = view.rect(zone).intersect(rect);
                if area.is_positive() {
                    // Véu sobre o papel: a zona das marcas deve ficar livre.
                    p.rect_filled(area, 0., Color32::from_black_alpha(22));
                    let clip = p.with_clip_rect(area);
                    let mut x = area.left() - area.height();
                    while x < area.right() {
                        clip.line_segment(
                            [
                                egui::pos2(x, area.bottom()),
                                egui::pos2(x + area.height(), area.top()),
                            ],
                            Stroke::new(1_f32, Color32::from_black_alpha(52)),
                        );
                        x += 6.;
                    }
                }
            }
        }
        for s in self.doc.registration() {
            view.draw(&p, &s)
        }
        self.paint_issues(&p, &view);
        self.inline_widget(ui, &view, rect);
        if self.panel != Panel::Cut {
            self.board_labels(ui, rect, &view);
            if self.desktop.rulers {
                view.rulers(&p, rect, self);
            }
        } else {
            self.stage_controls(ui, rect);
        }
        if response.hovered() {
            tag(
                &p,
                rect.left_bottom() + vec2(3., -1.),
                Align2::LEFT_BOTTOM,
                format!(
                    "X {}   Y {}",
                    self.settings.unit.format(at[0]),
                    self.settings.unit.format(at[1])
                )
                .replace('.', ",")
                .replace("pol,", "pol."),
                FontId::monospace(10.),
            );
        }
    }
}
#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn handles_use_opposite_anchor() {
        let b = Bounds {
            min: [0., 0.],
            max: [40., 20.],
        };
        for (i, h) in anchors(b).into_iter().enumerate() {
            let a = anchors(b)[(i + 4) % 8];
            let pt = std::array::from_fn(|j| a[j] + 0.5 * (h[j] - a[j]));
            assert_eq!(resize_coords(b, i, pt, true, false), (a, [0.5; 2]));
        }
        assert_eq!(
            resize_coords(b, 7, [10., 10.], false, false),
            ([40., 10.], [0.75, 1.])
        );
        assert_eq!(angle([1., 1.], [1., 3.]), 90.);
    }
}

#[test]
fn ruler_guides_drag_snap_and_undo() {
    use egui::{Event, PointerButton, RawInput, pos2};
    let ctx = egui::Context::default();
    let mut app = App::default();
    app.desktop.rulers = true;
    let frame = |app: &mut App, events: Vec<Event>| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| app.canvas(ui));
        });
    };
    let drag = |app: &mut App, a, b| {
        let click = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(app, vec![Event::PointerMoved(a)]);
        frame(app, vec![click(a, true)]);
        frame(app, vec![Event::PointerMoved(b)]);
        frame(app, vec![click(b, false)]);
    };
    frame(&mut app, vec![]);
    drag(&mut app, pos2(250., 8.), pos2(250., 200.));
    drag(&mut app, pos2(774., 260.), pos2(310., 260.));
    assert_eq!(app.doc.guides.lines.each_ref().map(Vec::len), [1, 1]);
    let x = app.doc.guides.lines[0][0];
    assert_eq!(app.doc.guides.align(0, &[x + 8., x - 1.], 3.), Some(1.));
    assert_eq!(app.doc.guides.align(0, &[x + 4.], 3.), None);
    let bytes = serde_json::to_vec(&app.doc).unwrap();
    assert_eq!(serde_json::from_slice::<Doc>(&bytes).unwrap(), app.doc);
    assert!(crate::output::cut_paths(&app.doc).is_empty());
    drag(&mut app, pos2(310., 320.), pos2(774., 320.));
    assert!(app.doc.guides.lines[0].is_empty());
    app.history(true);
    assert_eq!(app.doc.guides.lines[0], vec![x]);
    let unchanged = app.doc.clone();
    app.desktop.view_turns = 1;
    frame(&mut app, vec![]);
    assert_eq!(app.doc, unchanged);
    drag(&mut app, pos2(250., 8.), pos2(250., 230.));
    assert_eq!(app.doc.guides.lines.each_ref().map(Vec::len), [2, 1]);
}

#[test]
fn quarter_turns_preserve_document_coordinates() {
    for turns in 0..4 {
        let v = View {
            origin: egui::pos2(320., 180.),
            k: 2.,
            turns,
        };
        let pt = [42., 103.5];
        assert_eq!(v.world(v.screen(pt)), pt);
        let right = unturn([1., 0.], turns);
        assert_eq!(v.screen(right) - v.origin, vec2(2., 0.));
        assert_eq!(v.axis(v.axis(0)), 0);
    }
}

#[test]
fn drawing_modifiers_and_curves() {
    let mut app = App {
        tool: Tool::Rounded,
        ..Default::default()
    };
    let shape = app.drawing([40., 40.], [50., 47.], &vec![], true, true);
    assert_eq!(shape.bbox().size(), [20., 20.]);
    assert_eq!(shape.bbox().center(), [40., 40.]);
    assert!(shape.curves[0].closed);
    assert!(!shape.fill);
    assert_eq!(shape.color, [200, 30, 60]);
    app.settings.outline_only = false;
    assert_eq!(shape.curves[0].nodes.len(), 8);
    app.tool = Tool::Ellipse;
    let circle = app.drawing([0., 0.], [10., 3.], &vec![], true, false);
    assert_eq!(circle.curves[0].nodes.len(), 4);
    assert!(circle.fill);
    let end = constrain_line([0.; 2], [8., 6.]);
    assert!((end[0] - end[1]).abs() < 1e-8);
    assert!((distance([0.; 2], end) - 10.).abs() < 1e-8);
}

#[test]
fn inline_text_input_history() {
    use egui::{Event, PointerButton, RawInput, pos2};
    let ctx = egui::Context::default();
    crate::ui::style(&ctx);
    let mut app = App {
        tool: Tool::Text,
        ..Default::default()
    };
    let frame = |app: &mut App, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.render(ctx));
    };
    let p = pos2(430., 310.);
    let click = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(&mut app, vec![Event::PointerMoved(p)]);
    frame(&mut app, vec![click(p, true)]);
    frame(&mut app, vec![click(p, false)]);
    let origin = app.inline.as_ref().unwrap().origin;
    frame(&mut app, vec![Event::Text("Ação".into())]);
    assert_eq!(app.text, "Ação");
    let q = pos2(450., 610.);
    frame(&mut app, vec![Event::PointerMoved(q), click(q, true)]);
    frame(&mut app, vec![click(q, false)]);
    assert!(app.inline.is_none());
    assert_eq!(app.doc.shapes.len(), 1);
    assert!(distance(origin, app.doc.shapes[0].bbox().min) < 0.001);
    let first = app.doc.clone();
    // Separate the outside click from the next double click in egui time.
    for _ in 0..40 {
        frame(&mut app, vec![]);
    }
    // O inspetor abriu ao lado e a página andou.
    let paper = crate::ui::marcado(&ctx, "papel").unwrap();
    let k = paper.width() / app.doc.size[0] as f32;
    let point = paper.min + vec2(origin[0] as f32, origin[1] as f32) * k + vec2(14., 12.);
    for _ in 0..2 {
        frame(
            &mut app,
            vec![Event::PointerMoved(point), click(point, true)],
        );
        frame(&mut app, vec![click(point, false)]);
    }
    assert_eq!(app.inline.as_ref().and_then(|e| e.index), Some(0));
    app.text = "Nova".into();
    app.finish_inline(true);
    assert_eq!(first, app.doc);
    app.begin_inline(origin, Some(0));
    app.text = "Nova".into();
    app.finish_inline(false);
    assert_eq!(app.doc.shapes[0].text.as_ref().unwrap().content, "Nova");
    app.history(true);
    assert_eq!(first, app.doc);
}

#[test]
fn preview_distance_carries_between_passes() {
    let path = [[0., 0.], [3., 0.], [3., 0.], [3., 9.]];
    let mut remaining = 18.; // 75% of two 12 mm passes
    assert_eq!(preview_segment(&path, &mut remaining), Some((3, [3., 9.])));
    assert_eq!(remaining, 6.);
    assert_eq!(preview_segment(&path, &mut remaining), Some((3, [3., 3.])));
    assert_eq!(remaining, 0.);
    assert_eq!(preview_segment(&path, &mut remaining), None);
    remaining = 3.;
    assert_eq!(preview_segment(&path, &mut remaining), Some((1, [3., 0.])));
    assert_eq!(remaining, 0.);
}

#[test]
fn cut_marquee_respects_mirror_and_shift() {
    use egui::{Event, Modifiers, PointerButton, RawInput, pos2};
    assert_eq!(holder_color(1), CLARO.suporte1);
    assert_eq!(holder_color(2), CLARO.suporte2);
    let mut app = App {
        panel: Panel::Cut,
        tool: Tool::Select,
        ..Default::default()
    };
    app.doc.size = [300., 300.];
    app.fleet.setup.mat = "no_mat".into();
    let mut setup = serde_json::to_value(&app.fleet.setup).unwrap();
    setup["mirror_x"] = true.into();
    app.fleet.setup = serde_json::from_value(setup).unwrap();
    for x in [40., 240.] {
        let b = Bounds {
            min: [x, 140.],
            max: [x + 20., 160.],
        };
        app.doc
            .shapes
            .push(Shape::new("Teste", vec![b.rect()], INK));
    }
    let before = app.doc.clone();
    let ctx = egui::Context::default();
    let drag = |app: &mut App, x: f32, shift| {
        let modifiers = Modifiers {
            shift,
            ..Default::default()
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        };
        let a = pos2(x - 45., 250.);
        let b = pos2(x + 45., 350.);
        for event in [
            Event::PointerMoved(a),
            button(a, true),
            Event::PointerMoved(b),
            button(b, false),
        ] {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                events: vec![event],
                modifiers,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| app.canvas(ui));
            });
        }
    };
    drag(&mut app, 568., false);
    assert_eq!(app.sel, [0]);
    drag(&mut app, 216., true);
    assert_eq!(app.sel, [0, 1]);
    assert_eq!(app.doc, before);
    assert!(app.undo.is_empty());
}

#[test]
fn design_mat_fit() {
    let area = vec2(3268., 1274.);
    let page = Vec2::splat(304.8);
    for turns in 0..4 {
        let fit = canvas_fit(turn(area, turns).abs(), page, turns, true);
        let mat = (page + 2. * MAT_MARGIN) * fit;
        assert!((mat.x - 1090.).abs() < 1.);
        assert!((mat.y - 1157.).abs() < 1.);
        assert!((page.x * fit - 1022.).abs() < 1.);
    }
}

#[test]
fn viewport_culling_includes_wide_edges_and_off_page_art() {
    let mut shape = Shape::new(
        "Contorno",
        vec![Bounds::between([-20., 10.], [-10., 20.]).rect()],
        INK,
    );
    shape.fill = true;
    shape.appearance.edge = Some(INK);
    shape.appearance.width = 20.;
    for turns in 0..4 {
        let view = View {
            origin: Pos2::ZERO,
            turns,
            k: 2.,
        };
        let clip = |x| view.rect(Bounds::between([x, 10.], [x + 5., 20.]));
        assert!(view.visible_bounds(clip(50.), &shape).is_none());
        assert!(!view.visible_bounds(clip(-5.), &shape).unwrap().1);
        assert!(view.visible_bounds(clip(-16.), &shape).unwrap().1);
    }
}

#[test]
fn canvas_wheel_and_off_sheet_selection() {
    use egui::{Event, PointerButton, RawInput, pos2};
    let ctx = egui::Context::default();
    let mut app = App::default();
    app.select_tool(Tool::Select);
    app.fleet.setup.mat = "no_mat".into();
    app.doc.size = [300.; 2];
    let mut shape = Shape::new(
        "Fora",
        vec![Bounds::between([-60., 140.], [-40., 160.]).rect()],
        INK,
    );
    shape.fill = true;
    app.doc.shapes.push(shape);
    let frame = |a: &mut App, event| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
            events: vec![event],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| a.canvas(ui));
        });
    };
    let drag = |a: &mut App, start, end| {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(a, Event::PointerMoved(start));
        frame(a, button(start, true));
        frame(a, Event::PointerMoved(end));
        frame(a, button(end, false));
    };
    drag(&mut app, pos2(12., 260.), pos2(80., 340.));
    assert_eq!(app.sel, [0]);
    let cursor = pos2(38., 295.);
    drag(&mut app, cursor, cursor + vec2(30., 0.));
    let moved = app.doc.shapes[0].bbox();
    assert!(moved.min[0] > -50. && moved.max[0] < 0.);
    let original = app.doc.clone();
    let center = pos2(395., 295.);
    app.pan = vec2(13., -7.);
    app.desktop.view_turns = 1;
    frame(&mut app, Event::PointerMoved(cursor));
    let before = cursor - center - app.pan;
    frame(
        &mut app,
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., 120.),
            modifiers: egui::Modifiers::CTRL,
        },
    );
    assert!(app.zoom > 1.);
    assert!(((cursor - center - app.pan) / app.zoom - before).length() < 0.001);
    let state = (app.zoom, app.pan);
    frame(&mut app, Event::PointerMoved(center));
    assert_eq!((app.zoom, app.pan), state);
    frame(&mut app, Event::Zoom(1.5));
    assert!((app.zoom - state.0 * 1.5).abs() < 0.001);
    assert_eq!(app.doc, original);
}

#[test]
fn camera_does_not_jump_back_on_release() {
    use egui::{Event, Modifiers, PointerButton, RawInput, pos2};
    for panel in [Panel::Design, Panel::Cut] {
        let ctx = egui::Context::default();
        let mut app = App {
            panel,
            ..Default::default()
        };
        let frame = |a: &mut App, events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| a.canvas(ui));
            });
        };
        let start = pos2(260., 230.);
        let end = pos2(497., 114.);
        frame(&mut app, vec![]);
        for (tool, button, space) in [
            (Tool::Select, PointerButton::Middle, false),
            (Tool::Pan, PointerButton::Primary, false),
            (Tool::Select, PointerButton::Primary, true),
        ] {
            app.select_tool(tool);
            app.panel = panel;
            let before = app.pan;
            let key = |pressed| Event::Key {
                key: egui::Key::Space,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            let click = |pos, pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(&mut app, vec![Event::PointerMoved(start)]);
            if space {
                frame(&mut app, vec![key(true)]);
            }
            frame(&mut app, vec![click(start, true)]);
            frame(&mut app, vec![Event::PointerMoved(end)]);
            assert_eq!(app.pan, before + (end - start));
            let last = end + vec2(7., -5.);
            frame(&mut app, vec![click(last, false)]);
            if space {
                frame(&mut app, vec![key(false)]);
            }
            frame(&mut app, vec![Event::PointerMoved(start)]);
            assert_eq!(
                app.pan,
                before + (last - start),
                "A câmera voltou ao soltar"
            );
            assert!(app.gesture.is_none());
            if !space {
                let current = app.pan;
                frame(
                    &mut app,
                    vec![
                        click(start, true),
                        Event::PointerMoved(end),
                        click(last, false),
                        Event::PointerMoved(start),
                    ],
                );
                assert_eq!(app.pan, current + (last - start), "Arraste curto perdido");
                assert!(app.gesture.is_none());
            }
        }
        let old = app.pan;
        for (modifiers, delta) in [
            (Modifiers::NONE, vec2(0., -110.)),
            (Modifiers::SHIFT, vec2(0., -70.)),
            (Modifiers::NONE, vec2(12., 14.)),
        ] {
            frame(
                &mut app,
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta,
                    modifiers,
                }],
            );
        }
        frame(&mut app, vec![]);
        assert_eq!(app.pan, old + vec2(-58., -96.));
        assert_eq!(app.zoom, 1.);
        app.settings.wheel_zoom = true;
        let wheel = |modifiers| Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., 100.),
            modifiers,
        };
        frame(&mut app, vec![wheel(Modifiers::NONE)]);
        assert!(app.zoom > 1.);
        let zoom = app.zoom;
        let before = app.pan;
        frame(&mut app, vec![wheel(Modifiers::CTRL)]);
        assert_eq!(app.pan, before + vec2(0., 100.));
        assert_eq!(app.zoom, zoom);
        assert!(app.undo.is_empty());
        assert_eq!(app.doc, Doc::default());
    }
}

#[test]
fn zoom_tools_preserve_document_and_anchor() {
    use egui::{Event, PointerButton, RawInput, pos2};
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
    let mut app = App::default();
    let frame = |a: &mut App, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| a.canvas(ui));
        });
    };
    let drag = |a: &mut App, start, end| {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(a, vec![Event::PointerMoved(start)]);
        frame(a, vec![button(start, true)]);
        frame(a, vec![Event::PointerMoved(end)]);
        frame(a, vec![button(end, false)]);
    };
    let center = rect.center() - Vec2::splat(SCROLL_WIDTH / 2.);
    frame(&mut app, vec![]);
    drag(&mut app, pos2(392., 592.), pos2(455., 592.));
    assert!(app.pan.x < -60. && app.pan.y == 0.);
    let x = app.pan.x;
    drag(&mut app, pos2(792., 292.), pos2(792., 220.));
    assert!(app.pan.y > 70. && app.pan.x == x && app.zoom == 1.);
    app.pan = Vec2::ZERO;
    app.select_tool(Tool::ZoomBox);
    drag(&mut app, pos2(100., 100.), pos2(300., 300.));
    assert!(app.zoom > 2. && app.tool == Tool::Select);
    assert!((app.pan / app.zoom - (center - pos2(200., 200.))).length() < 0.01);
    let center = rect.center() - Vec2::splat(SCROLL_WIDTH / 2.);
    let anchor = pos2(240., 310.);
    let before = (anchor - center - app.pan) / app.zoom;
    let old = app.zoom;
    app.panel = Panel::Cut;
    app.select_tool(Tool::ZoomDrag);
    drag(&mut app, anchor, anchor - vec2(0., 90.));
    assert!(app.zoom > old && app.panel == Panel::Cut);
    assert!(((anchor - center - app.pan) / app.zoom - before).length() < 0.001);
    assert_eq!(app.doc, Doc::default());
    assert!(app.undo.is_empty());
}

#[test]
fn dash_sequence_crosses_vertices() {
    use egui::pos2;
    let path = [pos2(0., 0.), pos2(3., 0.), pos2(3., 9.)];
    let lines = dash_preview(
        &path,
        Stroke::new(1_f32, CLARO.tinta),
        &[4., 2., 1., 2.],
        1.,
    );
    let segments: Vec<_> = lines
        .iter()
        .filter_map(|line| match line {
            egui::Shape::LineSegment { points, .. } => Some(*points),
            _ => None,
        })
        .collect();
    assert!(segments.contains(&[pos2(3., 3.), pos2(3., 4.)]));
    assert!(segments.contains(&[pos2(3., 6.), pos2(3., 9.)]));
}

#[test]
fn gradient_stop_splits_triangle_without_area_loss() {
    use egui::pos2;
    let input = [
        (pos2(0., 0.), 0.),
        (pos2(100., 0.), 1.),
        (pos2(0., 100.), 0.),
    ];
    let mut mesh = Mesh::default();
    let stops = [
        (0., [0; 3]),
        (0.25, [255, 0, 0]),
        (0.5, [0, 255, 0]),
        (0.5, [0, 0, 255]),
        (1., [255; 3]),
    ];
    gradient_mesh(&mut mesh, &input, &[0, 1, 2], &stops, &[], 1.);
    for &(value, c) in &stops {
        assert!(
            mesh.vertices
                .iter()
                .any(|v| v.pos.x == value * 100. && v.color == rgb(c))
        );
    }
    let area: f32 = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let [a, b, c] = tri.map(|i| mesh.vertices[i as usize].pos);
            ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() * 0.5
        })
        .sum();
    assert!((area - 5000.).abs() < 0.01);
}

#[test]
fn radial_preview_and_svg_roundtrip() -> anyhow::Result<()> {
    let mut s = Shape::new(
        "Radial",
        vec![Bounds::between([10., 20.], [70., 40.]).rect()],
        [255, 0, 0],
    );
    s.fill = true;
    let end = [0, 0, 255];
    s.appearance.gradient = Some(end);
    let params = [0.25, 0.65, 0.45, 0.3];
    s.appearance.radial_gradient = Some(params);
    s.appearance.gradient_stops = vec![(0.5, [0, 255, 0])];
    s.appearance.gradient_alpha = vec![100, 50, 100];
    let texture = radial_image(&s, end);
    assert_eq!(texture[(128, 128)], rgb(s.color));
    assert_eq!(texture[(192, 128)], rgb([0, 255, 0]).gamma_multiply(0.5));
    assert_eq!(texture[(128, 0)], rgb(end));
    assert_eq!(texture[(256, 256)], rgb(end));
    let doc = Doc {
        shapes: vec![s],
        ..Default::default()
    };
    let loaded = crate::import::svg(crate::output::svg(&doc).as_bytes(), &Default::default())?;
    let style = &loaded[0].appearance;
    assert_eq!(style.gradient_alpha, [100, 50, 100]);
    for (got, expected) in style.radial_gradient.unwrap().into_iter().zip(params) {
        assert!((got - expected).abs() < 0.0001, "{got} vs {expected}");
    }
    Ok(())
}

#[test]
fn smart_snap_aligns_to_neighbours_and_page_with_one_undo() {
    use egui::{Event, PointerButton, RawInput, pos2};
    let square = |x: f64, y: f64| {
        Shape::new(
            "Q",
            vec![Bounds::between([x, y], [x + 40., y + 40.]).rect()],
            INK,
        )
    };
    let run = |smart: bool, ctrl: bool| {
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.fleet.setup.mat = "no_mat".into();
        app.doc.size = [300.; 2];
        app.desktop.smart = smart;
        app.doc.shapes = vec![square(50., 50.), square(150., 170.)];
        app.select_tool(Tool::Select);
        let modifiers = egui::Modifiers {
            ctrl,
            ..Default::default()
        };
        let frame = |a: &mut App, event| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                    events: vec![event],
                    modifiers,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| a.canvas(ui));
                },
            );
        };
        let k = canvas_fit(
            vec2(800. - SCROLL_WIDTH, 600. - SCROLL_WIDTH),
            Vec2::splat(300.),
            0,
            false,
        );
        let center = pos2(395., 295.);
        let screen = |x: f32, y: f32| center + vec2(x - 150., y - 150.) * k;
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        };
        // Sobe quase até alinhar o topo com o da vizinha: sobra 1,5 mm.
        let (a, b) = (screen(170., 190.), screen(183., 71.5));
        frame(&mut app, Event::PointerMoved(a));
        frame(&mut app, button(a, true));
        for t in [0.5, 1.] {
            frame(&mut app, Event::PointerMoved(a + (b - a) * t));
        }
        frame(&mut app, button(b, false));
        let y = app.doc.shapes[1].bbox().min[1];
        assert_eq!(app.undo.len(), 1);
        app.history(true);
        assert_eq!(app.doc.shapes[1], square(150., 170.));
        y
    };
    assert!((run(true, false) - 50.).abs() < 1e-6);
    assert!((run(false, false) - 51.5).abs() < 0.3);
    assert!((run(true, true) - 51.5).abs() < 0.3);
}

/// Desenha a imagem da peça, multiplicada por `tint`.
fn picture(p: &egui::Painter, view: &View, s: &Shape, id: egui::TextureId, tint: Color32) {
    let mut mesh = Mesh::with_texture(id);
    for (&pt, uv) in s.paths[0]
        .iter()
        .zip([[0., 0.], [1., 0.], [1., 1.], [0., 1.]])
    {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: view.screen(pt),
            uv: uv.into(),
            color: tint.gamma_multiply(s.appearance.opacity as f32 / 100.),
        });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    p.add(egui::Shape::mesh(mesh));
}
#[test]
fn camera_glides_to_the_zoom_and_keeps_the_fixed_point() {
    let ctx = egui::Context::default();
    let mut now = 0.;
    let mut glide = Glide::default();
    let mut step = |glide: &mut Glide, owner, held, to| {
        now += 1. / 60.;
        let input = egui::RawInput {
            time: Some(now),
            ..Default::default()
        };
        let mut at = (Vec2::ZERO, 0.);
        let _ = ctx.run(input, |ctx| at = glide.step(ctx, owner, held, to));
        at
    };
    let start = (vec2(30., -12.), 1.);
    crate::motion::apply(&ctx, true);
    assert_eq!(step(&mut glide, 1, false, start), start);
    // Zoom de 3 vezes com o ponto (90, 40) parado na tela.
    let anchor = vec2(90., 40.);
    let end = (anchor - (anchor - start.0) * 3., 3.);
    let mut last = start.1;
    for n in 0..60 {
        let (pan, zoom) = step(&mut glide, 1, false, end);
        assert!(zoom >= last && zoom <= 3.);
        last = zoom;
        let fixed = anchor - (anchor - start.0) * zoom;
        assert!((pan - fixed).length() < 0.6, "{n}: {pan:?} {fixed:?}");
        if n == 0 {
            assert!(zoom < 2.);
        }
    }
    assert_eq!(step(&mut glide, 1, false, end), end);
    // Rolar segue a mão. Arrastar e trocar de aba também não esperam.
    let rolled = (end.0 + vec2(0., 50.), 3.);
    assert_eq!(step(&mut glide, 1, false, rolled), rolled);
    assert_eq!(step(&mut glide, 1, true, start), start);
    assert_eq!(step(&mut glide, 2, false, end), end);
    glide.fit = true;
    let home = (Vec2::ZERO, 1.);
    assert_ne!(step(&mut glide, 2, false, home), home);
    crate::motion::apply(&ctx, false);
    assert_eq!(step(&mut glide, 2, false, home), home);
}

#[test]
fn half_inside_is_enough_to_select() {
    let square = |x: f64| {
        Shape::new(
            "Q",
            vec![Bounds::between([x, 0.], [x + 10., 10.]).rect()],
            INK,
        )
    };
    let mut app = App::default();
    let line = Shape::new("Linha", vec![vec![[0., 40.], [20., 40.]]], INK);
    app.doc.shapes = vec![square(0.), square(20.), line, square(100.), square(120.)];
    app.marquee_select(Bounds::between([-5.; 2], [5., 10.]));
    assert_eq!(app.sel, [0], "metade certa entra");
    app.sel.clear();
    app.marquee_select(Bounds::between([-5.; 2], [4.9, 10.]));
    assert!(app.sel.is_empty(), "menos da metade fica fora");
    app.marquee_select(Bounds::between([-5., 30.], [11., 50.]));
    assert_eq!(app.sel, [2], "a linha conta pelo comprimento");
    // Um grupo entra ou fica de fora inteiro.
    app.doc.shapes[3].group = 4;
    app.doc.shapes[4].group = 4;
    app.sel.clear();
    app.marquee_select(Bounds::between([95., -5.], [116., 15.]));
    assert_eq!(app.sel, [3, 4]);
    app.sel.clear();
    app.marquee_select(Bounds::between([95., -5.], [109., 15.]));
    assert!(app.sel.is_empty());
    let trail = vec![[-1., -1.], [6., -1.], [6., 11.], [-1., 11.], [-1., -1.]];
    app.lasso_select(&trail);
    assert_eq!(app.sel, [0]);
}
#[test]
fn handles_follow_the_same_keys_as_the_advanced_tab() {
    let b = Bounds::between([10.; 2], [30., 20.]);
    // Alt deixa o centro parado, e passar do outro lado espelha.
    assert_eq!(
        resize_coords(b, 4, [40., 30.], false, true),
        ([20., 15.], [2., 3.])
    );
    assert_eq!(
        resize_coords(b, 4, [-10., 20.], false, false),
        ([10., 10.], [-1., 1.])
    );
    let mut app = App::default();
    app.doc.shapes = vec![Shape::new("Q", vec![b.rect()], INK)];
    app.sel = vec![0];
    let items = app.chosen();
    // Ctrl no lado de cima inclina: a base não sai do lugar.
    app.bend_selection(b, 1, [25., 3.], &items, true);
    let s = &app.doc.shapes[0].paths[0];
    let near = |p: Pt| s.iter().any(|q| distance(p, *q) < 1e-6);
    assert!(near([15., 10.]) && near([35., 10.]) && near([10., 20.]) && near([30., 20.]));
    // Ctrl em um canto leva só ele.
    app.bend_selection(b, 4, [38., 26.], &items, true);
    let all = app.doc.shapes[0].bbox();
    assert!(distance(all.max, [38., 26.]) < 1e-6 && distance(all.min, [10.; 2]) < 1e-6);
    assert!(app.bent.is_empty());
    // A cópia fica no lugar e a mão leva a nova.
    app.copy_in_place();
    assert_eq!((app.doc.shapes.len(), app.sel.clone()), (2, vec![1]));
}

#[cfg(test)]
mod pencil_tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput, pos2};

    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366., 768.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.pressing = ctx.input(|i| i.pointer.primary_down());
            app.held &= app.pressing;
            app.render(ctx);
        });
    }
    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn the_pencil_follows_the_mouse_and_stays_in_hand() {
        for (keep, tool) in [
            (None, Tool::Pencil),
            (Some(false), Tool::Pencil),
            (Some(true), Tool::Smooth),
        ] {
            let ctx = egui::Context::default();
            crate::ui::style(&ctx);
            let mut app = App::default();
            app.new_design();
            app.settings.keep_tool = keep;
            app.snap = true;
            app.select_tool(tool);
            for _ in 0..3 {
                frame(&mut app, &ctx, vec![]);
            }
            let hand = |t: f32| {
                pos2(
                    (500. + 200. * t).round(),
                    (300. + 60. * (t * 7.).sin()).round(),
                )
            };
            for turn in 0..2 {
                let down = vec2(0., 90. * turn as f32);
                frame(&mut app, &ctx, vec![Event::PointerMoved(hand(0.) + down)]);
                frame(&mut app, &ctx, vec![button(hand(0.) + down, true)]);
                // Vinte avisos do mouse por quadro, como em uma tela lenta.
                for i in 0..10 {
                    let step = |j| Event::PointerMoved(hand((i * 20 + j) as f32 / 200.) + down);
                    frame(&mut app, &ctx, (1..=20).map(step).collect());
                }
                frame(&mut app, &ctx, vec![button(hand(1.) + down, false)]);
                frame(&mut app, &ctx, vec![]);
                assert!(app.tool == tool && app.sel.is_empty());
                assert_eq!(app.doc.shapes.len(), turn + 1);
                assert_eq!(app.undo.len(), turn + 1);
            }
            let s = &app.doc.shapes[0];
            assert!(s.curves[0].nodes.iter().any(|n| n.outgoing.is_some()));
            // Com a grade ligada, o traço ainda segue a mão.
            let size = s.bbox().size();
            let ratio = size[1] / size[0];
            assert!((ratio - 0.6).abs() < 0.04, "{ratio}");
        }
    }
    #[test]
    fn other_tools_follow_the_preference() {
        for (keep, after) in [
            (None, Tool::Select),
            (Some(false), Tool::Select),
            (Some(true), Tool::Rect),
        ] {
            let ctx = egui::Context::default();
            crate::ui::style(&ctx);
            let mut app = App::default();
            app.new_design();
            app.settings.keep_tool = keep;
            app.select_tool(Tool::Rect);
            for _ in 0..3 {
                frame(&mut app, &ctx, vec![]);
            }
            let (a, b) = (pos2(500., 300.), pos2(600., 380.));
            frame(&mut app, &ctx, vec![Event::PointerMoved(a)]);
            frame(&mut app, &ctx, vec![button(a, true)]);
            frame(&mut app, &ctx, vec![Event::PointerMoved(b)]);
            frame(&mut app, &ctx, vec![button(b, false)]);
            assert_eq!(app.doc.shapes.len(), 1);
            assert!(app.tool == after);
        }
    }
}

#[test]
fn shift_and_ctrl_pick_and_alt_drags_a_copy() {
    use crate::settings::{CopyWith, PickWith};
    use egui::{Event, Modifiers, PointerButton, RawInput, pos2};
    let ctx = egui::Context::default();
    let mut app = App::default();
    app.select_tool(Tool::Select);
    app.fleet.setup.mat = "no_mat".into();
    app.doc.size = [300.; 2];
    for x in [60., 160.] {
        let b = Bounds::between([x, 100.], [x + 50., 150.]);
        let mut s = Shape::new("Q", vec![b.rect()], INK);
        s.fill = true;
        app.doc.shapes.push(s);
    }
    let frame = |a: &mut App, m: Modifiers, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
            events,
            modifiers: m,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            a.pressing = ctx.input(|i| i.pointer.primary_down());
            a.held &= a.pressing;
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| a.canvas(ui));
        });
    };
    frame(&mut app, Modifiers::NONE, vec![]);
    let on_screen = |a: &App, p: Pt| {
        let ([w, h], fit) = a.page_fit(a.pages.area);
        let mid = pos2(0., 0.) + a.pages.area / 2.;
        let off = vec2((p[0] - w / 2.) as f32, (p[1] - h / 2.) as f32);
        mid + a.pan + off * fit * a.zoom
    };
    let drag = |a: &mut App, m: Modifiers, from: Pt, by: egui::Vec2| {
        let start = on_screen(a, from);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: m,
        };
        frame(a, m, vec![Event::PointerMoved(start)]);
        frame(a, m, vec![button(start, true)]);
        if by != Vec2::ZERO {
            frame(a, m, vec![Event::PointerMoved(start + by / 2.)]);
            frame(a, m, vec![Event::PointerMoved(start + by)]);
        }
        frame(a, m, vec![button(start + by, false)]);
        frame(a, Modifiers::NONE, vec![]);
    };
    let still = Vec2::ZERO;
    let (one, two) = ([80., 120.], [180., 120.]);
    drag(&mut app, Modifiers::NONE, one, still);
    assert_eq!(app.sel, [0]);
    for key in [Modifiers::CTRL, Modifiers::SHIFT] {
        drag(&mut app, key, two, still);
        assert_eq!(app.sel, [0, 1], "{key:?}");
        drag(&mut app, key, two, still);
        assert_eq!(app.sel, [0], "{key:?}");
    }
    app.settings.pick_with = PickWith::Shift;
    drag(&mut app, Modifiers::CTRL, two, still);
    assert_eq!(app.sel, [1]);
    app.settings.pick_with = PickWith::Both;
    // Alt sem arrastar não duplica. Arrastando, a cópia vai com a mão e é um passo só.
    drag(&mut app, Modifiers::ALT, two, still);
    assert_eq!(app.doc.shapes.len(), 2);
    let steps = app.undo.len();
    drag(&mut app, Modifiers::ALT, two, vec2(0., 80.));
    assert_eq!((app.doc.shapes.len(), app.sel.clone()), (3, vec![2]));
    assert_eq!(app.doc.shapes[1].bbox().min, [160., 100.]);
    assert!(app.doc.shapes[2].bbox().min[1] > 120.);
    assert_eq!(app.undo.len(), steps + 1);
    app.history(true);
    app.settings.copy_with = CopyWith::Ctrl;
    drag(&mut app, Modifiers::ALT, one, vec2(0., 80.));
    assert_eq!(app.doc.shapes.len(), 2);
    app.history(true);
    drag(&mut app, Modifiers::CTRL, one, vec2(0., 80.));
    assert_eq!(app.doc.shapes.len(), 3);
}
