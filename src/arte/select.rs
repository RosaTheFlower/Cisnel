// SPDX-License-Identifier: GPL-3.0-or-later
//! Seleção em pontos: retângulo, elipse, laço e varinha, com borda suave.
use super::compose::share;
use super::effects;
use super::pixels::Area;
use resvg::tiny_skia;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    New,
    Add,
    Subtract,
    Cross,
}
/// Quanto cada ponto da prancheta está selecionado.
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub size: [i32; 2],
    pub px: Vec<u8>,
}
impl Selection {
    pub fn empty(size: [i32; 2]) -> Self {
        Self {
            size,
            px: vec![0; size[0] as usize * size[1] as usize],
        }
    }
    pub fn all(size: [i32; 2]) -> Self {
        Self {
            px: vec![255; size[0] as usize * size[1] as usize],
            size,
        }
    }
    pub fn canvas(&self) -> Area {
        Area::new(0, 0, self.size[0], self.size[1])
    }
    pub fn at(&self, x: i32, y: i32) -> u8 {
        if self.canvas().has(x, y) {
            self.px[self.canvas().index(x, y)]
        } else {
            0
        }
    }
    fn path(size: [i32; 2], path: Option<tiny_skia::Path>) -> Self {
        let mut out = Self::empty(size);
        if let (Some(path), Some(mut m)) =
            (path, tiny_skia::Mask::new(size[0] as u32, size[1] as u32))
        {
            m.fill_path(
                &path,
                tiny_skia::FillRule::EvenOdd,
                true,
                Default::default(),
            );
            out.px.copy_from_slice(m.data());
        }
        out
    }
    pub fn rect(size: [i32; 2], a: [f32; 2], b: [f32; 2]) -> Self {
        // Bordas retas caem em pontos inteiros.
        let [a, b] = [a, b].map(|p| p.map(|v| v.round() as i32));
        let r = Area::new(
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[0].max(b[0]),
            a[1].max(b[1]),
        );
        let mut out = Self::empty(size);
        let r = r.cross(out.canvas());
        for y in r.y0..r.y1 {
            let i = out.canvas().index(r.x0, y);
            out.px[i..i + r.w() as usize].fill(255);
        }
        out
    }
    pub fn ellipse(size: [i32; 2], a: [f32; 2], b: [f32; 2]) -> Self {
        let r = tiny_skia::Rect::from_ltrb(
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[0].max(b[0]),
            a[1].max(b[1]),
        );
        Self::path(size, r.and_then(tiny_skia::PathBuilder::from_oval))
    }
    pub fn lasso(size: [i32; 2], points: &[[f32; 2]]) -> Self {
        let mut p = tiny_skia::PathBuilder::new();
        for (i, v) in points.iter().enumerate() {
            if i == 0 {
                p.move_to(v[0], v[1])
            } else {
                p.line_to(v[0], v[1])
            }
        }
        p.close();
        Self::path(size, p.finish())
    }
    /// Pontos de cor parecida com a do clique. `img` é a prancheta em RGBA.
    pub fn wand(size: [i32; 2], img: &[u8], [x, y]: [i32; 2], tolerance: u8, near: bool) -> Self {
        let mut out = Self::empty(size);
        let area = out.canvas();
        if !area.has(x, y) || img.len() < area.len() * 4 {
            return out;
        }
        let px = img.as_chunks::<4>().0;
        let want = px[area.index(x, y)];
        let t = i32::from(tolerance);
        let like = |p: [u8; 4]| {
            // Dois pontos vazios são iguais, qualquer que seja a cor escondida.
            let d = |i: usize| (i32::from(p[i]) - i32::from(want[i])).abs();
            d(3) <= t && (p[3].max(want[3]) == 0 || (0..3).all(|i| d(i) <= t))
        };
        if !near {
            for (o, p) in out.px.iter_mut().zip(px) {
                *o = if like(*p) { 255 } else { 0 };
            }
            return out;
        }
        let w = size[0] as usize;
        let mut todo = vec![[x, y]];
        while let Some([x, y]) = todo.pop() {
            let row = y as usize * w;
            if out.px[row + x as usize] != 0 || !like(px[row + x as usize]) {
                continue;
            }
            let ok = |out: &Self, x: i32| {
                let i = row + x as usize;
                out.px[i] == 0 && like(px[i])
            };
            let (mut a, mut b) = (x, x);
            while a > 0 && ok(&out, a - 1) {
                a -= 1;
            }
            while b + 1 < size[0] && ok(&out, b + 1) {
                b += 1;
            }
            out.px[row + a as usize..=row + b as usize].fill(255);
            for y in [y - 1, y + 1] {
                if y < 0 || y >= size[1] {
                    continue;
                }
                let row = y as usize * w;
                let mut inside = false;
                for x in a..=b {
                    let i = row + x as usize;
                    let on = out.px[i] == 0 && like(px[i]);
                    if on && !inside {
                        todo.push([x, y]);
                    }
                    inside = on;
                }
            }
        }
        out
    }
    /// Todos os pontos com cor parecida, com a borda da faixa suave.
    pub fn color_range(size: [i32; 2], img: &[u8], want: [u8; 4], tolerance: f32) -> Self {
        let mut out = Self::empty(size);
        let t = tolerance.max(1.);
        for (o, p) in out.px.iter_mut().zip(img.as_chunks::<4>().0) {
            let d = (0..3)
                .map(|i| (f32::from(p[i]) - f32::from(want[i])).powi(2))
                .sum::<f32>()
                .sqrt();
            let k = ((t * 1.5 - d) / (t * 0.5)).clamp(0., 1.);
            *o = (k * f32::from(p[3])) as u8;
        }
        out
    }
    /// Faixa de `wide` pontos em volta da borda.
    pub fn frame(&mut self, wide: f32) {
        let (mut out, mut inside) = (self.clone(), self.clone());
        out.grow(wide / 2.);
        inside.grow(-wide / 2.);
        for ((o, a), b) in self.px.iter_mut().zip(out.px).zip(inside.px) {
            *o = a.min(255 - b);
        }
    }
    /// Some com pontas e buracos menores que `by`.
    pub fn smooth(&mut self, by: f32) {
        self.feather(by * 1.5);
        for p in &mut self.px {
            *p = ((i32::from(*p) - 128) * 6 + 128).clamp(0, 255) as u8;
        }
    }
    /// Pincel de seleção: cresce a partir do que o pincel cobre até achar uma mudança de cor.
    pub fn brushed(size: [i32; 2], img: &[u8], [cx, cy]: [f32; 2], r: f32, tolerance: u8) -> Self {
        let mut out = Self::empty(size);
        let all = out.canvas();
        let px = img.as_chunks::<4>().0;
        let reach = (r * 3.).max(24.);
        let near = |d: f32| {
            Area::new(
                (cx - d).floor() as i32,
                (cy - d).floor() as i32,
                (cx + d).ceil() as i32,
                (cy + d).ceil() as i32,
            )
            .cross(all)
        };
        let far = |x: i32, y: i32| (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
        let (mut sum, mut n) = ([0.; 4], 0.);
        let mut todo = vec![];
        let core = near(r);
        for y in core.y0..core.y1 {
            for x in core.x0..core.x1 {
                if far(x, y) <= r * 0.5 + 0.7 {
                    let i = all.index(x, y);
                    (0..4).for_each(|c| sum[c] += f32::from(px[i][c]));
                    n += 1.;
                    out.px[i] = 255;
                    todo.push([x, y]);
                }
            }
        }
        if n == 0. {
            return out;
        }
        let mean = sum.map(|v| v / n);
        let room = near(reach);
        while let Some([x, y]) = todo.pop() {
            let own = px[all.index(x, y)];
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (u, v) = (x + dx, y + dy);
                if !room.has(u, v) || out.px[all.index(u, v)] != 0 {
                    continue;
                }
                let p = px[all.index(u, v)];
                let step = (0..4).map(|c| p[c].abs_diff(own[c])).max().unwrap_or(0);
                let off = (0..4)
                    .map(|c| (f32::from(p[c]) - mean[c]).abs())
                    .fold(0., f32::max);
                // Longe do pincel a cor precisa ser cada vez mais parecida.
                let k = 1. - (far(u, v) / reach).min(1.) * 0.7;
                if f32::from(step) <= f32::from(tolerance) * 0.5
                    && off <= f32::from(tolerance) * 1.6 * k
                {
                    out.px[all.index(u, v)] = 255;
                    todo.push([u, v]);
                }
            }
        }
        out
    }
    /// Junta com a seleção que já havia.
    pub fn combine(old: Option<&Self>, new: Self, mode: Mode) -> Self {
        let Some(old) = old.filter(|o| o.size == new.size) else {
            return if matches!(mode, Mode::New | Mode::Add) {
                new
            } else {
                Self::empty(new.size)
            };
        };
        let px = (old.px.iter().zip(&new.px))
            .map(|(&a, &b)| match mode {
                Mode::New => b,
                Mode::Add => a.max(b),
                Mode::Subtract => a.min(255 - b),
                Mode::Cross => a.min(b),
            })
            .collect();
        Self { size: new.size, px }
    }
    pub fn invert(&mut self) {
        self.px.iter_mut().for_each(|p| *p = 255 - *p);
    }
    pub fn is_empty(&self) -> bool {
        self.px.iter().all(|&p| p == 0)
    }
    pub fn extent(&self) -> Option<Area> {
        let w = self.size[0] as usize;
        let mut out: Option<Area> = None;
        for (y, row) in self.px.chunks_exact(w).enumerate() {
            if let (Some(a), Some(b)) = (
                row.iter().position(|&p| p > 0),
                row.iter().rposition(|&p| p > 0),
            ) {
                let l = Area::new(a as i32, y as i32, b as i32 + 1, y as i32 + 1);
                out = Some(out.map_or(l, |o| o.union(l)));
            }
        }
        out
    }
    pub fn feather(&mut self, radius: f32) {
        let mut px: Vec<[f32; 1]> = self.px.iter().map(|&p| [f32::from(p)]).collect();
        effects::blur(
            &mut px,
            self.size[0] as usize,
            self.size[1] as usize,
            radius.max(2.),
        );
        for (o, p) in self.px.iter_mut().zip(px) {
            *o = (p[0] + 0.5) as u8;
        }
    }
    /// Aumenta com `by` positivo e diminui com negativo, em pontos.
    pub fn grow(&mut self, by: f32) {
        let (w, h) = (self.size[0] as usize, self.size[1] as usize);
        let shrink = by < 0.;
        let a: Vec<f32> = (self.px.iter())
            .map(|&p| f32::from(if shrink { 255 - p } else { p }) / 255.)
            .collect();
        for (o, d) in self.px.iter_mut().zip(effects::distance(&a, w, h)) {
            let k = ((by.abs() + 0.5 - d).clamp(0., 1.) * 255.) as u8;
            *o = if shrink { 255 - k } else { k };
        }
    }
    /// Trechos retos da borda: início, fim. Vizinhos na mesma linha saem em um só.
    pub fn border(&self) -> Vec<[[i32; 2]; 2]> {
        let [w, h] = self.size;
        let on = |x: i32, y: i32| self.at(x, y) >= 128;
        // Uma linha horizontal por fronteira entre fileiras e depois as verticais.
        let lines: Vec<(bool, i32)> = (0..=h)
            .map(|y| (true, y))
            .chain((0..=w).map(|x| (false, x)))
            .collect();
        let parts = share(&lines.chunks(64).collect::<Vec<_>>(), |chunk| {
            let mut out = vec![];
            for &&(flat, k) in &chunk.iter().collect::<Vec<_>>() {
                let n = if flat { w } else { h };
                let edge = |i: i32| {
                    if flat {
                        on(i, k) != on(i, k - 1)
                    } else {
                        on(k, i) != on(k - 1, i)
                    }
                };
                let mut start = None;
                for i in 0..=n {
                    let e = i < n && edge(i);
                    if e && start.is_none() {
                        start = Some(i);
                    } else if !e && let Some(a) = start.take() {
                        out.push(if flat {
                            [[a, k], [i, k]]
                        } else {
                            [[k, a], [k, i]]
                        });
                    }
                }
            }
            out
        });
        parts.concat()
    }
}

impl Selection {
    /// Linha com pontas redondas.
    pub fn line(size: [i32; 2], a: [f32; 2], b: [f32; 2], width: f32) -> Self {
        let mut p = tiny_skia::PathBuilder::new();
        p.move_to(a[0], a[1]);
        // Um toque sem arraste ainda deixa um ponto.
        p.line_to(b[0] + 0.01, b[1]);
        let look = tiny_skia::Stroke {
            width,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        Self::path(size, p.finish().and_then(|p| p.stroke(&look, 1.)))
    }
}

/// Caminho entre dois pontos que segue as bordas da imagem, para o laço magnético.
pub fn follow_edge(size: [i32; 2], img: &[u8], a: [f32; 2], b: [f32; 2]) -> Vec<[f32; 2]> {
    use std::{cmp::Reverse, collections::BinaryHeap};
    let all = Area::new(0, 0, size[0], size[1]);
    let to = |p: [f32; 2]| {
        [
            (p[0] as i32).clamp(0, size[0] - 1),
            (p[1] as i32).clamp(0, size[1] - 1),
        ]
    };
    let ([ax, ay], [bx, by]) = (to(a), to(b));
    let room = Area::new(ax.min(bx), ay.min(by), ax.max(bx) + 1, ay.max(by) + 1)
        .grow(24)
        .cross(all);
    if room.len() > 250_000 || img.len() < all.len() * 4 {
        return vec![a, b];
    }
    let px = img.as_chunks::<4>().0;
    let gray = |x: i32, y: i32| {
        let p = px[all.index(x.clamp(0, size[0] - 1), y.clamp(0, size[1] - 1))];
        let k = f32::from(p[3]) / 255.;
        super::blend::luma([p[0], p[1], p[2]].map(f32::from)) * k + 255. * (1. - k)
    };
    // Andar sobre uma borda custa pouco; no meio de uma área lisa, muito.
    let price: Vec<u32> = (room.y0..room.y1)
        .flat_map(|y| (room.x0..room.x1).map(move |x| (x, y)))
        .map(|(x, y)| {
            let g = (gray(x + 1, y) - gray(x - 1, y)).hypot(gray(x, y + 1) - gray(x, y - 1));
            4 + (200. / (1. + g * 0.35)) as u32
        })
        .collect();
    let mut cost = vec![u32::MAX; room.len()];
    let mut from = vec![usize::MAX; room.len()];
    let (start, end) = (room.index(ax, ay), room.index(bx, by));
    let mut todo = BinaryHeap::from([(Reverse(0_u32), start)]);
    cost[start] = 0;
    let w = room.w();
    while let Some((Reverse(c), i)) = todo.pop() {
        if i == end {
            break;
        }
        if c > cost[i] {
            continue;
        }
        let (x, y) = (i as i32 % w, i as i32 / w);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (u, v) = (x + dx, y + dy);
                if (dx, dy) == (0, 0) || u < 0 || v < 0 || u >= w || v >= room.h() {
                    continue;
                }
                let j = (v * w + u) as usize;
                let step = if dx != 0 && dy != 0 { 14 } else { 10 };
                let new = c + price[j] * step / 10;
                if new < cost[j] {
                    (cost[j], from[j]) = (new, i);
                    todo.push((Reverse(new), j));
                }
            }
        }
    }
    let mut out = vec![];
    let mut i = end;
    while i != usize::MAX {
        out.push([
            (i as i32 % w + room.x0) as f32 + 0.5,
            (i as i32 / w + room.y0) as f32 + 0.5,
        ]);
        i = from[i];
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_and_modes() {
        let size = [40, 30];
        let a = Selection::rect(size, [5., 5.], [15., 15.]);
        assert_eq!(a.extent(), Some(Area::new(5, 5, 15, 15)));
        assert_eq!(a.border().len(), 4);
        let b = Selection::rect(size, [20., 20.], [10., 10.]);
        let area = |m| {
            Selection::combine(Some(&a), b.clone(), m)
                .px
                .iter()
                .filter(|p| **p > 0)
                .count()
        };
        assert_eq!(
            [Mode::New, Mode::Add, Mode::Subtract, Mode::Cross].map(area),
            [100, 175, 75, 25]
        );
        let oval = Selection::ellipse(size, [0., 0.], [30., 30.]);
        let sum: f64 = oval.px.iter().map(|&p| f64::from(p) / 255.).sum();
        assert!((sum - 225. * std::f64::consts::PI).abs() < 5., "{sum}");
        let tri = Selection::lasso(size, &[[0., 0.], [20., 0.], [0., 20.]]);
        assert!(tri.at(3, 3) == 255 && tri.at(15, 15) == 0);
        let mut c = a.clone();
        c.grow(3.);
        assert_eq!(c.extent(), Some(Area::new(2, 2, 18, 18)));
        c.grow(-3.);
        assert_eq!(c.at(10, 10), 255);
        assert!(c.at(4, 10) < 128 && c.at(6, 10) > 128);
        c.invert();
        assert_eq!(c.at(10, 10), 0);
        c.feather(4.);
        assert!((1..255).contains(&c.at(5, 10)));
    }
    #[test]
    fn wand_respects_neighbours_and_tolerance() {
        let size = [30, 10];
        // Duas faixas da mesma cor separadas por outra, com um tom vizinho no meio.
        let img: Vec<u8> = (0..300)
            .flat_map(|i| match i % 30 {
                0..10 => [100, 0, 0, 255],
                10..12 => [110, 0, 0, 255],
                12..20 => [0, 200, 0, 255],
                _ => [100, 0, 0, 255],
            })
            .collect();
        let count = |t, near| {
            let s = Selection::wand(size, &img, [3, 3], t, near);
            s.px.iter().filter(|p| **p > 0).count()
        };
        assert_eq!(
            [count(5, true), count(20, true), count(5, false)],
            [100, 120, 200]
        );
        assert!(Selection::wand(size, &img, [-1, 3], 5, true).is_empty());
    }
    #[test]
    fn helpers_stop_at_the_edges() {
        let size = [80, 60];
        // Um quadrado escuro no meio do claro.
        let img: Vec<u8> = (0..60)
            .flat_map(|y| (0..80).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                if (20..60).contains(&x) && (15..45).contains(&y) {
                    [40, 40, 60, 255]
                } else {
                    [230, 225, 220, 255]
                }
            })
            .collect();
        let s = Selection::brushed(size, &img, [40., 30.], 12., 30);
        assert_eq!((s.at(40, 30), s.at(22, 30), s.at(18, 30)), (255, 255, 0));
        let s = Selection::color_range(size, &img, [40, 40, 60, 255], 30.);
        assert_eq!(s.extent(), Some(Area::new(20, 15, 60, 45)));
        let mut f = s.clone();
        f.frame(6.);
        assert_eq!((f.at(40, 30), f.at(20, 30), f.at(10, 30)), (0, 255, 0));
        // O caminho torto que liga dois cantos anda pela borda do quadrado.
        let path = follow_edge(size, &img, [20., 15.], [59., 44.]);
        let on = path.iter().filter(|p| {
            let (x, y) = (p[0], p[1]);
            [
                (x - 20.).abs(),
                (x - 60.).abs(),
                (y - 15.).abs(),
                (y - 45.).abs(),
            ]
            .iter()
            .any(|d| *d <= 2.)
        });
        assert!(on.count() * 10 >= path.len() * 9, "{path:?}");
    }
}
