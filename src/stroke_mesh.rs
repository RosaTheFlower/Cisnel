// SPDX-License-Identifier: GPL-3.0-or-later
//! O traço e o preenchimento na tela, com as quinas e as pontas escolhidas.
//! A área é calculada em milímetros e guardada, então o zoom não a refaz.
use crate::model::{Path, Pt, Shape, closed};
use eframe::egui::{self, Color32, Mesh, Pos2, Vec2, vec2};
use geo::{BooleanOps, LineString, MultiPolygon, Polygon, TriangulateEarcut};
use kurbo::{BezPath, Cap, Join, PathEl, Stroke};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Área do traço em triângulos e os contornos dela, para suavizar a borda.
pub(crate) struct Area {
    points: Vec<Pt>,
    triangles: Vec<u32>,
    rings: Vec<Path>,
}

/// O mesmo limite de quina viva que o SVG usa quando nada é dito.
const MITER: f64 = 4.;

/// Se o traço tem quina ou ponta que a linha simples não desenha direito.
pub(crate) fn shaped(s: &Shape) -> bool {
    if s.appearance.dashed {
        return true;
    }
    s.paths.iter().any(|path| {
        let around = closed(path).then(|| [path[path.len() - 2], path[0], path[1]]);
        let turn = |[a, b, c]: [Pt; 3]| {
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let size = u[0].hypot(u[1]) * v[0].hypot(v[1]);
            size > 0. && u[0] * v[0] + u[1] * v[1] < size * 0.9
        };
        around.is_none() || path.array_windows().copied().chain(around).any(turn)
    })
}

fn build(paths: &[Path], stroke: &Stroke) -> Area {
    let mut line = BezPath::new();
    for path in paths {
        let mut points = path.clone();
        points.dedup();
        let Some(&first) = points.first() else {
            continue;
        };
        let ring = points.len() > 3 && points.last() == Some(&first);
        if ring {
            points.pop();
        }
        line.move_to((first[0], first[1]));
        for p in &points[1..] {
            line.line_to((p[0], p[1]));
        }
        if ring {
            line.close_path();
        }
    }
    let fine = (stroke.width / 60.).clamp(0.005, 0.1);
    let outline = kurbo::stroke(line, stroke, &Default::default(), fine);
    let mut rings: Vec<Path> = Vec::new();
    kurbo::flatten(outline, fine, |el| match el {
        PathEl::MoveTo(p) => rings.push(vec![[p.x, p.y]]),
        PathEl::LineTo(p) => rings.last_mut().unwrap().push([p.x, p.y]),
        _ => {}
    });
    // Voltas que se cruzam contam uma vez só, para a transparência não dobrar.
    let raw = MultiPolygon(
        rings
            .into_iter()
            .map(|r| Polygon::new(LineString::from(r), vec![]))
            .collect(),
    );
    let whole = raw.union_with_fill_rule(
        &MultiPolygon::<f64>(vec![]),
        geo::algorithm::bool_ops::FillRule::NonZero,
    );
    let mut area = Area {
        points: vec![],
        triangles: vec![],
        rings: vec![],
    };
    for poly in &whole {
        let cut = poly.earcut_triangles_raw();
        let start = area.points.len() as u32;
        area.points.extend(cut.vertices.as_chunks::<2>().0);
        area.triangles
            .extend(cut.triangle_indices.iter().map(|&i| start + i as u32));
        for ring in std::iter::once(poly.exterior()).chain(poly.interiors()) {
            area.rings.push(ring.coords().map(|c| [c.x, c.y]).collect());
        }
    }
    area
}

/// Resultados prontos por peça, jogados fora quando saem da tela.
struct Kept<T> {
    pass: u64,
    ready: std::collections::HashMap<u64, (u64, Arc<T>)>,
}
impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self {
            pass: 0,
            ready: Default::default(),
        }
    }
}
fn kept<T: Send + Sync + 'static>(
    ctx: &egui::Context,
    key: u64,
    make: impl FnOnce() -> T,
) -> Arc<T> {
    let pass = ctx.cumulative_pass_nr();
    let slot = egui::Id::new("peças prontas");
    let all = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<egui::mutex::Mutex<Kept<T>>>>(slot)
            .clone()
    });
    let mut all = all.lock();
    // Uma vez por quadro, sai o que não apareceu no anterior.
    if all.pass != pass {
        all.pass = pass;
        all.ready
            .retain(|_, (last, _)| pass.saturating_sub(*last) <= 1);
    }
    let (last, item) = all
        .ready
        .entry(key)
        .or_insert_with(|| (pass, Arc::new(make())));
    *last = pass;
    item.clone()
}
fn mark(paths: &[Path], hash: &mut DefaultHasher) {
    for path in paths {
        path.len().hash(hash);
        for p in path {
            [p[0].to_bits(), p[1].to_bits()].hash(hash);
        }
    }
}

/// Área preenchida em triângulos, uma lista por parte da peça.
pub(crate) type Fill = Vec<geo::triangulate_earcut::RawTriangulation<f64>>;
pub(crate) fn fill(ctx: &egui::Context, s: &Shape) -> Arc<Fill> {
    let mut hash = DefaultHasher::new();
    mark(&s.paths, &mut hash);
    kept(ctx, hash.finish(), || {
        s.polygons()
            .iter()
            .map(|p| p.earcut_triangles_raw())
            .collect()
    })
}

/// Área do traço, guardada enquanto a peça continuar na tela sem mudar.
pub(crate) fn area(ctx: &egui::Context, s: &Shape, width: f64) -> Arc<Area> {
    let look = &s.appearance;
    let pattern: Vec<f64> = if look.dashed {
        look.dash_pattern().iter().map(|&v| v.into()).collect()
    } else {
        vec![]
    };
    let mut hash = DefaultHasher::new();
    (look.cap, look.join, width.to_bits()).hash(&mut hash);
    for v in &pattern {
        v.to_bits().hash(&mut hash);
    }
    mark(&s.paths, &mut hash);
    kept(ctx, hash.finish(), || {
        let mut stroke = Stroke::new(width)
            .with_caps([Cap::Butt, Cap::Round, Cap::Square][usize::from(look.cap.min(2))])
            .with_join([Join::Miter, Join::Round, Join::Bevel][usize::from(look.join.min(2))])
            .with_miter_limit(MITER);
        if !pattern.is_empty() {
            stroke = stroke.with_dashes(0., pattern);
        }
        build(&s.paths, &stroke)
    })
}

impl Area {
    /// Triângulos na tela, com a borda suavizada em volta.
    pub(crate) fn mesh(&self, at: impl Fn(Pt) -> Pos2, ink: Color32) -> Mesh {
        let mut mesh = Mesh::default();
        for &p in &self.points {
            mesh.colored_vertex(at(p), ink);
        }
        mesh.indices.extend(&self.triangles);
        for ring in &self.rings {
            let points: Vec<Pos2> = ring.iter().map(|&p| at(p)).collect();
            fringe(&mut mesh, &points, ink);
        }
        mesh
    }
}

/// Faixa de menos de um ponto que some para fora da área.
fn fringe(mesh: &mut Mesh, ring: &[Pos2], ink: Color32) {
    let mut points = ring.to_vec();
    points.dedup_by(|a, b| a.distance_sq(*b) < 1e-4);
    if points.len() > 1 && points[0].distance_sq(points[points.len() - 1]) < 1e-4 {
        points.pop();
    }
    let n = points.len();
    if n < 3 {
        return;
    }
    // Contorno de fora e furo têm sentidos opostos. A área fica sempre à esquerda.
    let side = |a: Pos2, b: Pos2| -> Vec2 {
        let d = (b - a).normalized();
        vec2(d.y, -d.x)
    };
    let start = mesh.vertices.len() as u32;
    for i in 0..n {
        let (a, b) = (
            side(points[(i + n - 1) % n], points[i]),
            side(points[i], points[(i + 1) % n]),
        );
        let mid = (a + b) / 2.;
        let out = mid / mid.length_sq().max(0.25) * 0.7;
        mesh.colored_vertex(points[i], ink);
        mesh.colored_vertex(points[i] + out, Color32::TRANSPARENT);
    }
    for i in 0..n as u32 {
        let (a, b) = (start + 2 * i, start + 2 * ((i + 1) % n as u32));
        mesh.add_triangle(a, b, a + 1);
        mesh.add_triangle(b, b + 1, a + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Bounds, INK};
    use eframe::egui::pos2;

    fn covers(area: &Area, p: Pt) -> bool {
        area.triangles.as_chunks::<3>().0.iter().any(|t| {
            let [a, b, c] = t.map(|i| area.points[i as usize]);
            let side = |u: Pt, v: Pt| (v[0] - u[0]) * (p[1] - u[1]) - (v[1] - u[1]) * (p[0] - u[0]);
            let s = [side(a, b), side(b, c), side(c, a)];
            s.iter().all(|&v| v >= -1e-9) || s.iter().all(|&v| v <= 1e-9)
        })
    }
    fn piece(paths: Vec<Path>) -> Shape {
        Shape::new("P", paths, INK)
    }

    #[test]
    fn every_corner_of_a_closed_outline_is_filled() {
        let ctx = egui::Context::default();
        let mut s = piece(vec![Bounds::between([0., 0.], [40., 30.]).rect()]);
        assert!(shaped(&s));
        let far = 1.9;
        let corners = [
            [-far, -far],
            [40. + far, -far],
            [40. + far, 30. + far],
            [-far, 30. + far],
        ];
        for (join, filled) in [(0, true), (1, false), (2, false)] {
            s.appearance.join = join;
            let area = area(&ctx, &s, 4.);
            for corner in corners {
                assert_eq!(covers(&area, corner), filled, "{join} {corner:?}");
            }
            assert!(!covers(&area, [20., 15.]));
        }
    }

    #[test]
    fn caps_dashes_and_sharp_tips() {
        let ctx = egui::Context::default();
        let mut s = piece(vec![vec![[0., 0.], [20., 0.]]]);
        for (cap, filled) in [(0, false), (1, true), (2, true)] {
            s.appearance.cap = cap;
            assert_eq!(covers(&area(&ctx, &s, 4.), [-1.5, 0.]), filled);
        }
        s.appearance.cap = 0;
        s.appearance.dashed = true;
        s.appearance.dash = [3., 2.];
        let dashed = area(&ctx, &s, 4.);
        assert!(covers(&dashed, [1., 0.]) && !covers(&dashed, [4., 0.]));
        // Ponta muito fina é cortada em vez de virar um espinho.
        let thin = piece(vec![vec![[0., 0.], [40., 1.], [0., 2.], [0., 0.]]]);
        let tip = area(&ctx, &thin, 2.);
        assert!(!covers(&tip, [45., 1.]));
    }

    #[test]
    fn border_fades_only_outwards() {
        let ctx = egui::Context::default();
        let s = piece(vec![Bounds::between([0., 0.], [40., 30.]).rect()]);
        let mesh = area(&ctx, &s, 4.).mesh(|p| pos2(p[0] as f32, p[1] as f32), Color32::RED);
        let fade: Vec<_> = mesh.vertices.iter().filter(|v| v.color.a() == 0).collect();
        assert_eq!(fade.len(), 8);
        for v in fade {
            let (x, y) = (v.pos.x, v.pos.y);
            let outside = !(-2.0..=42.).contains(&x) || !(-2.0..=32.).contains(&y);
            let hole = (2.0..=38.).contains(&x) && (2.0..=28.).contains(&y);
            assert!(outside || hole, "{x} {y}");
        }
    }
}
