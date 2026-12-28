// SPDX-License-Identifier: GPL-3.0-or-later
//! Transformar no Desenhar, com as mesmas alças e opções do Avançado. As contas são feitas
//! em milésimos de milímetro, porque lá a medida é o ponto inteiro da pintura.
use super::*;
use crate::arte::turn::{Bend, PIVOT, Turn};
use crate::canvas::View;
use crate::shell::edit_sections::push;
use egui::{Align2, Frame, Pos2, Rect, vec2};

const FINE: f64 = 1000.;

pub(crate) struct Reshape {
    pub turn: Turn,
    /// As peças de antes, e as mesmas com as imagens reduzidas para o arraste.
    base: Vec<Shape>,
    light: Vec<Shape>,
    sel: Vec<usize>,
    tab: Arc<()>,
    /// O que a última conta deixou no desenho. Se mudou por fora, o Transformar termina.
    made: Vec<Shape>,
    /// Falta refazer com as imagens inteiras.
    pending: bool,
    /// A faixa fica embaixo quando em cima ela taparia as alças. Decide só ao abrir.
    low: Option<bool>,
}
fn fine(p: Pt) -> Pt {
    p.map(|v| v * FINE)
}
fn coarse(p: Pt) -> Pt {
    p.map(|v| v / FINE)
}
/// As peças no lugar que a transformação pede.
fn moved(items: &[Shape], turn: &Turn) -> Result<Vec<Shape>> {
    let place = |p: Pt| coarse(turn.place(fine(p)));
    if matches!(turn.bend, Bend::None) {
        return Ok((items.iter())
            .map(|s| {
                let mut s = s.clone();
                s.angle = crate::model::turn_angle(s.angle + turn.angle);
                s.transform(place);
                s
            })
            .collect());
    }
    crate::warp::apply_map(items, &place)
}
impl App {
    pub(crate) fn start_reshape(&mut self) {
        if self.reshape.take().is_some() {
            return;
        }
        self.sel
            .retain(|&i| !self.doc.shapes[i].locked && !self.doc.shapes[i].hidden);
        let Some(b) = self.bbox().filter(|b| b.size().iter().all(|v| *v > 1e-3)) else {
            self.message = "Selecione uma peça para transformar".into();
            return;
        };
        if self.panel == Panel::Cut {
            self.panel_to(Panel::Design);
        }
        self.tool = Tool::Select;
        self.gesture = None;
        self.util.paper = false;
        let [a, z] = [b.min, b.max].map(|p| fine(p).map(|v| v.round() as i32));
        let area = crate::arte::pixels::Area::new(a[0], a[1], z[0], z[1]);
        let mut turn = Turn::new(Arc::new(crate::arte::Art::new(72)), vec![], area);
        if self.settings.show_pivot {
            turn.pivot = self.util.pivot;
        }
        let base = self.chosen();
        self.checkpoint();
        self.reshape = Some(Box::new(Reshape {
            turn,
            light: base.iter().map(crate::live::lighter).collect(),
            made: base.clone(),
            base,
            sel: self.sel.clone(),
            tab: self.tab_token.clone(),
            pending: false,
            low: None,
        }));
    }
    /// O Transformar acaba quando o desenho muda por outro caminho.
    fn reshape_alive(&self) -> bool {
        self.reshape.as_ref().is_some_and(|r| {
            r.sel == self.sel
                && Arc::ptr_eq(&r.tab, &self.tab_token)
                && self.tool == Tool::Select
                && self.panel != Panel::Cut
                && !self.arte.open
                && (r.sel.iter().zip(&r.made)).all(|(&i, s)| self.doc.shapes.get(i) == Some(s))
        })
    }
    pub(crate) fn finish_reshape(&mut self, keep: bool) {
        let Some(r) = self.reshape.take() else {
            return;
        };
        self.gesture = None;
        if !keep {
            for (&i, s) in r.sel.iter().zip(r.base) {
                self.doc.shapes[i] = s;
            }
        }
        // Sem mudança, o passo guardado ao começar não serve para nada.
        if self.undo.last().is_some_and(|u| **u == self.doc) {
            self.undo.pop();
        }
    }
    fn redo_reshape(&mut self) {
        let Some(mut r) = self.reshape.take() else {
            return;
        };
        let source = if self.pressing { &r.light } else { &r.base };
        match moved(source, &r.turn) {
            Ok(made) => {
                for (&i, s) in r.sel.iter().zip(&made) {
                    self.doc.shapes[i] = s.clone();
                }
                r.made = made;
            }
            // Um canto que cruza os vizinhos não tem resultado. A peça fica como estava.
            Err(e) => self.message = crate::plain::explain(&e),
        }
        r.pending = self.pressing;
        self.reshape = Some(r);
    }
    pub(crate) fn reshape_press(&mut self, at: Pt, view: &View) -> bool {
        let Some(r) = &self.reshape else {
            return false;
        };
        let seen = |q: Pt| view.screen(coarse(q));
        let handle = (r.turn).grip(&seen, view.screen(at), self.settings.show_pivot);
        self.gesture = Some(Gesture::Turn(handle, at, Box::new(r.turn.clone())));
        true
    }
    pub(crate) fn reshape_drag(
        &mut self,
        handle: usize,
        from: Pt,
        start: &Turn,
        at: Pt,
        m: egui::Modifiers,
    ) {
        let Some(r) = &mut self.reshape else {
            return;
        };
        let new = start.pull(handle, fine(from), fine(at), m);
        let changed = !r.turn.same(&new);
        r.turn = new;
        if handle == PIVOT {
            self.util.pivot = r.turn.pivot;
        } else if changed {
            self.redo_reshape();
        }
    }
    /// As alças sobre o desenho e a faixa de opções no alto dele.
    pub(crate) fn paint_reshape(
        &mut self,
        ui: &egui::Ui,
        p: &egui::Painter,
        view: &View,
        area: Rect,
    ) {
        if self.reshape.is_none() {
            return;
        }
        if !self.reshape_alive() {
            self.reshape = None;
            return;
        }
        if !self.pressing && self.reshape.as_ref().is_some_and(|r| r.pending) {
            self.redo_reshape();
        }
        let Some(r) = &self.reshape else {
            return;
        };
        let seen = |q: Pt| -> Pos2 { view.screen(coarse(q)) };
        r.turn.paint(p, &seen, self.settings.show_pivot);
        if let Some(at) = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|q| area.contains(*q))
        {
            let icon = r.turn.cursor(&seen, at, self.settings.show_pivot);
            ui.ctx().set_cursor_icon(icon);
        }
        let narrow = area.width() < 700.;
        let low = r.low.unwrap_or_else(|| {
            let room = if narrow { 130. } else { 96. };
            let ys = r.turn.handles().into_iter().map(|q| seen(q).y);
            let (top, end) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
            let covered = top < area.top() + room;
            let low = covered && end < area.bottom() - room;
            if covered && !low {
                // Não cabe em nenhum dos lados: a vista recua para as alças ficarem livres.
                let free = (area.height() - room - 24.).max(60.);
                let k = (free / (end - top).max(1.)).min(1.);
                let zoom = (self.zoom * k).clamp(0.15, 24.);
                let k = zoom / self.zoom;
                let middle = area.center().y + ((top + end) / 2. - area.center().y) * k;
                self.zoom = zoom;
                self.pan *= k;
                self.pan.y += area.top() + room + free / 2. - middle;
                self.glide.jump(self.pan, self.zoom);
                ui.ctx().request_repaint();
            }
            low
        });
        if let Some(r) = &mut self.reshape {
            r.low = Some(low);
        }
        let (side, at) = if low {
            (Align2::CENTER_BOTTOM, area.center_bottom() - vec2(0., 24.))
        } else {
            (Align2::CENTER_TOP, area.center_top() + vec2(0., 10.))
        };
        let (mut changed, mut end) = (false, None);
        egui::Area::new(egui::Id::new("transformar"))
            .order(egui::Order::Middle)
            .pivot(side)
            .fixed_pos(at)
            .constrain_to(area)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    let buttons = |ui: &mut egui::Ui, end: &mut Option<bool>| {
                        for (name, keep, tip) in [
                            ("Cancelar", false, "Volta ao que era (Esc)"),
                            ("Pronto", true, "Guarda e fecha (Enter)"),
                        ] {
                            if push(ui, name, true, vec2(78., 28.))
                                .on_hover_text(tip)
                                .clicked()
                            {
                                *end = Some(keep);
                            }
                        }
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8., 6.);
                        if let Some(r) = &mut self.reshape {
                            changed = r.turn.options(ui, &mut self.settings.show_pivot);
                            self.util.pivot = r.turn.pivot;
                        }
                        if !narrow {
                            buttons(ui, &mut end);
                        }
                    });
                    if narrow {
                        ui.horizontal(|ui| buttons(ui, &mut end));
                    }
                });
            });
        if changed {
            self.redo_reshape();
        }
        if let Some(keep) = end {
            self.finish_reshape(keep);
        }
    }
    pub(crate) fn pivot_check(&mut self, ui: &mut egui::Ui) {
        if ui
            .check(&mut self.settings.show_pivot, "Mostrar o ponto central")
            .changed()
            && !self.settings.show_pivot
        {
            self.util.pivot = [0.5; 2];
        }
    }
    /// O alvo do ponto central na seleção comum.
    pub(crate) fn paint_center(&self, p: &egui::Painter, view: &View, b: Bounds) {
        if self.settings.show_pivot {
            crate::arte::turn::paint_pivot(p, view.screen(self.pivot(b)));
        }
    }
    pub(crate) fn drag_center(&mut self, b: Bounds, at: Pt, free: bool) {
        self.util.pivot = std::array::from_fn(|i| {
            let v = (at[i] - b.min[i]) / b.size()[i].max(1e-6);
            let near = [0., 0.5, 1.].into_iter().find(|s| (v - s).abs() < 0.03);
            near.filter(|_| !free).unwrap_or(v)
        });
    }
}

#[test]
fn transforming_turns_around_the_chosen_point() {
    let mut app = App::default();
    let b = Bounds::between([10., 10.], [50., 30.]);
    app.doc.shapes = vec![Shape::new("Q", vec![b.rect()], INK)];
    app.sel = vec![0];
    let before = app.doc.clone();
    app.start_reshape();
    let start = app.reshape.as_ref().unwrap().turn.clone();
    // O canto de cima à esquerda vira o centro, e 90° levam a peça para o lado de baixo.
    let none = egui::Modifiers::NONE;
    app.reshape_drag(PIVOT, [30., 20.], &start, [10.2, 10.1], none);
    assert_eq!(app.util.pivot, [0., 0.]);
    assert_eq!(app.doc, before);
    let start = app.reshape.as_ref().unwrap().turn.clone();
    app.reshape_drag(8, [60., 10.], &start, [10., 60.], none);
    let now = app.doc.shapes[0].bbox();
    assert!(distance(now.min, [-10., 10.]) < 0.01, "{now:?}");
    assert!(distance(now.max, [10., 50.]) < 0.01, "{now:?}");
    assert_eq!(app.doc.shapes[0].angle, 90.);
    app.finish_reshape(false);
    assert_eq!(app.doc, before);
    assert!(app.undo.is_empty());
    // Distorcer leva um canto só, e tudo vale um passo do histórico.
    app.start_reshape();
    app.reshape.as_mut().unwrap().turn.set_mode(2);
    let start = app.reshape.as_ref().unwrap().turn.clone();
    app.reshape_drag(4, [50., 30.], &start, [70., 45.], none);
    app.finish_reshape(true);
    let now = app.doc.shapes[0].bbox();
    assert!(distance(now.min, [10., 10.]) < 0.05 && distance(now.max, [70., 45.]) < 0.05);
    assert_eq!(app.undo.len(), 1);
    app.history(true);
    assert_eq!(app.doc, before);
}
