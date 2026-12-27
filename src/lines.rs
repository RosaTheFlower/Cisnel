// SPDX-License-Identifier: GPL-3.0-or-later
//! As linhas de uma peça, uma por uma: escolher, mover, separar, juntar e tirar os pontos
//! que sobram. Uma linha é o par da peça com o contorno dela.
use super::*;
use crate::curves::{Contour, Node};
use std::borrow::Cow;

pub(crate) type LineId = (usize, usize);
/// Desvio que a lâmina e a impressora não mostram, em mm.
pub(crate) const UNSEEN: f64 = 0.02;
/// Pontas mais perto que isto viram um ponto só.
const TOUCH: f64 = 0.05;
/// Virada, em radianos, a partir da qual um ponto é uma quina.
const CORNER: f64 = 0.52;

fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn unit(v: Pt) -> Pt {
    let l = v[0].hypot(v[1]);
    if l < 1e-12 { [0.; 2] } else { v.map(|c| c / l) }
}
/// Ângulo de `a` até `b`.
fn turn(a: Pt, b: Pt) -> f64 {
    (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
}
fn from_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let (u, v) = (sub(b, a), sub(p, a));
    let t = ((v[0] * u[0] + v[1] * u[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-12)).clamp(0., 1.);
    distance(p, [a[0] + u[0] * t, a[1] + u[1] * t])
}
fn rotated(v: Pt, by: f64) -> Pt {
    let (s, c) = by.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}
/// Um trecho entre dois pontos.
#[derive(Clone, Copy)]
struct Edge {
    b: [Pt; 4],
    curved: bool,
    look: u16,
}
impl Edge {
    fn length(&self) -> f64 {
        distance(self.b[0], self.b[3])
    }
    /// Direção na saída, ou na chegada quando `end`.
    fn way(&self, end: bool) -> Pt {
        let mut b = self.b;
        if end {
            b.reverse();
        }
        let far = b[1..].iter().find(|p| distance(**p, b[0]) > 1e-9);
        let d = far.map_or([0.; 2], |p| unit(sub(*p, b[0])));
        if end { d.map(|v| -v) } else { d }
    }
    /// Se a curva volta por cima dela mesma. Um trecho sem quinas nunca faz isso.
    fn folds(&self) -> bool {
        const STEPS: usize = 12;
        let p: [Pt; STEPS + 1] = std::array::from_fn(|k| self.at(k as f64 / STEPS as f64));
        self.curved && (p.array_windows()).any(|&[a, b, c]| turn(sub(b, a), sub(c, b)).abs() > 1.2)
    }
    fn at(&self, t: f64) -> Pt {
        let u = 1. - t;
        let w = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
        std::array::from_fn(|k| (0..4).map(|i| self.b[i][k] * w[i]).sum())
    }
}
fn edges(nodes: &[Node], closed: bool) -> Vec<Edge> {
    let n = nodes.len();
    (0..if closed { n } else { n.saturating_sub(1) })
        .map(|i| {
            let (a, b) = (nodes[i], nodes[(i + 1) % n]);
            Edge {
                b: [
                    a.point,
                    a.outgoing.unwrap_or(a.point),
                    b.incoming.unwrap_or(b.point),
                    b.point,
                ],
                curved: a.outgoing.is_some() || b.incoming.is_some(),
                look: a.look,
            }
        })
        .collect()
}
/// Tira o que não desenha nada: pontos repetidos e pontos no meio de uma reta.
fn tidy(c: &Contour) -> Contour {
    let mut out = c.clone();
    let straight = |a: &Node, b: &Node| a.outgoing.is_none() && b.incoming.is_none();
    let least = if c.closed { 3 } else { 2 };
    loop {
        let before = out.nodes.len();
        let mut kept: Vec<Node> = Vec::with_capacity(before);
        for (i, n) in out.nodes.iter().enumerate() {
            let left = before - i;
            if let Some(last) = kept.last_mut()
                && straight(last, n)
                && distance(last.point, n.point) < 1e-6
                && kept.len() + left > least
            {
                let last = kept.last_mut().unwrap();
                last.outgoing = n.outgoing;
                last.look = n.look;
                continue;
            }
            if let [.., a, b] = kept[..]
                && straight(&a, &b)
                && straight(&b, n)
                && a.look == b.look
                && kept.len() + left > least
                && between(a.point, b.point, n.point)
            {
                kept.pop();
            }
            kept.push(*n);
        }
        // O encontro do fim com o começo de uma linha fechada.
        if out.closed && kept.len() > least {
            let (a, b, c) = (kept[kept.len() - 2], kept[kept.len() - 1], kept[0]);
            if a.look == b.look
                && straight(&a, &b)
                && straight(&b, &c)
                && between(a.point, b.point, c.point)
            {
                kept.pop();
            }
        }
        if out.closed && kept.len() > least {
            let (a, b, c) = (kept[kept.len() - 1], kept[0], kept[1]);
            if a.look == b.look
                && straight(&a, &b)
                && straight(&b, &c)
                && between(a.point, b.point, c.point)
            {
                kept.remove(0);
            }
        }
        out.nodes = kept;
        if out.nodes.len() == before {
            return out;
        }
    }
}
/// `b` está em cima da reta que vai de `a` até `c`.
fn between(a: Pt, b: Pt, c: Pt) -> bool {
    let (u, v) = (sub(c, a), sub(b, a));
    let l = u[0].hypot(u[1]);
    if l < 1e-9 {
        return distance(a, b) < 1e-6;
    }
    let along = (v[0] * u[0] + v[1] * u[1]) / l;
    (u[0] * v[1] - u[1] * v[0]).abs() / l < 1e-5 && (-1e-6..=l + 1e-6).contains(&along)
}
/// Um trecho sem quinas, com menos pontos. `None` quando não dá para melhorar.
fn refit(run: &[Edge], smooth: Option<Pt>, slack: f64) -> Option<Vec<Node>> {
    if run.len() < 2 {
        return None;
    }
    let total: f64 = run.iter().map(Edge::length).sum();
    let gap = (total / 600.).max(slack / 2.).max(1e-4);
    let mut line = vec![run[0].b[0]];
    for e in run {
        let steps = ((e.length() / gap).ceil() as usize).clamp(4, 200);
        line.extend((1..=steps).map(|k| {
            let t = k as f64 / steps as f64;
            if e.curved {
                e.at(t)
            } else {
                std::array::from_fn(|i| e.b[0][i] + (e.b[3][i] - e.b[0][i]) * t)
            }
        }));
    }
    // Em uma curva feita de retas, a direção na ponta não é a da primeira reta.
    let round = |a: &Edge, b: &Edge| {
        let (p, q, r) = (a.b[0], a.b[3], b.b[3]);
        rotated(
            unit(sub(q, p)),
            -turn(sub(p, r), sub(q, r)).abs() * turn(sub(q, p), sub(r, q)).signum(),
        )
    };
    let turned = |e: &Edge| Edge {
        b: [e.b[3], e.b[2], e.b[1], e.b[0]],
        curved: e.curved,
        look: e.look,
    };
    let (first, last) = (run[0], run[run.len() - 1]);
    let (next, prior) = (run[1], run[run.len() - 2]);
    let plain = (first.way(false), last.way(true).map(|v| -v));
    let mut tries = vec![];
    if let Some(d) = smooth {
        tries.push((d, d.map(|v| -v)));
    } else {
        tries.push(plain);
        let start = if first.curved || next.curved {
            plain.0
        } else {
            round(&first, &next)
        };
        let end = if last.curved || prior.curved {
            plain.1
        } else {
            round(&turned(&last), &turned(&prior))
        };
        if (start, end) != plain {
            tries.push((start, end));
        }
    }
    tries
        .into_iter()
        .map(|(start, end)| {
            let mut out = vec![Node::corner(line[0])];
            crate::freehand::fit(&line, start, end, slack * slack, &mut out);
            out
        })
        .filter(|out| !edges(out, false).iter().any(Edge::folds))
        .min_by_key(Vec::len)
        .filter(|out| out.len() - 1 < run.len())
}
/// Quase o mesmo desenho com menos pontos. `slack` é o desvio máximo, em mm.
fn fitted(c: &Contour, slack: f64) -> Contour {
    let mut c = c.clone();
    let list = edges(&c.nodes, c.closed);
    let n = list.len();
    if n < 3 {
        return c;
    }
    let bend = |i: usize| turn(list[(i + n - 1) % n].way(true), list[i % n].way(false));
    let open_end = |i: usize| !c.closed && (i == 0 || i == n);
    // Uma reta de verdade é longa demais para ser pedaço de uma curva.
    let real = |i: usize| {
        let e = &list[i];
        let side = |at: usize, other: usize| {
            (!open_end(at) && !list[other % n].curved).then(|| bend(at).abs())
        };
        let least = [side(i, i + n - 1), side(i + 1, i + 1)]
            .into_iter()
            .flatten()
            .fold(f64::MAX, f64::min);
        !e.curved
            && if least == f64::MAX {
                e.length() > 10. * slack
            } else {
                e.length() * least / 8. > 1.5 * slack.max(0.03)
            }
    };
    let real: Vec<bool> = (0..n).map(real).collect();
    let stop = |i: usize| {
        open_end(i)
            || real[(i + n - 1) % n]
            || real[i % n]
            || bend(i).abs() > CORNER
            || list[(i + n - 1) % n].look != list[i % n].look
    };
    let from = (0..n).find(|&i| stop(i));
    let start = from.unwrap_or(0);
    // Sem nenhuma quina, a volta inteira sai e chega pela mesma direção.
    let smooth = from.is_none().then(|| {
        let (a, b) = (list[n - 1].way(true), list[0].way(false));
        unit([a[0] + b[0], a[1] + b[1]])
    });
    let mut out = vec![Node::corner(list[start].b[0])];
    let mut at = start;
    let end = start + n;
    while at < end {
        let mut to = at + 1;
        while to < end && !stop(to) {
            to += 1;
        }
        let run: Vec<Edge> = (at..to).map(|i| list[i % n]).collect();
        let next = refit(&run, smooth, slack).unwrap_or_else(|| {
            let mut same = vec![Node::corner(run[0].b[0])];
            for e in &run {
                if e.curved {
                    same.last_mut().unwrap().outgoing = Some(e.b[1]);
                }
                let mut node = Node::corner(e.b[3]);
                node.incoming = e.curved.then_some(e.b[2]);
                same.push(node);
            }
            same
        });
        let look = run[0].look;
        let last = out.last_mut().unwrap();
        last.outgoing = next[0].outgoing;
        last.look = look;
        out.extend(next[1..].iter().map(|n| n.with_look(look)));
        at = to;
    }
    if c.closed {
        let last = out.pop().unwrap();
        out[0].incoming = last.incoming;
    }
    c.nodes = out;
    c
}
/// O mesmo desenho com o menor número de pontos que este programa acha.
pub(crate) fn simplify(c: &Contour, slack: f64) -> Contour {
    use geo::{LineString, Simplify};
    let clean = tidy(c);
    let mut best = fitted(&clean, slack);
    if clean
        .nodes
        .iter()
        .all(|n| n.incoming.is_none() && n.outgoing.is_none() && n.look == clean.nodes[0].look)
    {
        // Escadas e serrilhados: quinas demais para virar curva direto.
        let path = LineString::from(clean.flatten()).simplify(slack / 2.);
        let path: Path = path.0.into_iter().map(|p| [p.x, p.y]).collect();
        if path.len() > if c.closed { 3 } else { 1 } {
            let fewer = Contour::from_path(&path);
            for mut other in [fitted(&fewer, slack / 2.), fewer] {
                for n in &mut other.nodes {
                    n.look = clean.nodes[0].look;
                }
                if other.closed == c.closed && other.nodes.len() < best.nodes.len() {
                    best = other;
                }
            }
        }
    }
    if best.valid() && best.nodes.len() < c.nodes.len() {
        best
    } else {
        c.clone()
    }
}
/// Uma linha dentro de outra da mesma peça é um furo.
fn has_hole(s: &Shape) -> bool {
    let boxes: Vec<_> = (s.paths.iter())
        .filter_map(crate::model::path_bounds)
        .collect();
    boxes.iter().enumerate().any(|(i, a)| {
        boxes
            .iter()
            .enumerate()
            .any(|(j, b)| i != j && (0..2).all(|k| a.min[k] < b.min[k] && a.max[k] > b.max[k]))
    })
}
/// A peça só com estas linhas, solta de grupos.
fn only(s: &Shape, curves: Vec<Contour>) -> Shape {
    let mut out = s.clone();
    out.curves = curves;
    out.group = 0;
    out.subgroups.clear();
    out.inside = false;
    settle(&mut out);
    out
}
/// Depois de mexer nas curvas: refaz os caminhos e esquece o que a peça era.
/// A cor de dentro sai quando a linha abre e volta quando ela fecha.
fn settle(s: &mut Shape) {
    s.text = None;
    if s.raster.is_none() && !s.curves.is_empty() {
        let closed = s.curves.iter().all(|c| c.closed);
        if s.fill && !closed {
            s.fill = false;
            s.hollow = Some(s.color);
            s.color = s.appearance.edge.take().unwrap_or(s.color);
        } else if closed && let Some(inside) = s.hollow.take() {
            s.fill = true;
            s.appearance.edge = Some(s.color);
            s.color = inside;
        }
    }
    s.trim_looks(false);
    s.rebuild_paths();
}

impl App {
    pub(crate) fn has_lines(&self, i: usize) -> bool {
        (self.doc.shapes.get(i)).is_some_and(|s| s.raster.is_none() && !s.hidden && !s.locked)
    }
    /// Todas as linhas das peças escolhidas.
    pub(crate) fn all_lines(&self) -> Vec<LineId> {
        (self.sel.iter().filter(|&&i| self.has_lines(i)))
            .flat_map(|&i| (0..self.doc.shapes[i].paths.len()).map(move |j| (i, j)))
            .collect()
    }
    /// As linhas escolhidas uma a uma.
    pub(crate) fn picked_lines(&self) -> Vec<LineId> {
        (self.pen.lines.iter().copied())
            .filter(|&(i, j)| {
                self.sel.contains(&i) && self.has_lines(i) && j < self.doc.shapes[i].paths.len()
            })
            .collect()
    }
    /// As escolhidas ou, sem escolha, todas. São as que mostram os pontos.
    pub(crate) fn lines_in_use(&self) -> Vec<LineId> {
        let picked = self.picked_lines();
        if picked.is_empty() {
            self.all_lines()
        } else {
            picked
        }
    }
    pub(crate) fn contour(&self, (i, j): LineId) -> Cow<'_, Contour> {
        let s = &self.doc.shapes[i];
        match s.curves.get(j) {
            Some(c) => Cow::Borrowed(c),
            None => Cow::Owned(Contour::from_path(&s.paths[j])),
        }
    }
    pub(crate) fn line_points(&self, (i, j): LineId) -> usize {
        let s = &self.doc.shapes[i];
        match s.curves.get(j) {
            Some(c) => c.nodes.len(),
            None => s.paths[j].len() - usize::from(closed(&s.paths[j])),
        }
    }
    pub(crate) fn line_closed(&self, (i, j): LineId) -> bool {
        let s = &self.doc.shapes[i];
        s.curves
            .get(j)
            .map_or_else(|| closed(&s.paths[j]), |c| c.closed)
    }
    pub(crate) fn pick_line(&mut self, line: LineId, add: bool) {
        self.pen.selected = None;
        let had = self.pen.lines.contains(&line);
        if !add {
            self.pen.lines = vec![line];
        } else if had {
            self.pen.lines.retain(|l| *l != line);
        } else {
            self.pen.lines.push(line);
        }
    }
    /// A linha sob o ponteiro, entre as das peças escolhidas.
    pub(crate) fn line_at(&self, at: Pt, tol: f64) -> Option<LineId> {
        let near = |path: &Path| path.windows(2).any(|e| from_segment(at, e[0], e[1]) < tol);
        let inside = |&(i, j): &LineId| {
            let path = &self.doc.shapes[i].paths[j];
            crate::model::path_bounds(path).is_some_and(|b| b.pad(tol).contains(at)) && near(path)
        };
        // Uma linha já escolhida ganha de outra que passa no mesmo lugar.
        let picked = self.picked_lines().into_iter().rev().find(inside);
        picked.or_else(|| self.all_lines().into_iter().rev().find(inside))
    }
    /// Muda estas linhas em um passo só. Nada entra no histórico quando `f` não muda nada.
    pub(crate) fn edit_lines(&mut self, lines: &[LineId], mut f: impl FnMut(&mut Contour)) {
        let mut changed = std::collections::BTreeMap::<usize, Shape>::new();
        for &(i, j) in lines {
            let s = changed.entry(i).or_insert_with(|| {
                let mut s = self.doc.shapes[i].clone();
                s.make_editable();
                s
            });
            f(&mut s.curves[j]);
        }
        changed.retain(|&i, s| {
            settle(s);
            s.paths != self.doc.shapes[i].paths || s.curves != self.doc.shapes[i].curves
        });
        if changed.is_empty() {
            return;
        }
        self.checkpoint();
        for (i, s) in changed {
            self.doc.shapes[i] = s;
        }
        self.pen.selected = None;
    }
    /// Tira as linhas das peças. Uma peça que fica sem nenhuma sai do desenho.
    fn take_lines(&mut self, lines: &[LineId]) -> Vec<(usize, Contour)> {
        let mut lines = lines.to_vec();
        lines.sort_unstable();
        lines.dedup();
        let mut out = vec![];
        for &(i, j) in lines.iter().rev() {
            let s = &mut self.doc.shapes[i];
            s.make_editable();
            out.push((i, s.curves.remove(j)));
            s.paths.remove(j);
        }
        out.reverse();
        for &(i, _) in &lines {
            settle(&mut self.doc.shapes[i]);
        }
        self.pen.lines.clear();
        self.pen.selected = None;
        out
    }
    fn drop_empty(&mut self) {
        let gone: Vec<_> = (0..self.doc.shapes.len())
            .filter(|&i| self.doc.shapes[i].paths.is_empty())
            .collect();
        for &i in gone.iter().rev() {
            self.doc.shapes.remove(i);
        }
        self.sel.retain(|i| !gone.contains(i));
        for i in &mut self.sel {
            *i -= gone.iter().filter(|&&g| g < *i).count();
        }
    }
    pub(crate) fn delete_lines(&mut self) {
        let lines = self.picked_lines();
        if lines.is_empty() {
            return;
        }
        self.checkpoint();
        self.take_lines(&lines);
        self.drop_empty();
    }
    /// Cópias das linhas dentro das mesmas peças, já escolhidas.
    pub(crate) fn copy_lines(&mut self, by: Pt) {
        let lines = self.picked_lines();
        if lines.is_empty() {
            return;
        }
        self.checkpoint();
        self.pen.lines.clear();
        self.pen.selected = None;
        for (i, j) in lines {
            let s = &mut self.doc.shapes[i];
            s.make_editable();
            let mut c = s.curves[j].clone();
            c.shift(by);
            s.curves.push(c);
            settle(s);
            self.pen.lines.push((i, s.curves.len() - 1));
        }
    }
    /// As linhas escolhidas saem da peça e viram peças próprias.
    pub(crate) fn detach_lines(&mut self) {
        let lines = self.picked_lines();
        if lines.is_empty() {
            return;
        }
        self.checkpoint();
        let source: Vec<Shape> = self.doc.shapes.clone();
        let parts: Vec<Shape> = (self.take_lines(&lines).into_iter())
            .map(|(i, c)| only(&source[i], vec![c]))
            .collect();
        self.drop_empty();
        let from = self.doc.shapes.len();
        self.doc.shapes.extend(parts);
        self.sel = (from..self.doc.shapes.len()).collect();
        self.pen.lines = self.sel.iter().map(|&i| (i, 0)).collect();
    }
    /// Cada linha, ou cada trecho entre dois pontos, vira uma peça.
    pub(crate) fn split_lines(&mut self, segments: bool) -> Result<()> {
        let lines = self.all_lines();
        let count: usize = if segments {
            (lines.iter())
                .map(|&l| self.line_points(l) - usize::from(!self.line_closed(l)))
                .sum()
        } else {
            lines.len()
        };
        ensure!(count > 0, "Selecione uma peça");
        ensure!(
            count <= 5000,
            "São {count} trechos, e o limite é 5.000. Simplifique os pontos antes."
        );
        let mut old = self.sel.clone();
        old.retain(|&i| self.has_lines(i));
        old.sort_unstable();
        self.checkpoint();
        for &i in old.iter().rev() {
            let mut s = self.doc.shapes[i].clone();
            s.make_editable();
            if has_hole(&s) {
                // Sem isto a cor da de fora cobriria as linhas de dentro.
                s.fill = false;
            }
            let mut parts = vec![];
            for c in std::mem::take(&mut s.curves) {
                if !segments {
                    parts.push(only(&s, vec![c]));
                    continue;
                }
                let n = c.nodes.len();
                for k in 0..if c.closed { n } else { n - 1 } {
                    let mut part = Contour {
                        nodes: vec![c.nodes[k], c.nodes[(k + 1) % n]],
                        closed: false,
                    };
                    part.trim_ends();
                    parts.push(only(&s, vec![part]));
                }
            }
            self.doc.shapes.splice(i..=i, parts);
        }
        self.sel.clear();
        self.pen = Default::default();
        self.tool = Tool::Select;
        self.message = format!(
            "{} • cada uma é uma peça, para mover, pintar ou apagar sozinha",
            crate::ui::count(count, "linha separada", "linhas separadas")
        );
        Ok(())
    }
    /// As linhas abertas que Juntar linhas usa: as escolhidas ou todas as da seleção.
    pub(crate) fn open_lines(&self) -> Vec<LineId> {
        let mut lines = self.lines_in_use();
        lines.retain(|&l| !self.line_closed(l));
        lines
    }
    /// Emenda as linhas abertas cujas pontas se encostam, mesmo de peças diferentes. Se
    /// nenhuma encosta, liga todas pelas pontas mais próximas, com retas.
    pub(crate) fn join_lines(&mut self) -> Result<()> {
        let mut lines = self.open_lines();
        lines.sort_unstable();
        ensure!(lines.len() > 1, "Selecione duas linhas abertas ou mais");
        self.checkpoint();
        // Os estilos de todas as peças em uma lista só, enquanto as linhas trocam de peça.
        let mut pool = vec![];
        let mut known = std::collections::BTreeMap::new();
        for &(i, _) in &lines {
            let s = &self.doc.shapes[i];
            known.entry(i).or_insert_with(|| {
                let start = pool.len();
                pool.extend((0..=s.looks.len() as u16).map(|k| s.look(k)));
                (start, s.looks.len())
            });
        }
        ensure!(pool.len() < 60_000, "Estilos demais em uma linha só");
        let source: Vec<Contour> = lines
            .iter()
            .map(|&l| self.contour(l).into_owned())
            .collect();
        let mut rest = self.take_lines(&lines);
        for ((home, c), was) in rest.iter_mut().zip(source) {
            let (start, count) = known[home];
            *c = was;
            for n in &mut c.nodes {
                let own = usize::from(n.look);
                n.look = (start + if own <= count { own } else { 0 }) as u16;
            }
        }
        let ends = |c: &Contour| [c.nodes[0].point, c.nodes[c.nodes.len() - 1].point];
        // A emenda de uma linha com outra, se houver uma a até `most` de distância.
        let nearest = |own: &Contour, rest: &[(usize, Contour)], most: f64| {
            let mine = ends(own);
            (rest.iter().enumerate())
                .flat_map(|(k, (_, c))| {
                    let theirs = ends(c);
                    (0..4).map(move |m| (distance(mine[m / 2], theirs[m % 2]), k, m))
                })
                .filter(|t| t.0 <= most)
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let touching =
            (0..rest.len()).any(|k| nearest(&rest[k].1, &rest[k + 1..], TOUCH).is_some());
        let most = if touching { TOUCH } else { f64::INFINITY };
        let mut made = vec![];
        while !rest.is_empty() {
            let (home, mut chain) = rest.remove(0);
            while let Some((_, at, m)) = nearest(&chain, &rest, most) {
                // Uma linha que já deu a volta está pronta.
                let [a, b] = ends(&chain);
                if chain.nodes.len() > 2 && distance(a, b) < TOUCH {
                    break;
                }
                let mut next = rest.remove(at).1;
                if m / 2 == 0 {
                    chain.reverse();
                }
                if m % 2 == 1 {
                    next.reverse();
                }
                // Uma reta que liga duas pontas segue a linha de onde sai.
                let look = chain.nodes[chain.nodes.len() - 2].look;
                let last = chain.nodes.last_mut().unwrap();
                last.look = look;
                let mut more = next.nodes.into_iter();
                if distance(last.point, more.as_slice()[0].point) < TOUCH {
                    let first = more.next().unwrap();
                    last.outgoing = first.outgoing;
                    last.look = first.look;
                }
                chain.nodes.extend(more);
            }
            close(&mut chain, true);
            made.push((home, chain));
        }
        let count = made.len();
        for (home, mut c) in made {
            let s = &mut self.doc.shapes[home];
            for n in &mut c.nodes {
                n.look = s.look_id(&pool[usize::from(n.look)]);
            }
            s.curves.push(c);
            s.trim_looks(true);
            settle(s);
            self.pen.lines.push((home, s.curves.len() - 1));
        }
        // Os números mudam quando uma peça que ficou sem linha nenhuma sai.
        let gone: Vec<_> = (0..self.doc.shapes.len())
            .filter(|&i| self.doc.shapes[i].paths.is_empty())
            .collect();
        for l in &mut self.pen.lines {
            l.0 -= gone.iter().filter(|&&g| g < l.0).count();
        }
        self.drop_empty();
        self.message = format!(
            "{} em {}",
            crate::ui::count(lines.len(), "linha", "linhas"),
            crate::ui::count(count, "linha só", "linhas")
        );
        Ok(())
    }
    /// Fecha as linhas abertas ou abre as fechadas no primeiro ponto.
    pub(crate) fn close_lines(&mut self, on: bool) {
        let lines = self.picked_lines();
        self.edit_lines(&lines, |c| {
            if on {
                close(c, false);
            } else {
                c.break_at(0);
            }
        });
    }
    /// Tira os pontos que sobram. Devolve quantos havia e quantos ficaram.
    pub(crate) fn simplify_lines(&mut self, slack: f64) -> [usize; 2] {
        let lines = self.lines_in_use();
        let mut count = [0; 2];
        self.edit_lines(&lines, |c| {
            count[0] += c.nodes.len();
            *c = simplify(c, slack);
            count[1] += c.nodes.len();
        });
        count
    }
}
/// Liga o fim ao começo. Com `touching`, só quando as pontas já se encostam.
fn close(c: &mut Contour, touching: bool) {
    let (a, b) = (c.nodes[0], c.nodes[c.nodes.len() - 1]);
    let meet = distance(a.point, b.point) < TOUCH;
    if c.closed || !c.can_close() || touching && !meet {
        return;
    }
    let n = c.nodes.len();
    c.nodes[n - 1].look = c.nodes[n - 2].look;
    if meet && c.nodes.len() > 2 {
        c.nodes.pop();
        c.nodes[0].incoming = b.incoming;
    }
    c.closed = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O desvio aceito mais o da curva transformada em retas para medir.
    const SEEN: f64 = UNSEEN + 0.03;
    /// Maior distância entre os dois desenhos, medida dos dois lados.
    fn apart(a: &Contour, b: &Contour) -> f64 {
        let dense = |c: &Contour| -> Path {
            let mut p = c.flatten();
            if c.closed && !closed(&p) {
                p.push(p[0]);
            }
            p
        };
        let (a, b) = (dense(a), dense(b));
        let far = |a: &Path, b: &Path| {
            a.windows(2)
                .flat_map(|w| {
                    (0..5).map(|k| f64::from(k) / 5.).map(|t| -> Pt {
                        std::array::from_fn(|i| w[0][i] + (w[1][i] - w[0][i]) * t)
                    })
                })
                .map(|p| {
                    b.windows(2)
                        .map(|e| from_segment(p, e[0], e[1]))
                        .fold(f64::MAX, f64::min)
                })
                .fold(0., f64::max)
        };
        far(&a, &b).max(far(&b, &a))
    }
    fn ring(n: usize, r: f64) -> Path {
        (0..=n)
            .map(|k| {
                let a = (k % n) as f64 * std::f64::consts::TAU / n as f64;
                [50. + r * a.cos(), 50. + r * a.sin()]
            })
            .collect()
    }
    #[test]
    fn spare_points_go_and_the_drawing_stays() {
        // Quadrado com pontos no meio dos lados e um repetido.
        let c = Contour::from_path(&vec![
            [0., 0.],
            [5., 0.],
            [10., 0.],
            [10., 0.],
            [10., 10.],
            [3., 10.],
            [0., 10.],
            [0., 4.],
            [0., 0.],
        ]);
        let s = simplify(&c, UNSEEN);
        assert_eq!(s.nodes.len(), 4);
        assert!(s.closed && apart(&c, &s) < 1e-9);
        // O ponto a mais no começo da volta também sai.
        let c = Contour::from_path(&vec![
            [5., 0.],
            [10., 0.],
            [10., 9.],
            [0., 9.],
            [0., 0.],
            [5., 0.],
        ]);
        assert_eq!(simplify(&c, UNSEEN).nodes.len(), 4);
        // Um círculo feito de retas curtas vira curvas.
        for (n, r) in [(200, 20.), (90, 2.), (720, 80.)] {
            let c = Contour::from_path(&ring(n, r));
            let s = simplify(&c, UNSEEN);
            assert!(s.closed && s.nodes.len() <= 16, "{n}: {}", s.nodes.len());
            assert!(apart(&c, &s) < SEEN, "{n}: {}", apart(&c, &s));
        }
        // Já enxuto: fica como está.
        let rect = Contour::from_path(&Bounds::between([0.; 2], [9.; 2]).rect());
        assert_eq!(simplify(&rect, UNSEEN), rect);
        let hexagon = Contour::from_path(&ring(6, 20.));
        assert_eq!(simplify(&hexagon, UNSEEN), hexagon);
    }
    #[test]
    fn rounded_corners_and_open_lines_keep_their_ends() {
        let mut p: Path = vec![];
        for (k, c) in [[30., 30.], [5., 30.], [5., 5.], [30., 5.]]
            .iter()
            .enumerate()
        {
            for s in 0..=20 {
                let a = (k as f64 + f64::from(s) / 20.) * std::f64::consts::FRAC_PI_2;
                p.push([c[0] + 5. * a.cos(), c[1] + 5. * a.sin()]);
            }
        }
        p.push(p[0]);
        let c = Contour::from_path(&p);
        let s = simplify(&c, UNSEEN);
        assert!(s.nodes.len() <= 12, "{}", s.nodes.len());
        assert!(apart(&c, &s) < SEEN);
        let wave: Path = (0..=300)
            .map(|k| [f64::from(k) / 3., 20. + 6. * (f64::from(k) / 25.).sin()])
            .collect();
        let c = Contour::from_path(&wave);
        let s = simplify(&c, UNSEEN);
        assert!(!s.closed && s.nodes.len() < 30, "{}", s.nodes.len());
        assert_eq!(s.nodes[0].point, wave[0]);
        assert_eq!(s.nodes.last().unwrap().point, wave[300]);
        assert!(apart(&c, &s) < SEEN);
        // Mais desvio, menos pontos.
        let rough = simplify(&c, 0.5);
        assert!(rough.nodes.len() < s.nodes.len() && apart(&c, &rough) < 1.);
    }
    #[test]
    fn a_big_traced_line_is_ready_at_once() {
        let path: Path = (0..=40_000)
            .map(|k| {
                let a = f64::from(k % 40_000) * std::f64::consts::TAU / 40_000.;
                let r = 100. + 9. * (a * 37.).sin();
                [r * a.cos(), r * a.sin()]
            })
            .collect();
        let start = std::time::Instant::now();
        let s = simplify(&Contour::from_path(&path), UNSEEN);
        assert!(s.nodes.len() < 1500, "{}", s.nodes.len());
        assert!(start.elapsed().as_secs_f64() < 3., "{:?}", start.elapsed());
    }

    fn app() -> App {
        let mut a = App::default();
        let q = |x: f64, y: f64, s: f64| Bounds::between([x, y], [x + s, y + s]).rect();
        // Um quadro com furo e um quadrado solto, na mesma peça.
        let mut s = Shape::new(
            "Peça",
            vec![q(0., 0., 30.), q(5., 5., 10.), q(50., 0., 9.)],
            INK,
        );
        s.fill = true;
        s.group = 3;
        a.doc.shapes = vec![s];
        a.sel = vec![0];
        a.tool = Tool::Edit;
        a
    }
    #[test]
    fn every_line_becomes_a_piece() -> Result<()> {
        let mut a = app();
        let before = a.doc.clone();
        a.split_lines(false)?;
        assert_eq!(a.doc.shapes.len(), 3);
        assert!(
            a.doc
                .shapes
                .iter()
                .all(|s| s.group == 0 && s.paths.len() == 1 && !s.fill)
        );
        a.history(true);
        assert_eq!(a.doc, before);
        a.sel = vec![0];
        a.split_lines(true)?;
        assert_eq!(a.doc.shapes.len(), 12);
        assert!(a.doc.shapes.iter().all(|s| s.paths[0].len() == 2));
        Ok(())
    }
    #[test]
    fn one_line_moves_copies_and_leaves_alone() {
        let mut a = app();
        a.pick_line((0, 1), false);
        a.copy_lines([100., 0.]);
        assert_eq!(a.picked_lines(), [(0, 3)]);
        assert_eq!(a.doc.shapes[0].paths[3][0], [105., 5.]);
        a.delete_lines();
        assert_eq!(a.doc.shapes[0].paths.len(), 3);
        a.pick_line((0, 2), false);
        a.detach_lines();
        assert_eq!((a.doc.shapes.len(), a.doc.shapes[0].paths.len()), (2, 2));
        assert_eq!(a.sel, [1]);
        assert_eq!(a.doc.shapes[1].bbox().min, [50., 0.]);
        // Tirar todas as linhas tira a peça.
        a.sel = vec![0];
        a.pen.lines = vec![(0, 0), (0, 1)];
        a.delete_lines();
        assert_eq!((a.doc.shapes.len(), a.sel.len()), (1, 0));
    }
    #[test]
    fn open_lines_join_by_the_nearest_ends() -> Result<()> {
        let mut a = App::default();
        a.doc.shapes = [
            vec![[0., 0.], [10., 0.]],
            vec![[10., 10.], [10., 0.01]],
            vec![[0., 0.], [0., 10.], [10., 10.]],
        ]
        .map(|p| Shape::new("Linha", vec![p], INK))
        .into();
        a.sel = vec![0, 1, 2];
        a.pen.lines = vec![(0, 0), (1, 0), (2, 0)];
        a.join_lines()?;
        assert_eq!((a.doc.shapes.len(), a.sel.clone()), (1, vec![0]));
        assert!(a.line_closed((0, 0)));
        assert_eq!(a.line_points((0, 0)), 4);
        a.close_lines(false);
        assert!(!a.line_closed((0, 0)) && a.line_points((0, 0)) == 5);
        a.close_lines(true);
        assert!(a.line_closed((0, 0)) && a.line_points((0, 0)) == 4);
        assert!(a.join_lines().is_err());
        // Separar em trechos e juntar de novo devolve cada contorno, sem ligar um ao outro.
        let mut a = super::tests::app();
        a.split_lines(true)?;
        a.all();
        a.join_lines()?;
        assert_eq!(a.doc.shapes.len(), 3);
        assert!(
            a.all_lines()
                .iter()
                .all(|&l| a.line_closed(l) && a.line_points(l) == 4)
        );
        Ok(())
    }
    #[test]
    fn simplifying_keeps_the_text_of_the_history_short() {
        let mut a = App::default();
        a.doc.shapes = vec![Shape::new("Anel", vec![ring(300, 20.)], INK)];
        a.sel = vec![0];
        let steps = a.undo.len();
        let [was, now] = a.simplify_lines(UNSEEN);
        assert!(was == 300 && now < 20, "{was} {now}");
        assert_eq!(a.undo.len(), steps + 1);
        // De novo: não há o que tirar, e nada entra no histórico.
        a.simplify_lines(UNSEEN);
        assert_eq!(a.undo.len(), steps + 1);
    }
}
