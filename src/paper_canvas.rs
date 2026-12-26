// SPDX-License-Identifier: GPL-3.0-or-later
//! Vincular ao soltar e as alças do papel de fundo, no próprio desenho.
use super::*;
use crate::paper::{Grip, Paper, takes};

/// Giro fica a esta distância do quadro do papel, em pontos da tela.
const STEM: f32 = 26.;

impl App {
    /// A forma cujo papel está com as alças à mostra.
    fn open_paper(&self) -> Option<usize> {
        let on = self.util.paper && self.tool == Tool::Select && self.panel != Panel::Cut;
        let host = on.then(|| self.host()).flatten()?;
        self.doc.shapes[host].paper.is_some().then_some(host)
    }
    pub(super) fn paper_open(&self) -> bool {
        self.open_paper().is_some()
    }
    /// Começa a mexer no papel. Um clique fora dele termina e segue para a seleção.
    pub(super) fn grab_paper(&mut self, at: Pt, view: &View) -> bool {
        let Some(i) = self.open_paper() else {
            return false;
        };
        let s = &self.doc.shapes[i];
        let Some(paper) = s.paper.as_deref() else {
            return false;
        };
        let near = |p: Pos2| p.distance(view.screen(at)) < 9.;
        let corners = paper.corners();
        let grip = if near(knob(paper, view).1) {
            Grip::Turn
        } else if let Some(k) = corners.iter().position(|&c| near(view.screen(c))) {
            Grip::Size(k)
        } else if inside(&corners, at) || s.hit(at, 0.) {
            Grip::Move
        } else {
            self.util.paper = false;
            return false;
        };
        let before = Box::new(paper.clone());
        self.checkpoint();
        self.gesture = Some(Gesture::Paper(at, before, grip));
        true
    }
    pub(super) fn drag_paper(
        &mut self,
        start: Pt,
        before: &Paper,
        grip: Grip,
        at: Pt,
        straight: bool,
    ) {
        let Some(i) = self.open_paper() else { return };
        let mut paper = before.clone();
        let by = [at[0] - start[0], at[1] - start[1]];
        match grip {
            Grip::Move => {
                let mut by = by;
                if straight {
                    by[usize::from(by[0].abs() > by[1].abs())] = 0.;
                }
                paper.shift(by);
            }
            Grip::Size(k) => {
                // O canto oposto fica parado e a proporção se mantém.
                let corners = before.corners();
                let (fixed, from) = (corners[(k + 2) % 4], corners[k]);
                let side = [from[0] - fixed[0], from[1] - fixed[1]];
                let now = [side[0] + by[0], side[1] + by[1]];
                let full = side[0] * side[0] + side[1] * side[1];
                let k = (side[0] * now[0] + side[1] * now[1]) / full.max(1e-12);
                let k = k.max(1. / before.size()[0].max(1e-6)).min(1e4);
                paper.map(|p| std::array::from_fn(|j| fixed[j] + (p[j] - fixed[j]) * k));
            }
            Grip::Turn => {
                let c = before.center();
                let mut to = before.angle() + angle(c, at) - angle(c, start);
                if straight {
                    to = (to / 15.).round() * 15.;
                }
                paper.rotate_to(to);
            }
        }
        self.doc.shapes[i].paper = Some(std::sync::Arc::new(paper));
    }
    /// O papel inteiro, mais claro fora da forma, e as alças dele.
    pub(super) fn paper_ghost(&self, p: &egui::Painter, view: &View) {
        let Some(i) = self.open_paper() else { return };
        let Some(paper) = self.doc.shapes[i].paper.as_deref() else {
            return;
        };
        let corners = paper.corners();
        let at = corners.map(|c| view.screen(c));
        if !paper.repeat
            && let Some(id) = self.images.texture(&paper.shown())
        {
            let uv = paper.uv();
            let mut mesh = Mesh::with_texture(id);
            for (c, pos) in corners.iter().zip(at) {
                let [u, v] = uv(*c);
                mesh.vertices.push(egui::epaint::Vertex {
                    pos,
                    uv: egui::pos2(u as f32, v as f32),
                    color: Color32::WHITE.gamma_multiply(0.3),
                });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            p.add(egui::Shape::mesh(mesh));
        }
        let line = |w: f32, c: Color32| egui::Shape::closed_line(at.to_vec(), Stroke::new(w, c));
        p.add(line(3., CLARO.painel));
        p.add(line(1.5, ENCAIXE));
        let (from, knob) = knob(paper, view);
        p.line_segment([from, knob], Stroke::new(1.5_f32, ENCAIXE));
        for pos in at {
            p.circle(pos, 5.5, CLARO.painel, Stroke::new(2_f32, ENCAIXE));
        }
        p.circle(knob, 6., ENCAIXE, Stroke::new(1.5_f32, CLARO.painel));
    }
    /// Durante o arraste de uma peça: mostra onde ela entra se a tecla estiver segurada, e
    /// devolve a forma que a recebe.
    pub(super) fn drop_target(&mut self, p: &egui::Painter, view: &View, at: Pt) -> Option<usize> {
        if self.panel == Panel::Cut {
            return None;
        }
        let key = crate::keys::shown("U");
        if !p.ctx().input(|i| i.key_down(egui::Key::U)) {
            let over = self.doc.shapes.iter().enumerate().any(|(i, s)| {
                !self.sel.contains(&i)
                    && !s.hidden
                    && !s.locked
                    && (s.raster.is_some() || takes(s))
                    && s.bbox().contains(at)
            });
            if over && !key.is_empty() {
                self.message = format!("Segure {key} e solte para vincular as peças");
            }
            return None;
        }
        let host = self.under(at)?;
        let s = &self.doc.shapes[host];
        for path in &s.paths {
            let line: Vec<_> = path.iter().map(|&c| view.screen(c)).collect();
            p.add(egui::Shape::line(
                line.clone(),
                Stroke::new(5_f32, CLARO.painel),
            ));
            p.add(egui::Shape::line(line, Stroke::new(2.5_f32, ENCAIXE)));
        }
        tag(
            p,
            view.rect(s.bbox()).left_top() - vec2(0., 10.),
            Align2::LEFT_BOTTOM,
            "Solte para vincular",
            FontId::proportional(12.5),
        );
        Some(host)
    }
}
/// Onde a haste do giro começa e termina: do meio do lado de cima, para fora do papel.
fn knob(paper: &Paper, view: &View) -> (Pos2, Pos2) {
    let [a, b, ..] = paper.corners().map(|c| view.screen(c));
    let (from, center) = (a + (b - a) / 2., view.screen(paper.center()));
    let out = (from - center).normalized();
    (from, from + out * STEM)
}
fn inside(corners: &[Pt; 4], at: Pt) -> bool {
    let side = |i: usize| {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        (b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])
    };
    (0..4).all(|i| side(i) >= 0.) || (0..4).all(|i| side(i) <= 0.)
}
