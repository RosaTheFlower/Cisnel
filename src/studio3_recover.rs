// SPDX-License-Identifier: GPL-3.0-or-later
//! O que a leitura direta não cobre: imagem usada como preenchimento de uma forma e
//! objetos com registro desconhecido, dos quais ainda dá para aproveitar o contorno.
use super::*;

/// Resumo da leitura, para avisar o que faltou.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    /// Objetos dos quais só o contorno foi aproveitado.
    pub outlined: usize,
    /// Objetos sem nada aproveitável.
    pub lost: usize,
    /// Preenchimentos de imagem que não puderam ser posicionados.
    pub images: usize,
    /// Peças com efeito refeito pelos parâmetros.
    pub redrawn: usize,
    /// Efeitos citados no arquivo que o programa não sabe desenhar.
    pub effects: std::collections::BTreeSet<String>,
}
impl Report {
    pub fn describe(&self) -> String {
        let count = |n: usize, one: &str, many: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {many}")),
        };
        let mut parts: Vec<_> = [
            count(
                self.outlined,
                "objeto trazido só pelo contorno",
                "objetos trazidos só pelo contorno",
            ),
            count(
                self.lost,
                "objeto não reconhecido",
                "objetos não reconhecidos",
            ),
            count(
                self.images,
                "imagem fora do lugar foi ignorada",
                "imagens fora do lugar foram ignoradas",
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !self.effects.is_empty() {
            let names: Vec<_> = self.effects.iter().map(String::as_str).collect();
            parts.push(format!("efeitos não desenhados: {}", names.join(", ")));
        }
        parts.join(" · ")
    }
}

/// Nome do efeito guardado como texto `chave=valor;` nas propriedades.
pub(super) fn effect_name(properties: &[u8]) -> Option<String> {
    let key = b"effect=";
    let at = properties.windows(key.len()).position(|w| w == key)? + key.len();
    let name: String = properties[at..]
        .iter()
        .take(40)
        .map_while(|&c| {
            (c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')).then_some(c as char)
        })
        .collect();
    (!name.is_empty()).then_some(name)
}

/// Mapa afim `[a b c; d e f]`, aplicado como `x' = a·x + b·y + c`.
type Affine = [f64; 6];
fn apply(m: &Affine, [x, y]: Pt) -> Pt {
    [m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5]]
}
fn invert(m: &Affine) -> Option<Affine> {
    let det = m[0] * m[4] - m[1] * m[3];
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let [a, b, d, e] = [m[4] / det, -m[1] / det, -m[3] / det, m[0] / det];
    Some([a, b, -(a * m[2] + b * m[5]), d, e, -(d * m[2] + e * m[5])])
}
/// Matriz 3 × 3 do estilo: um byte de presença e nove números.
fn matrix(style: &[u8], at: usize) -> Option<Affine> {
    (*style.get(at)? == 1).then(|| nine(style, at + 1))?
}
fn nine(data: &[u8], at: usize) -> Option<Affine> {
    let mut v = [0.; 9];
    for (k, value) in v.iter_mut().enumerate() {
        *value = f64::from(float(data, at + k * 4)?);
    }
    (v[6..] == [0., 0., 1.] && v.iter().all(|x| x.abs() < 1e6))
        .then_some([v[0], v[1], v[2], v[3], v[4], v[5]])
}

/// Pontos do contorno local, que fica no fim das propriedades.
fn local_points(properties: &[u8]) -> Option<Vec<Vec<Pt>>> {
    let parse = |start: usize| -> Option<Vec<Vec<Pt>>> {
        let count = u32_at(properties, start + 5)?.checked_add(1)? as usize;
        if count == 0 || count > properties.len() / 10 {
            return None;
        }
        let mut at = start + 9;
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let end = block_end(properties, at)?;
            if *properties.get(at + 5)? > 1 {
                return None;
            }
            let nodes = u32_at(properties, at + 6)?.wrapping_add(1) as usize;
            if nodes > MAX_POINTS || nodes > properties.len() / 10 {
                return None;
            }
            at += 10;
            let mut points = Vec::with_capacity(nodes);
            for _ in 0..nodes {
                points.push(point_at(properties, &mut (at + 5))?);
                at = block_end(properties, at)?;
            }
            if at != end {
                return None;
            }
            if points.len() >= 2 {
                out.push(points);
            }
        }
        (at == properties.len() && !out.is_empty()).then_some(out)
    };
    (16..properties.len().saturating_sub(18))
        .filter(|&at| block_end(properties, at) == Some(properties.len()))
        .find_map(parse)
}

/// Caixa dos pontos, sem contar o traço.
fn extent(paths: &[Path]) -> Option<Bounds> {
    let mut points = paths.iter().flatten();
    let &min = points.next()?;
    let start = Bounds { min, max: min };
    Some(points.fold(start, |b, p| Bounds {
        min: [b.min[0].min(p[0]), b.min[1].min(p[1])],
        max: [b.max[0].max(p[0]), b.max[1].max(p[1])],
    }))
}
/// Mapa de uma forma guardada só por parâmetros (`p1=x,y;p2=x,y`, os cantos da caixa
/// local). A matriz do registro vale quando leva a forma da página de volta a essa caixa.
fn parametric(properties: &[u8], transform: &[u8], shape: &Shape) -> Option<Affine> {
    let corner = |key: &[u8]| -> Option<Pt> {
        let at = properties.windows(key.len()).position(|w| w == key)? + key.len();
        let end = at + properties[at..].iter().position(|&c| c == b';')?;
        let (x, y) = std::str::from_utf8(&properties[at..end])
            .ok()?
            .split_once(',')?;
        Some([x.parse().ok()?, y.parse().ok()?])
    };
    let area = Bounds::between(corner(b";p1=")?, corner(b";p2=")?);
    let m = nine(transform, 0)?;
    let inverse = invert(&m)?;
    let back = |p: &Path| p.iter().map(|&p| apply(&inverse, p)).collect();
    let found = extent(&shape.paths.iter().map(back).collect::<Vec<Path>>())?;
    (distance(found.min, area.min) < 0.05 && distance(found.max, area.max) < 0.05).then_some(m)
}

/// Mapa do contorno local para a página, já com as transformações dos grupos.
/// Todos os nós precisam concordar com ele.
fn placement(properties: &[u8], shape: &Shape) -> Option<Affine> {
    let local = local_points(properties)?;
    let same = local.len() == shape.curves.len()
        && local
            .iter()
            .zip(&shape.curves)
            .all(|(a, b)| a.len() == b.nodes.len());
    if !same {
        return None;
    }
    let pairs: Vec<(Pt, Pt)> = local
        .iter()
        .flatten()
        .copied()
        .zip(
            shape
                .curves
                .iter()
                .flat_map(|c| c.nodes.iter().map(|n| n.point)),
        )
        .collect();
    let (o, to) = pairs[0];
    let far = |p: &Pt| distance(o, *p);
    let (p, q) = *pairs
        .iter()
        .max_by(|a, b| far(&a.0).total_cmp(&far(&b.0)))?;
    let u = [p[0] - o[0], p[1] - o[1]];
    let area = |r: &Pt| u[0] * (r[1] - o[1]) - u[1] * (r[0] - o[0]);
    let (r, s) = *pairs
        .iter()
        .max_by(|a, b| area(&a.0).abs().total_cmp(&area(&b.0).abs()))?;
    let v = [r[0] - o[0], r[1] - o[1]];
    let det = u[0] * v[1] - u[1] * v[0];
    if det.abs() < 1e-6 {
        return None;
    }
    let mut m = [0.; 6];
    for k in 0..2 {
        let (e, f) = (q[k] - to[k], s[k] - to[k]);
        let a = (e * v[1] - f * u[1]) / det;
        let b = (f * u[0] - e * v[0]) / det;
        m[k * 3] = a;
        m[k * 3 + 1] = b;
        m[k * 3 + 2] = to[k] - a * o[0] - b * o[1];
    }
    pairs
        .iter()
        .all(|(a, b)| distance(apply(&m, *a), *b) < 0.01)
        .then_some(m)
}

/// Identificação da imagem de preenchimento e o trecho do estilo logo depois dela.
fn image_fill(properties: &[u8]) -> Option<(String, &[u8])> {
    let style = properties.get(16..block_end(properties, 11)?)?;
    let mut at = 1;
    paint(style, &mut at)?;
    at += 8;
    at = match *style.get(at)? {
        0 => at + 1,
        1 => block_end(style, at)?,
        _ => return None,
    } + 1;
    text_at(style, &mut at)?;
    at += 1;
    text_at(style, &mut at)?;
    if *style.get(at)? != 5 {
        return None;
    }
    at += 1;
    let id = text_at(style, &mut at)?;
    Some((id, style.get(at..)?))
}

/// Recortes já feitos: cópias da mesma peça dividem uma imagem só.
#[derive(Default)]
pub(super) struct Cuts(Vec<Cut>);
struct Cut {
    id: String,
    outline: Vec<[i64; 2]>,
    png: std::sync::Arc<crate::picture::Picture>,
    area: Bounds,
}

/// `None`: a peça não tem imagem no preenchimento. `Some(None)`: tem, mas não deu para usar.
pub(super) fn filled_image(
    properties: &[u8],
    transform: &[u8],
    shape: &Shape,
    images: &Pictures,
    cuts: &mut Cuts,
) -> Option<Option<Shape>> {
    let (id, tail) = image_fill(properties)?;
    let place = placement(properties, shape).or_else(|| parametric(properties, transform, shape));
    Some(place.and_then(|place| place_image(&id, tail, &place, shape, images, cuts)))
}
fn place_image(
    id: &str,
    tail: &[u8],
    place: &Affine,
    shape: &Shape,
    images: &Pictures,
    cuts: &mut Cuts,
) -> Option<Shape> {
    let image = images.get(id)?;
    if !shape.curves.iter().all(|c| c.closed) {
        return None;
    }
    // Só a matriz do meio posiciona a imagem. As outras duas ficam em identidade.
    let identity = [1., 0., 0., 0., 1., 0.];
    if matrix(tail, 30)? != identity || matrix(tail, 104)? != identity {
        return None;
    }
    let fill = matrix(tail, 67)?;
    let to_page = |p: Pt| apply(place, apply(&fill, p));
    let back = |p: Pt| Some(apply(&invert(&fill)?, apply(&invert(place)?, p)));
    let outline: Vec<Path> = shape
        .paths
        .iter()
        .map(|p| p.iter().map(|&q| back(q)).collect::<Option<Path>>())
        .collect::<Option<_>>()?;
    let key: Vec<[i64; 2]> = outline
        .iter()
        .flatten()
        .map(|p| p.map(|v| (v * 20.).round() as i64))
        .collect();
    let known = |c: &&Cut| c.id == id && c.outline == key;
    let (png, area) = match cuts.0.iter().find(known) {
        Some(cut) => (cut.png.clone(), cut.area),
        None => {
            let (png, area) = clip(image, &outline)?;
            cuts.0.push(Cut {
                id: id.into(),
                outline: key,
                png: png.clone(),
                area,
            });
            (png, area)
        }
    };
    let mut print = shape.clone();
    print.action = Action::Print;
    print.fill = false;
    print.appearance = Default::default();
    print.paths = vec![area.rect().into_iter().map(to_page).collect()];
    print.curves.clear();
    print.raster = Some(png);
    Some(print)
}
/// Recorta a imagem pelo contorno, em pixels, com borda suavizada.
fn clip(
    image: &Picture,
    outline: &[Path],
) -> Option<(std::sync::Arc<crate::picture::Picture>, Bounds)> {
    use resvg::tiny_skia::{FillRule, Mask, PathBuilder, Transform};
    let full = Bounds::between([0.; 2], image.size);
    let b = extent(outline)?;
    let area = Bounds {
        min: b.min.map(|v| v.floor().max(0.)),
        max: [0, 1].map(|k| b.max[k].ceil().min(full.max[k])),
    };
    let [w, h] = area.size();
    if w < 1. || h < 1. {
        return None;
    }
    let mut path = PathBuilder::new();
    for p in outline {
        for (i, q) in p.iter().enumerate() {
            let [x, y] = [0, 1].map(|k| (q[k] - area.min[k]) as f32);
            if i == 0 {
                path.move_to(x, y);
            } else {
                path.line_to(x, y);
            }
        }
        path.close();
    }
    let mut mask = Mask::new(w as u32, h as u32)?;
    mask.fill_path(
        &path.finish()?,
        FillRule::EvenOdd,
        true,
        Transform::identity(),
    );
    if area.min == full.min && area.max == full.max && mask.data().iter().all(|&a| a == 255) {
        return Some((image.png.clone(), full));
    }
    let source = crate::images::decode(&image.png).ok()?;
    let [x, y] = area.min.map(|v| v as u32);
    let mut out = image::imageops::crop_imm(&source, x, y, w as u32, h as u32).to_image();
    for (p, &a) in out.pixels_mut().zip(mask.data()) {
        p[3] = (u16::from(p[3]) * u16::from(a) / 255) as u8;
    }
    Some((crate::images::encode_pixels(&out).ok()?, area))
}

/// Procura contornos posicionados dentro de um trecho desconhecido, pela regra da
/// especificação: propriedades, 65 bytes de posição e um caminho que consome o bloco.
pub(super) fn scan(bytes: &[u8], images: &Pictures) -> Vec<Shape> {
    let mut out = Vec::new();
    let mut at = 1;
    while at + 5 < bytes.len() && out.len() < 100_000 {
        let found = (bytes[at] == 1 && bytes[at - 1] == 0)
            .then(|| block_end(bytes, at))
            .flatten()
            .and_then(|end| {
                let start = end.checked_add(65)?;
                let shape = placed_outline(bytes, start, at, images)?;
                Some((shape, block_end(bytes, start)?))
            });
        match found {
            Some((shape, end)) => {
                out.push(shape);
                at = end;
            }
            None => at += 1,
        }
    }
    out
}

#[test]
fn a_strange_object_does_not_hide_the_others() -> Result<()> {
    let square = |x: f64| {
        Shape::new(
            "Peça",
            vec![Bounds::between([x, 10.], [x + 8., 18.]).rect()],
            TEAL,
        )
    };
    let doc = Doc {
        shapes: vec![square(10.), square(30.), square(50.)],
        ..Default::default()
    };
    let raw = encode(&doc)?;
    let body = document_block(&raw)?;
    let list = object_list(body).context("Lista")?;
    let origin = 1024 + (list.as_ptr() as usize - body.as_ptr() as usize);
    let second = block_end(list, 9).context("Primeira peça")?;
    // Tipo de registro desconhecido: o contorno ainda sai.
    let mut odd = raw.clone();
    odd[origin + second + 5] = 9;
    let (shapes, report) = studio_read(&odd, &mut Default::default())?;
    assert_eq!((shapes.len(), report.outlined, report.lost), (3, 1, 0));
    let at: Vec<_> = shapes.iter().map(|s| s.bbox().min[0].round()).collect();
    assert_eq!(at, [10., 30., 50.]);
    assert!(report.describe().contains("contorno"));
    // Sem contorno legível, as vizinhas continuam e a perda é contada.
    let end = origin + block_end(list, second).context("Segunda peça")?;
    odd[origin + second + 6..end].fill(0xff);
    let (shapes, report) = studio_read(&odd, &mut Default::default())?;
    assert_eq!((shapes.len(), report.outlined, report.lost), (2, 0, 1));
    assert_eq!(
        studio_read(&raw, &mut Default::default())?.1,
        Report::default()
    );
    Ok(())
}
#[test]
fn image_fill_is_cut_by_the_outline() -> Result<()> {
    let mut img = image::RgbaImage::from_pixel(20, 10, image::Rgba([9, 90, 200, 255]));
    img.put_pixel(19, 9, image::Rgba([1, 2, 3, 255]));
    let picture = Picture {
        png: crate::images::encode_pixels(&img)?,
        size: [20., 10.],
    };
    let (png, area) =
        clip(&picture, &[vec![[5., 0.], [15., 0.], [5., 10.], [5., 0.]]]).context("Sem recorte")?;
    assert_eq!((area.min, area.max), ([5., 0.], [15., 10.]));
    let cut = crate::images::decode(&png)?;
    assert_eq!((cut.width(), cut.height()), (10, 10));
    assert_eq!((cut.get_pixel(1, 1)[3], cut.get_pixel(9, 9)[3]), (255, 0));
    // Contorno maior que a imagem devolve a original, sem recodificar.
    let whole = Bounds::between([-1.; 2], [21., 11.]).rect();
    assert!(std::sync::Arc::ptr_eq(
        &clip(&picture, &[whole]).context("Sem imagem")?.0,
        &picture.png
    ));
    assert_eq!(
        effect_name(b"puncher_gap=6.8;order=00;effect=puncher\0\0"),
        Some("puncher".into())
    );
    assert_eq!(effect_name(b"effect=;"), None);
    Ok(())
}
