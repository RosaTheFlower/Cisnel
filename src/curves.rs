// SPDX-License-Identifier: GPL-3.0-or-later
//! Editable geometry in millimetres. Handles are absolute points, so every
//! affine operation uses the same map for anchors and their control points.
use crate::model::{Path, Pt, closed, distance};
use kurbo::{
    BezPath, CubicBez, Line, ParamCurve, ParamCurveExtrema, ParamCurveNearest, PathEl, PathSeg,
    Point,
};
use serde::{Deserialize, Serialize};

const TOLERANCE_MM: f64 = 0.025;

#[derive(Default)]
pub struct Pen {
    pub draft: Contour,
    pub selected: Option<(usize, usize, usize)>,
    pub press: Option<Pt>,
    /// Pontos já marcados de um arco e a abertura que a mão deu.
    pub stakes: Vec<Pt>,
    pub sweep: f64,
    /// Linhas escolhidas: a peça e o contorno dela.
    pub lines: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle {
    Anchor,
    Incoming,
    Outgoing,
    Symmetric,
}

#[derive(Clone, Copy)]
pub enum NodeEdit {
    Move(Pt),
    Delete,
    Smooth,
    Corner,
    Line,
    Curve,
    Break,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub point: Pt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incoming: Option<Pt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outgoing: Option<Pt>,
    /// Estilo do trecho que sai daqui, na lista da peça. Zero é o da própria peça.
    #[serde(default, skip_serializing_if = "own")]
    pub look: u16,
}
fn own(look: &u16) -> bool {
    *look == 0
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Contour {
    pub nodes: Vec<Node>,
    pub closed: bool,
}

fn xy(p: Pt) -> Point {
    Point::new(p[0], p[1])
}
fn pt(p: Point) -> Pt {
    [p.x, p.y]
}
fn interpolate(a: Pt, b: Pt, t: f64) -> Pt {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

impl Node {
    pub fn corner(point: Pt) -> Self {
        Self {
            point,
            incoming: None,
            outgoing: None,
            look: 0,
        }
    }
    pub fn with_look(mut self, look: u16) -> Self {
        self.look = look;
        self
    }
    pub fn transform(&mut self, map: impl Fn(Pt) -> Pt) {
        self.point = map(self.point);
        self.incoming = self.incoming.map(&map);
        self.outgoing = self.outgoing.map(map);
    }
    pub fn drag(&mut self, handle: Handle, target: Pt, linked: bool) {
        let point = self.point;
        match handle {
            Handle::Anchor => {
                self.transform(|p| std::array::from_fn(|i| p[i] + (target[i] - point[i])));
                self.point = target;
            }
            Handle::Symmetric => {
                self.outgoing = Some(target);
                self.incoming = Some(interpolate(point, target, -1.));
            }
            Handle::Incoming | Handle::Outgoing => {
                let (active, opposite) = if handle == Handle::Incoming {
                    (&mut self.incoming, &mut self.outgoing)
                } else {
                    (&mut self.outgoing, &mut self.incoming)
                };
                *active = Some(target);
                let length = distance(point, target);
                if linked
                    && length > 1e-8
                    && let Some(old) = opposite
                {
                    *old = interpolate(point, target, -distance(point, *old) / length);
                }
            }
        }
    }
}

impl Contour {
    pub fn from_path(path: &Path) -> Self {
        let closed = closed(path);
        let unique = path.len() - usize::from(closed);
        Self {
            nodes: path[..unique].iter().copied().map(Node::corner).collect(),
            closed,
        }
    }
    pub fn valid(&self) -> bool {
        self.nodes.len() >= 2
            && self.nodes.iter().all(|node| {
                std::iter::once(node.point)
                    .chain(node.incoming)
                    .chain(node.outgoing)
                    .flatten()
                    .all(|v| v.abs() < 1e6)
            })
    }
    pub fn can_close(&self) -> bool {
        self.nodes.len() >= 3
            || (self.nodes.len() == 2
                && self
                    .nodes
                    .iter()
                    .any(|n| n.incoming.is_some() || n.outgoing.is_some()))
    }
    pub fn shift(&mut self, by: Pt) {
        for n in &mut self.nodes {
            n.transform(|p| [p[0] + by[0], p[1] + by[1]]);
        }
    }
    pub fn trim_ends(&mut self) {
        if !self.closed && !self.nodes.is_empty() {
            self.nodes[0].incoming = None;
            self.nodes.last_mut().unwrap().outgoing = None;
        }
    }
    pub fn reverse(&mut self) {
        self.nodes.reverse();
        for node in &mut self.nodes {
            std::mem::swap(&mut node.incoming, &mut node.outgoing);
        }
        // O estilo é do trecho, e agora cada trecho sai do outro ponto dele.
        let n = self.nodes.len();
        if n > 1 {
            let looks: Vec<u16> = self.nodes.iter().map(|n| n.look).collect();
            for (i, node) in self.nodes.iter_mut().enumerate() {
                node.look = looks[(i + 1) % n];
            }
        }
    }
    fn segment_count(&self) -> usize {
        if self.closed {
            self.nodes.len()
        } else {
            self.nodes.len().saturating_sub(1)
        }
    }
    fn segment(&self, i: usize) -> PathSeg {
        let a = self.nodes[i];
        let b = self.nodes[(i + 1) % self.nodes.len()];
        match (a.outgoing, b.incoming) {
            (None, None) => PathSeg::Line(Line::new(xy(a.point), xy(b.point))),
            (start, end) => PathSeg::Cubic(CubicBez::new(
                xy(a.point),
                xy(start.unwrap_or(a.point)),
                xy(end.unwrap_or(b.point)),
                xy(b.point),
            )),
        }
    }
    pub(crate) fn segments(&self) -> impl Iterator<Item = PathSeg> + '_ {
        (0..self.segment_count()).map(|i| self.segment(i))
    }
    /// Os mesmos pontos que `flatten` põe em um trecho.
    pub(crate) fn flat(seg: PathSeg) -> Path {
        let [a, b] = [seg.eval(0.), seg.eval(1.)].map(pt);
        let mut nodes = [Node::corner(a), Node::corner(b)];
        if let PathSeg::Cubic(c) = seg {
            nodes[0].outgoing = Some(pt(c.p1));
            nodes[1].incoming = Some(pt(c.p2));
        }
        Self {
            nodes: nodes.into(),
            closed: false,
        }
        .flatten()
    }
    fn bezier(&self, split_extrema: bool) -> BezPath {
        let mut path = BezPath::new();
        let Some(first) = self.nodes.first() else {
            return path;
        };
        path.move_to(xy(first.point));
        for i in 0..self.segment_count() {
            match self.segment(i) {
                PathSeg::Line(line) if i + 1 < self.nodes.len() => path.line_to(line.p1),
                PathSeg::Cubic(c) if split_extrema => {
                    // Include exact horizontal and vertical extrema in the bounds.
                    for range in c.extrema_ranges().into_iter().filter(|r| r.end > r.start) {
                        let part = c.subsegment(range);
                        path.curve_to(part.p1, part.p2, part.p3);
                    }
                }
                PathSeg::Cubic(c) => path.curve_to(c.p1, c.p2, c.p3),
                _ => {}
            }
        }
        if self.closed {
            path.close_path()
        }
        path
    }
    pub fn svg(&self) -> String {
        self.bezier(false).to_svg()
    }
    pub fn flatten(&self) -> Path {
        let mut path = Path::with_capacity(self.nodes.len() + 1);
        kurbo::flatten(self.bezier(true), TOLERANCE_MM, |el| {
            if let PathEl::MoveTo(p) | PathEl::LineTo(p) = el {
                path.push(pt(p))
            }
        });
        if self.closed && path.first() != path.last() {
            path.push(path[0]);
        }
        path
    }
    pub fn nearest_segment(&self, pos: Pt, tolerance: f64) -> Option<(usize, f64, f64)> {
        (0..self.segment_count())
            .filter_map(|i| {
                let near = self.segment(i).nearest(xy(pos), 0.001);
                (near.distance_sq < tolerance * tolerance && (1e-5..0.99999).contains(&near.t))
                    .then_some((i, near.t, near.distance_sq))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
    }
    pub fn insert(&mut self, i: usize, t: f64) {
        let end = (i + 1) % self.nodes.len();
        let seg = self.segment(i);
        let mut node = Node::corner(pt(seg.eval(t))).with_look(self.nodes[i].look);
        if let PathSeg::Cubic(c) = seg {
            let a = c.subsegment(0.0..t);
            let b = c.subsegment(t..1.0);
            self.nodes[i].outgoing = Some(pt(a.p1));
            node.incoming = Some(pt(a.p2));
            node.outgoing = Some(pt(b.p1));
            self.nodes[end].incoming = Some(pt(b.p2));
        }
        self.nodes.insert(i + 1, node);
    }
    pub fn smooth(&mut self, i: usize) {
        let n = self.nodes.len();
        let a = self.nodes[(i + n - 1) % n].point;
        let b = self.nodes[(i + 1) % n].point;
        let node = &mut self.nodes[i];
        let origin = node.point;
        let start = if i == 0 && !self.closed { origin } else { a };
        let end = if i + 1 == n && !self.closed {
            origin
        } else {
            b
        };
        let span = distance(start, end);
        if span < 1e-9 {
            return;
        }
        let tangent = |p: Pt, direction: f64| {
            let length = distance(origin, p) / 3.;
            (length > 0.).then(|| {
                std::array::from_fn(|j| origin[j] + direction * (end[j] - start[j]) * length / span)
            })
        };
        node.incoming = tangent(start, -1.);
        node.outgoing = tangent(end, 1.);
    }
    pub fn edit(&mut self, i: usize, edit: NodeEdit) -> bool {
        let n = self.nodes.len();
        if i >= n {
            return false;
        }
        let next = (i + 1) % n;
        match edit {
            NodeEdit::Move(target) => self.nodes[i].drag(Handle::Anchor, target, false),
            NodeEdit::Delete if n > if self.closed { 3 } else { 2 } => {
                self.nodes.remove(i);
                self.trim_ends();
            }
            NodeEdit::Corner => {
                self.nodes[i] = Node::corner(self.nodes[i].point).with_look(self.nodes[i].look)
            }
            NodeEdit::Smooth => self.smooth(i),
            NodeEdit::Line if i < self.segment_count() => {
                self.nodes[i].outgoing = None;
                self.nodes[next].incoming = None;
            }
            NodeEdit::Curve if i < self.segment_count() => {
                let (a, b) = (self.nodes[i].point, self.nodes[next].point);
                self.nodes[i]
                    .outgoing
                    .get_or_insert(interpolate(a, b, 1. / 3.));
                self.nodes[next]
                    .incoming
                    .get_or_insert(interpolate(b, a, 1. / 3.));
            }
            _ => return false,
        }
        true
    }
    // Break the path at a shared anchor without changing either adjacent segment.
    pub fn break_at(&mut self, i: usize) -> Option<Self> {
        if i >= self.nodes.len() {
            return None;
        }
        if self.closed {
            self.nodes.rotate_left(i);
            self.nodes.push(self.nodes[0]);
            self.closed = false;
            self.trim_ends();
            // An open seam has coincident endpoints until one is dragged.
            return None;
        }
        if i == 0 || i + 1 == self.nodes.len() {
            return None;
        }
        let mut right = Self {
            nodes: self.nodes.split_off(i),
            closed: false,
        };
        self.nodes.push(right.nodes[0]);
        self.trim_ends();
        right.trim_ends();
        Some(right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_preserves_cubic_and_extrema() {
        let mut c = Contour::from_path(&vec![[0., 0.], [12., 0.]]);
        c.nodes[0].outgoing = Some([0., 8.]);
        c.nodes[1].incoming = Some([12., 8.]);
        let original = c.segment(0);
        assert!(c.flatten().contains(&[6., 6.]));
        c.insert(0, 0.5);
        for i in 0..=20 {
            let t = i as f64 / 20.;
            let part = usize::from(t >= 0.5);
            assert!(
                distance(
                    pt(original.eval(t)),
                    pt(c.segment(part).eval(2. * t - part as f64))
                ) < 1e-9
            );
        }
    }
    #[test]
    fn closed_curve_reverses_without_losing_handles() {
        let mut c = Contour::from_path(&vec![[0., 0.], [6., 0.], [3., 6.], [0., 0.]]);
        c.smooth(1);
        let original = c.clone();
        c.reverse();
        let path = c.flatten();
        assert_eq!(path.first(), path.last());
        c.reverse();
        assert_eq!(c, original);
    }
}

impl Contour {
    // Split at exact edge intersections. Keep the cubic handles in page units.
    fn clip_side(&self, axis: usize, edge: f64, sign: f64) -> Vec<Self> {
        let mut a = [-2e6; 2];
        let mut b = [2e6; 2];
        a[axis] = edge;
        b[axis] = edge;
        let line = Line::new(xy(a), xy(b));
        let mut pieces: Vec<Self> = Vec::new();
        let mut join = false;
        for i in 0..self.segment_count() {
            let seg = self.segment(i);
            let mut ts = vec![0., 1.];
            ts.extend(
                seg.intersect_line(line)
                    .iter()
                    .map(|hit| hit.segment_t.clamp(0., 1.)),
            );
            ts.sort_by(f64::total_cmp);
            ts.dedup_by(|a, b| (*a - *b).abs() < 1e-11);
            for t in ts.windows(2) {
                if (pt(seg.eval((t[0] + t[1]) * 0.5))[axis] - edge) * sign < -1e-9 {
                    join = false;
                    continue;
                }
                let part = seg.subsegment(t[0]..t[1]);
                if !join {
                    pieces.push(Self {
                        nodes: vec![Node::corner(pt(part.start()))],
                        closed: false,
                    });
                }
                let nodes = &mut pieces.last_mut().unwrap().nodes;
                let mut end = Node::corner(pt(part.end()));
                if let PathSeg::Cubic(c) = part {
                    nodes.last_mut().unwrap().outgoing = Some(pt(c.p1));
                    end.incoming = Some(pt(c.p2));
                }
                nodes.last_mut().unwrap().look = self.nodes[i].look;
                nodes.push(end);
                join = true;
            }
        }
        if self.closed
            && !pieces.is_empty()
            && distance(
                pieces[0].nodes[0].point,
                pieces.last().unwrap().nodes.last().unwrap().point,
            ) < 1e-7
        {
            if pieces.len() == 1 {
                let p = &mut pieces[0];
                p.nodes[0].incoming = p.nodes.pop().unwrap().incoming;
                p.closed = true;
            } else {
                let mut tail = pieces.pop().unwrap();
                let head = &mut pieces[0];
                head.nodes[0].incoming = tail.nodes.pop().unwrap().incoming;
                tail.nodes.append(&mut head.nodes);
                *head = tail;
            }
        }
        pieces
    }

    pub fn clipped_to(&self, frame: crate::model::Bounds, fill: bool) -> Option<Vec<Self>> {
        let mut parts = vec![self.clone()];
        for axis in 0..2 {
            for (edge, sign) in [(frame.min[axis], 1.), (frame.max[axis], -1.)] {
                parts = parts
                    .into_iter()
                    .flat_map(|c| c.clip_side(axis, edge, sign))
                    .collect();
                if fill {
                    // Multiple islands need polygon topology to connect their endpoints.
                    if parts.len() > 1 {
                        return None;
                    }
                    if let Some(p) = parts.first_mut() {
                        if !p.can_close() {
                            return None;
                        }
                        p.closed = true;
                    }
                }
            }
        }
        Some(parts)
    }
}

#[test]
fn clipped_bezier_matches_source() {
    let mut c = Contour::from_path(&vec![[0., 0.], [12., 0.]]);
    c.nodes[0].outgoing = Some([4., 8.]);
    c.nodes[1].incoming = Some([8., 8.]);
    let frame = crate::model::Bounds {
        min: [3., 0.],
        max: [9., 10.],
    };
    let parts = c.clipped_to(frame, false).unwrap();
    assert_eq!(parts.len(), 1);
    for i in 0..=20 {
        let t = i as f64 / 20.;
        assert!(
            distance(
                pt(parts[0].segment(0).eval(t)),
                pt(c.segment(0).eval(0.25 + 0.5 * t))
            ) < 1e-7
        );
    }
    c.closed = true;
    let filled = c.clipped_to(frame, true).unwrap();
    assert!(filled[0].closed);
    assert!(filled[0].nodes.iter().any(|n| n.outgoing.is_some()));
    let split = c
        .clipped_to(
            crate::model::Bounds {
                min: [0., 0.],
                max: [12., 3.],
            },
            false,
        )
        .unwrap();
    assert_eq!(split.len(), 1);
    assert!(!split[0].closed);
}
