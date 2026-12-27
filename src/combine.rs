// SPDX-License-Identifier: GPL-3.0-or-later
//! Unir, subtrair e as outras contas entre peças. A conta é feita em polígonos, e depois
//! cada trecho volta a ser a curva de onde ele saiu, com os mesmos nós.
use crate::curves::{Contour, Node};
use crate::model::{Path, Pt, Shape, closed, distance, rings};
use geo::orient::{Direction, Orient};
use geo::{Area, BooleanOps, BoundingRect, Contains, LineString, MultiPolygon, Polygon};
use kurbo::{ParamCurve, ParamCurveNearest, PathSeg};
use std::collections::HashMap;

/// Sobras menores que isto são ruído da conta, em mm².
const DUST: f64 = 1e-4;

/// Separa os contornos simples que não encostam em nenhum outro. Eles já são o resultado de
/// qualquer soma, e o resto volta para a conta de áreas.
pub(crate) fn apart<'a>(
    paths: impl Iterator<Item = &'a Path>,
) -> (Vec<Polygon<f64>>, Vec<Polygon<f64>>) {
    let list: Vec<(&Path, crate::model::Bounds)> = paths
        .filter_map(|p| Some((p, crate::model::path_bounds(p)?)))
        .collect();
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|&a, &b| list[a].1.min[0].total_cmp(&list[b].1.min[0]));
    let mut free = vec![true; list.len()];
    let mut open: Vec<usize> = vec![];
    for i in order {
        let b = list[i].1;
        open.retain(|&j| list[j].1.max[0] >= b.min[0]);
        for &j in &open {
            let o = list[j].1;
            if o.max[1] >= b.min[1] && o.min[1] <= b.max[1] {
                (free[i], free[j]) = (false, false);
            }
        }
        open.push(i);
    }
    let (mut alone, mut mixed) = (vec![], vec![]);
    for ((path, _), free) in list.into_iter().zip(free) {
        let poly = Polygon::new(LineString::from(path.clone()), vec![]);
        if free && convex(path) {
            if poly.unsigned_area() > 1e-12 {
                alone.push(poly.orient(Direction::Default));
            }
        } else {
            mixed.push(poly);
        }
    }
    (alone, mixed)
}
/// Contorno que dá uma volta só, sempre para o mesmo lado: não pode cruzar a si mesmo.
fn convex(path: &Path) -> bool {
    let n = path.len() - 1;
    let (mut total, mut side) = (0., 0.);
    for i in 0..n {
        let [a, b, c] = [path[i], path[i + 1], path[(i + 2) % n]];
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let turn = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
        if turn * side < 0. {
            return false;
        }
        if turn != 0. {
            side = turn;
        }
        total += turn;
    }
    (f64::abs(total) - std::f64::consts::TAU).abs() < 1e-6
}

/// Área que a peça cobre de verdade. Duas letras que se encostam somam, e o miolo de um "o"
/// continua vazado. Linhas abertas não têm área.
pub(crate) fn solid(s: &Shape) -> MultiPolygon<f64> {
    let paths = s.art_paths();
    let (alone, mixed) = apart(paths.iter().filter(|p| closed(p)));
    if mixed.is_empty() {
        return MultiPolygon(alone);
    }
    let mut all: Vec<(Polygon<f64>, f64, geo::Rect<f64>)> = mixed
        .into_iter()
        .filter_map(|poly| {
            let (area, room) = (poly.signed_area(), poly.bounding_rect()?);
            (area.abs() > 1e-9).then_some((poly, area, room))
        })
        .collect();
    if all.len() < 2 {
        return s.polygons();
    }
    all.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    // Nas fontes o miolo gira ao contrário da letra. Fora delas vale quem está dentro de quem.
    let lettering = s.text.is_some();
    let around = all[0].1.signum();
    let mut depth = vec![0usize; all.len()];
    let mut parent: Vec<Option<usize>> = vec![None; all.len()];
    for i in 1..all.len() {
        for j in 0..i {
            let inside = all[j].2.contains(&all[i].2) && all[j].0.contains(all[i].0.exterior());
            if inside {
                depth[i] += 1;
                parent[i] = Some(j);
            }
        }
    }
    let hole: Vec<bool> = (0..all.len())
        .map(|i| {
            if lettering {
                depth[i] > 0 && all[i].1.signum() != around
            } else {
                depth[i] % 2 == 1
            }
        })
        .collect();
    let mut parts: Vec<Vec<LineString<f64>>> = vec![vec![]; all.len()];
    for i in (0..all.len()).filter(|&i| hole[i]) {
        // O dono do furo é a menor área cheia em volta dele.
        let mut at = parent[i];
        while let Some(j) = at.filter(|&j| hole[j]) {
            at = parent[j];
        }
        if let Some(j) = at {
            parts[j].push(all[i].0.exterior().clone());
        }
    }
    let mut out: Vec<MultiPolygon<f64>> = vec![];
    for (i, holes) in parts.into_iter().enumerate() {
        if !hole[i] {
            out.push(MultiPolygon(vec![Polygon::new(
                all[i].0.exterior().clone(),
                holes,
            )]));
        }
    }
    let mut made = unite(out);
    made.0.extend(alone);
    made
}
/// Soma de muitas áreas, de duas em duas, para as contas ficarem pequenas.
pub(crate) fn unite(mut list: Vec<MultiPolygon<f64>>) -> MultiPolygon<f64> {
    while list.len() > 1 {
        list = list
            .chunks(2)
            .map(|pair| match pair {
                [a, b] => a.union(b),
                rest => rest[0].clone(),
            })
            .collect();
    }
    list.pop().unwrap_or(MultiPolygon(vec![]))
}
/// Tira as lascas que sobram quando duas bordas quase coincidem.
pub(crate) fn clean(area: MultiPolygon<f64>) -> MultiPolygon<f64> {
    let big = |l: &LineString<f64>| Polygon::new(l.clone(), vec![]).unsigned_area() > DUST;
    let keep = area.0.into_iter().filter(|p| p.unsigned_area() > DUST);
    MultiPolygon(
        keep.map(|p| {
            let (out, holes) = p.into_inner();
            Polygon::new(out, holes.into_iter().filter(big).collect())
        })
        .collect(),
    )
}

/// Um pedacinho reto de uma curva, com o trecho da curva que ele cobre.
struct Edge {
    a: Pt,
    b: Pt,
    curve: usize,
    from: f64,
    to: f64,
}
/// Onde, na curva, está o ponto `p`, que fica depois de `from`. Os pontos saem da própria
/// curva em ordem, então poucas aproximações bastam.
fn along(seg: PathSeg, p: Pt, from: f64) -> f64 {
    use kurbo::ParamCurveDeriv;
    let PathSeg::Cubic(c) = seg else { return from };
    let (p, slope) = (kurbo::Point::new(p[0], p[1]), c.deriv());
    let start = c.eval(from);
    let speed = slope.eval(from).to_vec2().hypot().max(1e-9);
    let mut t = (from + (p - start).hypot() / speed).min(1.);
    for _ in 0..12 {
        let off = c.eval(t) - p;
        if off.hypot2() < 1e-14 {
            break;
        }
        let v = slope.eval(t).to_vec2();
        t = (t - off.dot(v) / v.hypot2().max(1e-12)).clamp(from, 1.);
    }
    if (c.eval(t) - p).hypot2() < 1e-10 {
        t
    } else {
        seg.nearest(p, 1e-6).t.max(from)
    }
}
/// As curvas das peças que entraram na conta, para devolver ao resultado.
#[derive(Default)]
pub(crate) struct Source {
    curves: Vec<PathSeg>,
    edges: Vec<Edge>,
    cells: HashMap<[i32; 2], Vec<u32>>,
    cell: f64,
    /// Sem nenhuma curva de verdade o polígono já é o resultado.
    bent: bool,
}
impl Source {
    pub(crate) fn of<'a>(shapes: impl IntoIterator<Item = &'a Shape>) -> Self {
        let mut s = Self::default();
        for shape in shapes {
            if shape.raster.is_some() {
                continue;
            }
            for c in &shape.curves {
                for seg in c.segments() {
                    s.add(seg);
                }
            }
            if shape.curves.is_empty() {
                for e in shape.paths.iter().flat_map(|p| p.windows(2)) {
                    let [a, b] = [e[0], e[1]].map(|p| kurbo::Point::new(p[0], p[1]));
                    s.add(PathSeg::Line(kurbo::Line::new(a, b)));
                }
            }
        }
        if s.bent {
            s.index();
        }
        s
    }
    fn add(&mut self, seg: PathSeg) {
        let curve = self.curves.len();
        self.curves.push(seg);
        let pt = |p: kurbo::Point| [p.x, p.y];
        if let PathSeg::Line(l) = seg {
            self.edges.push(Edge {
                a: pt(l.p0),
                b: pt(l.p1),
                curve,
                from: 0.,
                to: 1.,
            });
            return;
        }
        self.bent = true;
        let points = Contour::flat(seg);
        let last = points.len() - 1;
        let mut from = 0.;
        for (i, w) in points.windows(2).enumerate() {
            let to = if i + 1 == last {
                1.
            } else {
                along(seg, w[1], from)
            };
            self.edges.push(Edge {
                a: w[0],
                b: w[1],
                curve,
                from,
                to,
            });
            from = to;
        }
    }
    fn index(&mut self) {
        let long: f64 = self.edges.iter().map(|e| distance(e.a, e.b)).sum();
        self.cell = (long / self.edges.len().max(1) as f64).clamp(0.2, 50.);
        for (i, e) in self.edges.iter().enumerate() {
            // A aresta marca cada casa por onde passa.
            let steps = (distance(e.a, e.b) / self.cell * 2.).ceil().max(1.) as usize;
            let mut last = None;
            for k in 0..=steps {
                let t = k as f64 / steps as f64;
                let p = std::array::from_fn(|j| e.a[j] + (e.b[j] - e.a[j]) * t);
                let c = cell(p, self.cell);
                if last != Some(c) {
                    self.cells.entry(c).or_default().push(i as u32);
                    last = Some(c);
                }
            }
        }
    }
    /// Curva e trecho em que a reta de `p` a `q` está apoiada.
    fn find(&self, p: Pt, q: Pt) -> Option<(usize, f64, f64)> {
        let mid = [(p[0] + q[0]) / 2., (p[1] + q[1]) / 2.];
        let [x, y] = cell(mid, self.cell);
        let mut best: Option<(f64, usize, f64, f64)> = None;
        for c in (-1..=1).flat_map(|i| (-1..=1).map(move |j| [x + i, y + j])) {
            for &i in self.cells.get(&c).into_iter().flatten() {
                let e = &self.edges[i as usize];
                let d = [e.b[0] - e.a[0], e.b[1] - e.a[1]];
                let l = d[0].hypot(d[1]);
                if l < 1e-9 {
                    continue;
                }
                let at = |p: Pt| {
                    let v = [p[0] - e.a[0], p[1] - e.a[1]];
                    let along = (v[0] * d[0] + v[1] * d[1]) / (l * l);
                    (along, (v[0] * d[1] - v[1] * d[0]).abs() / l)
                };
                let ((t0, off0), (t1, off1)) = (at(p), at(q));
                let slack = 2e-4 / l;
                let fits = |t: f64| (-slack..=1. + slack).contains(&t);
                let off = off0.max(off1);
                if off < 2e-4 && fits(t0) && fits(t1) && best.is_none_or(|b| off < b.0) {
                    let on = |t: f64| e.from + (e.to - e.from) * t.clamp(0., 1.);
                    best = Some((off, e.curve, on(t0), on(t1)));
                }
            }
        }
        best.map(|b| (b.1, b.2, b.3))
    }
    /// O anel do resultado, com as curvas de volta.
    fn trace(&self, ring: &Path) -> Contour {
        struct Run {
            curve: Option<usize>,
            from: f64,
            to: f64,
            start: Pt,
            end: Pt,
        }
        let mut runs: Vec<Run> = vec![];
        let joins = |a: &Run, b: &Run| {
            a.curve.is_some()
                && a.curve == b.curve
                && (a.to - b.from).abs() < 1e-3
                && ((a.to - a.from) * (b.to - b.from) >= 0.)
        };
        for w in ring.windows(2) {
            let found = self.find(w[0], w[1]);
            let run = Run {
                curve: found.map(|f| f.0),
                from: found.map_or(0., |f| f.1),
                to: found.map_or(1., |f| f.2),
                start: w[0],
                end: w[1],
            };
            match runs.last_mut() {
                Some(last) if joins(last, &run) => {
                    last.to = run.to;
                    last.end = run.end;
                }
                _ => runs.push(run),
            }
        }
        // O começo do anel pode cair no meio de uma curva.
        if runs.len() > 2 && joins(&runs[runs.len() - 1], &runs[0]) {
            let first = runs.remove(0);
            let last = runs.last_mut().unwrap();
            last.to = first.to;
            last.end = first.end;
        }
        let mut nodes: Vec<Node> = runs.iter().map(|r| Node::corner(r.start)).collect();
        let n = nodes.len();
        for (i, r) in runs.iter().enumerate() {
            let Some(PathSeg::Cubic(c)) = r.curve.map(|k| self.curves[k]) else {
                continue;
            };
            let part = c.subsegment(r.from.min(r.to)..r.from.max(r.to));
            let mut hands = [part.p1, part.p2].map(|p| [p.x, p.y]);
            let mut ends = [part.p0, part.p3].map(|p| [p.x, p.y]);
            if r.from > r.to {
                hands.swap(0, 1);
                ends.swap(0, 1);
            }
            // O cruzamento cai na corda, a menos de um centésimo da curva.
            let shift = |h: Pt, was: Pt, now: Pt| std::array::from_fn(|k| h[k] + now[k] - was[k]);
            nodes[i].outgoing = Some(shift(hands[0], ends[0], r.start));
            nodes[(i + 1) % n].incoming = Some(shift(hands[1], ends[1], r.end));
        }
        Contour {
            nodes,
            closed: true,
        }
    }
    /// Põe a área em `s`, com curvas quando as peças de origem tinham.
    pub(crate) fn put(&self, s: &mut Shape, area: &MultiPolygon<f64>) {
        s.text = None;
        s.figure = None;
        s.curves.clear();
        s.angle = 0.;
        s.paths = rings(area);
        if !self.bent {
            return;
        }
        let made: Vec<Contour> = s.paths.iter().map(|p| self.trace(p)).collect();
        if made.iter().all(|c| c.can_close() && c.valid()) {
            s.curves = made;
            s.rebuild_paths();
        }
    }
}
fn cell(p: Pt, size: f64) -> [i32; 2] {
    p.map(|v| (v / size).floor() as i32)
}
