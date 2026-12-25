// SPDX-License-Identifier: GPL-3.0-or-later
//! Efeitos do painel Esboço: bordas e preenchimentos com traço de desenho à mão.
use super::*;
use crate::editing::{SketchFill, hatch, sketch};
use geo::{BooleanOps, Buffer, LineString, MultiLineString};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Edge {
    None,
    Plain,
    Scribble,
    Double,
    Curly,
    Rough,
    Charcoal,
}
pub(crate) const EDGES: [(Edge, &str); 7] = [
    (Edge::None, "Nenhuma"),
    (Edge::Plain, "Simples"),
    (Edge::Scribble, "Rabisco"),
    (Edge::Double, "Dupla"),
    (Edge::Curly, "Encaracolada"),
    (Edge::Rough, "Áspera"),
    (Edge::Charcoal, "Carvão"),
];

/// Opções avançadas. As medidas estão em mm e os ângulos em graus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub width: f64,
    pub density: usize,
    /// Irregularidade da linha, em %.
    pub waver: f64,
    pub length: f64,
    pub splay: f64,
    /// Quanto cada traço acompanha a curva, em %.
    pub curvature: f64,
    pub gap: f64,
    pub size: f64,
    pub random: f64,
    /// Ângulo da segunda série de linhas. Zero deixa uma só.
    pub sweep: f64,
    /// Distância entre o preenchimento e a borda.
    pub inset: f64,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            width: 1.,
            density: 2,
            waver: 40.,
            length: 8.,
            splay: 6.,
            curvature: 70.,
            gap: 3.,
            size: 2.,
            random: 30.,
            sweep: 0.,
            inset: 0.,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spec {
    pub edge: Edge,
    pub fill: SketchFill,
    pub step: f64,
    pub angle: f64,
    pub look: Look,
}

/// Sequência fixa: a mesma forma dá sempre o mesmo desenho.
struct Dice(u32);
impl Dice {
    /// Entre -1 e 1.
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX) * 2. - 1.
    }
}

/// Caminho medido, com posição e direção em qualquer distância.
struct Track<'a> {
    path: &'a Path,
    marks: Vec<f64>,
    looped: bool,
}
impl<'a> Track<'a> {
    fn new(path: &'a Path) -> Option<Self> {
        let mut marks = vec![0.];
        for e in path.windows(2) {
            marks.push(marks[marks.len() - 1] + distance(e[0], e[1]));
        }
        (path.len() > 1 && marks[marks.len() - 1] > 0.05).then(|| Self {
            path,
            marks,
            looped: closed(path),
        })
    }
    fn length(&self) -> f64 {
        self.marks[self.marks.len() - 1]
    }
    /// Ponto e vetor unitário para a direita do sentido do caminho.
    fn at(&self, pos: f64) -> (Pt, Pt) {
        let total = self.length();
        let pos = if self.looped {
            pos.rem_euclid(total)
        } else {
            pos.clamp(0., total)
        };
        let i = self
            .marks
            .partition_point(|m| *m <= pos)
            .clamp(1, self.path.len() - 1);
        let (a, b) = (self.path[i - 1], self.path[i]);
        let l = (self.marks[i] - self.marks[i - 1]).max(1e-9);
        let t = (pos - self.marks[i - 1]) / l;
        let d: Pt = std::array::from_fn(|k| (b[k] - a[k]) / l);
        (
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t),
            [-d[1], d[0]],
        )
    }
    fn side(&self, pos: f64, off: f64) -> Pt {
        let (p, n) = self.at(pos);
        [p[0] + n[0] * off, p[1] + n[1] * off]
    }
}

/// Linhas quase paralelas, cada uma com uma ondulação lenta.
fn lines(t: &Track, look: &Look, count: usize, dice: &mut Dice) -> Vec<Path> {
    let total = t.length();
    let sway = look.width * 0.5 * look.waver / 100.;
    let knots = ((total / 9.).ceil() as usize).max(3);
    (0..count)
        .map(|k| {
            let base = if count > 1 {
                (k as f64 / (count - 1) as f64 - 0.5) * look.width
            } else {
                0.
            };
            let mut noise: Vec<f64> = (0..=knots).map(|_| dice.roll() * sway).collect();
            if t.looped {
                noise[knots] = noise[0];
            }
            let steps = ((total / 0.7).ceil() as usize).clamp(2, 20_000);
            (0..=steps)
                .map(|i| {
                    let s = i as f64 / steps as f64;
                    let x = s * knots as f64;
                    let j = (x as usize).min(knots - 1);
                    let f = (1. - ((x - j as f64) * std::f64::consts::PI).cos()) * 0.5;
                    let off = base + noise[j] + (noise[j + 1] - noise[j]) * f;
                    // Na volta completa o último ponto coincide com o primeiro.
                    let pos = if i == steps && t.looped {
                        0.
                    } else {
                        s * total
                    };
                    t.side(pos, off)
                })
                .collect()
        })
        .collect()
}

/// Traços curtos sobrepostos, com desvio de ângulo e de lado.
fn strokes(t: &Track, look: &Look, count: usize, length: f64, dice: &mut Dice) -> Vec<Path> {
    let total = t.length();
    let mut out = Vec::new();
    for _ in 0..count {
        let mut pos = dice.roll().abs() * length * 0.5;
        while pos < total {
            let l = length * (1. + 0.3 * dice.roll());
            let end = if t.looped {
                pos + l
            } else {
                (pos + l).min(total)
            };
            let off = dice.roll() * look.width * 0.5;
            let (a, b) = (t.side(pos, off), t.side(end, off));
            let mid = t.side((pos + end) * 0.5, off);
            let c: Pt = std::array::from_fn(|k| (a[k] + b[k]) * 0.5);
            let bow = look.curvature / 100.;
            let (sin, cos) = (look.splay * dice.roll()).to_radians().sin_cos();
            out.push(
                (0..=6)
                    .map(|i| {
                        let s = f64::from(i) / 6.;
                        let w = 4. * s * (1. - s) * bow;
                        let p: Pt =
                            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * s + (mid[k] - c[k]) * w);
                        let v = [p[0] - c[0], p[1] - c[1]];
                        [
                            c[0] + v[0] * cos - v[1] * sin,
                            c[1] + v[0] * sin + v[1] * cos,
                        ]
                    })
                    .collect(),
            );
            pos += length * 0.8;
        }
    }
    out
}

/// Laçadas contínuas ao longo do caminho.
fn loops(t: &Track, look: &Look, count: usize, random: f64, dice: &mut Dice) -> Vec<Path> {
    let total = t.length();
    let turns = (total / look.gap.max(0.3)).round().max(1.);
    let gap = total / turns;
    (0..count)
        .map(|k| {
            let shift = gap * k as f64 / count as f64;
            let mut path = Vec::new();
            let mut last = 1.;
            for turn in 0..turns as usize {
                let next = 1. + random / 100. * dice.roll();
                for i in 0..14 {
                    let s = f64::from(i) / 14.;
                    let (sin, cos) = (std::f64::consts::TAU * s).sin_cos();
                    let r = look.size * 0.5 * (last + (next - last) * s);
                    let pos = shift + (turn as f64 + s) * gap - r * sin;
                    path.push(t.side(pos, r * cos));
                }
                last = next;
            }
            path.push(t.side(shift + total, look.size * 0.5 * last));
            path
        })
        .collect()
}

fn dress(path: &Path, edge: Edge, look: &Look, dice: &mut Dice) -> Vec<Path> {
    let Some(t) = Track::new(path) else {
        return vec![];
    };
    match edge {
        Edge::None => vec![],
        Edge::Plain => lines(&t, look, look.density.max(1), dice),
        Edge::Double => lines(&t, &Look { waver: 0., ..*look }, 2, dice),
        Edge::Scribble => loops(&t, look, look.density.clamp(1, 6), look.random, dice),
        Edge::Curly => loops(&t, look, 1, 0., dice),
        Edge::Rough => strokes(&t, look, look.density.max(1), look.length, dice),
        Edge::Charcoal => {
            let wide = Look {
                width: look.width * 1.6,
                ..*look
            };
            strokes(&t, &wide, look.density.max(1) * 4, look.length * 0.45, dice)
        }
    }
}

/// Liga cada linha à ponta livre mais próxima, se a ligação fica dentro da forma.
pub(crate) fn zigzag(rows: Vec<Path>, area: &geo::MultiPolygon<f64>, step: f64) -> Vec<Path> {
    use geo::Contains;
    let mut out: Vec<Path> = Vec::new();
    for mut row in rows {
        let mut best = (step * 4., None);
        // Só as últimas pontas podem estar na fileira anterior.
        for i in out.len().saturating_sub(24)..out.len() {
            let a = out[i][out[i].len() - 1];
            for (flip, b) in [(false, row[0]), (true, row[row.len() - 1])] {
                let mid = geo::Point::new((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5);
                let d = distance(a, b);
                if d < best.0 && d > 1e-6 && area.contains(&mid) {
                    best = (d, Some((i, flip)));
                }
            }
        }
        if let Some((i, flip)) = best.1 {
            if flip {
                row.reverse();
            }
            out[i].extend(row);
        } else {
            out.push(row);
        }
    }
    out
}

pub(crate) fn apply(s: &Shape, spec: Spec) -> Result<Shape> {
    let look = &spec.look;
    ensure!(
        s.raster.is_none() && !s.paths.is_empty(),
        "Selecione um vetor"
    );
    ensure!(
        spec.fill == SketchFill::None || s.paths.iter().all(closed),
        "Feche os caminhos antes de preencher"
    );
    let mut dice = Dice(0x9e37_79b9);
    let mut paths = Vec::new();
    if spec.fill != SketchFill::None {
        let mut area = s.clone();
        if look.inset != 0. {
            area.curves.clear();
            area.text = None;
            area.paths = rings(&s.polygons().buffer(-look.inset));
            ensure!(!area.paths.is_empty(), "Reduza a distância até a borda");
        }
        let poly = area.polygons();
        let effect = match spec.fill {
            SketchFill::Curly => Some(Edge::Curly),
            SketchFill::Scribble => Some(Edge::Scribble),
            SketchFill::Charcoal => Some(Edge::Charcoal),
            _ => None,
        };
        if let Some(effect) = effect {
            let mut raw = Vec::new();
            for row in hatch(&area, spec.step, spec.angle)?.paths {
                raw.extend(dress(&row, effect, look, &mut dice));
                ensure!(raw.len() < 60_000, "Aumente o espaçamento");
            }
            let raw = MultiLineString(raw.into_iter().map(LineString::from).collect());
            paths.extend(
                poly.clip(&raw, false)
                    .into_iter()
                    .filter(|l| l.0.len() > 1)
                    .map(|l| l.0.iter().map(|c| [c.x, c.y]).collect::<Path>()),
            );
        } else if spec.fill == SketchFill::ZigZag {
            let rows = hatch(&area, spec.step, spec.angle)?.paths;
            paths.extend(zigzag(rows, &poly, spec.step));
        } else {
            paths.extend(sketch(&area, spec.fill, 0, spec.step, spec.angle)?.paths);
            if spec.fill == SketchFill::Stripe && look.sweep != 0. {
                paths.extend(hatch(&area, spec.step, spec.angle + look.sweep)?.paths);
            }
        }
    }
    for path in &s.paths {
        paths.extend(dress(path, spec.edge, look, &mut dice));
    }
    ensure!(
        paths.iter().map(Vec::len).sum::<usize>() < 900_000,
        "O esboço ficou grande demais. Aumente o espaçamento"
    );
    ensure!(!paths.is_empty(), "Escolha uma borda ou um preenchimento");
    let mut out = Shape::new("Esboço", paths, s.color);
    out.action = Action::Draw;
    out.fill = false;
    out.no_print = true;
    out.layer = s.layer;
    Ok(out)
}

#[test]
fn every_sketch_effect_is_repeatable_and_stays_in_place() -> Result<()> {
    use geo::Contains;
    let ring = Shape::new(
        "Anel",
        vec![
            radial(Bounds::between([10.; 2], [60.; 2]), 80, false),
            Bounds::between([28.; 2], [42.; 2]).rect(),
        ],
        INK,
    );
    let plain = Spec {
        edge: Edge::None,
        fill: SketchFill::None,
        step: 3.,
        angle: 20.,
        look: Look::default(),
    };
    assert!(apply(&ring, plain).is_err());
    let reach = ring.bbox().pad(3.);
    for (edge, name) in EDGES.into_iter().skip(1) {
        let spec = Spec { edge, ..plain };
        let a = apply(&ring, spec)?;
        assert_eq!(a.paths, apply(&ring, spec)?.paths, "{name}");
        let b = a.bbox();
        assert!(
            reach.contains(b.min) && reach.contains(b.max),
            "{name} {b:?}"
        );
        assert!(a.paths.iter().flatten().flatten().all(|v| v.is_finite()));
        assert!(!a.fill && a.no_print);
    }
    // Linha dupla sem ondulação: duas voltas fechadas por contorno.
    let double = apply(
        &ring,
        Spec {
            edge: Edge::Double,
            ..plain
        },
    )?;
    assert_eq!(double.paths.len(), 4);
    assert!(
        double
            .paths
            .iter()
            .all(|p| distance(p[0], p[p.len() - 1]) < 1e-6)
    );
    let area = ring.polygons().buffer(0.02);
    for (fill, name) in crate::editing::SKETCHES.into_iter().skip(1) {
        let a = apply(&ring, Spec { fill, ..plain })?;
        for p in a.paths.iter().flatten() {
            assert!(area.contains(&geo::Point::new(p[0], p[1])), "{name} {p:?}");
        }
        assert!(a.paths.iter().map(Vec::len).sum::<usize>() > 20, "{name}");
    }
    let rows = apply(
        &ring,
        Spec {
            fill: SketchFill::Stripe,
            ..plain
        },
    )?
    .paths
    .len();
    let zig = apply(
        &ring,
        Spec {
            fill: SketchFill::ZigZag,
            ..plain
        },
    )?
    .paths
    .len();
    assert!(zig * 3 < rows, "{zig} {rows}");
    let mut inner = plain;
    inner.fill = SketchFill::Stripe;
    inner.look.inset = 4.;
    let b = apply(&ring, inner)?.bbox();
    assert!(b.min[0] > 13.5 && b.max[0] < 56.5, "{b:?}");
    Ok(())
}
