// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::picture::Picture;
use crate::ui::{heading, note, primary};
use egui::{TextureHandle, Ui};
use std::{io::Cursor, sync::Arc};

#[derive(Default)]
pub struct Images {
    textures: Vec<(Arc<Picture>, TextureHandle)>,
    /// Imagens grandes que ainda estão sendo abertas, fora da tela.
    loading: Vec<(Arc<Picture>, std::thread::JoinHandle<egui::ColorImage>)>,
    /// A cópia pequena que aparece até a imagem inteira ficar pronta.
    stands: Vec<(Arc<Picture>, Arc<Picture>)>,
    /// Resultados de misturas, que não são peças do projeto.
    pub extra: Vec<Arc<Picture>>,
    /// Imagens alargadas pela sangria.
    pub bled: Vec<Arc<Picture>>,
    pub calibration: Option<(usize, Vec<Pt>)>,
    crop_margins: [f64; 4],
    stipple: Stipple,
    dot_preview: Option<(Shape, Vec<Pt>)>,
    pub trace_alpha: bool,
    by_color: bool,
    target: Color,
    tolerance: u8,
    pub outer: bool,
    /// Área escolhida para vetorizar, em mm da página.
    pub area: Option<Bounds>,
    pub pick_area: bool,
    /// Manchas menores que esta parte da maior peça são ignoradas, em %.
    despeckle: f64,
    high_pass: bool,
    high: f64,
    smooth: f64,
    /// Prévia em contorno, em vez de área cheia.
    outline_preview: bool,
    pub camera_name: String,
}
pub fn bitmap(data: &[u8], width: f64, name: &str) -> Result<Shape> {
    let picture = Picture::read(data)?;
    let img = picture.image()?;
    let ratio = img.height() as f64 / img.width() as f64;
    let frame = Bounds {
        min: [10., 10.],
        max: [10. + width, 10. + width * ratio],
    };
    let mut shape = Shape::new(name, vec![frame.rect()], INK);
    shape.action = Action::Print;
    shape.raster = Some(Arc::new(picture));
    Ok(shape)
}
pub fn studio_preview(data: &[u8], width: f64) -> Result<Shape> {
    ensure!(
        data.starts_with(b"silhouette05;") && data.len() >= 1024,
        "Versão STUDIO3 desconhecida"
    );
    let size = |i| u64::from_le_bytes(data[i..i + 8].try_into().unwrap()) as usize;
    let mut start = 1024usize;
    for offset in [16, 24] {
        start = start
            .checked_add(size(offset))
            .context("Bloco STUDIO3 inválido")?;
    }
    let end = start
        .checked_add(size(32))
        .context("Tamanho de prévia inválido")?;
    let bytes = data.get(start..end).context("Prévia corrompida")?;
    ensure!(bytes.starts_with(b"\x89PNG"), "Arquivo sem prévia PNG");
    bitmap(bytes, width, "Prévia STUDIO3")
}
pub(crate) fn decode(data: &Picture) -> Result<image::RgbaImage> {
    Ok(Arc::unwrap_or_clone(data.image()?))
}
/// A imagem no tamanho que a placa de vídeo aceita. Se não abrir, um ponto vazio.
fn to_screen(data: &Picture, max: u32) -> egui::ColorImage {
    let Ok(img) = data.image() else {
        return egui::ColorImage::new([1, 1], egui::Color32::TRANSPARENT);
    };
    let side = |img: &image::RgbaImage| [img.width() as usize, img.height() as usize];
    let most = img.width().max(img.height());
    if most > max {
        let fit = |v: u32| (u64::from(v) * u64::from(max) / u64::from(most)).max(1) as u32;
        let img = image::imageops::thumbnail(&*img, fit(img.width()), fit(img.height()));
        return egui::ColorImage::from_rgba_unmultiplied(side(&img), img.as_raw());
    }
    egui::ColorImage::from_rgba_unmultiplied(side(&img), img.as_raw())
}
impl Images {
    pub fn sync(&mut self, ctx: &egui::Context, doc: &Doc) {
        let seen = || {
            let others = doc.boards.list.iter().filter_map(|b| b.sheet.as_ref());
            doc.visible()
                .chain(others.flat_map(|s| s.shapes.iter().filter(|s| !s.hidden)))
        };
        let shades: Vec<_> = seen()
            .filter(|s| s.appearance.shadow.is_some())
            .filter_map(|s| crate::shadow::stencil(s.raster.as_ref()?))
            .collect();
        // O papel de fundo se repete, e a textura dele também.
        let mut papers: Vec<(Arc<Picture>, bool)> = vec![];
        for p in seen().filter_map(|s| s.paper.as_ref()) {
            let shown = p.shown();
            if !papers.iter().any(|(q, _)| Arc::ptr_eq(q, &shown)) {
                papers.push((shown, p.repeat));
            }
        }
        let used = || seen().filter_map(|s| s.raster.as_ref()).chain(&shades);
        let mut extra = self.extra.clone();
        let bled = self.bled.clone();
        self.stands
            .retain(|(big, _)| !self.textures.iter().any(|(t, _)| Arc::ptr_eq(t, big)));
        extra.extend(self.stands.iter().map(|(_, small)| small.clone()));
        let used = || {
            used()
                .chain(&extra)
                .chain(&bled)
                .chain(papers.iter().map(|p| &p.0))
        };
        self.textures
            .retain(|(data, _)| used().any(|r| Arc::ptr_eq(r, data)));
        let load = |data: &Arc<Picture>, color| {
            let tiled = papers.iter().any(|(p, on)| *on && Arc::ptr_eq(p, data));
            let look = if tiled {
                egui::TextureOptions::LINEAR_REPEAT
                    .with_mipmap_mode(Some(egui::TextureFilter::Linear))
            } else {
                egui::TextureOptions::LINEAR
            };
            ctx.load_texture("imagem", color, look)
        };
        for i in (0..self.loading.len()).rev() {
            if self.loading[i].1.is_finished() {
                let (data, worker) = self.loading.swap_remove(i);
                let color = worker.join().unwrap_or_default();
                let made = load(&data, color);
                self.textures.push((data, made));
            }
        }
        let max = ctx.input(|i| i.max_texture_side).min(4096) as u32;
        for data in used() {
            if self.textures.iter().any(|(t, _)| Arc::ptr_eq(t, data)) || self.is_loading(data) {
                continue;
            }
            if !data.heavy() {
                self.textures
                    .push((data.clone(), load(data, to_screen(data, max))));
            } else if self.loading.len() < 3 {
                let (big, ctx) = (data.clone(), ctx.clone());
                let worker = std::thread::spawn(move || {
                    let color = to_screen(&big, max);
                    big.outline();
                    ctx.request_repaint();
                    big.settle();
                    color
                });
                self.loading.push((data.clone(), worker));
            }
        }
    }
    pub fn is_loading(&self, data: &Arc<Picture>) -> bool {
        self.loading.iter().any(|(key, _)| Arc::ptr_eq(key, data))
    }
    pub fn texture(&self, data: &Arc<Picture>) -> Option<egui::TextureId> {
        let own = |data| {
            let found = self.textures.iter().find(|(key, _)| Arc::ptr_eq(key, data));
            found.map(|(_, tex)| tex.id())
        };
        own(data).or_else(|| {
            let stand = self.stands.iter().find(|(big, _)| Arc::ptr_eq(big, data));
            own(&stand?.1)
        })
    }
    /// `small` aparece no lugar de `big` enquanto ela é aberta.
    pub fn stand_in(&mut self, big: &Arc<Picture>, small: &Arc<Picture>) {
        self.stands.truncate(20);
        self.stands.push((big.clone(), small.clone()));
    }
}
/// Troca os pixels de uma peça e conserva camada, vínculo e aparência.
pub(crate) fn raster_shape(base: &Shape, img: &image::RgbaImage, frame: Bounds) -> Result<Shape> {
    let mut s = base.clone();
    s.paths = vec![frame.rect()];
    s.curves.clear();
    s.text = None;
    s.angle = 0.;
    s.action = Action::Print;
    s.undyed = None;
    s.raster = Some(encode_pixels(img)?);
    Ok(s)
}
pub(crate) fn encode_pixels(img: &image::RgbaImage) -> Result<Arc<Picture>> {
    ensure!(img.width() > 0 && img.height() > 0, "Imagem vazia");
    Ok(Arc::new(Picture::from_pixels(img.clone())))
}
fn locate(rect: &Path, [u, v]: Pt) -> Pt {
    std::array::from_fn(|i| {
        rect[0][i] + (rect[1][i] - rect[0][i]) * u + (rect[3][i] - rect[0][i]) * v
    })
}
pub(crate) fn uv(frame: &Path, p: Pt) -> Result<Pt> {
    let [x, y] = frame[0];
    let [a, b] = [frame[1][0] - x, frame[1][1] - y];
    let [c, d] = [frame[3][0] - x, frame[3][1] - y];
    let det = a * d - b * c;
    ensure!(det.abs() > 1e-8, "Imagem sem área");
    let point = [
        ((p[0] - x) * d - (p[1] - y) * c) / det,
        ((p[1] - y) * a - (p[0] - x) * b) / det,
    ];
    ensure!(
        point.iter().all(|x| (-0.0001..=1.0001).contains(x)),
        "Marque pontos dentro da foto"
    );
    Ok(point)
}
#[cfg(test)]
pub fn outline(s: &Shape, threshold: f64, color: Color, alpha: bool, outer: bool) -> Result<Shape> {
    trace_image(s, threshold, color, alpha, outer, None, Filter::default())
}

/// Contorno liso do que é opaco em `img`, com `mm` milímetros por ponto.
pub(crate) fn selection_outline(img: &image::RgbaImage, mm: f64) -> Result<Shape> {
    let frame = Bounds {
        min: [0.; 2],
        max: [f64::from(img.width()) * mm, f64::from(img.height()) * mm],
    };
    let s = raster_shape(&Shape::new("", vec![frame.rect()], INK), img, frame)?;
    let filter = Filter {
        side: 4000,
        ..Filter::default()
    };
    trace_image(&s, 127.5, INK, true, false, None, filter)
}

/// Filtros aplicados antes de achar o contorno.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Filter {
    /// Passa-alta: de fora para dentro, em %. Zero desliga.
    high: f64,
    /// Alisa os degraus de imagem de baixa qualidade, em %.
    smooth: f64,
    /// Lado máximo do cálculo, em pixels. Zero usa o padrão.
    side: u32,
}
/// Média móvel repetida, próxima de um desfoque gaussiano e rápida em qualquer raio.
fn soften(values: &mut Vec<f64>, [w, h]: [usize; 2], radius: usize) {
    if radius == 0 {
        return;
    }
    let mut next = vec![0.; values.len()];
    for _ in 0..3 {
        for (count, len, step, jump) in [(h, w, 1, w), (w, h, w, 1)] {
            for line in 0..count {
                let at = |i: isize| line * jump + i.clamp(0, len as isize - 1) as usize * step;
                let r = radius as isize;
                let mut sum: f64 = (-r..=r).map(|i| values[at(i)]).sum();
                for i in 0..len as isize {
                    next[at(i)] = sum / (2 * r + 1) as f64;
                    sum += values[at(i + r + 1)] - values[at(i - r)];
                }
            }
            std::mem::swap(values, &mut next);
        }
    }
}
fn trace_image(
    s: &Shape,
    threshold: f64,
    color: Color,
    alpha: bool,
    outer: bool,
    selection: Option<(Color, u8)>,
    filter: Filter,
) -> Result<Shape> {
    let mut img = decode(s.raster.as_ref().context("Selecione uma imagem")?)?;
    let side = if filter.side == 0 { 1600 } else { filter.side };
    if img.width().max(img.height()) > side {
        let f = f64::from(side) / f64::from(img.width().max(img.height()));
        let fit = |v: u32| ((f64::from(v) * f).round() as u32).max(1);
        img = image::imageops::thumbnail(&img, fit(img.width()), fit(img.height()));
    }
    if let Some((target, tolerance)) = selection {
        let mut found = false;
        for pixel in img.pixels_mut() {
            let matched = pixel[3] > 0
                && target
                    .iter()
                    .enumerate()
                    .all(|(i, c)| pixel[i].abs_diff(*c) <= tolerance);
            found |= matched;
            pixel.0 = [0, 0, 0, if matched { 255 } else { 0 }];
        }
        ensure!(
            found,
            "Nenhum pixel encontrado. Ajuste a cor ou a tolerância."
        );
    }
    if alpha && selection.is_none() {
        for pixel in img.pixels_mut() {
            pixel.0 = [0, 0, 0, pixel.0[3]]
        }
    }
    let size = [img.width() as usize, img.height() as usize];
    let most = size[0].max(size[1]) as f64;
    let level = if selection.is_some() {
        127.5
    } else {
        255. - threshold
    };
    let mut values = import::darkness(&img);
    if filter.smooth > 0. {
        soften(
            &mut values,
            size,
            (filter.smooth / 100. * most * 0.012).round().max(1.) as usize,
        );
    }
    if filter.high > 0. {
        // Fica o que é escuro e também mais escuro que a vizinhança.
        let mut around = values.clone();
        let radius = (filter.high / 100. * most * 0.06).round().max(1.) as usize;
        soften(&mut around, size, radius);
        for (v, b) in values.iter_mut().zip(around) {
            *v = (*v - level).min((*v - b - 10.) * 4.) + level;
        }
    }
    let mut contour = import::trace_values(&values, size, level, 100., color)?;
    let aspect = size[1] as f64 / size[0] as f64;
    contour
        .transform(|[x, y]| locate(&s.paths[0], [(x - 10.) / 100., (y - 10.) / (aspect * 100.)]));
    if outer {
        use geo::winding_order::Winding;
        // Treat every ring as solid before union. Taking each polygon's
        // exterior alone would still cut islands nested inside holes.
        let solids: Vec<_> = contour
            .paths
            .drain(..)
            .filter(closed)
            .map(|path| {
                let mut ring = geo::LineString::from(path);
                ring.make_ccw_winding();
                geo::Polygon::new(ring, vec![])
            })
            .collect();
        contour.paths = geo::unary_union(&solids)
            .iter()
            .map(|p| p.exterior().0.iter().map(|c| [c.x, c.y]).collect())
            .collect();
    }
    ensure!(!contour.paths.is_empty(), "Nenhum contorno encontrado");
    contour.fill = false;
    contour.no_print = true;
    Ok(contour)
}

// Inverse perspective mapping from normalized page coordinates into the camera image.
pub fn rectify(s: &Shape, corners: &[Pt], size: Pt) -> Result<Shape> {
    ensure!(corners.len() == 4, "Marque os quatro cantos");
    let src = decode(s.raster.as_ref().context("Imagem ausente")?)?;
    let mut q = [[0.; 2]; 4];
    for i in 0..4 {
        q[i] = uv(&s.paths[0], corners[i])?;
    }
    for i in 0..4 {
        let [a, b, c] = [q[i], q[(i + 1) % 4], q[(i + 2) % 4]];
        ensure!(
            (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) > 0.00001,
            "Marque os cantos em sentido horário"
        );
    }
    let [a, b, c, d] = q;
    let [dx1, dx2] = [b[0] - c[0], d[0] - c[0]];
    let [dy1, dy2] = [b[1] - c[1], d[1] - c[1]];
    let [sx, sy] = std::array::from_fn(|i| a[i] - b[i] + c[i] - d[i]);
    let det = dx1 * dy2 - dx2 * dy1;
    let g = (sx * dy2 - sy * dx2) / det;
    let h = (sy * dx1 - sx * dy1) / det;
    let scale = (src.width().max(src.height()) as f64).min(4000.) / size[0].max(size[1]);
    let [w, height] = size.map(|x| (x * scale).round().max(2.) as u32);
    let out = image::RgbaImage::from_fn(w, height, |x, y| {
        let u = x as f64 / (w - 1) as f64;
        let v = y as f64 / (height - 1) as f64;
        let map = |i: usize| {
            ((a[i] + ((1. + g) * b[i] - a[i]) * u + ((1. + h) * d[i] - a[i]) * v)
                / (1. + g * u + h * v))
                .clamp(0., 1.)
        };
        let px = (map(0) * (src.width() - 1) as f64) as f32;
        let py = (map(1) * (src.height() - 1) as f64) as f32;
        image::imageops::interpolate_bilinear(&src, px, py).unwrap_or(image::Rgba([0; 4]))
    });
    let mut png = Cursor::new(vec![]);
    out.write_to(&mut png, image::ImageFormat::Png)?;
    let mut result = bitmap(png.get_ref(), size[0], "Foto calibrada")?;
    result.paths[0] = Bounds {
        min: [0.; 2],
        max: size,
    }
    .rect();
    Ok(result)
}
impl App {
    /// Imagem mais à frente dentro da área, ou a única selecionada.
    fn trace_source(&self) -> Option<usize> {
        if let Some(area) = self.images.area {
            return self.doc.shapes.iter().rposition(|s| {
                let b = s.bbox();
                s.raster.is_some()
                    && !s.hidden
                    && (0..2).all(|i| b.min[i] < area.max[i] && b.max[i] > area.min[i])
            });
        }
        match self.sel[..] {
            [i] => self.doc.shapes[i].raster.is_some().then_some(i),
            _ => None,
        }
    }
    /// Contornos da imagem dentro da área, sem as manchas pequenas.
    fn traced(&self, outer: bool, side: u32) -> Result<Shape> {
        let i = self
            .trace_source()
            .context("Selecione uma imagem ou uma área com imagem")?;
        let source = &self.doc.shapes[i];
        let set = &self.images;
        let mut s = trace_image(
            source,
            self.threshold,
            self.color,
            set.trace_alpha,
            outer,
            set.by_color.then_some((set.target, set.tolerance)),
            Filter {
                high: if set.high_pass { set.high.max(1.) } else { 0. },
                smooth: set.smooth,
                side,
            },
        )?;
        if let Some(area) = set.area {
            use geo::BooleanOps;
            let frame = Shape::new("Área", vec![area.rect()], INK);
            s.paths = rings(&s.polygons().intersection(&frame.polygons()));
            s.curves.clear();
        }
        if set.despeckle > 0. {
            let size = |p: &Path| {
                let sum: f64 = p
                    .windows(2)
                    .map(|e| e[0][0] * e[1][1] - e[1][0] * e[0][1])
                    .sum();
                sum.abs() / 2.
            };
            let most = s.paths.iter().map(size).fold(0., f64::max);
            let least = most * set.despeckle / 100.;
            if s.curves.len() == s.paths.len() {
                let keep: Vec<bool> = s.paths.iter().map(|p| size(p) >= least).collect();
                let mut it = keep.iter();
                s.curves.retain(|_| *it.next().unwrap());
            } else {
                s.curves.clear();
            }
            s.paths.retain(|p| size(p) >= least);
        }
        ensure!(
            !s.paths.is_empty(),
            "Nada foi encontrado. Ajuste a sensibilidade"
        );
        s.fill = false;
        Ok(s)
    }
    pub(crate) fn trace_panel(&mut self, ui: &mut Ui) {
        use crate::icons::Icon;
        use crate::shell::edit_sections::{amount, choice, icon_tile, title};
        let label = if self.images.pick_area {
            "Arraste sobre a imagem…"
        } else {
            "Escolher uma área da imagem"
        };
        ui.horizontal(|ui| {
            let clear = self.images.area.is_some();
            let wide = egui::vec2(ui.available_width() - if clear { 40. } else { 0. }, 32.);
            let button = crate::ui::option(ui, label, self.images.pick_area);
            if ui.add_sized(wide, button).clicked() {
                self.images.pick_area = !self.images.pick_area;
                self.images.area = None;
                self.select_tool(Tool::Select);
            }
            let size = egui::vec2(34., 32.);
            if clear && icon_tile(ui, Icon::Close, "Usar a imagem inteira", true, false, size) {
                self.images.area = None;
            }
        });
        let source = self.trace_source();
        let mut trace = None;
        ui.add_enabled_ui(source.is_some(), |ui| {
            let mut level = self.threshold / 2.55;
            if amount(ui, "Sensibilidade", &mut level, 0. ..=100., "%", 1) {
                self.threshold = (level * 2.55).clamp(1., 254.);
            }
            amount(
                ui,
                "Ignorar pontos pequenos",
                &mut self.images.despeckle,
                0. ..=100.,
                "%",
                1,
            );
            ui.check(&mut self.images.high_pass, "Destacar bordas")
                .on_hover_text("O contorno começa na borda de fora e avança para dentro.");
            if self.images.high_pass {
                amount(ui, "Intensidade", &mut self.images.high, 1. ..=100., "%", 1);
            }
            title(ui, "Ver como");
            choice(
                ui,
                &mut self.images.outline_preview,
                &[(false, "Área cheia"), (true, "Só o contorno")],
            );
            ui.add_space(4.);
            for (kind, name, hint) in [
                (
                    0,
                    "Contornar tudo",
                    "Todos os contornos, com os furos de dentro",
                ),
                (
                    1,
                    "Contornar só por fora",
                    "Só o contorno de fora de cada parte",
                ),
                (
                    2,
                    "Recortar a parte escolhida",
                    "Separa os pontos escolhidos em uma imagem que se move",
                ),
            ] {
                let wide = egui::vec2(ui.available_width(), 32.);
                let button = if kind == 0 && ui.is_enabled() {
                    let c = crate::theme::t(ui);
                    let text = egui::RichText::new(name)
                        .font(theme::titulo(13.))
                        .color(c.sobre_primaria);
                    egui::Button::new(text).fill(c.primaria)
                } else {
                    egui::Button::new(name)
                };
                if ui.add_sized(wide, button).on_hover_text(hint).clicked() {
                    trace = Some(kind);
                }
            }
            ui.collapsing("Mais opções", |ui| {
                amount(
                    ui,
                    "Suavizar o contorno",
                    &mut self.images.smooth,
                    0. ..=100.,
                    "%",
                    1,
                );
                ui.check(&mut self.images.by_color, "Escolher pela cor");
                if self.images.by_color {
                    ui.horizontal(|ui| {
                        ui.label("Cor da imagem");
                        crate::shell::color_picker::button(ui, &mut self.images.target);
                    });
                    if let Some(data) = source.and_then(|i| self.doc.shapes[i].raster.clone())
                        && let Err(error) = self.images.eyedropper(ui, &data)
                    {
                        self.message = error.to_string();
                    }
                    amount(
                        ui,
                        "Tolerância",
                        &mut self.images.tolerance,
                        0. ..=255.,
                        "",
                        0,
                    );
                    note(ui, "Zero aceita só a cor exata.");
                } else {
                    ui.check(&mut self.images.trace_alpha, "Usar transparência");
                }
            });
        });
        if let Some(i) = source {
            let set = &self.images;
            let key = format!(
                "{i} {:p} {} {} {:?} {} {} {} {:?} {} {}",
                Arc::as_ptr(self.doc.shapes[i].raster.as_ref().unwrap()),
                self.threshold,
                set.despeckle,
                set.area,
                set.trace_alpha,
                set.by_color,
                set.high_pass,
                set.target,
                set.tolerance,
                set.high + set.smooth * 1000.,
            );
            self.show_trace(key, |a| Ok(vec![a.traced(false, 700)?]));
        } else {
            self.drop_ghost();
        }
        let Some(kind) = trace else { return };
        self.drop_ghost();
        self.run(|a| {
            if kind < 2 {
                let s = a.traced(kind == 1, 0)?;
                a.add(vec![s], false);
            } else {
                let i = a.trace_source().context("Selecione uma imagem")?;
                let (rest, part) = a.images.detach(&a.doc.shapes[i], a.threshold)?;
                a.checkpoint();
                let index = if let Some(background) = rest {
                    a.doc.shapes[i] = background;
                    a.doc.shapes.insert(i + 1, part);
                    i + 1
                } else {
                    a.doc.shapes[i] = part;
                    i
                };
                a.sel = vec![index];
                a.images.calibration = None;
                a.tool = Tool::Select;
            }
            a.images.area = None;
            Ok(())
        });
    }
    pub(crate) fn trace_outline(&self) -> bool {
        self.images.outline_preview
    }
    pub fn image_panel(&mut self, ui: &mut Ui) {
        if self.desktop.section == Some(sections::FOTO) {
            return self.photo_panel(ui);
        }
        if self.desktop.section == Some(sections::INFO) {
            return self.photo_info(ui);
        }
        self.trace_panel(ui);
        if let Some(i) = self.chosen_image() {
            ui.collapsing("Recorte retangular", |ui| self.crop_panel(ui, i));
            ui.separator();
            if crate::shell::edit_sections::bar(ui, "Remover fundo…", true).clicked() {
                self.open_background_remover();
            }
        } else {
            self.pick_image(ui, "Selecione uma imagem para tirar os contornos dela.");
        }
    }
    fn chosen_image(&self) -> Option<usize> {
        self.sel
            .first()
            .copied()
            .filter(|&i| self.sel.len() == 1 && self.doc.shapes[i].raster.is_some())
    }
    fn pick_image(&mut self, ui: &mut Ui, hint: &str) {
        heading(ui, "Importar imagem");
        if crate::shell::edit_sections::bar(ui, "Escolher imagem…", true).clicked() {
            self.run(App::browse)
        }
        note(ui, hint);
    }
    /// Digitaliza, calibra a câmera e endireita a foto de uma folha.
    fn photo_panel(&mut self, ui: &mut Ui) {
        note(
            ui,
            "Fotografe a folha inteira, com as quatro bordas visíveis. Se a detecção falhar, marque os cantos à mão.",
        );
        self.camera_panel(ui);
        let Some(i) = self.chosen_image() else {
            return self.pick_image(ui, "Selecione a foto para endireitar a folha.");
        };
        heading(ui, "Endireitar a foto");
        if self.images.calibration.is_some() {
            note(
                ui,
                "Clique nos quatro cantos da folha em sentido horário, a partir do superior esquerdo.",
            );
            if crate::shell::edit_sections::act(ui, "Cancelar marcação").clicked() {
                self.images.calibration = None;
            }
            return;
        }
        if crate::shell::edit_sections::act(ui, "Detectar a folha e endireitar")
            .on_hover_text("Usa a maior borda retangular da foto e ajusta ao tamanho da página.")
            .clicked()
        {
            self.run(|a| {
                let next = vision::correct(
                    &a.doc.shapes[i],
                    a.doc.size,
                    a.settings.profiles.get(&a.settings.active_camera),
                )?;
                a.replace(vec![next]);
                a.fit();
                Ok(())
            })
        }
        if crate::shell::edit_sections::act(ui, "Marcar os quatro cantos").clicked() {
            self.images.calibration = Some((i, vec![]));
            self.tool = Tool::Select;
        }
    }
    pub fn calibration_click(&mut self, point: Pt) {
        let Some((i, points)) = &mut self.images.calibration else {
            return;
        };
        if self.sel != [*i] || *i >= self.doc.shapes.len() {
            self.images.calibration = None;
            return;
        }
        points.push(point);
        if points.len() == 4 {
            let (i, points) = self.images.calibration.take().unwrap();
            self.run(|a| {
                let calibrated = rectify(&a.doc.shapes[i], &points, a.doc.size)?;
                a.replace(vec![calibrated]);
                a.fit();
                Ok(())
            })
        }
    }
}

#[test]
fn trace_outer_ignores_nested_islands_but_keeps_separate_pieces() -> Result<()> {
    let pixels = image::RgbaImage::from_fn(48, 32, |x, y| {
        let square = |lo, hi| (lo..hi).contains(&x) && (lo..hi).contains(&y);
        let ring = square(2, 30) && !square(6, 26);
        let island = square(11, 21);
        let separate = (36..44).contains(&x) && (10..22).contains(&y);
        image::Rgba(if ring || island || separate {
            [200, 10, 20, 255]
        } else {
            [200, 10, 20, 0]
        })
    });
    let mut png = Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png)?;
    let mut source = bitmap(png.get_ref(), 96., "Ilha")?;
    source.rotate([0., 0.], 30.);
    for selection in [None, Some(([200, 10, 20], 0))] {
        let trace = |outer| {
            trace_image(
                &source,
                128.,
                TEAL,
                true,
                outer,
                selection,
                Filter::default(),
            )
        };
        assert_eq!(trace(false)?.paths.len(), 4);
        let outside = trace(true)?;
        assert_eq!(outside.paths.len(), 2);
        assert!(outside.paths.iter().all(closed));
        assert!(!outside.fill && outside.no_print);
        let geometry = outside.polygons();
        use geo::Contains;
        for (x, inside) in [(8., true), (16., true), (33., false), (40., true)] {
            let [px, py] = locate(&source.paths[0], [x / 48., 0.5]);
            assert_eq!(geometry.contains(&geo::Point::new(px, py)), inside);
        }
    }
    Ok(())
}

#[test]
fn trace_rgb_tolerance() -> Result<()> {
    let photo = image::RgbaImage::from_fn(100, 40, |x, y| {
        image::Rgba(if !(5..35).contains(&y) {
            [0, 0, 0, 0]
        } else {
            match x {
                10..=24 => [220, 10, 20, 255],
                35..=49 => [230, 10, 20, 255],
                60..=74 => [220, 10, 20, 0],
                _ => [10, 220, 20, 255],
            }
        })
    });
    let mut data = Cursor::new(Vec::new());
    photo.write_to(&mut data, image::ImageFormat::Png)?;
    let source = bitmap(data.get_ref(), 100., "Teste RGB")?;
    let trace = |target, tolerance| {
        trace_image(
            &source,
            128.,
            TEAL,
            false,
            false,
            Some((target, tolerance)),
            Filter::default(),
        )
    };
    let red = [220, 10, 20];
    assert_eq!(trace(red, 0)?.paths.len(), 1);
    assert_eq!(trace(red, 9)?.paths.len(), 1);
    let both = trace(red, 10)?;
    assert_eq!(both.paths.len(), 2);
    assert_eq!(both.color, TEAL);
    assert!(trace([0, 0, 255], 0).is_err());
    Ok(())
}

impl Images {
    fn matches_color(&self, rgba: [u8; 4]) -> bool {
        rgba[3] != 0
            && self
                .target
                .iter()
                .enumerate()
                .all(|(i, c)| rgba[i].abs_diff(*c) <= self.tolerance)
    }

    fn detach(&self, source: &Shape, threshold: f64) -> Result<(Option<Shape>, Shape)> {
        let mut background = decode(source.raster.as_ref().context("Imagem ausente")?)?;
        let (w, h) = background.dimensions();
        // Work at original resolution, preserving the exact alpha of each pixel.
        let mut mask: Vec<u8> = background
            .pixels()
            .map(|pixel| {
                let [r, g, b, a] = pixel.0;
                let darkness = if self.trace_alpha {
                    255.
                } else {
                    255. - (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64)
                };
                u8::from(if self.by_color {
                    self.matches_color(pixel.0)
                } else {
                    a > 0 && darkness * a as f64 / 255. >= 255. - threshold
                })
            })
            .collect();
        if self.outer {
            // Flood from the frame so enclosed unselected pixels stay with the piece.
            let width = w as usize;
            let mut queue = std::collections::VecDeque::new();
            let visit =
                |i: usize, mask: &mut [u8], queue: &mut std::collections::VecDeque<usize>| {
                    if mask[i] == 0 {
                        mask[i] = 2;
                        queue.push_back(i);
                    }
                };
            let len = mask.len();
            for x in 0..width {
                visit(x, &mut mask, &mut queue);
                visit(len - width + x, &mut mask, &mut queue);
            }
            for y in (0..len).step_by(width) {
                visit(y, &mut mask, &mut queue);
                visit(y + width - 1, &mut mask, &mut queue);
            }
            while let Some(i) = queue.pop_front() {
                if i % width > 0 {
                    visit(i - 1, &mut mask, &mut queue);
                }
                if i % width + 1 < width {
                    visit(i + 1, &mut mask, &mut queue);
                }
                if i >= width {
                    visit(i - width, &mut mask, &mut queue);
                }
                if i + width < len {
                    visit(i + width, &mut mask, &mut queue);
                }
            }
            for m in &mut mask {
                *m = u8::from(*m != 2);
            }
        }
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        let mut remaining = false;
        for ((x, y, p), m) in background.enumerate_pixels().zip(&mask) {
            if p[3] == 0 {
                continue;
            }
            if *m == 0 {
                remaining = true;
                continue;
            }
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
        }
        ensure!(
            right > left,
            "Nenhuma área encontrada. Ajuste a sensibilidade."
        );
        let mut piece = image::RgbaImage::new(right - left, bottom - top);
        for (x, y, p) in piece.enumerate_pixels_mut() {
            let (u, v) = (x + left, y + top);
            if mask[v as usize * w as usize + u as usize] != 0 {
                std::mem::swap(p, background.get_pixel_mut(u, v));
            }
        }
        let encode = |img: image::RgbaImage| -> Result<Shape> {
            let mut shape = source.clone();
            shape.raster = Some(encode_pixels(&img)?);
            shape.undyed = None;
            Ok(shape)
        };
        let mut detached = encode(piece)?;
        detached.group = 0;
        detached.subgroups.clear();
        detached.name = format!("Destaque • {}", source.name);
        detached.curves.clear();
        detached.paths = vec![
            Bounds {
                min: [left as f64, top as f64],
                max: [right as f64, bottom as f64],
            }
            .rect()
            .into_iter()
            .map(|[x, y]| locate(&source.paths[0], [x / w as f64, y / h as f64]))
            .collect(),
        ];
        Ok((
            if remaining {
                Some(encode(background)?)
            } else {
                None
            },
            detached,
        ))
    }
}

#[test]
fn detach_preserves_alpha_and_position() -> Result<()> {
    let img = image::RgbaImage::from_fn(10, 10, |x, y| {
        image::Rgba(
            if (2..8).contains(&x) && (2..8).contains(&y) && (x, y) != (4, 4) {
                [240, 5, 20, 115]
            } else {
                [255, 255, 255, 210]
            },
        )
    });
    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)?;
    let mut original = bitmap(png.get_ref(), 100., "Teste")?;
    original.rotate([0., 0.], 35.);
    let mut settings = Images {
        by_color: true,
        target: [240, 5, 20],
        ..Default::default()
    };
    let (rest, part) = settings.detach(&original, 128.)?;
    let crop = decode(part.raster.as_ref().unwrap())?;
    assert_eq!(crop.dimensions(), (6, 6));
    assert_eq!(crop[(0, 0)][3], 115);
    assert_eq!(crop[(2, 2)][3], 0);
    assert_eq!(part.paths[0][0], locate(&original.paths[0], [0.2, 0.2]));
    let bg = decode(rest.unwrap().raster.as_ref().unwrap())?;
    assert_eq!(bg[(2, 2)][3], 0);
    assert_eq!(bg[(4, 4)][3], 210);
    settings.outer = true;
    let (_, filled) = settings.detach(&original, 128.)?;
    assert_eq!(decode(filled.raster.as_ref().unwrap())?[(2, 2)][3], 210);
    Ok(())
}

#[derive(Clone, PartialEq)]
struct Stipple {
    spacing: f64,
    density: f64,
    invert: bool,
    refinement: u32,
    area: [f64; 4],
}

impl Default for Stipple {
    fn default() -> Self {
        Self {
            spacing: 2.,
            density: 100.,
            invert: false,
            refinement: 1,
            area: [0., 0., 100., 100.],
        }
    }
}

impl Stipple {
    // Normalized image coordinates, shared by the preview and vector output.
    fn points(&self, s: &Shape) -> Result<Vec<Pt>> {
        let frame = &s.paths[0];
        let length = |i: usize| (frame[i][0] - frame[0][0]).hypot(frame[i][1] - frame[0][1]);
        let [left, top, right, bottom] = self.area.map(|v| v / 100.);
        let width = length(1) * (right - left);
        let height = length(3) * (bottom - top);
        ensure!(width > 0. && height > 0., "Verifique os limites da área.");
        let cols = (width / self.spacing).round().max(1.);
        let rows = (height / self.spacing).round().max(1.);
        ensure!(cols * rows <= 250000., "Aumente o espaçamento da grade.");
        let img = decode(s.raster.as_ref().context("Imagem ausente")?)?;
        let mut dots = Vec::new();
        // Repeatable jitter on a subdivided grid, so preview and output agree.
        let mut state = 42u32;
        let mut random = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            state as f64 / 4294967296.
        };
        for j in 0..rows as u32 {
            for i in 0..cols as u32 {
                let mut offset =
                    || ((random() * self.refinement as f64).floor() + 0.5) / self.refinement as f64;
                let u = left + (i as f64 + offset()) * (right - left) / cols;
                let v = top + (j as f64 + offset()) * (bottom - top) / rows;
                let [r, g, b, a] = img[(
                    (u * img.width() as f64) as u32,
                    (v * img.height() as f64) as u32,
                )]
                    .0;
                let light = (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64) / 255.;
                let weight = if self.invert { light } else { 1. - light };
                if random() < weight * self.density / 100. * a as f64 / 255. {
                    ensure!(
                        dots.len() < 15000,
                        "Mais de 15 mil pontos. Reduza a densidade ou aumente a grade."
                    );
                    dots.push([u, v]);
                }
            }
        }
        ensure!(
            !dots.is_empty(),
            "Nenhum ponto. Ajuste a densidade ou inverta os tons."
        );
        Ok(dots)
    }

    fn shape(&self, s: &Shape, color: Color) -> Result<Shape> {
        let radius = (self.spacing * 0.18 / self.refinement as f64).min(0.35);
        let paths = self
            .points(s)?
            .into_iter()
            .map(|p| {
                let [x, y] = locate(&s.paths[0], p);
                (0..=12)
                    .map(|k| {
                        let (sin, cos) = (std::f64::consts::TAU * (k % 12) as f64 / 12.).sin_cos();
                        [x + radius * cos, y + radius * sin]
                    })
                    .collect()
            })
            .collect();
        let mut result = Shape::new("Pontilhado", paths, color);
        result.action = Action::Print;
        result.appearance.width = 0.;
        Ok(result)
    }
}

impl App {
    pub(crate) fn stipple_panel(&mut self, ui: &mut Ui, i: usize) {
        use crate::shell::edit_sections::amount;
        let settings = &mut self.images.stipple;
        let old = settings.clone();
        ui.check(&mut settings.invert, "Inverter");
        amount(ui, "Densidade", &mut settings.density, 1. ..=200., "%", 0);
        amount(
            ui,
            "Distância entre pontos",
            &mut settings.spacing,
            0.3..=15.,
            "mm",
            2,
        );
        amount(ui, "Refinamento", &mut settings.refinement, 1. ..=4., "", 0);
        ui.collapsing("Área da imagem", |ui| {
            for (v, label) in settings
                .area
                .iter_mut()
                .zip(["Esquerda", "Topo", "Direita", "Base"])
            {
                amount(ui, label, v, 0. ..=100., "%", 0);
            }
            if crate::shell::edit_sections::act(ui, "Imagem inteira").clicked() {
                settings.area = Stipple::default().area;
            }
        });
        let source = &self.doc.shapes[i];
        let cache = &mut self.images.dot_preview;
        if old != *settings || cache.as_ref().is_some_and(|(s, _)| s != source) {
            *cache = None;
        }
        if crate::shell::edit_sections::act(ui, "Pré-visualizar pontos").clicked() {
            match settings.points(source) {
                Ok(points) => *cache = Some((source.clone(), points)),
                Err(err) => self.message = err.to_string(),
            }
        }
        if let Some((_, points)) = cache {
            let frame = &source.paths[0];
            let length = |i: usize| (frame[i][0] - frame[0][0]).hypot(frame[i][1] - frame[0][1]);
            let size = egui::vec2(length(1) as f32, length(3) as f32);
            let scale = (ui.available_width() / size.x).min(180. / size.y);
            let (rect, _) = ui.allocate_exact_size(size * scale, egui::Sense::hover());
            // Pontos pretos no papel, como saem no desenho.
            ui.painter().rect_filled(rect, 0., egui::Color32::WHITE);
            for [u, v] in points.iter() {
                ui.painter().circle_filled(
                    rect.lerp_inside(egui::vec2(*u as f32, *v as f32)),
                    0.8,
                    egui::Color32::BLACK,
                );
            }
            ui.label(format!("{} pontos", points.len()));
        }
        note(
            ui,
            "Cria círculos vetoriais para impressão. Mantém a imagem original.",
        );
        if primary(ui, "Criar pontilhado") {
            self.run(|a| {
                let dots = a.images.stipple.shape(&a.doc.shapes[i], a.color)?;
                a.add(vec![dots], false);
                a.images.dot_preview = None;
                Ok(())
            })
        }
    }
}

#[test]
fn bitmap_stipple_tones_and_region() -> Result<()> {
    let img = image::RgbaImage::from_fn(30, 10, |x, _| {
        image::Rgba(if x < 10 {
            [0, 0, 0, 255]
        } else if x < 20 {
            [255; 4]
        } else {
            [0; 4]
        })
    });
    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)?;
    let mut source = bitmap(png.get_ref(), 30., "Tons")?;
    source.rotate([0., 0.], 90.);
    let mut options = Stipple {
        refinement: 3,
        ..Default::default()
    };
    let dots = options.points(&source)?;
    assert_eq!(dots.len(), 25);
    assert_eq!(dots, options.points(&source)?);
    assert!(dots.iter().all(|p| p[0] < 1. / 3.));
    let item = options.shape(&source, INK)?;
    assert_eq!(item.action, Action::Print);
    assert!(item.fill);
    assert_eq!(item.paths.len(), 25);
    options.invert = true;
    let inverse = options.points(&source)?;
    assert_eq!(inverse.len(), 25);
    assert!(inverse.iter().all(|p| (1. / 3. ..2. / 3.).contains(&p[0])));
    options.area[2] = 30.;
    assert!(options.points(&source).is_err());
    Ok(())
}

impl App {
    fn crop_panel(&mut self, ui: &mut Ui, index: usize) {
        note(
            ui,
            "Remova margens em relação à imagem original, antes da rotação. Desfazer restaura a imagem.",
        );
        egui::Grid::new("crop_margins")
            .num_columns(2)
            .show(ui, |ui| {
                for (v, label) in self
                    .images
                    .crop_margins
                    .iter_mut()
                    .zip(["Esquerda", "Topo", "Direita", "Base"])
                {
                    ui.label(label);
                    ui.add(
                        egui::DragValue::new(v)
                            .range(0.0..=100.)
                            .speed(0.1)
                            .suffix(" %"),
                    );
                    ui.end_row();
                }
            });
        let [l, t, r, b] = self.images.crop_margins.map(|n| (n / 100.) as f32);
        let valid = l + r < 1. && t + b < 1.;
        if !valid {
            note(ui, "A soma das margens opostas deve ser menor que 100%.");
        } else if let Some(tex) = self.doc.shapes[index]
            .raster
            .as_ref()
            .and_then(|data| self.images.texture(data))
        {
            let size = ui.ctx().tex_manager().read().meta(tex).map(|m| m.size);
            if let Some([w, h]) = size {
                let size = egui::vec2(w as f32 * (1. - l - r), h as f32 * (1. - t - b));
                let scale = (ui.available_width() / size.x).min(150. / size.y);
                ui.add(
                    egui::Image::new((tex, size * scale)).uv(egui::Rect::from_min_max(
                        egui::pos2(l, t),
                        egui::pos2(1. - r, 1. - b),
                    )),
                );
            }
        }
        ui.horizontal(|ui| {
            if crate::shell::edit_sections::act_on(
                ui,
                valid && self.images.crop_margins != [0.; 4],
                "Recortar",
            )
            .clicked()
            {
                self.run(|a| a.crop_selected(index));
            }
            if crate::shell::edit_sections::act(ui, "Zerar margens").clicked() {
                self.images.crop_margins = [0.; 4];
            }
        });
    }

    fn crop_selected(&mut self, index: usize) -> Result<()> {
        ensure!(self.sel == [index], "Selecione uma imagem");
        let source = &self.doc.shapes[index];
        ensure!(!source.locked, "Imagem bloqueada");
        let img = decode(source.raster.as_ref().context("Imagem ausente")?)?;
        let (w, h) = img.dimensions();
        let [left, top, right, bottom] = std::array::from_fn(|i| {
            let side = if i % 2 == 0 { w } else { h };
            (side as f64 * self.images.crop_margins[i] / 100.).round() as u32
        });
        ensure!(
            left + right < w && top + bottom < h,
            "O recorte precisa manter pelo menos um pixel em cada eixo."
        );
        ensure!(
            left + right + top + bottom > 0,
            "Aumente uma margem para remover pelo menos um pixel."
        );
        let cropped =
            image::imageops::crop_imm(&img, left, top, w - left - right, h - top - bottom)
                .to_image();
        let mut shape = source.clone();
        shape.raster = Some(encode_pixels(&cropped)?);
        shape.undyed = None;
        shape.curves.clear();
        shape.paths = vec![
            Bounds {
                min: [left as f64 / w as f64, top as f64 / h as f64],
                max: [
                    (w - right) as f64 / w as f64,
                    (h - bottom) as f64 / h as f64,
                ],
            }
            .rect()
            .into_iter()
            .map(|p| locate(&source.paths[0], p))
            .collect(),
        ];
        self.replace(vec![shape]);
        self.images.crop_margins = [0.; 4];
        self.images.calibration = None;
        self.images.dot_preview = None;
        Ok(())
    }
}

#[test]
fn rotated_crop_and_undo() -> Result<()> {
    let img = image::RgbaImage::from_fn(20, 10, |x, y| image::Rgba([x as u8, y as u8, 20, 155]));
    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)?;
    let mut source = bitmap(png.get_ref(), 100., "Teste")?;
    source.rotate([12., 15.], 42.);
    let mut app = App::default();
    app.doc.shapes = vec![source.clone()];
    app.sel = vec![0];
    app.images.crop_margins = [55., 0., 45., 0.];
    assert!(app.crop_selected(0).is_err());
    app.images.crop_margins = [25., 20., 10., 30.];
    app.crop_selected(0)?;
    let result = &app.doc.shapes[0];
    let data = decode(result.raster.as_ref().unwrap())?;
    assert_eq!(data.dimensions(), (13, 5));
    assert_eq!(data[(0, 0)], img[(5, 2)]);
    assert_eq!(result.paths[0][0], locate(&source.paths[0], [0.25, 0.2]));
    assert_eq!(result.paths[0][2], locate(&source.paths[0], [0.9, 0.7]));
    app.history(true);
    assert_eq!(app.doc.shapes[0], source);
    Ok(())
}

impl Images {
    fn eyedropper(&mut self, ui: &mut Ui, data: &Arc<Picture>) -> Result<()> {
        let Some((_, texture)) = self.textures.iter().find(|(key, _)| Arc::ptr_eq(key, data))
        else {
            return Ok(());
        };
        let size = texture.size_vec2();
        let scale = (ui.available_width() / size.x).min(170. / size.y);
        ui.label("Conta-gotas • clique na imagem para escolher a cor");
        let response = ui
            .add(egui::Image::new((texture.id(), size * scale)).sense(egui::Sense::click()))
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.target = sample_color(&decode(data)?, response.rect, pos)?;
        }
        Ok(())
    }
}

fn sample_color(image: &image::RgbaImage, rect: egui::Rect, pos: egui::Pos2) -> Result<Color> {
    ensure!(
        rect.is_positive() && rect.contains(pos) && image.width() > 0 && image.height() > 0,
        "Clique dentro da imagem"
    );
    let relative = (pos - rect.min) / rect.size();
    let x = ((relative.x * image.width() as f32) as u32).min(image.width() - 1);
    let y = ((relative.y * image.height() as f32) as u32).min(image.height() - 1);
    let [r, g, b, a] = image[(x, y)].0;
    ensure!(a > 0, "Pixel transparente. Escolha uma área visível.");
    Ok([r, g, b])
}

#[test]
fn eyedropper_maps_display_to_source_pixels() -> Result<()> {
    let mut img =
        image::RgbaImage::from_fn(40, 20, |x, y| image::Rgba([x as u8, y as u8, 25, 127]));
    img[(0, 0)][3] = 0;
    let rect = egui::Rect::from_min_size(egui::pos2(55., 120.), egui::vec2(200., 100.));
    assert_eq!(
        sample_color(&img, rect, egui::pos2(106., 196.))?,
        [10, 15, 25]
    );
    assert_eq!(sample_color(&img, rect, rect.max)?, [39, 19, 25]);
    assert!(sample_color(&img, rect, rect.min).is_err());
    assert!(sample_color(&img, rect, egui::pos2(54., 150.)).is_err());
    Ok(())
}

#[test]
fn tracing_respects_the_area_and_ignores_specks() -> Result<()> {
    let square = |x: u32, y: u32, a: u32, b: u32| (a..b).contains(&x) && (a..b).contains(&y);
    let img = image::RgbaImage::from_fn(100, 100, |x, y| {
        let dark = square(x, y, 10, 40) && !square(x, y, 20, 30)
            || square(x, y, 60, 90)
            || square(x, y, 48, 51);
        image::Rgba(if dark { [0, 0, 0, 255] } else { [255; 4] })
    });
    let mut png = Cursor::new(vec![]);
    img.write_to(&mut png, image::ImageFormat::Png)?;
    let mut app = App::default();
    app.doc.shapes.push(bitmap(png.get_ref(), 100., "Teste")?);
    assert!(app.traced(false, 0).is_err());
    app.sel = vec![0];
    assert_eq!(app.traced(false, 0)?.paths.len(), 4);
    assert_eq!(app.traced(true, 0)?.paths.len(), 3);
    app.images.despeckle = 5.;
    assert_eq!(app.traced(false, 0)?.paths.len(), 3);
    // A área vale mesmo sem seleção e corta o resto da imagem.
    app.sel.clear();
    app.images.area = Some(Bounds::between([10.; 2], [55.; 2]));
    let s = app.traced(true, 0)?;
    assert_eq!(s.paths.len(), 1);
    assert!((s.bbox().size()[0] - 30.).abs() < 1.5, "{:?}", s.bbox());
    app.images.area = Some(Bounds::between([200.; 2], [220.; 2]));
    assert!(app.traced(true, 0).is_err());
    Ok(())
}

#[test]
fn high_pass_keeps_the_rim_and_smoothing_rounds_steps() -> Result<()> {
    let disk = |x: u32, y: u32, r: f64| (f64::from(x) - 100.).hypot(f64::from(y) - 100.) < r;
    let img = image::RgbaImage::from_fn(200, 200, |x, y| {
        image::Rgba(if disk(x, y, 70.) {
            [10, 10, 10, 255]
        } else {
            [255; 4]
        })
    });
    let mut png = Cursor::new(vec![]);
    img.write_to(&mut png, image::ImageFormat::Png)?;
    let s = bitmap(png.get_ref(), 200., "Disco")?;
    let run = |filter| trace_image(&s, 128., INK, false, false, None, filter);
    let plain = run(Filter::default())?;
    assert_eq!(plain.paths.len(), 1);
    let ring = |high| -> Result<f64> {
        let t = run(Filter {
            high,
            ..Default::default()
        })?;
        assert_eq!(t.paths.len(), 2, "{high}");
        assert!(distance(t.bbox().size(), plain.bbox().size()) < 2.);
        let inner = t.paths.iter().map(|p| {
            let xs = p.iter().map(|q| q[0]);
            xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min)
        });
        Ok(inner.fold(f64::MAX, f64::min))
    };
    // Mais passa-alta leva o contorno interno para dentro.
    assert!(ring(60.)? < ring(15.)? - 4.);
    let small = run(Filter {
        side: 100,
        ..Default::default()
    })?;
    assert!(distance(small.bbox().center(), plain.bbox().center()) < 1.5);
    let soft = run(Filter {
        smooth: 60.,
        ..Default::default()
    })?;
    assert!(distance(soft.bbox().size(), plain.bbox().size()) < 4.);
    Ok(())
}
