// SPDX-License-Identifier: GPL-3.0-or-later
//! STUDIO3 uses two outlines. The local outline contains editable point blocks.
//! The placed outline is a compact copy in page coordinates, including group transforms.
//! See https://github.com/zaydmulani09/studio3svg/blob/main/SPEC.md for the placed records.
use crate::{
    curves::{Contour, Node},
    model::*,
};
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fs};

#[path = "studio3_text.rs"]
mod studio3_text;
use studio3_text::restore_text;
#[path = "studio3_effects.rs"]
mod studio3_effects;
use studio3_effects::{Effect, draw_all};
#[path = "studio3_recover.rs"]
mod studio3_recover;
pub(crate) use studio3_recover::Report;
use studio3_recover::{Cuts, effect_name, filled_image, scan};

const MAGIC: &[u8] = b"silhouette05;";
const MAX_POINTS: usize = 200_000;

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}
fn float(data: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_bits(u32_at(data, at)?))
}
fn point_at(data: &[u8], pos: &mut usize) -> Option<Pt> {
    let p = [float(data, *pos)? as f64, float(data, *pos + 4)? as f64];
    *pos += 8;
    p.iter().all(|x| x.abs() < 100000.).then_some(p)
}
fn handle(data: &[u8], pos: &mut usize, anchor: Pt) -> Option<Option<Pt>> {
    let flag = *data.get(*pos)?;
    *pos += 1;
    match flag {
        0 => Some(None),
        1 => {
            let [x, y] = point_at(data, pos)?;
            Some(Some([anchor[0] + x, anchor[1] + y]))
        }
        _ => None,
    }
}
fn contour(data: &[u8]) -> Option<Contour> {
    let closed = *data.get(4)?;
    let count = u32_at(data, 5)?.wrapping_add(1) as usize;
    if closed > 1
        || count > MAX_POINTS
        || 9 + 10 * count > data.len()
        || 9 + 26 * count < data.len()
    {
        return None;
    }
    let mut nodes = Vec::with_capacity(count);
    let mut pos = 9;
    for _ in 0..count {
        let point = point_at(data, &mut pos)?;
        nodes.push(Node {
            point,
            incoming: handle(data, &mut pos, point)?,
            outgoing: handle(data, &mut pos, point)?,
            look: 0,
        });
    }
    (pos == data.len()).then_some(Contour {
        nodes,
        closed: closed != 0,
    })
}
fn block_end(bytes: &[u8], offset: usize) -> Option<usize> {
    if *bytes.get(offset)? != 1 {
        return None;
    }
    let len = u32_at(bytes, offset + 1)? as usize;
    let end = offset + 1 + len;
    (len >= 4 && end <= bytes.len()).then_some(end)
}

fn text_at(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let len = u32_at(bytes, *pos)? as usize;
    if len > 4096 {
        return None;
    }
    let s = std::str::from_utf8(bytes.get(*pos + 4..*pos + 4 + len)?).ok()?;
    *pos += 4 + len;
    Some(s.to_string())
}

// In the sample files, two tagged paints surround the cut style,
// join and cap. Parse these fields only inside the properties block. Other paint
// types (patterns or images) should never prevent geometry recovery.
fn paint(style: &[u8], pos: &mut usize) -> Option<Option<(Color, u8)>> {
    let tag = *style.get(*pos)?;
    *pos += 1;
    match tag {
        0 => Some(None),
        1 => {
            let mut rgba = [0.; 4];
            for channel in &mut rgba {
                *channel = float(style, *pos)?;
                if !(0.0..=1.0).contains(channel) {
                    return None;
                }
                *pos += 4;
            }
            let [r, g, b, a] = rgba;
            Some(Some((
                [r, g, b].map(|v| (v * 255.).round() as u8),
                (a * 100.).round() as u8,
            )))
        }
        _ => None,
    }
}
// Section 1 embeds a length-prefixed source name in the metadata.
// Some files use an empty name here, others use "unknown".
struct Picture {
    png: std::sync::Arc<crate::picture::Picture>,
    size: Pt,
}
type Pictures<'a> = BTreeMap<&'a str, Picture>;
fn pictures(store: &[u8]) -> Pictures<'_> {
    use image::{ImageFormat, ImageReader};
    use std::io::Cursor;
    let mut out = Pictures::new();
    let mut pos = 17;
    let mut budget = 100_000_000usize;
    let size = |b: &[u8], at: usize| -> Option<usize> {
        usize::try_from(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?)).ok()
    };
    while let Some(len) = size(store, pos) {
        if len < 8 || len > store.len() - pos {
            break;
        }
        let r = &store[pos..pos + len];
        pos += len;
        let Some(name) = size(r, 56).filter(|&n| n <= 4096) else {
            continue;
        };
        if len < 129 + name
            || size(r, 8) != Some(32)
            || size(r, 48) != Some(65 + name)
            || size(r, 113 + name) != Some(len - 129 - name)
        {
            continue;
        }
        let Ok(id) = std::str::from_utf8(&r[16..48]) else {
            continue;
        };
        let data = &r[121 + name..len - 8];
        if !id.bytes().all(|c| c.is_ascii_hexdigit()) || data.len() > budget {
            continue;
        }
        let Ok(format @ (ImageFormat::Png | ImageFormat::Jpeg)) = image::guess_format(data) else {
            continue;
        };
        let Ok((w, h)) = ImageReader::with_format(Cursor::new(data), format).into_dimensions()
        else {
            continue;
        };
        let pixels = u64::from(w) * u64::from(h);
        if !(1..=50_000_000).contains(&pixels)
            || size(r, 64 + name) != Some(w as usize)
            || size(r, 72 + name) != Some(h as usize)
        {
            continue;
        }
        let mut converted = Cursor::new(Vec::new());
        let png = if format == ImageFormat::Jpeg {
            if pixels * 3 > budget as u64 {
                continue;
            }
            let Ok(image) = image::load_from_memory_with_format(data, format) else {
                continue;
            };
            if image.write_to(&mut converted, ImageFormat::Png).is_err() {
                continue;
            }
            converted.get_ref().as_slice()
        } else {
            data
        };
        if png.len() > budget {
            continue;
        }
        budget -= png.len();
        out.insert(
            id,
            Picture {
                png: std::sync::Arc::new(crate::picture::Picture::from_png(png)),
                size: [w as f64, h as f64],
            },
        );
    }
    out
}
// In the Font Template the editable corners start at top right. Match
// them to placed nodes by index, preserving reflection and group rotation.
fn image_frame(properties: &[u8], path: &Path) -> Option<Path> {
    if path.len() != 5 || !closed(path) {
        return None;
    }
    let local = properties.get(properties.len().checked_sub(91)?..)?;
    if block_end(local, 0)? != 91
        || u32_at(local, 5)? != 0
        || block_end(local, 9)? != 91
        || local[14] != 1
        || u32_at(local, 15)? != 3
    {
        return None;
    }
    let mut corners = Vec::new();
    for start in (19..91).step_by(18) {
        if block_end(local, start)? != start + 18 || local[start + 13..start + 15] != [0, 0] {
            return None;
        }
        corners.push(point_at(local, &mut (start + 5))?);
    }
    let mut frame = Vec::new();
    let mut used = [false; 4];
    for corner in &Bounds::between(corners[0], corners[2]).rect()[..4] {
        let index = corners.iter().position(|&p| distance(p, *corner) < 0.001)?;
        if used[index] {
            return None;
        }
        used[index] = true;
        frame.push(path[index]);
    }
    let [x, y] = frame[0];
    let [a, b] = frame[1];
    let [c, d] = frame[3];
    if distance([a + c - x, b + d - y], frame[2]) > 0.001
        || ((a - x) * (d - y) - (b - y) * (c - x)).abs() < 1e-9
    {
        return None;
    }
    frame.push(frame[0]);
    Some(frame)
}

/// Tracejado: tipo, início, soma e a lista de traços e vãos, em milímetros.
fn dash_block(style: &[u8]) -> Option<Vec<f32>> {
    (0..style.len().saturating_sub(29)).find_map(|at| {
        let body = style.get(at + 5..block_end(style, at)?)?;
        let count = u32_at(body, 12)?.wrapping_add(1) as usize;
        if !count.is_multiple_of(2) || !(2..=64).contains(&count) || body.len() != 16 + 4 * count {
            return None;
        }
        let list: Option<Vec<f32>> = (0..count).map(|i| float(body, 16 + 4 * i)).collect();
        let list = list.filter(|l| l.iter().all(|v| (0.0..=1000.).contains(v)))?;
        let sum: f32 = list.iter().sum();
        let whole = sum > 0. && (sum - float(body, 8)?).abs() < sum * 1e-3;
        // Vãos de tamanho zero são linha cheia. Traço de tamanho zero é um ponto.
        let open = list.iter().skip(1).step_by(2).any(|&gap| gap > 0.);
        (whole && open).then(|| list.iter().map(|v| v.max(0.01)).collect())
    })
}
fn apply_style(properties: &[u8], shape: &mut Shape, images: &Pictures) -> Option<()> {
    let style = properties.get(16..block_end(properties, 11)?)?;
    let style = if properties.get(5) == Some(&6) && style.first() == Some(&2) {
        style.get(5..1 + u32_at(style, 1)? as usize)?
    } else {
        style
    };
    let mut at = 1;
    let edge = paint(style, &mut at)?;
    let width = float(style, at + 4)?;
    if let Some((color, alpha)) = edge {
        shape.color = color;
        shape.appearance.opacity = alpha;
        if (0.0..=100.).contains(&width) {
            shape.appearance.width = width;
        }
    }
    at += 8;
    let mut explicit_cut = false;
    at = match *style.get(at)? {
        0 => at + 1,
        1 => {
            let end = block_end(style, at)?;
            let mut key = at + 5;
            match text_at(&style[..end], &mut key).as_deref() {
                Some("cut") => explicit_cut = true,
                Some("score") => shape.action = Action::Score,
                Some("sketch" | "draw") => shape.action = Action::Draw,
                _ => {}
            }
            end
        }
        _ => return None,
    };
    // Quina e ponta, por nome.
    at += 1;
    let join = text_at(style, &mut at)?;
    at += 1;
    let cap = text_at(style, &mut at)?;
    if shape.raster.is_none() {
        shape.appearance.join = match join.as_str() {
            "corner" => 0,
            "rounded" => 1,
            _ => 2,
        };
        shape.appearance.cap = match cap.as_str() {
            "rounded" => 1,
            "square" => 2,
            _ => 0,
        };
    }
    if let Some(pattern) = dash_block(&style[at..]) {
        shape.appearance.dashed = true;
        shape.appearance.dash = [pattern[0], pattern[1]];
        shape.appearance.dash_tail = pattern[2..].to_vec();
    }
    if style.get(at) == Some(&5) {
        if !explicit_cut {
            shape.action = Action::Print;
        }
        at += 1;
        let image = images.get(text_at(style, &mut at)?.as_str())?;
        let [path] = shape.paths.as_slice() else {
            return None;
        };
        let frame = image_frame(properties, path)?;
        shape.paths = vec![frame];
        shape.curves.clear();
        shape.action = Action::Print;
        shape.raster = Some(image.png.clone());
        return Some(());
    }
    if let Some((color, alpha)) = paint(style, &mut at)? {
        shape.fill = true;
        shape.color = color;
        shape.appearance.opacity = alpha;
        shape.appearance.edge = edge.map(|v| v.0);
        if let Some((_, stroke)) = edge
            && stroke != alpha
        {
            shape.appearance.opacity = 100;
            shape.appearance.fill_opacity = alpha;
            shape.appearance.stroke_opacity = stroke;
        }
    }
    Some(())
}
// Image stickers use a transparent bitmap in pixel coordinates and a
// separate explicit cut. Fit the affine map using the three placed anchors
// so the enclosing groups' transforms are included, then check all handles.
fn sticker_image(properties: &[u8], shape: &Shape, images: &Pictures) -> Option<Shape> {
    if images.is_empty() || shape.raster.is_some() || shape.action != Action::Cut {
        return None;
    }
    let [curve] = shape.curves.as_slice() else {
        return None;
    };
    if !curve.closed || curve.nodes.len() != 3 {
        return None;
    }
    let style = properties.get(16..block_end(properties, 11)?)?;
    let mut at = 1;
    paint(style, &mut at)?;
    at += 8;
    let end = block_end(style, at)?;
    if text_at(&style[..end], &mut (at + 5))? != "cut" {
        return None;
    }
    at = end + 1;
    text_at(style, &mut at)?;
    at += 1;
    text_at(style, &mut at)?;
    if *style.get(at)? != 5 {
        return None;
    }
    at += 1;
    let image = images.get(text_at(style, &mut at)?.as_str())?;
    for offset in [30, 67, 104] {
        if *style.get(at + offset)? != 1 {
            return None;
        }
        for k in 0..9 {
            let expected = if k % 4 == 0 { 1. } else { 0. };
            if float(style, at + offset + 1 + k * 4)? != expected {
                return None;
            }
        }
    }
    let local = properties.get(properties.len().checked_sub(121)?..)?;
    if block_end(local, 0)? != 121
        || u32_at(local, 5)? != 0
        || block_end(local, 9)? != 121
        || local[14] != 1
        || u32_at(local, 15)? != 2
    {
        return None;
    }
    let mut anchors = [[0.; 2]; 3];
    for (i, anchor) in anchors.iter_mut().enumerate() {
        let start = 19 + i * 34;
        if block_end(local, start)? != start + 34 {
            return None;
        }
        *anchor = point_at(local, &mut (start + 5))?;
    }
    let [[x, y], [a, b], [c, d]] = anchors;
    let det = (a - x) * (d - y) - (b - y) * (c - x);
    if det.abs() < 1e-6 {
        return None;
    }
    let map = |[px, py]: Pt| {
        let u = ((px - x) * (d - y) - (py - y) * (c - x)) / det;
        let v = ((py - y) * (a - x) - (px - x) * (b - y)) / det;
        let p = curve.nodes[0].point;
        std::array::from_fn(|k| {
            p[k] + u * (curve.nodes[1].point[k] - p[k]) + v * (curve.nodes[2].point[k] - p[k])
        })
    };
    for (i, node) in curve.nodes.iter().enumerate() {
        let mut pos = 32 + i * 34;
        for placed in [node.incoming, node.outgoing] {
            if distance(map(handle(local, &mut pos, anchors[i])??), placed?) > 0.001 {
                return None;
            }
        }
    }
    let frame: Path = Bounds::between([0.; 2], image.size)
        .rect()
        .into_iter()
        .map(map)
        .collect();
    if !frame.iter().flatten().all(|v| v.abs() < 100000.) {
        return None;
    }
    let mut print = shape.clone();
    print.action = Action::Print;
    print.appearance = Default::default();
    print.paths = vec![frame];
    print.curves.clear();
    print.raster = Some(image.png.clone());
    Some(print)
}

#[test]
fn jpeg_picture_with_source_name() -> Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(11, 6).write_to(&mut bytes, image::ImageFormat::Jpeg)?;
    let jpeg = bytes.into_inner();
    let mut store = vec![0; 17];
    let id = "1234567890abcdef1234567890abcdef";
    let source = b"image.jpg";
    let len = 129 + source.len() + jpeg.len();
    store[0] = 1;
    store[1..9].copy_from_slice(&(len as u64 + 16).to_le_bytes());
    store.extend((len as u64).to_le_bytes());
    store.extend(32u64.to_le_bytes());
    store.extend(id.as_bytes());
    store.extend((65 + source.len() as u64).to_le_bytes());
    store.extend((source.len() as u64).to_le_bytes());
    store.extend(source);
    for v in [11u64, 6, 72, 24, 0, 992] {
        store.extend(v.to_le_bytes());
    }
    store.push(0);
    store.extend((jpeg.len() as u64).to_le_bytes());
    store.extend(jpeg);
    store.extend([0; 8]);
    let images = pictures(&store);
    assert_eq!(images[id].size, [11., 6.]);
    let png = STANDARD.decode(images[id].png.as_bytes())?;
    assert_eq!(image::guess_format(&png)?, image::ImageFormat::Png);
    assert_eq!(image::load_from_memory(&png)?.width(), 11);
    store[17 + 64 + source.len()] = 12;
    assert!(pictures(&store).is_empty());
    store[17 + 56..17 + 64].fill(255);
    assert!(pictures(&store).is_empty());
    Ok(())
}

fn placed_outline(body: &[u8], start: usize, props: usize, images: &Pictures) -> Option<Shape> {
    let end = block_end(body, start)?;
    let record = &body[start..end];
    let count = u32_at(record, 5)?.wrapping_add(1) as usize;
    if count == 0 || count > record.len() / 9 {
        return None;
    }
    let mut cursor = 9;
    let mut contours = Vec::new();
    for _ in 0..count {
        let next = usize::checked_add(cursor, u32_at(record, cursor)? as usize)?;
        let c = contour(record.get(cursor..next)?)?;
        if c.nodes.len() >= 2 {
            contours.push(c);
        }
        cursor = next;
    }
    if cursor != record.len() || contours.is_empty() {
        return None;
    }
    let name = block_end(body, end + 9)
        .and_then(|mut i| text_at(body, &mut i))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "STUDIO3".into());
    let mut shape = Shape::from_curves(&name, contours, INK);
    shape.fill = false;
    apply_style(&body[props..start - 65], &mut shape, images);
    Some(shape)
}
fn document_block(data: &[u8]) -> Result<&[u8]> {
    ensure!(data.starts_with(MAGIC), "Versão STUDIO3 incompatível");
    let len = u64::from_le_bytes(
        data.get(16..24)
            .context("Cabeçalho incompleto")?
            .try_into()?,
    ) as usize;
    let body = data
        .get(1024..)
        .and_then(|bytes| bytes.get(..len))
        .context("Bloco STUDIO3 incompleto")?;
    ensure!(body.starts_with(MAGIC), "Bloco vetorial desconhecido");
    Ok(body)
}
pub fn studio_page(data: &[u8]) -> Option<Pt> {
    let body = document_block(data).ok()?;
    let block = block_end(body, 18)?;
    let end = block_end(body, block)?;
    let mut pos = block + 5;
    text_at(&body[..end], &mut pos)?;
    let size = point_at(&body[..end], &mut (pos + 37))?;
    size.iter()
        .all(|v| (1.0..=10000.).contains(v))
        .then_some(size)
}
#[cfg(test)]
pub fn studio(data: &[u8]) -> Result<Vec<Shape>> {
    studio_layers(data, &mut BTreeMap::new())
}
// A list stores its last index, so 0xffffffff denotes an empty list.
// Each object has its own bounded record. Text and glyph records have
// one additional wrapper (tag 1 or 2) around the ordinary object.
fn object_list(body: &[u8]) -> Option<&[u8]> {
    let mut at = 18;
    for _ in 0..4 {
        at = block_end(body, at)?;
    }
    body.get(at..block_end(body, at)?)
}

#[derive(Default)]
struct ObjectReader {
    layers: Vec<u32>,
    names: BTreeMap<u32, String>,
    groups: Vec<u32>,
    serial: u32,
    cuts: Cuts,
    report: Report,
    /// Dentro de um texto, o efeito das letras espera o texto ser refeito.
    lettering: Option<Vec<Vec<Effect>>>,
}

impl ObjectReader {
    fn read_list(&mut self, list: &[u8], images: &Pictures, shapes: &mut Vec<Shape>) -> Option<()> {
        let count = u32_at(list, 5)?.wrapping_add(1) as usize;
        let mut cursor = 9;
        for _ in 0..count {
            let end = block_end(list, cursor)?;
            let item = list.get(cursor..end)?;
            cursor = end;
            let before = (shapes.len(), self.groups.len());
            if self.read_item(item, images, shapes).is_some() {
                continue;
            }
            // Um objeto desconhecido não derruba os vizinhos.
            shapes.truncate(before.0);
            self.groups.truncate(before.1);
            let found = scan(item, images);
            if found.is_empty() {
                self.report.lost += 1;
                continue;
            }
            self.report.outlined += 1;
            let grouped = found.len() > 1 && self.groups.len() < 64;
            if grouped {
                self.serial = self.serial.checked_add(1)?;
                self.groups.push(self.serial);
            }
            for shape in found {
                self.place(shape, shapes);
            }
            if grouped {
                self.groups.pop();
            }
        }
        (cursor == list.len()).then_some(())
    }
    /// A peça com o efeito desenhado, ou ela mesma e um aviso.
    fn affected(&mut self, effects: &[Effect], shape: Shape) -> Vec<Shape> {
        if let Some(made) = draw_all(effects, &shape) {
            self.report.redrawn += 1;
            return made;
        }
        let named = effects.iter().filter(|fx| fx.name != "none");
        self.report.effects.extend(named.map(|fx| fx.name.clone()));
        vec![shape]
    }
    /// Camada e grupos em que a leitura está.
    fn place(&self, mut shape: Shape, shapes: &mut Vec<Shape>) {
        if let Some(&id) = self.layers.last() {
            shape.layer = id;
        }
        if let Some((&outer, nested)) = self.groups.split_first() {
            shape.group = outer;
            shape.subgroups = nested.to_vec();
        }
        shapes.push(shape);
    }
    fn read_item(&mut self, item: &[u8], images: &Pictures, shapes: &mut Vec<Shape>) -> Option<()> {
        let props = match item.get(5)? {
            0 => 6,
            1 | 2 if u32_at(item, 6)? as usize == item.len() - 6 && item.get(10) == Some(&0) => 11,
            _ => return None,
        };
        let properties = item.get(props..block_end(item, props)?)?;
        let kind = *properties.get(5)?;
        if matches!(kind, 5 | 7) {
            if self.groups.len() >= 64 {
                return None;
            }
            let start = 6usize.checked_add(u32_at(properties, 6)? as usize)?;
            let children = properties.get(start..block_end(properties, start)?)?;
            self.serial = self.serial.checked_add(1)?;
            self.groups.push(self.serial);
            if kind == 7 {
                let mut glyphs = Vec::new();
                let outer = self.lettering.replace(Vec::new());
                let read = self.read_list(children, images, &mut glyphs);
                let mut found = std::mem::replace(&mut self.lettering, outer).unwrap_or_default();
                read?;
                restore_text(properties, &mut glyphs);
                found.dedup();
                match found.as_slice() {
                    [] => shapes.extend(glyphs),
                    [fx] => {
                        for text in glyphs {
                            shapes.extend(self.affected(fx, text));
                        }
                    }
                    several => {
                        let names = several.iter().flatten().map(|fx| fx.name.clone());
                        self.report.effects.extend(names);
                        shapes.extend(glyphs);
                    }
                }
            } else {
                self.read_list(children, images, shapes)?;
            }
            self.groups.pop();
            return Some(());
        }
        let offset = props + properties.len() + 65;
        let stop = block_end(item, offset)?;
        if u32_at(item, offset + 5)? == u32::MAX {
            if stop != offset + 9 {
                return None;
            }
            // Spaces and other empty glyphs have no geometry.
            if kind == 36 {
                let mut at = block_end(item, stop + 9)?;
                let name = text_at(item, &mut at)?;
                let id = u32_at(item, at)?;
                if id == 0 {
                    self.layers.pop();
                } else {
                    self.layers.push(id);
                    if !name.is_empty() {
                        self.names.entry(id).or_insert(name);
                    }
                }
            }
            return Some(());
        }
        let shape = placed_outline(item, offset, props, images)?;
        let fx = Effect::read_all(properties, &item[offset - 65..offset]);
        if !fx.is_empty() && shape.raster.is_none() {
            if let Some(waiting) = &mut self.lettering {
                waiting.push(fx);
            } else {
                for piece in self.affected(&fx, shape) {
                    self.place(piece, shapes);
                }
                return Some(());
            }
        }
        if let Some(image) = sticker_image(properties, &shape, images) {
            self.place(image, shapes);
        } else if shape.raster.is_none() {
            match filled_image(
                properties,
                &item[offset - 65..offset],
                &shape,
                images,
                &mut self.cuts,
            ) {
                Some(Some(image)) => {
                    // Sem corte nem linha, a forma era só a moldura da imagem.
                    let frame = shape.action == Action::Print;
                    self.place(image, shapes);
                    if frame {
                        return Some(());
                    }
                }
                Some(None) => self.report.images += 1,
                None => {}
            }
        }
        self.place(shape, shapes);
        Some(())
    }
}

pub(crate) fn studio_layers(data: &[u8], names: &mut BTreeMap<u32, String>) -> Result<Vec<Shape>> {
    Ok(studio_read(data, names)?.0)
}
/// Peças do arquivo e um resumo do que não pôde ser lido.
pub(crate) fn studio_read(
    data: &[u8],
    names: &mut BTreeMap<u32, String>,
) -> Result<(Vec<Shape>, Report)> {
    let body = document_block(data)?;
    let images = u64::from_le_bytes(data[24..32].try_into()?)
        .try_into()
        .ok()
        .and_then(|len: usize| data[1024 + body.len()..].get(..len))
        .map(pictures)
        .unwrap_or_default();
    let mut reader = ObjectReader::default();
    let mut shapes = Vec::new();
    let list = object_list(body);
    let read = list.and_then(|list| reader.read_list(list, &images, &mut shapes));
    if read.is_none() {
        // Lista em formato desconhecido: vale o que der para achar no bloco inteiro.
        shapes = scan(body, &images);
        ensure!(
            !shapes.is_empty(),
            "Registro de objeto STUDIO3 inválido ou aninhamento excessivo"
        );
        reader.report = Report {
            outlined: shapes.len(),
            ..Default::default()
        };
    }
    // A valid blank page can have an empty object list or only layer markers.
    // A non-empty list of unsupported records must not silently appear blank.
    let blank = list.is_some_and(|list| u32_at(list, 5) == Some(u32::MAX));
    if shapes.is_empty() && !blank && (reader.names.is_empty() || reader.report.lost > 0) {
        anyhow::bail!("Sem caminhos STUDIO3 reconhecidos");
    }
    for (id, name) in reader.names {
        names.entry(id).or_insert(name);
    }
    Ok((shapes, reader.report))
}

#[test]
fn named_page_and_bounded_object_list() -> Result<()> {
    let mut body = MAGIC.to_vec();
    let root = begin(&mut body);
    let header = begin(&mut body);
    finish(&mut body, header);
    let page = begin(&mut body);
    word(&mut body, 3);
    body.extend(b"a4s");
    body.extend([0; 37]);
    scalar(&mut body, 210.);
    scalar(&mut body, 297.);
    finish(&mut body, page);
    for _ in 0..2 {
        let empty = begin(&mut body);
        finish(&mut body, empty);
    }
    let list = begin(&mut body);
    word(&mut body, 0); // Claims a child that lies outside this list.
    finish(&mut body, list);
    let other = begin(&mut body);
    finish(&mut body, other);
    finish(&mut body, root);
    let mut file = vec![0; 1024];
    file[..MAGIC.len()].copy_from_slice(MAGIC);
    file[16..24].copy_from_slice(&(body.len() as u64).to_le_bytes());
    file.extend(body);
    assert_eq!(studio_page(&file), Some([210., 297.]));
    assert!(studio(&file).is_err());
    let count = 1024 + list + 4;
    file[count..count + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(studio(&file)?.is_empty());
    Ok(())
}

fn word(out: &mut Vec<u8>, v: usize) {
    out.extend((v as u32).to_le_bytes());
}
fn scalar(out: &mut Vec<u8>, v: f64) {
    out.extend((v as f32).to_le_bytes());
}
fn begin(out: &mut Vec<u8>) -> usize {
    out.push(1);
    let start = out.len();
    word(out, 0);
    start
}
fn length(out: &mut [u8], start: usize, end: usize) {
    out[start..start + 4].copy_from_slice(&((end - start) as u32).to_le_bytes());
}
fn finish(out: &mut [u8], start: usize) {
    length(out, start, out.len());
}

fn outline(out: &mut Vec<u8>, contours: &[Contour], local: bool) -> Result<()> {
    let root = begin(out);
    word(out, contours.len() - 1);
    for c in contours {
        ensure!(
            (2..=MAX_POINTS).contains(&c.nodes.len()),
            "Número de pontos incompatível com STUDIO3"
        );
        if local {
            out.push(1);
        }
        let path = out.len();
        word(out, 0);
        out.push(u8::from(c.closed));
        word(out, c.nodes.len() - 1);
        for n in &c.nodes {
            ensure!(
                n.point.iter().all(|x| x.abs() < 100000.),
                "Coordenada fora do limite STUDIO3"
            );
            let point = local.then(|| begin(out));
            for x in n.point {
                scalar(out, x);
            }
            for control in [n.incoming, n.outgoing] {
                out.push(u8::from(control.is_some()));
                if let Some(p) = control {
                    for delta in [p[0] - n.point[0], p[1] - n.point[1]] {
                        ensure!(delta.abs() < 100000., "Alça fora do limite STUDIO3");
                        scalar(out, delta);
                    }
                }
            }
            if let Some(point) = point {
                out.extend([0; 3]); // corner node, independent handles
                finish(out, point);
            }
        }
        finish(out, path);
    }
    finish(out, root);
    Ok(())
}
fn put_paint(out: &mut Vec<u8>, color: Option<Color>, alpha: u8) {
    out.push(u8::from(color.is_some()));
    if let Some(rgb) = color {
        for channel in rgb {
            scalar(out, channel as f64 / 255.);
        }
        scalar(out, alpha as f64 / 100.);
    }
}
#[derive(Default)]
struct PictureStore {
    records: Vec<u8>,
    entries: BTreeMap<std::sync::Arc<crate::picture::Picture>, (String, Pt)>,
}
impl PictureStore {
    fn insert(&mut self, data: &std::sync::Arc<crate::picture::Picture>) -> Result<(String, Pt)> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        if let Some(entry) = self.entries.get(data) {
            return Ok(entry.clone());
        }
        ensure!(data.len() <= 133_333_336, "Imagem STUDIO3 muito grande");
        let png = STANDARD.decode(data.as_bytes())?;
        ensure!(
            self.records.len() + png.len() <= 100_000_000,
            "Imagens STUDIO3 excedem 100 MB"
        );
        let (w, h) =
            image::ImageReader::with_format(std::io::Cursor::new(&png), image::ImageFormat::Png)
                .into_dimensions()?;
        ensure!(
            w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 50_000_000,
            "Dimensões PNG inválidas"
        );
        let id = format!("a{:031x}", self.entries.len() + 1);
        let r = &mut self.records;
        r.extend((png.len() as u64 + 129).to_le_bytes());
        r.extend(32u64.to_le_bytes());
        r.extend(id.as_bytes());
        for v in [65u64, 0, w.into(), h.into(), 72, 32, 6, 992] {
            r.extend(v.to_le_bytes())
        }
        r.push(0);
        r.extend((png.len() as u64).to_le_bytes());
        r.extend(png);
        r.extend([0; 8]);
        let entry = (id, [w as f64, h as f64]);
        self.entries.insert(data.clone(), entry.clone());
        Ok(entry)
    }
    fn finish(self) -> Vec<u8> {
        let mut store = vec![1];
        store.extend((self.records.len() as u64 + 16).to_le_bytes());
        store.extend((self.entries.len() as u64).wrapping_sub(1).to_le_bytes());
        store.extend(self.records);
        store
    }
}
fn write_shape(
    out: &mut Vec<u8>,
    shape: &Shape,
    serial: u64,
    store: &mut PictureStore,
) -> Result<()> {
    let image = shape
        .raster
        .as_ref()
        .map(|data| store.insert(data))
        .transpose()?;
    let contours;
    let paths = if shape.curves.is_empty() {
        contours = shape
            .paths
            .iter()
            .map(Contour::from_path)
            .collect::<Vec<_>>();
        &contours
    } else {
        &shape.curves
    };
    let record = begin(out);
    out.push(0);
    let properties = begin(out);
    out.push(2); // editable polygon or compound path
    let style_size = out.len();
    word(out, 0);
    out.push(0);
    let style = begin(out);
    out.push(0);
    let stroke = if image.is_some() {
        None
    } else if shape.fill {
        shape.appearance.edge
    } else {
        Some(shape.color)
    };
    put_paint(out, stroke, shape.appearance.paint_alpha(false));
    word(out, 0);
    scalar(
        out,
        if stroke.is_some() {
            shape.appearance.width as f64
        } else {
            0.
        },
    );
    if image.is_some() {
        out.push(0);
    } else {
        let (key, label) = match shape.action {
            Action::Score => ("score", "Score"),
            Action::Draw => ("sketch", "Sketch"),
            _ => ("cut", "Cut"),
        };
        operation(out, key, label);
    }
    let look = &shape.appearance;
    if image.is_some() {
        rounded(out);
    } else {
        // Não há nome conhecido para o canto chanfrado. O vivo é o mais próximo.
        let join = if look.join == 1 { "rounded" } else { "corner" };
        let cap = ["flat", "rounded", "square"][usize::from(look.cap.min(2))];
        for (flag, name) in [(0, join), (1, cap)] {
            out.push(flag);
            string(out, name);
        }
    }
    let pattern = look.dashed.then(|| look.dash_pattern());
    if let Some((id, _)) = &image {
        out.push(5);
        word(out, id.len());
        out.extend(id.as_bytes());
        // The bitmap uses pixel coordinates, with an identity fill matrix.
        style_tail(out, true, None);
    } else {
        put_paint(
            out,
            shape.fill.then_some(shape.color),
            shape.appearance.paint_alpha(true),
        );
        style_tail(out, false, pattern.as_deref());
    }
    finish(out, style);
    word(out, 0);
    finish(out, style_size);
    let mut transform = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
    if let Some((_, [w, h])) = image {
        let [path] = shape.paths.as_slice() else {
            anyhow::bail!("Imagem sem moldura retangular")
        };
        let &[a, b, c, d, end] = path.as_slice() else {
            anyhow::bail!("Moldura PNG inválida")
        };
        ensure!(
            a == end && distance(c, [b[0] + d[0] - a[0], b[1] + d[1] - a[1]]) < 0.001,
            "Moldura PNG deformada"
        );
        transform = [
            (b[0] - a[0]) / w,
            (d[0] - a[0]) / h,
            a[0],
            (b[1] - a[1]) / w,
            (d[1] - a[1]) / h,
            a[1],
            0.,
            0.,
            1.,
        ];
        outline(
            out,
            &[Contour::from_path(&Bounds::between([0.; 2], [w, h]).rect())],
            true,
        )?;
    } else {
        outline(out, paths, true)?;
    }
    finish(out, properties);
    let bbox = shape.frame();
    let [cx, cy] = bbox.center();
    let [w, h] = bbox.size();
    for x in transform {
        scalar(out, x);
    }
    for x in [cx, cy, w / 2., 0., 0., h / 2.] {
        scalar(out, x);
    }
    word(out, 2);
    out.push(0);
    outline(out, paths, false)?;
    out.push(1);
    out.extend(serial.to_le_bytes());
    let flags = begin(out);
    out.extend([0; 8]);
    finish(out, flags);
    let name = if shape.name.is_empty() || shape.name.len() > 4096 {
        "Polygon"
    } else {
        &shape.name
    };
    word(out, name.len());
    out.extend(name.as_bytes());
    word(out, 0);
    word(out, 32);
    out.extend(format!("{serial:032x}").as_bytes());
    word(out, 0);
    finish(out, record);
    Ok(())
}

fn write_group(
    out: &mut Vec<u8>,
    items: &[&Shape],
    serial: u64,
    store: &mut PictureStore,
    depth: usize,
) -> Result<usize> {
    ensure!(depth < 64, "Mais de 64 níveis de grupos STUDIO3");
    let record = begin(out);
    out.push(0);
    let props = begin(out);
    out.push(5);
    // Group container has no stroke, operation or fill.
    let style_size = out.len();
    word(out, 0);
    out.push(0);
    let style = begin(out);
    out.extend([0; 11]);
    rounded(out);
    out.push(0);
    style_tail(out, false, None);
    finish(out, style);
    word(out, 0);
    finish(out, style_size);
    let children = begin(out);
    let count = out.len();
    word(out, 0);
    let mut records = 0usize;
    let mut total = 0usize;
    for run in items.chunk_by(|a, b| {
        a.subgroups
            .get(depth)
            .is_some_and(|id| Some(id) == b.subgroups.get(depth))
    }) {
        let next = serial + total as u64 + 1;
        if run.len() > 1 {
            total += write_group(out, run, next, store, depth + 1)?;
        } else {
            write_shape(out, run[0], next, store)?;
        }
        total += 1;
        records += 1;
        ensure!(
            out.len() < 250_000_000,
            "STUDIO3 excede o limite de tamanho"
        );
    }
    out[count..count + 4].copy_from_slice(&((records - 1) as u32).to_le_bytes());
    finish(out, children);
    out.extend([0; 2]);
    scalar(out, 1.);
    finish(out, props);
    let b = bounds(items.iter().copied()).context("Grupo vazio")?;
    let [cx, cy] = b.center();
    let [w, h] = b.size();
    for value in [
        1.,
        0.,
        0.,
        0.,
        1.,
        0.,
        0.,
        0.,
        1.,
        cx,
        cy,
        w / 2.,
        0.,
        0.,
        h / 2.,
    ] {
        scalar(out, value);
    }
    word(out, 1);
    out.extend([0, 0, 1]);
    out.extend(serial.to_le_bytes());
    let flags = begin(out);
    out.extend([0; 8]);
    finish(out, flags);
    word(out, 5);
    out.extend(b"Group");
    word(out, 0);
    word(out, 32);
    out.extend(format!("{serial:032x}").as_bytes());
    word(out, 0);
    finish(out, record);
    Ok(total)
}

fn preview(shapes: &[&Shape], page: Pt) -> Result<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let bbox = bounds(shapes.iter().copied())
        .context("Nenhum contorno visível")?
        .pad(1.);
    let view = Doc {
        size: page,
        shapes: shapes.iter().map(|s| (*s).clone()).collect(),
        ..Doc::default()
    };
    let tree = usvg::Tree::from_str(&crate::output::svg(&view), &Default::default())?;
    let mut pix = tiny_skia::Pixmap::new(512, 512).unwrap();
    pix.fill(tiny_skia::Color::WHITE);
    let [w, h] = bbox.size();
    let [x, y] = bbox.center();
    let factor = 504. / w.max(h);
    let scale = (factor * 25.4 / 96.) as f32;
    let transform = tiny_skia::Transform::from_row(
        scale,
        0.,
        0.,
        scale,
        (256. - x * factor) as f32,
        (256. - y * factor) as f32,
    );
    resvg::render(&tree, transform, &mut pix.as_mut());
    Ok(pix.encode_png()?)
}

// Native records use a one-byte tag and a length including the length field.
// Untagged subrecords (style, ranges) start directly at the length.
fn section(out: &mut Vec<u8>, fields: impl FnOnce(&mut Vec<u8>)) {
    let start = begin(out);
    fields(out);
    finish(out, start);
}
fn sized(out: &mut Vec<u8>, fields: impl FnOnce(&mut Vec<u8>)) {
    let start = out.len();
    word(out, 0);
    fields(out);
    finish(out, start);
}
fn string(out: &mut Vec<u8>, text: &str) {
    word(out, text.len());
    out.extend(text.as_bytes());
}
fn floats(out: &mut Vec<u8>, values: &[f64]) {
    for &v in values {
        scalar(out, v)
    }
}
fn identity(out: &mut Vec<u8>) {
    floats(out, &[1., 0., 0., 0., 1., 0., 0., 0., 1.]);
}
fn empty_list(out: &mut Vec<u8>) {
    section(out, |v| word(v, u32::MAX as usize));
}

fn operation(out: &mut Vec<u8>, key: &str, label: &str) {
    section(out, |v| {
        for field in [key, label, "0"] {
            string(v, field);
        }
        floats(v, &[1., 0.6, 0.6, 1.]);
        v.extend([0; 2]);
    });
}
fn rounded(out: &mut Vec<u8>) {
    for flag in [0, 1] {
        out.push(flag);
        string(out, "rounded");
    }
}
fn style_tail(out: &mut Vec<u8>, bitmap: bool, dash: Option<&[f32]>) {
    out.extend([0; 10]);
    out.extend([u8::from(!bitmap), if dash.is_some() { 0x40 } else { 0 }]);
    out.extend([8, 0, 4]);
    floats(out, &[1., 1., 0.]);
    out.extend([0, 1, 0]);
    out.push(1);
    identity(out);
    if bitmap {
        out.push(1);
        identity(out);
    } else {
        out.push(0);
    }
    out.push(1);
    identity(out);
    out.extend([0; 14]);
    if let Some(dash) = dash {
        section(out, |v| {
            word(v, 0);
            scalar(v, 0.);
            scalar(v, dash.iter().map(|&v| f64::from(v)).sum());
            word(v, dash.len() - 1);
            for &part in dash {
                scalar(v, part.into());
            }
        });
    } else {
        out.push(0);
    }
    out.extend([0; 4]);
    empty_list(out);
    string(out, "Default Layer");
    floats(
        out,
        &[0.58, 0.64, 0.66, 1., 0.5, std::f64::consts::FRAC_PI_2, 1.14],
    );
    out.extend([0; 16]);
    scalar(out, 1.);
    out.extend([0; 12]);
    out.push(1);
    out.extend([0; 12]);
    scalar(out, 1.);
    word(out, u32::MAX as usize);
}
fn default_style(out: &mut Vec<u8>) {
    sized(out, |v| {
        v.push(0);
        section(v, |v| {
            v.push(0);
            put_paint(v, Some([255, 0, 0]), 100);
            v.extend([0; 8]);
            operation(v, "cut", "Cut");
            rounded(v);
            v.push(0);
            style_tail(v, false, None);
        });
        word(v, 0);
    });
}

// Explicit custom media. Keep the mat independent of the document dimensions.
fn page(out: &mut Vec<u8>, [w, h]: Pt, rotated: bool, secondary: bool) {
    section(out, |v| {
        string(v, "");
        v.push(0);
        floats(v, &[15.875; 4]);
        word(v, 1);
        word(v, 1);
        floats(v, &[20., 0.5, 2., w, h, if rotated { 0. } else { 1. }, 1.]);
        v.extend([0; 20]);
        scalar(
            v,
            if rotated {
                -std::f64::consts::FRAC_PI_2
            } else {
                0.
            },
        );
        section(v, |v| {
            string(v, "12x12");
            floats(v, &[324.8, 344.8, 10., 20., 0.]);
            v.push(1);
            word(v, 0);
            floats(v, &[0.64, 0.64, 0.64, 1., 0., 0.]);
        });
        for axis in [0, 1] {
            section(v, |v| {
                v.push(axis);
                scalar(v, 20.);
            });
        }
        v.extend([0, 0, 1]);
        v.extend([0; 23]);
        string(v, if secondary { "auto:auto" } else { "" });
        section(v, |v| {
            v.push(0);
            word(v, 3);
            v.push(0);
            word(v, 1);
            floats(
                v,
                &[
                    20.,
                    0.5,
                    100.,
                    0.,
                    10.,
                    10.,
                    (w - 10.).max(0.),
                    (h - 10.).max(0.),
                ],
            );
            string(v, "media");
            for r in [
                [25.4, 25.4, 271.6, 184.6],
                [25.4; 4],
                [15.875; 4],
                [25.4, 25.4, 246.2, 159.2],
            ] {
                sized(v, |v| {
                    v.push(0);
                    floats(v, &r);
                });
            }
            v.push(1);
            v.extend([0; 12]);
        });
        v.extend([0; 8]);
        section(v, |v| {
            floats(
                v,
                &[322., 0., 0., if rotated { -44. } else { -43. }, -40., 0.],
            )
        });
        v.extend([0; 6]);
        v.push(1);
        section(v, |v| v.extend([0; 17]));
    });
    section(out, |v| {
        v.extend([0; 8]);
        scalar(v, 1.);
        v.extend([0; 12]);
        section(v, |v| {
            scalar(v, 1.);
            word(v, 3);
            word(v, 0);
            floats(v, if rotated { &[0., 1.] } else { &[1., 0.] });
            v.extend([0; 12]);
        });
        word(v, 2);
        word(v, 0);
    });
}

fn document_settings(out: &mut Vec<u8>, size: Pt) {
    section(out, |v| {
        scalar(v, 25.4);
        word(v, 4);
        word(v, 1);
        v.extend([1, 1]);
        string(v, "square");
        floats(v, &[0.5, 0.5, 0.5, 1.]);
    });
    page(out, size, false, false);
    section(out, |v| {
        v.extend([0; 5]);
        section(v, |v| {
            for s in [
                "Print Paper",
                "(Light)",
                "PrintPaperLight",
                "Lightweight paper for desktop print and cut.",
                "Blue",
            ] {
                string(v, s);
            }
            v.extend([1, 0, 0]);
            word(v, 10);
            word(v, 10);
            v.push(0);
            string(v, "adjustable");
            scalar(v, 0.1);
            word(v, 0);
        });
        v.extend([0; 3]);
        word(v, 1);
        v.extend([0; 2]);
        string(v, "default");
        string(v, "Untitled-2");
        v.extend([0; 2]);
        scalar(v, 10.);
        v.extend([0; 9]);
        word(v, 2);
        scalar(v, 4.);
        v.extend([0; 8]);
        scalar(v, 1.);
    });
}

fn marker(out: &mut Vec<u8>, kind: u8, serial: u64, fields: impl FnOnce(&mut Vec<u8>)) {
    out.push(0);
    section(out, |v| {
        v.push(kind);
        default_style(v);
        fields(v);
    });
    identity(out);
    out.extend([0; 24]);
    word(out, 2);
    out.push(0);
    empty_list(out);
    out.push(1);
    out.extend(serial.to_le_bytes());
    section(out, |v| v.extend([0; 8]));
}

fn layer_record(body: &mut Vec<u8>, id: u32, name: &str, serial: u64) -> Result<()> {
    ensure!(name.len() <= 4096, "Nome de camada STUDIO3 muito longo");
    section(body, |v| {
        marker(v, 36, serial, |v| {
            v.extend([0; 2]);
            word(v, 1);
            sized(v, |v| {
                // Both layer boundaries reference the same style, distinct from the shape ID.
                word(v, 0x4f9e8211);
                string(v, "1451aec2b91645038471f394fd82a3ae");
                v.push(0);
                word(v, if id == 0 { 0x79893089 } else { 0x43942839 });
                v.extend([1, 1]);
            });
        });
        string(v, name);
        word(v, id as usize);
        string(v, &format!("{serial:032x}"));
        word(v, 0);
    });
    Ok(())
}

// Operation references use the first offset layer ID (template, mode 1).
// The canvas marker has no placed geometry or artwork.
fn document_tail(out: &mut Vec<u8>) {
    section(out, |v| {
        v.extend([0; 2]);
        string(v, "off");
        word(v, 0);
        sized(v, |v| {
            v.push(0);
            floats(v, &[10.; 4]);
        });
        v.push(0);
    });
    section(out, |v| {
        word(v, 2);
        v.push(0);
        word(v, 1);
        for key in ["@weed:", "@ccut:"] {
            string(v, &format!("layer_{key}"));
            sized(v, |v| {
                string(v, key);
                string(v, &format!("{:032x}", 11));
                v.extend([1, 0, 0]);
                word(v, 1);
            });
        }
        v.push(1);
    });
    section(out, |v| {
        word(v, 5);
        for (kind, keys) in [
            (4, &["@all :"][..]),
            (1, &["Default Layer"][..]),
            (2, &["@line:FF0000"][..]),
            (3, &["@nofi:"][..]),
            (5, &[][..]),
            (
                6,
                &[
                    "@cnon:", "@ccut:", "@cced:", "@cper:", "@cped:", "@ccu2:", "@cce2:", "@cpf2:",
                    "@cpe2:", "@weed:",
                ][..],
            ),
        ] {
            sized(v, |v| {
                word(v, kind);
                word(v, keys.len().wrapping_sub(1));
                for s in keys {
                    string(v, s);
                }
            });
        }
    });
    section(out, |v| {
        marker(v, 37, 1, |v| {
            v.extend([0; 2]);
            section(v, |v| {
                word(v, 4);
                sized(v, |v| {
                    floats(v, &[0., 0., 50., 50.]);
                    word(v, 2);
                    word(v, 1);
                });
            });
            section(v, |v| {
                word(v, 4);
                section(v, |v| {
                    word(v, 3);
                    for color in [
                        [0., 0., 0., 1.],
                        [0., 1., 1., 1.],
                        [1., 1., 1., 0.],
                        [1., 0., 0., 0.],
                    ] {
                        section(v, |v| floats(v, &color));
                    }
                });
                section(v, |v| {
                    word(v, 0);
                    section(v, |v| {
                        v.extend([0; 12]);
                        floats(v, &[1.; 4]);
                        word(v, 0);
                        v.push(1);
                    });
                });
            });
            section(v, |v| v.extend([0; 17]));
            v.extend([1, 0]);
            section(v, |v| {
                v.push(0);
                scalar(v, 25.);
                v.extend([1, 1, 0]);
            });
            section(v, |v| word(v, 4));
            v.extend(1u64.to_le_bytes());
            v.extend(1u64.to_le_bytes());
            section(v, |v| v.extend([0; 17]));
        });
        word(v, 0);
        word(v, 0);
        string(v, &format!("{:032x}", 1));
        word(v, 0);
    });
    section(out, |v| {
        word(v, 1);
        sized(v, |v| {
            word(v, 1);
            v.extend([0, 1]);
        });
        v.extend([0; 5]);
    });
    section(out, |_| {});
    section(out, |v| v.extend([0; 2]));
    section(out, |v| {
        for (key, mode) in [("score", 2), ("template", 1)] {
            sized(v, |v| {
                word(v, 0);
                for i in [1, 2] {
                    sized(v, |v| {
                        string(v, key);
                        string(v, &i.to_string());
                        string(v, &format!("{:032x}", mode * 10 + i));
                        let color = if i == 1 {
                            [0.96, 0., 0., 1.]
                        } else {
                            [0., 0.5, 1., 1.]
                        };
                        floats(v, &color);
                        floats(v, &color);
                        word(v, 0);
                        string(v, &format!("offsetter.{key}.layer_name.{i}"));
                    });
                }
                scalar(v, 0.3);
                for n in [mode, 2, 2, 1] {
                    word(v, n);
                }
                v.push(0);
            });
        }
    });
    section(out, |v| v.extend([0; 8]));
}

// Secondary page views are siblings of the main drawing.
fn views(out: &mut Vec<u8>, size: Pt) {
    for _ in 0..2 {
        out.push(1);
        out.extend((-8i64).to_le_bytes());
    }
    section(out, |v| {
        word(v, 999);
        word(v, 487392);
        string(v, &format!("{:032x}", 2));
        v.extend([1, 1]);
        word(v, 0);
        v.push(1);
        v.extend([0; 13]);
        scalar(v, 1.);
        v.extend([0; 9]);
    });
    section(out, |v| {
        page(v, size, false, true);
        section(v, |v| v.extend([0, 1, 0, 0, 0, 0, 0]));
        section(v, |v| {
            section(v, |v| {
                word(v, 1);
                v.extend([1, 0]);
                for n in [2, 2, 1, 1, 1] {
                    word(v, n);
                }
                v.extend([0; 7]);
                scalar(v, 25.);
                v.push(0);
                word(v, 1);
                v.extend([1, 0]);
                for n in [10, 1, 2] {
                    word(v, n);
                }
                floats(v, &[20., 10., 1., 0.]);
                v.extend([1, 1]);
                v.extend([0; 12]);
            });
            section(v, |v| {
                for n in [0, 0, 1, 1, 0, 1, 0] {
                    word(v, n);
                }
                v.push(0);
                floats(v, &[1., 1.]);
                identity(v);
                identity(v);
                v.extend([0; 2]);
            });
            section(v, |v| {
                word(v, 1);
                word(v, 1);
                floats(v, &[25., 25., 0.]);
                v.extend([0, 1]);
                word(v, 1);
                word(v, 1);
            });
        });
    });
    // The separator belongs between the two views, outside their sizes.
    out.push(0);
    section(out, |v| {
        word(v, 0x357aafab);
        page(v, size, true, true);
        section(v, |v| {
            word(v, 1);
            word(v, 2);
            floats(v, &[0.5, 5.]);
            v.extend([0; 2]);
        });
        for n in [0, 8, 2, 2, 0] {
            word(v, n);
        }
        section(v, |v| {
            word(v, 0x029c12ec);
            word(v, 2);
            word(v, u32::MAX as usize);
            section(v, |v| {
                word(v, 0x309b7d41);
                v.extend(1f64.to_le_bytes());
                v.extend([0; 16]);
            });
        });
    });
}

pub(crate) fn encode(doc: &Doc) -> Result<Vec<u8>> {
    let shapes = doc
        .visible()
        .filter(|s| s.action != Action::Print || s.raster.is_some())
        .collect::<Vec<_>>();
    ensure!(
        !shapes.is_empty(),
        "STUDIO3 precisa de vetores de produção ou imagens"
    );
    let mut store = PictureStore::default();
    let mut body = MAGIC.to_vec();
    let drawing = begin(&mut body);
    document_settings(&mut body, doc.size);
    let list = begin(&mut body);
    word(&mut body, 0);
    let mut current = None;
    let mut records = 0usize;
    let mut children = 0;
    for run in shapes.chunk_by(|a, b| a.group != 0 && a.group == b.group && a.layer == b.layer) {
        let shape = run[0];
        let id = shape.layer.max(1);
        if current != Some(id) {
            if current.is_some() {
                layer_record(
                    &mut body,
                    0,
                    "Layer 0",
                    100000 + (records + children) as u64,
                )?;
                records += 1;
            }
            let fallback = format!("Layer {id}");
            let name = doc.layer_names.get(&id).unwrap_or(&fallback);
            layer_record(&mut body, id, name, 100000 + (records + children) as u64)?;
            records += 1;
            current = Some(id);
        }
        let serial = 100000 + (records + children) as u64;
        if run.len() > 1 {
            children += write_group(&mut body, run, serial, &mut store, 0)?;
        } else {
            write_shape(&mut body, shape, serial, &mut store)?;
        }
        records += 1;
        ensure!(
            body.len() < 250_000_000,
            "STUDIO3 excede o limite de tamanho"
        );
    }
    layer_record(
        &mut body,
        0,
        "Layer 0",
        100000 + (records + children) as u64,
    )?;
    // Empty layers have no shape run to trigger their opening record. Append
    // them as balanced pairs without reordering visible objects or groups.
    let used: std::collections::BTreeSet<_> = shapes.iter().map(|s| s.layer.max(1)).collect();
    for (&id, name) in &doc.layer_names {
        if id == 0 || name.is_empty() || used.contains(&id) {
            continue;
        }
        for (layer, label) in [(id, name.as_str()), (0, "Layer 0")] {
            records += 1;
            layer_record(
                &mut body,
                layer,
                label,
                100000 + (records + children) as u64,
            )?;
            ensure!(
                body.len() < 250_000_000,
                "STUDIO3 excede o limite de tamanho"
            );
        }
    }
    finish(&mut body, list);
    body[list + 4..list + 8].copy_from_slice(&(records as u32).to_le_bytes());
    document_tail(&mut body);
    finish(&mut body, drawing);
    views(&mut body, doc.size);
    let preview = preview(&shapes, doc.size)?;
    let mut out = vec![0; 1024];
    out[..MAGIC.len()].copy_from_slice(MAGIC);
    for (i, version) in [300059999u64, 300000000, 300000000].into_iter().enumerate() {
        out[1000 + i * 8..1008 + i * 8].copy_from_slice(&version.to_le_bytes());
    }
    let store = store.finish();
    let reserved = vec![0xff; 42656];
    for (i, section) in [
        body.as_slice(),
        &store,
        &preview,
        &reserved,
        &[],
        &[],
        &[],
        &[255; 4],
    ]
    .into_iter()
    .enumerate()
    {
        out[16 + i * 8..24 + i * 8].copy_from_slice(&(section.len() as u64).to_le_bytes());
        out.extend(section);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_style_and_curves() -> Result<()> {
        let corner = |point| Node {
            point,
            incoming: None,
            outgoing: Some([point[0] + 4., point[1] - 3.]),
            look: 0,
        };
        let ring = |x: f64| Contour {
            closed: true,
            nodes: vec![corner([x, 10.]), corner([x + 9., 10.]), corner([x, 30.])],
        };
        let curves = [10., 30., 50., 70.].map(ring).to_vec();
        let full = Shape::from_curves("Cheio", curves.clone(), [255, 0, 0]);
        let mut line = Shape::from_curves("Só linha", curves, [0, 0, 255]);
        line.fill = false;
        let items = studio(&encode(&Doc {
            shapes: vec![full, line],
            ..Default::default()
        })?)?;
        assert!(items[0].fill);
        assert_eq!(items[0].color, [255, 0, 0]);
        assert_eq!(items[0].curves.len(), 4);
        assert!(
            items[0].curves[0]
                .nodes
                .iter()
                .any(|n| n.outgoing.is_some())
        );
        assert!(!items[1].fill);
        Ok(())
    }
    #[test]
    fn native_vector_roundtrip() -> Result<()> {
        let mut shape = Shape::from_curves(
            "Coração",
            vec![
                Contour {
                    closed: true,
                    nodes: vec![
                        Node {
                            point: [1., 2.],
                            incoming: None,
                            outgoing: Some([8., 1.]),
                            look: 0,
                        },
                        Node {
                            point: [18., 10.],
                            incoming: Some([17., 2.]),
                            outgoing: None,
                            look: 0,
                        },
                        Node::corner([10., 17.]),
                    ],
                },
                Contour::from_path(
                    &Bounds {
                        min: [7., 6.],
                        max: [10., 9.],
                    }
                    .rect(),
                ),
            ],
            [175, 65, 238],
        );
        shape.fill = true;
        shape.appearance.edge = Some([32, 100, 120]);
        shape.appearance.opacity = 52;
        shape.appearance.width = 0.8;
        shape.action = Action::Draw;
        let mut segment = Shape::new("Linha", vec![vec![[10., 10.], [40., 32.]]], TEAL);
        segment.action = Action::Score;
        let doc = Doc {
            size: [210., 297.],
            shapes: vec![shape.clone(), segment.clone(), shape.clone()],
            ..Doc::default()
        };
        let bytes = encode(&doc)?;
        assert_eq!(studio_page(&bytes), Some(doc.size));
        assert!(crate::images::studio_preview(&bytes, 80.)?.raster.is_some());
        assert!(bytes[48..72].iter().all(|&b| b == 0));
        let body = document_block(&bytes)?;
        let list = object_list(body).unwrap();
        assert_eq!(u32_at(body, 258), Some(0));
        assert_eq!(block_end(body, 63), Some(481));
        // Walk all trailing records, including both secondary views.
        let mut end = block_end(body, MAGIC.len()).unwrap() + 18;
        for _ in 0..2 {
            end = block_end(body, end).unwrap();
        }
        assert_eq!(body[end], 0);
        assert_eq!(block_end(body, end + 1), Some(body.len()));
        let mut cursor = 9;
        for _ in 0..5 {
            cursor = block_end(list, cursor).unwrap();
        }
        assert_eq!(cursor, list.len());
        let imported = studio(&bytes)?;
        assert_eq!(imported.len(), 3);
        assert_eq!(imported[0].action, Action::Draw);
        assert_eq!(imported[1].action, Action::Score);
        assert_eq!(imported[0].name, shape.name);
        assert_eq!(imported[0].curves, shape.curves);
        assert_eq!(imported[0].appearance, shape.appearance);
        assert_eq!(imported[0].color, shape.color);
        assert_eq!(imported[1].paths, segment.paths);
        assert!(!imported[1].fill);
        Ok(())
    }
}

// Keep the STUDIO3 file unchanged. A byte-for-byte reference prevents an
// obsolete editable project from shadowing edits made in another program.
/// Sufixo do arquivo auxiliar e as entradas dele: referência e projeto.
type Pair = [&'static str; 3];
const PAIRS: [Pair; 3] = [
    [
        ".cisnel.zip",
        "Cisnel/v1/reference.studio3",
        "Cisnel/v1/project.cisnel",
    ],
    // Gravados até as versões 0.4 e 0.2; continuam sendo lidos.
    [
        ".rustcut.zip",
        "RustCut/v1/reference.studio3",
        "RustCut/v1/project.rustcut",
    ],
    [
        ".srust.zip",
        "SilhouetteRust/v1/reference.studio3",
        "SilhouetteRust/v1/project.srust",
    ],
];
const MAX_PROJECT: u64 = 256_000_000;

/// Auxiliares possíveis de um STUDIO3: o atual e os das versões anteriores.
pub(crate) fn companion_paths(path: &std::path::Path) -> [std::path::PathBuf; 3] {
    PAIRS.map(|[suffix, ..]| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        name.into()
    })
}

fn open_pair(path: &std::path::Path, pair: Pair) -> Result<zip::ZipArchive<fs::File>> {
    let archive = zip::ZipArchive::new(fs::File::open(path)?)?;
    ensure!(
        archive.len() == 2
            && pair[1..]
                .iter()
                .all(|name| archive.index_for_name(name).is_some()),
        "Já existe outro arquivo em {}",
        path.display()
    );
    Ok(archive)
}

pub fn save_companion(
    path: &std::path::Path,
    data: &[u8],
    doc: &Doc,
) -> Result<std::path::PathBuf> {
    use std::io::Write;
    doc.validate()?;
    document_block(data)?;
    let [dest, ..] = companion_paths(path);
    let [_, reference, project] = PAIRS[0];
    let replace = dest.try_exists()?;
    if replace {
        open_pair(&dest, PAIRS[0]).with_context(|| {
            format!(
                "Arquivo auxiliar existente não reconhecido em {}",
                dest.display()
            )
        })?;
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dest.parent().context("Pasta inválida")?)?;
    {
        let mut zip = zip::ZipWriter::new(tmp.as_file_mut());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(reference, options)?;
        zip.write_all(data)?;
        zip.start_file(project, options)?;
        serde_json::to_writer(&mut zip, doc)?;
        zip.finish()?;
    }
    tmp.as_file().sync_all()?;
    let size = zip::ZipArchive::new(tmp.reopen()?)?
        .by_name(project)?
        .size();
    ensure!(size < MAX_PROJECT, "Projeto auxiliar excede 256 MB");
    if replace {
        tmp.persist(&dest)?;
    } else {
        tmp.persist_noclobber(&dest)?;
    }
    Ok(dest)
}

pub fn load_companion(path: &std::path::Path, data: &[u8]) -> Option<Doc> {
    document_block(data).ok()?;
    companion_paths(path)
        .iter()
        .zip(PAIRS)
        .find_map(|(aux, pair)| read_pair(aux, pair, data))
}
fn read_pair(aux: &std::path::Path, pair: Pair, data: &[u8]) -> Option<Doc> {
    use std::io::Read;
    let mut zip = open_pair(aux, pair).ok()?;
    {
        let mut reference = zip.by_name(pair[1]).ok()?;
        if reference.size() != data.len() as u64 {
            return None;
        }
        let mut buf = [0; 16384];
        for chunk in data.chunks(buf.len()) {
            reference.read_exact(&mut buf[..chunk.len()]).ok()?;
            if chunk != &buf[..chunk.len()] {
                return None;
            }
        }
        if reference.read(&mut buf).ok()? != 0 {
            return None;
        }
    }
    let entry = zip.by_name(pair[2]).ok()?;
    let size = entry.size();
    if size >= MAX_PROJECT {
        return None;
    }
    let mut json = Vec::new();
    entry.take(size + 1).read_to_end(&mut json).ok()?;
    if json.len() as u64 != size {
        return None;
    }
    let doc: Doc = serde_json::from_slice(&json).ok()?;
    doc.validate().ok()?;
    Some(doc)
}

/// Auxiliar no formato da versão 0.2.
#[cfg(test)]
fn write_old_companion(path: &std::path::Path, data: &[u8], doc: &Doc) -> Result<()> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(fs::File::create(path)?);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("SilhouetteRust/v1/reference.studio3", options)?;
    zip.write_all(data)?;
    zip.start_file("SilhouetteRust/v1/project.srust", options)?;
    serde_json::to_writer(&mut zip, doc)?;
    zip.finish()?;
    Ok(())
}
#[test]
fn old_companion_still_restores_the_document() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Antigo.studio3");
    let mut doc = Doc {
        material: "Papel".into(),
        ..Default::default()
    };
    doc.shapes.push(Shape::new(
        "Peça",
        vec![Bounds::between([5., 5.], [15., 15.]).rect()],
        TEAL,
    ));
    let bytes = encode(&doc)?;
    fs::write(&path, &bytes)?;
    let [new, _, old] = companion_paths(&path);
    write_old_companion(&old, &bytes, &doc)?;
    let mut app = crate::App::default();
    app.open(path.clone())?;
    assert_eq!(app.doc, doc);
    // Exportar de novo grava o nome novo e não toca no antigo.
    let before = fs::read(&old)?;
    app.export_to(path.clone(), "studio3", false)?;
    assert!(new.is_file());
    assert_eq!(fs::read(&old)?, before);
    assert_eq!(load_companion(&path, &fs::read(&path)?), Some(doc));
    Ok(())
}

#[test]
fn companion_roundtrip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Coração.studio3");
    let mut text = Shape::new(
        "Letra",
        vec![
            Bounds {
                min: [1., 2.],
                max: [16., 22.],
            }
            .rect(),
        ],
        TEAL,
    );
    text.text = Some(Lettering {
        size: None,
        content: "ação".into(),
        font: "Arial".into(),
        height: 20.,
        style: Default::default(),
    });
    text.group = 42;
    text.layer = 3;
    text.appearance.gradient = Some(INK);
    text.appearance.dashed = true;
    text.fill = true;
    let png = resvg::tiny_skia::Pixmap::new(8, 8).unwrap().encode_png()?;
    let mut image = crate::images::bitmap(&png, 8., "Foto")?;
    image.group = 42;
    let mut doc = Doc {
        marks: true,
        shapes: vec![text, image],
        ..Default::default()
    };
    let mut bytes = encode(&doc)?;
    {
        let native = studio(&bytes)?;
        assert_eq!(native.len(), 2);
        assert_eq!(native[1].raster, doc.shapes[1].raster);
        assert_eq!(native[1].action, Action::Print);
        assert_eq!(native[0].layer, 3);
        assert_eq!(native[1].layer, 1);
    }
    fs::write(&path, &bytes)?;
    let aux = save_companion(&path, &bytes, &doc)?;
    assert_eq!(fs::read(&path)?, bytes);
    assert_eq!(load_companion(&path, &bytes), Some(doc.clone()));
    doc.shapes[1].locked = true;
    save_companion(&path, &bytes, &doc)?;
    assert_eq!(load_companion(&path, &bytes), Some(doc.clone()));
    bytes[1039] ^= 1;
    assert!(load_companion(&path, &bytes).is_none());
    bytes[1039] ^= 1;
    // O nome antigo continua sendo lido, e o novo tem preferência.
    let [new, _, old] = companion_paths(&path);
    assert_eq!(aux, new);
    let mut before = doc.clone();
    before.material = "Antigo".into();
    write_old_companion(&old, &bytes, &before)?;
    assert_eq!(load_companion(&path, &bytes), Some(doc.clone()));
    fs::remove_file(&aux)?;
    assert_eq!(load_companion(&path, &bytes), Some(before));
    // Um par com o sufixo de um e as entradas do outro não é aceito.
    fs::rename(&old, &new)?;
    assert!(load_companion(&path, &bytes).is_none());
    fs::write(&aux, b"other")?;
    assert!(load_companion(&path, &bytes).is_none());
    assert!(save_companion(&path, &bytes, &doc).is_err());
    assert_eq!(fs::read(aux)?, b"other");
    Ok(())
}

#[test]
fn transformed_image_corners() -> Result<()> {
    let mut properties = Vec::new();
    let local = vec![[8., 0.], [0., 0.], [0., 4.], [8., 4.], [8., 0.]];
    outline(&mut properties, &[Contour::from_path(&local)], true)?;
    for sign in [-1., 1.] {
        let mut placed = local
            .iter()
            .map(|&[x, y]| [20. + x * sign - y, 10. + x * sign + y])
            .collect::<Vec<_>>();
        let frame = image_frame(&properties, &placed).unwrap();
        assert_eq!(
            frame,
            vec![placed[1], placed[0], placed[3], placed[2], placed[1]]
        );
        placed[2][1] += 1.;
        assert!(image_frame(&properties, &placed).is_none());
    }
    Ok(())
}

#[test]
fn native_png_instances_without_companion() -> Result<()> {
    let mut pixels = resvg::tiny_skia::Pixmap::new(17, 9).unwrap();
    pixels.fill(resvg::tiny_skia::Color::from_rgba8(20, 70, 140, 255));
    let mut first = crate::images::bitmap(&pixels.encode_png()?, 40., "Primeira")?;
    first.rotate([30., 20.], 35.);
    let mut second = first.clone();
    second.translate([53., 10.]);
    pixels.fill(resvg::tiny_skia::Color::WHITE);
    let third = crate::images::bitmap(&pixels.encode_png()?, 25., "Outra")?;
    let doc = Doc {
        shapes: vec![first, second, third],
        ..Doc::default()
    };
    let bytes = encode(&doc)?;
    let start = 1024 + document_block(&bytes)?.len();
    let len = u64::from_le_bytes(bytes[24..32].try_into()?) as usize;
    assert_eq!(pictures(&bytes[start..start + len]).len(), 2);
    let loaded = studio(&bytes)?;
    assert_eq!(loaded.len(), 3);
    for (s, original) in loaded.iter().zip(&doc.shapes) {
        assert_eq!(s.raster, original.raster);
        assert_eq!(s.action, Action::Print);
        assert_eq!(s.paths[0].len(), 5);
        for (&a, &b) in s.paths[0].iter().zip(&original.paths[0]) {
            assert!(distance(a, b) < 0.001);
        }
    }
    Ok(())
}

#[test]
fn native_layer_order_and_names_in_editor() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Camadas.studio3");
    let mut doc = Doc::default();
    doc.layer_names.insert(7, "Coração azul".into());
    doc.layer_names.insert(4, "Dobras".into());
    for layer in [7, 4, 7] {
        let mut s = Shape::new("Linha", vec![vec![[3., 4.], [23., 32.]]], TEAL);
        s.layer = layer;
        doc.shapes.push(s);
    }
    let bytes = encode(&doc)?;
    let body = document_block(&bytes)?;
    let list = object_list(body).unwrap();
    let mut at = 9;
    assert_eq!(u32_at(list, 5), Some(8));
    for _ in 0..9 {
        at = block_end(list, at).unwrap();
    }
    assert_eq!(at, list.len());
    fs::write(&path, bytes)?;
    let mut app = crate::App::default();
    app.open(path)?;
    assert_eq!(app.doc.layer_names, doc.layer_names);
    assert_eq!(
        app.doc.shapes.iter().map(|s| s.layer).collect::<Vec<_>>(),
        [7, 4, 7]
    );
    Ok(())
}

#[test]
fn native_groups_select_only_their_members() -> Result<()> {
    let mut doc = Doc::default();
    for (i, group) in [5, 5, 0, 17, 17, 17].into_iter().enumerate() {
        let mut s = Shape::new("Vetor", vec![vec![[i as f64, 1.], [20., 14.]]], TEAL);
        s.group = group;
        doc.shapes.push(s);
    }
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Grupos.studio3");
    let bytes = encode(&doc)?;
    let body = document_block(&bytes)?;
    let list = object_list(body).unwrap();
    assert_eq!(u32_at(list, 5), Some(4));
    fs::write(&path, bytes)?;
    let mut app = crate::App::default();
    app.open(path)?;
    assert_eq!(app.doc.shapes.len(), 6);
    app.choose(1, false);
    assert_eq!(app.sel, [0, 1]);
    app.choose(2, false);
    assert_eq!(app.sel, [2]);
    app.choose(5, false);
    assert_eq!(app.sel, [3, 4, 5]);
    Ok(())
}

#[test]
fn nested_selection_copy_and_native_reopen() -> Result<()> {
    let mut app = crate::App::default();
    for i in 0..5 {
        app.doc.shapes.push(Shape::new(
            "Vetor",
            vec![vec![[i as f64, 1.], [12., 14.]]],
            TEAL,
        ));
    }
    app.sel = vec![0, 1];
    app.command(8);
    app.sel = vec![2, 3];
    app.command(8);
    app.all();
    app.command(8);
    let saved = serde_json::to_vec(&app.doc)?;
    app.doc = serde_json::from_slice(&saved)?;
    {
        app.doc.shapes = studio(&encode(&app.doc)?)?;
    }
    app.choose(0, false);
    assert_eq!(app.sel.len(), 5);
    app.command(7);
    assert_eq!(app.sel.len(), 5);
    app.command(9);
    app.choose(5, false);
    assert_eq!(app.sel, [5, 6]);
    app.choose(8, false);
    assert_eq!(app.sel, [7, 8]);
    app.choose(9, false);
    assert_eq!(app.sel, [9]);
    app.choose(1, false);
    assert_eq!(app.sel, [0, 1, 2, 3, 4]);
    app.command(9);
    app.choose(0, false);
    assert_eq!(app.sel, [0, 1]);
    app.command(9);
    app.choose(0, false);
    assert_eq!(app.sel, [0]);
    app.history(true);
    app.choose(0, false);
    assert_eq!(app.sel, [0, 1]);
    Ok(())
}

#[test]
fn native_named_empty_layers_and_independent_opacity() -> Result<()> {
    let mut doc = Doc::default();
    doc.layer_names.insert(2, "Impressão".into());
    doc.layer_names.insert(6, "Máscara vazia".into());
    doc.layer_names.insert(9, "Corte futuro".into());
    let mut shape = Shape::new(
        "Tinta",
        vec![Bounds::between([5., 5.], [15., 15.]).rect()],
        TEAL,
    );
    shape.layer = 2;
    shape.fill = true;
    shape.appearance.edge = Some(INK);
    shape.appearance.fill_opacity = 0;
    shape.appearance.stroke_opacity = 73;
    doc.shapes.push(shape);
    let bytes = encode(&doc)?;
    let body = document_block(&bytes)?;
    let list = object_list(body).unwrap();
    // One shape plus three pairs of type-36 records, indexed from zero.
    assert_eq!(u32_at(list, 5), Some(6));
    let mut at = 9;
    for _ in 0..7 {
        at = block_end(list, at).context("Registro de camada incompleto")?;
    }
    assert_eq!(at, list.len());
    let mut names = BTreeMap::new();
    let shapes = studio_layers(&bytes, &mut names)?;
    assert_eq!(names, doc.layer_names);
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].layer, 2);
    assert_eq!(shapes[0].appearance.paint_alpha(true), 0);
    assert_eq!(shapes[0].appearance.paint_alpha(false), 73);
    Ok(())
}
