// SPDX-License-Identifier: GPL-3.0-or-later
//! Papel de fundo: uma imagem ou um padrão dentro de uma forma. A forma guarda onde o papel
//! está, então ele acompanha as mudanças dela. Um padrão nunca deforma: a forma que cresce
//! só mostra mais dele.
use super::*;
use crate::picture::Picture;
use geo::{Contains, InteriorPoint, Intersects};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// O que uma alça do papel muda.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Grip {
    Move,
    Size(usize),
    Turn,
}
/// Como as cópias se arrumam.
pub(crate) const LAYOUTS: [&str; 3] = ["Lado a lado", "Tijolo", "Espelhado"];
/// Largura de um padrão pronto, em mm.
pub(crate) const WIDTH: f64 = 20.;
/// Maior lado da imagem que se repete, em pontos.
const SIDE: u32 = 2400;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paper {
    pub art: Arc<Picture>,
    /// Canto de cima à esquerda de uma cópia, o da direita e o de baixo, em mm da página.
    pub frame: [Pt; 3],
    /// Padrão que se repete. Sem isto é uma imagem só, que muda junto com a forma.
    #[serde(default)]
    pub repeat: bool,
    #[serde(default)]
    pub gap: f64,
    #[serde(default)]
    pub layout: u8,
    pub opacity: u8,
    /// Padrão pronto: qual é e as duas cores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<(u8, Color, Color)>,
    /// O arquivo de onde a imagem veio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<Arc<crate::origin::Origin>>,
    #[serde(skip)]
    made: Made,
}
/// O que vai para a tela, guardado enquanto o papel não muda.
#[derive(Default)]
struct Made(Mutex<Option<(Key, Arc<Picture>)>>);
type Key = (usize, bool, u8, [u64; 2]);
impl Clone for Made {
    fn clone(&self) -> Self {
        Self(Mutex::new(self.0.lock().ok().and_then(|m| m.clone())))
    }
}
impl PartialEq for Made {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl std::fmt::Debug for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Made")
    }
}
fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn long(v: Pt) -> f64 {
    v[0].hypot(v[1])
}
fn stretched(v: Pt, to: f64) -> Pt {
    let l = long(v).max(1e-9);
    v.map(|c| c * to / l)
}

impl Paper {
    /// A imagem de uma peça, no lugar em que ela está.
    pub fn of(s: &Shape) -> Result<Self> {
        let art = s.raster.clone().context("Selecione uma imagem")?;
        let q = &s.paths[0];
        Ok(Self {
            art,
            frame: [q[0], q[1], q[3]],
            repeat: false,
            gap: 0.,
            layout: 0,
            opacity: s.appearance.opacity,
            ready: None,
            photo: s.photo.clone(),
            made: Default::default(),
        })
    }
    pub fn image(img: &RgbaImage, b: Bounds, width: f64) -> Result<Self> {
        let height = width * f64::from(img.height()) / f64::from(img.width().max(1));
        let [x, y] = b.min;
        Ok(Self {
            art: crate::images::encode_pixels(img)?,
            frame: [[x, y], [x + width, y], [x, y + height]],
            repeat: true,
            gap: 0.,
            layout: 0,
            opacity: 100,
            ready: None,
            photo: None,
            made: Default::default(),
        })
    }
    /// Uma imagem com os três cantos onde a pessoa ou o arquivo a pôs.
    pub(crate) fn placed(img: &RgbaImage, frame: [Pt; 3], repeat: bool) -> Result<Self> {
        Self::with(crate::images::encode_pixels(img)?, frame, repeat)
    }
    pub(crate) fn with(art: Arc<Picture>, frame: [Pt; 3], repeat: bool) -> Result<Self> {
        let paper = Self {
            art,
            frame,
            repeat,
            gap: 0.,
            layout: 0,
            opacity: 100,
            ready: None,
            photo: None,
            made: Default::default(),
        };
        ensure!(paper.valid(), "Papel inválido");
        Ok(paper)
    }
    pub fn pattern(kind: usize, front: Color, back: Color, b: Bounds) -> Result<Self> {
        let img = crate::image_effects::pattern(kind, front, back);
        let mut p = Self::image(&img, b, WIDTH)?;
        p.ready = Some((kind as u8, front, back));
        Ok(p)
    }
    pub(crate) fn valid(&self) -> bool {
        self.frame.iter().flatten().all(|v| v.abs() < 1e6)
            && self.det().abs() > 1e-9
            && (0.0..=1000.).contains(&self.gap)
            && usize::from(self.layout) < LAYOUTS.len()
            && self.opacity <= 100
            && self.art.valid()
    }
    fn sides(&self) -> [Pt; 2] {
        [1, 2].map(|i| sub(self.frame[i], self.frame[0]))
    }
    fn det(&self) -> f64 {
        let [a, b] = self.sides();
        a[0] * b[1] - a[1] * b[0]
    }
    pub(crate) fn size(&self) -> Pt {
        self.sides().map(long)
    }
    /// Giro da imagem, em graus.
    pub(crate) fn angle(&self) -> f64 {
        let [a, _] = self.sides();
        turn_angle(a[1].atan2(a[0]).to_degrees())
    }
    pub(crate) fn corners(&self) -> [Pt; 4] {
        let [o, r, d] = self.frame;
        [o, r, [r[0] + d[0] - o[0], r[1] + d[1] - o[1]], d]
    }
    pub(crate) fn center(&self) -> Pt {
        let [_, r, d] = self.frame;
        [(r[0] + d[0]) / 2., (r[1] + d[1]) / 2.]
    }
    pub(crate) fn map(&mut self, f: impl Fn(Pt) -> Pt) {
        self.frame = self.frame.map(f);
    }
    /// Muda a largura e conserva a proporção e o centro.
    pub(crate) fn resize(&mut self, width: f64) {
        let k = width / self.size()[0].max(1e-9);
        let c = self.center();
        self.map(|p| [c[0] + (p[0] - c[0]) * k, c[1] + (p[1] - c[1]) * k]);
    }
    pub(crate) fn rotate_to(&mut self, degrees: f64) {
        let (s, c) = (degrees - self.angle()).to_radians().sin_cos();
        let m = self.center();
        self.map(|p| {
            let [x, y] = sub(p, m);
            [m[0] + c * x - s * y, m[1] + s * x + c * y]
        });
    }
    pub(crate) fn shift(&mut self, by: Pt) {
        self.map(|p| [p[0] + by[0], p[1] + by[1]]);
    }
    /// O menor tamanho, sem deformar, em que a imagem cobre `b` inteiro.
    pub(crate) fn cover(&mut self, b: Bounds) {
        self.rotate_to(0.);
        let [w, h] = self.size();
        let room = b.size();
        let k = (room[0] / w.max(1e-9)).max(room[1] / h.max(1e-9));
        let (w, h) = (w * k, h * k);
        let [x, y] = b.center();
        let o = [x - w / 2., y - h / 2.];
        self.frame = [o, [o[0] + w, o[1]], [o[0], o[1] + h]];
    }
    /// Acompanha a forma. Uma imagem muda com ela. Um padrão anda e gira, sem deformar.
    pub(crate) fn follow(&mut self, f: impl Fn(Pt) -> Pt) {
        let [o, r, d] = self.frame;
        let new = [f(o), f(r), f(d)];
        if self.repeat {
            let (a, b) = (sub(r, o), sub(d, o));
            let (x, y) = (sub(new[1], new[0]), sub(new[2], new[0]));
            let same = |u: Pt, v: Pt| (long(u) - long(v)).abs() < 1e-6 * long(u).max(1.);
            let skew = |u: Pt, v: Pt| (u[0] * v[0] + u[1] * v[1]) / (long(u) * long(v)).max(1e-12);
            if !(same(a, x) && same(b, y) && (skew(a, b) - skew(x, y)).abs() < 1e-6) {
                let o = new[0];
                self.frame = [o, [o[0] + a[0], o[1] + a[1]], [o[0] + b[0], o[1] + b[1]]];
                return;
            }
        }
        self.frame = new;
    }
    /// Cópias que cabem em um período do desenho.
    fn copies(&self) -> [u32; 2] {
        [[1, 1], [1, 2], [2, 2]][usize::from(self.layout.min(2))]
    }
    /// Lados do pedaço que a tela e os arquivos repetem.
    fn step(&self) -> [Pt; 2] {
        let sides = self.sides();
        if !self.repeat {
            return sides;
        }
        let n = self.copies();
        [0, 1].map(|i| stretched(sides[i], (long(sides[i]) + self.gap) * f64::from(n[i])))
    }
    /// O pedaço que se repete ou, na imagem única, ela com uma borda vazia em volta.
    pub(crate) fn shown(&self) -> Arc<Picture> {
        let size = self.size();
        let key = (
            Arc::as_ptr(&self.art) as usize,
            self.repeat,
            self.layout,
            size.map(|v| {
                if self.gap > 0. {
                    (self.gap / v).to_bits()
                } else {
                    0
                }
            }),
        );
        let Ok(mut made) = self.made.0.lock() else {
            return self.art.clone();
        };
        if let Some((k, picture)) = &*made
            && *k == key
        {
            return picture.clone();
        }
        let picture = if self.repeat && self.layout == 0 && self.gap <= 0. {
            self.art.clone()
        } else {
            let img = self.art.image().ok();
            let img = img.map(|img| {
                if self.repeat {
                    self.period(&img)
                } else {
                    rimmed(&img)
                }
            });
            img.map_or_else(
                || self.art.clone(),
                |img| Arc::new(Picture::from_pixels(img)),
            )
        };
        *made = Some((key, picture.clone()));
        picture
    }
    fn period(&self, img: &RgbaImage) -> RgbaImage {
        use image::imageops::{flip_horizontal, flip_vertical, replace, thumbnail};
        let most = img.width().max(img.height());
        let less = (most > SIDE).then(|| {
            let fit = |v: u32| (u64::from(v) * u64::from(SIDE) / u64::from(most)).max(1) as u32;
            thumbnail(img, fit(img.width()), fit(img.height()))
        });
        let img = less.as_ref().unwrap_or(img);
        let (w, h) = img.dimensions();
        let size = self.size();
        let gap = |px: u32, mm: f64| (self.gap / mm.max(1e-9) * f64::from(px)).round() as u32;
        // Um vão enorme em volta de uma cópia pequena não pode criar uma imagem gigante.
        let (cw, ch) = (
            (w + gap(w, size[0])).min(w.max(SIDE * 2)),
            (h + gap(h, size[1])).min(h.max(SIDE * 2)),
        );
        let [nx, ny] = self.copies();
        let mut out = RgbaImage::new(cw * nx, ch * ny);
        for (i, j) in (0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))) {
            let (x, y) = (i64::from(i * cw), i64::from(j * ch));
            match self.layout {
                1 if j == 1 => {
                    let half = i64::from(cw / 2);
                    replace(&mut out, img, half, y);
                    replace(&mut out, img, half - i64::from(cw), y);
                }
                2 => {
                    let mut one = img.clone();
                    if i == 1 {
                        one = flip_horizontal(&one);
                    }
                    if j == 1 {
                        one = flip_vertical(&one);
                    }
                    replace(&mut out, &one, x, y);
                }
                _ => replace(&mut out, img, x, y),
            }
        }
        out
    }
    /// Posição na textura de um ponto da página.
    pub(crate) fn uv(&self) -> impl Fn(Pt) -> [f64; 2] + use<> {
        let o = self.frame[0];
        let [a, b] = self.step();
        let det = a[0] * b[1] - a[1] * b[0];
        let rim = (!self.repeat).then(|| self.art.size().unwrap_or([1; 2]).map(f64::from));
        move |p| {
            let [x, y] = sub(p, o);
            let at = [(x * b[1] - y * b[0]) / det, (y * a[0] - x * a[1]) / det];
            match rim {
                Some(px) => [0, 1].map(|i| (1. + at[i] * px[i]) / (px[i] + 2.)),
                None => at,
            }
        }
    }
    /// O papel em SVG, recortado pelo caminho `d`.
    pub(crate) fn svg(&self, index: usize, d: &str, opacity: f64) -> String {
        let opacity = opacity * f64::from(self.opacity) / 100.;
        let [x, y] = self.frame[0];
        let [[a, b], [c, e]] = self.step();
        let picture = if self.repeat {
            self.shown()
        } else {
            self.art.clone()
        };
        let matrix = format!("matrix({a} {b} {c} {e} {x} {y})");
        let image = format!(
            r#"<image width="1" height="1" preserveAspectRatio="none" xlink:href="data:image/png;base64,{}""#,
            picture.code()
        );
        if self.repeat {
            format!(
                r##"<defs><pattern id="paper{index}" patternUnits="userSpaceOnUse" width="1" height="1" patternTransform="{matrix}">{image}/></pattern></defs><path id="paperfill{index}" fill="url(#paper{index})" opacity="{opacity}" fill-rule="evenodd" d="{d}"/>"##
            )
        } else {
            format!(
                r##"<defs><clipPath id="paper{index}"><path clip-rule="evenodd" d="{d}"/></clipPath></defs><g clip-path="url(#paper{index})" opacity="{opacity}">{image} transform="{matrix}"/></g>"##
            )
        }
    }
}
/// A imagem com um ponto vazio em volta, para a borda não se arrastar para fora dela.
fn rimmed(img: &RgbaImage) -> RgbaImage {
    let mut out = RgbaImage::new(img.width() + 2, img.height() + 2);
    image::imageops::replace(&mut out, img, 1, 1);
    out
}
/// Uma forma fechada, que pode receber papel ou conteúdo.
pub(crate) fn takes(s: &Shape) -> bool {
    s.raster.is_none() && s.paths.iter().any(closed)
}
/// Várias imagens em uma só, como aparecem na folha.
pub(crate) fn merge(items: &[Shape]) -> Result<Shape> {
    let front = items.last().context("Selecione as imagens")?;
    if items.len() == 1 {
        return Ok(front.clone());
    }
    let mut density: f64 = 1.;
    for s in items {
        let [w, _] = s.raster.as_ref().and_then(|p| p.size()).unwrap_or([1; 2]);
        density = density.max(f64::from(w) / distance(s.paths[0][0], s.paths[0][1]).max(1e-6));
    }
    let area = (items.iter().map(Shape::ink))
        .reduce(|a, b| a.with(b.min).with(b.max))
        .context("Selecione as imagens")?;
    let mut s = crate::images::raster_shape(front, &paint(items.to_vec(), area, density)?, area)?;
    s.name = "Imagens unidas".into();
    s.appearance = Default::default();
    s.paper = None;
    s.group = 0;
    s.subgroups.clear();
    s.inside = false;
    s.joined = true;
    Ok(s)
}
/// As peças dentro de `area`, em pontos. `density` é em pontos por mm.
pub(crate) fn paint(mut shapes: Vec<Shape>, area: Bounds, density: f64) -> Result<RgbaImage> {
    let size = area.size().map(|v| v.max(0.1));
    let most = (30_000_000. / (size[0] * size[1])).sqrt();
    let dpi = (density.min(most) * 25.4).floor().clamp(20., 1200.);
    for s in &mut shapes {
        s.translate(area.min.map(|v| -v));
        s.no_print = false;
    }
    let page = Doc {
        size,
        shapes,
        ..Default::default()
    };
    output::pixels(&page, dpi as u32)
}
/// Separa o papel da forma: ele vira uma imagem com o mesmo recorte.
pub(crate) fn unpaper(s: &Shape) -> Result<Vec<Shape>> {
    let Some(paper) = &s.paper else {
        return Ok(vec![s.clone()]);
    };
    let area = combine::solid(s);
    let mut plain = s.clone();
    plain.paper = None;
    plain.joined = false;
    let mut base = plain.clone();
    base.curves.clear();
    base.text = None;
    base.fill = true;
    base.appearance = Default::default();
    base.name = format!("Papel de {}", s.name);
    let made = if paper.repeat {
        let mut only = base.clone();
        only.paths = rings(&area);
        only.appearance.fill_opacity = 0;
        only.paper = s.paper.clone();
        let b = only.bbox();
        Some(crate::images::raster_shape(
            &base,
            &paint(vec![only], b, 300. / 25.4)?,
            b,
        )?)
    } else {
        let mut one = base;
        let [a, b, c, d] = paper.corners();
        one.paths = vec![vec![a, b, c, d, a]];
        one.raster = Some(paper.art.clone());
        one.action = Action::Print;
        one.appearance.opacity = paper.opacity;
        one.carve(&area)?
    };
    let mut out = vec![plain];
    if let Some(mut picture) = made {
        picture.appearance.opacity =
            (u32::from(picture.appearance.opacity) * u32::from(s.appearance.opacity) / 100) as u8;
        out.push(picture);
    }
    Ok(out)
}
/// Grupos da peça, de fora para dentro.
fn path(s: &Shape) -> Vec<u32> {
    let own = (s.group != 0).then_some(s.group);
    own.into_iter().chain(s.subgroups.iter().copied()).collect()
}
fn set_path(s: &mut Shape, path: &[u32]) {
    s.group = path.first().copied().unwrap_or(0);
    s.subgroups = path.iter().skip(1).copied().take(63).collect();
}

impl App {
    /// A forma escolhida que manda no papel e no conteúdo.
    pub(crate) fn host(&self) -> Option<usize> {
        let linked = self.doc.shapes.iter().any(|s| s.inside);
        let mut found = self.sel.iter().copied().filter(|&i| {
            let s = &self.doc.shapes[i];
            !s.inside && takes(s) && (s.paper.is_some() || s.joined || (linked && self.holds(i)))
        });
        let first = found.next()?;
        // Com várias escolhidas não há uma dona só.
        found.next().is_none().then_some(first)
    }
    /// A peça em que `j` está vinculada: a do grupo mais de dentro.
    fn owner(&self, j: usize) -> Option<usize> {
        let s = self.doc.shapes.get(j).filter(|s| s.inside)?;
        let own = path(s);
        (self.doc.shapes.iter().enumerate())
            .filter(|(_, h)| !h.inside && h.group != 0 && h.group == s.group)
            .map(|(i, h)| (path(h), i))
            .filter(|(p, _)| own.starts_with(p))
            .max_by_key(|(p, _)| p.len())
            .map(|(_, i)| i)
    }
    /// Peças vinculadas dentro da peça `i`.
    pub(crate) fn contents(&self, i: usize) -> Vec<usize> {
        (0..self.doc.shapes.len())
            .filter(|&j| self.doc.shapes[j].inside && self.owner(j) == Some(i))
            .collect()
    }
    fn holds(&self, i: usize) -> bool {
        (0..self.doc.shapes.len()).any(|j| self.doc.shapes[j].inside && self.owner(j) == Some(i))
    }
    /// A forma ou imagem embaixo do ponto, sem contar a seleção.
    pub(crate) fn under(&self, at: Pt) -> Option<usize> {
        let point = geo::Point::new(at[0], at[1]);
        (0..self.doc.shapes.len()).rev().find(|&i| {
            let s = &self.doc.shapes[i];
            if s.hidden || s.locked || s.inside || self.sel.contains(&i) {
                return false;
            }
            if s.raster.is_some() {
                return s.hit(at, 0.);
            }
            takes(s) && s.bbox().contains(at) && combine::solid(s).contains(&point)
        })
    }
    /// Põe as peças `items` dentro da peça `host`, sem abrir um passo no histórico.
    pub(crate) fn link(&mut self, host: usize, items: &[usize]) -> Result<()> {
        ensure!(
            !items.is_empty() && !items.contains(&host),
            "Selecione o que vai dentro da forma"
        );
        let base = &self.doc.shapes[host];
        ensure!(
            base.raster.is_some() || takes(base),
            "Solte em cima de uma forma fechada ou de uma imagem"
        );
        let one = (items.len() == 1).then(|| items[0]);
        // Uma imagem e uma forma: a imagem vira o papel, não importa quem foi arrastado.
        if let Some(item) = one {
            let (a, b) = (
                base.raster.is_some(),
                self.doc.shapes[item].raster.is_some(),
            );
            let pair = match (a, b) {
                (false, true) => Some((host, item)),
                (true, false) if takes(&self.doc.shapes[item]) => Some((item, host)),
                _ => None,
            };
            if let Some((shape, picture)) = pair {
                let mut paper = Paper::of(&self.doc.shapes[picture])?;
                let b = self.doc.shapes[shape].bbox();
                let frame = geo::LineString::from(paper.corners().to_vec());
                let frame = geo::Polygon::new(frame, vec![]);
                let covers = [b.min, [b.max[0], b.min[1]], b.max, [b.min[0], b.max[1]]]
                    .iter()
                    .all(|p| frame.intersects(&geo::Point::new(p[0], p[1])));
                if !covers {
                    paper.cover(b);
                }
                let s = &mut self.doc.shapes[shape];
                s.paper = Some(Arc::new(paper));
                s.fill = true;
                self.doc.shapes.remove(picture);
                self.sel = vec![shape - usize::from(picture < shape)];
                self.message = "A imagem virou o papel de fundo da forma".into();
                return Ok(());
            }
        }
        self.fit_inside(host, items);
        let mut group = path(&self.doc.shapes[host]);
        if group.is_empty() {
            group.push(self.available_groups().next().context("Limite de grupos")?);
        } else if !self.holds(host) {
            ensure!(group.len() < 60, "Limite de 64 níveis de grupos");
            let used: Vec<u32> = (self.doc.shapes.iter())
                .flat_map(|s| s.subgroups.iter().copied())
                .collect();
            group.push((1..).find(|id| !used.contains(id)).unwrap_or(1));
        }
        set_path(&mut self.doc.shapes[host], &group);
        let mut order: Vec<usize> = items.to_vec();
        order.sort_unstable();
        let mut moved: Vec<Shape> = order.iter().map(|&i| self.doc.shapes[i].clone()).collect();
        for s in &mut moved {
            let own: Vec<u32> = group.iter().copied().chain(path(s)).collect();
            set_path(s, &own);
            s.inside = true;
        }
        let kept = self.contents(host);
        let after = kept.last().copied().unwrap_or(host).max(host) + 1;
        let to = after - order.iter().filter(|&&i| i < after).count();
        for &i in order.iter().rev() {
            self.doc.shapes.remove(i);
        }
        let host = host - order.iter().filter(|&&i| i < host).count();
        self.doc.shapes.splice(to..to, moved);
        self.sel = vec![host];
        self.sel.extend(self.contents(host));
        self.sel.sort_unstable();
        self.message = format!(
            "{} dentro da forma. {} desvincula",
            crate::ui::count(items.len(), "peça ficou", "peças ficaram"),
            crate::keys::shown("Shift+U")
        );
        Ok(())
    }
    /// Reduz e centraliza as peças só quando elas não cabem onde foram soltas.
    fn fit_inside(&mut self, host: usize, items: &[usize]) {
        let base = &self.doc.shapes[host];
        let area = if base.raster.is_some() {
            let frame = geo::LineString::from(base.paths[0].clone());
            geo::MultiPolygon(vec![geo::Polygon::new(frame, vec![])])
        } else {
            combine::solid(base)
        };
        let Some(b) = bounds(items.iter().map(|&i| &self.doc.shapes[i])) else {
            return;
        };
        let fits = |c: Pt, k: f64| {
            let half = b.size().map(|v| (v * k / 2.).max(1e-3));
            let r = Bounds {
                min: [c[0] - half[0], c[1] - half[1]],
                max: [c[0] + half[0], c[1] + half[1]],
            };
            area.contains(&geo::Polygon::new(geo::LineString::from(r.rect()), vec![]))
        };
        let from = b.center();
        if fits(from, 1.) {
            return;
        }
        // O meio da forma ou, em uma lua, um ponto que esteja mesmo dentro dela.
        let mid = base.bbox().center();
        let mid = if area.contains(&geo::Point::new(mid[0], mid[1])) {
            mid
        } else {
            area.interior_point().map_or(mid, |p| [p.x(), p.y()])
        };
        let (mut low, mut high) = (0., 1.);
        if fits(mid, 1.) {
            low = 1.;
        } else {
            for _ in 0..24 {
                let k = (low + high) / 2.;
                if fits(mid, k) { low = k } else { high = k }
            }
            // Uma folga, para o texto não encostar na borda do corte.
            low *= 0.92;
        }
        let k = f64::max(low, 0.01);
        for &i in items {
            self.doc.shapes[i]
                .transform(|p| std::array::from_fn(|j| mid[j] + (p[j] - from[j]) * k));
        }
    }
    /// Vincula a seleção: a peça de trás recebe as outras.
    pub(crate) fn link_selection(&mut self) {
        if self.gesture.is_some() {
            // Durante o arraste a mesma tecla vale quando o botão for solto.
            return;
        }
        self.run(|a| {
            a.sel.sort_unstable();
            let host = (a.sel.iter().copied())
                .find(|&i| takes(&a.doc.shapes[i]) && !a.doc.shapes[i].inside)
                .or_else(|| a.sel.first().copied());
            let host = host.filter(|_| a.sel.len() > 1).context(
                "Selecione a forma e o que vai dentro dela, ou arraste uma peça segurando a tecla",
            )?;
            let items: Vec<usize> = a.sel.iter().copied().filter(|&i| i != host).collect();
            let before = a.doc.clone();
            a.checkpoint();
            a.link(host, &items).inspect_err(|_| a.doc = before)
        });
    }
    /// Solta tudo que está vinculado na seleção. As mudanças feitas ficam.
    pub(crate) fn unlink_selection(&mut self) {
        if self.gesture.is_some() {
            return;
        }
        self.run(|a| {
            // Quem perde um nível de grupo, e qual.
            let mut drop = std::collections::BTreeMap::new();
            let mut papers = vec![];
            for &i in &a.sel {
                let s = &a.doc.shapes[i];
                if !s.inside && s.paper.is_some() {
                    papers.push(i);
                }
                let host = if s.inside { a.owner(i) } else { Some(i) };
                let Some(host) = host else {
                    drop.insert(i, usize::MAX);
                    continue;
                };
                let list = a.contents(host);
                if list.is_empty() {
                    continue;
                }
                let level = path(&a.doc.shapes[host]).len() - 1;
                if s.inside {
                    drop.insert(i, level);
                    // A forma que ficou sem nada dentro também sai do vínculo.
                    if list.iter().all(|j| a.sel.contains(j)) {
                        drop.insert(host, level);
                    }
                } else {
                    drop.extend(list.into_iter().chain([host]).map(|j| (j, level)));
                }
            }
            ensure!(
                !drop.is_empty() || !papers.is_empty(),
                "Nenhuma peça vinculada na seleção"
            );
            let mut ids = a.available_groups();
            let mut renamed = std::collections::BTreeMap::new();
            let mut list = vec![];
            for (i, s) in a.doc.shapes.iter().enumerate() {
                let parts = if papers.contains(&i) {
                    unpaper(s)?
                } else {
                    vec![s.clone()]
                };
                for mut part in parts {
                    if let Some(&level) = drop.get(&i) {
                        let mut own = path(&part);
                        if level < own.len() {
                            own.remove(level);
                            // O número de um grupo de dentro pode já existir do lado de fora.
                            if level == 0
                                && let Some(first) = own.first_mut()
                            {
                                *first = *renamed
                                    .entry((part.group, *first))
                                    .or_insert_with(|| ids.next().unwrap_or(1));
                            }
                        }
                        set_path(&mut part, &own);
                        part.inside = false;
                    }
                    list.push((a.sel.contains(&i), part));
                }
            }
            a.checkpoint();
            a.sel = (0..list.len()).filter(|&i| list[i].0).collect();
            a.doc.shapes = list.into_iter().map(|v| v.1).collect();
            a.message = "Desvinculado. As mudanças ficaram".into();
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, side: f64) -> Shape {
        let b = Bounds::between([x, y], [x + side, y + side]);
        let mut s = Shape::new("Quadro", vec![b.rect()], INK);
        s.fill = true;
        s
    }
    fn photo(b: Bounds) -> Result<Shape> {
        let img = RgbaImage::from_fn(40, 20, |x, _| {
            image::Rgba(if x < 20 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            })
        });
        crate::images::raster_shape(&Shape::new("Foto", vec![b.rect()], INK), &img, b)
    }
    fn app(shapes: Vec<Shape>) -> App {
        let mut app = App {
            sel: (0..shapes.len()).collect(),
            ..Default::default()
        };
        app.doc.shapes = shapes;
        app
    }
    #[test]
    fn a_pattern_never_stretches_and_a_picture_does() -> Result<()> {
        let mut s = square(10., 10., 40.);
        s.paper = Some(Arc::new(Paper::pattern(0, [0; 3], [255; 3], s.bbox())?));
        let wide = |p: Pt| [10. + (p[0] - 10.) * 3., p[1]];
        let mut one = s.clone();
        one.paper = Some(Arc::new(Paper::of(&photo(s.bbox())?)?));
        s.transform(wide);
        one.transform(wide);
        assert_eq!(s.bbox().size(), [120., 40.]);
        assert_eq!(s.paper.as_ref().unwrap().size(), [WIDTH, WIDTH]);
        assert_eq!(one.paper.as_ref().unwrap().size(), [120., 40.]);
        // Girar gira os dois.
        s.rotate([0.; 2], 30.);
        assert!((s.paper.unwrap().angle() - 30.).abs() < 1e-6);
        Ok(())
    }
    #[test]
    fn a_picture_becomes_the_paper_and_comes_back_cut() -> Result<()> {
        let mut app = app(vec![
            square(20., 10., 10.),
            photo(Bounds::between([10., 10.], [50., 30.]))?,
        ]);
        let before = app.doc.clone();
        app.link_selection();
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!((app.doc.shapes.len(), app.undo.len()), (1, 1));
        let paper = app.doc.shapes[0].paper.clone().context("papel")?;
        assert_eq!(paper.size(), [40., 20.]);
        assert_eq!(app.host(), Some(0));
        // Na folha, a metade esquerda da foto é vermelha.
        let page = output::pixels(&app.doc, 100)?;
        let at =
            |x: f64, y: f64| page.get_pixel((x / 25.4 * 100.) as u32, (y / 25.4 * 100.) as u32);
        assert_eq!(at(25., 15.).0[..3], [255, 0, 0]);
        assert_eq!(at(12., 15.).0[3], 0);
        app.unlink_selection();
        assert_eq!(app.doc.shapes.len(), 2);
        assert!(app.doc.shapes[0].paper.is_none());
        let cut = app.doc.shapes[1].ink();
        assert!(distance(cut.min, [20., 10.]) < 0.6 && distance(cut.max, [30., 20.]) < 0.6);
        app.history(true);
        app.history(true);
        assert!(app.doc == before);
        Ok(())
    }
    #[test]
    fn linked_pieces_follow_the_shape_and_leave_with_the_changes() -> Result<()> {
        let mut app = app(vec![square(10., 10., 40.), square(100., 100., 60.)]);
        app.link_selection();
        assert!(app.error.is_none(), "{:?}", app.error);
        // A peça maior coube dentro da forma, no meio dela.
        let (host, item) = (app.doc.shapes[0].bbox(), app.doc.shapes[1].bbox());
        assert!(host.contains(item.min) && host.contains(item.max));
        assert!(distance(host.center(), item.center()) < 1e-6);
        assert_eq!((app.host(), app.contents(0)), (Some(0), vec![1]));
        let inner = item.size()[0];
        app.change(|s| s.transform(|p| [p[0] * 2., p[1]]));
        assert!((app.doc.shapes[1].bbox().size()[0] - inner * 2.).abs() < 1e-6);
        app.unlink_selection();
        assert!(app.doc.shapes.iter().all(|s| !s.inside && s.group == 0));
        assert!((app.doc.shapes[1].bbox().size()[0] - inner * 2.).abs() < 1e-6);
        assert_eq!(app.host(), None);
        app.unlink_selection();
        assert!(app.error.take().is_some());
        Ok(())
    }
    #[test]
    fn a_group_inside_a_shape_keeps_its_own_group() -> Result<()> {
        let mut shapes = vec![
            square(0., 0., 80.),
            square(10., 10., 5.),
            square(30., 10., 5.),
        ];
        shapes[1].group = 4;
        shapes[2].group = 4;
        let mut app = app(shapes);
        app.link_selection();
        assert_eq!(app.contents(0), [1, 2]);
        app.unlink_selection();
        let groups: Vec<_> = app.doc.shapes.iter().map(|s| s.group).collect();
        assert!(
            groups[0] == 0 && groups[1] != 0 && groups[1] == groups[2],
            "{groups:?}"
        );
        Ok(())
    }
    #[test]
    fn projects_keep_papers_and_links() -> Result<()> {
        let mut app = app(vec![square(10., 10., 40.), square(15., 15., 5.)]);
        app.link_selection();
        let b = app.doc.shapes[0].bbox();
        let mut p = Paper::pattern(5, [1, 2, 3], [4, 5, 6], b)?;
        (p.gap, p.layout, p.opacity) = (2., 1, 70);
        app.doc.shapes[0].paper = Some(Arc::new(p));
        let text = serde_json::to_string(&app.doc)?;
        let back: Doc = serde_json::from_str(&text)?;
        assert!(back == app.doc);
        // Uma peça comum não ganha nada no arquivo.
        let plain = serde_json::to_string(&square(0., 0., 1.))?;
        assert!(
            ["paper", "inside", "joined"]
                .iter()
                .all(|k| !plain.contains(k))
        );
        Ok(())
    }
}
