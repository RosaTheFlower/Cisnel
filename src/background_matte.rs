// SPDX-License-Identifier: GPL-3.0-or-later
//! Transparência das beiradas e limpeza da cor do fundo que sobra nelas.
use super::mask::{Watch, rows};
use image::RgbaImage;

type Rgb = [f32; 3];

fn color(photo: &[u8], i: usize) -> Rgb {
    std::array::from_fn(|c| f32::from(photo[i * 4 + c]))
}
fn dot(a: Rgb, b: Rgb) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn minus(a: Rgb, b: Rgb) -> Rgb {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Pontos a até `band` pixels da divisa, com a distância (positiva dentro da figura).
pub struct Band {
    pub depth: Vec<f32>,
    pub list: Vec<u32>,
}
pub fn band_of(line: &[u8], w: usize, h: usize, band: f32) -> Band {
    let inside = |i: usize| line[i] > 127;
    // Páginas não tocadas destes vetores não ocupam memória.
    let mut origin = vec![0u32; w * h];
    let mut depth = vec![0f32; w * h];
    let mut list: Vec<u32> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let me = inside(i);
            if x + 1 < w && inside(i + 1) != me
                || y + 1 < h && inside(i + w) != me
                || x > 0 && inside(i - 1) != me
                || y > 0 && inside(i - w) != me
            {
                origin[i] = i as u32 + 1;
                depth[i] = if me { 0.5 } else { -0.5 };
                list.push(i as u32);
            }
        }
    }
    let mut start = 0;
    while start < list.len() {
        let end = list.len();
        for k in start..end {
            let i = list[k] as usize;
            let from = origin[i] as usize - 1;
            let (ox, oy) = ((from % w) as f32, (from / w) as f32);
            let (x, y) = (i % w, i / w);
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = ny * w + nx;
                    let me = inside(j);
                    if me != inside(from) {
                        continue;
                    }
                    let d = (nx as f32 - ox).hypot(ny as f32 - oy) + 0.5;
                    if d > band {
                        continue;
                    }
                    if origin[j] == 0 {
                        list.push(j as u32);
                    } else if depth[j].abs() <= d {
                        continue;
                    }
                    origin[j] = origin[i];
                    depth[j] = if me { d } else { -d };
                }
            }
        }
        start = end;
    }
    list.sort_unstable();
    Band { depth, list }
}

/// Troca a divisa dura de `line` por transparência medida nas cores da foto.
///
/// Cada ponto da faixa procura uma cor de figura e uma de fundo ao redor e guarda a
/// mistura que melhor explica a cor dele.
pub fn matte(
    photo: &RgbaImage,
    line: &[u8],
    band: f32,
    fine: bool,
    watch: &Watch,
) -> Option<Vec<u8>> {
    let (w, h) = (photo.width() as usize, photo.height() as usize);
    let px = photo.as_raw();
    let Band { depth, list } = band_of(line, w, h, band);
    let mut out: Vec<u8> = line
        .iter()
        .map(|v| if *v > 127 { 255 } else { 0 })
        .collect();
    watch.step(0.85)?;
    if list.is_empty() {
        return Some(out);
    }
    const RAYS: usize = 12;
    let reach = (band * 2.6).max(6.) as usize;
    // Média 3 x 3 para a amostra não depender do ruído de um pixel.
    let patch = |x: usize, y: usize, side: bool| -> Option<Rgb> {
        let mut sum = [0f32; 4];
        for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let j = ny * w + nx;
                if (line[j] > 127) == side && px[j * 4 + 3] > 200 {
                    let c = color(px, j);
                    for k in 0..3 {
                        sum[k] += c[k];
                    }
                    sum[3] += 1.;
                }
            }
        }
        (sum[3] > 0.).then(|| [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3]])
    };
    let solve = |i: usize| -> f32 {
        let (x, y) = (i % w, i / w);
        let d = depth[i];
        let me = color(px, i);
        let slope = if fine { band * 0.55 } else { band * 0.35 + 0.4 };
        let guess = (0.5 + d / (2. * slope)).clamp(0., 1.);
        let mut sets: [Vec<(Rgb, f32)>; 2] = [vec![], vec![]];
        for ray in 0..RAYS {
            let angle = (ray as f32 + (x * 7 + y * 13) as f32 % 5. / 5.) / RAYS as f32
                * std::f32::consts::TAU;
            let (dy, dx) = angle.sin_cos();
            // Melhor ponto do raio de cada lado: o primeiro certo ou o mais fundo.
            let mut best: [Option<(f32, usize, usize, f32)>; 2] = [None; 2];
            let mut sure = [false; 2];
            for step in 1..=reach {
                let (fx, fy) = (x as f32 + dx * step as f32, y as f32 + dy * step as f32);
                if fx < 0. || fy < 0. || fx > (w - 1) as f32 || fy > (h - 1) as f32 {
                    break;
                }
                let (nx, ny) = (fx.round() as usize, fy.round() as usize);
                let j = ny * w + nx;
                let side = usize::from(line[j] > 127);
                if sure[side] {
                    continue;
                }
                let deep = if depth[j] == 0. {
                    band + 1.
                } else {
                    depth[j].abs()
                };
                if depth[j] == 0. {
                    sure[side] = true;
                }
                if deep >= 1.4 && best[side].is_none_or(|b| deep > b.0) {
                    best[side] = Some((deep, nx, ny, step as f32));
                }
                if sure == [true; 2] {
                    break;
                }
            }
            for side in 0..2 {
                if let Some((_, nx, ny, far)) = best[side]
                    && let Some(c) = patch(nx, ny, side == 1)
                {
                    sets[side].push((c, far / reach as f32));
                }
            }
        }
        let [back, front] = &sets;
        if back.is_empty() || front.is_empty() {
            return guess;
        }
        let trust = if fine { 5. } else { 14. };
        let mut top = [(f32::MAX, 0f32, 0f32); 3];
        for (f, df) in front {
            for (b, db) in back {
                let axis = minus(*f, *b);
                let size = dot(axis, axis);
                let a = (dot(minus(me, *b), axis) / size.max(1.)).clamp(0., 1.);
                let miss: Rgb = std::array::from_fn(|k| me[k] - b[k] - a * axis[k]);
                let cost = dot(miss, miss).sqrt() + (df + db) * 6. + (a - guess).abs() * trust;
                let sure = size / (size + if fine { 500. } else { 900. });
                if cost < top[2].0 {
                    top[2] = (cost, a, sure);
                    top.sort_by(|a, b| a.0.total_cmp(&b.0));
                }
            }
        }
        let (mut sum, mut total, mut trust) = (0., 0., 0.);
        for (cost, a, sure) in top {
            if cost < f32::MAX {
                let m = 1. / (4. + cost);
                sum += a * m;
                trust += sure * m;
                total += m;
            }
        }
        let (a, trust) = (sum / total, trust / total);
        a * trust + guess * (1. - trust)
    };
    let mut alpha = vec![0f32; list.len()];
    let block = 512;
    rows(&mut alpha, block, |part, values| {
        if watch.cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        for (k, v) in values.iter_mut().enumerate() {
            *v = solve(list[part * block + k] as usize);
        }
    });
    // `rows` só entrega blocos cheios ou o último pedaço; nada fica de fora.
    watch.step(0.93)?;
    let mut field = depth;
    // Reaproveita o vetor: opacidade + 1 dentro da faixa, 0 fora dela.
    for (i, a) in list.iter().zip(&alpha) {
        let d = field[*i as usize].abs();
        let t = ((d / band - 0.72) / 0.28).clamp(0., 1.);
        let hard = if line[*i as usize] > 127 { 1. } else { 0. };
        field[*i as usize] = a * (1. - t) + hard * t + 1.;
    }
    let field = &field;
    let out_ref = &out;
    let mut smooth = vec![0u8; list.len()];
    rows(&mut smooth, block, |part, values| {
        for (k, v) in values.iter_mut().enumerate() {
            let i = list[part * block + k] as usize;
            let (x, y) = (i % w, i / w);
            let me = color(px, i);
            let (mut sum, mut total) = (0., 0.);
            for ny in y.saturating_sub(2)..=(y + 2).min(h - 1) {
                for nx in x.saturating_sub(2)..=(x + 2).min(w - 1) {
                    let j = ny * w + nx;
                    let a = if field[j] > 0. {
                        field[j] - 1.
                    } else {
                        f32::from(out_ref[j]) / 255.
                    };
                    let e = minus(color(px, j), me);
                    let far = (nx.abs_diff(x).pow(2) + ny.abs_diff(y).pow(2)) as f32;
                    let m = (-dot(e, e) / 700. - far / 3.).exp();
                    sum += a * m;
                    total += m;
                }
            }
            let a = sum / total;
            *v = (((a - 0.06) / 0.88).clamp(0., 1.) * 255.).round() as u8;
        }
    });
    for (i, a) in list.iter().zip(&smooth) {
        out[*i as usize] = *a;
    }
    Some(out)
}
