// SPDX-License-Identifier: GPL-3.0-or-later
//! Preencher, degradê e transformar pontos.
use super::compose::share;
use super::pixels::{Area, Pixels, TILE};
use super::select::Selection;

/// Põe uma cor sobre um ponto. `k` vai de 0 a 1.
pub fn dye(p: &mut [u8], color: [u8; 4], k: f32, keep_alpha: bool) {
    let sa = f32::from(color[3]) / 255. * k;
    if sa <= 0. {
        return;
    }
    let da = f32::from(p[3]) / 255.;
    if keep_alpha {
        for i in 0..3 {
            let v = f32::from(p[i]);
            p[i] = (v + (f32::from(color[i]) - v) * sa + 0.5) as u8;
        }
        return;
    }
    let a = sa + da * (1. - sa);
    for i in 0..3 {
        let v = (f32::from(color[i]) * sa + f32::from(p[i]) * da * (1. - sa)) / a;
        p[i] = (v + 0.5).min(255.) as u8;
    }
    p[3] = (a * 255. + 0.5).min(255.) as u8;
}
/// Pinta a seleção, ou a prancheta toda, com a cor que `at` devolver em cada ponto.
pub fn cover(
    px: &mut Pixels,
    offset: [i32; 2],
    canvas: [i32; 2],
    sel: Option<&Selection>,
    keep_alpha: bool,
    at: impl Fn(i32, i32) -> [u8; 4],
) {
    let all = Area::new(0, 0, canvas[0], canvas[1]);
    let Some(area) = sel.map_or(Some(all), Selection::extent) else {
        return;
    };
    px.edit(area.shift(offset.map(|v| -v)), |x, y, row| {
        for (i, p) in row.chunks_exact_mut(4).enumerate() {
            let (x, y) = (x + i as i32 + offset[0], y + offset[1]);
            let k = sel.map_or(255, |s| s.at(x, y));
            if k > 0 {
                dye(p, at(x, y), f32::from(k) / 255., keep_alpha);
            }
        }
    });
    px.trim();
}
/// Apaga a seleção.
pub fn clear(px: &mut Pixels, offset: [i32; 2], sel: &Selection) {
    let Some(area) = sel.extent() else {
        return;
    };
    let area = area.shift(offset.map(|v| -v));
    let Some(area) = px.extent().map(|e| e.cross(area)).filter(|a| !a.is_empty()) else {
        return;
    };
    px.edit(area, |x, y, row| {
        for (i, p) in row.chunks_exact_mut(4).enumerate() {
            let k = 255 - u32::from(sel.at(x + i as i32 + offset[0], y + offset[1]));
            p[3] = ((u32::from(p[3]) * k + 127) / 255) as u8;
            if p[3] == 0 {
                p.fill(0);
            }
        }
    });
    px.trim();
}
/// Só o que está na seleção.
pub fn lift(px: &Pixels, offset: [i32; 2], sel: &Selection) -> Pixels {
    let mut out = px.clone();
    let mut rest = sel.clone();
    rest.invert();
    // O que sobra fora da prancheta também não faz parte da seleção.
    let inside = sel.canvas().shift(offset.map(|v| -v));
    if let Some(e) = out.extent()
        && e.union(inside) != inside
    {
        let area = e.cross(inside);
        let kept = out.to_rgba(area);
        out = Pixels::from_rgba(&kept, area);
    }
    clear(&mut out, offset, &rest);
    out
}
pub fn between(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    // Mistura com a cor pesada pela transparência, para não aparecer a cor escondida.
    let (x, y) = (f32::from(a[3]) * (1. - t), f32::from(b[3]) * t);
    let sum = x + y;
    if sum <= 0. {
        return [0; 4];
    }
    let c = |i: usize| ((f32::from(a[i]) * x + f32::from(b[i]) * y) / sum + 0.5) as u8;
    [c(0), c(1), c(2), (sum + 0.5) as u8]
}
/// Desenho de um degradê.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Straight,
    Round,
    /// Volta em torno do começo.
    Turn,
    /// Vai e volta dos dois lados.
    Mirror,
    Diamond,
}
pub const WAYS: [(Way, &str); 5] = [
    (Way::Straight, "Reto"),
    (Way::Round, "Circular"),
    (Way::Turn, "Em volta"),
    (Way::Mirror, "Espelhado"),
    (Way::Diamond, "Losango"),
];
/// Posição de um ponto no degradê que vai de `a` a `b`.
pub fn along(a: [f32; 2], b: [f32; 2], way: Way, x: i32, y: i32) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (px, py) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
    let len = dx.hypot(dy).max(0.001);
    let (u, v) = (
        (px * dx + py * dy) / (len * len),
        (py * dx - px * dy) / (len * len),
    );
    let t = match way {
        Way::Straight => u,
        Way::Round => u.hypot(v),
        Way::Turn => (v.atan2(u) / std::f32::consts::TAU).rem_euclid(1.),
        Way::Mirror => u.abs(),
        Way::Diamond => u.abs() + v.abs(),
    };
    t.clamp(0., 1.)
}
/// Cor em `t` de uma lista de paradas em ordem.
pub fn ramp(stops: &[(f32, [u8; 4])], t: f32) -> [u8; 4] {
    let i = stops.partition_point(|s| s.0 <= t);
    match (i.checked_sub(1).and_then(|i| stops.get(i)), stops.get(i)) {
        (Some(a), Some(b)) => between(a.1, b.1, (t - a.0) / (b.0 - a.0).max(1e-6)),
        (Some(a), None) | (None, Some(a)) => a.1,
        _ => [0; 4],
    }
}
/// Redesenha os pontos em outro lugar. `back` leva um ponto novo ao antigo.
pub fn warp(
    src: &Pixels,
    from: Area,
    back: impl Fn(f64, f64) -> [f64; 2] + Sync,
    to: Area,
) -> Pixels {
    if to.is_empty() || from.is_empty() {
        return Pixels::default();
    }
    let old = src.to_rgba(from);
    redraw(old.as_chunks::<4>().0, from, back, to)
}
/// O mesmo a partir de uma imagem comum, que ocupa a área `from`.
pub fn redraw(
    old: &[[u8; 4]],
    from: Area,
    back: impl Fn(f64, f64) -> [f64; 2] + Sync,
    to: Area,
) -> Pixels {
    if to.is_empty() || from.is_empty() {
        return Pixels::default();
    }
    // Ao reduzir, cada ponto novo junta vários antigos.
    let mid = [f64::from(to.x0 + to.x1) / 2., f64::from(to.y0 + to.y1) / 2.];
    let a = back(mid[0], mid[1]);
    let step = |dx, dy| {
        let b = back(mid[0] + dx, mid[1] + dy);
        (b[0] - a[0]).hypot(b[1] - a[1])
    };
    let (nx, ny) = (step(1., 0.), step(0., 1.));
    let n = [nx, ny].map(|v| (v.ceil() as i32).clamp(1, 8));
    let sample = |x: f64, y: f64| -> [f32; 4] {
        let (x, y) = (x - 0.5, y - 0.5);
        let (fx, fy) = (x.floor(), y.floor());
        let (kx, ky) = ((x - fx) as f32, (y - fy) as f32);
        let mut out = [0.; 4];
        for (dy, wy) in [(0, 1. - ky), (1, ky)] {
            for (dx, wx) in [(0, 1. - kx), (1, kx)] {
                let (x, y) = (fx as i32 + dx, fy as i32 + dy);
                if !from.has(x, y) {
                    continue;
                }
                let p = old[from.index(x, y)];
                let k = wx * wy * f32::from(p[3]) / 255.;
                for i in 0..3 {
                    out[i] += f32::from(p[i]) * k;
                }
                out[3] += k;
            }
        }
        out
    };
    let bands: Vec<_> = (to.y0..to.y1)
        .step_by(TILE as usize / 4)
        .map(|y| Area::new(to.x0, y, to.x1, (y + TILE / 4).min(to.y1)))
        .collect();
    let px = share(&bands, |b| {
        let mut out = Vec::with_capacity(b.len() * 4);
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                let mut sum = [0.; 4];
                for j in 0..n[1] {
                    for i in 0..n[0] {
                        let [u, v] = back(
                            f64::from(x) + (f64::from(i) + 0.5) / f64::from(n[0]),
                            f64::from(y) + (f64::from(j) + 0.5) / f64::from(n[1]),
                        );
                        let p = sample(u, v);
                        for c in 0..4 {
                            sum[c] += p[c];
                        }
                    }
                }
                let a = sum[3] / (n[0] * n[1]) as f32;
                if a < 0.002 {
                    out.extend([0; 4]);
                    continue;
                }
                for c in &sum[..3] {
                    out.push((c / sum[3] + 0.5).min(255.) as u8);
                }
                out.push((a * 255. + 0.5).min(255.) as u8);
            }
        }
        out
    })
    .concat();
    Pixels::from_rgba(&px, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covering_follows_the_selection_and_the_offset() {
        let mut p = Pixels::default();
        let sel = Selection::rect([50, 50], [10., 10.], [20., 20.]);
        cover(&mut p, [5, -3], [50, 50], Some(&sel), false, |_, _| {
            [9, 8, 7, 255]
        });
        assert_eq!(p.extent(), Some(Area::new(5, 13, 15, 23)));
        let up = lift(
            &p,
            [5, -3],
            &Selection::rect([50, 50], [0., 0.], [12., 50.]),
        );
        assert_eq!(up.extent(), Some(Area::new(5, 13, 7, 23)));
        clear(&mut p, [5, -3], &sel);
        assert!(p.is_empty());
        // Com a transparência travada, só a cor muda.
        let mut dot = [10, 10, 10, 100];
        dye(&mut dot, [200, 0, 0, 255], 1., true);
        assert_eq!(dot, [200, 0, 0, 100]);
    }
    #[test]
    fn gradient_goes_from_one_color_to_the_other() {
        let t = |x| along([0., 0.], [100., 0.], Way::Straight, x, 40);
        assert!(t(-10) == 0. && t(200) == 1. && (t(50) - 0.505).abs() < 0.001);
        assert_eq!(
            between([255, 0, 0, 255], [0, 0, 255, 0], 0.5),
            [255, 0, 0, 128]
        );
    }
    #[test]
    fn turning_four_times_comes_back() {
        let mut p = Pixels::default();
        p.fill(Area::new(10, 20, 40, 30), [50, 60, 70, 255]);
        let mut q = p.clone();
        for _ in 0..4 {
            let e = q.extent().unwrap();
            // Um quarto de volta em torno da origem.
            q = warp(&q, e, |x, y| [y, -x], Area::new(-e.y1, e.x0, -e.y0, e.x1));
        }
        assert_eq!(q, p);
        let half = warp(
            &p,
            Area::new(10, 20, 40, 30),
            |x, y| [x * 2., y * 2.],
            Area::new(5, 10, 20, 15),
        );
        assert_eq!(half.extent(), Some(Area::new(5, 10, 20, 15)));
        assert_eq!(half.get(10, 12), [50, 60, 70, 255]);
    }
}
