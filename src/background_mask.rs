// SPDX-License-Identifier: GPL-3.0-or-later
//! Cálculo do recorte: separa a figura do fundo, sem interface.
//!
//! O automático tem duas partidas. Em foto, a rede neural de `background_net.rs` diz
//! onde está a figura. Em arte ou cor lisa, as bordas da imagem dão o modelo de cor do
//! fundo, como no GrabCut. Daí em diante o caminho é um só: um corte mínimo decide cada
//! ponto em resolução reduzida e a transparência das beiradas sai de amostras de cor na
//! resolução original.
use super::color::{Lab, Mixture, cluster, lab, nearest, percentile, square};
use super::flow::Flow;
pub use super::matte::matte;
use super::net::Prior;
use image::RgbaImage;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// Andamento e cancelamento de um cálculo em segundo plano.
#[derive(Default)]
pub struct Watch {
    pub cancel: AtomicBool,
    progress: AtomicU32,
    /// Começo e tamanho da fase atual, em milésimos do total.
    phase: [AtomicU32; 2],
}
impl Watch {
    /// Os próximos passos vão de `from` a `to` no andamento total.
    pub fn phase(&self, from: f32, to: f32) {
        self.phase[0].store((from * 1000.) as u32, Relaxed);
        self.phase[1].store(((to - from) * 1000.) as u32, Relaxed);
    }
    /// Registra o andamento. Devolve `None` quando o cálculo foi cancelado.
    pub fn step(&self, progress: f32) -> Option<()> {
        let [from, size] = [0, 1].map(|i| self.phase[i].load(Relaxed) as f32);
        let size = if size == 0. { 1000. } else { size };
        self.progress
            .store((from + progress * size) as u32, Relaxed);
        (!self.cancel.load(Relaxed)).then_some(())
    }
    pub fn progress(&self) -> f32 {
        self.progress.load(Relaxed) as f32 / 1000.
    }
}

/// Divide as linhas de `out` entre os núcleos disponíveis.
pub fn rows<T: Send>(out: &mut [T], width: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let height = out.len() / width.max(1);
    let threads = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 8);
    if height == 0 {
        return;
    }
    let share = height.div_ceil(threads);
    std::thread::scope(|scope| {
        for (part, chunk) in out.chunks_mut(share * width).enumerate() {
            let f = &f;
            scope.spawn(move || {
                for (i, row) in chunk.chunks_mut(width).enumerate() {
                    f(part * share + i, row);
                }
            });
        }
    });
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// Pontos em pixels da imagem.
    pub points: Vec<[f32; 2]>,
    pub radius: f32,
    pub hardness: f32,
    pub keep: bool,
}
impl Stroke {
    /// Chama `f` com o índice e a força (0 a 1) de cada pixel tocado.
    pub fn cover(&self, w: usize, h: usize, mut f: impl FnMut(usize, f32)) {
        let r = self.radius.max(0.5);
        let lone = [self.points[0], self.points[0]];
        let segments: Vec<&[[f32; 2]]> = if self.points.len() > 1 {
            self.points.windows(2).collect()
        } else {
            vec![&lone]
        };
        let limit = |v: f32, size: usize| (v.max(0.) as usize).min(size);
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in &self.points {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let (x0, x1) = (limit(lo[0] - r - 1., w), limit(hi[0] + r + 2., w));
        let (y0, y1) = (limit(lo[1] - r - 1., h), limit(hi[1] + r + 2., h));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let width = x1 - x0;
        let mut near = vec![f32::MAX; width];
        for y in y0..y1 {
            near.fill(f32::MAX);
            let cy = y as f32 + 0.5;
            for s in &segments {
                let ([ax, ay], [bx, by]) = (s[0], s[1]);
                if cy < ay.min(by) - r - 1. || cy > ay.max(by) + r + 1. {
                    continue;
                }
                let (dx, dy) = (bx - ax, by - ay);
                let len = (dx * dx + dy * dy).max(1e-9);
                let from = limit(ax.min(bx) - r - 1., w).max(x0);
                let to = limit(ax.max(bx) + r + 2., w).min(x1);
                for x in from..to {
                    let cx = x as f32 + 0.5;
                    let t = (((cx - ax) * dx + (cy - ay) * dy) / len).clamp(0., 1.);
                    let (ex, ey) = (cx - ax - t * dx, cy - ay - t * dy);
                    let d = ex * ex + ey * ey;
                    near[x - x0] = near[x - x0].min(d);
                }
            }
            for (i, &d) in near.iter().enumerate() {
                if d == f32::MAX {
                    continue;
                }
                let d = d.sqrt();
                // Mesmo o pincel mais duro tem um pixel de transição.
                let soft = ((1. - self.hardness) * r).max(1.);
                let v = ((r + 0.5 - d) / soft).clamp(0., 1.);
                if v > 0. {
                    f(y * w + x0 + i, v * v * (3. - 2. * v));
                }
            }
        }
    }
}

/// O que o automático precisa saber além da foto.
#[derive(Clone, Debug, PartialEq)]
pub struct Hints {
    /// Desenho ou fundo de cor lisa: parte das cores da moldura, sem a rede neural.
    pub art: bool,
    /// De -1 (remove menos) a 1 (remove mais).
    pub strength: f32,
    /// Faixa maior nas beiradas, para cabelo e pelo.
    pub fine: bool,
    /// Área do objeto em pixels: esquerda, topo, direita e base.
    pub area: Option<[f32; 4]>,
    pub strokes: Vec<Stroke>,
    /// O fundo que aparece dentro de um desenho ou logotipo.
    pub gaps: super::flat::Gaps,
}
impl Default for Hints {
    fn default() -> Self {
        Self {
            art: false,
            strength: 0.,
            fine: false,
            area: None,
            strokes: vec![],
            gaps: Default::default(),
        }
    }
}

const FREE: u8 = 0;
const KEEP: u8 = 1;
const DROP: u8 = 2;
/// Quanto a linha da rede pode estar fora do lugar, em pontos do nível menor.
const NET_BLUR: usize = 2;

/// Cópia reduzida da foto com as marcações fixas.
struct Level {
    w: usize,
    h: usize,
    lab: Vec<Lab>,
    fixed: Vec<u8>,
}
impl Level {
    fn new(photo: &RgbaImage, side: u32, hints: &Hints) -> Self {
        let (pw, ph) = photo.dimensions();
        let k = (side as f32 / pw.max(ph) as f32).min(1.);
        let size = |v: u32| ((v as f32 * k).round() as u32).clamp(1, v);
        let (w, h) = (size(pw), size(ph));
        let small = if (w, h) == (pw, ph) {
            photo.clone()
        } else {
            image::imageops::thumbnail(photo, w, h)
        };
        let lab_values = small.pixels().map(|p| lab([p[0], p[1], p[2]])).collect();
        let (w, h) = (w as usize, h as usize);
        let mut fixed: Vec<u8> = small
            .pixels()
            .map(|p| if p[3] < 24 { DROP } else { FREE })
            .collect();
        if let Some(a) = hints.area {
            for (i, v) in fixed.iter_mut().enumerate() {
                let x = ((i % w) as f32 + 0.5) * pw as f32 / w as f32;
                let y = ((i / w) as f32 + 0.5) * ph as f32 / h as f32;
                if x < a[0] || x > a[2] || y < a[1] || y > a[3] {
                    *v = DROP;
                }
            }
        }
        let (kx, ky) = (w as f32 / pw as f32, h as f32 / ph as f32);
        for s in &hints.strokes {
            let small = Stroke {
                points: s.points.iter().map(|p| [p[0] * kx, p[1] * ky]).collect(),
                radius: (s.radius * kx * 0.85).max(0.7),
                ..s.clone()
            };
            small.cover(w, h, |i, v| {
                if v > 0.5 {
                    fixed[i] = if s.keep { KEEP } else { DROP };
                }
            });
        }
        Self {
            w,
            h,
            lab: lab_values,
            fixed,
        }
    }
}

/// Superfície de segundo grau ajustada às cores da moldura: segue degradê e luz de
/// estúdio. Devolve a diferença de cada ponto, ou `None` se o fundo não for assim.
fn backdrop(level: &Level, frame: &[usize]) -> Option<Vec<f32>> {
    let (w, h) = (level.w, level.h);
    let terms = |i: usize| {
        let x = (i % w) as f64 / w as f64 * 2. - 1.;
        let y = (i / w) as f64 / h as f64 * 2. - 1.;
        [1., x, y, x * x, x * y, y * y]
    };
    let edge: Vec<usize> = (0..w * h).filter(|i| frame[*i] != usize::MAX).collect();
    let mut used = edge.clone();
    let mut plane = [[0f64; 6]; 3];
    let miss = |plane: &[[f64; 6]; 3], i: usize| {
        let t = terms(i);
        let guess: Lab =
            std::array::from_fn(|c| (0..6).map(|k| plane[c][k] * t[k]).sum::<f64>() as f32);
        square(guess, level.lab[i]).sqrt()
    };
    for round in 0..6 {
        // Mínimos quadrados: seis incógnitas e três canais, por eliminação.
        let mut m = [[0f64; 9]; 6];
        for &i in &used {
            let t = terms(i);
            for a in 0..6 {
                for b in 0..6 {
                    m[a][b] += t[a] * t[b];
                }
                for c in 0..3 {
                    m[a][6 + c] += t[a] * f64::from(level.lab[i][c]);
                }
            }
        }
        for a in 0..6 {
            m[a][a] += 1e-3 * used.len() as f64;
            let pivot = m[a];
            for (b, row) in m.iter_mut().enumerate() {
                if a != b {
                    let k = row[a] / pivot[a];
                    for (v, p) in row.iter_mut().zip(&pivot) {
                        *v -= k * p;
                    }
                }
            }
        }
        plane = std::array::from_fn(|c| std::array::from_fn(|k| m[k][6 + c] / m[k][k]));
        // A cada volta descarta o que não é fundo, como a base de um retrato.
        let limit = [12., 9., 7., 6., 5., 5.][round];
        used = edge
            .iter()
            .copied()
            .filter(|i| miss(&plane, *i) < limit)
            .collect();
        if used.len() * 10 < edge.len() * 6 {
            return None;
        }
    }
    let noise = used.iter().map(|i| miss(&plane, *i)).sum::<f32>() / used.len() as f32;
    Some((0..w * h).map(|i| miss(&plane, i) / (noise + 2.)).collect())
}

/// Quanto cada ponto destoa do que toca a borda da foto, de 0 a 1. O segundo valor
/// olha só a cor, sem contar o caminho até a borda.
fn saliency(level: &Level) -> Vec<[f32; 2]> {
    let (w, h) = (level.w, level.h);
    let n = w * h;
    let clear = |i: usize| level.fixed[i] == DROP;
    let depth = (w.max(h) / 90).max(1);
    // Moldura: pontos perto do limite da foto ou de uma parte já transparente.
    let mut frame = vec![usize::MAX; n];
    let (cx, cy) = (w as f32 / 2., h as f32 / 2.);
    const BINS: usize = 36;
    let bin = |x: usize, y: usize| {
        let (dx, dy) = ((x as f32 - cx) / cx, (y as f32 - cy) / cy);
        ((dy.atan2(dx) / std::f32::consts::TAU + 0.5) * BINS as f32) as usize % BINS
    };
    let outside = |x: isize, y: isize| {
        x < 0 || y < 0 || x >= w as isize || y >= h as isize || clear(y as usize * w + x as usize)
    };
    let mut samples = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let d = depth as isize;
            let (sx, sy) = (x as isize, y as isize);
            if !clear(i)
                && [(d, 0), (-d, 0), (0, d), (0, -d)]
                    .iter()
                    .any(|(a, b)| outside(sx + a, sy + b))
            {
                frame[i] = bin(x, y);
                samples.push((level.lab[i], 1.));
            }
        }
    }
    if samples.is_empty() {
        return vec![[1.; 2]; n];
    }
    let centers = cluster(&samples, 9);
    let mut table = vec![[0f32; BINS]; centers.len()];
    let mut spread = vec![[0f32; 2]; centers.len()];
    let mut total = [0f32; BINS];
    for i in 0..n {
        if frame[i] != usize::MAX {
            let k = nearest(&centers, level.lab[i]);
            table[k][frame[i]] += 1.;
            total[frame[i]] += 1.;
            spread[k][0] += square(centers[k], level.lab[i]);
            spread[k][1] += 1.;
        }
    }
    // Cor que aparece em poucos trechos da moldura pode ser a própria figura cortada.
    let rare: Vec<f32> = table
        .iter()
        .map(|bins| {
            let cover: f32 = bins
                .iter()
                .zip(&total)
                .enumerate()
                .map(|(i, (v, t))| {
                    let below = (BINS * 5 / 8..BINS * 7 / 8).contains(&i);
                    (v / t.max(1.) * 2.5).min(1.) * if below { 0.35 } else { 1. }
                })
                .sum();
            (1. - cover / 7.).clamp(0., 1.)
        })
        .collect();
    let scale: Vec<f32> = spread
        .iter()
        .map(|s| (s[0] / s[1].max(1.)).sqrt() + 2.5)
        .collect();
    // Distância de barreira: quanto a cor precisa mudar no caminho até a moldura.
    let mut barrier = vec![0f32; n];
    for channel in 0..3 {
        let value: Vec<f32> = level.lab.iter().map(|c| c[channel]).collect();
        let mut state: Vec<[f32; 3]> = (0..n)
            .map(|i| {
                let v = value[i];
                if clear(i) {
                    [0., v, v]
                } else if frame[i] != usize::MAX {
                    let k = nearest(&centers, level.lab[i]);
                    [rare[k] * 14., v, v]
                } else {
                    [f32::MAX, v, v]
                }
            })
            .collect();
        // Guarda [custo, mínimo, máximo]; o custo inicial da moldura vai junto.
        let visit = |state: &mut [[f32; 3]], i: usize, j: usize| {
            let [c, lo, hi] = state[j];
            if c == f32::MAX {
                return;
            }
            let start = c - (hi - lo);
            let (lo, hi) = (lo.min(value[i]), hi.max(value[i]));
            let next = start + hi - lo;
            if next < state[i][0] {
                state[i] = [next, lo, hi];
            }
        };
        for pass in 0..4 {
            for a in 0..n {
                let i = if pass % 2 == 0 { a } else { n - 1 - a };
                let (x, y) = (i % w, i / w);
                if pass % 2 == 0 {
                    if x > 0 {
                        visit(&mut state, i, i - 1);
                    }
                    if y > 0 {
                        visit(&mut state, i, i - w);
                    }
                } else {
                    if x + 1 < w {
                        visit(&mut state, i, i + 1);
                    }
                    if y + 1 < h {
                        visit(&mut state, i, i + w);
                    }
                }
            }
        }
        let weight = [0.7, 1.6, 1.6][channel];
        for (b, s) in barrier.iter_mut().zip(&state) {
            *b += s[0] * weight;
        }
    }
    let mut odd: Vec<f32> = level
        .lab
        .iter()
        .map(|c| {
            centers
                .iter()
                .enumerate()
                .map(|(k, m)| (square(*c, *m).sqrt() / scale[k]).min(8.) + rare[k] * 3.)
                .fold(f32::MAX, f32::min)
        })
        .collect();
    if let Some(smooth) = backdrop(level, &frame) {
        for (o, s) in odd.iter_mut().zip(&smooth) {
            *o = o.min((s - 0.5).max(0.));
        }
    }
    let start = (0..n)
        .map(|i| match frame[i] {
            _ if clear(i) => 0.,
            usize::MAX => f32::MAX,
            _ => rare[nearest(&centers, level.lab[i])] * 25.,
        })
        .collect();
    let path = travel(level, start, 1.2, 0.);
    let (top, high, long) = (
        percentile(&barrier, 0.97).max(6.),
        percentile(&odd, 0.97).max(1.5),
        percentile(&path, 0.9).max(8.),
    );
    (0..n)
        .map(|i| {
            if clear(i) {
                return [0.; 2];
            }
            let (dx, dy) = (
                ((i % w) as f32 - cx) / w as f32,
                ((i / w) as f32 - cy) / h as f32,
            );
            let center = (-(dx * dx + dy * dy) * 2.2).exp();
            let v = 0.3 * (barrier[i] / top).min(1.)
                + 0.35 * (odd[i] / high).min(1.)
                + 0.35 * (path[i] / long).min(1.);
            let odd = (odd[i] / high).min(1.);
            [(v * (0.35 + 0.65 * center) * 1.15).min(1.), odd]
        })
        .collect()
}
/// Fundo liso de verdade, como em desenho ou foto de produto.
fn plain_frame(level: &Level) -> bool {
    let (w, h) = (level.w, level.h);
    let edge: Vec<Lab> = (0..w)
        .flat_map(|x| [x, (h - 1) * w + x])
        .chain((0..h).flat_map(|y| [y * w, y * w + w - 1]))
        .filter(|i| level.fixed[*i] != DROP)
        .map(|i| level.lab[i])
        .collect();
    if edge.is_empty() {
        return false;
    }
    let middle: Lab =
        std::array::from_fn(|c| percentile(&edge.iter().map(|v| v[c]).collect::<Vec<_>>(), 0.5));
    let same = edge.iter().filter(|c| square(**c, middle) < 6.).count();
    same * 10 > edge.len() * 8
}
fn otsu(values: &[f32]) -> f32 {
    let mut bins = [0f64; 128];
    for v in values {
        bins[((v * 127.) as usize).min(127)] += 1.;
    }
    let total: f64 = bins.iter().sum();
    let sum: f64 = bins.iter().enumerate().map(|(i, v)| i as f64 * v).sum();
    let (mut count, mut part, mut best) = (0., 0., (0., 0));
    for (i, v) in bins.iter().enumerate() {
        count += v;
        part += i as f64 * v;
        if count == 0. || count == total {
            continue;
        }
        let gap = part / count - (sum - part) / (total - count);
        let score = count * (total - count) * gap * gap;
        if score > best.0 {
            best = (score, i);
        }
    }
    (best.1 as f32 + 0.5) / 127.
}
/// Soma das mudanças de cor no caminho mais curto até os pontos de custo conhecido.
/// Passos menores que `slack` não contam, então um degradê suave custa quase nada.
fn travel(level: &Level, mut dist: Vec<f32>, slack: f32, per_pixel: f32) -> Vec<f32> {
    let (w, h) = (level.w, level.h);
    for pass in 0..6 {
        for a in 0..w * h {
            let i = if pass % 2 == 0 { a } else { w * h - 1 - a };
            let (x, y) = (i % w, i / w);
            let mut relax = |j: usize| {
                if dist[j] < f32::MAX {
                    let change = square(level.lab[i], level.lab[j]).sqrt();
                    let d = dist[j] + (change - slack).max(0.) + per_pixel;
                    dist[i] = dist[i].min(d);
                }
            };
            if pass % 2 == 0 {
                if x > 0 {
                    relax(i - 1);
                }
                if y > 0 {
                    relax(i - w);
                }
            } else {
                if x + 1 < w {
                    relax(i + 1);
                }
                if y + 1 < h {
                    relax(i + w);
                }
            }
        }
    }
    dist
}

/// Em quantas de oito direções existe figura, de 0 a 1. Preenche rosto e camisa que
/// repetem a cor do fundo mas ficam cercados pela figura.
fn surrounded(side: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0f32; w * h];
    for (dx, dy) in [(1isize, 0isize), (0, 1), (1, 1), (-1, 1)] {
        for turn in [1, -1] {
            let (dx, dy) = (dx * turn, dy * turn);
            // Percorre no sentido contrário ao olhar para já conhecer o vizinho.
            let mut seen = vec![0f32; w * h];
            for a in 0..w * h {
                let i = if dy > 0 || dy == 0 && dx > 0 {
                    w * h - 1 - a
                } else {
                    a
                };
                let (x, y) = ((i % w) as isize + dx, (i / w) as isize + dy);
                let next = if x < 0 || y < 0 || x >= w as isize {
                    0.
                } else if y >= h as isize {
                    // Retratos continuam para fora pela base.
                    if dx == 0 { 0.5 } else { 0. }
                } else {
                    let j = y as usize * w + x as usize;
                    if side[j] { 1. } else { seen[j] }
                };
                seen[i] = next;
                out[i] += next / 8.;
            }
        }
    }
    out
}

/// Corte mínimo com a preferência `tilt` de cada ponto (positivo favorece a figura).
fn cut(level: &Level, tilt: &[f32], smooth: f32) -> Vec<bool> {
    let (w, h) = (level.w, level.h);
    let mut flow = Flow::new(w, h);
    let mut sum = 0f64;
    let mut count = 0u32;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if x + 1 < w {
                sum += f64::from(square(level.lab[i], level.lab[i + 1]));
                count += 1;
            }
            if y + 1 < h {
                sum += f64::from(square(level.lab[i], level.lab[i + w]));
                count += 1;
            }
        }
    }
    let beta = 1. / (2. * (sum / f64::from(count.max(1))) as f32).max(1.);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            flow.terminal(
                i,
                match level.fixed[i] {
                    KEEP => 1e6,
                    DROP => -1e6,
                    _ => tilt[i],
                },
            );
            for (dir, (dx, dy)) in Flow::FORWARD.into_iter().enumerate() {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                if nx < 0 || nx >= w as isize || ny >= h as isize {
                    continue;
                }
                let j = ny as usize * w + nx as usize;
                let far = if dx != 0 && dy != 0 { 0.707 } else { 1. };
                let e = (-beta * square(level.lab[i], level.lab[j])).exp();
                flow.link(i, dir, smooth * far * (e * 0.95 + 0.05));
            }
        }
    }
    flow.solve();
    (0..w * h).map(|i| flow.source_side(i)).collect()
}

fn blur_channels<const N: usize>(data: &mut Vec<[f32; N]>, w: usize, h: usize, radius: usize) {
    for _ in 0..2 {
        // Uma passada horizontal e transposta, duas vezes.
        let (mut a, mut b) = (w, h);
        for _ in 0..2 {
            let mut out = vec![[0f32; N]; data.len()];
            let size = 1. / (2 * radius + 1) as f32;
            for y in 0..b {
                let row = &data[y * a..(y + 1) * a];
                let mut sum = [0f32; N];
                for k in 0..=2 * radius {
                    let v = row[k.saturating_sub(radius).min(a - 1)];
                    for i in 0..N {
                        sum[i] += v[i];
                    }
                }
                for x in 0..a {
                    out[x * b + y] = sum.map(|v| v * size);
                    let add = row[(x + radius + 1).min(a - 1)];
                    let sub = row[x.saturating_sub(radius)];
                    for i in 0..N {
                        sum[i] += add[i] - sub[i];
                    }
                }
            }
            *data = out;
            std::mem::swap(&mut a, &mut b);
        }
    }
}

/// Preferência de cada ponto pela cor média da figura e do fundo ao redor dele.
fn neighbourhood(level: &Level, side: &[bool], radius: usize) -> Vec<f32> {
    let (w, h) = (level.w, level.h);
    let gather = |want: bool| {
        let mut data: Vec<[f32; 5]> = level
            .lab
            .iter()
            .zip(side)
            .zip(&level.fixed)
            .map(|((c, s), f)| {
                // Pontos já transparentes não têm cor que preste.
                if *s == want && (want || *f != DROP) {
                    [
                        c[0],
                        c[1],
                        c[2],
                        c[0] * c[0] + c[1] * c[1] + c[2] * c[2],
                        1.,
                    ]
                } else {
                    [0.; 5]
                }
            })
            .collect();
        blur_channels(&mut data, w, h, radius);
        data
    };
    let (front, back) = (gather(true), gather(false));
    level
        .lab
        .iter()
        .zip(front.iter().zip(&back))
        .map(|(c, (f, b))| {
            if f[4] < 0.02 || b[4] < 0.02 {
                return 0.;
            }
            let cost = |s: &[f32; 5]| {
                let m = [s[0] / s[4], s[1] / s[4], s[2] / s[4]];
                let var = (s[3] / s[4] - m.iter().map(|v| v * v).sum::<f32>()).max(0.) + 6.;
                0.5 * square(*c, m) / var * 3. + 1.5 * var.ln()
            };
            (cost(b) - cost(f)).clamp(-6., 6.)
        })
        .collect()
}

/// Desenho ou logotipo em fundo liso: a moldura tem uma cor só e a figura é feita de
/// áreas chapadas. Aí as cores resolvem melhor que a rede neural.
pub fn flat_art(photo: &RgbaImage) -> bool {
    let level = Level::new(photo, 360, &Hints::default());
    if !plain_frame(&level) {
        return false;
    }
    let (w, h) = (level.w, level.h);
    let corner = level.lab[0];
    let (mut flat, mut all) = (0, 0);
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let i = y * w + x;
            let me = level.lab[i];
            if square(me, corner) < 100. {
                continue;
            }
            all += 1;
            let same = |j: usize| square(me, level.lab[j]) < 0.6;
            flat += usize::from(same(i + 1) && same(i + w));
        }
    }
    flat * 2 > all
}

/// O que se sabe de cada ponto antes do corte.
struct Start {
    /// Chance de ser figura, de 0 a 1.
    prior: Vec<f32>,
    /// Quanto a cor destoa da moldura, de 0 a 1.
    odd: Vec<f32>,
    /// Detalhe claro dentro da figura, que não pode virar furo.
    detail: Vec<bool>,
    /// Valor de `prior` que separa figura e fundo.
    line: f32,
}
/// Partida pelas cores da moldura.
fn from_colors(level: &Level, hints: &Hints) -> Start {
    let (mut prior, odd): (Vec<f32>, Vec<f32>) =
        saliency(level).into_iter().map(|[a, b]| (a, b)).unzip();
    // Pedaços internos com a mesma cor da moldura. Grande é vão por onde se vê o fundo;
    // pequeno costuma ser detalhe claro da figura, como um olho ou um botão.
    let mut calm: Vec<[f32; 1]> = odd.iter().map(|v| [*v]).collect();
    blur_channels(&mut calm, level.w, level.h, 2);
    let alike: Vec<bool> = calm.iter().map(|v| v[0] < 0.16).collect();
    let (label, sizes) = patches(&alike, level.w, true);
    let plain = plain_frame(level);
    let area = prior.len() as u32;
    let mut detail = vec![false; prior.len()];
    for (i, l) in label.iter().enumerate() {
        let size = sizes[*l as usize];
        if *l != 0 && size > area / 60 {
            prior[i] *= 0.3;
        } else {
            detail[i] = plain && *l != 0 && size < area / 120;
        }
    }
    if hints.area.is_some() {
        // A área marcada já diz onde procurar.
        for (p, f) in prior.iter_mut().zip(&level.fixed) {
            *p = if *f == DROP { 0. } else { 0.35 + 0.65 * *p };
        }
    }
    let line = if hints.area.is_some() {
        0.36
    } else {
        otsu(&prior).clamp(0.12, 0.6)
    };
    Start {
        prior,
        odd,
        detail,
        line,
    }
}
/// Certeza da rede em cada ponto: 1 é figura, -1 é fundo, 0 é dúvida.
///
/// Perto da divisa a certeza cai, porque a linha da rede pode estar alguns pontos fora:
/// ali quem decide é a cor.
fn certainty(map: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let mut wide: Vec<[f32; 1]> = map.iter().map(|v| [*v]).collect();
    blur_channels(&mut wide, w, h, radius);
    map.iter()
        .zip(&wide)
        .map(|(near, far)| {
            let p = ((near + far[0]) / 2.).clamp(0.01, 0.99);
            ((p / (1. - p)).ln() / 3.).clamp(-1., 1.)
        })
        .collect()
}

/// Separa a figura do fundo. Devolve a opacidade de 0 a 255 na resolução original.
///
/// `seen` é o mapa da rede neural. Sem ele, a partida são as cores da moldura.
pub fn automatic(
    photo: &RgbaImage,
    seen: Option<&Prior>,
    hints: &Hints,
    watch: &Watch,
) -> Option<Vec<u8>> {
    let (pw, ph) = (photo.width() as usize, photo.height() as usize);
    let level = Level::new(photo, 360, hints);
    watch.step(0.08)?;
    if already_clear(photo) && hints.strokes.is_empty() && hints.area.is_none() {
        return Some(vec![255; pw * ph]);
    }
    let net = |level: &Level| seen.map(|s| s.at(photo.dimensions(), level.w, level.h));
    let Start {
        mut prior,
        odd,
        detail,
        line,
    } = match net(&level) {
        Some(prior) => Start {
            odd: vec![0.; prior.len()],
            detail: vec![false; prior.len()],
            prior,
            line: 0.5,
        },
        None => from_colors(&level, hints),
    };
    // Força dos traços em cada ponto: 1 para manter, -1 para apagar, 0 longe deles.
    let mut order = vec![0f32; prior.len()];
    if !hints.strokes.is_empty() {
        let from = |kind: u8| {
            let known = |&f: &u8| if f == kind { 0. } else { f32::MAX };
            let start = level.fixed.iter().map(known).collect();
            // Com a rede, a marca é só um acerto: alcança menos em áreas lisas.
            let reach = if seen.is_some() { 70. } else { 30. };
            travel(&level, start, 1., reach / level.w.max(level.h) as f32)
        };
        let (keep, drop) = (from(KEEP), from(DROP));
        for (i, p) in prior.iter_mut().enumerate() {
            let near = |d: f32| (1. - d / 24.).max(0.);
            let shift = if keep[i] < drop[i] {
                near(keep[i])
            } else if hints.strokes.iter().any(|s| !s.keep) {
                -near(drop[i])
            } else {
                0.
            };
            order[i] = shift;
            *p = (*p + shift * if seen.is_some() { 1. } else { 0.8 }).clamp(0., 1.);
        }
    }
    let mut side: Vec<bool> = prior
        .iter()
        .zip(&level.fixed)
        .map(|(p, f)| *f != DROP && (*f == KEEP || *p > line))
        .collect();
    watch.step(0.2)?;
    let sure = match seen {
        Some(_) => certainty(&prior, level.w, level.h, NET_BLUR),
        None => vec![],
    };
    for round in 0..6 {
        let pick = |want: bool| -> Vec<(Lab, f32)> {
            (0..side.len())
                .filter(|&i| side[i] == want && (want || !transparent(&level, photo, i)))
                .map(|i| {
                    let sure = if want { prior[i] } else { 1. - prior[i] };
                    let fixed = if level.fixed[i] == FREE { 1. } else { 3. };
                    (level.lab[i], (0.15 + sure) * fixed)
                })
                .collect()
        };
        let (front, back) = (pick(true), pick(false));
        let (Some(front), Some(back)) = (Mixture::new(&front, 6), Mixture::new(&back, 6)) else {
            break;
        };
        let pull = 5.;
        let around = surrounded(&side, level.w, level.h);
        let near = match seen {
            Some(_) => neighbourhood(&level, &side, (level.w.max(level.h) / 24).max(4)),
            None => vec![],
        };
        let tilt: Vec<f32> = (0..side.len())
            .map(|i| {
                let color = (back.cost(level.lab[i]) - front.cost(level.lab[i])).clamp(-9., 9.);
                if seen.is_some() {
                    // A cor só decide onde a rede ficou em dúvida.
                    // As cores vizinhas valem mais que as da foto inteira.
                    let color = color * 0.2 + near[i] * 0.5;
                    let free = 1. - order[i].abs();
                    return color * (1. - 0.75 * sure[i].abs()) * (1. - 0.75 * order[i].abs())
                        + sure[i] * 10. * free
                        + order[i] * 10.
                        - hints.strength * 4.;
                }
                // Um furo de verdade mostra a mesma cor da moldura; um rosto, só parecida.
                let own = (prior[i] / line).min(1.).powi(2) * (odd[i] * 5. - 0.5).clamp(0., 1.);
                let mut inside = (around[i] - 0.6).max(0.) * 14. * own;
                if detail[i] && around[i] > 0.9 {
                    inside += 14.;
                }
                color * (1. - 0.75 * order[i].abs())
                    + order[i] * 8.
                    + pull * (prior[i] - line) / line.max(1. - line)
                    + inside
                    - hints.strength * 4.
            })
            .collect();
        let next = cut(&level, &tilt, if seen.is_some() { 10. } else { 22. });
        watch.step(0.25 + round as f32 * 0.05)?;
        let changed = next.iter().zip(&side).filter(|(a, b)| a != b).count();
        // Figura vazia ou foto inteira: o modelo de cor não separou nada.
        let kept = next.iter().filter(|v| **v).count();
        if kept < side.len() / 400 {
            break;
        }
        side = next;
        if changed * 1000 < side.len() {
            break;
        }
    }
    // Refaz a divisa em tamanhos maiores, só perto da linha encontrada.
    let mut size = (level.w, level.h);
    let largest = pw.max(ph) as u32;
    for (step, side_px) in [720u32, 1440].into_iter().enumerate() {
        if side_px as usize > largest as usize * 2 {
            break;
        }
        let mut next = Level::new(photo, side_px, hints);
        let old = enlarge(&side, size, (next.w, next.h));
        let near = close_to_line(&old, next.w, next.h, 7);
        let mut local = neighbourhood(&next, &old, (next.w.max(next.h) / 45).max(6));
        if let Some(map) = net(&next) {
            // Onde as cores se confundem, vale a linha da rede. O corte anterior ganha
            // dela quando discorda, por causa das marcas da pessoa.
            let sure = certainty(&map, next.w, next.h, (2 * NET_BLUR) << step);
            for ((v, s), o) in local.iter_mut().zip(&sure).zip(&old) {
                if (*s > 0.) == *o {
                    *v += s * 5.;
                }
            }
        }
        for (i, f) in next.fixed.iter_mut().enumerate() {
            if !near[i] && *f == FREE {
                *f = if old[i] { KEEP } else { DROP };
            }
        }
        side = cut(&next, &local, 14.);
        size = (next.w, next.h);
        watch.step(0.6 + step as f32 * 0.1)?;
    }
    let level = Level::new(photo, size.0.max(size.1) as u32, hints);
    crumbs(&mut side, &level.fixed, size.0);
    let ratio = pw.max(ph) as f32 / size.0.max(size.1) as f32;
    let line = soften(&side, size, (pw, ph));
    watch.step(0.8)?;
    let band = if hints.fine {
        5. * ratio + 9.
    } else {
        1.6 * ratio + 2.4
    };
    let band = band.min(40.);
    let mut out = matte(photo, &line, band, hints.fine, watch)?;
    if !hints.fine {
        // A divisa do corte pode estar um ou dois pixels fora: mede de novo a partir
        // da linha corrigida.
        out = matte(photo, &out, band, false, watch)?;
    }
    watch.step(1.)?;
    Some(out)
}
/// Marca cada ponto com o número da mancha ligada a ele e devolve o tamanho de todas.
pub fn patches(side: &[bool], width: usize, want: bool) -> (Vec<u32>, Vec<u32>) {
    let mut label = vec![0u32; side.len()];
    let mut sizes = vec![0u32];
    let mut stack = Vec::new();
    for start in 0..side.len() {
        if side[start] != want || label[start] != 0 {
            continue;
        }
        let id = sizes.len() as u32;
        let mut count = 0;
        label[start] = id;
        stack.push(start);
        while let Some(i) = stack.pop() {
            count += 1;
            let x = i % width;
            let mut go = |j: usize| {
                if side[j] == want && label[j] == 0 {
                    label[j] = id;
                    stack.push(j);
                }
            };
            if x > 0 {
                go(i - 1);
            }
            if x + 1 < width {
                go(i + 1);
            }
            if i >= width {
                go(i - width);
            }
            if i + width < side.len() {
                go(i + width);
            }
        }
        sizes.push(count);
    }
    (label, sizes)
}
/// Descarta migalhas soltas e furos minúsculos que o corte deixa pelo caminho.
fn crumbs(side: &mut [bool], fixed: &[u8], width: usize) {
    for (want, share) in [(true, 0.025), (false, 0.002)] {
        let (label, mut sizes) = patches(side, width, want);
        let top = if want {
            sizes.iter().copied().max().unwrap_or(0)
        } else {
            side.iter().filter(|v| **v).count() as u32
        };
        for (l, f) in label.iter().zip(fixed) {
            if *f == if want { KEEP } else { DROP } {
                sizes[*l as usize] = u32::MAX;
            }
        }
        for (s, l) in side.iter_mut().zip(&label) {
            if *l != 0 && (sizes[*l as usize] as f32) < top as f32 * share {
                *s = !want;
            }
        }
    }
}
fn transparent(level: &Level, photo: &RgbaImage, i: usize) -> bool {
    level.fixed[i] == DROP && {
        let x = (i % level.w) as u32 * photo.width() / level.w as u32;
        let y = (i / level.w) as u32 * photo.height() / level.h as u32;
        photo.get_pixel(x, y)[3] < 24
    }
}
/// A foto já chega recortada quando quase toda a moldura é transparente.
pub fn already_clear(photo: &RgbaImage) -> bool {
    let (w, h) = photo.dimensions();
    let edge = (0..w)
        .flat_map(|x| [(x, 0), (x, h - 1)])
        .chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]));
    let (mut clear, mut all) = (0, 0);
    for (x, y) in edge {
        all += 1;
        clear += u32::from(photo.get_pixel(x, y)[3] < 24);
    }
    clear * 10 > all * 6
}
fn enlarge(side: &[bool], (w, h): (usize, usize), (nw, nh): (usize, usize)) -> Vec<bool> {
    let line = soften(side, (w, h), (nw, nh));
    line.iter().map(|v| *v > 127).collect()
}
/// Amplia a divisa com interpolação, sem degraus.
fn soften(side: &[bool], (w, h): (usize, usize), (nw, nh): (usize, usize)) -> Vec<u8> {
    let mut data: Vec<[f32; 1]> = side.iter().map(|v| [f32::from(u8::from(*v))]).collect();
    if nw > w * 5 / 4 {
        blur_channels(&mut data, w, h, 1);
    }
    let mut out = vec![0u8; nw * nh];
    let (kx, ky) = (w as f32 / nw as f32, h as f32 / nh as f32);
    rows(&mut out, nw, |y, row| {
        let v = ((y as f32 + 0.5) * ky - 0.5).clamp(0., (h - 1) as f32);
        let (y0, fy) = (v as usize, v.fract());
        let y1 = (y0 + 1).min(h - 1);
        for (x, p) in row.iter_mut().enumerate() {
            let u = ((x as f32 + 0.5) * kx - 0.5).clamp(0., (w - 1) as f32);
            let (x0, fx) = (u as usize, u.fract());
            let x1 = (x0 + 1).min(w - 1);
            let at = |x: usize, y: usize| data[y * w + x][0];
            let top = at(x0, y0) * (1. - fx) + at(x1, y0) * fx;
            let low = at(x0, y1) * (1. - fx) + at(x1, y1) * fx;
            *p = ((top * (1. - fy) + low * fy) * 255.).round() as u8;
        }
    });
    out
}
fn close_to_line(side: &[bool], w: usize, h: usize, radius: usize) -> Vec<bool> {
    let mut data: Vec<[f32; 1]> = side.iter().map(|v| [f32::from(u8::from(*v))]).collect();
    blur_channels(&mut data, w, h, radius);
    data.iter().map(|v| v[0] > 0.001 && v[0] < 0.999).collect()
}
