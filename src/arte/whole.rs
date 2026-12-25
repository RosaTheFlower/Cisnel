// SPDX-License-Identifier: GPL-3.0-or-later
//! Filtros que precisam da camada inteira de uma vez. Eles mudam a pintura, e a prévia
//! aparece antes de aplicar.
use super::blend::luma;
use super::compose::share;
use super::effects::{Param, blur, param, pick};
use super::fill::redraw;
use super::pixels::{Area, Pixels, TILE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Twirl,
    Bulge,
    Rings,
    Polar,
    Offset,
    Kaleido,
    Spin,
    Zoom,
    Tilt,
    Crystal,
    Dots,
    Clouds,
    AutoLevels,
    AutoContrast,
    AutoColor,
    Equalize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Blur,
    Distort,
    Art,
    Color,
}
pub struct Spec {
    pub op: Op,
    pub family: Family,
    pub name: &'static str,
    pub hint: &'static str,
    pub params: &'static [Param],
}
#[rustfmt::skip]
pub static OPS: [Spec; 16] = [
    Spec { op: Op::Spin, family: Family::Blur, name: "Desfoque de giro", hint: "Como uma roda em movimento", params: &[
        param("Força", 1., 90., 12., "°")] },
    Spec { op: Op::Zoom, family: Family::Blur, name: "Desfoque de zoom", hint: "Do centro para fora", params: &[
        param("Força", 1., 100., 25., "%")] },
    Spec { op: Op::Tilt, family: Family::Blur, name: "Miniatura", hint: "Só uma faixa fica nítida", params: &[
        param("Lugar da faixa", 0., 100., 55., "%"), param("Largura da faixa", 2., 100., 22., "%"), param("Desfoque", 2., 80., 18., "px")] },
    Spec { op: Op::Twirl, family: Family::Distort, name: "Redemoinho", hint: "Torce em volta do centro", params: &[
        param("Ângulo", -720., 720., 120., "°"), param("Raio", 5., 150., 100., "%")] },
    Spec { op: Op::Bulge, family: Family::Distort, name: "Inchar ou encolher", hint: "Como uma lente no centro", params: &[
        param("Força", -100., 100., 50., "%"), param("Raio", 5., 150., 100., "%")] },
    Spec { op: Op::Rings, family: Family::Distort, name: "Ondas na água", hint: "Anéis a partir do centro", params: &[
        param("Altura", 0., 100., 12., "px"), param("Comprimento", 4., 600., 70., "px")] },
    Spec { op: Op::Polar, family: Family::Distort, name: "Coordenadas polares", hint: "Enrola a imagem em um círculo", params: &[
        pick("Sentido", 0., &["Enrolar", "Desenrolar"])] },
    Spec { op: Op::Offset, family: Family::Distort, name: "Deslocar com volta", hint: "O que sai de um lado entra no outro", params: &[
        param("Horizontal", -100., 100., 50., "%"), param("Vertical", -100., 100., 50., "%")] },
    Spec { op: Op::Kaleido, family: Family::Distort, name: "Caleidoscópio", hint: "Repete uma fatia em volta do centro", params: &[
        param("Fatias", 2., 24., 6., ""), param("Giro", 0., 360., 0., "°")] },
    Spec { op: Op::Crystal, family: Family::Art, name: "Cristais", hint: "Cacos de uma cor só", params: &[
        param("Lado", 3., 200., 24., "px")] },
    Spec { op: Op::Dots, family: Family::Art, name: "Pontilhismo", hint: "Pinceladas redondas sobre a cor de trás", params: &[
        param("Lado", 3., 100., 14., "px")] },
    Spec { op: Op::Clouds, family: Family::Art, name: "Nuvens", hint: "Com as duas cores da barra", params: &[
        param("Tamanho", 8., 1000., 220., "px"), param("Variação", 0., 99., 1., "")] },
    Spec { op: Op::AutoLevels, family: Family::Color, name: "Níveis automáticos", hint: "Estica cada canal até o preto e o branco", params: &[] },
    Spec { op: Op::AutoContrast, family: Family::Color, name: "Contraste automático", hint: "Estica o brilho sem mudar as cores", params: &[] },
    Spec { op: Op::AutoColor, family: Family::Color, name: "Cor automática", hint: "Tira a cor que domina a foto", params: &[] },
    Spec { op: Op::Equalize, family: Family::Color, name: "Equalizar", hint: "Reparte os tons por igual", params: &[] },
];
pub fn spec(op: Op) -> &'static Spec {
    OPS.iter().find(|s| s.op == op).unwrap_or(&OPS[0])
}
fn bands(a: Area) -> Vec<Area> {
    (a.y0..a.y1)
        .step_by(TILE as usize / 4)
        .map(|y| Area::new(a.x0, y, a.x1, (y + TILE / 4).min(a.y1)))
        .collect()
}
/// Refaz cada ponto por uma conta, repartida entre os processadores.
fn paint(a: Area, dot: impl Fn(i32, i32) -> [f32; 4] + Sync) -> Pixels {
    let px = share(&bands(a), |b| {
        let mut out = Vec::with_capacity(b.len() * 4);
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                let p = dot(x, y);
                let k = 255. / p[3].max(1e-6);
                for c in &p[..3] {
                    out.push((c * k + 0.5).clamp(0., 255.) as u8);
                }
                out.push((p[3] * 255. + 0.5).clamp(0., 255.) as u8);
            }
        }
        out
    });
    Pixels::from_rgba(&px.concat(), a)
}
/// Ruído que não depende de sorteio: a mesma casa dá sempre o mesmo número, de 0 a 1.
fn dice(x: i32, y: i32, n: i32) -> f32 {
    super::effects::grain(x.wrapping_mul(7919) ^ n.wrapping_mul(104_729), y) * 0.5 + 0.5
}
fn noise(x: f32, y: f32, n: i32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * t * (t * (t * 6. - 15.) + 10.);
    let (kx, ky) = (ease(x - fx), ease(y - fy));
    let (x, y) = (fx as i32, fy as i32);
    let at = |i, j| dice(x + i, y + j, n);
    (at(0, 0) * (1. - kx) + at(1, 0) * kx) * (1. - ky)
        + (at(0, 1) * (1. - kx) + at(1, 1) * kx) * ky
}
/// `page` é a prancheta na posição da camada. `ink` e `back` são as cores da barra.
pub fn run(op: Op, v: &[f32], src: &Pixels, page: Area, ink: [u8; 4], back: [u8; 4]) -> Pixels {
    let a = match op {
        Op::Clouds => page,
        _ => match src.extent() {
            Some(a) => a,
            None => return Pixels::default(),
        },
    };
    let bytes = src.to_rgba(a);
    let old = bytes.as_chunks::<4>().0;
    let (w, h) = (f64::from(a.w()), f64::from(a.h()));
    let mid = [f64::from(a.x0) + w / 2., f64::from(a.y0) + h / 2.];
    let at = |i: usize| f64::from(v[i]);
    let round = |i: usize| w.min(h) / 2. * at(i) / 100.;
    let full = |c: [u8; 4]| {
        let k = f32::from(c[3]) / 255.;
        [0, 1, 2, 3].map(|i| if i < 3 { f32::from(c[i]) / 255. * k } else { k })
    };
    let solid = || -> Vec<[f32; 4]> { old.iter().map(|p| full(*p)).collect() };
    let dot = |x: i32, y: i32| {
        if a.has(x, y) {
            full(old[a.index(x, y)])
        } else {
            [0.; 4]
        }
    };
    match op {
        Op::Twirl => {
            let r = round(1).max(1.);
            let turn = at(0).to_radians();
            let go = |x: f64, y: f64| {
                let (dx, dy) = (x - mid[0], y - mid[1]);
                let far = dx.hypot(dy);
                if far >= r {
                    return [x, y];
                }
                let (s, c) = (turn * (1. - far / r).powi(2)).sin_cos();
                [mid[0] + dx * c + dy * s, mid[1] + dy * c - dx * s]
            };
            redraw(old, a, go, a)
        }
        Op::Bulge => {
            let r = round(1).max(1.);
            let k = 1. + at(0) / 100. * if at(0) > 0. { 1.2 } else { 0.7 };
            let go = |x: f64, y: f64| {
                let (dx, dy) = (x - mid[0], y - mid[1]);
                let far = dx.hypot(dy);
                if far >= r || far == 0. {
                    return [x, y];
                }
                let s = (far / r).powf(k) * r / far;
                [mid[0] + dx * s, mid[1] + dy * s]
            };
            redraw(old, a, go, a)
        }
        Op::Rings => {
            let go = |x: f64, y: f64| {
                let (dx, dy) = (x - mid[0], y - mid[1]);
                let far = dx.hypot(dy).max(1e-6);
                let d = (far / at(1) * std::f64::consts::TAU).sin() * at(0);
                [x + dx / far * d, y + dy / far * d]
            };
            redraw(old, a, go, a)
        }
        Op::Polar => {
            let r = w.min(h) / 2.;
            let tau = std::f64::consts::TAU;
            let left = [f64::from(a.x0), f64::from(a.y0)];
            if v[0] < 0.5 {
                let go = |x: f64, y: f64| {
                    let (dx, dy) = (x - mid[0], y - mid[1]);
                    let far = dx.hypot(dy) / r;
                    let turn = dx.atan2(-dy).rem_euclid(tau) / tau;
                    [
                        left[0] + turn * (w - 1.) + 0.5,
                        if far < 1. { left[1] + far * h } else { -1e6 },
                    ]
                };
                redraw(old, a, go, a)
            } else {
                let go = |x: f64, y: f64| {
                    let (s, c) = ((x - left[0]) / w * tau).sin_cos();
                    let far = (y - left[1]) / h * r;
                    [mid[0] + s * far, mid[1] - c * far]
                };
                redraw(old, a, go, a)
            }
        }
        Op::Offset => {
            let (dx, dy) = (
                (at(0) / 100. * w).round() as i32,
                (at(1) / 100. * h).round() as i32,
            );
            paint(a, |x, y| {
                dot(
                    (x - a.x0 - dx).rem_euclid(a.w()) + a.x0,
                    (y - a.y0 - dy).rem_euclid(a.h()) + a.y0,
                )
            })
        }
        Op::Kaleido => {
            let slice = std::f64::consts::TAU / at(0).round().max(2.);
            let start = at(1).to_radians();
            let go = |x: f64, y: f64| {
                let (dx, dy) = (x - mid[0], y - mid[1]);
                let turn = (dy.atan2(dx) - start).rem_euclid(slice);
                let turn = turn.min(slice - turn) + start;
                let far = dx.hypot(dy);
                [mid[0] + far * turn.cos(), mid[1] + far * turn.sin()]
            };
            redraw(old, a, go, a)
        }
        Op::Spin | Op::Zoom => {
            let spin = op == Op::Spin;
            paint(a, |x, y| {
                let (dx, dy) = (
                    f64::from(x) + 0.5 - mid[0],
                    f64::from(y) + 0.5 - mid[1],
                );
                let far = dx.hypot(dy);
                let long = if spin {
                    far * at(0).to_radians()
                } else {
                    far * at(0) / 100.
                };
                // Perto do centro o rastro é curto e poucas amostras bastam.
                let n = (long.ceil() as i32).clamp(1, 64);
                let mut sum = [0.; 4];
                for i in 0..n {
                    let t = (f64::from(i) + 0.5) / f64::from(n) - 0.5;
                    let (px, py) = if spin {
                        let (s, c) = (t * at(0).to_radians()).sin_cos();
                        (dx * c - dy * s, dx * s + dy * c)
                    } else {
                        let k = 1. + t * at(0) / 100.;
                        (dx * k, dy * k)
                    };
                    let p = dot((mid[0] + px).floor() as i32, (mid[1] + py).floor() as i32);
                    for c in 0..4 {
                        sum[c] += p[c];
                    }
                }
                sum.map(|v| v / n as f32)
            })
        }
        Op::Tilt => {
            let own = solid();
            let shot = |r: f32| {
                let mut s = own.clone();
                blur(&mut s, a.w() as usize, a.h() as usize, r);
                s
            };
            let list = [own.clone(), shot(v[2] / 3.), shot(v[2])];
            let (line, half) = (v[0] / 100., v[1] / 200.);
            paint(a, |x, y| {
                let t = (y - a.y0) as f32 / a.h() as f32;
                let k = (((t - line).abs() - half) / half.max(0.08)).clamp(0., 1.) * 2.;
                let i = a.index(x, y);
                let (n, m) = if k < 1. { (0, k) } else { (1, k - 1.) };
                std::array::from_fn(|c| list[n][i][c] * (1. - m) + list[n + 1][i][c] * m)
            })
        }
        Op::Crystal | Op::Dots => {
            let side = v[0].max(3.);
            let mut soft = solid();
            blur(&mut soft, a.w() as usize, a.h() as usize, side * 0.5);
            let paper = full(back);
            paint(a, |x, y| {
                let (u, w) = ((x as f32 + 0.5) / side, (y as f32 + 0.5) / side);
                let (cx, cy) = (u.floor() as i32, w.floor() as i32);
                let mut best = (f32::MAX, [0.; 2]);
                for j in -1..=1 {
                    for i in -1..=1 {
                        let (gx, gy) = (cx + i, cy + j);
                        let p = [
                            gx as f32 + dice(gx, gy, 1),
                            gy as f32 + dice(gx, gy, 2),
                        ];
                        let d = (p[0] - u).hypot(p[1] - w);
                        if d < best.0 {
                            best = (d, p);
                        }
                    }
                }
                let sx = ((best.1[0] * side) as i32).clamp(a.x0, a.x1 - 1);
                let sy = ((best.1[1] * side) as i32).clamp(a.y0, a.y1 - 1);
                let c = soft[a.index(sx, sy)];
                let own = dot(x, y)[3];
                let c = c.map(|v| v / c[3].max(1e-6));
                if op == Op::Crystal {
                    return c.map(|v| v * own);
                }
                let k = ((0.52 - best.0) * side + 0.5).clamp(0., 1.);
                std::array::from_fn(|i| (c[i] * k + paper[i] * (1. - k)) * own)
            })
        }
        Op::Clouds => {
            let (one, two) = (full(ink), full(back));
            let n = v[1].round() as i32;
            paint(a, |x, y| {
                let (mut x, mut y) = (x as f32 / v[0], y as f32 / v[0]);
                let (mut sum, mut k, mut all) = (0., 1., 0.);
                for i in 0..6 {
                    sum += noise(x, y, n * 8 + i) * k;
                    all += k;
                    k *= 0.52;
                    (x, y) = (x * 2.03 + 7.1, y * 2.03 + 3.7);
                }
                let t = ((sum / all - 0.5) * 2.1 + 0.5).clamp(0., 1.);
                std::array::from_fn(|i| two[i] + (one[i] - two[i]) * t)
            })
        }
        Op::AutoLevels | Op::AutoContrast | Op::AutoColor | Op::Equalize => {
            let t = tables(op, old);
            let mut out = bytes.clone();
            for p in out.as_chunks_mut::<4>().0 {
                if op == Op::Equalize {
                    let y = luma([p[0], p[1], p[2]].map(|c| f32::from(c) / 255.)) * 255.;
                    let k = f32::from(t[0][y as usize]) / y.max(1.);
                    for c in &mut p[..3] {
                        *c = (f32::from(*c) * k).round().min(255.) as u8;
                    }
                    continue;
                }
                for i in 0..3 {
                    p[i] = t[i][usize::from(p[i])];
                }
            }
            Pixels::from_rgba(&out, a)
        }
    }
}
/// Uma tabela de tons por canal, tirada da própria imagem.
fn tables(op: Op, px: &[[u8; 4]]) -> [[u8; 256]; 3] {
    let mut bins = [[0_f64; 256]; 4];
    for p in px {
        let k = f64::from(p[3]) / 255.;
        for i in 0..3 {
            bins[i][usize::from(p[i])] += k;
        }
        let y = luma([p[0], p[1], p[2]].map(f32::from));
        bins[3][(y as usize).min(255)] += k;
    }
    let total = bins[3].iter().sum::<f64>().max(1e-9);
    // Meio por cento de cada ponta não conta: é brilho solto ou poeira.
    let ends = |b: &[f64; 256]| {
        let cut = total * 0.005;
        let (mut up, mut down) = (0., 0.);
        let low = (0..256).position(|i| {
            up += b[i];
            up > cut
        });
        let high = (0..256).rposition(|i| {
            down += b[i];
            down > cut
        });
        let (low, high) = (low.unwrap_or(0), high.unwrap_or(255));
        (low as f64, high.max(low + 1) as f64)
    };
    let stretch = |(low, high): (f64, f64), g: f64| -> [u8; 256] {
        std::array::from_fn(|i| {
            let t = ((i as f64 - low) / (high - low)).clamp(0., 1.);
            (t.powf(g) * 255.).round() as u8
        })
    };
    match op {
        Op::AutoContrast => [stretch(ends(&bins[3]), 1.); 3],
        Op::AutoColor => {
            let list = [0, 1, 2].map(|i| ends(&bins[i]));
            // O meio de cada canal vai para o meio dos três.
            let mean = [0, 1, 2].map(|i| {
                let (low, high) = list[i];
                let sum: f64 = (bins[i].iter().enumerate())
                    .map(|(v, n)| ((v as f64 - low) / (high - low)).clamp(0., 1.) * n)
                    .sum();
                (sum / total).clamp(0.02, 0.98)
            });
            let all = mean.iter().sum::<f64>() / 3.;
            [0, 1, 2].map(|i| stretch(list[i], (all.ln() / mean[i].ln()).clamp(0.4, 2.5)))
        }
        Op::Equalize => {
            let mut sum = 0.;
            let t = std::array::from_fn(|i| {
                sum += bins[3][i];
                (sum / total * 255.).round() as u8
            });
            [t; 3]
        }
        _ => [0, 1, 2].map(|i| stretch(ends(&bins[i]), 1.)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo() -> Pixels {
        let a = Area::new(-20, 10, 180, 130);
        let px: Vec<u8> = (0..a.h())
            .flat_map(|y| (0..a.w()).map(move |x| (x, y)))
            .flat_map(|(x, y)| [60 + x as u8 / 3, 40 + y as u8, 90 + (x ^ y) as u8 / 4, 255])
            .collect();
        Pixels::from_rgba(&px, a)
    }
    #[test]
    fn every_filter_changes_the_paint_and_stays_in_place() {
        let src = photo();
        let a = src.extent().unwrap();
        let page = Area::new(0, 0, 200, 150);
        for s in &OPS {
            let v: Vec<f32> = s.params.iter().map(|p| p.start).collect();
            let out = run(s.op, &v, &src, page, [0, 0, 0, 255], [255; 4]);
            assert!(out != src, "{} não fez nada", s.name);
            let e = out.extent().unwrap();
            let room = if s.op == Op::Clouds { page } else { a };
            assert_eq!(e.union(room), room, "{} saiu do lugar", s.name);
            // Parâmetros nos extremos não derrubam nada.
            for end in [true, false] {
                let v: Vec<f32> = (s.params.iter())
                    .map(|p| if end { p.max } else { p.min })
                    .collect();
                run(s.op, &v, &src, page, [0, 0, 0, 255], [255; 4]);
            }
        }
        // Uma volta inteira volta ao começo.
        let v = [100., 0.];
        assert_eq!(run(Op::Offset, &v, &src, page, [0; 4], [0; 4]), src);
    }
    #[test]
    fn automatic_tones_reach_black_and_white() {
        let src = photo();
        let a = src.extent().unwrap();
        for op in [Op::AutoLevels, Op::AutoContrast, Op::AutoColor] {
            let out = run(op, &[], &src, a, [0; 4], [0; 4]).to_rgba(a);
            let y = |p: &[u8; 4]| luma([p[0], p[1], p[2]].map(f32::from));
            let tones: Vec<f32> = out.as_chunks::<4>().0.iter().map(y).collect();
            let low = tones.iter().copied().fold(f32::MAX, f32::min);
            let high = tones.iter().copied().fold(0., f32::max);
            assert!(low < 30. && high > 225., "{op:?} {low} {high}");
        }
    }
}
