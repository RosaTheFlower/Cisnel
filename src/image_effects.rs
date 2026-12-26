// SPDX-License-Identifier: GPL-3.0-or-later
//! Efeitos de imagem, textura em formas, sombra desfocada e rastreamento magnético.
use crate::images::{decode, encode_pixels, raster_shape};
use crate::model::*;
use anyhow::{Context, Result, ensure};
use image::{Rgba, RgbaImage};

type Row = (&'static str, f32, f32);
/// Ajustes de imagem, com rótulo e faixa de cada controle.
pub const EFFECTS: [(&str, &[Row]); 7] = [
    ("Tons de cinza", &[("Força", 0., 100.)]),
    ("Girar as cores", &[("Matiz", 0., 100.)]),
    (
        "Brilho e contraste",
        &[
            ("Brilho", -100., 100.),
            ("Contraste", -100., 100.),
            ("Saturação", -100., 100.),
        ],
    ),
    ("Gama", &[("Força", 0., 100.)]),
    ("Inverter", &[("Força", 0., 100.)]),
    ("Sépia", &[("Força", 0., 100.)]),
    (
        "Equilíbrio de cor",
        &[
            ("Vermelho", -100., 100.),
            ("Verde", -100., 100.),
            ("Azul", -100., 100.),
        ],
    ),
];

/// Um efeito e os valores dos seus controles. `kind` é a posição em `EFFECTS`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effect {
    pub kind: usize,
    pub values: [f32; 3],
}

fn luma(c: [f32; 3]) -> f32 {
    c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114
}
/// Soma `turn` voltas ao matiz e conserva a saturação e o valor (HSV).
fn turn_hue(c: [f32; 3], turn: f32) -> [f32; 3] {
    let hi = c[0].max(c[1]).max(c[2]);
    let d = hi - c[0].min(c[1]).min(c[2]);
    if d <= 0. {
        return c;
    }
    let h = if hi == c[0] {
        (c[1] - c[2]) / d
    } else if hi == c[1] {
        (c[2] - c[0]) / d + 2.
    } else {
        (c[0] - c[1]) / d + 4.
    };
    let h = h + turn * 6.;
    [5., 3., 1.].map(|n: f32| {
        let k = (n + h).rem_euclid(6.);
        hi - d * k.min(4. - k).clamp(0., 1.)
    })
}

impl Effect {
    pub fn new(kind: usize) -> Self {
        let first = if kind == 3 { 50. } else { 0. };
        Self {
            kind,
            values: [first, 0., 0.],
        }
    }
    pub fn neutral(&self) -> bool {
        *self == Self::new(self.kind)
    }
    fn pixel(&self, c: [f32; 3]) -> [f32; 3] {
        let v = self.values;
        let k = v[0] / 100.;
        let mix = |to: [f32; 3]| std::array::from_fn(|i| c[i] + (to[i].min(1.) - c[i]) * k);
        match self.kind {
            0 => mix([luma(c); 3]),
            1 => turn_hue(c, k),
            2 => {
                let c = c.map(|x| {
                    let x = (x * (1. + k)).clamp(0., 1.);
                    ((x - 0.5) * (1. + v[1] / 100.) + 0.5).clamp(0., 1.)
                });
                let l = luma(c);
                c.map(|x| l + (x - l) * (1. + v[2] / 100.))
            }
            3 => {
                let power = if v[0] <= 50. {
                    50. / v[0].max(0.5)
                } else {
                    1. / (1. + (v[0] - 50.) / 10.)
                };
                c.map(|x| x.powf(power))
            }
            4 => mix(c.map(|x| 1. - x)),
            5 => mix([
                c[0] * 0.393 + c[1] * 0.769 + c[2] * 0.189,
                c[0] * 0.349 + c[1] * 0.686 + c[2] * 0.168,
                c[0] * 0.272 + c[1] * 0.534 + c[2] * 0.131,
            ]),
            _ => std::array::from_fn(|i| c[i] * (1. + v[i] / 100.)),
        }
    }
    fn color(&self, rgb: Color) -> Color {
        self.pixel(rgb.map(|v| f32::from(v) / 255.))
            .map(|v| (v * 255.).round().clamp(0., 255.) as u8)
    }
    /// Aplica na imagem ou nas cores do degradê.
    pub fn apply(&self, s: &Shape) -> Result<Shape> {
        let mut out = s.clone();
        if let Some(data) = &s.raster {
            let mut img = decode(data)?;
            self.pixels(&mut img);
            out.raster = Some(encode_pixels(&img)?);
            if let Some(data) = &s.undyed {
                let mut img = decode(data)?;
                self.pixels(&mut img);
                out.undyed = Some(encode_pixels(&img)?);
            }
        } else {
            out.color = self.color(s.color);
            out.appearance.gradient = s.appearance.gradient.map(|c| self.color(c));
            for (_, c) in &mut out.appearance.gradient_stops {
                *c = self.color(*c);
            }
        }
        Ok(out)
    }
    pub fn pixels(&self, img: &mut RgbaImage) {
        // Gama, inversão e tonalidade tratam cada canal à parte: uma tabela basta.
        let table = matches!(self.kind, 3 | 4 | 6).then(|| {
            let all: Vec<Color> = (0..=255).map(|v| self.color([v; 3])).collect();
            all
        });
        let mut last = ([0; 3], self.color([0; 3]));
        for p in img.pixels_mut() {
            let rgb = [p[0], p[1], p[2]];
            let c = if let Some(t) = &table {
                std::array::from_fn(|i| t[usize::from(rgb[i])][i])
            } else {
                if last.0 != rgb {
                    last = (rgb, self.color(rgb));
                }
                last.1
            };
            p.0[..3].copy_from_slice(&c);
        }
    }
}
const DPI: f64 = 300.;
/// Máscara suavizada da forma, com margem em mm.
fn mask(s: &Shape, margin: f64) -> Result<(RgbaImage, Bounds)> {
    let s = &*s.drawn();
    ensure!(s.paths.iter().all(closed), "Selecione uma forma fechada");
    let b = s.bbox().pad(margin);
    let size = b.size();
    let dpi = DPI.min(4000. * 25.4 / size[0].max(size[1]));
    let mut item = s.clone();
    item.translate([-b.min[0], -b.min[1]]);
    item.color = [0; 3];
    item.fill = true;
    item.hidden = false;
    item.no_print = false;
    item.appearance = Default::default();
    let doc = Doc {
        size: size.map(|v| v.max(1.)),
        shapes: vec![item],
        ..Default::default()
    };
    let img = image::load_from_memory(&crate::output::encode(&doc, "png", dpi.max(20.) as u32)?)?
        .into_rgba8();
    Ok((
        img,
        Bounds::between(b.min, [b.min[0] + doc.size[0], b.min[1] + doc.size[1]]),
    ))
}
/// Como o padrão se repete dentro da forma. Medidas em mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub width: f64,
    pub angle: f64,
    pub shift: Pt,
    pub mirror: [bool; 2],
    /// Altura em relação à proporção original, em %.
    pub stretch: f64,
    pub opacity: u8,
}
impl Default for Tile {
    fn default() -> Self {
        Self {
            width: 40.,
            angle: 0.,
            shift: [0.; 2],
            mirror: [false; 2],
            stretch: 100.,
            opacity: 100,
        }
    }
}
pub const PATTERNS: [&str; 12] = [
    "Listras",
    "Listras finas",
    "Diagonal",
    "Xadrez",
    "Bolinhas",
    "Bolinhas alternadas",
    "Ziguezague",
    "Escamas",
    "Losangos",
    "Vichy",
    "Colmeia",
    "Estrelas",
];
/// Padrão pronto de duas cores que emenda em todos os lados.
pub fn pattern(kind: usize, front: Color, back: Color) -> RgbaImage {
    let hex = kind == 10;
    let (w, h) = if hex { (240, 416) } else { (240, 240) };
    let inside = |x: f64, y: f64| -> f64 {
        let near = |cx: f64, cy: f64| (x - cx).hypot(y - cy);
        match kind {
            0 => f64::from(x < 0.5),
            1 => f64::from((x * 4.).fract() < 0.25),
            2 => f64::from(((x + y) * 2.).fract() < 0.5),
            3 => f64::from((x < 0.5) != (y < 0.5)),
            4 => f64::from(near(0.5, 0.5) < 0.27),
            5 => f64::from(
                near(0.5, 0.5) < 0.2
                    || [0., 1.]
                        .iter()
                        .any(|a| [0., 1.].iter().any(|b| near(*a, *b) < 0.2)),
            ),
            6 => f64::from((y * 2. + (x * 2. - 1.).abs() * 0.5).fract() < 0.5),
            7 => {
                // Fileiras sobrepostas de círculos, meio passo por fileira.
                let top = [(0.5, 0.), (0., 0.5), (1., 0.5), (0.5, 1.)]
                    .into_iter()
                    .rev()
                    .find(|&(cx, cy)| near(cx, cy) < 0.5 && y >= cy - 0.5);
                top.map_or(0., |(cx, cy)| f64::from(near(cx, cy) > 0.42))
            }
            8 => f64::from((x - 0.5).abs() + (y - 0.5).abs() < 0.5),
            9 => (f64::from(x < 0.5) + f64::from(y < 0.5)) / 2.,
            10 => {
                let y = y * 3f64.sqrt();
                let r3 = 3f64.sqrt();
                let edge = |cx: f64, cy: f64| {
                    let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
                    dx.max(dx * 0.5 + dy * r3 * 0.5)
                };
                let d = [(0.5, r3 / 2.), (0., 0.), (1., 0.), (0., r3), (1., r3)]
                    .into_iter()
                    .map(|(cx, cy)| edge(cx, cy))
                    .fold(9., f64::min);
                f64::from(d > 0.44)
            }
            _ => {
                let (dx, dy) = (x - 0.5, 0.5 - y);
                let turn = std::f64::consts::TAU / 5.;
                let a = (dx.atan2(dy)).rem_euclid(turn) - turn / 2.;
                let r = dx.hypot(dy);
                let (tip, dent) = (0.42_f64, 0.17_f64);
                // Reta entre a ponta e a reentrância da estrela.
                let half = turn / 2.;
                let t = half - a.abs();
                let limit = tip * dent * half.sin() / (dent * (half - t).sin() + tip * t.sin());
                f64::from(r < limit)
            }
        }
    };
    RgbaImage::from_fn(w, h, |px, py| {
        // Quatro amostras por pixel deixam a borda lisa.
        let mut k = 0.;
        for (a, b) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            k += inside(
                (f64::from(px) + a) / f64::from(w),
                (f64::from(py) + b) / f64::from(h),
            ) / 4.;
        }
        let c: Color = std::array::from_fn(|i| {
            (f64::from(back[i]) + (f64::from(front[i]) - f64::from(back[i])) * k).round() as u8
        });
        Rgba([c[0], c[1], c[2], 255])
    })
}
/// Repete a imagem dentro da forma.
pub fn texture(s: &Shape, src: &RgbaImage, tile: &Tile) -> Result<Shape> {
    ensure!(
        (1. ..=2000.).contains(&tile.width) && (5. ..=1000.).contains(&tile.stretch),
        "Tamanho do padrão inválido"
    );
    let (mut img, frame) = mask(s, 0.)?;
    let (sw, sh) = src.dimensions();
    let k = frame.size()[0] / f64::from(img.width());
    let per = f64::from(sw) / tile.width;
    let (sin, cos) = tile.angle.to_radians().sin_cos();
    let wrap = |v: f64, side: u32, mirror: bool| {
        let v = v.rem_euclid(f64::from(side)) as u32;
        let v = v.min(side - 1);
        if mirror { side - 1 - v } else { v }
    };
    for (x, y, p) in img.enumerate_pixels_mut() {
        if p[3] == 0 {
            continue;
        }
        let a = (f64::from(x) + 0.5) * k - tile.shift[0];
        let b = (f64::from(y) + 0.5) * k - tile.shift[1];
        let u = wrap((a * cos + b * sin) * per, sw, tile.mirror[0]);
        let v = wrap(
            (b * cos - a * sin) * per * 100. / tile.stretch,
            sh,
            tile.mirror[1],
        );
        let q = src.get_pixel(u, v);
        let alpha = (u16::from(p[3]) * u16::from(q[3]) / 255) as u8;
        *p = Rgba([q[0], q[1], q[2], alpha]);
    }
    let mut out = raster_shape(s, &img, frame)?;
    out.name = format!("Textura • {}", s.name);
    out.appearance.edge = None;
    out.appearance.opacity = tile.opacity.min(100);
    Ok(out)
}
pub fn soft_shadow(s: &Shape, offset: Pt, blur: f64, color: Color, opacity: u8) -> Result<Shape> {
    ensure!((0.1..=50.).contains(&blur), "Desfoque inválido");
    let source = s.drawn().into_owned();
    let (img, frame) = mask(&source, blur * 3.)?;
    // Desfoca em resolução menor: o resultado é o mesmo e muito mais rápido.
    let k = f64::from(img.width()) / frame.size()[0];
    let shrink = (blur * k / 4.).floor().clamp(1., 16.) as u32;
    let small = image::imageops::thumbnail(
        &img,
        (img.width() / shrink).max(2),
        (img.height() / shrink).max(2),
    );
    let sigma = blur * f64::from(small.width()) / frame.size()[0];
    let mut soft = image::imageops::blur(&small, sigma as f32);
    for p in soft.pixels_mut() {
        let a = u16::from(p[3]) * u16::from(opacity.min(100)) / 100;
        *p = Rgba([color[0], color[1], color[2], a as u8]);
    }
    let mut out = raster_shape(&source, &soft, frame)?;
    out.name = "Sombra".into();
    out.layer = s.layer;
    out.group = 0;
    out.subgroups.clear();
    out.appearance = Default::default();
    out.translate(offset);
    Ok(out)
}

/// Custo por pixel para seguir bordas entre dois cliques.
pub struct Magnet {
    pub index: usize,
    size: [usize; 2],
    cost: Vec<f32>,
    pub anchors: Vec<[usize; 2]>,
    pub trail: Vec<[usize; 2]>,
    done: Vec<usize>,
}
impl Magnet {
    pub fn new(index: usize, s: &Shape) -> Result<Self> {
        let img = decode(s.raster.as_ref().context("Selecione uma imagem")?)?;
        let side = img.width().max(img.height());
        let img = if side > 500 {
            image::imageops::thumbnail(
                &img,
                (img.width() * 500 / side).max(3),
                (img.height() * 500 / side).max(3),
            )
        } else {
            img
        };
        let (w, h) = (img.width() as usize, img.height() as usize);
        ensure!(w >= 3 && h >= 3, "Imagem pequena demais");
        let value: Vec<[f32; 4]> = img
            .pixels()
            .map(|p| {
                let a = f32::from(p[3]) / 255.;
                std::array::from_fn(|i| {
                    if i == 3 {
                        a
                    } else {
                        f32::from(p[i]) / 255. * a
                    }
                })
            })
            .collect();
        let mut edge = vec![0f32; w * h];
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let at = |dx: isize, dy: isize, c: usize| {
                    value[(y as isize + dy) as usize * w + (x as isize + dx) as usize][c]
                };
                edge[y * w + x] = (0..4)
                    .map(|c| {
                        let gx = at(1, -1, c) + 2. * at(1, 0, c) + at(1, 1, c)
                            - at(-1, -1, c)
                            - 2. * at(-1, 0, c)
                            - at(-1, 1, c);
                        let gy = at(-1, 1, c) + 2. * at(0, 1, c) + at(1, 1, c)
                            - at(-1, -1, c)
                            - 2. * at(0, -1, c)
                            - at(1, -1, c);
                        gx.hypot(gy)
                    })
                    .fold(0., f32::max);
            }
        }
        let top = edge.iter().copied().fold(0.01, f32::max);
        Ok(Self {
            index,
            size: [w, h],
            cost: edge.into_iter().map(|e| 1.02 - (e / top).min(1.)).collect(),
            anchors: vec![],
            trail: vec![],
            done: vec![],
        })
    }
    fn local(&self, s: &Shape, p: Pt) -> Option<[usize; 2]> {
        let q = &s.paths[0];
        let [a, b] = [q[1][0] - q[0][0], q[1][1] - q[0][1]];
        let [c, d] = [q[3][0] - q[0][0], q[3][1] - q[0][1]];
        let det = a * d - b * c;
        let (x, y) = (p[0] - q[0][0], p[1] - q[0][1]);
        let uv = [(x * d - y * c) / det, (y * a - x * b) / det];
        uv.iter().all(|v| (0. ..=1.).contains(v)).then(|| {
            std::array::from_fn(|i| ((uv[i] * self.size[i] as f64) as usize).min(self.size[i] - 1))
        })
    }
    pub fn point(&self, s: &Shape, p: [usize; 2]) -> Pt {
        let q = &s.paths[0];
        let [u, v]: Pt = std::array::from_fn(|i| (p[i] as f64 + 0.5) / self.size[i] as f64);
        std::array::from_fn(|i| q[0][i] + (q[1][i] - q[0][i]) * u + (q[3][i] - q[0][i]) * v)
    }
    /// Move o clique até a borda mais forte por perto.
    fn settle(&self, p: [usize; 2]) -> [usize; 2] {
        let r = (self.size[0].max(self.size[1]) / 60).max(2);
        let mut best = (f32::MAX, p);
        for y in p[1].saturating_sub(r)..=(p[1] + r).min(self.size[1] - 1) {
            for x in p[0].saturating_sub(r)..=(p[0] + r).min(self.size[0] - 1) {
                let d = (x.abs_diff(p[0]) + y.abs_diff(p[1])) as f32 / r as f32;
                let v = self.cost[y * self.size[0] + x] + d * 0.05;
                if v < best.0 {
                    best = (v, [x, y]);
                }
            }
        }
        best.1
    }
    fn route(&self, from: [usize; 2], to: [usize; 2]) -> Vec<[usize; 2]> {
        use std::collections::BinaryHeap;
        #[derive(PartialEq)]
        struct Step(f32, usize);
        impl Eq for Step {}
        impl Ord for Step {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                o.0.total_cmp(&self.0)
            }
        }
        impl PartialOrd for Step {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        let [w, h] = self.size;
        let id = |p: [usize; 2]| p[1] * w + p[0];
        let mut dist = vec![f32::MAX; w * h];
        let mut back = vec![usize::MAX; w * h];
        let mut heap = BinaryHeap::from([Step(0., id(from))]);
        dist[id(from)] = 0.;
        while let Some(Step(d, i)) = heap.pop() {
            if i == id(to) {
                break;
            }
            if d > dist[i] {
                continue;
            }
            let (x, y) = (i % w, i / w);
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = ny * w + nx;
                    let len = if nx != x && ny != y { 1.414 } else { 1. };
                    let next = d + self.cost[j] * len;
                    if next < dist[j] {
                        dist[j] = next;
                        back[j] = i;
                        heap.push(Step(next, j));
                    }
                }
            }
        }
        let mut path = vec![to];
        let mut i = id(to);
        while back[i] != usize::MAX {
            i = back[i];
            path.push([i % w, i / w]);
        }
        path.reverse();
        path
    }
    /// Retorna verdadeiro quando o clique fecha o contorno.
    pub fn click(&mut self, s: &Shape, p: Pt) -> bool {
        let Some(p) = self.local(s, p) else {
            return false;
        };
        let p = self.settle(p);
        if let Some(&first) = self.anchors.first()
            && self.anchors.len() > 2
            && first[0].abs_diff(p[0]).max(first[1].abs_diff(p[1]))
                <= self.size[0].max(self.size[1]) / 40
        {
            return true;
        }
        if let Some(&last) = self.anchors.last() {
            if last == p {
                return false;
            }
            self.done.push(self.trail.len());
            let route = self.route(last, p);
            self.trail.extend(route.into_iter().skip(1));
        } else {
            self.trail.push(p);
        }
        self.anchors.push(p);
        false
    }
    pub fn undo(&mut self) {
        self.anchors.pop();
        let keep = self.done.pop().unwrap_or(0);
        self.trail.truncate(keep);
    }
    pub fn finish(&self, s: &Shape, color: Color) -> Result<Shape> {
        ensure!(self.anchors.len() > 2, "Marque pelo menos três pontos");
        let mut trail = self.trail.clone();
        trail.extend(
            self.route(*self.anchors.last().unwrap(), self.anchors[0])
                .into_iter()
                .skip(1),
        );
        let mut path: Path = trail.into_iter().map(|p| self.point(s, p)).collect();
        if path.first() != path.last() {
            path.push(path[0]);
        }
        let pixel = distance(self.point(s, [0, 0]), self.point(s, [1, 0]));
        use geo::Simplify;
        path = geo::LineString::from(path)
            .simplify(pixel * 0.9)
            .0
            .into_iter()
            .map(|c| [c.x, c.y])
            .collect();
        ensure!(path.len() > 3, "O contorno ficou sem área");
        let mut out = Shape::new("Rastreamento magnético", vec![path], color);
        out.fill = false;
        out.no_print = true;
        out.layer = s.layer;
        Ok(out)
    }
}
/// Mantém só os pixels dentro do contorno.
pub fn keep_inside(s: &Shape, cut: &Shape) -> Result<Shape> {
    use geo::Contains;
    let mut img = decode(s.raster.as_ref().context("Selecione uma imagem")?)?;
    let q = s.paths[0].clone();
    let polys = cut.polygons();
    let (w, h) = (f64::from(img.width()), f64::from(img.height()));
    // Percorre por linha com recorte da varredura, sem testar cada pixel.
    let mut inside = vec![false; img.len() / 4];
    for y in 0..img.height() {
        let v = (f64::from(y) + 0.5) / h;
        let at = |u: f64| -> Pt {
            std::array::from_fn(|i| q[0][i] + (q[1][i] - q[0][i]) * u + (q[3][i] - q[0][i]) * v)
        };
        let (a, b) = (at(0.), at(1.));
        let mut hits = Vec::new();
        for ring in rings(&polys) {
            for e in ring.windows(2) {
                let r = [b[0] - a[0], b[1] - a[1]];
                let t = [e[1][0] - e[0][0], e[1][1] - e[0][1]];
                let det = r[0] * t[1] - r[1] * t[0];
                if det.abs() < 1e-12 {
                    continue;
                }
                let o = [e[0][0] - a[0], e[0][1] - a[1]];
                let k = (o[0] * r[1] - o[1] * r[0]) / det;
                if (0. ..1.).contains(&k) {
                    hits.push((o[0] * t[1] - o[1] * t[0]) / det);
                }
            }
        }
        hits.sort_by(f64::total_cmp);
        for x in 0..img.width() {
            let u = (f64::from(x) + 0.5) / w;
            inside[(y * img.width() + x) as usize] = hits.partition_point(|&t| t < u) % 2 == 1;
        }
    }
    debug_assert!(!polys.contains(&geo::Point::new(f64::MAX, 0.)));
    for (p, keep) in img.pixels_mut().zip(inside) {
        if !keep {
            p[3] = 0;
        }
    }
    let mut out = s.clone();
    out.raster = Some(encode_pixels(&img)?);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Area;
    fn image(f: impl Fn(u32, u32) -> [u8; 4]) -> Result<Shape> {
        let frame = Bounds::between([10., 10.], [110., 110.]);
        let img = RgbaImage::from_fn(200, 200, |x, y| Rgba(f(x, y)));
        raster_shape(&Shape::new("I", vec![frame.rect()], INK), &img, frame)
    }
    fn first(s: &Shape) -> [u8; 4] {
        decode(s.raster.as_ref().unwrap())
            .unwrap()
            .get_pixel(0, 0)
            .0
    }
    #[test]
    fn effects_follow_their_formulas() -> Result<()> {
        let s = image(|_, _| [200, 100, 50, 120])?;
        let run = |kind, values| first(&Effect { kind, values }.apply(&s).unwrap());
        for kind in 0..EFFECTS.len() {
            assert!(Effect::new(kind).neutral());
            assert_eq!(first(&Effect::new(kind).apply(&s)?), [200, 100, 50, 120]);
        }
        // Y = 0,299R + 0,587G + 0,114B = 124,2.
        assert_eq!(run(0, [100., 0., 0.]), [124, 124, 124, 120]);
        assert_eq!(run(0, [50., 0., 0.]), [162, 112, 87, 120]);
        // Um terço de volta troca os canais.
        assert_eq!(run(1, [100. / 3., 0., 0.]), [50, 200, 100, 120]);
        assert_eq!(run(1, [100., 0., 0.]), [200, 100, 50, 120]);
        assert_eq!(run(2, [10., 0., 0.]), [220, 110, 55, 120]);
        assert_eq!(run(2, [0., 0., -100.]), [124, 124, 124, 120]);
        assert_eq!(run(2, [0., -100., 0.]), [128, 128, 128, 120]);
        assert_eq!(run(3, [25., 0., 0.]), [157, 39, 10, 120]);
        assert!(run(3, [65., 0., 0.])[2] > 125);
        assert_eq!(run(4, [100., 0., 0.]), [55, 155, 205, 120]);
        assert_eq!(run(4, [50., 0., 0.])[0], 128);
        assert_eq!(run(5, [100., 0., 0.]), [165, 147, 114, 120]);
        assert_eq!(run(6, [15., -10., -100.]), [230, 90, 0, 120]);
        let mut g = Shape::new("G", s.paths.clone(), [200, 100, 50]);
        g.fill = true;
        g.appearance.gradient = Some([0, 0, 0]);
        let g = Effect {
            kind: 4,
            values: [100., 0., 0.],
        }
        .apply(&g)?;
        assert_eq!(
            (g.color, g.appearance.gradient),
            ([55, 155, 205], Some([255; 3]))
        );
        Ok(())
    }
    #[test]
    fn magnetic_trace_follows_the_edge() -> Result<()> {
        let s = image(|x, y| {
            let inside = (50..150).contains(&x) && (40..160).contains(&y);
            if inside {
                [20, 20, 20, 255]
            } else {
                [240, 240, 240, 255]
            }
        })?;
        let mut m = Magnet::new(0, &s)?;
        // Cliques imprecisos, até 1 mm fora do canto.
        for p in [[36., 29.], [84., 31.], [86., 89.], [34., 91.]] {
            assert!(!m.click(&s, p));
        }
        let count = m.trail.len();
        assert!(!m.click(&s, [60., 90.]));
        m.undo();
        assert_eq!(m.trail.len(), count);
        assert!(m.click(&s, [35.5, 30.]));
        let cut = m.finish(&s, INK)?;
        let area = cut.polygons().unsigned_area();
        assert!((area / 3000. - 1.).abs() < 0.04, "{area}");
        let kept = decode(keep_inside(&s, &cut)?.raster.as_ref().unwrap())?;
        assert_eq!(
            (kept.get_pixel(5, 5)[3], kept.get_pixel(100, 100)[3]),
            (0, 255)
        );
        Ok(())
    }
    #[test]
    fn texture_and_soft_shadow_respect_the_shape() -> Result<()> {
        let s = Shape::new(
            "C",
            vec![radial(Bounds::between([10.; 2], [30.; 2]), 60, false)],
            INK,
        );
        let mut png = std::io::Cursor::new(vec![]);
        RgbaImage::from_fn(10, 10, |x, _| {
            Rgba(if x < 5 {
                [255, 0, 0, 255]
            } else {
                [0, 255, 0, 255]
            })
        })
        .write_to(&mut png, image::ImageFormat::Png)?;
        let src = image::load_from_memory(png.get_ref())?.into_rgba8();
        let five = Tile {
            width: 5.,
            ..Default::default()
        };
        let t = texture(&s, &src, &five)?;
        // Espelhar troca as metades e deslocar meio padrão também.
        for other in [
            Tile {
                mirror: [true, false],
                ..five
            },
            Tile {
                shift: [2.5, 0.],
                ..five
            },
        ] {
            let t = texture(&s, &src, &other)?;
            let img = decode(t.raster.as_ref().unwrap())?;
            let x = img.width() / 20;
            assert_eq!(img.get_pixel(x, img.height() / 2).0, [0, 255, 0, 255]);
        }
        let img = decode(t.raster.as_ref().unwrap())?;
        let (w, h) = img.dimensions();
        assert_eq!(img.get_pixel(1, 1)[3], 0);
        let at = |mm: f64| img.get_pixel((mm / 20. * f64::from(w)) as u32, h / 2).0;
        assert_eq!(at(11.), [255, 0, 0, 255]);
        assert_eq!(at(13.5), [0, 255, 0, 255]);
        let shadow = soft_shadow(&s, [4., 2.], 2., [0; 3], 50)?;
        assert!(distance(shadow.bbox().center(), [24., 22.]) < 0.2);
        let img = decode(shadow.raster.as_ref().unwrap())?;
        let mid = img.get_pixel(img.width() / 2, img.height() / 2)[3];
        assert!((120..=128).contains(&mid), "{mid}");
        assert!(img.get_pixel(0, 0)[3] < 3);
        Ok(())
    }
    #[test]
    fn ready_patterns_use_both_colours_and_tile() {
        for (kind, name) in PATTERNS.iter().enumerate() {
            let img = pattern(kind, [250, 0, 0], [0, 0, 250]);
            let (w, h) = img.dimensions();
            let red = img.pixels().filter(|p| p[0] > 200).count() as f64 / f64::from(w * h);
            assert!((0.08..0.92).contains(&red), "{name} {red}");
            // Quem atravessa a emenda muda tão pouco quanto quem fica no meio.
            let jump = |a: Rgba<u8>, b: Rgba<u8>| f64::from(a[0].abs_diff(b[0]) > 128);
            let seam: f64 = (0..h)
                .map(|y| jump(*img.get_pixel(0, y), *img.get_pixel(w - 1, y)))
                .sum::<f64>()
                / f64::from(h);
            let allowed = if matches!(kind, 0 | 1 | 3 | 9) {
                1.
            } else {
                0.12
            };
            assert!(seam <= allowed, "{name} {seam}");
        }
    }
}
