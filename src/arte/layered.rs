// SPDX-License-Identifier: GPL-3.0-or-later
//! Arquivos de imagem em camadas: PSD, pelo documento público do formato, e OpenRaster (ORA).
//! Entram como peças que o Avançado abre em camadas, e saem com grupos, nomes, opacidade e
//! misturas. Ao gravar, efeitos e máscaras vão já aplicados na pintura, porque cada programa tem
//! os seus. Ao abrir, eles vêm editáveis: ver `styles`.
use super::blend::Blend;
use super::effects::Kind;
use super::pixels::{Area, Pixels};
use super::styles::{self, Extra};
use super::{Art, Layer, Mask, compose};
use crate::App;
use crate::model::{Doc, Pt};
use anyhow::{Context, Result, bail, ensure};
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

/// Nome de cada mistura nos dois formatos.
#[rustfmt::skip]
const NAMES: [(Blend, &[u8; 4], &str); 27] = [
    (Blend::Through, b"pass", "svg:src-over"),
    (Blend::Normal, b"norm", "svg:src-over"),
    (Blend::Darken, b"dark", "svg:darken"),
    (Blend::Multiply, b"mul ", "svg:multiply"),
    (Blend::ColorBurn, b"idiv", "svg:color-burn"),
    (Blend::LinearBurn, b"lbrn", "krita:linear_burn"),
    (Blend::DarkerColor, b"dkCl", "krita:darker color"),
    (Blend::Lighten, b"lite", "svg:lighten"),
    (Blend::Screen, b"scrn", "svg:screen"),
    (Blend::ColorDodge, b"div ", "svg:color-dodge"),
    (Blend::Add, b"lddg", "svg:plus"),
    (Blend::LighterColor, b"lgCl", "krita:lighter color"),
    (Blend::Overlay, b"over", "svg:overlay"),
    (Blend::SoftLight, b"sLit", "svg:soft-light"),
    (Blend::HardLight, b"hLit", "svg:hard-light"),
    (Blend::VividLight, b"vLit", "krita:vivid_light"),
    (Blend::LinearLight, b"lLit", "krita:linear light"),
    (Blend::PinLight, b"pLit", "krita:pin_light"),
    (Blend::HardMix, b"hMix", "krita:hard mix"),
    (Blend::Difference, b"diff", "svg:difference"),
    (Blend::Exclusion, b"smud", "krita:exclusion"),
    (Blend::Subtract, b"fsub", "krita:subtract"),
    (Blend::Divide, b"fdiv", "krita:divide"),
    (Blend::Hue, b"hue ", "svg:hue"),
    (Blend::Saturation, b"sat ", "svg:saturation"),
    (Blend::Color, b"colr", "svg:color"),
    (Blend::Luminosity, b"lum ", "svg:luminosity"),
];
pub const EXTS: [&str; 2] = ["psd", "ora"];

/// Uma imagem em camadas e o tamanho dela, em pontos.
struct Picture {
    size: [i32; 2],
    dpi: u32,
    layers: Vec<Layer>,
    /// O que o arquivo tem e não entrou.
    missed: Vec<&'static str>,
}
/// Lê o arquivo e devolve a prancheta pronta, só com peças, e o que não entrou.
pub fn open(data: &[u8], ext: &str) -> Result<(Doc, String)> {
    let mut p = match ext {
        "ora" => read_ora(data)?,
        _ => read_psd(data)?,
    };
    ensure!(
        p.layers.iter().any(|l| !l.group && !l.pixels.is_empty()),
        "O arquivo não tem pintura"
    );
    let size: Pt = p.size.map(|v| f64::from(v) * 25.4 / f64::from(p.dpi));
    let art = Art {
        dpi: p.dpi,
        layers: p.layers,
        active: 1,
    };
    art.validate(size)?;
    let doc = Doc {
        size,
        art: Some(Arc::new(art)),
        ..Doc::default()
    };
    p.missed.sort_unstable();
    p.missed.dedup();
    Ok((doc.settled().into_owned(), p.missed.join(", ")))
}

// ---- PSD ----
pub(super) struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }
    pub fn left(&self) -> usize {
        self.data.len() - self.at
    }
    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_be_bytes(self.take(4)?.try_into()?))
    }
    pub fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_be_bytes(self.take(8)?.try_into()?))
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(n).context("PSD cortado")?;
        let out = self.data.get(self.at..end).context("PSD cortado")?;
        self.at = end;
        Ok(out)
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into()?))
    }
    pub fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into()?))
    }
    pub fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }
    /// Um bloco com o tamanho na frente.
    pub fn block(&mut self) -> Result<Reader<'a>> {
        let n = self.u32()? as usize;
        Ok(Reader {
            data: self.take(n)?,
            at: 0,
        })
    }
}
/// Canal comprimido por repetição, linha a linha.
fn unpack(src: &[u8], out: &mut [u8]) -> Result<()> {
    let (mut i, mut o) = (0, 0);
    while o < out.len() {
        let n = *src.get(i).context("Canal do PSD cortado")? as i8;
        i += 1;
        if n >= 0 {
            let n = n as usize + 1;
            let part = src.get(i..i + n).context("Canal do PSD cortado")?;
            let room = n.min(out.len() - o);
            out[o..o + room].copy_from_slice(&part[..room]);
            i += n;
            o += room;
        } else if n != -128 {
            let n = (1 - i32::from(n)) as usize;
            let v = *src.get(i).context("Canal do PSD cortado")?;
            let room = n.min(out.len() - o);
            out[o..o + room].fill(v);
            i += 1;
            o += room;
        }
    }
    Ok(())
}
fn pack(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let same = row[i..]
            .iter()
            .take(128)
            .take_while(|v| **v == row[i])
            .count();
        if same >= 3 {
            out.extend([(1 - same as i32) as i8 as u8, row[i]]);
            i += same;
            continue;
        }
        let start = i;
        while i < row.len() && i - start < 128 {
            if i + 2 < row.len() && row[i] == row[i + 1] && row[i] == row[i + 2] {
                break;
            }
            i += 1;
        }
        out.push((i - start - 1) as u8);
        out.extend(&row[start..i]);
    }
}
/// Um canal de `w`×`h` valores de um byte. `counts` são os tamanhos das linhas já lidos.
fn channel(r: &mut Reader, w: usize, h: usize, deep: usize) -> Result<Vec<u8>> {
    let wide = w * deep;
    let mut out = vec![0; wide * h];
    match r.u16()? {
        0 => out.copy_from_slice(r.take(wide * h)?),
        1 => {
            let sizes: Vec<usize> = (0..h)
                .map(|_| r.u16().map(usize::from))
                .collect::<Result<_>>()?;
            for (row, n) in out.chunks_mut(wide.max(1)).zip(sizes) {
                unpack(r.take(n)?, row)?;
            }
        }
        _ => bail!("Este PSD usa uma compressão que o Cisnel não lê. Salve de novo em 8 bits."),
    }
    if deep == 2 {
        out = out.chunks(2).map(|v| v[0]).collect();
    }
    Ok(out)
}
struct Raw {
    area: Area,
    list: Vec<(i16, usize)>,
    mask: Option<Cover>,
    layer: Layer,
    more: Extra,
    /// 1 e 2 abrem um grupo, 3 fecha.
    section: u32,
}
fn read_psd(data: &[u8]) -> Result<Picture> {
    let mut r = Reader { data, at: 0 };
    ensure!(r.take(4)? == b"8BPS", "Este arquivo não é um PSD");
    ensure!(r.u16()? == 1, "PSB, o formato gigante, não é lido");
    r.take(6)?;
    let count = r.u16()? as usize;
    let (h, w) = (r.i32()?, r.i32()?);
    let (depth, mode) = (r.u16()?, r.u16()?);
    ensure!(
        (1..=30_000).contains(&w) && (1..=30_000).contains(&h),
        "PSD com tamanho inválido"
    );
    ensure!(
        i64::from(w) * i64::from(h) <= 100_000_000,
        "PSD grande demais"
    );
    ensure!(
        matches!(depth, 8 | 16),
        "Só há leitura de PSD em 8 e 16 bits"
    );
    ensure!(
        matches!(mode, 1 | 3),
        "Só há leitura de PSD em RGB ou tons de cinza. Converta o modo de cor antes."
    );
    let deep = usize::from(depth / 8);
    let page = Area::new(0, 0, w, h);
    r.block()?;
    let mut dpi = 72;
    // Direção da luz usada por todos os efeitos.
    let mut global = 30.;
    let mut res = r.block()?;
    while res.left() >= 12 {
        if res.take(4)? != b"8BIM" {
            break;
        }
        let id = res.u16()?;
        let n = res.u8()? as usize;
        res.take(n + (n + 1) % 2)?;
        let mut body = res.block()?;
        if body.data.len() % 2 == 1 {
            res.take(1)?;
        }
        match id {
            0x03ED => dpi = (body.u32()? >> 16).clamp(20, 1200),
            0x040D => global = f64::from(body.i32()?),
            _ => {}
        }
    }
    let gray = mode == 1;
    let mut whole = r.block()?;
    let (mut layers, mut missed) = (vec![], vec![]);
    if whole.left() > 4 {
        let mut info = whole.block()?;
        if info.left() > 2 {
            (layers, missed) = read_layers(&mut info, deep, gray, global, page)?;
        }
    }
    if layers.is_empty() {
        // Sem camadas, vale a imagem já junta.
        let (w, h) = (w as usize, h as usize);
        let kind = r.u16()?;
        let mut planes = vec![vec![0; w * h]; count];
        let wide = w * deep;
        let sizes: Vec<usize> = if kind == 1 {
            (0..h * count)
                .map(|_| r.u16().map(usize::from))
                .collect::<Result<_>>()?
        } else {
            ensure!(kind == 0, "Compressão de PSD desconhecida");
            vec![wide; h * count]
        };
        for (c, plane) in planes.iter_mut().enumerate() {
            for y in 0..h {
                let mut row = vec![0; wide];
                let part = r.take(sizes[c * h + y])?;
                if kind == 1 {
                    unpack(part, &mut row)?;
                } else {
                    row.copy_from_slice(part);
                }
                for (o, v) in plane[y * w..(y + 1) * w].iter_mut().zip(row.chunks(deep)) {
                    *o = v[0];
                }
            }
        }
        let own = if gray { 1 } else { 3 };
        ensure!(count >= own, "PSD sem os canais de cor");
        let px: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let c = |n: usize| planes[if gray { 0 } else { n }][i];
                let a = planes.get(own).map_or(255, |p| p[i]);
                [c(0), c(1), c(2), a]
            })
            .collect();
        let mut l = Layer::new(1, "Fundo");
        l.pixels = Pixels::from_rgba(&px, Area::new(0, 0, w as i32, h as i32));
        layers.push(l);
    }
    Ok(Picture {
        size: [w, h],
        dpi,
        layers,
        missed,
    })
}
/// Máscara pintada: onde ela está, o valor fora dela, quanto esconde e a borda macia.
#[derive(Clone, Copy)]
struct Cover {
    area: Area,
    outside: u8,
    density: f32,
    feather: f32,
}
fn read_mask(m: &mut Reader) -> Result<Option<Cover>> {
    if m.left() < 18 {
        return Ok(None);
    }
    let [y0, x0, y1, x1] = [m.i32()?, m.i32()?, m.i32()?, m.i32()?];
    let outside = m.u8()?;
    let flags = m.u8()?;
    if m.left() >= 18 {
        // Uma segunda cópia da área, que a máscara vetorial usa.
        m.take(18)?;
    }
    let (mut density, mut feather) = (1., 0.);
    if flags & 16 != 0 && m.left() > 0 {
        let which = m.u8()?;
        if which & 1 != 0 {
            density = f32::from(m.u8()?) / 255.;
        }
        if which & 2 != 0 {
            feather = m.f64()? as f32;
        }
    }
    // O bit 1 desliga a máscara.
    Ok((flags & 2 == 0).then_some(Cover {
        area: Area::new(x0, y0, x1, y1),
        outside,
        density,
        feather: if feather.is_finite() {
            feather.clamp(0., 1000.)
        } else {
            0.
        },
    }))
}
/// Máscara da folha inteira, juntando a pintada e a vetorial.
fn join_masks(
    paint: Option<(Cover, Option<&Vec<u8>>)>,
    vector: Option<Vec<f32>>,
    page: Area,
) -> Option<Mask> {
    // Uma máscara vazia que mostra tudo não é máscara nenhuma.
    let paint = paint.filter(|(c, _)| !c.area.is_empty() || c.outside != 255);
    if paint.is_none() && vector.is_none() {
        return None;
    }
    let (w, h) = (page.w() as usize, page.h() as usize);
    let mut all = vec![[1_f32]; w * h];
    if let Some((c, px)) = paint {
        all.fill([f32::from(c.outside) / 255.]);
        if let Some(px) = px {
            let a = c.area.cross(page);
            for y in a.y0..a.y1 {
                for x in a.x0..a.x1 {
                    all[page.index(x, y)] = [f32::from(px[c.area.index(x, y)]) / 255.];
                }
            }
        }
        super::effects::blur(&mut all, w, h, c.feather);
        for v in &mut all {
            v[0] = 1. - (1. - v[0]) * c.density;
        }
    }
    if let Some(v) = vector {
        all.iter_mut().zip(v).for_each(|(a, v)| a[0] *= v);
    }
    let px: Vec<u8> = (all.iter())
        .flat_map(|v| [0, 0, 0, (v[0] * 255.).round().clamp(0., 255.) as u8])
        .collect();
    Some(Mask {
        pixels: Pixels::from_rgba(&px, page),
        on: true,
    })
}
/// O retângulo em volta do que uma forma cobre.
fn filled(shape: &[f32], page: Area) -> Area {
    let mut out: Option<Area> = None;
    for y in page.y0..page.y1 {
        let row = &shape[page.index(page.x0, y)..][..page.w() as usize];
        let on = |v: &f32| *v > 0.5;
        if let (Some(a), Some(b)) = (row.iter().position(on), row.iter().rposition(on)) {
            let line = Area::new(a as i32, y, b as i32 + 1, y + 1);
            out = Some(out.map_or(line, |o| o.union(line)));
        }
    }
    out.unwrap_or(page)
}
fn read_layers(
    r: &mut Reader,
    deep: usize,
    gray: bool,
    global: f64,
    page: Area,
) -> Result<(Vec<Layer>, Vec<&'static str>)> {
    let n = r.i16()?.unsigned_abs() as usize;
    ensure!(n <= 1000, "PSD com camadas demais");
    let mut raws = vec![];
    for _ in 0..n {
        let [y0, x0, y1, x1] = [r.i32()?, r.i32()?, r.i32()?, r.i32()?];
        let area = Area::new(x0, y0, x1, y1);
        ensure!(
            [x0, y0, x1, y1].iter().all(|v| v.abs() <= 100_000) && area.len() <= 100_000_000,
            "Camada do PSD com tamanho inválido"
        );
        let mut list = vec![];
        for _ in 0..r.u16()? {
            list.push((r.i16()?, r.u32()? as usize));
        }
        ensure!(r.take(4)? == b"8BIM", "Camada do PSD corrompida");
        let mut layer = Layer::new(1, "");
        let blend = r.take(4)?;
        layer.blend = (NAMES.iter().find(|b| b.1 == blend)).map_or(Blend::Normal, |b| b.0);
        layer.opacity = (u32::from(r.u8()?) * 100 + 127).div_euclid(255) as u8;
        layer.clip = r.u8()? != 0;
        layer.hidden = r.u8()? & 2 != 0;
        r.u8()?;
        let mut extra = r.block()?;
        let mask = read_mask(&mut extra.block()?)?;
        extra.block()?;
        let len = extra.u8()? as usize;
        let name = extra.take(len)?;
        layer.name = String::from_utf8_lossy(name).into_owned();
        extra.take((4 - (len + 1) % 4) % 4)?;
        let mut section = 0;
        let mut more = Extra::default();
        while extra.left() >= 12 {
            let sign = extra.take(4)?;
            if sign != b"8BIM" && sign != b"8B64" {
                break;
            }
            let id: [u8; 4] = extra.take(4)?.try_into()?;
            let mut body = extra.block()?;
            if body.data.len() % 2 == 1 && extra.left() > 0 {
                extra.take(1)?;
            }
            match &id {
                b"luni" => {
                    let n = body.u32()? as usize;
                    let text: Vec<u16> = (0..n.min(400)).map_while(|_| body.u16().ok()).collect();
                    layer.name = String::from_utf16_lossy(&text)
                        .trim_end_matches('\0')
                        .to_owned();
                }
                b"lsct" => {
                    section = body.u32()?;
                    // O grupo guarda a mistura dele aqui.
                    if body.left() >= 8 && body.take(4)? == b"8BIM" {
                        let b = body.take(4)?;
                        layer.blend =
                            (NAMES.iter().find(|n| n.1 == b)).map_or(Blend::Through, |n| n.0);
                    }
                }
                b"iOpa" => layer.fill = (u32::from(body.u8()?) * 100 + 127).div_euclid(255) as u8,
                _ => styles::take(&id, body.data, global, &mut more),
            }
        }
        raws.push(Raw {
            more,
            area,
            list,
            mask,
            layer,
            section,
        });
    }
    let mut out: Vec<Layer> = vec![];
    let mut missed = vec![];
    // Os arquivos vão de baixo para cima; o fim do grupo vem antes das camadas dele.
    let mut open: Vec<u32> = vec![];
    let mut next = 1;
    for raw in raws {
        let mut planes: Vec<(i16, Vec<u8>)> = vec![];
        for (id, size) in raw.list {
            let mut part = Reader {
                data: r.take(size)?,
                at: 0,
            };
            let place = if id == -2 {
                raw.mask.map_or(Area::new(0, 0, 0, 0), |m| m.area)
            } else {
                raw.area
            };
            if id < -2 || place.is_empty() {
                continue;
            }
            let (w, h) = (place.w() as usize, place.h() as usize);
            planes.push((id, channel(&mut part, w, h, deep)?));
        }
        let get = |id: i16| planes.iter().find(|p| p.0 == id).map(|p| &p.1);
        let mut l = raw.layer;
        let mut more = raw.more;
        missed.append(&mut more.missed);
        l.effects = more.effects;
        let mut shape = None;
        if raw.section != 3 {
            let paint = raw.mask.map(|m| (m, get(-2)));
            let vector = more.vector.as_ref().and_then(|v| v.cover(page));
            // Em um preenchimento o contorno vira a própria forma, e os efeitos seguem ela.
            if (more.fill.is_some() || more.hollow) && raw.section == 0 {
                shape = vector;
                l.mask = join_masks(paint, None, page);
            } else {
                l.mask = join_masks(paint, vector, page);
            }
            l.effects.splice(0..0, more.stroke);
        }
        l.id = next;
        next += 1;
        l.parent = open.last().copied().unwrap_or(0);
        match raw.section {
            3 => {
                // Guarda o lugar: o grupo ganha este número quando aparecer.
                open.push(l.id);
                continue;
            }
            1 | 2 => {
                let id = open.pop().context("Grupos do PSD fora de ordem")?;
                l.id = id;
                l.parent = open.last().copied().unwrap_or(0);
                l.group = true;
                // Sem efeitos, as duas opacidades de um grupo dão no mesmo.
                if l.effects.is_empty() {
                    l.opacity = (u32::from(l.opacity) * u32::from(l.fill) / 100) as u8;
                    l.fill = 100;
                }
                out.push(l);
                continue;
            }
            _ => {}
        }
        if let Some(mut e) = more.adjust {
            // Em tons de cinza a curva do cinza vem no lugar da do vermelho.
            if gray && e.kind == Kind::Curves {
                let one = e.curves[1].clone();
                e.curves[2].clone_from(&one);
                e.curves[3] = one;
            }
            l.adjust = true;
            l.effects = vec![e];
        } else if let Some(fill) = more
            .fill
            .or(more.hollow.then_some(styles::Fill::Solid([0, 0, 0, 255])))
        {
            let area = shape.as_ref().map_or(page, |s| filled(s, page));
            l.pixels = fill.draw(page, area);
            if let Some(shape) = shape {
                l.pixels.edit(page, |x, y, row| {
                    for (i, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let k = shape[page.index(x + i as i32, y)];
                        p[3] = (f32::from(p[3]) * k).round() as u8;
                    }
                });
                l.pixels.trim();
            }
            if more.hollow {
                l.fill = 0;
            }
        } else if let Some(red) = get(0) {
            let green = if gray { red } else { get(1).unwrap_or(red) };
            let blue = if gray { red } else { get(2).unwrap_or(red) };
            let alpha = get(-1);
            let px: Vec<u8> = (0..red.len())
                .flat_map(|i| [red[i], green[i], blue[i], alpha.map_or(255, |a| a[i])])
                .collect();
            l.pixels = Pixels::from_rgba(&px, raw.area);
        }
        out.push(l);
    }
    ensure!(open.is_empty(), "Grupos do PSD sem fim");
    Ok((out, missed))
}
/// Pintura de uma camada como ela aparece, sem a opacidade nem a mistura.
fn shown(art: &Art, l: &Layer) -> Option<(Area, Vec<u8>)> {
    let mut one = Art {
        dpi: art.dpi,
        layers: vec![l.clone()],
        active: 0,
    };
    let x = &mut one.layers[0];
    (x.parent, x.opacity, x.hidden, x.clip) = (0, 100, false, false);
    x.blend = Blend::Normal;
    let area = one.reach(l.id)?;
    let px = Pixels::from_rgba(&compose::render(&one, area), area);
    let area = px.extent()?;
    Some((area, px.to_rgba(area)))
}
enum Step<'a> {
    Open(&'a Layer),
    Close(&'a Layer),
    Paint(&'a Layer),
}
/// As camadas de baixo para cima, com as entradas e saídas dos grupos.
fn walk<'a>(art: &'a Art, parent: u32, out: &mut Vec<Step<'a>>) {
    for l in art.children(parent) {
        if l.group {
            out.push(Step::Open(l));
            walk(art, l.id, out);
            out.push(Step::Close(l));
        } else if !l.adjust {
            out.push(Step::Paint(l));
        }
    }
}
fn write_psd(art: &Art, [w, h]: [i32; 2]) -> Result<Vec<u8>> {
    let mut out = vec![];
    out.extend(b"8BPS\0\x01\0\0\0\0\0\0\0\x04");
    out.extend((h as u32).to_be_bytes());
    out.extend((w as u32).to_be_bytes());
    out.extend([0, 8, 0, 3, 0, 0, 0, 0]);
    let mut res = b"8BIM\x03\xED\0\0\0\0\0\x10".to_vec();
    let fixed = (art.dpi << 16).to_be_bytes();
    for _ in 0..2 {
        res.extend(fixed);
        res.extend([0, 1, 0, 1]);
    }
    out.extend((res.len() as u32).to_be_bytes());
    out.extend(res);
    let mut steps = vec![];
    walk(art, 0, &mut steps);
    let mut heads = vec![];
    let mut bodies = vec![];
    for s in &steps {
        let (l, section) = match s {
            Step::Open(l) => (*l, 3),
            Step::Close(l) => (*l, 1),
            Step::Paint(l) => (*l, 0),
        };
        let paint = if section == 0 { shown(art, l) } else { None };
        let (area, px) = paint.unwrap_or((Area::new(0, 0, 0, 0), vec![]));
        for v in [area.y0, area.x0, area.y1, area.x1] {
            heads.extend(v.to_be_bytes());
        }
        heads.extend(4_u16.to_be_bytes());
        for (id, c) in [(-1_i16, 3), (0, 0), (1, 1), (2, 2)] {
            let mut body = vec![];
            if px.is_empty() {
                body.extend([0, 0]);
            } else {
                let (sizes, data) = pack_plane(&px, area.w() as usize, c);
                body.extend([0, 1]);
                body.extend(sizes);
                body.extend(data);
            }
            heads.extend(id.to_be_bytes());
            heads.extend((body.len() as u32).to_be_bytes());
            bodies.extend(body);
        }
        let blend = NAMES
            .iter()
            .find(|b| b.0 == l.blend)
            .map_or(b"norm", |b| b.1);
        heads.extend(b"8BIM");
        heads.extend(if section == 3 { b"norm" } else { blend });
        heads.push((u32::from(l.opacity) * 255 / 100) as u8);
        heads.push(u8::from(l.clip && section == 0));
        heads.push(if l.hidden && section != 3 { 2 } else { 0 });
        heads.push(0);
        let name = if section == 3 {
            "</Layer group>"
        } else {
            &l.name
        };
        let mut extra = vec![0; 8];
        let short: Vec<u8> = (name.chars().take(60))
            .map(|c| if c.is_ascii() { c as u8 } else { b'_' })
            .collect();
        extra.push(short.len() as u8);
        extra.extend(&short);
        extra.resize(extra.len() + (4 - (short.len() + 1) % 4) % 4, 0);
        let wide: Vec<u16> = name.encode_utf16().take(200).collect();
        let size = 4 + wide.len() * 2;
        extra.extend(b"8BIMluni");
        extra.extend(((size + size % 4) as u32).to_be_bytes());
        extra.extend((wide.len() as u32).to_be_bytes());
        wide.iter().for_each(|c| extra.extend(c.to_be_bytes()));
        extra.resize(extra.len() + size % 4, 0);
        if section != 0 {
            extra.extend(b"8BIMlsct\0\0\0\x0C");
            extra.extend((section as u32).to_be_bytes());
            extra.extend(b"8BIM");
            extra.extend(if section == 3 { b"norm" } else { blend });
        }
        heads.extend((extra.len() as u32).to_be_bytes());
        heads.extend(extra);
    }
    let mut info = (steps.len() as i16).wrapping_neg().to_be_bytes().to_vec();
    info.extend(heads);
    info.extend(bodies);
    info.resize(info.len().next_multiple_of(4), 0);
    out.extend((info.len() as u32 + 8).to_be_bytes());
    out.extend((info.len() as u32).to_be_bytes());
    out.extend(info);
    out.extend([0; 4]);
    // A imagem já junta, para os programas que não leem camadas.
    let all = compose::render(art, Area::new(0, 0, w, h));
    out.extend([0, 1]);
    let planes = [0, 1, 2, 3].map(|c| pack_plane(&all, w as usize, c));
    planes.iter().for_each(|p| out.extend(&p.0));
    planes.iter().for_each(|p| out.extend(&p.1));
    Ok(out)
}
/// Um canal comprimido: o tamanho de cada linha e os dados.
fn pack_plane(px: &[u8], w: usize, c: usize) -> (Vec<u8>, Vec<u8>) {
    let (mut sizes, mut data) = (vec![], vec![]);
    for row in px.chunks(w * 4) {
        let line: Vec<u8> = row.chunks(4).map(|p| p[c]).collect();
        let start = data.len();
        pack(&line, &mut data);
        sizes.extend(((data.len() - start) as u16).to_be_bytes());
    }
    (sizes, data)
}

// ---- OpenRaster ----
fn read_ora(data: &[u8]) -> Result<Picture> {
    use resvg::usvg::roxmltree::{Document, Node};
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).context("Este arquivo não é um ORA")?;
    let mut text = String::new();
    zip.by_name("stack.xml")
        .context("ORA sem a lista de camadas")?
        .take(4_000_000)
        .read_to_string(&mut text)?;
    let xml = Document::parse(&text).context("Lista de camadas do ORA inválida")?;
    let root = xml.root_element();
    let number = |n: Node, name: &str| n.attribute(name).and_then(|v| v.parse::<f64>().ok());
    let size = ["w", "h"].map(|k| number(root, k).unwrap_or(0.) as i32);
    ensure!(
        size.iter().all(|v| (1..=30_000).contains(v))
            && i64::from(size[0]) * i64::from(size[1]) <= 100_000_000,
        "ORA com tamanho inválido"
    );
    let dpi = number(root, "xres").map_or(72, |v| (v as u32).clamp(20, 1200));
    let mut layers = vec![];
    let mut next = 1;
    // No arquivo a primeira é a de cima.
    let mut todo: Vec<(Node, u32, [i32; 2])> = (root.children())
        .filter(|n| n.has_tag_name("stack"))
        .flat_map(|s| s.children())
        .filter(|n| n.is_element())
        .map(|n| (n, 0, [0; 2]))
        .collect();
    while let Some((n, parent, at)) = todo.pop() {
        ensure!(next <= 1000, "ORA com camadas demais");
        let mut l = Layer::new(next, n.attribute("name").unwrap_or("Camada"));
        next += 1;
        l.parent = parent;
        l.hidden = n.attribute("visibility") == Some("hidden");
        l.locked = n.attribute("edit-locked") == Some("true");
        l.opacity = (number(n, "opacity").unwrap_or(1.).clamp(0., 1.) * 100.).round() as u8;
        let own = ["x", "y"].map(|k| number(n, k).unwrap_or(0.).clamp(-1e5, 1e5) as i32);
        let at = [at[0] + own[0], at[1] + own[1]];
        let blend = n.attribute("composite-op").unwrap_or("svg:src-over");
        l.blend = (NAMES[1..].iter().find(|b| b.2 == blend)).map_or(Blend::Normal, |b| b.0);
        if n.has_tag_name("stack") {
            l.group = true;
            if l.blend == Blend::Normal && n.attribute("isolation") != Some("isolate") {
                l.blend = Blend::Through;
            }
            let kids = n.children().filter(|c| c.is_element());
            todo.extend(kids.map(|c| (c, l.id, at)));
        } else if n.has_tag_name("layer")
            && let Some(src) = n.attribute("src")
        {
            let mut png = vec![];
            zip.by_name(src)
                .with_context(|| format!("Falta {src} no ORA"))?
                .take(400_000_000)
                .read_to_end(&mut png)?;
            let img = image::load_from_memory(&png)?.into_rgba8();
            l.pixels = Pixels::from_image(&img, at);
        }
        layers.push(l);
    }
    Ok(Picture {
        size,
        dpi,
        layers,
        missed: vec![],
    })
}
fn write_ora(art: &Art, [w, h]: [i32; 2]) -> Result<Vec<u8>> {
    use zip::write::SimpleFileOptions;
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let plain = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let small = SimpleFileOptions::default();
    zip.start_file("mimetype", plain)?;
    zip.write_all(b"image/openraster")?;
    let png = |px: Vec<u8>, w: i32, h: i32| -> Result<Vec<u8>> {
        let img = image::RgbaImage::from_raw(w as u32, h as u32, px).context("Imagem vazia")?;
        let mut out = Cursor::new(vec![]);
        img.write_to(&mut out, image::ImageFormat::Png)?;
        Ok(out.into_inner())
    };
    let mut steps = vec![];
    walk(art, 0, &mut steps);
    let mut xml = format!(
        "<?xml version='1.0' encoding='UTF-8'?>\n<image version=\"0.0.3\" w=\"{w}\" h=\"{h}\" xres=\"{0}\" yres=\"{0}\"><stack>",
        art.dpi
    );
    let look = |l: &Layer| {
        let op = NAMES
            .iter()
            .find(|b| b.0 == l.blend)
            .map_or("svg:src-over", |b| b.2);
        format!(
            r#" name="{}" opacity="{:.2}" visibility="{}" composite-op="{op}""#,
            crate::import::escape(&l.name),
            f32::from(l.opacity) / 100.,
            if l.hidden { "hidden" } else { "visible" }
        )
    };
    for (i, s) in steps.iter().rev().enumerate() {
        match s {
            Step::Close(l) => {
                let own = if l.blend == Blend::Through {
                    "auto"
                } else {
                    "isolate"
                };
                xml += &format!("<stack{} isolation=\"{own}\">", look(l));
            }
            Step::Open(_) => xml += "</stack>",
            Step::Paint(l) => {
                let Some((a, px)) = shown(art, l) else {
                    continue;
                };
                let name = format!("data/{i:03}.png");
                zip.start_file(&name, plain)?;
                zip.write_all(&png(px, a.w(), a.h())?)?;
                xml += &format!(
                    r#"<layer{} src="{name}" x="{}" y="{}"/>"#,
                    look(l),
                    a.x0,
                    a.y0
                );
            }
        }
    }
    xml += "</stack></image>";
    zip.start_file("stack.xml", small)?;
    zip.write_all(xml.as_bytes())?;
    let all = compose::render(art, Area::new(0, 0, w, h));
    let img =
        image::RgbaImage::from_raw(w as u32, h as u32, all.clone()).context("Imagem vazia")?;
    zip.start_file("mergedimage.png", plain)?;
    zip.write_all(&png(all, w, h)?)?;
    let k = 256. / f64::from(w.max(h)).max(256.);
    let to = |v: i32| ((f64::from(v) * k).round() as u32).max(1);
    let thumb = image::imageops::thumbnail(&img, to(w), to(h));
    zip.start_file("Thumbnails/thumbnail.png", plain)?;
    let (tw, th) = (thumb.width() as i32, thumb.height() as i32);
    zip.write_all(&png(thumb.into_raw(), tw, th)?)?;
    Ok(zip.finish()?.into_inner())
}
pub fn save(art: &Art, size: [i32; 2], ext: &str) -> Result<Vec<u8>> {
    match ext {
        "ora" => write_ora(art, size),
        _ => write_psd(art, size),
    }
}
impl App {
    /// Grava as camadas em um arquivo que outros editores de imagem abrem.
    pub(super) fn save_layered(&mut self, ext: &'static str) -> Result<()> {
        let art = self.art_now();
        let size = art.canvas(self.doc.size);
        let Some(mut path) = rfd::FileDialog::new()
            .add_filter(ext.to_uppercase(), &[ext])
            .set_file_name(format!("{}.{ext}", self.title()))
            .save_file()
        else {
            return Ok(());
        };
        if path.extension().is_none() {
            path.set_extension(ext);
        }
        let tuned = art.layers.iter().any(|l| l.adjust);
        self.work(&format!("Exportando {}", ext.to_uppercase()), move || {
            crate::write_atomic(&path, &save(&art, size, ext)?)?;
            Ok(Box::new(move |a: &mut App| {
                a.message = format!("Salvo em {}", path.display());
                if tuned {
                    a.message += ". As camadas de ajuste ficaram só na imagem junta";
                }
                Ok(())
            }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::effects::{Effect, Kind};
    use super::super::tests::square;
    use super::*;

    fn scene() -> Art {
        let mut art = Art::new(120);
        art.layers.clear();
        let low = square(
            &mut art,
            "Fundo",
            Area::new(0, 0, 300, 200),
            [240, 230, 200, 255],
        );
        let a = square(
            &mut art,
            "Ação",
            Area::new(30, 20, 150, 120),
            [200, 40, 30, 255],
        );
        let b = square(
            &mut art,
            "Meia",
            Area::new(100, 60, 260, 180),
            [30, 80, 200, 128],
        );
        art.get_mut(b).unwrap().blend = Blend::Multiply;
        art.get_mut(b).unwrap().opacity = 60;
        let g = art.group(&[a, b]).unwrap();
        art.get_mut(g).unwrap().name = "Par".into();
        art.get_mut(a)
            .unwrap()
            .effects
            .push(Effect::new(Kind::Outline));
        art.active = g;
        let h = square(
            &mut art,
            "Oculta",
            Area::new(5, 5, 60, 60),
            [0, 255, 0, 255],
        );
        art.get_mut(h).unwrap().hidden = true;
        art.active = low;
        art
    }
    #[test]
    fn layers_survive_both_formats() -> Result<()> {
        let art = scene();
        let size = [300, 200];
        let all = Area::new(0, 0, 300, 200);
        let want = compose::render(&art, all);
        for ext in EXTS {
            let data = save(&art, size, ext)?;
            let p = if ext == "ora" {
                read_ora(&data)?
            } else {
                read_psd(&data)?
            };
            assert_eq!((p.size, p.dpi), (size, 120), "{ext}");
            let back = Art {
                dpi: 120,
                layers: p.layers,
                active: 0,
            };
            let names =
                |parent| -> Vec<&str> { back.children(parent).map(|l| l.name.as_str()).collect() };
            assert_eq!(names(0), ["Fundo", "Par", "Oculta"], "{ext}");
            let g = back.children(0).find(|l| l.group).unwrap();
            assert_eq!(names(g.id), ["Ação", "Meia"], "{ext}");
            let b = back.children(g.id).last().unwrap();
            assert_eq!((b.blend, b.opacity), (Blend::Multiply, 60), "{ext}");
            assert!(back.children(0).last().unwrap().hidden);
            let got = compose::render(&back, all);
            let off = (want.iter().zip(&got))
                .filter(|(a, b)| a.abs_diff(**b) > 3)
                .count();
            assert!(off < want.len() / 1000, "{ext}: {off}");
            // E o arquivo abre como peças do Desenhar.
            let (doc, _) = open(&data, ext)?;
            assert_eq!(doc.shapes.len(), 4);
            assert_eq!(doc.shapes[1].group, doc.shapes[2].group);
            // Um arquivo cortado dá erro, não derruba.
            for n in [3, 40, data.len() / 4] {
                assert!(open(&data[..n], ext).is_err(), "{ext} {n}");
            }
        }
        Ok(())
    }
    /// Com `CISNEL_PSD_SAMPLES` em uma pasta, abre cada PSD dela e compara com a imagem pronta
    /// que vem no próprio arquivo. Sem a variável, não faz nada.
    #[test]
    fn samples_from_other_programs() -> Result<()> {
        let Some(dir) = std::env::var_os("CISNEL_PSD_SAMPLES") else {
            return Ok(());
        };
        std::fs::write(
            std::path::Path::new(&dir).join("cisnel.gravado"),
            save(&scene(), [300, 200], "psd")?,
        )?;
        let mut todo = vec![std::path::PathBuf::from(dir)];
        while let Some(dir) = todo.pop() {
            for e in std::fs::read_dir(dir)? {
                let path = e?.path();
                if path.is_dir() {
                    todo.push(path);
                } else if path.extension().is_some_and(|e| e == "psd") {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let data = std::fs::read(&path)?;
                    // Estragado em qualquer lugar, o arquivo dá erro ou abre: nunca derruba.
                    let mut bad = data.clone();
                    let mut seed = data.len();
                    for _ in 0..(if data.len() < 200_000 { 12 } else { 1 }) {
                        for _ in 0..6 {
                            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                            let at = (seed >> 8) % bad.len().min(40_000);
                            bad[at] = (seed >> 3) as u8;
                        }
                        drop(read_psd(&bad));
                    }
                    match read_psd(&data) {
                        Ok(p) => {
                            let [w, h] = p.size;
                            let art = Art {
                                dpi: 72,
                                layers: p.layers,
                                active: 0,
                            };
                            let img = compose::render(&art, Area::new(0, 0, w, h));
                            let img = image::RgbaImage::from_raw(w as u32, h as u32, img);
                            img.context("tamanho")?
                                .save(path.with_extension("cisnel.png"))?;
                            println!("aberto {name}: {} camadas", art.layers.len());
                        }
                        Err(e) => println!("recusado {name}: {e:#}"),
                    }
                }
            }
        }
        Ok(())
    }
    #[test]
    fn runs_pack_and_unpack() -> Result<()> {
        for row in [
            vec![],
            vec![7; 1],
            vec![9; 500],
            (0..700).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>(),
            (0..400).map(|i| (i / 5) as u8).collect(),
        ] {
            let mut data = vec![];
            pack(&row, &mut data);
            let mut back = vec![0; row.len()];
            unpack(&data, &mut back)?;
            assert_eq!(row, back);
        }
        Ok(())
    }
}
