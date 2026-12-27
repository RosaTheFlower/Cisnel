// SPDX-License-Identifier: GPL-3.0-or-later
//! Transformação de camadas: tamanho, giro, inclinação, distorção, perspectiva e malha.
//! A pintura é sempre refeita a partir da original, então ajustar de novo não gasta a imagem.
use super::pixels::{Area, Pixels};
use super::{Art, fill};
use crate::theme::{CLARO, SELECAO};
use eframe::egui::{
    self, Color32, CursorIcon, Modifiers, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use std::sync::Arc;

type P = [f64; 2];

/// Número da alça do ponto central.
pub(crate) const PIVOT: usize = 99;
/// Leva um ponto da transformação até a tela.
pub(crate) type Seen<'a> = &'a dyn Fn(P) -> Pos2;

/// Deformação feita antes do tamanho e do giro, nas medidas da pintura original.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Bend {
    #[default]
    None,
    /// Os quatro cantos em qualquer lugar, na ordem do relógio.
    Corners([P; 4]),
    /// Dezesseis pontos de uma superfície curva, por linhas.
    Mesh([P; 16]),
}
/// Camadas antes de transformar e a posição pedida.
#[derive(Clone)]
pub(crate) struct Turn {
    pub before: Arc<Art>,
    pub ids: Vec<u32>,
    pub area: Area,
    pub center: P,
    pub scale: P,
    pub angle: f64,
    pub bend: Bend,
    /// O que os cantos fazem: 0 tamanho, 1 inclinar, 2 distorcer, 3 perspectiva, 4 malha.
    pub mode: usize,
    /// Ponto em volta do qual tudo gira, de 0 a 1 dentro da área.
    pub pivot: P,
}
pub(crate) const MODES: [(&str, &str); 5] = [
    ("Livre", "Tamanho e giro"),
    ("Inclinar", "Os lados deslizam"),
    ("Distorcer", "Cada canto vai para onde quiser"),
    ("Perspectiva", "Um lado cresce ou diminui por igual"),
    ("Malha", "Dezesseis pontos entortam a imagem"),
];
fn box_corners(a: Area) -> [P; 4] {
    [[a.x0, a.y0], [a.x1, a.y0], [a.x1, a.y1], [a.x0, a.y1]].map(|p| p.map(f64::from))
}
/// Matriz de projeção que leva o quadrado de lado 1 aos quatro pontos.
fn project([a, b, c, d]: [P; 4]) -> [f64; 8] {
    let s = [a[0] - b[0] + c[0] - d[0], a[1] - b[1] + c[1] - d[1]];
    let (u, v) = ([b[0] - c[0], b[1] - c[1]], [d[0] - c[0], d[1] - c[1]]);
    let det = u[0] * v[1] - u[1] * v[0];
    let det = if det.abs() < 1e-9 { 1e-9 } else { det };
    let g = (s[0] * v[1] - s[1] * v[0]) / det;
    let h = (u[0] * s[1] - u[1] * s[0]) / det;
    [
        b[0] - a[0] + g * b[0],
        d[0] - a[0] + h * d[0],
        a[0],
        b[1] - a[1] + g * b[1],
        d[1] - a[1] + h * d[1],
        a[1],
        g,
        h,
    ]
}
fn through(m: &[f64; 8], [x, y]: P) -> P {
    let w = m[6] * x + m[7] * y + 1.;
    let w = if w.abs() < 1e-9 { 1e-9 } else { w };
    [
        (m[0] * x + m[1] * y + m[2]) / w,
        (m[3] * x + m[4] * y + m[5]) / w,
    ]
}
fn invert(m: &[f64; 8]) -> [f64; 8] {
    let [a, b, c, d, e, f, g, h] = *m;
    let k = a * e - b * d;
    let k = if k.abs() < 1e-12 { 1e-12 } else { k };
    [
        (e - f * h) / k,
        (c * h - b) / k,
        (b * f - c * e) / k,
        (f * g - d) / k,
        (a - c * g) / k,
        (c * d - a * f) / k,
        (d * h - e * g) / k,
        (b * g - a * h) / k,
    ]
}
/// Os pontos de controle em repouso.
pub(crate) fn flat_mesh(a: Area) -> [P; 16] {
    let (w, h) = (f64::from(a.w()), f64::from(a.h()));
    std::array::from_fn(|i| {
        [
            f64::from(a.x0) + w * (i % 4) as f64 / 3.,
            f64::from(a.y0) + h * (i / 4) as f64 / 3.,
        ]
    })
}
/// Superfície que passa pelos dezesseis pontos.
fn surface(m: &[P; 16], [u, v]: P) -> P {
    // Curva de Lagrange de terceiro grau, com os pontos em 0, 1/3, 2/3 e 1.
    let base = |t: f64| {
        let (a, b, c, d) = (t, t - 1. / 3., t - 2. / 3., t - 1.);
        [
            -4.5 * b * c * d,
            13.5 * a * c * d,
            -13.5 * a * b * d,
            4.5 * a * b * c,
        ]
    };
    let (p, q) = (base(u), base(v));
    let mut out = [0.; 2];
    for (i, m) in m.iter().enumerate() {
        let k = p[i % 4] * q[i / 4];
        out[0] += m[0] * k;
        out[1] += m[1] * k;
    }
    out
}
impl Turn {
    pub fn new(before: Arc<Art>, ids: Vec<u32>, area: Area) -> Self {
        let mut t = Self {
            before,
            ids,
            area,
            center: [0.; 2],
            scale: [1.; 2],
            angle: 0.,
            bend: Bend::None,
            mode: 0,
            pivot: [0.5; 2],
        };
        t.center = t.middle();
        t
    }
    pub fn middle(&self) -> P {
        let a = self.area;
        [f64::from(a.x0 + a.x1) / 2., f64::from(a.y0 + a.y1) / 2.]
    }
    fn unit(&self, [x, y]: P) -> P {
        let a = self.area;
        [
            (x - f64::from(a.x0)) / f64::from(a.w().max(1)),
            (y - f64::from(a.y0)) / f64::from(a.h().max(1)),
        ]
    }
    /// Tamanho e giro, sem a deformação.
    pub fn carry(&self, [x, y]: P) -> P {
        let (s, c) = self.angle.to_radians().sin_cos();
        let m = self.middle();
        let (x, y) = ((x - m[0]) * self.scale[0], (y - m[1]) * self.scale[1]);
        [
            self.center[0] + c * x - s * y,
            self.center[1] + s * x + c * y,
        ]
    }
    /// Onde o ponto central está agora.
    pub fn pivot_at(&self) -> P {
        let a = self.area;
        self.carry([
            f64::from(a.x0) + self.pivot[0] * f64::from(a.w()),
            f64::from(a.y0) + self.pivot[1] * f64::from(a.h()),
        ])
    }
    /// Gira até `angle` sem tirar do lugar o ponto central, que está em `at`.
    pub fn spin(&mut self, angle: f64, at: P) {
        self.angle = angle;
        let now = self.pivot_at();
        for k in 0..2 {
            self.center[k] += at[k] - now[k];
        }
    }
    /// O desenho é o mesmo. O ponto central não conta.
    pub fn same(&self, o: &Self) -> bool {
        (self.center, self.scale, self.angle, self.bend) == (o.center, o.scale, o.angle, o.bend)
    }
    pub fn uncarry(&self, [x, y]: P) -> P {
        let (s, c) = self.angle.to_radians().sin_cos();
        let m = self.middle();
        let (x, y) = (x - self.center[0], y - self.center[1]);
        [
            m[0] + (c * x + s * y) / self.scale[0],
            m[1] + (c * y - s * x) / self.scale[1],
        ]
    }
    pub fn place(&self, p: P) -> P {
        self.carry(match &self.bend {
            Bend::None => p,
            Bend::Corners(q) => through(&project(*q), self.unit(p)),
            Bend::Mesh(m) => surface(m, self.unit(p)),
        })
    }
    /// Contorno do que vai ser desenhado, em volta de `a`.
    pub fn outline(&self, a: Area) -> Vec<P> {
        let c = box_corners(a);
        let n = if matches!(self.bend, Bend::Mesh(_)) {
            16
        } else {
            1
        };
        (0..4)
            .flat_map(|i| {
                let (p, q) = (c[i], c[(i + 1) % 4]);
                (0..n).map(move |k| {
                    let t = f64::from(k) / f64::from(n);
                    [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
                })
            })
            .map(|p| self.place(p))
            .collect()
    }
    /// Lugar de cada alça. As da malha são os dezesseis pontos.
    pub fn handles(&self) -> Vec<P> {
        if let Bend::Mesh(m) = &self.bend {
            return m.iter().map(|&p| self.carry(p)).collect();
        }
        let a = self.area;
        (super::view::EDGES.iter())
            .map(|e| {
                self.place([
                    f64::from(a.x0) + e[0] * f64::from(a.w()),
                    f64::from(a.y0) + e[1] * f64::from(a.h()),
                ])
            })
            .collect()
    }
    pub fn set_mode(&mut self, mode: usize) {
        self.mode = mode;
        match mode {
            1..=3 if !matches!(self.bend, Bend::Corners(_)) => {
                self.bend = Bend::Corners(box_corners(self.area));
            }
            4 if !matches!(self.bend, Bend::Mesh(_)) => {
                // A malha começa da forma que a imagem já tem.
                let flat = flat_mesh(self.area);
                self.bend = Bend::Mesh(match &self.bend {
                    Bend::Corners(q) => {
                        let m = project(*q);
                        flat.map(|p| through(&m, self.unit(p)))
                    }
                    _ => flat,
                });
            }
            _ => {}
        }
    }
    /// Puxa a alça `h` da deformação. `from` e `at` estão na prancheta.
    pub fn bend_to(&self, h: usize, from: P, at: P) -> Option<Bend> {
        let (a, b) = (self.uncarry(from), self.uncarry(at));
        let d = [b[0] - a[0], b[1] - a[1]];
        match &self.bend {
            Bend::Mesh(m) => {
                let mut m = *m;
                m.get_mut(h)?.iter_mut().zip(d).for_each(|(v, d)| *v += d);
                Some(Bend::Mesh(m))
            }
            Bend::Corners(q) => {
                let mut q = *q;
                let mut add = |i: usize, d: P| {
                    q[i % 4][0] += d[0];
                    q[i % 4][1] += d[1];
                };
                let i = h / 2;
                match (h.is_multiple_of(2), self.mode) {
                    (true, 3) => {
                        // O canto vizinho faz o contrário, no sentido em que mais se puxou.
                        let flat = d[0].abs() > d[1].abs();
                        let near = if flat == i.is_multiple_of(2) {
                            i + 1
                        } else {
                            i + 3
                        };
                        let d = if flat { [d[0], 0.] } else { [0., d[1]] };
                        add(i, d);
                        add(near, d.map(|v| -v));
                    }
                    (true, _) => add(i, d),
                    (false, 1) => {
                        // Um lado desliza na própria direção.
                        let d = if i.is_multiple_of(2) {
                            [d[0], 0.]
                        } else {
                            [0., d[1]]
                        };
                        add(i, d);
                        add(i + 1, d);
                    }
                    (false, _) => {
                        add(i, d);
                        add(i + 1, d);
                    }
                }
                Some(Bend::Corners(q))
            }
            Bend::None => None,
        }
    }
    /// Refaz os pontos de uma camada, com a pintura contada na prancheta.
    fn redo(&self, px: &Pixels, [ox, oy]: [i32; 2]) -> Pixels {
        let Some(from) = px.extent() else {
            return Pixels::default();
        };
        let here = from.shift([ox, oy]);
        let (ox, oy) = (f64::from(ox), f64::from(oy));
        let round = |c: &[P]| {
            let low = |k: usize| c.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
            let high = |k: usize| c.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
            // Um resíduo da conta não pode criar uma fileira a mais. E nada cresce sem limite.
            let cut = |v: f64| v.clamp(-30_000., 30_000.);
            Area::new(
                cut(low(0) + 1e-6).floor() as i32,
                cut(low(1) + 1e-6).floor() as i32,
                cut(high(0) - 1e-6).ceil() as i32,
                cut(high(1) - 1e-6).ceil() as i32,
            )
        };
        let reach = |to: Area| {
            let m = self.middle().map(|v| v as i32);
            let room = Area::new(m[0], m[1], m[0] + 1, m[1] + 1).grow(12_000);
            to.cross(room)
        };
        match &self.bend {
            Bend::None => {
                let to = reach(round(&box_corners(here).map(|p| self.carry(p))));
                let back = |x: f64, y: f64| {
                    let [x, y] = self.uncarry([x, y]);
                    [x - ox, y - oy]
                };
                fill::warp(px, from, back, to)
            }
            Bend::Corners(q) => {
                let m = invert(&project(*q));
                let to = reach(round(&box_corners(here).map(|p| self.place(p))));
                let (a, w, h) = (self.area, self.area.w(), self.area.h());
                let back = |x: f64, y: f64| {
                    let [u, v] = through(&m, self.uncarry([x, y]));
                    [
                        u * f64::from(w) + f64::from(a.x0) - ox,
                        v * f64::from(h) + f64::from(a.y0) - oy,
                    ]
                };
                fill::warp(px, from, back, to)
            }
            Bend::Mesh(_) => {
                const N: usize = 24;
                let grid: Vec<(P, P)> = (0..=N)
                    .flat_map(|j| (0..=N).map(move |i| [i as f64 / N as f64, j as f64 / N as f64]))
                    .map(|[u, v]| {
                        let p = [
                            f64::from(here.x0) + u * f64::from(here.w()),
                            f64::from(here.y0) + v * f64::from(here.h()),
                        ];
                        (self.place(p), p)
                    })
                    .collect();
                let points: Vec<P> = grid.iter().map(|g| g.0).collect();
                let to = reach(round(&points));
                let map = lookup(&grid, N, to);
                let back = |x: f64, y: f64| {
                    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
                    if !to.has(cx, cy) {
                        return [-1e7; 2];
                    }
                    let i = to.index(cx, cy);
                    let p = map[i];
                    if p[0] < -1e6 {
                        return [-1e7; 2];
                    }
                    // Dentro do ponto, acompanha a inclinação dos vizinhos.
                    let slope = |j: Option<usize>| {
                        j.and_then(|j| map.get(j))
                            .filter(|q| q[0] > -1e6)
                            .map_or([0.; 2], |q| [q[0] - p[0], q[1] - p[1]])
                    };
                    let right = slope((cx + 1 < to.x1).then_some(i + 1));
                    let down = slope((cy + 1 < to.y1).then(|| i + to.w() as usize));
                    let (fx, fy) = (x - f64::from(cx) - 0.5, y - f64::from(cy) - 0.5);
                    [0, 1]
                        .map(|k| p[k] + right[k] * fx + down[k] * fy - if k == 0 { ox } else { oy })
                };
                fill::warp(px, from, back, to)
            }
        }
    }
    /// Redesenha as camadas a partir das originais.
    pub fn draw(&self) -> Art {
        let mut art = (*self.before).clone();
        let dpi = art.dpi;
        for id in &self.ids {
            let Some(l) = art.get_mut(*id) else {
                continue;
            };
            let offset = l.offset;
            if let Some(list) = &mut l.object {
                // A peça continua sendo um desenho: quem muda são os traços.
                let mm = 25.4 / f64::from(dpi);
                for s in Arc::make_mut(list) {
                    s.transform(|q| {
                        let q = [0, 1].map(|k| q[k] / mm + f64::from(offset[k]));
                        self.place(q).map(|v| v * mm)
                    });
                    s.angle = crate::model::turn_angle(s.angle + self.angle);
                    if self.bend != Bend::None {
                        // Letras tortas não voltam a ser texto.
                        s.text = None;
                    }
                }
                l.pixels = Pixels::default();
            } else {
                l.pixels = self.redo(&l.pixels, offset);
            }
            if let Some(m) = &mut l.mask {
                m.pixels = self.redo(&m.pixels, offset);
            }
            l.offset = [0; 2];
        }
        art.redraw_objects();
        art
    }
}
/// De onde vem cada ponto de `to`, pintando triângulo por triângulo.
fn lookup(grid: &[(P, P)], n: usize, to: Area) -> Vec<P> {
    let mut out = vec![[-1e7; 2]; to.len()];
    let mut paint = |t: [(P, P); 3]| {
        let [a, b, c] = t.map(|t| t.0);
        let det = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if det.abs() < 1e-9 {
            return;
        }
        let low = |k: usize| a[k].min(b[k]).min(c[k]);
        let high = |k: usize| a[k].max(b[k]).max(c[k]);
        let room = Area::new(
            low(0).floor() as i32,
            low(1).floor() as i32,
            high(0).ceil() as i32 + 1,
            high(1).ceil() as i32 + 1,
        )
        .cross(to);
        for y in room.y0..room.y1 {
            for x in room.x0..room.x1 {
                let p = [f64::from(x) + 0.5 - a[0], f64::from(y) + 0.5 - a[1]];
                let u = (p[0] * (c[1] - a[1]) - p[1] * (c[0] - a[0])) / det;
                let v = ((b[0] - a[0]) * p[1] - (b[1] - a[1]) * p[0]) / det;
                // Uma folga mínima fecha a costura entre triângulos.
                if u >= -1e-6 && v >= -1e-6 && u + v <= 1. + 1e-6 {
                    let s = |k: usize| {
                        t[0].1[k] + (t[1].1[k] - t[0].1[k]) * u + (t[2].1[k] - t[0].1[k]) * v
                    };
                    out[to.index(x, y)] = [s(0), s(1)];
                }
            }
        }
    };
    for j in 0..n {
        for i in 0..n {
            let at = |i: usize, j: usize| grid[j * (n + 1) + i];
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            paint([a, b, c]);
            paint([a, c, d]);
        }
    }
    out
}

/// Alças, desenho e opções, iguais no Avançado e no Desenhar.
impl Turn {
    /// Puxa a alça `handle` de `from` até `at`. Parte sempre do começo do arraste.
    pub fn pull(&self, handle: usize, from: P, at: P, m: Modifiers) -> Self {
        let (shift, alt) = (m.shift, m.alt);
        let mut new = self.clone();
        // Ctrl entorta sem trocar o modo na barra: lados inclinam, cantos vão para onde quiser.
        let ctrl = (m.ctrl || m.command) && self.mode == 0 && handle < 8;
        if ctrl {
            new.set_mode(if handle.is_multiple_of(2) { 2 } else { 1 });
            if let Some(b) = new.bend_to(handle, from, at) {
                new.bend = b;
            }
        }
        match handle {
            _ if ctrl => {}
            PIVOT => {
                let p = self.unit(self.uncarry(at));
                // Perto de um canto, de um lado ou do meio, o ponto encaixa.
                new.pivot = p.map(|v| {
                    let near = [0., 0.5, 1.].into_iter().find(|s| (v - s).abs() < 0.03);
                    near.filter(|_| !alt).unwrap_or(v)
                });
            }
            9 => new.center = [0, 1].map(|k| self.center[k] + at[k] - from[k]),
            8 => {
                let c = self.pivot_at();
                let turn = |p: [f64; 2]| (p[1] - c[1]).atan2(p[0] - c[0]).to_degrees();
                new.angle = self.angle + turn(at) - turn(from);
                if shift {
                    new.angle = (new.angle / 15.).round() * 15.;
                }
                new.spin((new.angle + 180.).rem_euclid(360.) - 180., c);
            }
            h if self.mode != 0 => {
                if let Some(b) = self.bend_to(h - if h >= 10 { 10 } else { 0 }, from, at) {
                    new.bend = b;
                }
            }
            h => {
                let e = super::view::EDGES[h];
                let a = self.area;
                let size = [f64::from(a.w()), f64::from(a.h())];
                let to = |e: [f64; 2]| {
                    [
                        f64::from(a.x0) + e[0] * size[0],
                        f64::from(a.y0) + e[1] * size[1],
                    ]
                };
                // O lado oposto fica parado; com Alt, fica o centro.
                let fixed = if alt {
                    [0.5; 2]
                } else {
                    [1. - e[0], 1. - e[1]]
                };
                let anchor = self.carry(to(fixed));
                let (s, c) = self.angle.to_radians().sin_cos();
                let (dx, dy) = (at[0] - anchor[0], at[1] - anchor[1]);
                let own = [c * dx + s * dy, c * dy - s * dx];
                for k in 0..2 {
                    let span = (e[k] - fixed[k]) * size[k];
                    if e[k] != 0.5 && span != 0. {
                        let v = own[k] / span;
                        new.scale[k] = if v.abs() < 0.01 {
                            0.01_f64.copysign(v)
                        } else {
                            v
                        };
                    }
                }
                let corner = e[0] != 0.5 && e[1] != 0.5;
                if corner && !shift {
                    // Os cantos guardam a proporção; Shift solta.
                    let k = [0, 1].map(|k| new.scale[k] / self.scale[k]);
                    let k = if k[0].abs() > k[1].abs() { k[0] } else { k[1] };
                    new.scale = self.scale.map(|v| v * k);
                }
                let moved = new.carry(to(fixed));
                for k in 0..2 {
                    new.center[k] += anchor[k] - moved[k];
                }
            }
        }
        new
    }
    /// Alça de girar e o ponto da borda de onde ela sai.
    fn knob(&self, seen: Seen) -> (Pos2, Pos2) {
        let a = self.area;
        let top = seen(self.place([f64::from(a.x0 + a.x1) / 2., f64::from(a.y0)]));
        let d = top - seen(self.center);
        let d = if d.length() < 1. {
            vec2(0., -1.)
        } else {
            d.normalized()
        };
        (top + d * 26., top)
    }
    /// Alça sob o ponteiro: 0 a 7 na borda, 8 gira, 9 move, de 10 em diante a malha.
    pub fn grip(&self, seen: Seen, p: Pos2, pivot: bool) -> usize {
        if pivot && seen(self.pivot_at()).distance(p) < 10. {
            return PIVOT;
        }
        if self.knob(seen).0.distance(p) < 12. {
            return 8;
        }
        let spots: Vec<Pos2> = self.handles().into_iter().map(seen).collect();
        if spots.len() == 16 {
            let near = |i: &usize| spots[*i].distance(p);
            if let Some(i) = (0..16).min_by(|a, b| near(a).total_cmp(&near(b)))
                && near(&i) < 12.
            {
                return 10 + i;
            }
        } else {
            // Os cantos ganham dos lados quando a peça é pequena.
            for h in [0, 2, 4, 6, 1, 3, 5, 7] {
                if spots[h].distance(p) < 10. {
                    return h;
                }
            }
        }
        // Dentro do contorno move; fora dele, gira.
        let ring: Vec<Pos2> = self.outline(self.area).into_iter().map(seen).collect();
        let mut inside = false;
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
        }
        if inside { 9 } else { 8 }
    }
    pub fn cursor(&self, seen: Seen, p: Pos2, pivot: bool) -> CursorIcon {
        match self.grip(seen, p, pivot) {
            8 if self.mode == 0 => CursorIcon::Grab,
            8 => CursorIcon::Default,
            9 | PIVOT => CursorIcon::Move,
            _ => CursorIcon::Crosshair,
        }
    }
    pub fn paint(&self, p: &egui::Painter, seen: Seen, pivot: bool) {
        let two = |points: Vec<Pos2>| {
            let wide = Stroke::new(3_f32, Color32::WHITE);
            p.add(Shape::line(points.clone(), wide));
            p.add(Shape::line(points, Stroke::new(1.25_f32, SELECAO)));
        };
        let mut ring: Vec<_> = self.outline(self.area).into_iter().map(seen).collect();
        ring.push(ring[0]);
        two(ring);
        let (knob, top) = self.knob(seen);
        two(vec![top, knob]);
        let white = Stroke::new(2_f32, Color32::WHITE);
        p.circle(knob, 6., CLARO.primaria, white);
        let spots = self.handles();
        if spots.len() == 16 {
            let thin = Stroke::new(1_f32, SELECAO);
            for k in 0..4 {
                let row: Vec<_> = (0..4).map(|i| seen(spots[k * 4 + i])).collect();
                let column: Vec<_> = (0..4).map(|i| seen(spots[i * 4 + k])).collect();
                p.add(Shape::line(row, thin));
                p.add(Shape::line(column, thin));
            }
        }
        for q in spots {
            let r = Rect::from_center_size(seen(q), Vec2::splat(9.));
            let edge = Stroke::new(1.5_f32, SELECAO);
            p.rect(r, 1., Color32::WHITE, edge, StrokeKind::Middle);
        }
        if pivot {
            paint_pivot(p, seen(self.pivot_at()));
        }
    }
    /// Modo, tamanho, giro e ponto central. Devolve se o desenho muda.
    pub fn options(&mut self, ui: &mut Ui, pivot: &mut bool) -> bool {
        use crate::ui::Check;
        let mut changed = false;
        let mut mode = self.mode;
        let list = egui::ComboBox::from_id_salt("modo da transformação")
            .selected_text(MODES[mode].0)
            .width(110.)
            .show_ui(ui, |ui| {
                for (i, (name, hint)) in MODES.into_iter().enumerate() {
                    ui.selectable_value(&mut mode, i, name).on_hover_text(hint);
                }
            });
        crate::help::spot(ui, list.response.rect, "Modo da transformação");
        if mode != self.mode {
            self.set_mode(mode);
            changed = true;
        }
        for (axis, name) in ["Largura", "Altura"].into_iter().enumerate() {
            let mut v = self.scale[axis] as f32 * 100.;
            if super::tools::field(ui, name, &mut v, -2000. ..=2000., "%", 0.5) && v.abs() >= 1. {
                self.scale[axis] = f64::from(v) / 100.;
                changed = true;
            }
        }
        let mut v = self.angle as f32;
        if super::tools::field(ui, "Giro", &mut v, -360. ..=360., "°", 0.5) {
            let at = self.pivot_at();
            self.spin(f64::from(v), at);
            changed = true;
        }
        let shown = ui
            .check(pivot, "Ponto central")
            .on_hover_text("Mostra o ponto em volta do qual tudo gira. Arraste para mudar.");
        if shown.changed() && !*pivot {
            // Escondido, o giro volta a ser em volta do meio.
            self.pivot = [0.5; 2];
        }
        changed
    }
}
/// Alvo do ponto central.
pub(crate) fn paint_pivot(p: &egui::Painter, at: Pos2) {
    for (ink, wide) in [(Color32::WHITE, 3.5_f32), (CLARO.primaria, 1.5)] {
        let line = Stroke::new(wide, ink);
        p.circle_stroke(at, 6., line);
        for d in [vec2(10., 0.), vec2(0., 10.)] {
            p.line_segment([at - d, at - d * 0.2], line);
            p.line_segment([at + d * 0.2, at + d], line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::square;
    use super::*;

    fn table() -> (Turn, u32) {
        let mut art = Art::new(100);
        let id = square(
            &mut art,
            "Q",
            Area::new(20, 30, 120, 90),
            [200, 40, 30, 255],
        );
        let area = art.extent(id).unwrap();
        (Turn::new(Arc::new(art), vec![id], area), id)
    }
    #[test]
    fn projection_goes_and_comes_back() {
        let q = [[3., 5.], [90., -4.], [110., 80.], [-6., 60.]];
        let m = project(q);
        for (p, want) in [
            ([0., 0.], q[0]),
            ([1., 0.], q[1]),
            ([1., 1.], q[2]),
            ([0., 1.], q[3]),
        ] {
            let got = through(&m, p);
            assert!((got[0] - want[0]).abs() < 1e-9 && (got[1] - want[1]).abs() < 1e-9);
        }
        let back = through(&invert(&m), through(&m, [0.3, 0.7]));
        assert!((back[0] - 0.3).abs() < 1e-9 && (back[1] - 0.7).abs() < 1e-9);
    }
    #[test]
    fn each_mode_moves_what_it_should() {
        let (mut t, id) = table();
        // Uma malha em repouso não muda nada.
        t.set_mode(4);
        let same = t.draw();
        assert_eq!(same.extent(id), Some(t.area));
        assert_eq!(same.get(id).unwrap().pixels.get(70, 60), [200, 40, 30, 255]);
        // O canto de baixo à direita sai do lugar e os outros ficam.
        let (mut t, id) = table();
        t.set_mode(2);
        t.bend = t.bend_to(4, [120., 90.], [160., 130.]).unwrap();
        let e = t.draw().extent(id).unwrap();
        assert!(
            e.x0 == 20 && e.y0 == 30 && (e.x1 - 160).abs() <= 1 && (e.y1 - 130).abs() <= 1,
            "{e:?}"
        );
        // Inclinar pelo lado de cima não muda a altura.
        let (mut t, id) = table();
        t.set_mode(1);
        t.bend = t.bend_to(1, [70., 30.], [100., 50.]).unwrap();
        let art = t.draw();
        let e = art.extent(id).unwrap();
        assert_eq!((e.y0, e.y1), (30, 90));
        assert!((e.x1 - 150).abs() <= 1 && e.x0 == 20);
        assert_eq!(art.get(id).unwrap().pixels.get(22, 32)[3], 0);
        // Perspectiva: um canto entra e o vizinho entra igual.
        let (mut t, _) = table();
        t.set_mode(3);
        t.bend = t.bend_to(0, [20., 30.], [40., 30.]).unwrap();
        let Bend::Corners(q) = t.bend else { panic!() };
        assert_eq!((q[0], q[1]), ([40., 30.], [100., 30.]));
        // Um ponto do meio da malha empurra a borda de cima para fora.
        let (mut t, id) = table();
        t.set_mode(4);
        t.bend = t.bend_to(1, [53., 30.], [53., 5.]).unwrap();
        let e = t.draw().extent(id).unwrap();
        assert!(e.y0 < 12 && e.y1 == 90, "{e:?}");
    }
}
