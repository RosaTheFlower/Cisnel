// SPDX-License-Identifier: GPL-3.0-or-later
//! Traço à mão livre. O mouse só conhece pontos inteiros da tela, então o caminho dele é
//! uma escada. Aqui a escada vira o traço que a mão fez, em curvas e com as quinas dela.
use crate::curves::{Contour, Node};
use crate::model::{Path, Pt, distance};

/// Quanto o traço segue a mão, em pontos da tela.
#[derive(Clone, Copy)]
pub struct Hand {
    /// Alcance da média que tira a escada.
    soft: f64,
    /// Distância máxima entre a curva e o traço.
    slack: f64,
    /// Giro, em graus, a partir do qual a virada é uma quina.
    corner: f64,
}
/// Fiel: só tira a escada.
pub const TRUE: Hand = Hand {
    soft: 1.4,
    slack: 0.6,
    corner: 60.,
};
/// Suave: também tira o tremor da mão.
pub const SOFT: Hand = Hand {
    soft: 7.,
    slack: 1.5,
    corner: 100.,
};
/// Vão entre as amostras, em pontos da tela.
const STEP: f64 = 0.75;
/// Trecho medido de cada lado para achar uma quina.
const ARM: f64 = 6.;
/// Amostras de um traço. Os muito compridos ficam com vão maior.
const MOST: f64 = 30_000.;

fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn mix(a: Pt, b: Pt, t: f64) -> Pt {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn along(a: Pt, d: Pt, t: f64) -> Pt {
    [a[0] + d[0] * t, a[1] + d[1] * t]
}
fn unit(v: Pt) -> Pt {
    let l = v[0].hypot(v[1]);
    if l < 1e-12 { [0.; 2] } else { v.map(|c| c / l) }
}
/// Pontos com o mesmo vão entre si, do primeiro ao último.
fn even(trail: &[Pt], step: f64) -> Path {
    let total: f64 = trail.windows(2).map(|w| distance(w[0], w[1])).sum();
    let count = (total / step).round().max(1.);
    let gap = total / count;
    let mut out = vec![trail[0]];
    let mut need = gap;
    for w in trail.windows(2) {
        let l = distance(w[0], w[1]);
        let mut at = need;
        while at <= l && (out.len() as f64) < count {
            out.push(mix(w[0], w[1], at / l));
            at += gap;
        }
        need = at - l;
    }
    out.push(trail[trail.len() - 1]);
    out
}
/// Em um gesto rápido o mouse avisa poucos pontos. Entre dois afastados, o caminho segue a
/// curva dos vizinhos em vez de uma reta.
fn through(raw: &[Pt], dot: f64) -> Path {
    let mut out = vec![raw[0]];
    for i in 1..raw.len() {
        let (a, b) = (raw[i - 1], raw[i]);
        let gap = distance(a, b);
        if gap > 3. * dot {
            let before = if i > 1 {
                raw[i - 2]
            } else {
                along(a, sub(b, a), -1.)
            };
            let after = raw.get(i + 1).copied().unwrap_or(along(b, sub(b, a), 1.));
            // Vãos medidos pela raiz da distância, para a curva não fazer laços.
            let knot = |p: Pt, q: Pt| distance(p, q).max(dot).sqrt();
            let (k0, k1, k2) = (knot(before, a), knot(a, b), knot(b, after));
            let slope = |p: Pt, q: Pt, r: Pt, s: f64, t: f64| -> Pt {
                std::array::from_fn(|k| {
                    (q[k] - p[k]) / s - (r[k] - p[k]) / (s + t) + (r[k] - q[k]) / t
                })
            };
            let (m, n) = (slope(before, a, b, k0, k1), slope(a, b, after, k1, k2));
            let c = [a, along(a, m, k1 / 3.), along(b, n, -k1 / 3.), b];
            let steps = (gap / dot).ceil().min(400.) as usize;
            out.extend((1..steps).map(|j| bezier(&c, j as f64 / steps as f64)));
        }
        out.push(b);
    }
    out
}
/// Média em volta de cada ponto. As pontas não saem do lugar.
fn blur(line: &[Pt], sigma: f64) -> Path {
    let reach = (sigma * 3.).ceil() as usize;
    let last = line.len() - 1;
    (0..=last)
        .map(|i| {
            let r = reach.min(i).min(last - i);
            let (mut sum, mut total) = ([0.; 2], 0.);
            for (j, &p) in line[i - r..=i + r].iter().enumerate() {
                let d = (j as f64 - r as f64) / sigma;
                let w = (-d * d / 2.).exp();
                sum = along(sum, p, w);
                total += w;
            }
            sum.map(|v| v / total)
        })
        .collect()
}
/// Onde o traço vira de repente.
fn corners(line: &[Pt], arm: usize, degrees: f64) -> Vec<usize> {
    let n = line.len();
    if n < 2 * arm + 1 {
        return vec![];
    }
    let limit = degrees.to_radians();
    let turn = |i: usize| {
        let (a, b) = (
            unit(sub(line[i], line[i - arm])),
            unit(sub(line[i + arm], line[i])),
        );
        (a[0] * b[1] - a[1] * b[0]).atan2(dot(a, b)).abs()
    };
    let turns: Vec<f64> = (arm..n - arm).map(turn).collect();
    let mut found = vec![];
    let mut i = 0;
    while i < turns.len() {
        if turns[i] < limit {
            i += 1;
            continue;
        }
        // Um trecho seguido acima do limite é uma quina só, no ponto mais agudo.
        let end = (i..turns.len())
            .find(|&j| turns[j] < limit)
            .unwrap_or(turns.len());
        let top = (i..end)
            .max_by(|&a, &b| turns[a].total_cmp(&turns[b]))
            .unwrap_or(i);
        found.push(top + arm);
        i = end;
    }
    found
}
/// O traço sem a escada, dividido nas quinas. `dot` é o tamanho de um ponto da tela.
fn parts(trail: &[Pt], dot: f64, hand: Hand) -> Vec<Path> {
    let mut raw: Path = Vec::with_capacity(trail.len());
    for &p in trail {
        if raw.last().is_none_or(|q| distance(*q, p) > dot * 1e-3) {
            raw.push(p);
        }
    }
    if raw.len() < 3 {
        return vec![raw];
    }
    let raw = through(&raw, dot);
    let total: f64 = raw.windows(2).map(|w| distance(w[0], w[1])).sum();
    let step = (STEP * dot).max(total / MOST);
    let line = even(&raw, step);
    let samples = |v: f64| v * dot / step;
    let arm = (samples(ARM).round() as usize).max(2);
    let calm = blur(&line, samples(TRUE.soft).max(0.5));
    let mut cuts = corners(&calm, arm, hand.corner);
    cuts.push(line.len() - 1);
    let mut from = 0;
    cuts.into_iter()
        .map(|to| {
            let part = blur(&line[from..=to], samples(hand.soft).max(0.5));
            from = to;
            part
        })
        .collect()
}
/// Para mostrar enquanto a mão se move.
pub fn line(trail: &[Pt], dot: f64, hand: Hand) -> Path {
    let mut out: Path = vec![];
    for part in parts(trail, dot, hand) {
        out.extend(&part[usize::from(!out.is_empty())..]);
    }
    out
}
/// O traço pronto, em curvas que podem ser editadas.
pub fn curve(trail: &[Pt], dot: f64, hand: Hand) -> Contour {
    let mut nodes: Vec<Node> = vec![];
    for part in parts(trail, dot, hand) {
        if nodes.is_empty() {
            nodes.push(Node::corner(part[0]));
        }
        let n = part.len();
        if n < 2 {
            continue;
        }
        let look = 4.min(n - 1);
        let (start, end) = (
            unit(sub(part[look], part[0])),
            unit(sub(part[n - 1 - look], part[n - 1])),
        );
        fit(&part, start, end, (hand.slack * dot).powi(2), &mut nodes);
    }
    Contour {
        nodes,
        closed: false,
    }
}
fn bezier(b: &[Pt; 4], t: f64) -> Pt {
    let u = 1. - t;
    let w = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
    std::array::from_fn(|k| (0..4).map(|i| b[i][k] * w[i]).sum())
}
/// Curva de mínimos quadrados que sai na direção `start` e chega por `end`.
fn best(line: &[Pt], t: &[f64], start: Pt, end: Pt) -> [Pt; 4] {
    let (a, b) = (line[0], line[line.len() - 1]);
    let (mut c, mut x) = ([[0.; 2]; 2], [0.; 2]);
    for (p, &t) in line.iter().zip(t) {
        let u = 1. - t;
        let (b0, b1, b2, b3) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
        let v = [start.map(|v| v * b1), end.map(|v| v * b2)];
        let rest = sub(*p, along(a.map(|v| v * (b0 + b1)), b, b2 + b3));
        for i in 0..2 {
            for j in 0..2 {
                c[i][j] += dot(v[i], v[j]);
            }
            x[i] += dot(v[i], rest);
        }
    }
    let det = c[0][0] * c[1][1] - c[0][1] * c[1][0];
    let span = distance(a, b);
    let (mut l, mut r) = (0., 0.);
    if det.abs() > 1e-12 {
        l = (x[0] * c[1][1] - x[1] * c[0][1]) / det;
        r = (c[0][0] * x[1] - c[1][0] * x[0]) / det;
    }
    // Sem solução boa, as alças ficam a um terço do vão.
    if l < span * 1e-3 || r < span * 1e-3 || !l.is_finite() || !r.is_finite() {
        (l, r) = (span / 3., span / 3.);
    }
    [a, along(a, start, l), along(b, end, r), b]
}
/// Aproxima `t` do ponto da curva mais perto de `p`.
fn closer(b: &[Pt; 4], p: Pt, t: f64) -> f64 {
    let d1: [Pt; 3] = std::array::from_fn(|i| sub(b[i + 1], b[i]).map(|v| v * 3.));
    let d2: [Pt; 2] = std::array::from_fn(|i| sub(d1[i + 1], d1[i]).map(|v| v * 2.));
    let u = 1. - t;
    let at = sub(bezier(b, t), p);
    let v = std::array::from_fn(|k| u * u * d1[0][k] + 2. * u * t * d1[1][k] + t * t * d1[2][k]);
    let a = std::array::from_fn(|k| u * d2[0][k] + t * d2[1][k]);
    let low = dot(v, v) + dot(at, a);
    if low.abs() < 1e-12 {
        t
    } else {
        (t - dot(at, v) / low).clamp(0., 1.)
    }
}
/// Uma curva para o trecho todo ou, se ela se afastar demais, duas menores.
pub(crate) fn fit(line: &[Pt], start: Pt, end: Pt, slack: f64, out: &mut Vec<Node>) {
    let n = line.len();
    let put = |b: [Pt; 4], out: &mut Vec<Node>| {
        if let Some(last) = out.last_mut() {
            last.outgoing = Some(b[1]);
        }
        let mut node = Node::corner(b[3]);
        node.incoming = Some(b[2]);
        out.push(node);
    };
    if n <= 3 {
        let third = distance(line[0], line[n - 1]) / 3.;
        let b = [
            line[0],
            along(line[0], start, third),
            along(line[n - 1], end, third),
            line[n - 1],
        ];
        return put(b, out);
    }
    let mut t = vec![0.];
    for w in line.windows(2) {
        t.push(t[t.len() - 1] + distance(w[0], w[1]));
    }
    let total = t[n - 1].max(1e-12);
    t.iter_mut().for_each(|v| *v /= total);
    let mut split = n / 2;
    for _ in 0..5 {
        let b = best(line, &t, start, end);
        let (mut worst, mut at) = (0., n / 2);
        for i in 1..n - 1 {
            let d = sub(bezier(&b, t[i]), line[i]);
            if dot(d, d) > worst {
                (worst, at) = (dot(d, d), i);
            }
        }
        if worst <= slack {
            return put(b, out);
        }
        split = at;
        if worst > slack * 16. {
            break;
        }
        for (t, p) in t.iter_mut().zip(line) {
            *t = closer(&b, *p, *t);
        }
    }
    let split = split.clamp(1, n - 2);
    let reach = 4.min(split).min(n - 1 - split);
    let mut across = unit(sub(line[split - reach], line[split + reach]));
    if across == [0.; 2] {
        across = unit(sub(line[split - 1], line[split]));
    }
    fit(&line[..=split], start, across, slack, out);
    fit(&line[split..], across.map(|v| -v), end, slack, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O que o mouse informa: o caminho da mão em pontos inteiros da tela.
    fn mouse(path: impl Fn(f64) -> Pt, count: usize, dot: f64) -> Path {
        (0..=count)
            .map(|i| path(i as f64 / count as f64).map(|v| (v / dot).round() * dot))
            .collect()
    }
    fn far(line: &[Pt], path: impl Fn(f64) -> Pt) -> f64 {
        let hand: Path = (0..=4000).map(|i| path(i as f64 / 4000.)).collect();
        let near = |p: &Pt| {
            hand.iter()
                .map(|q| distance(*p, *q))
                .fold(f64::MAX, f64::min)
        };
        line.iter().map(near).fold(0., f64::max)
    }
    /// Maior virada entre dois pedaços seguidos, em graus.
    fn sharpest(line: &[Pt]) -> f64 {
        line.windows(3)
            .map(|w| {
                let (a, b) = (unit(sub(w[1], w[0])), unit(sub(w[2], w[1])));
                (a[0] * b[1] - a[1] * b[0]).atan2(dot(a, b)).abs()
            })
            .fold(0., f64::max)
            .to_degrees()
    }
    #[test]
    fn the_stairs_of_the_mouse_become_the_stroke_of_the_hand() {
        // Cada ponto da tela vale 0,6 mm, como em uma folha inteira à vista.
        let dot = 0.6;
        let wave = |t: f64| [10. + 180. * t, 60. + 30. * (t * 11.).sin()];
        for count in [80, 400, 3000] {
            let trail = mouse(wave, count, dot);
            assert!(count < 400 || sharpest(&trail) > 40., "a escada existe");
            let made = curve(&trail, dot, TRUE);
            let line = made.flatten();
            assert!(far(&line, wave) < dot, "{count}: {}", far(&line, wave));
            assert!(sharpest(&line) < 12., "{count}: {}", sharpest(&line));
            assert!(made.nodes.len() < 40, "{}", made.nodes.len());
            assert_eq!(made.nodes[0].point, trail[0]);
            assert_eq!(made.nodes.last().unwrap().point, *trail.last().unwrap());
        }
    }
    #[test]
    fn corners_stay_sharp_and_small_loops_stay_round() {
        let dot = 0.5;
        let zig = |t: f64| {
            let v = t * 3.;
            [20. + 30. * v, 20. + 40. * (1. - (v % 2. - 1.).abs())]
        };
        let made = curve(&mouse(zig, 600, dot), dot, TRUE);
        let line = made.flatten();
        for tip in [[50., 60.], [80., 20.]] {
            let near = line
                .iter()
                .map(|p| distance(*p, tip))
                .fold(f64::MAX, f64::min);
            assert!(near < 1.5 * dot, "{tip:?} {near}");
        }
        assert!(far(&line, zig) < 1.5 * dot);
        assert!(sharpest(&line) > 60.);
        // Um laço de 12 pontos de raio, como em uma letra.
        let ring = |t: f64| {
            let a = t * 6.;
            [50. + 6. * f64::cos(a), 50. + 6. * f64::sin(a)]
        };
        let line = curve(&mouse(ring, 200, dot), dot, TRUE).flatten();
        assert!(far(&line, ring) < dot && sharpest(&line) < 20.);
    }
    #[test]
    fn a_fast_gesture_is_a_curve_too() {
        // Um círculo de 120 pontos de raio, com um aviso do mouse a cada 60 pontos.
        let dot = 0.5;
        let ring = |t: f64| {
            let a = t * 6.;
            [100. + 60. * f64::cos(a), 100. + 60. * f64::sin(a)]
        };
        let line = curve(&mouse(ring, 12, dot), dot, TRUE).flatten();
        assert!(far(&line, ring) < 3. * dot, "{}", far(&line, ring));
        assert!(sharpest(&line) < 12., "{}", sharpest(&line));
    }
    #[test]
    fn soft_removes_the_shake_and_short_strokes_do_not_break() {
        let dot = 0.5;
        let shaky = |t: f64| [200. * t, 50. + (t * 260.).sin()];
        let trail = mouse(shaky, 900, dot);
        let tall = |hand| {
            let line = curve(&trail, dot, hand).flatten();
            // As pontas ficam onde a mão começou e parou.
            let inside = line.iter().filter(|p| (20. ..180.).contains(&p[0]));
            let y = inside.map(|p| p[1]);
            y.clone().fold(f64::MIN, f64::max) - y.fold(f64::MAX, f64::min)
        };
        assert!(tall(SOFT) < tall(TRUE) * 0.6);
        for hand in [TRUE, SOFT] {
            for trail in [
                vec![[1., 1.]],
                vec![[1., 1.], [1., 1.]],
                vec![[1., 1.], [2., 1.]],
                vec![[1., 1.], [2., 1.], [1., 1.]],
                vec![[1., 1.], [1.5, 1.], [2., 1.5], [2., 2.]],
            ] {
                let made = curve(&trail, dot, hand);
                assert!(!made.nodes.is_empty());
                assert!(made.flatten().iter().flatten().all(|v| v.is_finite()));
                assert!(
                    line(&trail, dot, hand)
                        .iter()
                        .flatten()
                        .all(|v| v.is_finite())
                );
            }
        }
    }
    #[test]
    fn a_long_stroke_is_ready_at_once() {
        let trail = mouse(|t| [900. * t, 300. + 250. * (t * 400.).sin()], 60_000, 0.5);
        let start = std::time::Instant::now();
        let made = curve(&trail, 0.5, TRUE);
        assert!(made.nodes.len() > 100);
        assert!(start.elapsed().as_secs_f64() < 2., "{:?}", start.elapsed());
    }
}
