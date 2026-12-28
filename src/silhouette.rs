// SPDX-License-Identifier: GPL-3.0-or-later
//! O desenho de uma imagem: onde ela tem tinta. Com isto, uma imagem vale como peça comum em
//! toda ferramenta, e a parte transparente de um PNG não conta.
use crate::model::{Action, Bounds, Color, Path, Pt, Shape, rings};
use crate::picture::Picture;
use anyhow::{Context, Result, ensure};
use geo::{BooleanOps, Buffer, LineString, MultiPolygon, Polygon, Simplify};
use image::RgbaImage;
use std::borrow::Cow;
use std::sync::{Arc, Mutex};

/// Contornos em 0..1 da largura e da altura da imagem.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub rings: Vec<Path>,
    /// Pontos de fora: bastam para medir a peça em qualquer giro.
    hull: Path,
    /// Caixa de tudo que aparece, mesmo quase apagado.
    ink: Bounds2,
    /// Cor média do desenho.
    pub color: Color,
}
type Bounds2 = [Pt; 2];
const WHOLE: [Pt; 5] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.], [0., 0.]];
/// Lado maior da conta. Acima disto a diferença some no papel.
const SIDE: u32 = 1400;

impl Outline {
    fn whole(color: Color) -> Self {
        Self {
            rings: vec![WHOLE.to_vec()],
            hull: WHOLE[..4].to_vec(),
            ink: [[0.; 2], [1.; 2]],
            color,
        }
    }
    pub fn of(img: &RgbaImage) -> Self {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let k = (img.width().max(img.height())).div_ceil(SIDE).max(1) as usize;
        let (gw, gh) = (w.div_ceil(k), h.div_ceil(k));
        // Uma volta vazia fecha os contornos que encostam na beira.
        let (tw, th) = (gw + 2, gh + 2);
        let mut sums = vec![(0_u32, 0_u32); tw * th];
        let (mut most, mut least) = (0_u8, 255_u8);
        let (mut low, mut high) = ([w, h], [0, 0]);
        let mut tint = [0_u64; 4];
        for (y, row) in img.as_raw().chunks_exact(w * 4).enumerate() {
            let line = &mut sums[(y / k + 1) * tw..];
            for (x, p) in row.as_chunks::<4>().0.iter().enumerate() {
                let a = p[3];
                let cell = &mut line[x / k + 1];
                cell.0 += u32::from(a);
                cell.1 += 1;
                most = most.max(a);
                least = least.min(a);
                if a >= 4 {
                    low = [low[0].min(x), low[1].min(y)];
                    high = [high[0].max(x + 1), high[1].max(y + 1)];
                    if x % 4 == 0 && y % 4 == 0 {
                        for i in 0..3 {
                            tint[i] += u64::from(p[i]) * u64::from(a);
                        }
                        tint[3] += u64::from(a);
                    }
                }
            }
        }
        let color = [0, 1, 2].map(|i| (tint[i] / tint[3].max(1)) as u8);
        if least >= 250 || most < 4 {
            return Self::whole(color);
        }
        let values: Vec<f64> = sums
            .iter()
            .map(|&(sum, n)| f64::from(sum) / f64::from(n.max(1)))
            .collect();
        let peak = values.iter().copied().fold(0., f64::max);
        let level = (peak / 2.).min(127.5);
        let found = contour::ContourBuilder::new(tw, th, true).contours(&values, &[level]);
        let mut rings = found.map_or_else(|_| vec![], |c| rings(c[0].geometry()));
        let area = |p: &Path| {
            let twice: f64 = p
                .windows(2)
                .map(|e| e[0][0] * e[1][1] - e[1][0] * e[0][1])
                .sum();
            twice.abs() / 2.
        };
        // Sujeira de poucos pontos não vira peça, a não ser que seja tudo o que há.
        rings.sort_by(|a, b| area(b).total_cmp(&area(a)));
        rings.truncate(600);
        let biggest = rings.first().map_or(0., area);
        rings.retain(|p| area(p) >= 3_f64.min(biggest));
        let mut slack = 0.35;
        loop {
            let thin: Vec<Path> = rings.iter().map(|p| lighter(p, slack)).collect();
            let points: usize = thin.iter().map(Vec::len).sum();
            if points <= 6000 || slack > 3. {
                rings = thin;
                break;
            }
            slack *= 1.6;
        }
        for p in rings.iter_mut().flatten() {
            *p = [
                ((p[0] - 1.) * k as f64 / w as f64).clamp(0., 1.),
                ((p[1] - 1.) * k as f64 / h as f64).clamp(0., 1.),
            ];
        }
        rings.retain(|p| p.len() > 3);
        if rings.is_empty() {
            return Self::whole(color);
        }
        let hull = hull(rings.iter().flatten().copied().collect());
        let share = |[x, y]: [usize; 2]| [x as f64 / w as f64, y as f64 / h as f64];
        Self {
            rings,
            hull,
            ink: [share(low), share(high)],
            color,
        }
    }
}
/// Desenho de `size` mm com uma margem de `radius` mm em volta, na cor da beira.
fn widened(img: &RgbaImage, size: Pt, radius: f64) -> RgbaImage {
    let most = size[0].max(size[1]);
    let k = (f64::from(img.width().max(img.height())) / most).min(1600. / most);
    let inner = size.map(|v| (v * k).round().max(1.) as u32);
    let small = image::imageops::resize(
        img,
        inner[0],
        inner[1],
        image::imageops::FilterType::Triangle,
    );
    let r = radius * k;
    let pad = r.round().max(1.) as i64;
    let (w, h) = (i64::from(inner[0]) + 2 * pad, i64::from(inner[1]) + 2 * pad);
    // Cada ponto guarda o desenho mais próximo. Duas varridas levam a resposta à folha toda.
    let mut from: Vec<Option<[i64; 2]>> = vec![None; (w * h) as usize];
    for (x, y, p) in small.enumerate_pixels() {
        if p[3] >= 128 {
            let (x, y) = (i64::from(x) + pad, i64::from(y) + pad);
            from[(y * w + x) as usize] = Some([x, y]);
        }
    }
    let far = |x: i64, y: i64, p: Option<[i64; 2]>| {
        p.map_or(i64::MAX, |[a, b]| (a - x).pow(2) + (b - y).pow(2))
    };
    let near = [[-1, 0], [-1, -1], [0, -1], [1, -1]];
    for back in [false, true] {
        for i in 0..w * h {
            let i = if back { w * h - 1 - i } else { i };
            let (x, y) = (i % w, i / w);
            let mut best = from[i as usize];
            for [dx, dy] in near {
                let (a, b) = if back {
                    (x - dx, y - dy)
                } else {
                    (x + dx, y + dy)
                };
                if (0..w).contains(&a) && (0..h).contains(&b) {
                    let other = from[(b * w + a) as usize];
                    if far(x, y, other) < far(x, y, best) {
                        best = other;
                    }
                }
            }
            from[i as usize] = best;
        }
    }
    RgbaImage::from_fn(w as u32, h as u32, |x, y| {
        let (x, y) = (i64::from(x), i64::from(y));
        let Some([a, b]) = from[(y * w + x) as usize] else {
            return image::Rgba([0; 4]);
        };
        let away = ((a - x).pow(2) as f64 + (b - y).pow(2) as f64).sqrt();
        let mut p = *small.get_pixel((a - pad) as u32, (b - pad) as u32);
        p[3] = ((r + 0.5 - away).clamp(0., 1.) * 255.).round() as u8;
        p
    })
}
fn lighter(p: &Path, slack: f64) -> Path {
    let line = LineString::from(p.clone()).simplify(slack);
    if line.0.len() < 4 {
        return p.clone();
    }
    line.0.into_iter().map(|c| [c.x, c.y]).collect()
}
/// Menor contorno convexo em volta dos pontos.
fn hull(mut pts: Path) -> Path {
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: Pt, a: Pt, b: Pt| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |list: &mut dyn Iterator<Item = Pt>| {
        let mut out: Path = vec![];
        for p in list {
            while out.len() > 1 && cross(out[out.len() - 2], out[out.len() - 1], p) <= 0. {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut out = half(&mut pts.iter().copied());
    out.extend(half(&mut pts.iter().rev().copied()));
    out
}

impl Shape {
    /// Pinta o desenho da imagem com a cor ou o degradê da peça. A transparência não muda.
    pub fn dye(&mut self) {
        let Some(picture) = self.raster.clone() else {
            return;
        };
        self.undyed.get_or_insert_with(|| picture.clone());
        let Some(end) = self.appearance.gradient else {
            self.raster = Some(crate::shadow::solid_shape(&picture, self.color));
            return;
        };
        let Ok(img) = picture.image() else {
            return;
        };
        let look = &self.appearance;
        let stops: Vec<(f64, Color)> = std::iter::once((0., self.color))
            .chain(look.gradient_stops.iter().copied())
            .chain([(1., end)])
            .map(|(at, color)| (f64::from(at), color))
            .collect();
        let b = self.bbox();
        let [from, to] = look.gradient_axis(b);
        let d = [to[0] - from[0], to[1] - from[1]];
        let long = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let size = b.size().map(|v| v.max(1e-12));
        let (w, h) = (f64::from(img.width()), f64::from(img.height()));
        let mut img = Arc::unwrap_or_clone(img);
        for (x, y, p) in img.enumerate_pixels_mut().filter(|(_, _, p)| p[3] > 0) {
            let at = self.seat([(f64::from(x) + 0.5) / w, (f64::from(y) + 0.5) / h]);
            let t = match look.radial_gradient {
                Some([cx, cy, rx, ry]) => {
                    let u = (at[0] - b.min[0]) / size[0] - cx;
                    let v = (at[1] - b.min[1]) / size[1] - cy;
                    (u / rx).hypot(v / ry)
                }
                None => ((at[0] - from[0]) * d[0] + (at[1] - from[1]) * d[1]) / long,
            }
            .clamp(0., 1.);
            let next = stops
                .iter()
                .position(|s| s.0 >= t)
                .unwrap_or(stops.len() - 1)
                .max(1);
            let (a, c) = (&stops[next - 1], &stops[next]);
            let k = ((t - a.0) / (c.0 - a.0).max(1e-9)).clamp(0., 1.);
            let mix = |a: u8, c: u8| f64::from(a) + (f64::from(c) - f64::from(a)) * k;
            for i in 0..3 {
                p[i] = mix(a.1[i], c.1[i]).round() as u8;
            }
        }
        self.raster = Some(Arc::new(Picture::from_pixels(img)));
    }
    /// Tira a cor aplicada e devolve as da imagem. O que foi apagado depois continua apagado.
    pub fn undye(&mut self) -> bool {
        let (Some(plain), Some(now)) = (self.undyed.clone(), self.raster.clone()) else {
            return false;
        };
        let (Ok(a), Ok(b)) = (plain.image(), now.image()) else {
            return false;
        };
        if a.dimensions() != b.dimensions() {
            return false;
        }
        self.undyed = None;
        self.appearance.gradient = None;
        self.appearance.gradient_stops.clear();
        self.appearance.gradient_alpha.clear();
        self.appearance.radial_gradient = None;
        let same = a.pixels().zip(b.pixels()).all(|(a, b)| a[3] == b[3]);
        self.raster = Some(if same {
            plain
        } else {
            let mut img = Arc::unwrap_or_clone(a);
            for (p, q) in img.pixels_mut().zip(b.pixels()) {
                p[3] = q[3];
            }
            Arc::new(Picture::from_pixels(img))
        });
        true
    }
    /// A imagem alargada em `radius` mm. Cada ponto novo repete a cor mais próxima do desenho.
    pub fn picture_bleed(&self, radius: f64) -> Option<Self> {
        type Made = (Arc<Picture>, [u64; 3], Arc<Picture>);
        static MADE: Mutex<Vec<Made>> = Mutex::new(Vec::new());
        let picture = self.picture()?;
        let q = &self.paths[0];
        let span = |i: usize| (q[i][0] - q[0][0]).hypot(q[i][1] - q[0][1]);
        let (wide, tall) = (span(1), span(3));
        if wide < 1e-6 || tall < 1e-6 {
            return None;
        }
        let key = [wide, tall, radius].map(f64::to_bits);
        let mut made = MADE.lock().ok()?;
        let old = (made.iter()).find(|(d, k, _)| Arc::ptr_eq(d, picture) && *k == key);
        let data = match old {
            Some((.., data)) => data.clone(),
            None => {
                made.retain(|(d, k, _)| {
                    Arc::strong_count(d) > 1 && !Arc::ptr_eq(d, picture) || *k == key
                });
                let data = Arc::new(Picture::from_pixels(widened(
                    &*picture.image().ok()?,
                    [wide, tall],
                    radius,
                )));
                made.push((picture.clone(), key, data.clone()));
                data
            }
        };
        let (u, v) = (radius / wide, radius / tall);
        let mut s = self.clone();
        s.paths = vec![
            [
                [-u, -v],
                [1. + u, -v],
                [1. + u, 1. + v],
                [-u, 1. + v],
                [-u, -v],
            ]
            .iter()
            .map(|&p| self.seat(p))
            .collect(),
        ];
        s.raster = Some(data);
        s.image_field = None;
        s.appearance.edge = None;
        s.appearance.shadow = None;
        s.action = Action::Print;
        s.name = "Sangria".into();
        Some(s)
    }
    /// A linha da peça, quando ela é uma imagem com contorno.
    pub fn picture_line(&self, wait: bool) -> Option<Self> {
        let edge = self.appearance.edge?;
        let picture = self.picture()?;
        if !wait {
            picture.outline_ready()?;
        }
        let mut line = self.drawn().into_owned();
        line.fill = false;
        line.color = edge;
        line.action = Action::Print;
        line.appearance.edge = None;
        line.appearance.gradient = None;
        line.appearance.shadow = None;
        Some(line)
    }
    /// Leva um ponto da imagem, em 0..1, para a página.
    fn seat(&self, [u, v]: Pt) -> Pt {
        let q = &self.paths[0];
        std::array::from_fn(|i| q[0][i] + (q[1][i] - q[0][i]) * u + (q[3][i] - q[0][i]) * v)
    }
    fn picture(&self) -> Option<&Arc<Picture>> {
        self.raster
            .as_ref()
            .filter(|_| self.paths.first().is_some_and(|p| p.len() > 3))
    }
    /// Pontos que medem a peça. Uma imagem pesada, ainda abrindo, vale pelo quadro.
    pub(crate) fn extent(&self) -> Option<Path> {
        let outline = self.picture()?.outline_ready()?;
        Some(outline.hull.iter().map(|&p| self.seat(p)).collect())
    }
    /// Contornos do que a peça mostra. Nos vetores, são os próprios caminhos.
    pub fn art_paths(&self) -> Cow<'_, [Path]> {
        let Some(picture) = self.picture() else {
            return Cow::Borrowed(&self.paths);
        };
        let ring = |p: &Path| p.iter().map(|&p| self.seat(p)).collect();
        Cow::Owned(picture.outline().rings.iter().map(ring).collect())
    }
    /// A peça como vetor fechado. É o que as ferramentas de forma recebem de uma imagem.
    pub fn drawn(&self) -> Cow<'_, Self> {
        let Some(picture) = self.picture() else {
            return Cow::Borrowed(self);
        };
        let mut s = self.clone();
        s.paths = self.art_paths().into_owned();
        s.color = picture.outline().color;
        s.photo = None;
        s.raster = None;
        s.image_field = None;
        s.fill = true;
        if s.action == Action::Print {
            s.action = Action::Cut;
        }
        Cow::Owned(s)
    }
    /// O quadro inteiro, com o que é transparente. Vetores não têm diferença.
    pub fn frame(&self) -> Bounds {
        let mut all = self.paths.iter().flatten().copied();
        let first = all.next().unwrap_or_default();
        all.fold(
            Bounds {
                min: first,
                max: first,
            },
            |b, p| b.with(p),
        )
    }
    /// Caixa de tudo que aparece, com sombras e bordas suaves.
    pub fn ink(&self) -> Bounds {
        let Some(picture) = self.picture() else {
            return self.bbox();
        };
        let [a, b] = picture.outline().ink;
        let first = self.seat(a);
        [[b[0], a[1]], b, [a[0], b[1]]]
            .into_iter()
            .map(|p| self.seat(p))
            .fold(
                Bounds {
                    min: first,
                    max: first,
                },
                Bounds::with,
            )
    }
    /// A mesma imagem só com o que cai em `keep`. Nada quando não sobra tinta.
    pub fn carve(&self, keep: &MultiPolygon<f64>) -> Result<Option<Self>> {
        use resvg::tiny_skia::{FillRule, Mask, PathBuilder, Transform};
        let picture = self.picture().context("Selecione uma imagem")?;
        let mut img = Arc::unwrap_or_clone(picture.image()?);
        let (w, h) = img.dimensions();
        let q = &self.paths[0];
        let [a, b] = [0, 1].map(|i| q[1][i] - q[0][i]);
        let [c, d] = [0, 1].map(|i| q[3][i] - q[0][i]);
        let det = a * d - b * c;
        ensure!(det.abs() > 1e-9, "Imagem sem área");
        let mut path = PathBuilder::new();
        for ring in rings(keep) {
            for (i, &[x, y]) in ring.iter().enumerate() {
                let (x, y) = (x - q[0][0], y - q[0][1]);
                let u = ((x * d - y * c) / det * f64::from(w)) as f32;
                let v = ((y * a - x * b) / det * f64::from(h)) as f32;
                if i == 0 {
                    path.move_to(u, v)
                } else {
                    path.line_to(u, v)
                }
            }
            path.close();
        }
        let mut mask = Mask::new(w, h).context("Imagem vazia")?;
        if let Some(path) = path.finish() {
            mask.fill_path(&path, FillRule::EvenOdd, true, Transform::identity());
        }
        let mut left = false;
        for (p, &m) in img.pixels_mut().zip(mask.data()) {
            p[3] = (u16::from(p[3]) * u16::from(m) / 255) as u8;
            left |= p[3] > 8;
        }
        if !left {
            return Ok(None);
        }
        let mut s = self.clone();
        s.text = None;
        s.raster = Some(Arc::new(Picture::from_pixels(img)));
        Ok(Some(s))
    }
    /// Tira `mask` da imagem e separa o que ficou solto. As bordas suaves vão junto.
    pub fn split_picture(&self, mask: &MultiPolygon<f64>, apart: bool) -> Result<Vec<Self>> {
        let frame = Polygon::new(LineString::from(self.paths[0].clone()), vec![]);
        let outside = MultiPolygon(vec![frame]).difference(mask);
        let left = self.polygons().difference(mask);
        if !apart || left.0.len() < 2 || left.0.len() > 60 {
            return Ok(self.carve(&outside)?.into_iter().collect());
        }
        let q = &self.paths[0];
        let size = self.picture().and_then(|p| p.size()).unwrap_or([1; 2]);
        let wide = (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1]);
        let slack = 2. * wide / f64::from(size[0].max(1));
        let mut out = vec![];
        for part in left {
            let near = MultiPolygon(vec![part]).buffer(slack).difference(mask);
            out.extend(self.carve(&near)?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{INK, bounds, combine, offset_shape};
    use crate::object_ops::ObjectOp;

    /// Anel vermelho em um PNG com muita sobra em volta. 200 × 100 mm, 2 pontos por mm.
    pub(crate) fn ring() -> Shape {
        let img = RgbaImage::from_fn(400, 200, |x, y| {
            let d = (f64::from(x) + 0.5 - 100.).hypot(f64::from(y) + 0.5 - 100.);
            let on = (20.0..=60.).contains(&d);
            image::Rgba([220, 20, 30, if on { 255 } else { 0 }])
        });
        let frame = Bounds {
            min: [10., 10.],
            max: [210., 110.],
        };
        let mut s = Shape::new("Anel", vec![frame.rect()], INK);
        s.action = Action::Print;
        s.raster = Some(Arc::new(Picture::from_pixels(img)));
        s
    }
    fn near(a: Bounds, min: Pt, max: Pt, tol: f64) -> bool {
        (0..2).all(|i| (a.min[i] - min[i]).abs() < tol && (a.max[i] - max[i]).abs() < tol)
    }

    #[test]
    fn the_transparent_part_does_not_count() {
        let mut s = ring();
        // Centro em (60, 60), raios de 10 e 30 mm.
        assert!(
            near(s.bbox(), [30.; 2], [90.; 2], 0.3),
            "caixa {:?}",
            s.bbox()
        );
        assert!(s.hit([60., 35.], 0.5), "sobre o anel");
        assert!(!s.hit([60., 60.], 0.5), "no furo do anel");
        assert!(!s.hit([180., 60.], 0.5), "na sobra do quadro");
        s.rotate([60., 60.], 45.);
        assert!(near(s.bbox(), [30.; 2], [90.; 2], 0.4), "girado");
        s.translate([5., 0.]);
        assert!(near(s.bbox(), [35., 30.], [95., 90.], 0.4), "movido");
        // Uma foto sem transparência continua com o quadro exato.
        let photo = RgbaImage::from_pixel(9, 7, image::Rgba([9, 9, 9, 255]));
        s.raster = Some(Arc::new(Picture::from_pixels(photo)));
        assert_eq!(s.bbox().size(), s.frame().size());
        // Uma imagem vazia também tem de poder ser escolhida e apagada.
        s.raster = Some(Arc::new(Picture::from_pixels(RgbaImage::new(9, 7))));
        assert_eq!(s.bbox().size(), s.frame().size());
    }
    #[test]
    fn the_border_follows_the_drawing() -> Result<()> {
        let s = ring();
        let out = offset_shape(std::slice::from_ref(&s), 5., true, 5.)?;
        assert!(
            near(out.bbox(), [25.; 2], [95.; 2], 0.4),
            "{:?}",
            out.bbox()
        );
        assert_eq!(out.paths.len(), 2, "o furo do anel também ganha borda");
        assert!(out.raster.is_none() && out.action == Action::Cut);
        let inner = offset_shape(&[s], -4., true, 5.)?;
        assert!(near(inner.bbox(), [34.; 2], [86.; 2], 0.4));
        Ok(())
    }
    #[test]
    fn combining_keeps_the_pixels_when_it_can() -> Result<()> {
        let half = Bounds {
            min: [0.; 2],
            max: [60., 200.],
        };
        let half = Shape::new("Metade", vec![half.rect()], INK);
        let cut =
            crate::object_ops::blend(&[vec![ring()], vec![half.clone()]], ObjectOp::Intersect)?
                .remove(0);
        assert!(cut.raster.is_some(), "continua imagem");
        assert!(near(cut.bbox(), [30.; 2], [60., 90.], 0.4));
        let rest =
            crate::object_ops::blend(&[vec![ring()], vec![half.clone()]], ObjectOp::Subtract)?
                .remove(0);
        assert!(near(rest.bbox(), [60., 30.], [90.; 2], 0.4));
        let both = combine(&[half, ring()], "Unir", 0.)?;
        assert!(both.raster.is_none() && both.bbox().max[0] > 89.);
        Ok(())
    }
    #[test]
    fn a_picture_is_printed_cut_and_bled_by_its_drawing() -> Result<()> {
        use crate::model::Doc;
        let mut s = ring();
        s.action = Action::Cut;
        s.appearance.edge = Some([0, 0, 200]);
        s.appearance.width = 1.;
        let mut doc = Doc {
            size: [220., 120.],
            shapes: vec![s.clone()],
            bleed: Some(3.),
            ..Doc::default()
        };
        doc.validate()?;
        // Enviar: a imagem fica na impressão e o anel vira duas linhas de corte.
        let sent = crate::send_actions::outlined_document(Cow::Borrowed(&doc));
        let lines: Vec<_> = crate::output::cut_paths(&sent);
        assert_eq!(lines.len(), 2);
        assert!(
            lines
                .iter()
                .all(|(s, p)| s.raster.is_none() && p.len() > 20)
        );
        doc.shapes[0].send_outline = true;
        let sent = crate::send_actions::outlined_document(Cow::Borrowed(&doc));
        assert_eq!(crate::output::cut_paths(&sent).len(), 1, "só a borda");
        // Impressão: a sangria continua a linha azul, e a imagem não passa dela.
        let bled = doc.bleed_shapes();
        assert!(near(bled[0].1.bbox(), [27.; 2], [93.; 2], 0.5));
        let img = crate::output::pixels(&doc.for_print(), 127)?;
        let at = |x: u32, y: u32| img.get_pixel(x * 5, y * 5).0;
        assert!(
            at(28, 60)[2] > 150 && at(28, 60)[0] < 60 && at(28, 60)[3] > 200,
            "sangria {:?}",
            at(28, 60)
        );
        assert!(at(30, 60)[2] > 150, "linha {:?}", at(30, 60));
        assert!(at(180, 60)[3] == 0 || at(180, 60)[..3] == [255; 3]);
        // O arquivo de corte também recebe o desenho, e não o quadro.
        let dxf = String::from_utf8(crate::output::encode(&doc, "dxf", 150)?)?;
        assert_eq!(dxf.matches("LWPOLYLINE").count(), 2);
        Ok(())
    }
    #[test]
    fn colors_change_and_the_transparency_stays() -> Result<()> {
        let mut s = ring();
        s.color = [0, 0, 255];
        s.dye();
        let img = s.raster.as_ref().unwrap().image()?;
        assert_eq!(img.get_pixel(100, 60).0, [0, 0, 255, 255]);
        assert_eq!(img.get_pixel(300, 60)[3], 0);
        s.appearance.gradient = Some([255, 0, 0]);
        s.dye();
        let img = s.raster.as_ref().unwrap().image()?;
        assert!(img.get_pixel(45, 100)[2] > 230 && img.get_pixel(155, 100)[0] > 230);
        // Tirar a cor devolve a imagem de antes, mesmo depois de várias cores.
        assert!(s.undye() && s.undyed.is_none() && s.appearance.gradient.is_none());
        assert_eq!(s.raster, ring().raster);
        assert!(!s.undye());
        // O que foi apagado com a cor aplicada não volta.
        s.dye();
        let left = Bounds::between([0.; 2], [60., 120.]).rect();
        let half = MultiPolygon(vec![Polygon::new(LineString::from(left), vec![])]);
        let mut s = s.carve(&half)?.unwrap();
        assert!(s.undye());
        let (now, old) = (s.raster.as_ref().unwrap().image()?, ring());
        let old = old.raster.as_ref().unwrap().image()?;
        let seen = (0..old.width())
            .find(|&x| old.get_pixel(x, 60)[3] == 255)
            .unwrap();
        assert_eq!(now.get_pixel(seen, 60), old.get_pixel(seen, 60));
        assert_eq!(now.get_pixel(old.width() - 1 - seen, 60)[3], 0);
        Ok(())
    }
    #[test]
    fn a_knife_makes_two_pictures_of_one() -> Result<()> {
        let s = ring();
        let knife = LineString::from(vec![[60., 0.], [60., 120.]]).buffer(0.1);
        let parts = s.split_picture(&knife, true)?;
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().all(|p| p.raster.is_some()));
        let all = bounds(&parts).unwrap();
        assert!(near(all, [30.; 2], [90.; 2], 0.5));
        assert!(parts.iter().all(|p| p.bbox().size()[0] < 31.));
        Ok(())
    }
}
