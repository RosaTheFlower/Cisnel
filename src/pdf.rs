// SPDX-License-Identifier: GPL-3.0-or-later
//! Lê a página de um PDF direto para peças do desenho, sem abrir outro programa: contornos
//! com as curvas, textos em uma peça por linha, imagens, degradês, padrões e recortes.
use crate::curves::{Contour, Node};
use crate::model::*;
use crate::paper::Paper;
use crate::{combine, images};
use anyhow::{Context as _, Result};
use geo::{BooleanOps, MultiPolygon};
use hayro::hayro_interpret::encode::EncodedShadingType;
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::gradient::{SvgGradient, SvgGradientKind};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::pattern::{Pattern, ShadingPattern, TilingPattern};
use hayro::hayro_interpret::util::{RectExt, TransformExt};
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, FillRule, Image, ImageData,
    ImageDrawProps, InterpreterCache, LumaData, Paint, SoftMask, StrokeProps, interpret_page,
};
use hayro::hayro_syntax::{Pdf, page::Page};
use hayro::kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape as _};
use image::{Rgba, RgbaImage};
use std::sync::Arc;

const MM: f64 = 25.4 / 72.;
/// Acima disto, traços seguidos com a mesma aparência viram uma peça só.
const MANY: usize = 6000;

/// Uma página lida.
pub(crate) struct Read {
    pub items: Vec<Shape>,
    pub size: Pt,
}
pub(crate) fn count(data: Vec<u8>) -> usize {
    Pdf::new(data).map_or(0, |p| p.pages().len())
}
pub(crate) fn read(data: Vec<u8>, page: usize) -> Result<Read> {
    let pdf = Pdf::new(data).map_err(|e| anyhow::anyhow!("O PDF não abriu: {e:?}"))?;
    let pages = pdf.pages();
    let one = pages.get(page).context("O PDF não tem esta página")?;
    let cache = InterpreterCache::new();
    let (w, h) = one.render_dimensions();
    let size = [w, h].map(|v| f64::from(v) * MM);
    let place = Affine::scale(MM) * one.initial_transform(true).to_kurbo();
    let area = Rect::new(0., 0., size[0], size[1]);
    let look = Default::default();
    let mut context = Context::new(place, area, &cache, one.xref(), look);
    let mut reader = Reader::new(size, Some(one));
    let crop = place.transform_rect_bbox(one.intersected_crop_box().to_kurbo());
    reader.push_clip_rect(&crop.intersect(area));
    interpret_page(one, &mut context, &mut reader);
    Ok(Read {
        items: reader.finish(),
        size,
    })
}

/// O texto que ainda pode receber a palavra seguinte da mesma linha.
struct Line {
    color: ([u8; 3], u8),
    origin: Point,
    along: Point,
    size: f64,
}
/// Um nível de recorte. Enquanto é um retângulo a conta de áreas não é necessária.
#[derive(Clone)]
struct Clip {
    room: Bounds,
    area: Option<MultiPolygon<f64>>,
}
struct Reader<'p, 'a> {
    out: Vec<Shape>,
    clips: Vec<Clip>,
    /// Opacidade de cada grupo aberto e se ele tem uma máscara que só a página pronta mostra.
    groups: Vec<(f32, bool)>,
    line: Option<Line>,
    /// O último preenchimento, para o contorno que vem logo depois virar a borda dele.
    last: Option<(BezPath, Affine)>,
    page: Option<&'p Page<'a>>,
    size: Pt,
    photo: Option<Arc<crate::picture::Picture>>,
}
fn pt(p: Point) -> Pt {
    [p.x, p.y]
}
fn bounds_of(r: Rect) -> Bounds {
    Bounds::between([r.x0, r.y0], [r.x1, r.y1])
}
fn within(outer: Bounds, b: Bounds) -> bool {
    (0..2).all(|k| b.min[k] >= outer.min[k] - 1e-3 && b.max[k] <= outer.max[k] + 1e-3)
}
fn meet(a: Bounds, b: Bounds) -> Option<Bounds> {
    let min = [0, 1].map(|k| a.min[k].max(b.min[k]));
    let max = [0, 1].map(|k| a.max[k].min(b.max[k]));
    (0..2)
        .all(|k| max[k] >= min[k])
        .then_some(Bounds { min, max })
}
/// Os contornos do caminho, em milímetros. Um preenchimento sempre fecha.
fn contours(path: &BezPath, place: Affine, fill: bool) -> Vec<Contour> {
    let mut out: Vec<Contour> = vec![];
    let mut now = Contour::default();
    let mut done = |c: &mut Contour| {
        let mut c = std::mem::take(c);
        let n = c.nodes.len();
        if n > 2 && (c.closed || fill) && distance(c.nodes[0].point, c.nodes[n - 1].point) < 1e-6 {
            c.nodes[0].incoming = c.nodes.pop().and_then(|end| end.incoming);
            c.closed = true;
        }
        c.closed |= fill;
        let bent = |c: &Contour| c.nodes.iter().any(|n| n.outgoing.is_some());
        if c.nodes.len() < 2 || (c.closed && c.nodes.len() < 3 && !bent(&c)) {
            // Um traço fechado de dois pontos é uma linha de ida e volta.
            if fill || c.nodes.len() < 2 {
                return;
            }
            c.closed = false;
        }
        out.push(c);
    };
    let at = |p: Point| pt(place * p);
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                done(&mut now);
                now.nodes.push(Node::corner(at(p)));
            }
            PathEl::LineTo(p) => now.nodes.push(Node::corner(at(p))),
            PathEl::QuadTo(a, p) => {
                let Some(prev) = now.nodes.last_mut() else {
                    continue;
                };
                let (a, p) = (at(a), at(p));
                let raise = |q: Pt| std::array::from_fn(|i| (q[i] + 2. * a[i]) / 3.);
                prev.outgoing = Some(raise(prev.point));
                let mut end = Node::corner(p);
                end.incoming = Some(raise(p));
                now.nodes.push(end);
            }
            PathEl::CurveTo(a, b, p) => {
                let Some(prev) = now.nodes.last_mut() else {
                    continue;
                };
                prev.outgoing = Some(at(a));
                let mut end = Node::corner(at(p));
                end.incoming = Some(at(b));
                now.nodes.push(end);
            }
            PathEl::ClosePath => {
                let start = now.nodes.first().map(|n| n.point);
                now.closed = true;
                done(&mut now);
                // Quem continua sem um novo começo parte do ponto em que fechou.
                now.nodes.extend(start.map(Node::corner));
            }
        }
    }
    done(&mut now);
    out
}
fn color_of(paint: &Paint) -> ([u8; 3], u8) {
    match paint {
        Paint::Color(c) => {
            let [r, g, b, a] = c.to_rgba().to_rgba8();
            ([r, g, b], (f32::from(a) / 2.55).round() as u8)
        }
        Paint::Pattern(_) => (INK, 100),
    }
}
fn scale_of(t: Affine) -> f64 {
    t.determinant().abs().sqrt()
}

impl<'p, 'a> Reader<'p, 'a> {
    fn new(size: Pt, page: Option<&'p Page<'a>>) -> Self {
        Self {
            out: vec![],
            clips: vec![],
            groups: vec![],
            line: None,
            last: None,
            page,
            size,
            photo: None,
        }
    }
    fn finish(mut self) -> Vec<Shape> {
        if self.out.len() > MANY {
            let list = std::mem::take(&mut self.out);
            for s in list {
                match self.out.last_mut() {
                    Some(p)
                        if s.raster.is_none()
                            && p.raster.is_none()
                            && s.paper.is_none()
                            && p.paper.is_none()
                            && (s.fill, s.color) == (p.fill, p.color)
                            && !s.fill
                            && s.appearance == p.appearance =>
                    {
                        p.append_paths(s);
                    }
                    _ => self.out.push(s),
                }
            }
        }
        self.out
    }
    fn opacity(&self) -> u8 {
        let all: f32 = self.groups.iter().map(|g| g.0).product();
        (all * 100.).round() as u8
    }
    /// A aparência depende de algo que as peças não guardam.
    fn masked(&self, own: bool, blend: BlendMode) -> bool {
        own || blend != BlendMode::Normal || self.groups.iter().any(|g| g.1)
    }
    /// Recorta a peça no que está valendo e a põe na lista.
    fn put(&mut self, mut s: Shape) {
        let Some(b) = bounds([&s]) else { return };
        if !(b.min.iter().chain(&b.max)).all(|v| v.abs() < 1e5) {
            return;
        }
        for clip in self.clips.iter().rev() {
            let b = s.bbox();
            if within(clip.room, b) && clip.area.is_none() {
                continue;
            }
            if meet(clip.room, b).is_none() {
                return;
            }
            let area = clip.area.clone().unwrap_or_else(|| {
                let ring = geo::LineString::from(clip.room.rect());
                MultiPolygon(vec![geo::Polygon::new(ring, vec![])])
            });
            let kept = if s.raster.is_some() {
                s.carve(&area).ok().flatten()
            } else if s.fill {
                let left = combine::clean(combine::solid(&s).intersection(&area));
                let from = combine::Source::of([&s]);
                (!left.0.is_empty()).then(|| {
                    from.put(&mut s, &left);
                    s.clone()
                })
            } else {
                let lines = geo::MultiLineString(
                    (s.paths.iter())
                        .map(|p| geo::LineString::from(p.clone()))
                        .collect(),
                );
                let cut = area.clip(&lines, false);
                s.curves.clear();
                s.paths = (cut.into_iter())
                    .map(|l| l.0.iter().map(|c| [c.x, c.y]).collect::<Path>())
                    .filter(|p| p.len() > 1)
                    .collect();
                (!s.paths.is_empty()).then(|| s.clone())
            };
            let Some(kept) = kept else { return };
            s = kept;
        }
        if s.paths.iter().flatten().next().is_some() {
            self.out.push(s);
        }
    }
    fn fill(&mut self, path: &BezPath, place: Affine, rule: FillRule, props: &DrawProps<'a>) {
        let list = contours(path, place, true);
        if list.is_empty() {
            return;
        }
        let (color, alpha) = color_of(&props.paint);
        let mut s = Shape::from_curves("Vetor", list, color);
        if rule == FillRule::NonZero {
            nonzero(&mut s);
        }
        s.fill = true;
        s.appearance.fill_opacity = alpha;
        s.appearance.opacity = self.opacity();
        if self.masked(props.soft_mask.is_some(), props.blend_mode) {
            s.paper = self.page_paper();
        } else if let Paint::Pattern(p) = &props.paint {
            match &**p {
                Pattern::Shading(p) => {
                    if !self.shade(&mut s, p) {
                        return;
                    }
                }
                Pattern::Tiling(p) => s.paper = tile(p).map(Arc::new),
            }
        }
        if s.paper.is_some() {
            s.color = [255; 3];
            s.appearance.fill_opacity = 0;
        }
        self.put(s);
    }
    fn stroke(&mut self, path: &BezPath, place: Affine, props: &DrawProps<'a>, look: &StrokeProps) {
        let list = contours(path, place, false);
        if list.is_empty() {
            return;
        }
        let (color, alpha) = color_of(&props.paint);
        let mut s = Shape::from_curves("Linha", list, color);
        s.fill = false;
        s.appearance.opacity = self.opacity();
        s.appearance.stroke_opacity = alpha;
        line_look(&mut s.appearance, look, scale_of(place));
        self.put(s);
    }
    /// O degradê vira o da peça. O que não cabe nele vira o papel de fundo.
    fn shade(&mut self, s: &mut Shape, p: &ShadingPattern) -> bool {
        if let Some(clip) = &p.shading.clip_path {
            let list = contours(clip, Affine::IDENTITY, true);
            let mask = Shape::from_curves("", list, INK);
            let left = combine::clean(combine::solid(s).intersection(&combine::solid(&mask)));
            if left.0.is_empty() {
                return false;
            }
            let from = combine::Source::of([&*s, &mask]);
            from.put(s, &left);
        }
        let made = p.encode();
        if let EncodedShadingType::RadialAxial(g) = &made.shading_type
            && let Some(g) = g.as_svg_gradient(&made, 0.01)
            && gradient(s, &g)
        {
            return true;
        }
        let b = s.bbox();
        let Some(b) = meet(b, Bounds::between([0.; 2], self.size)) else {
            return false;
        };
        let [w, h] = b.size();
        let scale = (1500. / w.max(h).max(0.1)).min(8.);
        let room = Rect::new(b.min[0], b.min[1], b.max[0], b.max[1]);
        let mut px: Vec<u8> = vec![];
        let (w, h, place) = made.sample_texture(room, scale as f32, |c| {
            px.extend(c.map(|v| (v * 255.).round().clamp(0., 255.) as u8));
        });
        let Some(img) = RgbaImage::from_raw(w, h, px) else {
            return false;
        };
        let at = |x: u32, y: u32| pt(place * Point::new(f64::from(x), f64::from(y)));
        s.paper = Paper::placed(&img, [at(0, 0), at(w, 0), at(0, h)], false)
            .ok()
            .map(Arc::new);
        true
    }
    /// A página pronta como papel, para o que só existe misturado com o fundo.
    fn page_paper(&mut self) -> Option<Arc<Paper>> {
        let page = self.page?;
        if self.photo.is_none() {
            let img = photo(page)?;
            self.photo = images::encode_pixels(&img).ok();
        }
        let [w, h] = self.size;
        let frame = [[0., 0.], [w, 0.], [0., h]];
        Paper::with(self.photo.clone()?, frame, false)
            .ok()
            .map(Arc::new)
    }
}
fn line_look(a: &mut Appearance, look: &StrokeProps, scale: f64) {
    a.width = (f64::from(look.line_width) * scale).clamp(0.01, 100.) as f32;
    a.cap = match look.line_cap {
        hayro::kurbo::Cap::Butt => 0,
        hayro::kurbo::Cap::Round => 1,
        hayro::kurbo::Cap::Square => 2,
    };
    a.join = match look.line_join {
        hayro::kurbo::Join::Miter => 0,
        hayro::kurbo::Join::Round => 1,
        hayro::kurbo::Join::Bevel => 2,
    };
    let mut dash: Vec<f32> = (look.dash_array.iter())
        .map(|v| (f64::from(*v) * scale).clamp(0.01, 1000.) as f32)
        .collect();
    if dash.len() % 2 == 1 {
        dash.extend_from_within(..);
    }
    if let [on, off, tail @ ..] = &dash[..]
        && look.dash_array.iter().any(|v| *v > 0.)
    {
        a.dashed = true;
        a.dash = [*on, *off];
        a.dash_tail = tail.iter().take(62).copied().collect();
    }
}
/// Partes que se cobrem não se furam. O desenho aqui fura sempre, então elas são unidas.
fn nonzero(s: &mut Shape) {
    if s.paths.len() < 2 {
        return;
    }
    let (_, mixed) = combine::apart(s.paths.iter());
    if mixed.len() < 2 {
        return;
    }
    use geo::Area;
    use geo::algorithm::bool_ops::FillRule::{EvenOdd, NonZero};
    let none = MultiPolygon::<f64>(vec![]);
    let all = MultiPolygon(
        (s.paths.iter())
            .map(|p| geo::Polygon::new(geo::LineString::from(p.clone()), vec![]))
            .collect(),
    );
    let whole = all.union_with_fill_rule(&none, NonZero);
    let odd = all.union_with_fill_rule(&none, EvenOdd);
    if whole.unsigned_area() - odd.unsigned_area() > 1e-4 {
        let from = combine::Source::of([&*s]);
        from.put(s, &combine::clean(whole));
    }
}
/// Passa o degradê do PDF para o da peça. Devolve se coube.
fn gradient(s: &mut Shape, g: &SvgGradient) -> bool {
    let tint = |c: [f32; 4]| [0, 1, 2].map(|i| (c[i] * 255.).round().clamp(0., 255.) as u8);
    let (Some(first), Some(last)) = (g.stops.first(), g.stops.last()) else {
        return false;
    };
    let b = s.bbox();
    let [w, h] = b.size();
    if w < 1e-6 || h < 1e-6 || g.stops.len() > 64 {
        return false;
    }
    // Posição de uma cor do degradê medida no eixo da peça.
    let (scale, shift);
    let a = &mut s.appearance;
    match g.kind {
        SvgGradientKind::Linear { start, end } => {
            let (p, q) = (g.transform * start, g.transform * end);
            // As linhas de mesma cor são as transformadas da perpendicular do eixo.
            let side = Point::new(start.x - (end.y - start.y), start.y + (end.x - start.x));
            let side = g.transform * side - p;
            let mut normal = [-side.y, side.x];
            let l = normal[0].hypot(normal[1]);
            if l < 1e-12 {
                return false;
            }
            normal = normal.map(|v| v / l);
            let along = |q: Pt| q[0] * normal[0] + q[1] * normal[1];
            if along(pt(q)) < along(pt(p)) {
                normal = normal.map(|v| -v);
            }
            let along = |q: Pt| q[0] * normal[0] + q[1] * normal[1];
            a.gradient_angle = normal[1].atan2(normal[0]).to_degrees().rem_euclid(360.);
            let [from, to] = a.gradient_axis(b).map(along);
            let long = (to - from).max(1e-9);
            scale = (along(pt(q)) - along(pt(p))) / long;
            shift = (along(pt(p)) - from) / long;
        }
        SvgGradientKind::Radial {
            start_center,
            start_radius,
            end_center,
            end_radius,
        } => {
            if start_center.distance(end_center) > f64::from(end_radius) * 0.02
                || end_radius <= start_radius
            {
                return false;
            }
            let r = f64::from(end_radius);
            let [x, y] = pt(g.transform * end_center);
            let [k0, k1, k2, k3, ..] = g.transform.as_coeffs();
            a.radial_gradient = Some([
                ((x - b.min[0]) / w).clamp(-10000., 10000.),
                ((y - b.min[1]) / h).clamp(-10000., 10000.),
                (r * k0.hypot(k2) / w).clamp(1e-6, 10000.),
                (r * k1.hypot(k3) / h).clamp(1e-6, 10000.),
            ]);
            shift = f64::from(start_radius) / r;
            scale = 1. - shift;
        }
    }
    let place = |o: f32| shift + f64::from(o) * scale;
    // As cores das pontas são as que caem em 0 e em 1 do eixo da peça.
    let at = |t: f64| {
        let mut before = first;
        for stop in &g.stops {
            let (x, y) = (place(before.offset), place(stop.offset));
            if y >= t {
                let k = if y - x < 1e-9 {
                    1.
                } else {
                    ((t - x) / (y - x)).clamp(0., 1.) as f32
                };
                let c = |i: usize| before.color[i] + (stop.color[i] - before.color[i]) * k;
                return [c(0), c(1), c(2), c(3)];
            }
            before = stop;
        }
        last.color
    };
    let (start, end) = (at(0.), at(1.));
    s.color = tint(start);
    a.fill_opacity = 100;
    a.gradient = Some(tint(end));
    let middle: Vec<_> = (g.stops.iter())
        .map(|stop| (place(stop.offset), stop.color))
        .filter(|(t, _)| *t > 1e-4 && *t < 1. - 1e-4)
        .collect();
    a.gradient_stops = middle.iter().map(|(t, c)| (*t as f32, tint(*c))).collect();
    let alpha: Vec<u8> = std::iter::once(start[3])
        .chain(middle.iter().map(|(_, c)| c[3]))
        .chain([end[3]])
        .map(|v| (v * 100.).round().clamp(0., 100.) as u8)
        .collect();
    if alpha.iter().any(|v| *v != 100) {
        a.gradient_alpha = alpha;
    }
    true
}
/// Um ladrilho do padrão do PDF, pronto para se repetir dentro da peça.
fn tile(p: &TilingPattern) -> Option<Paper> {
    let [x, y] = [p.x_step, p.y_step].map(|v| f64::from(v.abs()));
    let [a, b, c, d, ..] = p.matrix.as_coeffs();
    let (kx, ky) = (a.hypot(b), c.hypot(d));
    let size = [x * kx, y * ky];
    if size.iter().any(|v| !(0.01..2000.).contains(v)) {
        return None;
    }
    let mut cell = Reader::new(size, None);
    let over = |long: f64, step: f64| i32::from(long > step * 1.001);
    let (nx, ny) = (over(p.bbox.width(), x), over(p.bbox.height(), y));
    for j in -ny..=ny {
        for i in -nx..=nx {
            let by = Affine::translate((f64::from(i) * x, f64::from(j) * y));
            let home = Affine::translate((-p.bbox.x0, -p.bbox.y0));
            p.interpret(&mut cell, Affine::scale_non_uniform(kx, ky) * home * by)?;
        }
    }
    let density = (400. / size[0].max(size[1])).clamp(8., 60.);
    let area = Bounds::between([0.; 2], size);
    let img = crate::paper::paint(cell.finish(), area, density).ok()?;
    let at = |u: f64, v: f64| pt(p.matrix * Point::new(p.bbox.x0 + u, p.bbox.y0 + v));
    let mut paper = Paper::placed(&img, [at(0., 0.), at(x, 0.), at(0., y)], true).ok()?;
    paper.opacity = (p.opacity * 100.).round().clamp(0., 100.) as u8;
    Some(paper)
}
fn photo(page: &Page) -> Option<RgbaImage> {
    let (w, h) = page.render_dimensions();
    let k = (3000. / w.max(h)).clamp(0.2, 300. / 72.);
    crate::convert::page_image(page, &hayro::RenderCache::new(), k)
}
fn picture(data: ImageData, alpha: Option<LumaData>) -> Option<(RgbaImage, [f64; 2])> {
    let (w, h) = (data.width(), data.height());
    let (sx, sy) = data.scale_factors();
    let mut img = match data {
        ImageData::Rgb(d) => {
            let px = d.data.as_chunks::<3>().0.iter();
            RgbaImage::from_raw(w, h, px.flat_map(|&[r, g, b]| [r, g, b, 255]).collect())?
        }
        ImageData::Luma(d) => {
            let px = d.data.iter().flat_map(|&v| [v, v, v, 255]);
            RgbaImage::from_raw(w, h, px.collect())?
        }
    };
    if let Some(a) = alpha {
        if a.width > w || a.height > h {
            // Uma máscara maior que a foto guarda a borda fina: a foto sobe até ela.
            let (w, h) = (a.width.max(w), a.height.max(h));
            img = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
        }
        let (w, h) = img.dimensions();
        for (x, y, p) in img.enumerate_pixels_mut() {
            let u = (u64::from(x) * u64::from(a.width) / u64::from(w)) as usize;
            let v = (u64::from(y) * u64::from(a.height) / u64::from(h)) as usize;
            p[3] = a.data.get(v * a.width as usize + u).copied().unwrap_or(255);
        }
    }
    Some((
        img,
        [f64::from(w) * f64::from(sx), f64::from(h) * f64::from(sy)],
    ))
}

impl<'a> Device<'a> for Reader<'_, 'a> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        self.line = None;
        let place = props.transform;
        let before = self.last.take();
        let plain = matches!(props.paint, Paint::Color(_));
        match mode {
            DrawMode::Fill(rule) => {
                let n = self.out.len();
                self.fill(path, place, *rule, &props);
                if self.out.len() == n + 1 {
                    self.last = Some((path.clone(), place));
                }
            }
            DrawMode::Stroke(look) => {
                // O mesmo caminho preenchido e depois contornado é uma peça só.
                if plain
                    && let Some((old, at)) = before
                    && at == place
                    && old.elements() == path.elements()
                    && let Some(s) = self.out.last_mut()
                    && s.fill
                {
                    let (color, alpha) = color_of(&props.paint);
                    s.appearance.edge = Some(color);
                    s.appearance.stroke_opacity = alpha;
                    line_look(&mut s.appearance, look, scale_of(place));
                    return;
                }
                self.stroke(path, place, &props, look);
            }
            DrawMode::FillAndStroke(rule, look) => {
                let n = self.out.len();
                self.fill(path, place, *rule, &props);
                if let Some(s) = self.out.get_mut(n) {
                    s.appearance.edge = Some(s.color);
                    line_look(&mut s.appearance, look, scale_of(place));
                }
            }
            DrawMode::Invisible => {}
        }
    }
    fn push_clip_path(&mut self, clip: &ClipPath) {
        let room = bounds_of(clip.path.bounding_box());
        let rect = clip.path.elements().len() <= 6
            && (clip.path.elements().iter()).all(|e| match e {
                PathEl::MoveTo(p) | PathEl::LineTo(p) => {
                    let on = |v: f64, k: usize| {
                        (v - room.min[k]).abs() < 1e-6 || (v - room.max[k]).abs() < 1e-6
                    };
                    on(p.x, 0) && on(p.y, 1)
                }
                PathEl::ClosePath => true,
                _ => false,
            });
        let area = (!rect).then(|| {
            let list = contours(&clip.path, Affine::IDENTITY, true);
            let mut s = Shape::from_curves("", list, INK);
            if clip.fill == FillRule::NonZero {
                nonzero(&mut s);
            }
            s.polygons()
        });
        self.clips.push(Clip { room, area });
    }
    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'a>>,
        blend: BlendMode,
        _: bool,
        _: bool,
    ) {
        let odd = mask.is_some() || blend != BlendMode::Normal;
        self.groups.push((opacity, odd));
    }
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        self.last = None;
        if matches!(mode, DrawMode::Invisible) {
            return;
        }
        let mut path = BezPath::new();
        let mut text = String::new();
        let mut start = None;
        for glyph in run.glyphs() {
            match &**glyph {
                Glyph::Outline(g) => {
                    start.get_or_insert(props.transform * glyph.transform());
                    path.extend((glyph.transform() * g.outline()).elements().iter().copied());
                    match g.as_unicode() {
                        Some(BfString::Char(c)) => text.push(c),
                        Some(BfString::String(s)) => text.push_str(&s),
                        None => {}
                    }
                }
                Glyph::Type3(g) => {
                    g.interpret(self, props.transform, glyph.transform(), &props.paint)
                }
            }
        }
        let Some(start) = start.filter(|_| !path.elements().is_empty()) else {
            return;
        };
        let n = self.out.len();
        match mode {
            DrawMode::Stroke(look) => self.stroke(&path, props.transform, &props, look),
            _ => self.fill(&path, props.transform, FillRule::NonZero, &props),
        }
        if self.out.len() != n + 1 {
            self.line = None;
            return;
        }
        let mut word: String = text.chars().filter(|c| !c.is_control()).collect();
        word = word.trim_end().to_owned();
        // A altura de uma letra é 1/1000 do quadro da fonte.
        let [a, b, c, d, x, y] = start.as_coeffs();
        let size = c.hypot(d) * 1000.;
        let long = a.hypot(b).max(1e-12);
        let now = Line {
            color: color_of(&props.paint),
            origin: Point::new(x, y),
            along: Point::new(a / long, b / long),
            size,
        };
        let joins = self.line.as_ref().is_some_and(|l| {
            let step = now.origin - l.origin;
            let off = step.x * l.along.y - step.y * l.along.x;
            matches!(mode, DrawMode::Fill(_))
                && l.color == now.color
                && (l.along - now.along).hypot() < 1e-3
                && off.abs() < size * 0.05
                && (l.size - size).abs() < size * 0.02
        });
        if joins
            && n > 0
            && self.out[n].appearance == self.out[n - 1].appearance
            && let Some(next) = self.out.pop()
            && let Some(s) = self.out.last_mut()
        {
            // Longe demais é outra coluna, não a palavra seguinte.
            let gap = next.bbox().min[0] - s.bbox().max[0];
            if gap.abs() < size * 1.5 || now.along.x.abs() < 0.99 {
                if gap > size * 0.18 {
                    s.name.push(' ');
                }
                s.name.push_str(&word);
                s.append_paths(next);
                return;
            }
            self.out.push(next);
        }
        if let Some(s) = self.out.last_mut()
            && !word.trim().is_empty()
        {
            s.name = word.trim().chars().take(80).collect();
        }
        self.line = Some(now);
    }
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        (self.line, self.last) = (None, None);
        let mut made = None;
        match image {
            Image::Raster(r) => r.with_rgba(|data, alpha| made = picture(data, alpha), None),
            Image::Stencil(s) => s.with_stencil(
                |mask, paint| {
                    let ([r, g, b], a) = color_of(paint);
                    let ink = |v: u8| Rgba([r, g, b, (u16::from(v) * u16::from(a) / 100) as u8]);
                    let w = mask.width.max(1);
                    let img = RgbaImage::from_fn(w, mask.height, |x, y| {
                        ink(mask.data.get((y * w + x) as usize).copied().unwrap_or(0))
                    });
                    let (sx, sy) = mask.scale_factors;
                    let size = [
                        f64::from(w) * f64::from(sx),
                        f64::from(mask.height) * f64::from(sy),
                    ];
                    made = Some((img, size));
                },
                None,
            ),
        }
        let Some((img, [w, h])) = made else { return };
        let at = |x: f64, y: f64| pt(props.transform * Point::new(x, y));
        let quad = vec![at(0., 0.), at(w, 0.), at(w, h), at(0., h), at(0., 0.)];
        let area = distance(quad[0], quad[1]) * distance(quad[0], quad[3]);
        if area < 1e-6 {
            return;
        }
        let mut s = Shape::new("Imagem", vec![quad], INK);
        s.appearance.opacity = self.opacity();
        if self.masked(props.soft_mask.is_some(), props.blend_mode) {
            // A máscara do grupo só existe na página pronta.
            s.fill = true;
            s.appearance.fill_opacity = 0;
            s.paper = self.page_paper();
        } else {
            s.action = Action::Print;
            s.raster = images::encode_pixels(&img).ok();
            if s.raster.is_none() {
                return;
            }
        }
        self.put(s);
    }
    fn pop_clip(&mut self) {
        self.clips.pop();
    }
    fn pop_transparency_group(&mut self) {
        self.groups.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output;
    use geo::Area;

    fn written(shapes: Vec<Shape>) -> Result<Vec<Shape>> {
        let doc = Doc {
            size: [100., 80.],
            shapes,
            ..Default::default()
        };
        let page = read(output::encode(&doc, "pdf", 96)?, 0)?;
        assert!(distance(page.size, doc.size) < 0.1);
        Ok(page.items)
    }
    #[test]
    fn own_files_come_back_with_curves_colors_and_places() -> Result<()> {
        let round = crate::canvas::arc(Bounds::between([10.; 2], [40.; 2]), 0., 360.);
        let mut disc = Shape::from_curves("D", vec![round], [200, 30, 60]);
        disc.fill = true;
        disc.appearance.edge = Some([0, 0, 200]);
        disc.appearance.width = 1.5;
        let mut line = Shape::new("L", vec![vec![[50., 10.], [90., 30.]]], [0, 120, 0]);
        line.fill = false;
        line.appearance.width = 0.8;
        let items = written(vec![disc.clone(), line])?;
        assert_eq!(
            items.len(),
            2,
            "{:?}",
            items.iter().map(|s| &s.name).collect::<Vec<_>>()
        );
        let d = &items[0];
        assert!(d.fill && d.color == [200, 30, 60] && d.appearance.edge == Some([0, 0, 200]));
        assert!((d.appearance.width - 1.5).abs() < 0.01);
        assert!(distance(d.bbox().center(), [25., 25.]) < 0.01);
        assert!(d.curves.len() == 1 && d.curves[0].nodes.len() <= 8);
        let k = d.polygons().unsigned_area() / disc.polygons().unsigned_area();
        assert!((k - 1.).abs() < 1e-3);
        assert!(!items[1].fill && items[1].color == [0, 120, 0]);
        Ok(())
    }
    #[test]
    fn gradients_and_pictures_come_back() -> Result<()> {
        let b = Bounds::between([10.; 2], [50., 30.]);
        let mut s = Shape::new("G", vec![b.rect()], [255, 0, 0]);
        s.appearance.gradient = Some([0, 0, 255]);
        let img = RgbaImage::from_fn(20, 10, |x, _| {
            Rgba(if x < 10 { [0, 200, 0, 255] } else { [0; 4] })
        });
        let base = Shape::new("F", vec![b.rect()], INK);
        let photo = images::raster_shape(&base, &img, Bounds::between([55., 40.], [95., 60.]))?;
        let items = written(vec![s, photo])?;
        assert_eq!(items.len(), 2);
        let g = &items[0];
        let end = g.appearance.gradient.context("degradê")?;
        assert!(g.color[0] > 245 && end[2] > 245, "{:?} {end:?}", g.color);
        assert!(
            g.appearance
                .gradient_angle
                .min(360. - g.appearance.gradient_angle)
                < 0.1
        );
        let p = &items[1];
        let quad = &p.paths[0];
        assert!(distance(quad[0], [55., 40.]) < 0.05 && distance(quad[2], [95., 60.]) < 0.05);
        let back = p.raster.as_ref().context("imagem")?.image()?;
        let (w, h) = back.dimensions();
        assert!(back.get_pixel(w / 4, h / 2)[1] > 190 && back.get_pixel(w * 3 / 4, h / 2)[3] < 5);
        Ok(())
    }
    /// Compara a leitura dos PDFs de `CISNEL_PDFS` com a página pronta.
    #[test]
    fn own_pdfs() -> Result<()> {
        let Some(dir) = std::env::var_os("CISNEL_PDFS").map(std::path::PathBuf::from) else {
            return Ok(());
        };
        for file in std::fs::read_dir(&dir)?.flatten().map(|f| f.path()) {
            if file.extension().is_none_or(|e| e != "pdf") {
                continue;
            }
            let data = std::fs::read(&file)?;
            let t = std::time::Instant::now();
            let page = match read(data.clone(), 0) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{} {e}", file.display());
                    continue;
                }
            };
            let took = t.elapsed();
            let nodes: usize = page.items.iter().flat_map(|s| &s.paths).map(Vec::len).sum();
            let doc = Doc {
                size: page.size,
                shapes: page.items,
                ..Default::default()
            };
            let ok = doc.validate();
            let mut ours = output::pixels(&doc, 72)?;
            let pdf = Pdf::new(data).map_err(|e| anyhow::anyhow!("{e:?}"))?;
            let cache = hayro::RenderCache::new();
            let mut real =
                crate::convert::page_image(&pdf.pages()[0], &cache, 1.).context("página")?;
            crate::convert::on_white(&mut ours);
            crate::convert::on_white(&mut real);
            let (w, h) = (
                ours.width().min(real.width()),
                ours.height().min(real.height()),
            );
            let mut sum = 0_u64;
            for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                let (a, b) = (ours.get_pixel(x, y), real.get_pixel(x, y));
                sum += (0..3).map(|k| u64::from(a[k].abs_diff(b[k]))).sum::<u64>();
            }
            let mean = sum as f64 / f64::from(w * h * 3);
            eprintln!(
                "{} {took:?} peças {} pontos {nodes} diferença {mean:.2} {ok:?}",
                file.file_name().unwrap().to_string_lossy(),
                doc.shapes.len()
            );
            let mut both = RgbaImage::new(w * 2, h);
            image::imageops::replace(&mut both, &ours, 0, 0);
            image::imageops::replace(&mut both, &real, i64::from(w), 0);
            both.save(file.with_extension("png"))?;
        }
        Ok(())
    }
}
