// SPDX-License-Identifier: GPL-3.0-or-later
//! Pincéis: cada traço junta carimbos em uma cobertura e só depois mexe na camada,
//! para a opacidade não somar quando a linha cruza ela mesma.
use super::fill::dye;
use super::pixels::{Area, Pixels, TILE};
use super::select::Selection;
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brush {
    /// Diâmetro em pontos.
    pub size: f32,
    /// 0 macio, 1 duro.
    pub hard: f32,
    pub opacity: f32,
    /// Tinta de cada carimbo.
    pub flow: f32,
    /// Distância entre carimbos, em partes do diâmetro.
    pub spacing: f32,
    /// Quanto a mão é suavizada, de 0 a 1.
    pub smooth: f32,
    /// A caneta muda o tamanho.
    pub pressure: bool,
}
impl Default for Brush {
    fn default() -> Self {
        Self {
            size: 30.,
            hard: 0.8,
            opacity: 1.,
            flow: 1.,
            spacing: 0.12,
            smooth: 0.3,
            pressure: true,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Paint([u8; 4]),
    Erase,
    /// Copia de outro lugar da camada, a esta distância.
    Clone([i32; 2]),
    Dodge,
    Burn,
    Blur,
    Smudge,
}
type Cover = HashMap<[i32; 2], Box<[f32]>>;

pub struct Stroke {
    act: Act,
    brush: Brush,
    /// A camada antes do traço.
    base: Pixels,
    cover: Cover,
    sel: Option<Arc<Selection>>,
    offset: [i32; 2],
    keep_alpha: bool,
    /// Ponta suavizada, última marca e a pressão dela.
    tip: Option<[f32; 2]>,
    last: Option<([f32; 2], f32)>,
    /// Quanto falta andar até o próximo carimbo.
    left: f32,
    /// Tinta que o dedo carrega ao borrar.
    held: Vec<[f32; 4]>,
}
/// Peso do carimbo a `d` pontos do centro.
fn weight(d: f32, r: f32, hard: f32) -> f32 {
    let edge = (r + 0.5 - d).clamp(0., 1.);
    let inner = r * hard;
    if d <= inner || r - inner < 0.75 {
        return edge;
    }
    let t = ((r - d) / (r - inner)).clamp(0., 1.);
    edge.min(t * t * (3. - 2. * t))
}
impl Stroke {
    pub fn new(
        act: Act,
        brush: Brush,
        base: &Pixels,
        offset: [i32; 2],
        sel: Option<Arc<Selection>>,
        keep_alpha: bool,
    ) -> Self {
        Self {
            act,
            brush,
            base: base.clone(),
            cover: HashMap::new(),
            sel,
            offset,
            keep_alpha,
            tip: None,
            last: None,
            left: 0.,
            held: vec![],
        }
    }
    fn radius(&self, press: f32) -> f32 {
        (self.brush.size / 2. * press.clamp(0.02, 1.)).max(0.5)
    }
    /// Leva o pincel até `to`, contado na camada. Com `end`, alcança a mão de vez.
    pub fn to(&mut self, px: &mut Pixels, to: [f32; 2], press: f32, end: bool) {
        let to = match self.tip {
            Some(t) if !end => {
                let k = 1. - self.brush.smooth.clamp(0., 0.95);
                [t[0] + (to[0] - t[0]) * k, t[1] + (to[1] - t[1]) * k]
            }
            _ => to,
        };
        self.tip = Some(to);
        let mut dabs = vec![];
        match self.last {
            None => {
                dabs.push((to, press));
                self.left = self.gap(press);
            }
            Some((from, was)) => {
                let len = (to[0] - from[0]).hypot(to[1] - from[1]);
                let mut at = self.left;
                while at <= len && dabs.len() < 20_000 {
                    let t = if len > 0. { at / len } else { 1. };
                    let p = [
                        from[0] + (to[0] - from[0]) * t,
                        from[1] + (to[1] - from[1]) * t,
                    ];
                    let press = was + (press - was) * t;
                    dabs.push((p, press));
                    at += self.gap(press);
                }
                self.left = at - len;
            }
        }
        self.last = Some((to, press));
        if matches!(self.act, Act::Blur | Act::Smudge) {
            for (p, press) in dabs {
                self.rub(px, p, press);
            }
            return;
        }
        let mut dirty: Option<Area> = None;
        for (p, press) in dabs {
            let a = self.stamp(p, press);
            dirty = Some(dirty.map_or(a, |d| d.union(a)));
        }
        if let Some(d) = dirty {
            self.settle(px, d);
        }
    }
    fn gap(&self, press: f32) -> f32 {
        (self.radius(press) * 2. * self.brush.spacing.clamp(0.02, 2.)).max(0.5)
    }
    fn stamp(&mut self, [cx, cy]: [f32; 2], press: f32) -> Area {
        let r = self.radius(press);
        let area = Area::new(
            (cx - r - 1.).floor() as i32,
            (cy - r - 1.).floor() as i32,
            (cx + r + 1.).ceil() as i32,
            (cy + r + 1.).ceil() as i32,
        );
        let flow = self.brush.flow.clamp(0.01, 1.);
        let hard = self.brush.hard.clamp(0., 1.);
        for key in area.tiles() {
            let tile =
                (self.cover.entry(key)).or_insert_with(|| vec![0.; (TILE * TILE) as usize].into());
            let a = Area::tile(key).cross(area);
            for y in a.y0..a.y1 {
                let dy = y as f32 + 0.5 - cy;
                let i = Area::tile(key).index(a.x0, y);
                for (x, c) in (a.x0..a.x1).zip(&mut tile[i..]) {
                    let d = (x as f32 + 0.5 - cx).hypot(dy);
                    if d < r + 0.5 {
                        *c += (1. - *c) * weight(d, r, hard) * flow;
                    }
                }
            }
        }
        area
    }
    fn picked(&self, x: i32, y: i32) -> f32 {
        let [ox, oy] = self.offset;
        self.sel
            .as_ref()
            .map_or(1., |s| f32::from(s.at(x + ox, y + oy)) / 255.)
    }
    /// Refaz a área pintada a partir da camada de antes e da cobertura.
    fn settle(&self, px: &mut Pixels, area: Area) {
        for key in area.tiles() {
            let Some(cover) = self.cover.get(&key) else {
                continue;
            };
            let a = Area::tile(key).cross(area);
            px.edit(a, |x0, y, row| {
                let i = Area::tile(key).index(x0, y);
                for (n, p) in row.chunks_exact_mut(4).enumerate() {
                    let c = cover[i + n];
                    if c <= 0. {
                        continue;
                    }
                    let x = x0 + n as i32;
                    let k = c * self.brush.opacity * self.picked(x, y);
                    let mut out = self.base.get(x, y);
                    self.touch(&mut out, k, x, y);
                    p.copy_from_slice(&out);
                }
            });
        }
    }
    fn touch(&self, p: &mut [u8; 4], k: f32, x: i32, y: i32) {
        match self.act {
            Act::Paint(c) => dye(p, c, k, self.keep_alpha),
            Act::Erase if !self.keep_alpha => {
                p[3] = (f32::from(p[3]) * (1. - k) + 0.5) as u8;
                if p[3] == 0 {
                    *p = [0; 4];
                }
            }
            Act::Clone([dx, dy]) => dye(p, self.base.get(x + dx, y + dy), k, self.keep_alpha),
            Act::Dodge | Act::Burn => {
                let up = self.act == Act::Dodge;
                for v in &mut p[..3] {
                    let c = f32::from(*v) / 255.;
                    let to = if up { 1. - (1. - c).powi(2) } else { c * c };
                    *v = ((c + (to - c) * k * 0.5) * 255. + 0.5) as u8;
                }
            }
            _ => {}
        }
    }
    /// Desfocar e borrar trabalham sobre o que já foi pintado neste traço.
    fn rub(&mut self, px: &mut Pixels, [cx, cy]: [f32; 2], press: f32) {
        let r = self.radius(press);
        let reach = r.ceil() as i32 + 1;
        let (mx, my) = (cx.floor() as i32, cy.floor() as i32);
        let area = Area::new(mx - reach, my - reach, mx + reach + 1, my + reach + 1);
        let old: Vec<[f32; 4]> = (px.to_rgba(area).as_chunks::<4>().0.iter())
            .map(|p| {
                let a = f32::from(p[3]) / 255.;
                [
                    f32::from(p[0]) * a,
                    f32::from(p[1]) * a,
                    f32::from(p[2]) * a,
                    a,
                ]
            })
            .collect();
        let mut new = old.clone();
        if self.act == Act::Blur {
            super::effects::blur(
                &mut new,
                area.w() as usize,
                area.h() as usize,
                (r * 0.25).clamp(2., 12.),
            );
        } else if self.held.len() == old.len() {
            new.clone_from(&self.held);
        }
        let k = self.brush.opacity * self.brush.flow * 0.9;
        let mut out = Vec::with_capacity(old.len());
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let i = area.index(x, y);
                let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                let w = weight(d, r, self.brush.hard) * k * self.picked(x, y);
                let (a, b) = (old[i], new[i]);
                let mut p: [f32; 4] = std::array::from_fn(|c| a[c] + (b[c] - a[c]) * w);
                if self.keep_alpha && p[3] > 0. {
                    let k = a[3] / p[3];
                    p = p.map(|v| v * k);
                }
                out.push(p);
            }
        }
        let bytes: Vec<u8> = (out.iter())
            .flat_map(|p| {
                let a = p[3];
                if a < 0.002 {
                    return [0; 4];
                }
                let c = |i: usize| (p[i] / a + 0.5).min(255.) as u8;
                [c(0), c(1), c(2), (a * 255. + 0.5).min(255.) as u8]
            })
            .collect();
        px.put(&bytes, area);
        self.held = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(act: Act, brush: Brush, base: &Pixels, sel: Option<Arc<Selection>>) -> Pixels {
        let mut px = base.clone();
        let mut s = Stroke::new(act, brush, base, [0; 2], sel, false);
        for x in 2..=10 {
            s.to(&mut px, [x as f32 * 10., 50.], 1., x == 10);
        }
        px
    }
    #[test]
    fn a_stroke_is_even_and_opacity_does_not_pile_up() {
        let brush = Brush {
            size: 20.,
            hard: 1.,
            opacity: 0.5,
            smooth: 0.,
            ..Brush::default()
        };
        let p = line(
            Act::Paint([255, 0, 0, 255]),
            brush,
            &Pixels::default(),
            None,
        );
        for x in 25..95 {
            assert_eq!(p.get(x, 50), [255, 0, 0, 128], "{x}");
        }
        let e = p.extent().unwrap();
        assert!((e.y0 - 40).abs() <= 1 && (e.y1 - 60).abs() <= 1, "{e:?}");
        // Meia opacidade ao apagar deixa a metade.
        let q = line(Act::Erase, brush, &p, None);
        assert_eq!(q.get(60, 50)[3], 64);
    }
    #[test]
    fn soft_brush_fades_and_selection_holds_it() {
        let brush = Brush {
            size: 40.,
            hard: 0.,
            smooth: 0.,
            ..Brush::default()
        };
        let sel = Arc::new(Selection::rect([200, 100], [0., 0.], [60., 100.]));
        let p = line(
            Act::Paint([0, 0, 0, 255]),
            brush,
            &Pixels::default(),
            Some(sel),
        );
        let a = [50, 58, 64].map(|y| p.get(40, y)[3]);
        assert!(a[0] > a[1] && a[1] > a[2] && a[2] > 0, "{a:?}");
        assert_eq!(p.get(70, 50)[3], 0);
    }
    #[test]
    fn stamp_smudge_and_light_change_only_what_they_should() {
        let mut base = Pixels::default();
        base.fill(Area::new(0, 0, 60, 100), [200, 50, 50, 255]);
        base.fill(Area::new(60, 0, 120, 100), [50, 50, 200, 255]);
        let brush = Brush {
            size: 10.,
            hard: 1.,
            smooth: 0.,
            ..Brush::default()
        };
        let p = line(Act::Clone([-60, 0]), brush, &base, None);
        assert_eq!(p.get(80, 50), [200, 50, 50, 255]);
        let p = line(Act::Smudge, brush, &base, None);
        assert!(
            p.get(64, 50)[0] > 60 && p.get(64, 50)[3] == 255,
            "{:?}",
            p.get(64, 50)
        );
        assert_eq!(p.get(64, 80), [50, 50, 200, 255]);
        let p = line(Act::Dodge, brush, &base, None);
        assert!(p.get(30, 50)[1] > 50);
        let p = line(Act::Burn, brush, &base, None);
        assert!(p.get(30, 50)[0] < 200);
        let p = line(Act::Blur, brush, &base, None);
        assert!((55..200).contains(&p.get(59, 50)[0]));
        assert_eq!(p.get(20, 90), [200, 50, 50, 255]);
    }
}
