// SPDX-License-Identifier: GPL-3.0-or-later
//! Troca de formato, sem janela: cada arquivo vira uma ou mais páginas, e cada página, um arquivo.
use super::*;
use anyhow::bail;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use resvg::{tiny_skia, usvg};
use std::path::Path as FilePath;

/// Formato de saída: extensão, nome e se guarda contornos.
pub const TO: [(&str, &str, bool); 14] = [
    ("png", "PNG, com transparência", false),
    ("jpg", "JPEG", false),
    ("webp", "WebP", false),
    ("bmp", "Bitmap", false),
    ("tiff", "TIFF", false),
    ("gif", "GIF, uma imagem parada", false),
    ("pdf", "PDF", true),
    ("svg", "SVG", true),
    ("eps", "EPS", true),
    ("dxf", "DXF, só contornos", true),
    ("plt", "HPGL, só contornos", true),
    ("studio3", "STUDIO3, experimental", true),
    ("cisnel", "Projeto Cisnel", true),
    ("ico", "Ícone de Windows", false),
];
const PHOTOS: [&str; 8] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"];
const MOST_PIXELS: f64 = 100_000_000.;

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub ext: &'static str,
    pub dpi: u32,
    /// Só para JPEG.
    pub quality: u8,
    /// Papel branco no lugar da transparência.
    pub white: bool,
    /// Páginas, como `1-3, 5`. Vazio são todas.
    pub pages: String,
    /// Todas as páginas em um PDF só.
    pub join: bool,
}
impl Default for Plan {
    fn default() -> Self {
        Self {
            ext: "png",
            dpi: 300,
            quality: 92,
            white: false,
            pages: String::new(),
            join: false,
        }
    }
}
/// Uma página a gravar: pontos com a resolução deles, ou desenho.
pub enum Page {
    Photo(RgbaImage, f64),
    Art(Box<Doc>),
}
pub fn free_name(dir: &FilePath, name: &str, ext: &str) -> PathBuf {
    let name = name.trim().trim_end_matches('.');
    let name = if name.is_empty() { "arquivo" } else { name };
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{name}.{ext}")),
            n => dir.join(format!("{name} ({n}).{ext}")),
        })
        .find(|p| !p.exists())
        .unwrap_or_default()
}
/// Lê `1-3, 5` e devolve posições a partir de zero.
pub fn page_list(text: &str, count: usize) -> Result<Vec<usize>> {
    if text.trim().is_empty() {
        return Ok((0..count).collect());
    }
    let mut out = vec![];
    for part in text
        .split([',', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let bad = || format!("Não entendi “{part}”. Escreva as páginas como 1-3, 5");
        let number = |s: &str| s.trim().parse::<usize>().ok().filter(|n| *n > 0);
        let (a, b) = match part.split_once(['-', '–']) {
            Some((a, b)) => (
                number(a),
                if b.trim().is_empty() {
                    Some(count)
                } else {
                    number(b)
                },
            ),
            None => (number(part), number(part)),
        };
        let (a, b) = (a.with_context(bad)?, b.with_context(bad)?);
        ensure!(a <= b.max(a), bad());
        out.extend((a - 1..b.min(count)).filter(|_| a <= b));
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(*p));
    ensure!(
        !out.is_empty(),
        "Nenhuma dessas páginas existe. O arquivo tem {count}"
    );
    Ok(out)
}
fn extension(file: &FilePath) -> String {
    file.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
fn vector_target(ext: &str) -> bool {
    TO.iter().any(|t| t.0 == ext && t.2)
}
/// A primeira página, em tamanho de miniatura.
pub(crate) fn first_page<T>(file: &FilePath, f: impl FnOnce(Page) -> Result<T>) -> Result<T> {
    let plan = Plan {
        ext: "png",
        dpi: 96,
        pages: "1".into(),
        ..Plan::default()
    };
    let mut f = Some(f);
    let mut out = None;
    each_page(file, &plan, &usvg::Options::default(), &mut |_, page| {
        if let Some(f) = f.take() {
            out = Some(f(page)?);
        }
        Ok(())
    })?;
    out.context("Arquivo sem páginas")
}
/// Foto com a rotação da câmera já aplicada.
fn photo(file: &FilePath) -> Result<RgbaImage> {
    let mut decoder = ImageReader::open(file)?
        .with_guessed_format()?
        .into_decoder()?;
    let turn = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(turn);
    Ok(img.into_rgba8())
}
/// Passa por todas as páginas do arquivo. `f` recebe a posição, o total e o número da página
/// no arquivo, que é zero quando só há uma.
fn each_page(
    file: &FilePath,
    plan: &Plan,
    fonts: &usvg::Options,
    f: &mut dyn FnMut([usize; 3], Page) -> Result<()>,
) -> Result<()> {
    let ext = extension(file);
    ensure!(import::supported(&ext), "O formato {ext} não é lido");
    ensure!(fs::metadata(file)?.len() < 256_000_000, "Limite de 256 MB");
    if PHOTOS.contains(&ext.as_str()) {
        return f([0, 1, 0], Page::Photo(photo(file)?, f64::from(plan.dpi)));
    }
    if output::is_project(&ext) {
        let doc: Doc = serde_json::from_slice(&fs::read(file)?)?;
        doc.validate()?;
        let mut list = page_list(&plan.pages, doc.board_count())?;
        if matches!(plan.ext, "dxf" | "plt" | "studio3") && list.len() > 1 {
            // Prancheta sem linhas não tem o que cortar.
            list.retain(|&i| !doc.board_shapes(i).is_empty());
            ensure!(!list.is_empty(), "Nenhuma prancheta tem contornos");
        }
        for (n, &i) in list.iter().enumerate() {
            f(
                [n, list.len(), number(i, doc.board_count())],
                Page::Art(Box::new(doc.board_doc(i))),
            )?;
        }
        return Ok(());
    }
    let data = fs::read(file)?;
    if let Some(pdf) = import::pdf_data(file, &ext, &data)? {
        if !vector_target(plan.ext) || plan.ext == "pdf" {
            return pdf_pages(pdf, plan, f);
        }
        let count = crate::pdf::count(pdf.clone());
        ensure!(count > 0, "O PDF não abriu");
        let list = page_list(&plan.pages, count)?;
        for (n, &i) in list.iter().enumerate() {
            let page = crate::pdf::read(pdf.clone(), i)?;
            let doc = Doc {
                size: page.size,
                shapes: page.items,
                ..Doc::default()
            };
            f([n, list.len(), number(i, count)], Page::Art(Box::new(doc)))?;
        }
        return Ok(());
    }
    if matches!(ext.as_str(), "svg" | "svgz") && !vector_target(plan.ext) {
        let tree = usvg::Tree::from_data(&data, fonts)?;
        let k = plan.dpi as f32 / 96.;
        let (w, h) = (tree.size().width() * k, tree.size().height() * k);
        fits(f64::from(w), f64::from(h))?;
        let (w, h) = (w.round().max(1.), h.round().max(1.));
        let mut pix =
            tiny_skia::Pixmap::new(w as u32, h as u32).context("Medida inválida no SVG")?;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(k, k),
            &mut pix.as_mut(),
        );
        let img = image::load_from_memory(&pix.encode_png()?)?.into_rgba8();
        return f([0, 1, 0], Page::Photo(img, f64::from(plan.dpi)));
    }
    let (shapes, layer_names) = if embroidery::supported(&ext) {
        (embroidery::load(file)?, Default::default())
    } else {
        import::import_with_layers(file, fonts, 0., 200., INK)?
    };
    let mut doc = Doc {
        layer_names,
        shapes,
        ..Doc::default()
    };
    let page = match ext.as_str() {
        "studio3" => import::studio_page(&data),
        "psd" | "ora" => crate::arte::layered::open(&data, &ext)
            .ok()
            .map(|d| d.0.size),
        _ => None,
    };
    match page {
        Some(size) => doc.size = size,
        None => {
            // A folha abraça o desenho, com a folga da linha mais grossa.
            // Uma imagem mantém as margens transparentes que veio com ela.
            let b = (doc.shapes.iter().map(Shape::frame))
                .reduce(|a, b| a.with(b.min).with(b.max))
                .context("O arquivo não tem desenho")?;
            let wide = doc
                .shapes
                .iter()
                .map(|s| s.appearance.width)
                .fold(0., f32::max);
            let b = b.pad(f64::from(wide) / 2. + 0.5);
            doc.size = b.size().map(|v| v.clamp(1., 10_000.));
            doc.shapes
                .iter_mut()
                .for_each(|s| s.translate(b.min.map(|v| -v)));
        }
    }
    f([0, 1, 0], Page::Art(Box::new(doc)))
}
fn number(i: usize, count: usize) -> usize {
    if count > 1 { i + 1 } else { 0 }
}
fn fits(w: f64, h: f64) -> Result<()> {
    ensure!(
        w * h <= MOST_PIXELS && w.max(h) <= 30_000.,
        "A página teria {w:.0} × {h:.0} pontos. Reduza os dpi"
    );
    Ok(())
}
/// A página pronta, com fundo transparente. `k` é em pontos por ponto do PDF.
pub(crate) fn page_image<'a>(
    page: &'a hayro::hayro_syntax::page::Page<'a>,
    cache: &hayro::RenderCache<'a>,
    k: f32,
) -> Option<RgbaImage> {
    let pix = hayro::render(
        page,
        cache,
        &Default::default(),
        &Default::default(),
        &hayro::PixmapSettings {
            x_scale: k,
            y_scale: k,
            bg_color: hayro::vello_cpu::color::palette::css::TRANSPARENT,
        },
    );
    let (w, h) = (u32::from(pix.width()), u32::from(pix.height()));
    let px = pix.data().iter().flat_map(|p| {
        let undo = |c: u8| {
            if p.a == 0 {
                0
            } else {
                ((u32::from(c) * 255 + u32::from(p.a) / 2) / u32::from(p.a)).min(255) as u8
            }
        };
        [undo(p.r), undo(p.g), undo(p.b), p.a]
    });
    RgbaImage::from_raw(w, h, px.collect())
}
fn pdf_pages(
    data: Vec<u8>,
    plan: &Plan,
    f: &mut dyn FnMut([usize; 3], Page) -> Result<()>,
) -> Result<()> {
    use hayro::{RenderCache, hayro_syntax::Pdf};
    let pdf = Pdf::new(data).map_err(|e| anyhow::anyhow!("O PDF não abriu: {e:?}"))?;
    let pages = pdf.pages();
    let list = page_list(&plan.pages, pages.len())?;
    let cache = RenderCache::new();
    let k = plan.dpi as f32 / 72.;
    for (n, &i) in list.iter().enumerate() {
        let page = &pages[i];
        let (w, h) = page.render_dimensions();
        fits(f64::from(w * k), f64::from(h * k)).with_context(|| format!("Página {}", i + 1))?;
        let img = page_image(page, &cache, k).context("Página vazia")?;
        f(
            [n, list.len(), number(i, pages.len())],
            Page::Photo(img, f64::from(plan.dpi)),
        )?;
    }
    Ok(())
}
pub(crate) fn on_white(img: &mut RgbaImage) {
    for p in img.pixels_mut() {
        let a = u32::from(p[3]);
        for c in 0..3 {
            p[c] = ((u32::from(p[c]) * a + 255 * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
}
/// A foto como peça, na medida real.
fn sheet(img: &RgbaImage, dpi: f64) -> Result<Doc> {
    let size = [img.width(), img.height()].map(|v| (f64::from(v) * 25.4 / dpi).max(1.));
    let mut s = Shape::new(
        "Imagem",
        vec![
            Bounds {
                min: [0.; 2],
                max: size,
            }
            .rect(),
        ],
        INK,
    );
    s.action = Action::Print;
    s.raster = Some(images::encode_pixels(img)?);
    let doc = Doc {
        size,
        shapes: vec![s],
        ..Doc::default()
    };
    doc.validate()?;
    Ok(doc)
}
fn encode(page: Page, plan: &Plan) -> Result<Vec<u8>> {
    let mut img = match page {
        Page::Art(doc) if vector_target(plan.ext) => {
            return output::encode(&doc, plan.ext, plan.dpi.min(600));
        }
        Page::Art(doc) => {
            let png = output::encode(&doc.for_print(), "png", plan.dpi)?;
            image::load_from_memory(&png)?.into_rgba8()
        }
        Page::Photo(mut img, dpi) if vector_target(plan.ext) => {
            ensure!(
                !matches!(plan.ext, "dxf" | "plt"),
                "Uma imagem não tem contornos. Use Vetorizar imagem, no Desenhar"
            );
            if plan.white {
                on_white(&mut img);
            }
            return output::encode(&sheet(&img, dpi)?, plan.ext, 300);
        }
        Page::Photo(img, _) => img,
    };
    if plan.white || matches!(plan.ext, "jpg" | "bmp") {
        on_white(&mut img);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    match plan.ext {
        "png" => {
            // A medida real vai junto, para imprimir no tamanho certo.
            let mut enc = png::Encoder::new(&mut out, img.width(), img.height());
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let ppm = (f64::from(plan.dpi) / 0.0254).round() as u32;
            enc.set_pixel_dims(Some(png::PixelDimensions {
                xppu: ppm,
                yppu: ppm,
                unit: png::Unit::Meter,
            }));
            enc.write_header()?.write_image_data(img.as_raw())?;
        }
        "jpg" => {
            let mut enc =
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, plan.quality);
            enc.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(plan.dpi as u16));
            enc.encode_image(&DynamicImage::ImageRgba8(img).into_rgb8())?;
        }
        "ico" => {
            let small = if img.width().max(img.height()) > 256 {
                DynamicImage::ImageRgba8(img).resize(256, 256, image::imageops::Lanczos3)
            } else {
                DynamicImage::ImageRgba8(img)
            };
            small.write_to(&mut out, image::ImageFormat::Ico)?;
        }
        ext => {
            let kind = image::ImageFormat::from_extension(ext).context("Formato de saída")?;
            DynamicImage::ImageRgba8(img).write_to(&mut out, kind)?;
        }
    }
    Ok(out.into_inner())
}
/// Um PDF com uma página para cada documento.
struct Book {
    pdf: pdf_writer::Pdf,
    next: pdf_writer::Ref,
    pages: Vec<pdf_writer::Ref>,
    tree: pdf_writer::Ref,
}
impl Book {
    fn new() -> Self {
        let tree = pdf_writer::Ref::new(2);
        Self {
            pdf: pdf_writer::Pdf::new(),
            next: pdf_writer::Ref::new(3),
            pages: vec![],
            tree,
        }
    }
    fn add(&mut self, doc: &Doc) -> Result<()> {
        use pdf_writer::{Content, Finish, Name, Rect};
        let text = output::print_svg(doc)?;
        let tree = usvg::Tree::from_str(&text, &usvg::Options::default())?;
        let (chunk, art) = svg2pdf::to_chunk(&tree, svg2pdf::ConversionOptions::default())
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut map = std::collections::HashMap::new();
        let next = &mut self.next;
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| next.bump()));
        let art = *map.get(&art).context("Página do PDF")?;
        let (page, content) = (self.next.bump(), self.next.bump());
        let [w, h] = doc.size.map(|v| (v * 72. / 25.4) as f32);
        let mut p = self.pdf.page(page);
        p.media_box(Rect::new(0., 0., w, h))
            .parent(self.tree)
            .contents(content);
        p.resources().x_objects().pair(Name(b"A"), art);
        p.finish();
        let mut c = Content::new();
        c.transform([w, 0., 0., h, 0., 0.]).x_object(Name(b"A"));
        self.pdf.stream(content, &c.finish());
        self.pdf.extend(&chunk);
        self.pages.push(page);
        Ok(())
    }
    fn finish(mut self) -> Vec<u8> {
        self.pdf.catalog(pdf_writer::Ref::new(1)).pages(self.tree);
        let count = self.pages.len() as i32;
        self.pdf
            .pages(self.tree)
            .kids(self.pages.iter().copied())
            .count(count);
        self.pdf.finish()
    }
}
/// Andamento de um lote.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// Arquivo atual e quanto dele está pronto.
    pub done: f32,
    pub saved: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
    pub finished: bool,
}
/// Converte todos. `tell` recebe o andamento e devolve falso para parar.
pub fn run(
    files: &[PathBuf],
    dir: Option<&FilePath>,
    plan: &Plan,
    fonts: &usvg::Options,
    tell: &mut dyn FnMut(&Progress) -> bool,
) -> Progress {
    let mut p = Progress::default();
    let mut book = (plan.join && plan.ext == "pdf").then(Book::new);
    let count = files.len().max(1) as f32;
    let home = |file: &FilePath| {
        dir.map_or_else(
            || file.parent().unwrap_or(FilePath::new(".")).to_owned(),
            Into::into,
        )
    };
    let mut stopped = false;
    for (n, file) in files.iter().enumerate() {
        let stem = file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut own = vec![];
        let result = each_page(file, plan, fonts, &mut |[i, total, number], page| {
            if let Some(book) = &mut book {
                match page {
                    Page::Art(doc) => book.add(&doc.for_print())?,
                    Page::Photo(mut img, dpi) => {
                        if plan.white {
                            on_white(&mut img);
                        }
                        book.add(&sheet(&img, dpi)?)?
                    }
                }
            } else {
                let name = if number > 0 {
                    format!("{stem} - {number:02}")
                } else {
                    stem.clone()
                };
                let bytes = encode(page, plan)?;
                let to = free_name(&home(file), &name, plan.ext);
                write_atomic(&to, &bytes).with_context(|| format!("Em {}", to.display()))?;
                own.push(to);
            }
            p.done = (n as f32 + (i + 1) as f32 / total as f32) / count;
            if !tell(&p) {
                stopped = true;
                bail!("Cancelado");
            }
            Ok(())
        });
        p.saved.append(&mut own);
        if let Err(e) = result {
            p.failed.push((file.clone(), crate::plain::explain(&e)));
        }
        if stopped {
            break;
        }
        p.done = (n + 1) as f32 / count;
        tell(&p);
    }
    if let (Some(book), Some(first), false) = (book, files.first(), stopped)
        && !book.pages.is_empty()
    {
        let stem = first.file_stem().unwrap_or_default().to_string_lossy();
        let name = if files.len() > 1 {
            format!("{stem} e outros")
        } else {
            stem.into_owned()
        };
        let to = free_name(&home(first), &name, "pdf");
        match write_atomic(&to, &book.finish()) {
            Ok(()) => p.saved.push(to),
            Err(e) => p.failed.push((to, crate::plain::explain(&e))),
        }
    }
    p.finished = true;
    tell(&p);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(files: &[PathBuf], plan: Plan) -> Progress {
        run(files, None, &plan, &import::fonts(), &mut |_| true)
    }
    fn dims(p: &FilePath) -> [u32; 2] {
        let i = image::open(p).unwrap();
        [i.width(), i.height()]
    }
    #[test]
    fn page_ranges() -> Result<()> {
        assert_eq!(page_list("", 3)?, [0, 1, 2]);
        assert_eq!(page_list("1-3, 5", 9)?, [0, 1, 2, 4]);
        assert_eq!(page_list("2-, 1", 3)?, [1, 2, 0]);
        assert_eq!(page_list("2-9", 3)?, [1, 2]);
        for bad in ["a", "0", "7", "3-1"] {
            assert!(page_list(bad, 3).is_err(), "{bad}");
        }
        Ok(())
    }
    #[test]
    fn pdf_becomes_one_png_per_page_and_images_become_one_pdf() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut files = vec![];
        for (i, color) in [[200, 20, 20, 255], [20, 60, 200, 255]]
            .into_iter()
            .enumerate()
        {
            let p = dir.path().join(format!("cor{i}.png"));
            RgbaImage::from_pixel(300, 150 * (i as u32 + 1), image::Rgba(color)).save(&p)?;
            files.push(p);
        }
        let plan = Plan {
            ext: "pdf",
            dpi: 150,
            join: true,
            ..Plan::default()
        };
        let p = go(&files, plan);
        assert!(p.failed.is_empty() && p.finished, "{:?}", p.failed);
        assert_eq!(p.saved.len(), 1);
        let p = go(
            &p.saved,
            Plan {
                dpi: 75,
                ..Plan::default()
            },
        );
        assert!(p.failed.is_empty(), "{:?}", p.failed);
        assert_eq!(p.saved.len(), 2);
        let sizes: Vec<_> = p.saved.iter().map(|f| dims(f)).collect();
        for (got, want) in sizes.iter().zip([[150, 75], [150, 150]]) {
            assert!(
                got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1),
                "{sizes:?}"
            );
        }
        let px = image::open(&p.saved[1])?.into_rgba8().get_pixel(70, 70).0;
        assert!(
            px.iter()
                .zip([20, 60, 200, 255])
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "{px:?}"
        );
        assert!(
            p.saved[0]
                .to_string_lossy()
                .ends_with("cor0 e outros - 01.png")
        );
        Ok(())
    }
    #[test]
    fn every_target_from_photo_and_from_drawing() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let photo = dir.path().join("foto.png");
        RgbaImage::from_fn(60, 40, |x, _| {
            image::Rgba([x as u8 * 4, 90, 30, if x < 30 { 0 } else { 255 }])
        })
        .save(&photo)?;
        let mut doc = Doc {
            size: [80., 60.],
            ..Doc::default()
        };
        doc.shapes.push(Shape::new(
            "Peça",
            vec![Bounds::between([10.; 2], [50., 40.]).rect()],
            TEAL,
        ));
        doc.add_board(boards::Sheet::blank([40., 30.]), "Verso".into())?;
        let art = dir.path().join("arte.cisnel");
        fs::write(&art, output::encode(&doc, "cisnel", 96)?)?;
        for (ext, _, vector) in TO {
            let p = go(
                &[photo.clone(), art.clone()],
                Plan {
                    ext,
                    dpi: 96,
                    ..Plan::default()
                },
            );
            let lines = matches!(ext, "dxf" | "plt");
            assert_eq!(p.failed.len(), usize::from(lines), "{ext}: {:?}", p.failed);
            let kept = match ext {
                "dxf" | "plt" => 1,
                "studio3" => 2,
                _ => 3,
            };
            assert_eq!(p.saved.len(), kept, "{ext}");
            for f in &p.saved {
                assert!(f.metadata()?.len() > 0);
                if !vector {
                    assert!(dims(f)[0] > 0);
                }
            }
        }
        // O JPEG não tem transparência: o vazio vira papel.
        let jpg = image::open(dir.path().join("foto.jpg"))?.into_rgb8();
        assert!(jpg.get_pixel(5, 20).0.iter().all(|&v| v > 245));
        // Nada foi trocado por cima.
        let p = go(&[photo], Plan::default());
        assert!(p.saved[0].ends_with("foto (3).png"), "{:?}", p.saved);
        Ok(())
    }
    /// Converte os PDFs de `CISNEL_PDFS` para comparar com outro programa.
    #[test]
    fn own_pdfs() -> Result<()> {
        let Some(dir) = std::env::var_os("CISNEL_PDFS").map(PathBuf::from) else {
            return Ok(());
        };
        let files: Vec<_> = fs::read_dir(&dir)?
            .flatten()
            .map(|f| f.path())
            .filter(|p| extension(p) == "pdf")
            .collect();
        let plan = Plan {
            dpi: 100,
            white: true,
            pages: "1-2".into(),
            ..Plan::default()
        };
        let p = go(&files, plan);
        ensure!(p.failed.is_empty(), "{:?}", p.failed);
        Ok(())
    }
    #[test]
    fn cancelling_stops_the_batch() {
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<_> = (0..4)
            .map(|i| {
                let p = dir.path().join(format!("{i}.png"));
                RgbaImage::new(8, 8).save(&p).unwrap();
                p
            })
            .collect();
        let mut calls = 0;
        let p = run(
            &files,
            None,
            &Plan::default(),
            &Default::default(),
            &mut |_| {
                calls += 1;
                calls < 2
            },
        );
        assert!(p.finished && p.saved.len() < 4);
    }
}
