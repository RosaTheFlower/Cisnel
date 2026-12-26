// SPDX-License-Identifier: GPL-3.0-or-later
//! Consertos: preencher um buraco com o que há em volta, casar a cor de um carimbo com o lugar
//! e tirar olho vermelho.
//!
//! O preenchimento segue a ideia pública do PatchMatch (Barnes e outros, 2009): cada pedaço do
//! buraco procura o pedaço mais parecido fora dele, primeiro em uma cópia pequena da imagem.
use super::pixels::{Area, Pixels};

type Rgb = [f32; 3];
const HALF: i32 = 3;

struct Level {
    w: i32,
    h: i32,
    px: Vec<Rgb>,
    /// Buraco a preencher.
    hole: Vec<bool>,
    /// Transparente ou fora da imagem: não serve de fonte.
    void: Vec<bool>,
}
impl Level {
    fn i(&self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }
    fn half(&self) -> Self {
        let (w, h) = ((self.w + 1) / 2, (self.h + 1) / 2);
        let mut out = Self {
            w,
            h,
            px: vec![[0.; 3]; (w * h) as usize],
            hole: vec![false; (w * h) as usize],
            void: vec![false; (w * h) as usize],
        };
        for y in 0..h {
            for x in 0..w {
                let (mut sum, mut n, mut holes, mut voids, mut all) = ([0.; 3], 0., 0, 0, 0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (u, v) = (x * 2 + dx, y * 2 + dy);
                    if u >= self.w || v >= self.h {
                        continue;
                    }
                    let i = self.i(u, v);
                    all += 1;
                    holes += i32::from(self.hole[i]);
                    voids += i32::from(self.void[i]);
                    if !self.hole[i] && !self.void[i] {
                        for (s, v) in sum.iter_mut().zip(self.px[i]) {
                            *s += v;
                        }
                        n += 1.;
                    }
                }
                let i = (y * w + x) as usize;
                out.hole[i] = holes > 0;
                out.void[i] = voids == all;
                if n > 0. {
                    out.px[i] = sum.map(|v| v / n);
                }
            }
        }
        out
    }
    /// Um pedaço inteiro, sem buraco nem vazio, em volta deste ponto?
    fn sources(&self) -> Vec<bool> {
        let (w, h) = (self.w, self.h);
        let wide = (w + 1) as usize;
        let mut sum = vec![0_i32; wide * (h + 1) as usize];
        for y in 0..h as usize {
            let mut line = 0;
            for x in 0..w as usize {
                let i = y * w as usize + x;
                line += i32::from(self.hole[i] || self.void[i]);
                sum[(y + 1) * wide + x + 1] = sum[y * wide + x + 1] + line;
            }
        }
        let mut out = vec![false; (w * h) as usize];
        for y in HALF..h - HALF {
            for x in HALF..w - HALF {
                let s = |x: i32, y: i32| sum[y as usize * wide + x as usize];
                let bad = s(x + HALF + 1, y + HALF + 1)
                    - s(x - HALF, y + HALF + 1)
                    - s(x + HALF + 1, y - HALF)
                    + s(x - HALF, y - HALF);
                out[self.i(x, y)] = bad == 0;
            }
        }
        out
    }
}
struct Dice(u32);
impl Dice {
    fn next(&mut self, n: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 % n.max(1) as u32) as i32
    }
}
/// Quanto dois pedaços diferem. Para cedo quando já passou de `most`.
fn cost(l: &Level, [ax, ay]: [i32; 2], [bx, by]: [i32; 2], most: f32) -> f32 {
    let mut sum = 0.;
    for dy in -HALF..=HALF {
        for dx in -HALF..=HALF {
            let (x, y) = (ax + dx, ay + dy);
            if x < 0 || y < 0 || x >= l.w || y >= l.h || l.void[l.i(x, y)] {
                continue;
            }
            let (p, q) = (l.px[l.i(x, y)], l.px[l.i(bx + dx, by + dy)]);
            for c in 0..3 {
                sum += (p[c] - q[c]).powi(2);
            }
        }
        if sum >= most {
            return sum;
        }
    }
    sum
}
/// Preenche o buraco deste nível, com os pares do nível menor como ponto de partida.
fn solve(l: &mut Level, start: Option<&(Vec<[i32; 2]>, i32)>, rounds: usize) -> Vec<[i32; 2]> {
    let ok = l.sources();
    let list: Vec<[i32; 2]> = (0..l.h)
        .flat_map(|y| (0..l.w).map(move |x| [x, y]))
        .collect();
    let good: Vec<[i32; 2]> = (list.iter().copied())
        .filter(|&[x, y]| ok[l.i(x, y)])
        .collect();
    let mut dice = Dice(0x2545_F491);
    let mut near = vec![[-1; 2]; list.len()];
    if good.is_empty() {
        return near;
    }
    // Só os pedaços que tocam o buraco importam.
    let touch: Vec<[i32; 2]> = (list.iter().copied())
        .filter(|&[x, y]| {
            (-HALF..=HALF).any(|dy| {
                (-HALF..=HALF).any(|dx| {
                    let (u, v) = (x + dx, y + dy);
                    u >= 0 && v >= 0 && u < l.w && v < l.h && l.hole[l.i(u, v)]
                })
            })
        })
        .collect();
    for &[x, y] in &touch {
        let i = l.i(x, y);
        let from = start.and_then(|(n, w)| {
            let [u, v] = *n.get(((y / 2) * w + x / 2) as usize)?;
            let p = [u * 2 + x % 2, v * 2 + y % 2];
            (u >= 0 && p[0] < l.w && p[1] < l.h && ok[l.i(p[0], p[1])]).then_some(p)
        });
        near[i] = from.unwrap_or_else(|| good[dice.next(good.len() as i32) as usize]);
    }
    for round in 0..rounds {
        for pass in 0..4 {
            let back = pass % 2 == 1;
            let step = if back { 1 } else { -1 };
            let mut visit = |[x, y]: [i32; 2]| {
                let i = l.i(x, y);
                let mut best = near[i];
                let mut now = cost(l, [x, y], best, f32::MAX);
                let mut attempt = |p: [i32; 2], best: &mut [i32; 2]| {
                    if p[0] < 0 || p[1] < 0 || p[0] >= l.w || p[1] >= l.h || !ok[l.i(p[0], p[1])] {
                        return;
                    }
                    let c = cost(l, [x, y], p, now);
                    if c < now {
                        (now, *best) = (c, p);
                    }
                };
                // O vizinho já achou um bom lugar? Então o ponto ao lado dele deve servir.
                for (dx, dy) in [(step, 0), (0, step)] {
                    let (u, v) = (x + dx, y + dy);
                    if u >= 0 && v >= 0 && u < l.w && v < l.h {
                        let q = near[l.i(u, v)];
                        if q[0] >= 0 {
                            attempt([q[0] - dx, q[1] - dy], &mut best);
                        }
                    }
                }
                let mut r = l.w.max(l.h);
                while r >= 1 {
                    let p = [
                        best[0] + dice.next(2 * r + 1) - r,
                        best[1] + dice.next(2 * r + 1) - r,
                    ];
                    attempt(p, &mut best);
                    r /= 2;
                }
                near[i] = best;
            };
            if back {
                touch.iter().rev().for_each(|&p| visit(p));
            } else {
                touch.iter().for_each(|&p| visit(p));
            }
        }
        // Cada ponto do buraco junta a opinião de todos os pedaços que passam por ele.
        let mut new = l.px.clone();
        for &[x, y] in &touch {
            let i = l.i(x, y);
            if !l.hole[i] {
                continue;
            }
            let (mut sum, mut all) = ([0.; 3], 0.);
            for dy in -HALF..=HALF {
                for dx in -HALF..=HALF {
                    let (u, v) = (x + dx, y + dy);
                    if u < 0 || v < 0 || u >= l.w || v >= l.h {
                        continue;
                    }
                    let q = near[l.i(u, v)];
                    if q[0] < 0 {
                        continue;
                    }
                    let (a, b) = (q[0] - dx, q[1] - dy);
                    let c = cost(l, [u, v], q, f32::MAX);
                    let k = (-c / 0.06).exp() + 1e-6;
                    let p = l.px[l.i(a, b)];
                    for c in 0..3 {
                        sum[c] += p[c] * k;
                    }
                    all += k;
                }
            }
            // No fim fica só o melhor pedaço, para não borrar.
            new[i] = if round + 1 == rounds && start.is_some() {
                let [u, v] = near[i];
                let one = l.px[l.i(u, v)];
                std::array::from_fn(|c| one[c] * 0.6 + sum[c] / all * 0.4)
            } else {
                sum.map(|v| v / all)
            };
        }
        l.px = new;
    }
    near
}
/// Enche `hole` com pedaços da própria camada. `around` é o que pode servir de fonte.
pub fn fill(src: &Pixels, hole: &[u8], area: Area) -> Option<Pixels> {
    // Trabalha só em volta do buraco: três vezes o tamanho dele, com folga.
    let mut spot: Option<Area> = None;
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            if hole[area.index(x, y)] > 0 {
                let p = Area::new(x, y, x + 1, y + 1);
                spot = Some(spot.map_or(p, |s| s.union(p)));
            }
        }
    }
    let spot = spot?;
    let room = spot.w().max(spot.h()).clamp(60, 500);
    let a = spot.grow(room).cross(area);
    let bytes = src.to_rgba(a);
    let level = Level {
        w: a.w(),
        h: a.h(),
        px: (bytes.as_chunks::<4>().0.iter())
            .map(|p| [p[0], p[1], p[2]].map(|c| f32::from(c) / 255.))
            .collect(),
        hole: (a.y0..a.y1)
            .flat_map(|y| (a.x0..a.x1).map(move |x| (x, y)))
            .map(|(x, y)| hole[area.index(x, y)] > 0)
            .collect(),
        void: vec![],
    };
    let void = |(i, p): (usize, &[u8; 4])| p[3] < 128 && !level.hole[i];
    let voids = (bytes.as_chunks::<4>().0.iter().enumerate())
        .map(void)
        .collect();
    let mut levels = vec![Level {
        void: voids,
        ..level
    }];
    loop {
        let last = &levels[levels.len() - 1];
        // O buraco precisa ficar menor que um pedaço no nível mais alto.
        let size = spot.w().min(spot.h()) >> (levels.len() - 1);
        if size <= 2 * HALF || last.w.min(last.h) < 8 * HALF {
            break;
        }
        levels.push(last.half());
    }
    let mut from: Option<(Vec<[i32; 2]>, i32)> = None;
    let mut small: Option<Level> = None;
    while let Some(mut l) = levels.pop() {
        if let Some(s) = &small {
            for y in 0..l.h {
                for x in 0..l.w {
                    let i = l.i(x, y);
                    if l.hole[i] {
                        l.px[i] = s.px[s.i((x / 2).min(s.w - 1), (y / 2).min(s.h - 1))];
                    }
                }
            }
        } else {
            seed(&mut l);
        }
        let rounds = if levels.is_empty() { 2 } else { 6 };
        let near = solve(&mut l, from.as_ref(), rounds);
        from = Some((near, l.w));
        small = Some(l);
    }
    let l = small?;
    let mut out = src.clone();
    out.edit(spot, |x, y, row| {
        for (n, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = x + n as i32;
            let k = f32::from(hole[area.index(x, y)]) / 255.;
            if k <= 0. {
                continue;
            }
            let new = l.px[l.i(x - a.x0, y - a.y0)];
            let own = f32::from(p[3]) / 255.;
            for c in 0..3 {
                let old = f32::from(p[c]) / 255.;
                // Onde não havia pintura, vale só a cor nova.
                let old = old * own + new[c] * (1. - own);
                p[c] = ((old + (new[c] - old) * k) * 255.).round().clamp(0., 255.) as u8;
            }
            p[3] = p[3].max((k * 255.).round() as u8);
        }
    });
    Some(out)
}
/// Primeira aposta: a cor da borda vai entrando no buraco.
fn seed(l: &mut Level) {
    let mut empty: Vec<bool> = (l.hole.iter().zip(&l.void))
        .map(|(a, b)| *a || *b)
        .collect();
    for _ in 0..l.w.max(l.h) {
        let mut next = vec![];
        for y in 0..l.h {
            for x in 0..l.w {
                let i = l.i(x, y);
                if !empty[i] || !l.hole[i] {
                    continue;
                }
                let (mut sum, mut n) = ([0.; 3], 0.);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (u, v) = (x + dx, y + dy);
                    if u >= 0 && v >= 0 && u < l.w && v < l.h && !empty[l.i(u, v)] {
                        let p = l.px[l.i(u, v)];
                        (0..3).for_each(|c| sum[c] += p[c]);
                        n += 1.;
                    }
                }
                if n > 0. {
                    next.push((i, sum.map(|v| v / n)));
                }
            }
        }
        if next.is_empty() {
            break;
        }
        for (i, p) in next {
            l.px[i] = p;
            empty[i] = false;
        }
    }
}
/// Casa a cor do que foi carimbado com o lugar: a textura é da origem, o tom é do destino.
/// `cover` diz quanto cada ponto de `area` foi pintado.
pub fn settle(before: &Pixels, after: &mut Pixels, cover: &[f32], area: Area) {
    let (w, h) = (area.w() as usize, area.h() as usize);
    let (old, new) = (before.to_rgba(area), after.to_rgba(area));
    let (old, new) = (old.as_chunks::<4>().0, new.as_chunks::<4>().0);
    let inside = |i: usize| cover[i] > 0.02;
    // A diferença na borda se espalha para dentro como uma película esticada.
    let mut d: Vec<Rgb> = (0..w * h)
        .map(|i| {
            if inside(i) || old[i][3] < 128 {
                [0.; 3]
            } else {
                std::array::from_fn(|c| f32::from(old[i][c]) - f32::from(new[i][c]))
            }
        })
        .collect();
    // Fora do traço a imagem não mudou, então ali a diferença vem da origem do carimbo:
    // compara o destino com a cor pintada mais próxima.
    let edge: Vec<usize> = (0..w * h)
        .filter(|&i| {
            inside(i) && {
                let (x, y) = (i % w, i / w);
                (x > 0 && !inside(i - 1))
                    || (x + 1 < w && !inside(i + 1))
                    || (y > 0 && !inside(i - w))
                    || (y + 1 < h && !inside(i + w))
            }
        })
        .collect();
    let mut fixed = vec![false; w * h];
    for &i in &edge {
        fixed[i] = true;
        if old[i][3] >= 128 && new[i][3] >= 128 {
            d[i] = std::array::from_fn(|c| f32::from(old[i][c]) - f32::from(new[i][c]));
        }
    }
    let body: Vec<usize> = (0..w * h).filter(|&i| inside(i) && !fixed[i]).collect();
    let size = (body.len() as f64).sqrt().max(1.);
    let over = 2. / (1. + std::f64::consts::PI / size) as f32;
    let over = over.clamp(1., 1.97);
    for _ in 0..(size as usize * 3).clamp(30, 900) {
        let mut most = 0_f32;
        for &i in &body {
            let near = [d[i - 1], d[i + 1], d[i - w], d[i + w]];
            for (c, v) in d[i].iter_mut().enumerate() {
                let mean = near.iter().map(|n| n[c]).sum::<f32>() / 4.;
                let step = (mean - *v) * over;
                *v += step;
                most = most.max(step.abs());
            }
        }
        if most < 0.05 {
            break;
        }
    }
    after.edit(area, |x, y, row| {
        for (n, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let i = area.index(x + n as i32, y);
            if inside(i) {
                for c in 0..3 {
                    p[c] = (f32::from(p[c]) + d[i][c]).round().clamp(0., 255.) as u8;
                }
            }
        }
    });
}
/// Escurece o vermelho de dentro do olho, em volta de `at`.
pub fn red_eye(px: &mut Pixels, at: [i32; 2], radius: i32) -> bool {
    let area = Area::new(
        at[0] - radius,
        at[1] - radius,
        at[0] + radius + 1,
        at[1] + radius + 1,
    );
    let mut found = false;
    px.edit(area, |x, y, row| {
        for (n, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let far = f64::from(x + n as i32 - at[0]).hypot(f64::from(y - at[1]));
            let [r, g, b] = [p[0], p[1], p[2]].map(f32::from);
            let other = g.max(b);
            // Só o que é bem mais vermelho que o resto. Pele fica de fora.
            let red = ((r - other * 1.35) / 60.).clamp(0., 1.);
            let k = red * ((f64::from(radius) - far) / 3.).clamp(0., 1.) as f32;
            if k > 0. {
                found = true;
                let dark = (g + b) / 2. * 0.75;
                p[0] = (r + (dark - r) * k).round() as u8;
                p[1] = (g + (dark - g) * k * 0.6).round() as u8;
                p[2] = (b + (dark - b) * k * 0.6).round() as u8;
            }
        }
    });
    px.trim();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(at: impl Fn(i32, i32) -> [u8; 4], a: Area) -> Pixels {
        let px: Vec<u8> = (a.y0..a.y1)
            .flat_map(|y| (a.x0..a.x1).map(move |x| (x, y)))
            .flat_map(|(x, y)| at(x, y))
            .collect();
        Pixels::from_rgba(&px, a)
    }
    #[test]
    fn a_hole_in_stripes_gets_stripes() {
        let a = Area::new(0, 0, 160, 120);
        let stripes = |x: i32, _: i32| {
            if (x / 8) % 2 == 0 {
                [200, 60, 30, 255]
            } else {
                [30, 60, 200, 255]
            }
        };
        let clean = scene(stripes, a);
        let mut dirty = clean.clone();
        dirty.fill(Area::new(70, 40, 100, 75), [0, 255, 0, 255]);
        let mut hole = vec![0; a.len()];
        for y in 40..75 {
            for x in 70..100 {
                hole[a.index(x, y)] = 255;
            }
        }
        let done = fill(&dirty, &hole, a).unwrap();
        let mut off = 0;
        for y in 40..75 {
            for x in 70..100 {
                let (p, q) = (done.get(x, y), clean.get(x, y));
                off += u32::from((0..3).any(|c| p[c].abs_diff(q[c]) > 60));
            }
        }
        assert!(off < 30 * 35 / 8, "{off} pontos errados");
        assert_eq!(done.get(20, 20), clean.get(20, 20));
    }
    #[test]
    fn healing_takes_the_tone_of_the_place() {
        let a = Area::new(0, 0, 60, 60);
        let before = scene(|x, _| [100 + x as u8, 100, 100, 255], a);
        let mut after = before.clone();
        after.fill(Area::new(20, 20, 40, 40), [30, 30, 30, 255]);
        let cover: Vec<f32> = (0..a.len() as i32)
            .map(|i| {
                f32::from(u8::from(
                    (20..40).contains(&(i % 60)) && (20..40).contains(&(i / 60)),
                ))
            })
            .collect();
        settle(&before, &mut after, &cover, a);
        for (x, y) in [(21, 30), (30, 30), (38, 22)] {
            let (p, q) = (after.get(x, y), before.get(x, y));
            assert!((0..3).all(|c| p[c].abs_diff(q[c]) <= 3), "{p:?} {q:?}");
        }
    }
    #[test]
    fn red_eye_loses_the_red_and_skin_keeps() {
        let a = Area::new(0, 0, 40, 40);
        let mut p = scene(|_, _| [224, 172, 150, 255], a);
        p.fill(Area::new(15, 15, 25, 25), [210, 30, 40, 255]);
        assert!(red_eye(&mut p, [20, 20], 14));
        let c = p.get(20, 20);
        assert!(c[0] < 60, "{c:?}");
        assert_eq!(p.get(10, 20), [224, 172, 150, 255]);
    }
}
