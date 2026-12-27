// SPDX-License-Identifier: GPL-3.0-or-later
//! Criar fonte TrueType a partir de desenhos, e consulta de glifos instalados.
use crate::curves::{Contour, Node};
use crate::model::*;
use anyhow::{Context, Result, ensure};
use resvg::usvg::fontdb;
use std::collections::BTreeMap;

const UNITS: f64 = 1000.;

#[derive(Clone, Debug, Default)]
pub struct Font {
    pub name: String,
    /// Desenho e largura extra em mm, na escala da linha de base comum.
    pub glyphs: BTreeMap<char, Shape>,
    pub spacing: f64,
    pub space: f64,
    /// Altura de referência das maiúsculas, em mm. Zero usa a maior peça.
    pub height: f64,
}
/// Associa peças separadas, da esquerda para a direita, às letras digitadas.
pub fn assign(font: &mut Font, shapes: &[Shape], text: &str) -> Result<usize> {
    let letters: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    ensure!(
        !letters.is_empty(),
        "Digite as letras que a seleção representa"
    );
    ensure!(
        shapes.iter().all(|s| s.paths.iter().all(closed)),
        "Use só desenhos fechados"
    );
    // Peças do mesmo grupo formam uma letra, como o pingo do i.
    let mut parts: Vec<(u32, Shape)> = Vec::new();
    for s in shapes {
        match parts.iter_mut().find(|p| s.group != 0 && p.0 == s.group) {
            Some(p) => p.1.append_paths(s.drawn().into_owned()),
            None => parts.push((s.group, s.drawn().into_owned())),
        }
    }
    ensure!(
        parts.len() == letters.len(),
        "A seleção tem {} e o texto tem {}. Agrupe as partes de cada letra.",
        crate::ui::count(parts.len(), "desenho", "desenhos"),
        crate::ui::count(letters.len(), "letra", "letras")
    );
    parts.sort_by(|a, b| a.1.bbox().min[0].total_cmp(&b.1.bbox().min[0]));
    // A linha de base é a mais comum entre as peças, para o p e o g descerem.
    let bottoms: Vec<f64> = parts.iter().map(|p| p.1.bbox().max[1]).collect();
    let tall = parts
        .iter()
        .map(|p| p.1.bbox().size()[1])
        .fold(0., f64::max);
    let base = *bottoms
        .iter()
        .max_by_key(|b| {
            bottoms
                .iter()
                .filter(|v| (*v - *b).abs() < tall * 0.04)
                .count()
        })
        .unwrap();
    for ((_, mut s), c) in parts.into_iter().zip(&letters) {
        let left = s.bbox().min[0];
        s.translate([-left, -base]);
        s.text = None;
        font.glyphs.insert(*c, s);
    }
    Ok(letters.len())
}
fn be16(out: &mut Vec<u8>, v: i32) {
    out.extend((v as u16).to_be_bytes())
}
fn be32(out: &mut Vec<u8>, v: u32) {
    out.extend(v.to_be_bytes())
}
struct Glyph {
    data: Vec<u8>,
    bounds: [i32; 4],
    advance: i32,
    points: usize,
    contours: usize,
}
fn glyph(shape: &Shape, scale: f64, gap: f64) -> Result<Glyph> {
    use geo::{
        Simplify,
        orient::{Direction, Orient},
    };
    // TrueType preenche pelo sentido. A orientação separa furos de contornos.
    let polys = geo::MultiPolygon(shape.polygons().0).orient(Direction::Reversed);
    let mut contours: Vec<Vec<[i32; 2]>> = Vec::new();
    for p in &polys {
        for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
            let mut line: Vec<[i32; 2]> = Vec::new();
            for c in ring.simplify(0.4 / scale).0.iter() {
                let q = [
                    ((c.x * scale) + gap * scale / 2.).round() as i32,
                    (-c.y * scale).round() as i32,
                ];
                if line.last() != Some(&q) {
                    line.push(q);
                }
            }
            if line.first() == line.last() {
                line.pop();
            }
            if line.len() >= 3 {
                contours.push(line);
            }
        }
    }
    let points: usize = contours.iter().map(Vec::len).sum();
    ensure!(points > 0, "Um desenho ficou sem área");
    ensure!(
        points < 20_000,
        "Um desenho tem pontos demais. Simplifique antes."
    );
    let all = || contours.iter().flatten();
    ensure!(
        all().flatten().all(|v| v.abs() < 16_000),
        "Um desenho ficou grande demais para a fonte"
    );
    let bounds = [
        all().map(|p| p[0]).min().unwrap(),
        all().map(|p| p[1]).min().unwrap(),
        all().map(|p| p[0]).max().unwrap(),
        all().map(|p| p[1]).max().unwrap(),
    ];
    let mut data = Vec::new();
    be16(&mut data, contours.len() as i32);
    for v in bounds {
        be16(&mut data, v);
    }
    let mut end = -1;
    for c in &contours {
        end += c.len() as i32;
        be16(&mut data, end);
    }
    be16(&mut data, 0);
    data.extend(std::iter::repeat_n(1u8, points));
    for axis in 0..2 {
        let mut last = 0;
        for p in all() {
            be16(&mut data, p[axis] - last);
            last = p[axis];
        }
    }
    while data.len() % 4 != 0 {
        data.push(0);
    }
    Ok(Glyph {
        advance: bounds[2] + (gap * scale / 2.).round() as i32,
        data,
        bounds,
        points,
        contours: contours.len(),
    })
}
pub fn build(font: &Font) -> Result<Vec<u8>> {
    let name = font.name.trim();
    ensure!(
        !name.is_empty() && name.chars().count() <= 60,
        "Dê um nome de até 60 letras à fonte"
    );
    ensure!(!font.glyphs.is_empty(), "Adicione pelo menos uma letra");
    ensure!(
        font.glyphs.keys().all(|c| (*c as u32) < 0xFFFF),
        "Um caractere não cabe nesta fonte"
    );
    let height = if font.height > 0. {
        font.height
    } else {
        font.glyphs
            .values()
            .map(|s| -s.bbox().min[1])
            .fold(0., f64::max)
    };
    ensure!(height > 0.1, "Desenhos sem altura acima da linha de base");
    let scale = 700. / height;
    let empty = |advance: f64| Glyph {
        data: vec![],
        bounds: [0; 4],
        advance: advance.round() as i32,
        points: 0,
        contours: 0,
    };
    let space = if font.space > 0. {
        font.space * scale
    } else {
        300.
    };
    let mut chars: Vec<(char, Glyph)> = vec![(' ', empty(space))];
    for (c, s) in &font.glyphs {
        chars.push((
            *c,
            glyph(s, scale, font.spacing).with_context(|| format!("Letra “{c}”"))?,
        ));
    }
    // Sem maiúsculas ou minúsculas próprias, reutiliza o outro desenho.
    chars.sort_by_key(|c| c.0);
    let mut cmap: BTreeMap<u32, u16> = chars
        .iter()
        .enumerate()
        .map(|(i, (c, _))| (*c as u32, i as u16 + 1))
        .collect();
    for (c, _) in &chars {
        for other in c.to_uppercase().chain(c.to_lowercase()) {
            let id = cmap[&(*c as u32)];
            if (other as u32) < 0xFFFF {
                cmap.entry(other as u32).or_insert(id);
            }
        }
    }
    let mut glyphs = vec![empty(500.)];
    glyphs.extend(chars.into_iter().map(|c| c.1));
    let n = glyphs.len();
    let edge = |i: usize, max: bool| {
        let it = glyphs.iter().filter(|g| g.points > 0).map(|g| g.bounds[i]);
        if max { it.max() } else { it.min() }.unwrap_or(0)
    };
    let (x0, y0, x1, y1) = (edge(0, false), edge(1, false), edge(2, true), edge(3, true));
    let (ascent, descent) = (y1.max(800), y0.min(-200));

    let mut head = Vec::new();
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0);
    be32(&mut head, 0x5F0F_3CF5);
    be16(&mut head, 0b1011);
    be16(&mut head, UNITS as i32);
    head.extend([0; 16]);
    for v in [x0, y0, x1, y1, 0, 8, 2, 1, 0] {
        be16(&mut head, v);
    }
    let mut hhea = Vec::new();
    be32(&mut hhea, 0x0001_0000);
    let advance = glyphs.iter().map(|g| g.advance).max().unwrap();
    for v in [
        ascent, descent, 0, advance, x0, 0, x1, 1, 0, 0, 0, 0, 0, 0, 0, n as i32,
    ] {
        be16(&mut hhea, v);
    }
    let mut maxp = Vec::new();
    be32(&mut maxp, 0x0001_0000);
    let most = |f: fn(&Glyph) -> usize| glyphs.iter().map(f).max().unwrap() as i32;
    for v in [
        n as i32,
        most(|g| g.points),
        most(|g| g.contours),
        0,
        0,
        2,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        be16(&mut maxp, v);
    }
    let (mut hmtx, mut loca, mut glyf) = (Vec::new(), Vec::new(), Vec::new());
    for g in &glyphs {
        be16(&mut hmtx, g.advance.max(0));
        be16(&mut hmtx, g.bounds[0]);
        be32(&mut loca, glyf.len() as u32);
        glyf.extend(&g.data);
    }
    be32(&mut loca, glyf.len() as u32);
    // Formato 4, um segmento por caractere e o final obrigatório.
    let count = cmap.len() + 1;
    let search = 2 * (1usize << count.ilog2());
    let mut table = Vec::new();
    for v in [
        4,
        16 + 8 * count,
        0,
        count * 2,
        search,
        count.ilog2() as usize,
        count * 2 - search,
    ] {
        be16(&mut table, v as i32);
    }
    let codes: Vec<(u32, u32)> = cmap
        .iter()
        .map(|(&c, &g)| (c, u32::from(g)))
        .chain([(0xFFFF, 0)])
        .collect();
    codes.iter().for_each(|c| be16(&mut table, c.0 as i32));
    be16(&mut table, 0);
    codes.iter().for_each(|c| be16(&mut table, c.0 as i32));
    codes.iter().for_each(|c| {
        be16(
            &mut table,
            if c.0 == 0xFFFF {
                1
            } else {
                c.1 as i32 - c.0 as i32
            },
        )
    });
    codes.iter().for_each(|_| be16(&mut table, 0));
    let mut cmap_table = Vec::new();
    for v in [0, 1, 3, 1, 0, 12] {
        be16(&mut cmap_table, v);
    }
    cmap_table.extend(table);

    let post_name: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let post_name = if post_name.is_empty() {
        "Fonte".to_owned()
    } else {
        post_name
    };
    let entries = [
        (1, name.to_owned()),
        (2, "Regular".into()),
        (3, format!("Cisnel:{name}")),
        (4, name.to_owned()),
        (5, "Version 1.0".into()),
        (6, post_name),
    ];
    let (mut names, mut strings) = (Vec::new(), Vec::new());
    for v in [0, entries.len() as i32, 6 + 12 * entries.len() as i32] {
        be16(&mut names, v);
    }
    for (id, text) in &entries {
        let raw: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3, 1, 0x409, *id, raw.len() as i32, strings.len() as i32] {
            be16(&mut names, v);
        }
        strings.extend(raw);
    }
    names.extend(strings);
    let mut post = Vec::new();
    be32(&mut post, 0x0003_0000);
    be32(&mut post, 0);
    be16(&mut post, -100);
    be16(&mut post, 50);
    post.extend([0; 20]);
    let mut os2 = Vec::new();
    let average = glyphs.iter().map(|g| g.advance).sum::<i32>() / n as i32;
    for v in [
        4, average, 400, 5, 0, 650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0,
    ] {
        be16(&mut os2, v);
    }
    os2.extend([0; 10]);
    for v in [3u32, 0, 0, 0] {
        be32(&mut os2, v);
    }
    os2.extend(b"SRST");
    let first = *cmap.keys().next().unwrap() as i32;
    let last = *cmap.keys().last().unwrap() as i32;
    for v in [0x40, first, last, ascent, descent, 0, ascent, -descent] {
        be16(&mut os2, v);
    }
    be32(&mut os2, 1);
    be32(&mut os2, 0);
    for v in [500, 700, 0, 32, 1] {
        be16(&mut os2, v);
    }

    let tables: [(&[u8; 4], Vec<u8>); 10] = [
        (b"OS/2", os2),
        (b"cmap", cmap_table),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
        (b"name", names),
        (b"post", post),
    ];
    let sum = |data: &[u8]| {
        data.chunks(4).fold(0u32, |a, c| {
            let mut w = [0; 4];
            w[..c.len()].copy_from_slice(c);
            a.wrapping_add(u32::from_be_bytes(w))
        })
    };
    let mut out = Vec::new();
    be32(&mut out, 0x0001_0000);
    for v in [10, 128, 3, 32] {
        be16(&mut out, v);
    }
    let mut offset = 12 + 16 * tables.len();
    let mut adjust = 0;
    for (tag, data) in &tables {
        out.extend(*tag);
        be32(&mut out, sum(data));
        be32(&mut out, offset as u32);
        be32(&mut out, data.len() as u32);
        if *tag == b"head" {
            adjust = offset + 8;
        }
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let check = 0xB1B0_AFBAu32.wrapping_sub(sum(&out));
    out[adjust..adjust + 4].copy_from_slice(&check.to_be_bytes());
    Ok(out)
}

fn face(db: &fontdb::Database, family: &str) -> Option<fontdb::ID> {
    db.query(&fontdb::Query {
        families: &[fontdb::Family::Name(family)],
        ..Default::default()
    })
}
/// Caracteres da fonte, em ordem de código.
pub fn characters(db: &fontdb::Database, family: &str) -> Vec<char> {
    let Some(id) = face(db, family) else {
        return vec![];
    };
    db.with_face_data(id, |data, index| {
        let mut set = std::collections::BTreeSet::new();
        if let Ok(face) = ttf_parser::Face::parse(data, index)
            && let Some(cmap) = face.tables().cmap
        {
            for t in cmap.subtables.into_iter().filter(|t| t.is_unicode()) {
                t.codepoints(|c| {
                    if let Some(c) = char::from_u32(c)
                        && !c.is_control()
                        && !c.is_whitespace()
                        && t.glyph_index(c as u32).is_some_and(|g| g.0 != 0)
                    {
                        set.insert(c);
                    }
                });
            }
        }
        set.into_iter().collect()
    })
    .unwrap_or_default()
}
struct Pen {
    curves: Vec<Contour>,
    height: f64,
}
impl Pen {
    fn at(&self, x: f32, y: f32) -> Pt {
        [f64::from(x) / self.height, -f64::from(y) / self.height]
    }
    fn last(&mut self) -> Option<&mut Node> {
        self.curves.last_mut()?.nodes.last_mut()
    }
}
impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.curves.push(Contour {
            nodes: vec![Node::corner(p)],
            closed: false,
        });
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        if let Some(c) = self.curves.last_mut() {
            c.nodes.push(Node::corner(p));
        }
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (self.at(x1, y1), self.at(x, y));
        let Some(from) = self.last().map(|n| n.point) else {
            return;
        };
        let mix = |a: Pt| -> Pt { std::array::from_fn(|i| a[i] + (c[i] - a[i]) * 2. / 3.) };
        self.last().unwrap().outgoing = Some(mix(from));
        self.curves.last_mut().unwrap().nodes.push(Node {
            point: p,
            incoming: Some(mix(p)),
            outgoing: None,
            look: 0,
        });
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        if let Some(n) = self.last() {
            n.outgoing = Some(a);
            self.curves.last_mut().unwrap().nodes.push(Node {
                point: p,
                incoming: Some(b),
                outgoing: None,
                look: 0,
            });
        }
    }
    fn close(&mut self) {
        if let Some(c) = self.curves.last_mut() {
            if c.nodes.len() > 1 && distance(c.nodes[0].point, c.nodes.last().unwrap().point) < 1e-9
            {
                c.nodes[0].incoming = c.nodes.pop().unwrap().incoming;
            }
            c.closed = true;
        }
    }
}
/// Contornos com altura de corpo igual a 1 e base em zero.
pub fn outline(db: &fontdb::Database, family: &str, c: char) -> Option<Vec<Contour>> {
    let id = face(db, family)?;
    db.with_face_data(id, |data, index| {
        let face = ttf_parser::Face::parse(data, index).ok()?;
        let mut pen = Pen {
            curves: vec![],
            height: f64::from(face.units_per_em()),
        };
        face.outline_glyph(face.glyph_index(c)?, &mut pen)?;
        pen.curves.retain(|c| c.can_close());
        Some(pen.curves)
    })?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
        Shape::new(
            "L",
            vec![Bounds::between([x, y], [x + w, y + h]).rect()],
            INK,
        )
    }
    #[test]
    fn font_from_shapes_opens_and_keeps_proportions() -> Result<()> {
        let mut ring = rect(30., 10., 20., 20.);
        ring.append_paths(rect(35., 15., 10., 10.));
        let mut dot = rect(60., 10., 4., 4.);
        let mut stem = rect(60., 16., 4., 14.);
        dot.group = 3;
        stem.group = 3;
        // O “g” desce 6 mm abaixo da linha de base.
        let art = vec![
            dot,
            rect(10., 10., 15., 20.),
            stem,
            ring,
            rect(80., 18., 10., 18.),
        ];
        let mut font = Font {
            name: "Prova Única".into(),
            spacing: 2.,
            ..Default::default()
        };
        assert!(assign(&mut font, &art, "AO").is_err());
        assert_eq!(assign(&mut font, &art, "A O i g")?, 4);
        let bytes = build(&font)?;
        if let Ok(path) = std::env::var("CISNEL_FONT") {
            std::fs::write(path, &bytes)?;
        }
        let mut db = fontdb::Database::new();
        db.load_font_data(bytes);
        assert_eq!(db.faces().next().unwrap().families[0].0, "Prova Única");
        let chars = characters(&db, "Prova Única");
        assert_eq!(chars, ['A', 'G', 'I', 'O', 'a', 'g', 'i', 'o']);
        let size = |c| {
            let curves = outline(&db, "Prova Única", c).unwrap();
            let s = Shape::from_curves("", curves, INK);
            (s.bbox(), s)
        };
        let (a, _) = size('A');
        assert!((a.size()[0] / a.size()[1] - 0.75).abs() < 0.01 && a.max[1].abs() < 1e-6);
        assert!((size('g').0.max[1] - 6. * 0.7 / 20.).abs() < 0.002);
        assert_eq!(size('i').1.paths.len(), 2);
        use geo::Area;
        let (b, o) = size('O');
        let full = b.size()[0] * b.size()[1];
        assert!((o.polygons().unsigned_area() / full - 0.75).abs() < 0.01);
        // O texto do editor aceita a fonte nova.
        let mut opts = resvg::usvg::Options::default();
        *opts.fontdb_mut() = db;
        let s = crate::import::text_shape("AO", "'Prova Única'", 20., INK, &opts)?;
        assert_eq!(s.curves.len(), 3);
        Ok(())
    }
}
