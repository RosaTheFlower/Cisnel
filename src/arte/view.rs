// SPDX-License-Identifier: GPL-3.0-or-later
//! A tela da aba Avançado: vista, gestos e transformação de camadas.
use super::brush::{Act, Stroke as Trace};
use super::pixels::{Area, Pixels};
use super::select::{Mode, Selection};
use super::tools::{Tool, field};
use super::turn::Turn;
use super::{compose, fill};
use crate::App;
use crate::canvas::wheel_navigation;
use crate::theme::{self, SELECAO, t, tag};
use anyhow::{Context, Result, ensure};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};
use std::sync::Arc;

pub(crate) enum Gesture {
    Pan(Pos2, Vec2),
    Trace(Box<Trace>, u32, [i32; 2]),
    /// Retângulo, oval, degradê ou forma: início e fim.
    Span([f32; 2], [f32; 2], Mode),
    Lasso(Vec<[f32; 2]>, Mode),
    Move(Box<Moving>),
    /// Alça da transformação: 0 a 7 na borda, 8 gira, 9 move.
    Turn(usize, [f64; 2], Box<Turn>),
    Dropper,
    /// Laço de pontos: cada clique acrescenta um.
    Poly(Vec<[f32; 2]>, Mode),
    /// Laço magnético: pontos firmes, trecho vivo e a imagem.
    Magnet(Vec<[f32; 2]>, Vec<[f32; 2]>, Arc<Vec<u8>>, Mode),
    /// Pincel de seleção.
    Quick(Arc<Vec<u8>>, Mode),
    /// Quadro do recorte: alça, início do arraste e o quadro de antes.
    Crop(usize, [f32; 2], [f32; 4]),
}
pub(crate) struct Moving {
    from: [f32; 2],
    /// Deslocamento já aplicado.
    by: [i32; 2],
    ids: Vec<u32>,
    /// Pedaço solto pela seleção: camada, o que ficou, o que anda e a seleção de antes.
    piece: Option<(u32, Pixels, Pixels, Arc<Selection>)>,
}
pub(super) const EDGES: [[f64; 2]; 8] = [
    [0., 0.],
    [0.5, 0.],
    [1., 0.],
    [1., 0.5],
    [1., 1.],
    [0.5, 1.],
    [0., 1.],
    [0., 0.5],
];
/// Da imagem para a tela.
#[derive(Clone, Copy)]
struct Cam {
    origin: Pos2,
    k: f32,
}
impl Cam {
    fn screen(self, [x, y]: [f32; 2]) -> Pos2 {
        self.origin + vec2(x, y) * self.k
    }
    fn at(self, p: Pos2) -> [f32; 2] {
        let d = (p - self.origin) / self.k;
        [d.x, d.y]
    }
}

impl App {
    // ---- Transformar ----
    fn new_turn(&mut self) -> Result<Turn> {
        let art = self.art_now();
        let picks = self.chosen_layers();
        let ids: Vec<u32> = (picks.iter().flat_map(|&id| art.family(id)))
            .filter(|&id| {
                art.get(id)
                    .is_some_and(|l| !l.group && !l.pixels.is_empty())
            })
            .collect();
        ensure!(
            !ids.iter().any(|&i| art.is_locked(i)),
            "A camada está travada"
        );
        let area = (ids.iter().filter_map(|&id| art.extent(id)))
            .reduce(Area::union)
            .context("A camada está vazia")?;
        Ok(Turn::new(art, ids, area))
    }
    pub(super) fn start_turn(&mut self) {
        if self.arte.turn.is_some() {
            return;
        }
        self.try_art(|a| {
            let t = a.new_turn()?;
            a.arte.set_selection(None);
            a.checkpoint();
            a.arte.turn = Some(t);
            Ok(())
        });
    }
    pub(super) fn quick_turn(&mut self, scale: [f64; 2], angle: f64) {
        self.finish_turn(true);
        self.try_art(|a| {
            let mut t = a.new_turn()?;
            (t.scale, t.angle) = (scale, angle);
            // Lados com sobra ímpar cairiam no meio de um ponto.
            if angle != 0. && (t.area.w() - t.area.h()) % 2 != 0 {
                t.center[0] += 0.5;
            }
            a.checkpoint();
            a.doc.art = Some(Arc::new(t.draw()));
            Ok(())
        });
    }
    fn redraw_turn(&mut self) {
        if let Some(t) = &self.arte.turn {
            let mut art = t.draw();
            art.active = self.doc.art.as_ref().map_or(art.active, |a| a.active);
            self.doc.art = Some(Arc::new(art));
        }
    }
    pub(crate) fn finish_turn(&mut self, apply: bool) {
        let Some(t) = self.arte.turn.take() else {
            return;
        };
        self.arte.gesture = None;
        if !apply {
            self.doc.art = Some(t.before);
        }
        // Sem mudança, o passo guardado ao começar não serve para nada.
        if self.undo.last().is_some_and(|u| **u == self.doc) {
            self.undo.pop();
        }
    }
    pub(super) fn turn_options(&mut self, ui: &mut Ui) {
        let Some(t) = &mut self.arte.turn else {
            return;
        };
        let mut changed = false;
        let mut mode = t.mode;
        egui::ComboBox::from_id_salt("modo da transformação")
            .selected_text(super::turn::MODES[mode].0)
            .width(110.)
            .show_ui(ui, |ui| {
                for (i, (name, hint)) in super::turn::MODES.into_iter().enumerate() {
                    ui.selectable_value(&mut mode, i, name).on_hover_text(hint);
                }
            });
        if mode != t.mode {
            t.set_mode(mode);
            changed = true;
        }
        for (axis, name) in ["Largura", "Altura"].into_iter().enumerate() {
            let mut v = t.scale[axis] as f32 * 100.;
            if field(ui, name, &mut v, -2000. ..=2000., "%", 0.5) && v.abs() >= 1. {
                t.scale[axis] = f64::from(v) / 100.;
                changed = true;
            }
        }
        let mut v = t.angle as f32;
        if field(ui, "Giro", &mut v, -360. ..=360., "°", 0.5) {
            t.angle = f64::from(v);
            changed = true;
        }
        if changed {
            self.redraw_turn();
        }
        if ui.button("Cancelar").on_hover_text("Esc").clicked() {
            self.finish_turn(false);
        }
    }
    // ---- Tela ----
    pub(super) fn studio_canvas(&mut self, ui: &mut Ui) {
        let (id, rect) = ui.allocate_space(ui.available_size());
        let response = ui.interact(rect, id, Sense::click_and_drag());
        crate::ui::marca(ui, "tela do avançado", rect);
        self.arte.room = rect.size();
        let canvas = self.canvas_size();
        let size = vec2(canvas[0] as f32, canvas[1] as f32);
        let fit = ((rect.width() - 48.) / size.x)
            .min((rect.height() - 48.) / size.y)
            .max(0.001);
        let hover = ui
            .input(|i| i.pointer.interact_pos())
            .unwrap_or(rect.center());
        if response.hovered() {
            wheel_navigation(
                ui,
                hover - rect.center(),
                &mut self.pan,
                &mut self.zoom,
                self.settings.wheel_zoom,
            );
        }
        let owner = Arc::as_ptr(&self.tab_token) as usize ^ (1 + self.doc.board());
        let held = self.arte.gesture.is_some();
        let (pan, zoom) = self
            .glide
            .step(ui.ctx(), owner, held, (self.pan, self.zoom));
        let k = fit * zoom;
        let cam = Cam {
            origin: rect.center() + pan - size * k / 2.,
            k,
        };
        self.studio_input(ui, &response, cam, canvas);
        // A pintura deste quadro já aparece nele.
        let art = self.art_now();
        let p = ui.painter_at(rect);
        let page = Rect::from_min_size(cam.origin, size * k);
        p.rect_filled(rect, 0., theme::area());
        let c = t(ui);
        if self.arte.papers {
            let [r, g, b] = self.desktop.paper;
            p.rect_filled(page, 0., Color32::from_rgb(r, g, b));
        } else {
            super::color::checks(&p, page.intersect(rect), 8.);
        }
        let key = (
            Arc::as_ptr(&self.tab_token) as usize,
            self.doc.board_id(self.doc.board()),
        );
        let (a, b) = (cam.at(rect.min), cam.at(rect.max));
        let seen = Area::new(
            a[0] as i32 - 1,
            a[1] as i32 - 1,
            b[0] as i32 + 2,
            b[1] as i32 + 2,
        );
        self.arte
            .stage
            .sync(ui.ctx(), key, &art, self.doc.size, seen);
        self.arte.stage.paint(&p, key, |q| cam.screen(q));
        p.rect_stroke(
            page,
            0.,
            Stroke::new(1_f32, c.borda_forte),
            StrokeKind::Outside,
        );
        self.studio_overlay(ui, &p, cam, &response);
        if self.desktop.rulers {
            let mm = size.x * k / self.doc.size[0].max(0.01) as f32;
            let unit = self.settings.unit;
            crate::canvas::rulers(&p, rect, cam.origin, mm, Vec2::splat(1.), unit);
        }
        if response.hovered() {
            let [x, y] = cam.at(hover);
            let text = format!("{} × {}   {x:.0}, {y:.0}", canvas[0], canvas[1]);
            let at = rect.left_bottom() + vec2(3., -1.);
            tag(
                &p,
                at,
                egui::Align2::LEFT_BOTTOM,
                text,
                FontId::monospace(10.),
            );
        }
    }
    fn studio_input(&mut self, ui: &Ui, response: &egui::Response, cam: Cam, canvas: [i32; 2]) {
        use egui::PointerButton::{Middle, Primary, Secondary};
        let (path, down, mid, up, m, space, force, press) = ui.input(|i| {
            let path: Vec<Pos2> = (i.events.iter())
                .filter_map(|e| match e {
                    egui::Event::PointerMoved(p) => Some(*p),
                    _ => None,
                })
                .chain(i.pointer.interact_pos())
                .collect();
            let force = i.events.iter().rev().find_map(|e| match e {
                egui::Event::Touch { force, .. } => *force,
                _ => None,
            });
            (
                path,
                i.pointer.button_pressed(Primary),
                i.pointer.button_pressed(Middle),
                !i.pointer.button_down(Primary) && !i.pointer.button_down(Middle),
                i.modifiers,
                i.key_down(egui::Key::Space),
                force.unwrap_or(1.),
                i.pointer.press_origin(),
            )
        });
        let Some(&here) = path.last() else {
            return;
        };
        if self.arte.gesture.is_none() && response.hovered() {
            let start = press.unwrap_or(here);
            if mid || (down && space) {
                self.arte.gesture = Some(Gesture::Pan(start, self.pan));
            } else if down {
                self.begin(cam, cam.at(start), m, force, canvas);
            } else if ui.input(|i| i.pointer.button_pressed(Secondary)) {
                // Botão direito escolhe a camada sob o ponteiro.
                self.layer_under(cam.at(here));
            }
        }
        // O laço de pontos continua entre um clique e outro.
        if let Some(Gesture::Poly(points, _)) = &mut self.arte.gesture {
            let at = cam.at(here);
            if down && response.hovered() {
                let near = |q: [f32; 2]| cam.screen(q).distance(here) < 9.;
                let twice = ui.input(|i| i.pointer.button_double_clicked(Primary));
                if points.len() > 2 && (near(points[0]) || twice) {
                    self.close_poly(canvas);
                    return;
                }
                points.push(at);
            } else if ui.input(|i| i.pointer.button_pressed(Secondary)) {
                points.pop();
                if points.is_empty() {
                    self.arte.gesture = None;
                }
            }
            return;
        }
        let Some(mut g) = self.arte.gesture.take() else {
            return;
        };
        let at = cam.at(here);
        match &mut g {
            Gesture::Pan(from, pan) => {
                self.pan = *pan + (here - *from);
                self.glide.jump(self.pan, self.zoom);
            }
            Gesture::Trace(trace, id, [ox, oy]) => {
                let press = if self.arte.tip().is_some_and(|b| b.pressure) {
                    force
                } else {
                    1.
                };
                let n = path.len();
                let id = *id;
                if let Some(px) = self.target(id) {
                    for (i, q) in path.iter().enumerate() {
                        let [x, y] = cam.at(*q);
                        let local = [x - *ox as f32, y - *oy as f32];
                        trace.to(px, local, press, up && i + 1 == n);
                    }
                    if up {
                        if let Act::Clone(_) = trace.act
                            && trace.blend
                            && let Some((area, cover)) = trace.covered()
                        {
                            super::heal::settle(trace.base(), px, &cover, area);
                        }
                        px.trim();
                    }
                }
                ui.ctx().request_repaint();
            }
            Gesture::Span(a, b, _) => {
                *b = at;
                if m.shift && self.arte.tool != Tool::Gradient && self.arte.form != 2
                    || m.shift && self.arte.tool.selects()
                {
                    // Lados iguais.
                    let d = (at[0] - a[0]).abs().max((at[1] - a[1]).abs());
                    *b = [
                        a[0] + d.copysign(at[0] - a[0]),
                        a[1] + d.copysign(at[1] - a[1]),
                    ];
                } else if m.shift {
                    let (dx, dy) = (at[0] - a[0], at[1] - a[1]);
                    let step = std::f32::consts::FRAC_PI_4;
                    let turn = (dy.atan2(dx) / step).round() * step;
                    let len = dx.hypot(dy);
                    *b = [a[0] + len * turn.cos(), a[1] + len * turn.sin()];
                }
            }
            Gesture::Lasso(points, _) => {
                for q in &path {
                    let q = cam.at(*q);
                    let last = points.last().copied().unwrap_or(q);
                    if (q[0] - last[0]).hypot(q[1] - last[1]) * cam.k > 1.5 {
                        points.push(q);
                    }
                }
            }
            Gesture::Move(mv) => {
                let mut d = [at[0] - mv.from[0], at[1] - mv.from[1]];
                if m.shift {
                    let k = usize::from(d[0].abs() > d[1].abs());
                    d[k] = 0.;
                }
                self.drag_layers(mv, d.map(|v| v.round() as i32));
            }
            Gesture::Turn(handle, from, start) => {
                let at = at.map(f64::from);
                if self.pull(*handle, *from, start, at, m) {
                    self.redraw_turn();
                }
            }
            Gesture::Dropper => self.sample(at),
            Gesture::Poly(..) => {}
            Gesture::Magnet(points, live, img, _) => {
                let last = points.last().copied().unwrap_or(at);
                *live = super::select::follow_edge(canvas, img, last, at);
                // Um trecho longo fica firme até onde ele já não muda.
                if (at[0] - last[0]).hypot(at[1] - last[1]) * cam.k > 70. {
                    let n = live.len() * 3 / 4;
                    points.extend(live.drain(..n));
                }
            }
            Gesture::Quick(img, mode) => {
                let r = self.arte.tip().map_or(20., |b| b.size) / 2.;
                let mut sum = self.arte.sel.as_deref().cloned();
                for q in &path {
                    let new = Selection::brushed(canvas, img, cam.at(*q), r, self.arte.tolerance);
                    sum = Some(Selection::combine(sum.as_ref(), new, *mode));
                }
                if let Some(s) = sum {
                    self.arte.set_selection(Some(s));
                }
            }
            Gesture::Crop(handle, from, start) => {
                let d = [at[0] - from[0], at[1] - from[1]];
                let mut c = *start;
                if *handle == 9 {
                    for k in 0..4 {
                        c[k] += d[k % 2];
                    }
                } else {
                    let e = EDGES[*handle];
                    for k in 0..2 {
                        if e[k] == 0. {
                            c[k] += d[k];
                        } else if e[k] == 1. {
                            c[k + 2] += d[k];
                        }
                    }
                }
                self.arte.crop = Some(c);
            }
        }
        if up {
            self.release(g, canvas);
        } else {
            self.arte.gesture = Some(g);
        }
    }
    fn begin(&mut self, cam: Cam, at: [f32; 2], m: egui::Modifiers, force: f32, canvas: [i32; 2]) {
        if let Some(t) = &self.arte.turn {
            let handle = grip(t, cam, at);
            let t = t.clone();
            self.arte.gesture = Some(Gesture::Turn(handle, at.map(f64::from), Box::new(t)));
            return;
        }
        if self.arte.trial.is_some() {
            self.message = "Aplique ou cancele o filtro antes".into();
            return;
        }
        let tool = self.arte.tool;
        let mode = match (m.shift, m.alt) {
            (true, true) => Mode::Cross,
            (true, false) => Mode::Add,
            (false, true) => Mode::Subtract,
            _ => self.arte.mode,
        };
        let dips = matches!(
            tool,
            Tool::Brush | Tool::Bucket | Tool::Gradient | Tool::Shape | Tool::Text
        );
        if tool == Tool::Dropper || (m.alt && dips) {
            self.sample(at);
            self.arte.gesture = Some(Gesture::Dropper);
            return;
        }
        match tool {
            Tool::Move => {
                if self.arte.pick_layer != (m.ctrl || m.command) {
                    self.layer_under(at);
                }
                self.try_art(|a| {
                    let mv = a.take_layers(at)?;
                    a.checkpoint();
                    a.arte.gesture = Some(Gesture::Move(Box::new(mv)));
                    Ok(())
                });
            }
            Tool::Rect | Tool::Oval => self.arte.gesture = Some(Gesture::Span(at, at, mode)),
            Tool::Gradient | Tool::Shape => {
                self.try_art(|a| {
                    a.paintable()?;
                    a.arte.gesture = Some(Gesture::Span(at, at, mode));
                    Ok(())
                });
            }
            Tool::Lasso => self.arte.gesture = Some(Gesture::Lasso(vec![at], mode)),
            Tool::Poly => self.arte.gesture = Some(Gesture::Poly(vec![at], mode)),
            Tool::Magnet => {
                let img = Arc::new(self.seen(canvas));
                self.arte.gesture = Some(Gesture::Magnet(vec![at], vec![], img, mode));
            }
            Tool::Quick => {
                let img = Arc::new(self.seen(canvas));
                // A seleção cresce a cada passada, a não ser com Alt.
                let mode = if mode == Mode::New { Mode::Add } else { mode };
                self.arte.gesture = Some(Gesture::Quick(img, mode));
            }
            Tool::Crop => {
                let old = self.arte.crop;
                let hit = old.and_then(|c| crop_grip(c, cam, at));
                self.arte.gesture = Some(match (hit, old) {
                    (Some(h), Some(c)) => Gesture::Crop(h, at, c),
                    _ => Gesture::Crop(4, at, [at[0], at[1], at[0], at[1]]),
                });
            }
            Tool::Magic => {
                let new = self.touch(at, canvas);
                let sel = match self.arte.sel.as_deref() {
                    Some(old) => Selection::combine(Some(old), new, Mode::Cross),
                    None => new,
                };
                self.find_paint();
                self.try_art(|a| {
                    let id = a.paintable()?;
                    a.checkpoint();
                    let offset = a.art_now().get(id).map_or([0; 2], |l| l.offset);
                    if let Some(px) = a.target(id) {
                        fill::clear(px, offset, &sel);
                    }
                    Ok(())
                });
            }
            Tool::RedEye => self.try_art(|a| {
                a.find_paint();
                let id = a.paintable()?;
                let r = (a.arte.tip().map_or(40., |b| b.size) / 2.) as i32;
                let o = a.art_now().get(id).map_or([0; 2], |l| l.offset);
                let spot = [at[0] as i32 - o[0], at[1] as i32 - o[1]];
                let mut px = a.target(id).context("Escolha uma camada")?.clone();
                ensure!(
                    super::heal::red_eye(&mut px, spot, r),
                    "Não há vermelho forte aqui. Clique no meio do olho."
                );
                a.checkpoint();
                if let Some(p) = a.target(id) {
                    *p = px;
                }
                Ok(())
            }),
            Tool::Text => self.try_art(|a| a.click_text(at)),
            Tool::Wand => {
                let new = self.touch(at, canvas);
                let sel = Selection::combine(self.arte.sel.as_deref(), new, mode);
                self.arte.set_selection(Some(sel));
            }
            Tool::Bucket => {
                let new = self.touch(at, canvas);
                let sel = match self.arte.sel.as_deref() {
                    Some(old) => Selection::combine(Some(old), new, Mode::Cross),
                    None => new,
                };
                let ink = self.arte.ink;
                self.arte.keep_color();
                self.cover_with(Some(&sel), |_, _| ink);
            }
            Tool::Stamp | Tool::Heal if m.alt => {
                self.arte.source = Some(at);
                self.message = "Origem do carimbo marcada".into();
            }
            _ => self.try_art(|a| a.start_trace(at, force)),
        }
    }
    fn start_trace(&mut self, at: [f32; 2], _force: f32) -> Result<()> {
        if !matches!(self.arte.tool, Tool::Brush | Tool::Past) {
            self.find_paint();
        }
        let id = self.paintable()?;
        let art = self.art_now();
        let l = art.get(id).context("Escolha uma camada")?;
        let on_mask = self.arte.on_mask;
        let ink = if on_mask {
            [0, 0, 0, 255]
        } else {
            self.arte.ink
        };
        let act = match self.arte.tool {
            Tool::Eraser => Act::Erase,
            Tool::Stamp | Tool::Heal => {
                let from = self
                    .arte
                    .source
                    .context("Alt+clique marca de onde copiar")?;
                Act::Clone([
                    (from[0] - at[0]).round() as i32,
                    (from[1] - at[1]).round() as i32,
                ])
            }
            Tool::Smudge => Act::Smudge,
            Tool::Blur => Act::Blur,
            Tool::Dodge => Act::Dodge,
            Tool::Burn => Act::Burn,
            Tool::Sharpen => Act::Sharpen,
            Tool::Sponge => Act::Sponge(self.arte.more),
            Tool::Past => Act::Restore,
            Tool::Match => Act::Match(self.arte.tolerance),
            Tool::Spot => Act::Mark,
            Tool::Liquify => {
                [Act::Push, Act::Swell, Act::Shrink, Act::Swirl][self.arte.bend.min(3)]
            }
            _ => Act::Paint(ink),
        };
        if matches!(act, Act::Paint(_)) && !on_mask {
            self.arte.keep_color();
        }
        let brush = *self.arte.tip().context("Escolha um pincel")?;
        let base = match &l.mask {
            Some(m) if on_mask => &m.pixels,
            _ => &l.pixels,
        };
        let keep = l.keep_alpha && !on_mask;
        let canvas = art.canvas(self.doc.size);
        // Nada é pintado fora da folha: viraria uma peça maior que ela no Desenhar.
        let whole = || Some(std::sync::Arc::new(Selection::all(canvas)));
        let sel = self.arte.sel.clone().or_else(whole);
        let offset = l.offset;
        let mut trace = Trace::new(act, brush, base, offset, sel, keep);
        trace.blend = self.arte.tool == Tool::Heal;
        trace.mirror = self.arte.mirror(canvas, offset);
        if act == Act::Restore {
            trace = trace.with_past(self.past_pixels(id, on_mask, offset)?);
        }
        self.checkpoint();
        self.arte.gesture = Some(Gesture::Trace(Box::new(trace), id, offset));
        Ok(())
    }
    fn release(&mut self, g: Gesture, canvas: [i32; 2]) {
        match g {
            Gesture::Span(a, b, mode) => {
                let small = (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) < 1.;
                let tool = self.arte.tool;
                match tool {
                    Tool::Rect | Tool::Oval => {
                        // Um clique solto limpa a seleção.
                        let new = if small {
                            Selection::empty(canvas)
                        } else if tool == Tool::Rect {
                            Selection::rect(canvas, a, b)
                        } else {
                            Selection::ellipse(canvas, a, b)
                        };
                        let sel = Selection::combine(self.arte.sel.as_deref(), new, mode);
                        self.arte.set_selection(Some(sel));
                    }
                    Tool::Gradient if !small => {
                        let (stops, way) = (self.arte.stops(), self.arte.way);
                        let sel = self.arte.sel.clone();
                        self.arte.keep_color();
                        self.cover_with(sel.as_deref(), |x, y| {
                            fill::ramp(&stops, fill::along(a, b, way, x, y))
                        });
                    }
                    Tool::Shape => self.try_art(|x| x.drop_shape(a, b, canvas)),
                    _ => {}
                }
            }
            Gesture::Lasso(points, mode) => {
                let new = if points.len() < 3 {
                    Selection::empty(canvas)
                } else {
                    Selection::lasso(canvas, &points)
                };
                let sel = Selection::combine(self.arte.sel.as_deref(), new, mode);
                self.arte.set_selection(Some(sel));
            }
            Gesture::Magnet(mut points, live, _, mode) => {
                points.extend(live);
                let new = if points.len() < 6 {
                    Selection::empty(canvas)
                } else {
                    Selection::lasso(canvas, &points)
                };
                let sel = Selection::combine(self.arte.sel.as_deref(), new, mode);
                self.arte.set_selection(Some(sel));
            }
            Gesture::Trace(trace, id, _) if trace.act == Act::Mark => self.mend(&trace, id),
            Gesture::Crop(..) => {
                if let Some(c) = &mut self.arte.crop {
                    let [a, b, x, y] = c.map(f32::round);
                    *c = [a.min(x), b.min(y), a.max(x), b.max(y)];
                    if c[2] - c[0] < 2. || c[3] - c[1] < 2. {
                        self.arte.crop = None;
                    }
                }
            }
            // Um traço todo fora da folha não ocupa um passo de desfazer.
            Gesture::Trace(..) if self.undo.last().is_some_and(|u| **u == self.doc) => {
                self.undo.pop();
            }
            Gesture::Move(mv)
                if mv.by == [0; 2] && self.undo.last().is_some_and(|u| **u == self.doc) =>
            {
                self.undo.pop();
            }
            _ => {}
        }
    }
    /// O que as ferramentas de cor enxergam: a camada, ou tudo o que aparece.
    pub(super) fn seen(&mut self, canvas: [i32; 2]) -> Vec<u8> {
        let art = self.art_now();
        let all = Area::new(0, 0, canvas[0], canvas[1]);
        match art
            .get(art.active)
            .filter(|l| !l.group && !self.arte.all_layers)
        {
            Some(l) => l.pixels.to_rgba(all.shift(l.offset.map(|v| -v))),
            None => compose::render(&art, all),
        }
    }
    pub(super) fn close_poly(&mut self, canvas: [i32; 2]) {
        let Some(Gesture::Poly(points, mode)) = self.arte.gesture.take() else {
            return;
        };
        let new = Selection::lasso(canvas, &points);
        let sel = Selection::combine(self.arte.sel.as_deref(), new, mode);
        self.arte.set_selection(Some(sel));
    }
    /// Pontos parecidos com o do clique, para a varinha e o balde.
    fn touch(&mut self, at: [f32; 2], canvas: [i32; 2]) -> Selection {
        let img = self.seen(canvas);
        let at = at.map(|v| v.floor() as i32);
        Selection::wand(canvas, &img, at, self.arte.tolerance, self.arte.near)
    }
    fn sample(&mut self, at: [f32; 2]) {
        let art = self.art_now();
        let [x, y] = at.map(|v| v.floor() as i32);
        let px = compose::part(&art, Area::new(x, y, x + 1, y + 1));
        if px[3] > 0 {
            self.arte.ink = [px[0], px[1], px[2], px[3]];
        }
    }
    /// Escolhe a camada visível mais alta com pintura no ponto.
    fn layer_under(&mut self, at: [f32; 2]) {
        let art = self.art_now();
        let [x, y] = at.map(|v| v.floor() as i32);
        let hit = art
            .layers
            .iter()
            .filter(|l| !l.group && !art.is_hidden(l.id))
            .filter(|l| l.pixels.get(x - l.offset[0], y - l.offset[1])[3] > 40);
        // A ordem da lista só vale entre irmãs, então conta a posição de cada grupo acima.
        let depth = |id: u32| {
            let mut out = vec![];
            let mut now = Some(id);
            while let Some(l) = now.and_then(|id| art.get(id)) {
                out.push(art.at(l.id).unwrap_or(0));
                now = (l.parent != 0).then_some(l.parent);
            }
            out.reverse();
            out
        };
        if let Some(id) = hit.map(|l| l.id).max_by_key(|&id| depth(id)) {
            self.arte.picks.clear();
            self.use_layer(id);
        }
    }
    fn take_layers(&mut self, from: [f32; 2]) -> Result<Moving> {
        let art = self.art_now();
        let ids = self.chosen_layers();
        ensure!(
            !ids.iter().any(|&i| art.is_locked(i)),
            "A camada está travada"
        );
        let mut piece = None;
        if let (Some(sel), Some(l)) = (
            self.arte.sel.clone(),
            art.get(art.active).filter(|l| !l.group),
        ) {
            let up = fill::lift(&l.pixels, l.offset, &sel);
            if !up.is_empty() {
                let mut rest = l.pixels.clone();
                fill::clear(&mut rest, l.offset, &sel);
                piece = Some((l.id, rest, up, sel));
            }
        }
        Ok(Moving {
            from,
            by: [0; 2],
            ids,
            piece,
        })
    }
    fn drag_layers(&mut self, mv: &mut Moving, by: [i32; 2]) {
        if by == mv.by {
            return;
        }
        let step = [by[0] - mv.by[0], by[1] - mv.by[1]];
        mv.by = by;
        let Some((id, rest, up, sel)) = &mv.piece else {
            let art = self.art_mut();
            // Um filho escolhido junto com o grupo não anda duas vezes.
            for &id in &mv.ids {
                if !mv.ids.iter().any(|&o| o != id && art.inside(id, o)) {
                    art.shift(id, step);
                }
            }
            return;
        };
        let mut px = rest.clone();
        if let Some(e) = up.extent() {
            px.edit(e.shift(by), |x, y, row| {
                for (i, p) in row.chunks_exact_mut(4).enumerate() {
                    let c = up.get(x + i as i32 - by[0], y - by[1]);
                    fill::dye(p, c, 1., false);
                }
            });
            px.trim();
        }
        if let Some(l) = self.art_mut().get_mut(*id) {
            l.pixels = px;
        }
        let mut moved = Selection::empty(sel.size);
        let all = moved.canvas();
        if let Some(e) = sel.extent() {
            let e = e.shift(by).cross(all);
            for y in e.y0..e.y1 {
                for x in e.x0..e.x1 {
                    moved.px[all.index(x, y)] = sel.at(x - by[0], y - by[1]);
                }
            }
        }
        self.arte.set_selection(Some(moved));
    }
    /// Move uma alça da transformação. Devolve se algo mudou.
    fn pull(
        &mut self,
        handle: usize,
        from: [f64; 2],
        start: &Turn,
        at: [f64; 2],
        m: egui::Modifiers,
    ) -> bool {
        let (shift, alt) = (m.shift, m.alt);
        let mut new = start.clone();
        // Ctrl entorta sem trocar o modo na barra: lados inclinam, cantos vão para onde quiser.
        let ctrl = (m.ctrl || m.command) && start.mode == 0 && handle < 8;
        if ctrl {
            new.set_mode(if handle.is_multiple_of(2) { 2 } else { 1 });
            if let Some(b) = new.bend_to(handle, from, at) {
                new.bend = b;
            }
        }
        match handle {
            _ if ctrl => {}
            9 => new.center = [0, 1].map(|k| start.center[k] + at[k] - from[k]),
            8 => {
                let c = start.center;
                let turn = |p: [f64; 2]| (p[1] - c[1]).atan2(p[0] - c[0]).to_degrees();
                new.angle = start.angle + turn(at) - turn(from);
                if shift {
                    new.angle = (new.angle / 15.).round() * 15.;
                }
                new.angle = (new.angle + 180.).rem_euclid(360.) - 180.;
            }
            h if start.mode != 0 => {
                if let Some(b) = start.bend_to(h - if h >= 10 { 10 } else { 0 }, from, at) {
                    new.bend = b;
                }
            }
            h => {
                let e = EDGES[h];
                let a = start.area;
                let size = [f64::from(a.w()), f64::from(a.h())];
                let to = |e: [f64; 2]| {
                    [
                        f64::from(a.x0) + e[0] * size[0],
                        f64::from(a.y0) + e[1] * size[1],
                    ]
                };
                // O lado oposto fica parado; com Alt, fica o centro.
                let fixed = if alt {
                    [0.5; 2]
                } else {
                    [1. - e[0], 1. - e[1]]
                };
                let anchor = start.carry(to(fixed));
                let (s, c) = start.angle.to_radians().sin_cos();
                let (dx, dy) = (at[0] - anchor[0], at[1] - anchor[1]);
                let own = [c * dx + s * dy, c * dy - s * dx];
                for k in 0..2 {
                    let span = (e[k] - fixed[k]) * size[k];
                    if e[k] != 0.5 && span != 0. {
                        let v = own[k] / span;
                        new.scale[k] = if v.abs() < 0.01 {
                            0.01_f64.copysign(v)
                        } else {
                            v
                        };
                    }
                }
                let corner = e[0] != 0.5 && e[1] != 0.5;
                if corner && !shift {
                    // Os cantos guardam a proporção; Shift solta.
                    let k = [0, 1].map(|k| new.scale[k] / start.scale[k]);
                    let k = if k[0].abs() > k[1].abs() { k[0] } else { k[1] };
                    new.scale = start.scale.map(|v| v * k);
                }
                let moved = new.carry(to(fixed));
                for k in 0..2 {
                    new.center[k] += anchor[k] - moved[k];
                }
            }
        }
        let old = self.arte.turn.replace(new.clone());
        old.is_none_or(|o| {
            (o.center, o.scale, o.angle, o.bend) != (new.center, new.scale, new.angle, new.bend)
        })
    }
    fn studio_overlay(&mut self, ui: &Ui, p: &egui::Painter, cam: Cam, response: &egui::Response) {
        let time = if crate::motion::on(ui.ctx()) {
            ui.input(|i| i.time)
        } else {
            0.
        };
        ants(p, cam, &self.arte.border, time);
        if !self.arte.border.is_empty() && crate::motion::on(ui.ctx()) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(80));
        }
        let two = |points: Vec<Pos2>| {
            p.add(Shape::line(
                points.clone(),
                Stroke::new(3_f32, Color32::WHITE),
            ));
            p.add(Shape::line(points, Stroke::new(1.25_f32, SELECAO)));
        };
        match &self.arte.gesture {
            Some(Gesture::Span(a, b, _)) => {
                let r = Rect::from_two_pos(cam.screen(*a), cam.screen(*b));
                let tool = self.arte.tool;
                let oval = tool == Tool::Oval || (tool == Tool::Shape && self.arte.form == 1);
                let straight =
                    tool == Tool::Gradient || (tool == Tool::Shape && self.arte.form == 2);
                if straight {
                    two(vec![cam.screen(*a), cam.screen(*b)]);
                } else if oval {
                    let ring = (0..=64)
                        .map(|i| {
                            let (s, c) = (i as f32 / 64. * std::f32::consts::TAU).sin_cos();
                            r.center() + vec2(c * r.width(), s * r.height()) / 2.
                        })
                        .collect();
                    two(ring);
                } else {
                    two(vec![
                        r.left_top(),
                        r.right_top(),
                        r.right_bottom(),
                        r.left_bottom(),
                        r.left_top(),
                    ]);
                }
            }
            Some(Gesture::Lasso(points, _)) => {
                two(points.iter().map(|&q| cam.screen(q)).collect());
            }
            Some(Gesture::Magnet(points, live, ..)) => {
                two(points.iter().chain(live).map(|&q| cam.screen(q)).collect());
            }
            Some(Gesture::Poly(points, _)) => {
                let mut line: Vec<_> = points.iter().map(|&q| cam.screen(q)).collect();
                line.extend(ui.input(|i| i.pointer.hover_pos()));
                p.circle(line[0], 4., Color32::WHITE, Stroke::new(1.5_f32, SELECAO));
                two(line);
            }
            _ => {}
        }
        self.studio_marks(p, cam.origin, cam.k);
        if let Some(c) = self.arte.crop.filter(|_| self.arte.tool == Tool::Crop) {
            let r = Rect::from_two_pos(cam.screen([c[0], c[1]]), cam.screen([c[2], c[3]]));
            // O que vai sair fica escurecido.
            let all = p.clip_rect();
            for part in [
                Rect::from_min_max(all.min, pos2(all.right(), r.top())),
                Rect::from_min_max(pos2(all.left(), r.bottom()), all.max),
                Rect::from_min_max(pos2(all.left(), r.top()), pos2(r.left(), r.bottom())),
                Rect::from_min_max(pos2(r.right(), r.top()), pos2(all.right(), r.bottom())),
            ] {
                if part.is_positive() {
                    p.rect_filled(part, 0., Color32::from_black_alpha(130));
                }
            }
            let line = Stroke::new(1_f32, Color32::from_white_alpha(120));
            for k in [1., 2.] {
                p.vline(r.left() + r.width() * k / 3., r.y_range(), line);
                p.hline(r.x_range(), r.top() + r.height() * k / 3., line);
            }
            two(vec![
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ]);
            for e in EDGES {
                let at = r.min + vec2(r.width() * e[0] as f32, r.height() * e[1] as f32);
                let h = Rect::from_center_size(at, Vec2::splat(9.));
                let edge = Stroke::new(1.5_f32, SELECAO);
                p.rect(h, 1., Color32::WHITE, edge, StrokeKind::Middle);
            }
        }
        if let Some(t) = &self.arte.turn {
            let at = |q: [f64; 2]| cam.screen(q.map(|v| v as f32));
            let mut ring: Vec<_> = t.outline(t.area).iter().map(|&q| at(q)).collect();
            ring.push(ring[0]);
            two(ring);
            let (knob, top) = knob(t, cam);
            two(vec![top, knob]);
            p.circle(
                knob,
                6.,
                theme::CLARO.primaria,
                Stroke::new(2_f32, Color32::WHITE),
            );
            let spots = t.handles();
            if spots.len() == 16 {
                let thin = Stroke::new(1_f32, SELECAO);
                for k in 0..4 {
                    let row: Vec<_> = (0..4).map(|i| at(spots[k * 4 + i])).collect();
                    let column: Vec<_> = (0..4).map(|i| at(spots[i * 4 + k])).collect();
                    p.add(Shape::line(row, thin));
                    p.add(Shape::line(column, thin));
                }
            }
            for q in spots {
                let r = Rect::from_center_size(at(q), Vec2::splat(9.));
                p.rect(
                    r,
                    1.,
                    Color32::WHITE,
                    Stroke::new(1.5_f32, SELECAO),
                    StrokeKind::Middle,
                );
            }
        } else if self.arte.tool == Tool::Move {
            let art = self.art_now();
            let ids = self.chosen_layers();
            if let Some(a) = ids
                .iter()
                .filter_map(|&i| art.extent(i))
                .reduce(Area::union)
            {
                let r = Rect::from_two_pos(
                    cam.screen([a.x0 as f32, a.y0 as f32]),
                    cam.screen([a.x1 as f32, a.y1 as f32]),
                );
                let edge = Stroke::new(1_f32, theme::CLARO.primaria);
                p.rect_stroke(r, 0., edge, StrokeKind::Outside);
            }
        }
        if !response.hovered() {
            return;
        }
        let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let (space, alt) = ui.input(|i| (i.key_down(egui::Key::Space), i.modifiers.alt));
        if space || matches!(self.arte.gesture, Some(Gesture::Pan(..))) {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
            return;
        }
        if let Some(t) = &self.arte.turn {
            ui.ctx()
                .set_cursor_icon(match grip(t, cam, cam.at(pointer)) {
                    8 if t.mode == 0 => CursorIcon::Grab,
                    8 => CursorIcon::Default,
                    9 => CursorIcon::Move,
                    _ => CursorIcon::Crosshair,
                });
            return;
        }
        let tool = self.arte.tool;
        if let (Some(b), false) = (self.arte.tip().copied(), alt) {
            let r = b.size / 2. * cam.k;
            if r > 2.5 {
                p.circle_stroke(
                    pointer,
                    r + 1.,
                    Stroke::new(1_f32, Color32::from_white_alpha(200)),
                );
                p.circle_stroke(
                    pointer,
                    r,
                    Stroke::new(1_f32, Color32::from_black_alpha(210)),
                );
                ui.ctx().set_cursor_icon(if r > 8. {
                    CursorIcon::None
                } else {
                    CursorIcon::Crosshair
                });
                if r > 8. {
                    p.circle_filled(pointer, 1.5, SELECAO);
                }
            } else {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            if let (Tool::Stamp | Tool::Heal, Some(s)) = (tool, self.arte.source) {
                let at = cam.screen(s);
                for d in [vec2(6., 0.), vec2(0., 6.)] {
                    two(vec![at - d, at + d]);
                }
            }
            return;
        }
        ui.ctx().set_cursor_icon(match tool {
            Tool::Move => CursorIcon::Move,
            Tool::Text => CursorIcon::Text,
            _ => CursorIcon::Crosshair,
        });
    }
}
/// Alça de girar e o ponto da borda de onde ela sai.
fn knob(t: &Turn, cam: Cam) -> (Pos2, Pos2) {
    let a = t.area;
    let q = t.place([f64::from(a.x0 + a.x1) / 2., f64::from(a.y0)]);
    let top = cam.screen(q.map(|v| v as f32));
    let c = cam.screen(t.center.map(|v| v as f32));
    let d = top - c;
    let d = if d.length() < 1. {
        vec2(0., -1.)
    } else {
        d.normalized()
    };
    (top + d * 26., top)
}
/// Alça sob o ponteiro: 0 a 7 na borda, 8 gira, 9 move, de 10 em diante a malha.
fn grip(t: &Turn, cam: Cam, at: [f32; 2]) -> usize {
    let p = cam.screen(at);
    if knob(t, cam).0.distance(p) < 12. {
        return 8;
    }
    let spots: Vec<Pos2> = (t.handles().iter())
        .map(|q| cam.screen(q.map(|v| v as f32)))
        .collect();
    if spots.len() == 16 {
        let near = |i: &usize| spots[*i].distance(p);
        if let Some(i) = (0..16).min_by(|a, b| near(a).total_cmp(&near(b)))
            && near(&i) < 12.
        {
            return 10 + i;
        }
    } else {
        // Os cantos ganham dos lados quando a peça é pequena.
        for h in [0, 2, 4, 6, 1, 3, 5, 7] {
            if spots[h].distance(p) < 10. {
                return h;
            }
        }
    }
    // Dentro do contorno move; fora dele, gira.
    let ring = t.outline(t.area);
    let [x, y] = at.map(f64::from);
    let mut inside = false;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    if inside { 9 } else { 8 }
}
/// Alça do recorte sob o ponteiro; 9 é o meio.
fn crop_grip(c: [f32; 4], cam: Cam, at: [f32; 2]) -> Option<usize> {
    let p = cam.screen(at);
    for h in [0, 2, 4, 6, 1, 3, 5, 7] {
        let e = EDGES[h].map(|v| v as f32);
        let q = [c[0] + (c[2] - c[0]) * e[0], c[1] + (c[3] - c[1]) * e[1]];
        if cam.screen(q).distance(p) < 11. {
            return Some(h);
        }
    }
    let inside = at[0] > c[0] && at[0] < c[2] && at[1] > c[1] && at[1] < c[3];
    inside.then_some(9)
}
/// Borda da seleção em branco e preto, para aparecer em qualquer cor.
fn ants(p: &egui::Painter, cam: Cam, border: &[[[i32; 2]; 2]], time: f64) {
    let clip = p.clip_rect().expand(2.);
    let mut white = egui::Mesh::default();
    let mut black = egui::Mesh::default();
    const DASH: f32 = 5.;
    let phase = (time * 14.) as f32 % (2. * DASH);
    // Seleção muito recortada: só a linha, sem os tracinhos.
    let plain = border.len() > 6000;
    for [a, b] in border {
        let [a, b] = [a, b].map(|q| cam.screen(q.map(|v| v as f32)));
        let r = Rect::from_two_pos(a, b);
        if !clip.intersects(r.expand(1.)) {
            continue;
        }
        let r = r.intersect(clip);
        let flat = r.width() >= r.height();
        let whole = Rect::from_min_max(r.min - Vec2::splat(0.6), r.max + Vec2::splat(0.6));
        white.add_colored_rect(whole, Color32::WHITE);
        if plain {
            black.add_colored_rect(whole.shrink(0.3), SELECAO);
            continue;
        }
        let (from, to) = if flat {
            (r.left(), r.right())
        } else {
            (r.top(), r.bottom())
        };
        let mut x = ((from - phase) / (2. * DASH)).floor() * 2. * DASH + phase;
        while x < to {
            let (lo, hi) = (x.max(from), (x + DASH).min(to));
            if hi > lo {
                let part = if flat {
                    Rect::from_min_max(pos2(lo, whole.top()), pos2(hi, whole.bottom()))
                } else {
                    Rect::from_min_max(pos2(whole.left(), lo), pos2(whole.right(), hi))
                };
                black.add_colored_rect(part, Color32::BLACK);
            }
            x += 2. * DASH;
        }
    }
    p.add(white);
    p.add(black);
}
