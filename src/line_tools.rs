// SPDX-License-Identifier: GPL-3.0-or-later
//! Ferramentas de linha: arco pelo centro, arco por três pontos, onda e ziguezague. E as
//! alças de um arco pronto, com o raio e a abertura escritos na tela.
use super::*;
use crate::canvas::{View, arc};
use crate::curves::{Contour, Node};
use crate::theme::{self, CLARO, SELECAO};
use egui::{Align2, Color32, FontId, Stroke, vec2};

/// Um arco de círculo. Os ângulos são em graus, no sentido do relógio, a partir da direita.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Arc {
    pub center: Pt,
    pub radius: f64,
    pub start: f64,
    pub sweep: f64,
}
/// Como o arco termina.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Ending {
    #[default]
    Open,
    Chord,
    Slice,
}
fn degrees(center: Pt, p: Pt) -> f64 {
    (p[1] - center[1]).atan2(p[0] - center[0]).to_degrees()
}
/// O mesmo ângulo entre -180 e 180.
fn wrap(v: f64) -> f64 {
    (v + 180.).rem_euclid(360.) - 180.
}
impl Arc {
    fn point(&self, angle: f64) -> Pt {
        let (s, c) = angle.to_radians().sin_cos();
        [
            self.center[0] + self.radius * c,
            self.center[1] + self.radius * s,
        ]
    }
    /// Começo, fim e meio.
    fn marks(&self) -> [Pt; 3] {
        [0., 1., 0.5].map(|t| self.point(self.start + self.sweep * t))
    }
    pub(crate) fn contour(&self, end: Ending) -> Contour {
        let r = [self.radius; 2];
        let b = Bounds {
            min: std::array::from_fn(|i| self.center[i] - r[i]),
            max: std::array::from_fn(|i| self.center[i] + r[i]),
        };
        let mut c = arc(b, self.start, self.sweep);
        if !c.closed && end != Ending::Open {
            if end == Ending::Slice {
                c.nodes.push(Node::corner(self.center));
            }
            c.closed = true;
        }
        c
    }
    /// O arco que sai de `a`, chega em `b` e passa por `p`. `None` quando os três estão em reta.
    pub(crate) fn through(a: Pt, b: Pt, p: Pt) -> Option<Self> {
        let center = middle(a, b, p)?;
        let radius = distance(center, a);
        if radius > 50_000. {
            return None;
        }
        let start = degrees(center, a);
        let go = |to: Pt| (degrees(center, to) - start).rem_euclid(360.);
        let (end, mid) = (go(b), go(p));
        let sweep = if mid <= end { end } else { end - 360. };
        Some(Self {
            center,
            radius,
            start: wrap(start),
            sweep,
        })
    }
    /// Reconhece um arco pelo desenho, venha ele de onde vier.
    pub(crate) fn of(s: &Shape) -> Option<Self> {
        let [path] = &s.paths[..] else {
            return None;
        };
        let (n, a) = (path.len(), *path.first()?);
        if s.raster.is_some() || s.text.is_some() || n < 5 || closed(path) {
            return None;
        }
        let b = path[n - 1];
        // Uma volta quase inteira tem as pontas juntas: os terços dão um centro melhor.
        let center = middle(a, path[n / 3], path[2 * n / 3])?;
        let radius = distance(center, a);
        let slack = 0.04 + radius * 5e-4;
        if radius > 50_000.
            || path
                .iter()
                .any(|p| (distance(center, *p) - radius).abs() > slack)
        {
            return None;
        }
        let sweep: f64 = (path.windows(2))
            .map(|e| wrap(degrees(center, e[1]) - degrees(center, e[0])))
            .sum();
        let turned = (path.windows(2))
            .all(|e| wrap(degrees(center, e[1]) - degrees(center, e[0])) * sweep >= -1e-6);
        let whole = distance(b, center);
        (turned && sweep.abs() > 0.5 && sweep.abs() < 360. && whole > 0.).then(|| Self {
            center,
            radius,
            start: degrees(center, a),
            sweep,
        })
    }
}
/// Centro do círculo que passa pelos três pontos.
fn middle(a: Pt, b: Pt, c: Pt) -> Option<Pt> {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let det = 2. * (u[0] * v[1] - u[1] * v[0]);
    let size = distance(a, b).max(distance(a, c)).max(1e-9);
    if det.abs() < 1e-6 * size * size {
        return None;
    }
    let (p, q) = (u[0] * u[0] + u[1] * u[1], v[0] * v[0] + v[1] * v[1]);
    Some([
        a[0] + (v[1] * p - u[1] * q) / det,
        a[1] + (u[0] * q - v[0] * p) / det,
    ])
}
/// Onda ou ziguezague de `a` até `b`. `size` é a altura e o comprimento de cada volta, em mm.
pub(crate) fn wave(a: Pt, b: Pt, size: Pt, sharp: bool) -> Contour {
    let long = distance(a, b).max(1e-9);
    let u = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
    let at = |x: f64, y: f64| [a[0] + u[0] * x - u[1] * y, a[1] + u[1] * x + u[0] * y];
    // Um número inteiro de meias voltas, para a linha terminar em `b`.
    let halves = ((2. * long / size[1].max(0.1)).round().clamp(1., 4000.)) as usize;
    let step = long / halves as f64;
    let high = size[0] / 2.;
    let mut nodes = vec![Node::corner(a)];
    for i in 0..halves {
        let x = step * i as f64;
        let y = if i % 2 == 0 { -high } else { high };
        if sharp {
            nodes.push(Node::corner(at(x + step / 2., y)));
            continue;
        }
        // Meia volta da onda em uma curva só.
        let k = 4. / 3.;
        nodes.last_mut().unwrap().outgoing = Some(at(x + step * k / std::f64::consts::PI, y * k));
        let mut n = Node::corner(at(x + step, 0.));
        n.incoming = Some(at(x + step - step * k / std::f64::consts::PI, y * k));
        nodes.push(n);
    }
    if sharp {
        nodes.push(Node::corner(b));
    }
    Contour {
        nodes,
        closed: false,
    }
}
fn length(unit: settings::Unit, v: f64) -> String {
    format!("{:.2} {}", v / unit.factor(), unit.label()).replace('.', ",")
}
/// “87,8 mm • 45°” de um ponto ao outro, na unidade da tela.
fn measure(unit: settings::Unit, a: Pt, b: Pt) -> String {
    let turn = wrap(-degrees(a, b));
    let turn = if turn < -0.05 { turn + 360. } else { turn };
    format!("{} • {turn:.0}°", length(unit, distance(a, b)))
}

impl App {
    pub(crate) fn staking(&self) -> bool {
        matches!(self.tool, Tool::Arc | Tool::ArcBend)
    }
    /// Prende o ponto em passos de 15° em volta do primeiro.
    fn stepped(&self, from: Pt, to: Pt, straight: bool) -> Pt {
        if !straight {
            return to;
        }
        let turn = (degrees(from, to) / 15.).round() * 15.;
        let (s, c) = turn.to_radians().sin_cos();
        let r = distance(from, to);
        [from[0] + r * c, from[1] + r * s]
    }
    pub(crate) fn stake_press(&mut self, at: Pt, straight: bool) {
        match self.pen.stakes[..] {
            [_, _] => {
                self.stake_turn(at, straight);
                self.finish_stakes(at);
            }
            [a] if distance(a, at) > 0.1 => {
                let at = self.stepped(a, at, straight);
                self.pen.stakes.push(at);
                self.pen.sweep = 0.;
            }
            [_] => {}
            _ => self.pen.stakes = vec![at],
        }
    }
    /// O arraste a partir do primeiro ponto já marca o segundo.
    pub(crate) fn stake_release(&mut self, at: Pt, straight: bool) {
        if let [a] = self.pen.stakes[..]
            && distance(a, at) > 0.1
        {
            let at = self.stepped(a, at, straight);
            self.pen.stakes.push(at);
            self.pen.sweep = 0.;
        }
    }
    /// A abertura acompanha a mão e conta a volta, então passa de 180°.
    fn stake_turn(&mut self, at: Pt, straight: bool) {
        if let ([c, a], Tool::Arc) = (&self.pen.stakes[..], self.tool)
            && distance(*c, at) > 1e-6
        {
            let now = degrees(*c, at) - degrees(*c, *a);
            let sweep = self.pen.sweep + wrap(now - self.pen.sweep);
            self.pen.sweep = sweep.clamp(-360., 360.);
            if straight {
                self.pen.sweep = (self.pen.sweep / 15.).round() * 15.;
            }
        }
    }
    fn staked(&self, at: Pt) -> Option<Arc> {
        let [a, b] = self.pen.stakes[..] else {
            return None;
        };
        if self.tool == Tool::ArcBend {
            return Arc::through(a, b, at);
        }
        Some(Arc {
            center: a,
            radius: distance(a, b),
            start: degrees(a, b),
            sweep: self.pen.sweep,
        })
    }
    pub(crate) fn finish_stakes(&mut self, at: Pt) {
        let Some(made) = self.staked(at).filter(|a| a.sweep.abs() > 0.5) else {
            return;
        };
        let c = made.contour(self.util.arc_end);
        let mut s = Shape::from_curves("Arco", vec![c], self.color);
        s.fill = s.curves[0].closed && !self.settings.outline_only;
        self.dress(&mut s);
        let tool = self.tool;
        self.add(vec![s], false);
        self.pen = Default::default();
        if self.settings.keep_tool == Some(true) {
            self.tool = tool;
            self.sel.clear();
        } else {
            self.tool = Tool::Select;
        }
    }
    /// O que está sendo desenhado, com as medidas.
    pub(crate) fn paint_stakes(&mut self, p: &egui::Painter, view: &View, at: Pt, straight: bool) {
        self.stake_turn(at, straight);
        let ink = Stroke::new(1.5_f32, SELECAO);
        match self.pen.stakes[..] {
            [a] => {
                let b = self.stepped(a, at, straight);
                let faint = Stroke::new(1_f32, CLARO.borda_forte);
                p.line_segment([view.screen(a), view.screen(b)], faint);
                dot(p, view.screen(a));
                self.paint_measure(p, view, a, b);
            }
            [a, b] => {
                if let Some(arc) = self.staked(at) {
                    let line = arc.contour(self.util.arc_end).flatten();
                    let line = line.into_iter().map(|q| view.screen(q)).collect();
                    p.add(egui::Shape::line(line, ink));
                    self.paint_arc(p, view, &arc);
                } else {
                    p.line_segment([view.screen(a), view.screen(b)], ink);
                }
                if self.tool == Tool::ArcBend {
                    dot(p, view.screen(at));
                }
            }
            _ => {}
        }
    }
    /// O comprimento e o ângulo de uma linha, ao lado do ponteiro.
    pub(crate) fn paint_measure(&self, p: &egui::Painter, view: &View, a: Pt, b: Pt) {
        if distance(a, b) * f64::from(view.k) < 6. {
            return;
        }
        let at = view.screen(b) + vec2(16., -14.);
        let text = measure(self.settings.unit, a, b);
        theme::tag(p, at, Align2::LEFT_BOTTOM, text, FontId::proportional(11.5));
    }
    /// Os raios, a medida deles e a abertura.
    fn paint_arc(&self, p: &egui::Painter, view: &View, arc: &Arc) {
        let faint = Stroke::new(1_f32, CLARO.borda_forte);
        let center = view.screen(arc.center);
        let [a, b, _] = arc.marks().map(|q| view.screen(q));
        for q in [a, b] {
            p.line_segment([center, q], faint);
            dot(p, q);
        }
        let r = (arc.radius as f32 * view.k * 0.28).clamp(8., 30.);
        let small = Arc {
            radius: f64::from(r / view.k),
            ..*arc
        };
        let line = small.contour(Ending::Open).flatten();
        let line = line.into_iter().map(|q| view.screen(q)).collect();
        p.add(egui::Shape::line(line, faint));
        let font = FontId::proportional(11.5);
        let half = small.point(small.start + small.sweep / 2.);
        let away = (view.screen(half) - center).normalized() * (r + 16.);
        let text = format!("{:.0}°", arc.sweep.abs());
        theme::tag(p, center + away, Align2::CENTER_CENTER, text, font.clone());
        let text = length(self.settings.unit, arc.radius);
        let at = center + (a - center) / 2.;
        theme::tag(p, at, Align2::CENTER_CENTER, text, font);
    }
    /// O arco escolhido, se a seleção for um só.
    pub(crate) fn chosen_arc(&self) -> Option<Arc> {
        let [i] = self.sel[..] else {
            return None;
        };
        let s = &self.doc.shapes[i];
        if s.locked || s.hidden {
            None
        } else {
            Arc::of(s)
        }
    }
    pub(crate) fn paint_arc_grips(&self, p: &egui::Painter, view: &View) {
        if let Some(arc) = self.chosen_arc() {
            self.paint_arc(p, view, &arc);
            dot(p, view.screen(arc.marks()[2]));
        }
    }
    /// Alça do arco sob o ponteiro: 0 começo, 1 fim e 2 raio.
    pub(crate) fn arc_grip(&self, at: Pt, tol: f64) -> Option<(usize, Arc)> {
        let arc = self.chosen_arc()?;
        let hit = arc.marks().iter().position(|q| distance(*q, at) < tol)?;
        Some((hit, arc))
    }
    /// `was` é o arco de antes do arraste e `now` o do último quadro, que conta a volta.
    pub(crate) fn drag_arc(&mut self, grip: usize, now: &mut Arc, at: Pt, straight: bool) {
        let step = |v: f64| if straight { (v / 15.).round() * 15. } else { v };
        let angle = degrees(now.center, at);
        match grip {
            0 => {
                let end = now.start + now.sweep;
                let sweep = now.sweep - wrap(angle - now.start);
                now.sweep = step(sweep).clamp(-359., 359.);
                now.start = end - now.sweep;
            }
            1 => {
                let sweep = now.sweep + wrap(angle - now.start - now.sweep);
                now.sweep = step(sweep).clamp(-359., 359.);
            }
            _ => now.radius = distance(now.center, at).max(0.1),
        }
        if now.sweep.abs() > 0.5 {
            self.set_arc(*now);
        }
    }
    fn set_arc(&mut self, arc: Arc) {
        if let [i] = self.sel[..] {
            let s = &mut self.doc.shapes[i];
            s.curves = vec![arc.contour(Ending::Open)];
            s.rebuild_paths();
        }
    }
    /// Raio, começo e abertura do arco escolhido, em números.
    pub(crate) fn arc_fields(&mut self, ui: &mut egui::Ui) {
        use crate::shell::edit_sections::amount;
        let Some(was) = self.chosen_arc() else {
            return;
        };
        crate::ui::heading(ui, "Arco escolhido");
        let mut now = was;
        let mut moved = amount(ui, "Raio", &mut now.radius, 1. ..=300., "mm", 2);
        moved |= amount(ui, "Começo", &mut now.start, -180. ..=180., "°", 1);
        let mut open = now.sweep.abs();
        if amount(ui, "Abertura", &mut open, 1. ..=359., "°", 1) {
            now.sweep = open.copysign(now.sweep);
            moved = true;
        }
        if moved {
            self.checkpoint();
            self.set_arc(now);
        }
    }
    /// A onda escolhida refeita com as medidas de agora.
    pub(crate) fn reshape_wave(&mut self) {
        let [i] = self.sel[..] else {
            return;
        };
        let size = self.util.wave;
        let s = &self.doc.shapes[i];
        let sharp = s.name == ZIGZAG;
        if !(sharp || s.name == WAVE) || s.locked || s.paths.len() != 1 {
            return;
        }
        let (a, b) = (s.paths[0][0], *s.paths[0].last().unwrap());
        if distance(a, b) < 0.1 {
            return;
        }
        self.checkpoint();
        let s = &mut self.doc.shapes[i];
        s.curves = vec![wave(a, b, size, sharp)];
        s.rebuild_paths();
    }
}
pub(crate) const WAVE: &str = "Onda";
pub(crate) const ZIGZAG: &str = "Ziguezague";
fn dot(p: &egui::Painter, at: egui::Pos2) {
    p.circle(at, 4.5, SELECAO, Stroke::new(1.5_f32, Color32::WHITE));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.05
    }
    #[test]
    fn an_arc_is_known_by_its_drawing() {
        for sweep in [20., 72., -135., 300., -350.] {
            let made = Arc {
                center: [80., 60.],
                radius: 40.,
                start: 25.,
                sweep,
            };
            let mut s = Shape::from_curves("X", vec![made.contour(Ending::Open)], INK);
            let found = Arc::of(&s).unwrap();
            assert!(distance(found.center, made.center) < 0.05, "{found:?}");
            assert!(near(found.radius, 40.) && near(found.start, 25.));
            assert!((found.sweep - sweep).abs() < 0.2, "{found:?}");
            // Girar e aumentar por igual continua um arco. Esticar para um lado, não.
            s.transform(|[x, y]| [2. * y + 5., -2. * x]);
            assert!(near(Arc::of(&s).unwrap().radius, 80.));
            s.transform(|[x, y]| [x * 1.5, y]);
            // Um pedaço curto de elipse se confunde com um arco.
            assert!(sweep == 20. || Arc::of(&s).is_none(), "{sweep}");
        }
        let line = Shape::new("L", vec![(0..9).map(|x| [f64::from(x), 0.]).collect()], INK);
        assert!(Arc::of(&line).is_none());
    }
    #[test]
    fn three_points_give_the_side_the_hand_chose() {
        let up = Arc::through([0., 0.], [20., 0.], [10., -10.]).unwrap();
        assert!(near(up.radius, 10.) && near(up.sweep.abs(), 180.));
        let line = up.contour(Ending::Open).flatten();
        assert!(line.iter().any(|q| distance(*q, [10., -10.]) < 0.05));
        let down = Arc::through([0., 0.], [20., 0.], [10., 3.]).unwrap();
        let line = down.contour(Ending::Open).flatten();
        assert!(line.iter().all(|q| q[1] > -0.05));
        assert!(Arc::through([0., 0.], [20., 0.], [10., 0.]).is_none());
        assert!(up.contour(Ending::Chord).closed);
        assert_eq!(
            up.contour(Ending::Slice).nodes.len(),
            up.contour(Ending::Open).nodes.len() + 1
        );
    }
    #[test]
    fn the_hand_draws_past_half_a_turn_and_the_grips_edit() {
        let mut app = App::default();
        app.select_tool(Tool::Arc);
        app.stake_press([50., 50.], false);
        app.stake_release([80., 50.], false);
        for a in (0..=250).step_by(10) {
            let (s, c) = f64::from(a).to_radians().sin_cos();
            app.stake_turn([50. + 9. * c, 50. + 9. * s], false);
        }
        assert!(near(app.pen.sweep, 250.), "{}", app.pen.sweep);
        app.stake_press([50. - 3.078, 50. - 8.457], false);
        assert!(app.doc.shapes.len() == 1 && app.tool == Tool::Select);
        let arc = app.chosen_arc().unwrap();
        assert!(near(arc.radius, 30.) && (arc.sweep - 250.).abs() < 0.2);
        // O fim volta para 90°, e o raio passa a 20.
        let (grip, mut now) = app.arc_grip(arc.marks()[1], 1.).unwrap();
        assert_eq!(grip, 1);
        for a in (90..250).rev().step_by(10) {
            let (s, c) = f64::from(a).to_radians().sin_cos();
            app.drag_arc(1, &mut now, [50. + 40. * c, 50. + 40. * s], true);
        }
        app.drag_arc(1, &mut now, [50., 90.], true);
        app.drag_arc(2, &mut now, [70., 50.], false);
        let arc = app.chosen_arc().unwrap();
        assert!(
            near(arc.radius, 20.) && (arc.sweep - 90.).abs() < 0.2,
            "{arc:?}"
        );
        assert!(app.doc.shapes[0].curves[0].valid());
    }
    #[test]
    fn waves_start_and_end_where_the_hand_did() {
        for sharp in [false, true] {
            let c = wave([10., 10.], [110., 10.], [8., 20.], sharp);
            let line = c.flatten();
            assert_eq!(line[0], [10., 10.]);
            assert!(distance(*line.last().unwrap(), [110., 10.]) < 1e-9);
            let ys: Vec<_> = line.iter().map(|q| q[1]).collect();
            let (lo, hi) = (
                ys.iter().copied().fold(f64::MAX, f64::min),
                ys.iter().copied().fold(f64::MIN, f64::max),
            );
            assert!((lo - 6.).abs() < 0.1 && (hi - 14.).abs() < 0.1, "{lo} {hi}");
        }
        let mut app = App::default();
        app.util.wave = [8., 20.];
        app.tool = Tool::Zigzag;
        let s = app.drawing([0., 0.], [100., 0.], &vec![], false, false);
        app.add(vec![s], false);
        let before = app.doc.shapes[0].curves[0].nodes.len();
        app.util.wave = [4., 10.];
        app.reshape_wave();
        assert!(app.doc.shapes[0].curves[0].nodes.len() > before);
        assert_eq!(app.doc.shapes[0].bbox().max[0], 100.);
    }
}
