// SPDX-License-Identifier: GPL-3.0-or-later
//! Filtros que olham os vizinhos de cada ponto. Como nos outros efeitos, cada pedaço da imagem
//! é calculado sozinho, então tudo depende só do lugar do ponto na folha.
use super::blend::luma;
use super::compose::Buf;
use super::effects::{Effect, Kind, blur, color, grain};
use super::pixels::Area;

type Px = [f32; 4];

struct View<'a> {
    px: &'a [Px],
    w: i32,
    h: i32,
}
impl View<'_> {
    fn at(&self, x: i32, y: i32) -> Px {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return [0.; 4];
        }
        self.px[(y * self.w + x) as usize]
    }
    /// Entre quatro pontos.
    fn between(&self, x: f32, y: f32) -> Px {
        let (fx, fy) = (x.floor(), y.floor());
        let (kx, ky) = (x - fx, y - fy);
        let (x, y) = (fx as i32, fy as i32);
        let [a, b, c, d] = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| self.at(x + i, y + j));
        std::array::from_fn(|i| {
            (a[i] * (1. - kx) + b[i] * kx) * (1. - ky) + (c[i] * (1. - kx) + d[i] * kx) * ky
        })
    }
}
/// Cinza de um ponto já multiplicado pela transparência.
fn gray(p: Px) -> f32 {
    luma([p[0], p[1], p[2]])
}
fn clear(p: Px) -> [f32; 3] {
    let a = p[3].max(1e-6);
    [p[0] / a, p[1] / a, p[2] / a]
}
pub fn apply(buf: &mut Buf, e: &Effect, whole: Area) {
    let area = buf.area;
    let (w, h) = (area.w(), area.h());
    let v = &e.v;
    let old = buf.px.clone();
    let old = View { px: &old, w, h };
    let spots = move || (0..h).flat_map(move |y| (0..w).map(move |x| (x, y)));
    let smooth = |r: f32| {
        let mut s = old.px.to_vec();
        blur(&mut s, w as usize, h as usize, r.max(2.));
        s
    };
    match e.kind {
        Kind::MotionBlur => {
            let (s, c) = v[0].to_radians().sin_cos();
            let n = v[1].round().max(1.) as i32;
            for (p, (x, y)) in buf.px.iter_mut().zip(spots()) {
                let mut sum = [0.; 4];
                for i in 0..=n {
                    let d = (i as f32 / n as f32 - 0.5) * v[1];
                    let q = old.between(x as f32 + c * d, y as f32 + s * d);
                    for k in 0..4 {
                        sum[k] += q[k];
                    }
                }
                *p = sum.map(|v| v / (n + 1) as f32);
            }
        }
        Kind::Median => median(buf, &old, v[0].round() as i32, v[1] / 100.),
        Kind::HighPass => {
            for (p, s) in buf.px.iter_mut().zip(smooth(v[0])) {
                let (own, soft) = (clear(*p), clear(s));
                for i in 0..3 {
                    p[i] = (own[i] - soft[i] + 0.5).clamp(0., 1.) * p[3];
                }
            }
        }
        Kind::Bloom => {
            let (k, from) = (v[0] / 100., v[2] / 100.);
            let mut light: Vec<Px> = (old.px.iter())
                .map(|p| {
                    let cut = ((gray(*p) - from * p[3]) / (1.001 - from)).max(0.);
                    p.map(|v| v * cut)
                })
                .collect();
            blur(&mut light, w as usize, h as usize, v[1].max(2.));
            for (p, l) in buf.px.iter_mut().zip(light) {
                for i in 0..3 {
                    // Projetar: clareia sem passar do branco.
                    let add = (l[i] * k).min(1.);
                    p[i] = (p[i] + add * (p[3] - p[i])).clamp(0., p[3]);
                }
            }
        }
        Kind::Split => {
            let (s, c) = v[0].to_radians().sin_cos();
            let (dx, dy) = (c * v[1], s * v[1]);
            for (p, (x, y)) in buf.px.iter_mut().zip(spots()) {
                let (x, y) = (x as f32, y as f32);
                let (r, b) = (old.between(x - dx, y - dy), old.between(x + dx, y + dy));
                let a = p[3].max(r[3]).max(b[3]);
                *p = [r[0], p[1], b[2], a];
            }
        }
        Kind::Emboss => {
            let (s, c) = v[0].to_radians().sin_cos();
            let (dx, dy, k) = (c * v[1], s * v[1], v[2] / 100.);
            for (p, (x, y)) in buf.px.iter_mut().zip(spots()) {
                let (x, y) = (x as f32, y as f32);
                let d = gray(old.between(x + dx, y + dy)) - gray(old.between(x - dx, y - dy));
                let v = (0.5 - d * k).clamp(0., 1.) * p[3];
                *p = [v, v, v, p[3]];
            }
        }
        Kind::Edges => {
            let k = v[0] / 100.;
            let (line, paper) = (color(e.colors[0]), color(e.colors[1]));
            for (p, (x, y)) in buf.px.iter_mut().zip(spots()) {
                let g = |i: usize| {
                    let at = |dx, dy| old.at(x + dx, y + dy)[i];
                    let gx = at(1, -1) + 2. * at(1, 0) + at(1, 1)
                        - at(-1, -1)
                        - 2. * at(-1, 0)
                        - at(-1, 1);
                    let gy = at(-1, 1) + 2. * at(0, 1) + at(1, 1)
                        - at(-1, -1)
                        - 2. * at(0, -1)
                        - at(1, -1);
                    (gx.hypot(gy) * k * 0.5).min(1.)
                };
                let a = p[3];
                if v[1] < 0.5 {
                    // Na cor da imagem, sobre branco.
                    *p = [(1. - g(0)) * a, (1. - g(1)) * a, (1. - g(2)) * a, a];
                } else {
                    let t = g(0).max(g(1)).max(g(2));
                    *p = tint(line, paper, t, a);
                }
            }
        }
        Kind::Sketch => {
            let soft = smooth(v[0]);
            let k = v[1] / 100.;
            let (lead, paper) = (color(e.colors[0]), color(e.colors[1]));
            for (p, s) in buf.px.iter_mut().zip(soft) {
                let a = p[3];
                if a <= 0. {
                    continue;
                }
                let (y, blur) = (gray(*p) / a, gray(s) / s[3].max(1e-6));
                // Dividir pelo desfocado deixa só o que muda depressa.
                let dark = (1. - y / blur.max(0.02)).max(0.) * 2.2 * k + (0.25 - y).max(0.) * k;
                *p = tint(lead, paper, dark.min(1.), a);
            }
        }
        Kind::Oil => oil(buf, v[0].round() as i32),
        Kind::Halftone => halftone(buf, e, &smooth(v[0])),
        Kind::Dither => {
            let side = v[0].round().max(1.) as i32;
            let (dark, light) = (color(e.colors[0]), color(e.colors[1]));
            const MAP: [[f32; 4]; 4] = [
                [0., 8., 2., 10.],
                [12., 4., 14., 6.],
                [3., 11., 1., 9.],
                [15., 7., 13., 5.],
            ];
            for (p, (x, y)) in buf.px.iter_mut().zip(spots()) {
                let (cx, cy) = ((x + area.x0).div_euclid(side), (y + area.y0).div_euclid(side));
                let q = old.at(
                    cx * side + side / 2 - area.x0,
                    cy * side + side / 2 - area.y0,
                );
                let own = if q[3] > 0. { gray(q) / q[3] } else { 1. };
                // A ordem dos limites se repete a cada quatro, com um grão que desfaz o padrão.
                let m = MAP[cy.rem_euclid(4) as usize][cx.rem_euclid(4) as usize];
                let limit = (m + 0.5) / 16. + grain(cx, cy) * 0.09 + v[1] / 100. - 0.5;
                let a = p[3];
                *p = tint(dark, light, if own < limit { 1. } else { 0. }, a);
            }
        }
        Kind::Wave => {
            let (s, c) = v[2].to_radians().sin_cos();
            for (p, (x, y)) in buf.px.iter_mut().zip(spots()) {
                let along = (x + area.x0) as f32 * c + (y + area.y0) as f32 * s;
                let d = (along / v[1] * std::f32::consts::TAU).sin() * v[0];
                *p = old.between(x as f32 - s * d, y as f32 + c * d);
            }
        }
        Kind::Vignette => {
            let (rgb, a) = color(e.colors[0]);
            let half = [whole.w().max(1) as f32 / 2., whole.h().max(1) as f32 / 2.];
            let mid = [
                (whole.x0 + whole.x1) as f32 / 2.,
                (whole.y0 + whole.y1) as f32 / 2.,
            ];
            let (from, wide) = (v[0] / 100. * 1.2, v[1] / 100. * 1.2);
            for (p, (x, y)) in buf.px.iter_mut().zip(spots()) {
                let dx = ((x + area.x0) as f32 + 0.5 - mid[0]) / half[0];
                let dy = ((y + area.y0) as f32 + 0.5 - mid[1]) / half[1];
                let t = ((dx.hypot(dy) - from) / wide).clamp(0., 1.);
                let k = t * t * (3. - 2. * t) * a;
                for i in 0..3 {
                    p[i] += (rgb[i] * p[3] - p[i]) * k;
                }
            }
        }
        _ => {}
    }
}
/// De uma cor para outra, `t` da primeira, com a transparência das duas.
fn tint(ink: ([f32; 3], f32), paper: ([f32; 3], f32), t: f32, a: f32) -> Px {
    let (ka, kb) = (ink.1 * t, paper.1 * (1. - t));
    let c = |i: usize| (ink.0[i] * ka + paper.0[i] * kb) * a;
    [c(0), c(1), c(2), (ka + kb) * a]
}
/// O valor do meio entre os vizinhos, canal por canal.
fn median(buf: &mut Buf, old: &View, r: i32, limit: f32) {
    let (w, h) = (old.w, old.h);
    let level = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as usize;
    let bytes: Vec<[u8; 4]> = old.px.iter().map(|p| p.map(|v| level(v) as u8)).collect();
    let half = ((2 * r + 1) * (2 * r + 1) / 2) as u32;
    for y in 0..h {
        let mut bins = [[0_u32; 256]; 4];
        let mut column = |x: i32, add: bool| {
            for j in y - r..=y + r {
                let p = if x < 0 || x >= w || j < 0 || j >= h {
                    [0; 4]
                } else {
                    bytes[(j * w + x) as usize]
                };
                for c in 0..4 {
                    let b = &mut bins[c][usize::from(p[c])];
                    *b = if add { *b + 1 } else { *b - 1 };
                }
            }
            bins
        };
        for x in -r..r {
            column(x, true);
        }
        for x in 0..w {
            let bins = column(x + r, true);
            let i = (y * w + x) as usize;
            let mid: Px = std::array::from_fn(|c| {
                let mut seen = 0;
                let at = bins[c].iter().position(|n| {
                    seen += n;
                    seen > half
                });
                at.unwrap_or(0) as f32 / 255.
            });
            let p = &mut buf.px[i];
            let far = (0..4).map(|c| (p[c] - mid[c]).abs()).fold(0., f32::max);
            if far >= limit {
                let a = mid[3];
                *p = [mid[0].min(a), mid[1].min(a), mid[2].min(a), a];
            }
            column(x - r, false);
        }
    }
}
/// Kuwahara: cada ponto leva a média do quadrante mais liso em volta dele.
fn oil(buf: &mut Buf, r: i32) {
    let (w, h) = (buf.area.w(), buf.area.h());
    let wide = (w + 1) as usize;
    // Somas acumuladas de cada canal e do quadrado do brilho.
    let mut sum = vec![[0_f64; 6]; wide * (h + 1) as usize];
    for y in 0..h as usize {
        let mut line = [0_f64; 6];
        for x in 0..w as usize {
            let p = buf.px[y * w as usize + x];
            let g = f64::from(gray(p));
            let own = [
                f64::from(p[0]),
                f64::from(p[1]),
                f64::from(p[2]),
                f64::from(p[3]),
                g,
                g * g,
            ];
            for (l, o) in line.iter_mut().zip(own) {
                *l += o;
            }
            let up = sum[y * wide + x + 1];
            sum[(y + 1) * wide + x + 1] = std::array::from_fn(|i| up[i] + line[i]);
        }
    }
    let mean = |x0: i32, y0: i32, x1: i32, y1: i32| -> ([f64; 6], f64) {
        let n = f64::from((x1 - x0) * (y1 - y0));
        let cut = |v: i32, m: i32| v.clamp(0, m) as usize;
        let (x0, x1) = (cut(x0, w), cut(x1, w));
        let (y0, y1) = (cut(y0, h), cut(y1, h));
        let s = |x: usize, y: usize| sum[y * wide + x];
        let (a, b, c, d) = (s(x1, y1), s(x0, y1), s(x1, y0), s(x0, y0));
        let m: [f64; 6] = std::array::from_fn(|i| (a[i] - b[i] - c[i] + d[i]) / n);
        (m, m[5] - m[4] * m[4])
    };
    for y in 0..h {
        for x in 0..w {
            let list = [
                mean(x - r, y - r, x + 1, y + 1),
                mean(x, y - r, x + r + 1, y + 1),
                mean(x - r, y, x + 1, y + r + 1),
                mean(x, y, x + r + 1, y + r + 1),
            ];
            let mut best = list[0];
            for q in &list[1..] {
                if q.1 < best.1 - 1e-9 {
                    best = *q;
                }
            }
            buf.px[(y * w + x) as usize] = std::array::from_fn(|i| best.0[i].max(0.) as f32);
        }
    }
}
/// Pontos de tinta que crescem com o escuro. O centro de cada ponto fica em uma grade girada.
fn halftone(buf: &mut Buf, e: &Effect, soft: &[Px]) {
    let area = buf.area;
    let soft = View {
        px: soft,
        w: area.w(),
        h: area.h(),
    };
    let (size, many) = (e.v[0], e.v[2] > 0.5);
    let (ink, paper) = (color(e.colors[0]), color(e.colors[1]));
    let dot = |x: f32, y: f32, turn: f32, channel: Option<usize>| -> f32 {
        let (s, c) = turn.to_radians().sin_cos();
        let (u, v) = ((x * c + y * s) / size, (y * c - x * s) / size);
        let mut cover = 0_f32;
        // Um ponto grande invade a casa do vizinho.
        for (i, j) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
            let (a, b) = ((u - 0.5).floor() + i + 0.5, (v - 0.5).floor() + j + 0.5);
            let (cx, cy) = ((a * c - b * s) * size, (a * s + b * c) * size);
            let p = soft.between(cx - area.x0 as f32 - 0.5, cy - area.y0 as f32 - 0.5);
            let rgb = clear(p);
            let dark = match channel {
                _ if p[3] <= 0. => 0.,
                None => 1. - luma(rgb),
                Some(3) => 1. - rgb[0].max(rgb[1]).max(rgb[2]),
                Some(i) => {
                    let k = 1. - rgb[0].max(rgb[1]).max(rgb[2]);
                    ((1. - rgb[i] - k) / (1. - k).max(0.001)).clamp(0., 1.)
                }
            };
            let r = (dark / std::f32::consts::PI).sqrt() * size * 1.12;
            let far = (x - cx).hypot(y - cy);
            cover = cover.max((r + 0.5 - far).clamp(0., 1.));
        }
        cover
    };
    let w = area.w();
    for (i, p) in buf.px.iter_mut().enumerate() {
        let a = p[3];
        if a <= 0. {
            continue;
        }
        let x = (i as i32 % w + area.x0) as f32 + 0.5;
        let y = (i as i32 / w + area.y0) as f32 + 0.5;
        if many {
            // Ângulos usuais de ciano, magenta, amarelo e preto.
            let k = [15., 75., 0., 45.].map(|t| t + e.v[1] - 45.);
            let ink = [0, 1, 2, 3].map(|c| dot(x, y, k[c], Some(c)));
            let own = |c: usize| (1. - ink[c]) * (1. - ink[3]) * a;
            *p = [own(0), own(1), own(2), a];
        } else {
            *p = tint(ink, paper, dot(x, y, e.v[1], None), a);
        }
    }
}
/// Estampa que se repete na folha, de 0 a 1 e sem multiplicar pela transparência.
pub fn pattern(e: &Effect, area: Area) -> impl Iterator<Item = Px> + use<'_> {
    let (size, full) = (e.v[1], e.v[3] / 100.);
    let (s, c) = e.v[2].to_radians().sin_cos();
    let kind = e.v[0].round() as i32;
    let (one, two) = (color(e.colors[0]), color(e.colors[1]));
    let soft = move |d: f32| (d * size + 0.5).clamp(0., 1.);
    (area.y0..area.y1).flat_map(move |y| {
        (area.x0..area.x1).map(move |x| {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let (u, v) = ((x * c + y * s) / size, (y * c - x * s) / size);
            // Distância até o meio da casa, de 0 a 0,5.
            let to = |v: f32| (v - v.floor() - 0.5).abs();
            let k = match kind {
                0 => soft(full / 2. - to(u)),
                1 => soft((full / std::f32::consts::PI).sqrt() - to(u).hypot(to(v))),
                2 => {
                    let (a, b) = (soft(0.25 - to(u)), soft(0.25 - to(v)));
                    a * b + (1. - a) * (1. - b)
                }
                3 => {
                    let line = 0.5 - full / 4.;
                    soft(to(u) - line).max(soft(to(v) - line))
                }
                _ => {
                    let zig = v + (to(u) - 0.25) * 1.2;
                    soft(full / 2. - to(zig))
                }
            };
            let a = one.1 * k + two.1 * (1. - k);
            let mix = |i: usize| {
                (one.0[i] * one.1 * k + two.0[i] * two.1 * (1. - k)) / a.max(1e-6)
            };
            [mix(0), mix(1), mix(2), a]
        })
    })
}
/// Rastro da forma em uma direção.
pub fn trail(alpha: &[f32], area: Area, v: &[f32]) -> Vec<f32> {
    let (w, h) = (area.w(), area.h());
    let (s, c) = v[0].to_radians().sin_cos();
    let n = v[1].round() as i32;
    let fade = v[2] / 100.;
    let at = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= w || y >= h {
            0.
        } else {
            alpha[(y * w + x) as usize]
        }
    };
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let mut most = 0_f32;
            for i in 0..=n {
                let k = 1. - fade * i as f32 / n.max(1) as f32;
                if k <= most {
                    break;
                }
                let d = i as f32;
                let q = at(
                    x - (c * d).round() as i32,
                    y - (s * d).round() as i32,
                );
                most = most.max(q * k);
            }
            most
        })
        .collect()
}
