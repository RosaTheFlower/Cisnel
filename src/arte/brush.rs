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
    /// Desenho da ponta, na ordem de [`TIPS`].
    pub tip: usize,
    /// Giro da ponta em graus e quanto ela é achatada, de 0,05 a 1.
    pub angle: f32,
    pub round: f32,
    /// A ponta gira com a direção do traço.
    pub follow: bool,
    /// Variações de um carimbo para outro, de 0 a 1.
    pub vary_size: f32,
    pub vary_angle: f32,
    pub vary_color: f32,
    /// Quanto os carimbos se espalham para os lados, em diâmetros.
    pub scatter: f32,
    /// Papel áspero: falhas que não andam com o pincel.
    pub grain: f32,
}
pub const TIPS: [&str; 5] = ["Redonda", "Quadrada", "Spray", "Giz", "Estrela"];
/// Pontas prontas: nome, e o que muda em relação ao pincel comum.
pub fn presets() -> Vec<(&'static str, Brush)> {
    let b = Brush::default();
    vec![
        ("Redondo duro", Brush { hard: 1., ..b }),
        (
            "Redondo macio",
            Brush {
                hard: 0.,
                spacing: 0.08,
                ..b
            },
        ),
        (
            "Lápis",
            Brush {
                size: 5.,
                hard: 1.,
                opacity: 0.85,
                grain: 0.35,
                ..b
            },
        ),
        (
            "Caneta de caligrafia",
            Brush {
                size: 24.,
                hard: 1.,
                round: 0.18,
                angle: 45.,
                spacing: 0.04,
                ..b
            },
        ),
        (
            "Marcador",
            Brush {
                size: 40.,
                hard: 1.,
                tip: 1,
                opacity: 0.6,
                spacing: 0.05,
                follow: true,
                ..b
            },
        ),
        (
            "Aerógrafo",
            Brush {
                size: 120.,
                hard: 0.,
                flow: 0.12,
                spacing: 0.06,
                ..b
            },
        ),
        (
            "Spray",
            Brush {
                size: 90.,
                hard: 0.2,
                tip: 2,
                flow: 0.5,
                spacing: 0.15,
                vary_angle: 1.,
                ..b
            },
        ),
        (
            "Giz",
            Brush {
                size: 34.,
                hard: 0.9,
                tip: 3,
                spacing: 0.1,
                vary_angle: 1.,
                grain: 0.5,
                ..b
            },
        ),
        (
            "Carvão",
            Brush {
                size: 50.,
                hard: 0.4,
                tip: 3,
                flow: 0.5,
                spacing: 0.08,
                vary_angle: 1.,
                vary_size: 0.3,
                grain: 0.7,
                ..b
            },
        ),
        (
            "Aquarela",
            Brush {
                size: 80.,
                hard: 0.55,
                opacity: 0.45,
                flow: 0.35,
                spacing: 0.1,
                vary_size: 0.25,
                scatter: 0.12,
                grain: 0.2,
                ..b
            },
        ),
        (
            "Folhas soltas",
            Brush {
                size: 26.,
                hard: 1.,
                round: 0.4,
                spacing: 0.9,
                vary_size: 0.7,
                vary_angle: 1.,
                vary_color: 0.35,
                scatter: 1.4,
                ..b
            },
        ),
        (
            "Estrelas",
            Brush {
                size: 40.,
                hard: 1.,
                tip: 4,
                spacing: 1.1,
                vary_size: 0.6,
                vary_angle: 1.,
                scatter: 0.8,
                ..b
            },
        ),
    ]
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
            tip: 0,
            angle: 0.,
            round: 1.,
            follow: false,
            vary_size: 0.,
            vary_angle: 0.,
            vary_color: 0.,
            scatter: 0.,
            grain: 0.,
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
    Sharpen,
    /// Mais ou menos cor.
    Sponge(bool),
    /// Traz de volta a camada como ela era em outro momento.
    Restore,
    /// Apaga só a cor que está sob o meio do pincel, com esta tolerância.
    Match(u8),
    /// Só marca: o conserto é feito ao soltar.
    Mark,
    Push,
    Swell,
    Shrink,
    Swirl,
}
/// Cópias do traço em volta de um centro.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mirror {
    #[default]
    None,
    /// Um lado repete o outro.
    Sides([f32; 2]),
    UpDown([f32; 2]),
    Four([f32; 2]),
    /// Mandala com este número de fatias.
    Around([f32; 2], u32),
}
impl Mirror {
    /// Onde cada cópia cai e quanto a ponta dela gira ou vira.
    fn copies(self, [x, y]: [f32; 2]) -> Vec<([f32; 2], f32, bool)> {
        let own = ([x, y], 0., false);
        match self {
            Self::None => vec![own],
            Self::Sides([cx, _]) => vec![own, ([2. * cx - x, y], 0., true)],
            Self::UpDown([_, cy]) => vec![own, ([x, 2. * cy - y], 180., true)],
            Self::Four([cx, cy]) => vec![
                own,
                ([2. * cx - x, y], 0., true),
                ([x, 2. * cy - y], 180., true),
                ([2. * cx - x, 2. * cy - y], 180., false),
            ],
            Self::Around([cx, cy], n) => (0..n.max(1))
                .map(|i| {
                    let turn = i as f32 / n.max(1) as f32 * 360.;
                    let (s, c) = turn.to_radians().sin_cos();
                    let (dx, dy) = (x - cx, y - cy);
                    ([cx + dx * c - dy * s, cy + dx * s + dy * c], turn, false)
                })
                .collect(),
        }
    }
}
type Cover = HashMap<[i32; 2], Box<[f32]>>;

pub struct Stroke {
    pub act: Act,
    /// Ao soltar, casa a cor com o lugar.
    pub blend: bool,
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
    pub mirror: Mirror,
    /// A camada em outro momento, para [`Act::Restore`].
    past: Option<Pixels>,
    /// Cor de cada ponto quando ela varia de um carimbo para outro.
    tints: HashMap<[i32; 2], Box<[[f32; 3]]>>,
    /// Carimbos já feitos, que servem de semente para as variações.
    count: i32,
    /// Direção do traço em graus.
    way: f32,
    from: [f32; 2],
}
/// Uma marca do pincel, já com as variações dela.
struct Dab {
    at: [f32; 2],
    r: f32,
    /// Cosseno e seno do giro da ponta, e se ela está virada.
    turn: [f32; 2],
    flip: bool,
    tint: Option<[f32; 3]>,
    seed: i32,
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
            blend: false,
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
            mirror: Mirror::None,
            past: None,
            tints: HashMap::new(),
            count: 0,
            way: 0.,
            from: [0.; 2],
        }
    }
    pub fn with_past(mut self, past: Pixels) -> Self {
        self.past = Some(past);
        self
    }
    /// O que o traço cobriu, para os consertos feitos ao soltar.
    pub fn covered(&self) -> Option<(Area, Vec<f32>)> {
        let a = (self.cover.keys().map(|k| Area::tile(*k))).reduce(Area::union)?;
        let mut out = vec![0.; a.len()];
        for (key, tile) in &self.cover {
            let t = Area::tile(*key);
            for y in t.y0..t.y1 {
                for x in t.x0..t.x1 {
                    out[a.index(x, y)] = tile[t.index(x, y)] * self.picked(x, y);
                }
            }
        }
        Some((a, out))
    }
    pub fn base(&self) -> &Pixels {
        &self.base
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
        if let Some((from, _)) = self.last {
            let d = [to[0] - from[0], to[1] - from[1]];
            if d[0].hypot(d[1]) > 0.5 {
                self.way = d[1].atan2(d[0]).to_degrees();
            }
        }
        self.last = Some((to, press));
        if self.works_on_paint() {
            for (p, press) in dabs {
                if self.count == 0 {
                    self.from = p;
                }
                self.count += 1;
                self.rub(px, p, press);
                self.from = p;
            }
            return;
        }
        // Cópias distantes ficam em áreas separadas: só o que mudou é refeito.
        let mut dirty: Vec<Area> = vec![];
        for (p, press) in dabs {
            for d in self.dabs(p, press) {
                let a = self.stamp(&d);
                match dirty
                    .iter_mut()
                    .find(|o| !o.grow(TILE / 2).cross(a).is_empty())
                {
                    Some(o) => *o = o.union(a),
                    None => dirty.push(a),
                }
            }
        }
        for d in dirty {
            self.settle(px, d);
        }
    }
    /// Estes pincéis mexem no que já foi pintado, em vez de cobrir a camada de antes.
    fn works_on_paint(&self) -> bool {
        use Act::*;
        matches!(
            self.act,
            Blur | Smudge | Sharpen | Push | Swell | Shrink | Swirl
        )
    }
    /// Sorteio que se repete igual para o mesmo carimbo.
    fn dice(&self, n: i32) -> f32 {
        super::effects::grain(self.count, n)
    }
    fn dabs(&mut self, at: [f32; 2], press: f32) -> Vec<Dab> {
        self.count += 1;
        let b = self.brush;
        let r = self.radius(press);
        let small = 1. - b.vary_size.clamp(0., 1.) * (self.dice(1) * 0.5 + 0.5) * 0.9;
        let angle = b.angle
            + if b.follow { self.way } else { 0. }
            + self.dice(2) * 180. * b.vary_angle.clamp(0., 1.);
        let spread = b.scatter * r * 2.;
        let at = [at[0] + self.dice(3) * spread, at[1] + self.dice(4) * spread];
        let tint = match self.act {
            Act::Paint(c) if b.vary_color > 0. => {
                let k = b.vary_color.clamp(0., 1.);
                let rgb = [c[0], c[1], c[2]].map(|v| f32::from(v) / 255.);
                let [h, s, v] = super::color::to_hsv(rgb);
                let h = (h + self.dice(5) * 0.5 * k).rem_euclid(1.);
                let s = (s + self.dice(6) * 0.4 * k).clamp(0., 1.);
                let v = (v + self.dice(7) * 0.4 * k).clamp(0., 1.);
                Some(super::color::from_hsv([h, s, v]))
            }
            _ => None,
        };
        (self.mirror.copies(at).into_iter())
            .map(|(at, turn, flip)| {
                let (s, c) = (turn + angle).to_radians().sin_cos();
                Dab {
                    at,
                    r: (r * small).max(0.5),
                    turn: [c, s],
                    flip,
                    tint,
                    seed: self.count,
                }
            })
            .collect()
    }
    /// Peso da ponta em um ponto, contado do centro dela.
    fn shape(&self, d: &Dab, dx: f32, dy: f32) -> f32 {
        let b = &self.brush;
        let [c, s] = d.turn;
        let (u, v) = (dx * c + dy * s, dy * c - dx * s);
        let v = v / b.round.clamp(0.05, 1.);
        let hard = b.hard.clamp(0., 1.);
        let far = u.hypot(v);
        match b.tip {
            1 => weight(u.abs().max(v.abs()) * 1.12, d.r, hard),
            2 => {
                // Pingos soltos, mais raros perto da borda.
                let w = weight(far, d.r, hard);
                let g = super::effects::grain(
                    (u.floor() as i32).wrapping_mul(31) ^ d.seed,
                    v.floor() as i32,
                );
                if g * 0.5 + 0.5 < w * 0.3 { 1. } else { 0. }
            }
            3 => {
                let w = weight(far, d.r, hard);
                let cell = |k: f32| {
                    super::effects::grain(
                        (u / k).floor() as i32 ^ (d.seed & 7),
                        (v / k).floor() as i32,
                    )
                };
                let g = cell(2.) * 0.6 + cell(5.) * 0.4;
                w * ((g + 0.55) * 1.6).clamp(0., 1.)
            }
            4 => {
                let turn =
                    v.atan2(u).rem_euclid(std::f32::consts::TAU / 5.) - std::f32::consts::PI / 5.;
                // Borda da estrela na direção deste ponto.
                let (a, b) = (std::f32::consts::PI / 5., 0.42_f32);
                let t = turn.abs();
                let edge = b * a.sin()
                    / (t.sin() * (b * a.cos() - 1.).abs() + b * a.sin() * t.cos()).max(1e-4);
                (d.r * edge.min(1.) + 0.5 - far).clamp(0., 1.)
            }
            _ => weight(far, d.r, hard),
        }
    }
    fn gap(&self, press: f32) -> f32 {
        (self.radius(press) * 2. * self.brush.spacing.clamp(0.02, 2.)).max(0.5)
    }
    fn stamp(&mut self, d: &Dab) -> Area {
        let [cx, cy] = d.at;
        let r = d.r * if self.brush.tip == 1 { 1.3 } else { 1. };
        let area = Area::new(
            (cx - r - 1.).floor() as i32,
            (cy - r - 1.).floor() as i32,
            (cx + r + 1.).ceil() as i32,
            (cy + r + 1.).ceil() as i32,
        );
        let flow = self.brush.flow.clamp(0.01, 1.);
        let grain = self.brush.grain.clamp(0., 1.);
        // A cor de baixo do centro diz o que apagar.
        let near = match self.act {
            Act::Match(t) => {
                let c = self.base.get(cx.floor() as i32, cy.floor() as i32);
                Some((c, i32::from(t)))
            }
            _ => None,
        };
        let mut cover = std::mem::take(&mut self.cover);
        let mut tints = std::mem::take(&mut self.tints);
        for key in area.tiles() {
            let whole = Area::tile(key);
            let tile =
                (cover.entry(key)).or_insert_with(|| vec![0.; (TILE * TILE) as usize].into());
            let mut colors = d.tint.map(|_| {
                (tints.entry(key)).or_insert_with(|| vec![[0.; 3]; (TILE * TILE) as usize].into())
            });
            let a = whole.cross(area);
            for y in a.y0..a.y1 {
                let dy = y as f32 + 0.5 - cy;
                for x in a.x0..a.x1 {
                    let dx = x as f32 + 0.5 - cx;
                    let mut w = self.shape(d, if d.flip { -dx } else { dx }, dy) * flow;
                    if w <= 0. {
                        continue;
                    }
                    if grain > 0. {
                        let g = super::effects::grain(x.div_euclid(2), y.div_euclid(2)) * 0.6
                            + super::effects::grain(x.div_euclid(5), y.div_euclid(5)) * 0.4;
                        w *= (1. - grain * (g + 0.6).clamp(0., 1.)).max(0.);
                    }
                    if let Some((c, t)) = near {
                        let p = self.base.get(x, y);
                        let far = (0..3)
                            .map(|i| i32::from(p[i].abs_diff(c[i])))
                            .max()
                            .unwrap_or(0);
                        w *= ((t * 5 / 4 - far) as f32 / (t as f32 / 4.).max(1.)).clamp(0., 1.);
                    }
                    let i = whole.index(x, y);
                    let new = tile[i] + (1. - tile[i]) * w;
                    if let (Some(list), Some(c)) = (&mut colors, d.tint)
                        && new > 0.
                    {
                        let k = w / new;
                        for n in 0..3 {
                            list[i][n] += (c[n] - list[i][n]) * k.min(1.);
                        }
                    }
                    tile[i] = new;
                }
            }
        }
        self.cover = cover;
        self.tints = tints;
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
            Act::Paint(c) => {
                let key = [x.div_euclid(TILE), y.div_euclid(TILE)];
                let c = match self.tints.get(&key) {
                    Some(list) => {
                        let t = list[Area::tile(key).index(x, y)];
                        let v = |i: usize| (t[i] * 255. + 0.5) as u8;
                        [v(0), v(1), v(2), c[3]]
                    }
                    None => c,
                };
                dye(p, c, k, self.keep_alpha)
            }
            Act::Mark => dye(p, [235, 40, 90, 150], k, false),
            Act::Restore => {
                let old = self.past.as_ref().map_or([0; 4], |b| b.get(x, y));
                let new = super::fill::between(*p, old, k);
                let a = p[3];
                *p = new;
                if self.keep_alpha {
                    p[3] = a;
                }
            }
            Act::Sponge(more) => {
                let c = [p[0], p[1], p[2]].map(|v| f32::from(v) / 255.);
                let y = super::blend::luma(c);
                let k = if more { 1. + k * 0.6 } else { 1. - k * 0.8 };
                for i in 0..3 {
                    p[i] = ((y + (c[i] - y) * k).clamp(0., 1.) * 255. + 0.5) as u8;
                }
            }
            Act::Erase | Act::Match(_) if !self.keep_alpha => {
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
        if let Act::Push | Act::Swell | Act::Shrink | Act::Swirl = self.act {
            return self.bend(px, area, &old, [cx, cy], r);
        }
        if self.act == Act::Sharpen {
            super::effects::blur(&mut new, area.w() as usize, area.h() as usize, 2.);
            for (n, o) in new.iter_mut().zip(&old) {
                *n = std::array::from_fn(|c| {
                    if c == 3 {
                        o[3]
                    } else {
                        (o[c] + (o[c] - n[c]) * 0.8).clamp(0., 255. * o[3])
                    }
                });
            }
        } else if self.act == Act::Blur {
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
        px.put(&bytes(&out), area);
        self.held = out;
    }
    /// Entorta a pintura sob o pincel: cada ponto passa a mostrar o que estava em outro lugar.
    fn bend(&self, px: &mut Pixels, area: Area, old: &[[f32; 4]], [cx, cy]: [f32; 2], r: f32) {
        let force = self.brush.opacity.clamp(0., 1.);
        let push = [cx - self.from[0], cy - self.from[1]];
        let read = |x: f32, y: f32| -> [f32; 4] {
            let (x, y) = (x - 0.5 - area.x0 as f32, y - 0.5 - area.y0 as f32);
            let (fx, fy) = (x.floor(), y.floor());
            let (kx, ky) = (x - fx, y - fy);
            let at = |i: i32, j: i32| {
                let (x, y) = (
                    (fx as i32 + i).clamp(0, area.w() - 1),
                    (fy as i32 + j).clamp(0, area.h() - 1),
                );
                old[(y * area.w() + x) as usize]
            };
            let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
            std::array::from_fn(|i| {
                (a[i] * (1. - kx) + b[i] * kx) * (1. - ky) + (c[i] * (1. - kx) + d[i] * kx) * ky
            })
        };
        let mut out = Vec::with_capacity(old.len());
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (dx, dy) = (px - cx, py - cy);
                let far = dx.hypot(dy);
                let k = (1. - (far / r).powi(2)).max(0.).powi(2) * self.picked(x, y);
                let i = area.index(x, y);
                if k <= 0. {
                    out.push(old[i]);
                    continue;
                }
                let step = k * force * 0.12;
                let (sx, sy) = match self.act {
                    Act::Push => (px - push[0] * k * force, py - push[1] * k * force),
                    Act::Swell => (px - dx * step, py - dy * step),
                    Act::Shrink => (px + dx * step, py + dy * step),
                    _ => {
                        let (s, c) = (step * 0.9).sin_cos();
                        (cx + dx * c + dy * s, cy + dy * c - dx * s)
                    }
                };
                out.push(read(sx, sy));
            }
        }
        px.put(&bytes(&out), area);
    }
}
fn bytes(px: &[[f32; 4]]) -> Vec<u8> {
    px.iter()
        .flat_map(|p| {
            let a = p[3];
            if a < 0.002 {
                return [0; 4];
            }
            let c = |i: usize| (p[i] / a + 0.5).clamp(0., 255.) as u8;
            [c(0), c(1), c(2), (a * 255. + 0.5).min(255.) as u8]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_paints_and_mirrors_repeat_it() {
        for (name, b) in presets() {
            let mut px = Pixels::default();
            let mut s = Stroke::new(
                Act::Paint([200, 40, 30, 255]),
                b,
                &px.clone(),
                [0; 2],
                None,
                false,
            );
            s.mirror = Mirror::Four([200., 200.]);
            s.to(&mut px, [60., 60.], 1., false);
            s.to(&mut px, [150., 90.], 1., true);
            px.trim();
            let e = px.extent().expect(name);
            assert!(
                e.x1 > 200 && e.y1 > 200 && e.x0 < 200 && e.y0 < 200,
                "{name} {e:?}"
            );
        }
        // Sem sorteio na forma, a cópia é igual ao original virado.
        let mut px = Pixels::default();
        let b = Brush {
            round: 0.3,
            angle: 30.,
            hard: 1.,
            smooth: 0.,
            ..Brush::default()
        };
        let mut s = Stroke::new(
            Act::Paint([9, 9, 9, 255]),
            b,
            &px.clone(),
            [0; 2],
            None,
            false,
        );
        s.mirror = Mirror::Sides([100., 0.]);
        s.to(&mut px, [60., 50.], 1., false);
        s.to(&mut px, [70., 80.], 1., true);
        for (x, y) in [(60, 50), (52, 45), (68, 77), (75, 84)] {
            assert_eq!(px.get(x, y), px.get(199 - x, y), "{x},{y}");
        }
    }
    #[test]
    fn local_brushes_do_what_they_say() {
        let mut base = Pixels::default();
        base.fill(Area::new(0, 0, 50, 100), [200, 30, 30, 255]);
        base.fill(Area::new(50, 0, 100, 100), [30, 60, 200, 255]);
        let b = Brush {
            size: 40.,
            smooth: 0.,
            ..Brush::default()
        };
        let go = |act, path: &[[f32; 2]]| {
            let mut px = base.clone();
            let mut s =
                Stroke::new(act, b, &base, [0; 2], None, false).with_past(Pixels::default());
            for (i, p) in path.iter().enumerate() {
                s.to(&mut px, *p, 1., i + 1 == path.len());
            }
            px
        };
        // Apaga só o vermelho, mesmo com o pincel em cima das duas cores.
        let p = go(Act::Match(40), &[[45., 50.]]);
        assert_eq!((p.get(45, 50)[3], p.get(55, 50)[3]), (0, 255));
        let p = go(Act::Restore, &[[45., 50.]]);
        assert_eq!(p.get(45, 50)[3], 0);
        let p = go(Act::Sponge(false), &[[45., 50.]]);
        assert!(p.get(45, 50)[0] < 200 && p.get(45, 50)[1] > 30);
        // Empurrar leva o vermelho para dentro do azul.
        let p = go(Act::Push, &[[40., 50.], [50., 50.], [60., 50.]]);
        assert!(p.get(55, 50)[0] > 150 && p.get(55, 90) == base.get(55, 90));
        for act in [Act::Swell, Act::Shrink, Act::Swirl, Act::Sharpen] {
            assert!(go(act, &[[45., 50.], [46., 52.]]) != base, "{act:?}");
        }
    }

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
