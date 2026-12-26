// SPDX-License-Identifier: GPL-3.0-or-later
//! Recorte de logotipo, ícone e desenho em fundo liso, direto na resolução original.
//!
//! O fundo é uma cor conhecida (ou um degradê suave), então a transparência da beirada não
//! precisa ser adivinhada: cada ponto é uma mistura da cor do fundo com a do traço ao lado.
use super::mask::{Hints, Watch, patches, rows};
use image::RgbaImage;

/// O que fazer com o fundo que aparece dentro da figura.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Gaps {
    /// Tira o miolo das letras e mantém o detalhe claro desenhado por cima.
    #[default]
    Auto,
    Remove,
    Keep,
}

/// Cor do fundo em cada ponto: um plano para cada canal, que cobre o fundo liso e o degradê.
struct Ground {
    plane: [[f32; 3]; 3],
    noise: f32,
}
type Rgb = [f32; 3];
fn rgb(photo: &RgbaImage, i: usize) -> Rgb {
    let p = &photo.as_raw()[i * 4..];
    [0, 1, 2].map(|c| f32::from(p[c]))
}
/// Distância entre cores, com pesos perto dos do olho.
fn far(a: Rgb, b: Rgb) -> f32 {
    let d = [0, 1, 2].map(|c| a[c] - b[c]);
    let red = (a[0] + b[0]) / 510.;
    ((2. + red) * d[0] * d[0] + 4. * d[1] * d[1] + (3. - red) * d[2] * d[2]).sqrt() / 3.
}
impl Ground {
    fn at(&self, u: f32, v: f32) -> Rgb {
        self.plane.map(|p| p[0] + p[1] * u + p[2] * v)
    }
    /// Lê a moldura. `None` quando ela não é de uma cor só.
    fn find(photo: &RgbaImage, [x0, y0, x1, y1]: [usize; 4]) -> Option<Self> {
        let w = photo.width() as usize;
        let (cw, ch) = ((x1 - x0) as f32, (y1 - y0) as f32);
        let deep = ((cw.min(ch) / 200.) as usize).clamp(1, 6);
        let mut list: Vec<(f32, f32, Rgb)> = vec![];
        let mut add = |x: usize, y: usize| {
            let i = y * w + x;
            if photo.as_raw()[i * 4 + 3] > 230 {
                let at = ((x - x0) as f32 / cw - 0.5, (y - y0) as f32 / ch - 0.5);
                list.push((at.0, at.1, rgb(photo, i)));
            }
        };
        for d in 0..deep {
            for x in x0..x1 {
                add(x, y0 + d);
                add(x, y1 - 1 - d);
            }
            for y in y0 + deep..y1.saturating_sub(deep) {
                add(x0 + d, y);
                add(x1 - 1 - d, y);
            }
        }
        if list.len() < 16 {
            return None;
        }
        let middle = |v: &mut Vec<f32>| {
            let n = v.len() / 2;
            *v.select_nth_unstable_by(n, f32::total_cmp).1
        };
        let start = [0, 1, 2].map(|c| middle(&mut list.iter().map(|p| p.2[c]).collect()));
        let mut ground = Self {
            plane: start.map(|v| [v, 0., 0.]),
            noise: 0.,
        };
        // Quem destoa da moldura é a própria figura encostada na borda: fica de fora da conta.
        let mut reach = 40.;
        for _ in 0..4 {
            let mut sums = [[0f64; 3]; 3];
            let mut right = [[0f64; 3]; 3];
            for (u, v, c) in &list {
                if far(*c, ground.at(*u, *v)) > reach {
                    continue;
                }
                let row = [1., f64::from(*u), f64::from(*v)];
                for i in 0..3 {
                    for j in 0..3 {
                        sums[i][j] += row[i] * row[j];
                    }
                    for k in 0..3 {
                        right[k][i] += row[i] * f64::from(c[k]);
                    }
                }
            }
            let solved = right.map(|r| solve(sums, r));
            let [Some(a), Some(b), Some(c)] = solved else {
                break;
            };
            ground.plane = [a, b, c];
            reach = 14.;
        }
        let mut off: Vec<f32> = (list.iter())
            .map(|(u, v, c)| far(*c, ground.at(*u, *v)))
            .collect();
        let near = off.iter().filter(|d| **d < 9.).count();
        ground.noise = middle(&mut off);
        (near * 100 >= off.len() * 62 && ground.noise < 6.).then_some(ground)
    }
}
fn solve(mut m: [[f64; 3]; 3], mut r: [f64; 3]) -> Option<[f32; 3]> {
    for i in 0..3 {
        let best = (i..3).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))?;
        m.swap(i, best);
        r.swap(i, best);
        if m[i][i].abs() < 1e-9 {
            return None;
        }
        for j in 0..3 {
            if j != i {
                let k = m[j][i] / m[i][i];
                let line = m[i];
                for (v, p) in m[j].iter_mut().zip(line) {
                    *v -= k * p;
                }
                r[j] -= k * r[i];
            }
        }
    }
    Some([0, 1, 2].map(|i| (r[i] / m[i][i]) as f32))
}

/// Distância até o ponto marcado mais perto, em pixels, pelas duas passadas de costume.
fn distance_to(on: impl Fn(usize) -> bool, w: usize, h: usize) -> Vec<f32> {
    const SIDE: f32 = 1.;
    const SLANT: f32 = std::f32::consts::SQRT_2;
    let mut d: Vec<f32> = (0..w * h).map(|i| if on(i) { 0. } else { 1e9 }).collect();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut v = d[i];
            if x > 0 {
                v = v.min(d[i - 1] + SIDE);
            }
            if y > 0 {
                v = v.min(d[i - w] + SIDE);
                if x > 0 {
                    v = v.min(d[i - w - 1] + SLANT);
                }
                if x + 1 < w {
                    v = v.min(d[i - w + 1] + SLANT);
                }
            }
            d[i] = v;
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            let mut v = d[i];
            if x + 1 < w {
                v = v.min(d[i + 1] + SIDE);
            }
            if y + 1 < h {
                v = v.min(d[i + w] + SIDE);
                if x + 1 < w {
                    v = v.min(d[i + w + 1] + SLANT);
                }
                if x > 0 {
                    v = v.min(d[i + w - 1] + SLANT);
                }
            }
            d[i] = v;
        }
    }
    d
}

/// A opacidade da figura, ou `None` dentro do primeiro nível quando foi cancelado e no
/// segundo quando a moldura não é lisa e outro caminho deve tentar.
pub fn separate(photo: &RgbaImage, hints: &Hints, watch: &Watch) -> Option<Option<Vec<u8>>> {
    let (w, h) = (photo.width() as usize, photo.height() as usize);
    let clip = |v: f32, most: usize| (v.max(0.) as usize).min(most);
    let room = hints.area.map_or([0, 0, w, h], |a| {
        [
            clip(a[0], w),
            clip(a[1], h),
            clip(a[2] + 1., w),
            clip(a[3] + 1., h),
        ]
    });
    let [x0, y0, x1, y1] = room;
    if x1 < x0 + 4 || y1 < y0 + 4 {
        return Some(None);
    }
    let Some(ground) = Ground::find(photo, room) else {
        return Some(None);
    };
    watch.step(0.1)?;
    let inside = |i: usize| (x0..x1).contains(&(i % w)) && (y0..y1).contains(&(i / w));
    let back = |i: usize| {
        let u = ((i % w) as f32 - x0 as f32) / (x1 - x0) as f32 - 0.5;
        let v = ((i / w) as f32 - y0 as f32) / (y1 - y0) as f32 - 0.5;
        ground.at(u, v)
    };
    let mut off = vec![0f32; w * h];
    rows(&mut off, w, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            let i = y * w + x;
            *v = far(rgb(photo, i), back(i));
        }
    });
    watch.step(0.25)?;
    // Até aqui é fundo. O ruído de um JPEG alarga a faixa, a força da pessoa também.
    let limit = (7. + ground.noise * 3.5) * (1. + hints.strength).max(0.05);
    let clear = |i: usize| photo.as_raw()[i * 4 + 3] < 24;
    let mut like: Vec<bool> = (0..w * h).map(|i| off[i] <= limit || clear(i)).collect();
    // Riscos da pessoa: o que manter nunca é fundo, e o que apagar leva a cor inteira.
    let mut forced = vec![0u8; if hints.strokes.is_empty() { 0 } else { w * h }];
    for s in &hints.strokes {
        s.cover(w, h, |i, v| {
            if v > 0.5 {
                forced[i] = if s.keep { 1 } else { 2 };
            }
        });
    }
    let mark = |i: usize| forced.get(i).copied().unwrap_or(0);
    if forced.contains(&2) {
        let mut stack: Vec<usize> = (0..w * h).filter(|&i| mark(i) == 2 && !like[i]).collect();
        let mut seen = vec![false; w * h];
        let mut from: Vec<Rgb> = stack.iter().map(|&i| rgb(photo, i)).collect();
        for &i in &stack {
            seen[i] = true;
        }
        while let (Some(i), Some(c)) = (stack.pop(), from.pop()) {
            like[i] = true;
            let x = i % w;
            let mut go = |j: usize| {
                // Compara com a cor riscada, para não escorrer por um degradê.
                if !seen[j] && !like[j] && mark(j) != 1 && far(rgb(photo, j), c) < limit.max(10.) {
                    seen[j] = true;
                    stack.push(j);
                    from.push(c);
                }
            };
            if x > 0 {
                go(i - 1);
            }
            if x + 1 < w {
                go(i + 1);
            }
            if i >= w {
                go(i - w);
            }
            if i + w < w * h {
                go(i + w);
            }
        }
    }
    let (label, sizes) = patches(&like, w, true);
    watch.step(0.4)?;
    // Fundo de fora: as manchas que chegam à moldura.
    let mut gone = vec![false; sizes.len()];
    for x in x0..x1 {
        gone[label[y0 * w + x] as usize] = true;
        gone[label[(y1 - 1) * w + x] as usize] = true;
    }
    for y in y0..y1 {
        gone[label[y * w + x0] as usize] = true;
        gone[label[y * w + x1 - 1] as usize] = true;
    }
    gone[0] = false;
    let outer = gone.clone();
    // Vãos. No miolo de uma letra a parede em volta tem uma espessura parecida com a do vão;
    // um detalhe claro desenhado sobre um selo fica longe do fundo de fora.
    let least = ((w * h) as f32 * 2e-6).max(3.) as u32;
    if hints.gaps == Gaps::Auto {
        let wall = distance_to(|i| outer[label[i] as usize], w, h);
        let own = distance_to(|i| !like[i], w, h);
        let mut near = vec![f32::MAX; sizes.len()];
        let mut half = vec![0f32; sizes.len()];
        for (i, l) in label.iter().enumerate() {
            let l = *l as usize;
            if l != 0 && !outer[l] {
                near[l] = near[l].min(wall[i]);
                half[l] = half[l].max(own[i]);
            }
        }
        for l in 1..sizes.len() {
            let big = sizes[l] as f32 > (w * h) as f32 / 40.;
            gone[l] |= sizes[l] >= least && (near[l] < half[l] * 3.6 || big);
        }
    } else if hints.gaps == Gaps::Remove {
        for l in 1..sizes.len() {
            gone[l] |= sizes[l] >= least;
        }
    }
    for i in 0..forced.len() {
        match forced[i] {
            1 if !outer[label[i] as usize] => gone[label[i] as usize] = false,
            2 => gone[label[i] as usize] = true,
            _ => {}
        }
    }
    gone[0] = false;
    let out_at = |i: usize| !inside(i) || (gone[label[i] as usize] && mark(i) != 1);
    watch.step(0.55)?;
    // Beirada: cada ponto perto do fundo é comparado com o ponto mais fundo da figura ali.
    let depth = distance_to(out_at, w, h);
    let scale = (w.max(h) as f32 / 1200.).max(1.);
    let band = if hints.fine {
        5. * scale
    } else {
        (2.2 * scale).min(7.)
    } + 0.8;
    let reach = band.ceil() as usize + 1;
    let mut out = vec![0u8; w * h];
    rows(&mut out, w, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            let i = y * w + x;
            if depth[i] == 0. {
                continue;
            }
            *v = 255;
            if depth[i] > band || mark(i) == 1 {
                continue;
            }
            let (mut best, mut color, mut weight) = (depth[i], [0f32; 3], 0f32);
            let base = back(i);
            // A tinta mais forte da vizinhança, para quando a mais funda é só sujeira do JPEG.
            let (mut bold, mut strong) = ([0f32; 3], 0f32);
            for ny in y.saturating_sub(reach)..(y + reach + 1).min(h) {
                for nx in x.saturating_sub(reach)..(x + reach + 1).min(w) {
                    let j = ny * w + nx;
                    let d = depth[j];
                    if d == 0. {
                        continue;
                    }
                    let c = rgb(photo, j);
                    let apart = far(c, base);
                    if apart > strong {
                        (bold, strong) = (c, apart);
                    }
                    if d < best - 0.1 {
                        continue;
                    }
                    if d > best + 0.1 {
                        (best, color, weight) = (d, [0.; 3], 0.);
                    }
                    // Entre os mais fundos vale mais o que mais destoa do fundo: em um traço
                    // fino é o único que ainda guarda a cor da tinta.
                    let k = apart * apart + 1e-3;
                    for n in 0..3 {
                        color[n] += c[n] * k;
                    }
                    weight += k;
                }
            }
            if weight <= 0. {
                continue;
            }
            let mut ink = color.map(|c| c / weight);
            if far(ink, base) < limit * 2. && strong > limit * 4. {
                ink = bold;
            }
            let me = rgb(photo, i);
            let (mut top, mut low) = (0., 0.);
            for n in 0..3 {
                let axis = ink[n] - base[n];
                top += (me[n] - base[n]) * axis;
                low += axis * axis;
            }
            // Uma tinta quase da cor do fundo não diz nada sobre a mistura.
            if low.sqrt() > limit * 2. {
                let a = (top / low).clamp(0., 1.);
                *v = (a * 255.).round() as u8;
            }
        }
    });
    watch.step(0.85)?;
    // Ruído de compressão longe da figura: pontos poucos e fracos somem.
    let some: Vec<bool> = out.iter().map(|v| *v > 20).collect();
    let (label, sizes) = patches(&some, w, true);
    let mut strong = vec![0f32; sizes.len()];
    for (i, l) in label.iter().enumerate() {
        let k = &mut strong[*l as usize];
        *k = k.max(off[i]).max(if mark(i) == 1 { 1e9 } else { 0. });
    }
    let few = (least * 4) as f32;
    for (v, l) in out.iter_mut().zip(&label) {
        let l = *l as usize;
        if l == 0 && *v <= 20 {
            // Fora de qualquer mancha só resta poeira quase transparente.
            *v = if *v < 6 { 0 } else { *v };
        } else if (sizes[l] as f32) < few && strong[l] < limit * 4. {
            *v = 0;
        }
    }
    watch.step(1.)?;
    Some(Some(out))
}
