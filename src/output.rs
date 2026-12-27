// SPDX-License-Identifier: GPL-3.0-or-later
use crate::model::*;
use anyhow::Context;
use anyhow::{Result, bail, ensure};

use resvg::{tiny_skia, usvg};
use std::{fmt::Write, io::Cursor};

fn path_data(p: &Path) -> String {
    let mut d = String::new();
    for (i, [x, y]) in p.iter().enumerate() {
        if i + 1 == p.len() && closed(p) {
            d.push('Z');
            break;
        }
        let cmd = if i == 0 { 'M' } else { 'L' };
        write!(d, "{cmd}{x:.4} {y:.4} ").unwrap();
    }
    d
}
pub fn svg(doc: &Doc) -> String {
    artwork(&crate::shadow::cast(&doc.with_art()), false)
}
fn svg_label(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' | '\r' | '\t' => write!(out, "&#{};", ch as u32).unwrap(),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => out.push('�'),
            _ => out.push(ch),
        }
    }
    out
}
fn dash_list(style: &Appearance) -> String {
    style
        .dash_pattern()
        .iter()
        .map(f32::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}
fn artwork(doc: &Doc, print: bool) -> String {
    let [w, h] = doc.size;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#
    );
    let mut layer = None;
    let mut groups = Vec::<u32>::new();
    for (index, s) in doc.visible().chain(doc.registration().iter()).enumerate() {
        if print && s.no_print {
            continue;
        }
        // Only wrap consecutive siblings, so interleaved layers retain paint order.
        let hierarchy = std::iter::once(s.group)
            .chain(s.subgroups.iter().copied())
            .take_while(|&id| id != 0);
        let common = if layer == Some(s.layer) {
            groups
                .iter()
                .copied()
                .zip(hierarchy.clone())
                .take_while(|(a, b)| a == b)
                .count()
        } else {
            0
        };
        for _ in groups.drain(common..) {
            out.push_str("</g>");
        }
        if layer != Some(s.layer) {
            if layer.is_some() {
                out.push_str("</g>");
            }
            layer = Some(s.layer);
            let label = doc
                .layer_names
                .get(&s.layer)
                .map(|name| svg_label(name))
                .unwrap_or_else(|| format!("Camada {}", s.layer));
            writeln!(out, r#"<g id="layer{index}" inkscape:groupmode="layer" inkscape:label="{label}" data-layer="{}">"#, s.layer).unwrap();
        }
        for (depth, group) in hierarchy.enumerate().skip(common) {
            groups.push(group);
            writeln!(
                out,
                r#"<g id="group{index}_{depth}" inkscape:label="Grupo {group}" data-group="{group}">"#
            )
            .unwrap();
        }
        let mut metadata = format!(
            r#"id="shape{index}" inkscape:label="{}" data-layer="{}" data-group="{}" data-action="{}""#,
            svg_label(&s.name),
            s.layer,
            s.group,
            s.action.name()
        );
        let opacity = s.appearance.opacity as f64 / 100.;
        if let Some(data) = &s.raster {
            let path = &s.paths[0];
            let [x, y] = path[0];
            let [a, b] = [path[1][0] - x, path[1][1] - y];
            let [c, d] = [path[3][0] - x, path[3][1] - y];
            writeln!(out,r#"<image {metadata} opacity="{opacity}" width="1" height="1" preserveAspectRatio="none" transform="matrix({a} {b} {c} {d} {x} {y})" xlink:href="data:image/png;base64,{}"/>"#, data.code()).unwrap();
            continue;
        }
        // Keep the paths authoritative for SVG viewers without our text editor.
        if !print && let Some(text) = &s.text {
            let json = serde_json::to_string(text).expect("Lettering serializes to JSON");
            write!(metadata, r#" data-cisnel-text="{}""#, svg_label(&json)).unwrap();
        }
        let [r, g, b] = s.color;
        let color = format!("#{r:02x}{g:02x}{b:02x}");
        let fill = match (s.fill, s.appearance.gradient) {
            (false, _) => "none".to_string(),
            (true, None) => color.clone(),
            (true, Some(end)) => {
                let tag = if let Some([cx, cy, rx, ry]) = s.appearance.radial_gradient {
                    write!(out, r#"<defs><radialGradient id="grad{index}" gradientUnits="objectBoundingBox" cx="0" cy="0" r="1" gradientTransform="matrix({rx} 0 0 {ry} {cx} {cy})">"#).unwrap();
                    "radialGradient"
                } else {
                    let [[x1, y1], [x2, y2]] = s.appearance.gradient_axis(s.bbox());
                    write!(out,r##"<defs><linearGradient id="grad{index}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">"##).unwrap();
                    "linearGradient"
                };
                let stops = std::iter::once((0., s.color))
                    .chain(s.appearance.gradient_stops.iter().copied())
                    .chain([(1., end)]);
                for (i, (offset, [r, g, b])) in stops.enumerate() {
                    write!(
                        out,
                        r##"<stop offset="{offset}" stop-color="#{r:02x}{g:02x}{b:02x}""##
                    )
                    .unwrap();
                    let alpha = s.appearance.stop_alpha(i);
                    if alpha < 100 {
                        write!(out, r#" stop-opacity="{}""#, f64::from(alpha) / 100.).unwrap();
                    }
                    out.push_str("/>");
                }
                writeln!(out, "</{tag}></defs>").unwrap();
                format!("url(#grad{index})")
            }
        };
        let stroke = match (s.fill, s.appearance.edge) {
            (false, _) => color,
            (true, None) => "none".to_string(),
            (true, Some([r, g, b])) => format!("#{r:02x}{g:02x}{b:02x}"),
        };
        let width = s.appearance.width;
        let dash = if s.appearance.dashed {
            dash_list(&s.appearance)
        } else {
            "none".to_string()
        };
        let d: String = if s.curves.is_empty() {
            s.paths.iter().map(path_data).collect()
        } else {
            s.curves.iter().map(|curve| curve.svg()).collect()
        };
        if let Some(cap) = ["round", "square"].get(usize::from(s.appearance.cap).wrapping_sub(1)) {
            write!(metadata, r#" stroke-linecap="{cap}""#).unwrap();
        }
        if let Some(join) = ["round", "bevel"].get(usize::from(s.appearance.join).wrapping_sub(1)) {
            write!(metadata, r#" stroke-linejoin="{join}""#).unwrap();
        }
        if s.appearance.behind {
            metadata.push_str(r#" paint-order="stroke""#);
        }
        let fill_alpha = f64::from(s.appearance.fill_opacity) / 100.;
        let stroke_alpha = f64::from(s.appearance.stroke_opacity) / 100.;
        if let Some(paper) = s.paper.as_ref().filter(|_| s.fill) {
            // Cor, papel e linha, nesta ordem, para a linha não ficar embaixo do papel.
            writeln!(out, r#"<g {metadata} opacity="{opacity}">"#).unwrap();
            let start = out.len();
            writeln!(
                out,
                r#"<path fill="{fill}" fill-opacity="{fill_alpha}" fill-rule="evenodd" d="{d}"/>"#
            )
            .unwrap();
            let line = format!(
                r#"<path fill="none" stroke="{stroke}" stroke-opacity="{stroke_alpha}" stroke-width="{width}" stroke-dasharray="{dash}" d="{d}"/>"#
            );
            if s.appearance.behind {
                out.insert_str(start, &line);
            }
            out.push_str(&paper.svg(index, &d, 1.));
            if !s.appearance.behind {
                out.push_str(&line);
            }
            out.push_str("</g>\n");
            continue;
        }
        writeln!(out,r#"<path {metadata} fill="{fill}" stroke="{stroke}" fill-opacity="{fill_alpha}" stroke-opacity="{stroke_alpha}" stroke-width="{width}" opacity="{opacity}" stroke-dasharray="{dash}" fill-rule="evenodd" d="{d}"/>"#).unwrap();
    }
    for _ in groups {
        out.push_str("</g>");
    }
    if layer.is_some() {
        out.push_str("</g>");
    }
    out.push_str("</svg>");
    out
}
fn dxf_spline(out: &mut String, c: &crate::curves::Contour, entity: &str, height: f64) {
    let spans = c.nodes.len() - 1 + usize::from(c.closed);
    let controls = spans * 3 + 1;
    writeln!(out, "0\nSPLINE\n{entity}\n100\nAcDbSpline\n210\n0\n220\n0\n230\n1\n70\n{}\n71\n3\n72\n{}\n73\n{controls}\n74\n0",
        8 + usize::from(c.closed), controls + 4).unwrap();
    // Clamped ends and triple interior knots preserve each cubic, including corners.
    for knot in 0..=spans {
        let repeats = if knot == 0 || knot == spans { 4 } else { 3 };
        for _ in 0..repeats {
            writeln!(out, "40\n{knot}").unwrap();
        }
    }
    let mut point = |[x, y]: Pt| writeln!(out, "10\n{x}\n20\n{}\n30\n0", height - y).unwrap();
    point(c.nodes[0].point);
    for i in 0..spans {
        let a = c.nodes[i];
        let b = c.nodes[(i + 1) % c.nodes.len()];
        point(a.outgoing.unwrap_or(a.point));
        point(b.incoming.unwrap_or(b.point));
        point(b.point);
    }
}
// Group 370 accepts discrete lineweights in hundredths of a millimeter.
fn dxf_lineweight(width_mm: f32) -> u16 {
    const WEIGHTS: [u16; 24] = [
        0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158,
        200, 211,
    ];
    let requested = width_mm * 100.;
    WEIGHTS
        .into_iter()
        .min_by(|a, b| {
            let delta = |w: &u16| (requested - f32::from(*w)).abs();
            delta(a).total_cmp(&delta(b))
        })
        .unwrap()
}
fn dxf(doc: &Doc) -> String {
    let mut s = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1018\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n",
    );
    let key = |style: &Appearance| {
        style
            .dash_pattern()
            .into_iter()
            .map(f32::to_bits)
            .collect::<Vec<_>>()
    };
    let mut patterns = std::collections::BTreeMap::new();
    for item in doc
        .visible()
        .filter(|s| s.action != Action::Print && s.appearance.dashed)
    {
        let next = patterns.len() + 1;
        patterns.entry(key(&item.appearance)).or_insert(next);
    }
    if !patterns.is_empty() {
        writeln!(
            s,
            "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n100\nAcDbSymbolTable\n70\n{}",
            patterns.len()
        )
        .unwrap();
        for (bits, id) in &patterns {
            let lengths = bits.iter().copied().map(f32::from_bits);
            let total = lengths.clone().map(f64::from).sum::<f64>();
            writeln!(s, "0\nLTYPE\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nCISNEL_DASH_{id}\n70\n0\n3\nDash {id}\n72\n65\n73\n{}\n40\n{total}", bits.len()).unwrap();
            for (i, length) in lengths.enumerate() {
                let signed = if i % 2 == 0 { length } else { -length };
                writeln!(s, "49\n{signed}\n74\n0").unwrap();
            }
        }
        s.push_str("0\nENDTAB\n0\nENDSEC\n");
    }
    s.push_str("0\nSECTION\n2\nENTITIES\n");
    let mut names = std::collections::BTreeMap::new();
    let mut used = std::collections::BTreeSet::new();
    for item in doc.visible().filter(|s| s.action != Action::Print) {
        let layer = names.entry(item.layer).or_insert_with(|| {
            let base: String = doc
                .layer_names
                .get(&item.layer)
                .map_or("", String::as_str)
                .trim()
                .chars()
                .take(255)
                .map(|ch| {
                    if ch.is_control() || "<>/\\\":;?*|,=\x60".contains(ch) {
                        '_'
                    } else {
                        ch
                    }
                })
                .collect();
            let mut name = if base.is_empty() {
                item.layer.to_string()
            } else {
                base
            };
            let stem = name.clone();
            let mut index = 1;
            loop {
                // Import folds case and maps numeric aliases such as 0 and 01 to layer 1.
                let key = name
                    .parse::<u32>()
                    .map_or_else(|_| name.to_lowercase(), |id| id.max(1).to_string());
                if used.insert(key) {
                    break name;
                }
                index += 1;
                let suffix = format!("_{index}");
                name = stem.chars().take(255 - suffix.len()).collect();
                name.push_str(&suffix);
            }
        });
        let [r, g, b] = if item.fill {
            item.appearance.edge.unwrap_or(item.color)
        } else {
            item.color
        };
        let rgb = u32::from_be_bytes([0, r, g, b]);
        let weight = dxf_lineweight(item.appearance.width);
        let mut entity = format!("100\nAcDbEntity\n8\n{layer}\n420\n{rgb}\n370\n{weight}");
        if item.appearance.dashed {
            let id = patterns[&key(&item.appearance)];
            write!(entity, "\n6\nCISNEL_DASH_{id}").unwrap();
        }
        for (index, path) in item.paths.iter().enumerate() {
            if let Some(c) = item.curves.get(index)
                && c.nodes.len() >= 2
                && c.nodes
                    .iter()
                    .any(|node| node.incoming.is_some() || node.outgoing.is_some())
            {
                dxf_spline(&mut s, c, &entity, doc.size[1]);
                continue;
            }
            if let [[x1, y1], [x2, y2]] = path.as_slice() {
                writeln!(s, "0\nLINE\n{entity}\n100\nAcDbLine\n10\n{x1}\n20\n{}\n30\n0\n11\n{x2}\n21\n{}\n31\n0",
                    doc.size[1] - y1, doc.size[1] - y2).unwrap();
                continue;
            }
            let closed = usize::from(closed(path));
            let n = path.len() - closed;
            writeln!(
                s,
                "0\nLWPOLYLINE\n{entity}\n100\nAcDbPolyline\n90\n{n}\n70\n{closed}",
            )
            .unwrap();
            for [x, y] in &path[..n] {
                writeln!(s, "10\n{x}\n20\n{}", doc.size[1] - y).unwrap()
            }
        }
    }
    s.push_str("0\nENDSEC\n0\nEOF\n");
    s
}
pub fn cut_paths(doc: &Doc) -> Vec<(&Shape, &Path)> {
    let mut paths: Vec<_> = doc
        .visible()
        .filter(|s| s.action != Action::Print)
        // Keep compound shapes intact and let the driver reject partial overruns.
        .filter(|s| {
            bounds([*s]).is_some_and(|b| (0..2).all(|i| b.max[i] >= 0. && b.min[i] <= doc.size[i]))
        })
        .flat_map(|s| s.paths.iter().map(move |p| (s, p)))
        .collect();
    // Cut small internal contours before large outer boundaries.
    paths.sort_by_cached_key(|(s, p)| {
        let (min, max) = p.iter().fold(
            ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
            |(mut lo, mut hi), pt| {
                for i in 0..2 {
                    lo[i] = lo[i].min(pt[i]);
                    hi[i] = hi[i].max(pt[i]);
                }
                (lo, hi)
            },
        );
        let [w, h] = Bounds { min, max }.size();
        (s.layer, s.action == Action::Cut, (w * h * 100.) as u64)
    });
    paths
}
fn hpgl(doc: &Doc) -> Result<String> {
    let paths = cut_paths(doc);
    ensure!(!paths.is_empty(), "Sem linhas de produção");
    let mut out = String::from("IN;PA;");
    for (s, p) in paths {
        let pen = match s.action {
            Action::Cut => 1,
            Action::Score => 2,
            Action::Draw => 3,
            Action::Print => continue,
        };
        write!(out, "SP{pen};").unwrap();
        for _ in 0..doc.passes {
            for (i, &[x, y]) in p.iter().enumerate() {
                ensure!(
                    x >= -0.001
                        && y >= -0.001
                        && x <= doc.size[0] + 0.001
                        && y <= doc.size[1] + 0.001,
                    "Traçado fora da página"
                );
                let cmd = if i == 0 { "PU" } else { "PD" };
                write!(out, "{cmd}{:.0},{:.0};", x * 40., (doc.size[1] - y) * 40.).unwrap()
            }
        }
    }
    out.push_str("PU;SP0;");
    Ok(out)
}
pub fn encode_selection(doc: &Doc, indices: &[usize], ext: &str, dpi: u32) -> Result<Vec<u8>> {
    let mut selected = vec![false; doc.shapes.len()];
    for &i in indices {
        ensure!(i < selected.len(), "Seleção inválida");
        selected[i] = true;
    }
    let mut page = Doc {
        layer_names: doc.layer_names.clone(),
        ..Default::default()
    };
    for (s, keep) in doc.shapes.iter().zip(selected) {
        if keep && !s.hidden && (ext == "svg" || !s.no_print) {
            page.shapes.push(s.clone());
        }
    }
    let area = (page.shapes.iter().map(Shape::ink))
        .reduce(|a, b| a.with(b.min).with(b.max))
        .ok_or_else(|| anyhow::anyhow!("Seleção sem objetos exportáveis"))?;
    let pad = page
        .shapes
        .iter()
        .filter(|s| !s.fill || s.appearance.edge.is_some())
        .map(|s| s.appearance.width as f64 / 2.)
        .fold(0., f64::max);
    page.size = area.size().map(|v| (v + 2. * pad).max(1.));
    let delta = std::array::from_fn(|i| (page.size[i] - area.size()[i]) / 2. - area.min[i]);
    for shape in &mut page.shapes {
        shape.translate(delta);
    }
    encode(&page, ext, dpi)
}
// Preserve editable outlines when PostScript can represent the entire page.
fn vector_eps(doc: &Doc) -> Result<Option<Vec<u8>>> {
    use crate::curves::Contour;
    fn color(out: &mut String, [r, g, b]: Color) -> std::fmt::Result {
        writeln!(
            out,
            "{:.6} {:.6} {:.6} setrgbcolor",
            r as f64 / 255.,
            g as f64 / 255.,
            b as f64 / 255.
        )
    }
    fn trace(out: &mut String, c: &Contour) -> std::fmt::Result {
        let Some(first) = c.nodes.first() else {
            return Ok(());
        };
        writeln!(out, "{} {} moveto", first.point[0], first.point[1])?;
        for (a, b) in c
            .nodes
            .iter()
            .zip(c.nodes.iter().skip(1).chain(c.closed.then_some(first)))
        {
            let [x, y] = b.point;
            if a.outgoing.is_some() || b.incoming.is_some() {
                let [u, v] = a.outgoing.unwrap_or(a.point);
                let [p, q] = b.incoming.unwrap_or(b.point);
                writeln!(out, "{u} {v} {p} {q} {x} {y} curveto")?;
            } else if !std::ptr::eq(first, b) {
                writeln!(out, "{x} {y} lineto")?;
            }
        }
        if c.closed {
            out.push_str("closepath\n");
        }
        Ok(())
    }
    let [w, h] = doc.size.map(|x| x * 72. / 25.4);
    let mut out = format!(
        "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 {} {}\n%%HiResBoundingBox: 0 0 {w} {h}\n%%EndComments\ngsave\n0 0 {w} {h} rectclip\n0 {h} translate 72 25.4 div dup neg scale\n4 setmiterlimit\n",
        w.ceil(),
        h.ceil()
    );
    for s in doc
        .visible()
        .chain(doc.registration().iter())
        .filter(|s| !s.no_print)
    {
        if s.raster.is_some()
            || (s.fill && s.paper.is_some())
            || s.appearance.opacity != 100
            || s.appearance.fill_opacity != 100
            || s.appearance.stroke_opacity != 100
            || (s.fill
                && s.appearance.gradient.is_some()
                && (s.appearance.radial_gradient.is_some()
                    || s.appearance.gradient_alpha.iter().any(|&alpha| alpha < 100)))
        {
            return Ok(None);
        }
        out.push_str("newpath\n");
        if s.curves.is_empty() {
            for path in &s.paths {
                trace(&mut out, &Contour::from_path(path))?;
            }
        } else {
            for c in &s.curves {
                trace(&mut out, c)?;
            }
        }
        if s.fill {
            let bounds = s.bbox();
            if let Some(end) = s.appearance.gradient
                && bounds.max[0] > bounds.min[0]
            {
                let [[x1, y1], [x2, y2]] = s.appearance.gradient_axis(bounds);
                // Restore the original compound path for the optional stroke.
                writeln!(
                    out,
                    "gsave eoclip newpath\n<< /ShadingType 2 /ColorSpace /DeviceRGB\n/Coords [{x1} {y1} {x2} {y2}] /Extend [true true]\n/Function"
                )?;
                let stops = &s.appearance.gradient_stops;
                if !stops.is_empty() {
                    out.push_str("<< /FunctionType 3 /Domain [0 1] /Functions [\n");
                }
                let mut bounds = String::new();
                let mut previous = (0., s.color);
                // Coincident stops change color abruptly without a zero-width interval.
                for &(offset, next) in stops.iter().chain(&[(1., end)]) {
                    if offset > previous.0 {
                        let [r, g, b] = previous.1.map(|v| f64::from(v) / 255.);
                        let [u, v, w] = next.map(|v| f64::from(v) / 255.);
                        writeln!(
                            out,
                            "<< /FunctionType 2 /Domain [0 1] /C0 [{r} {g} {b}] /C1 [{u} {v} {w}] /N 1 >>"
                        )?;
                        if offset < 1. {
                            write!(bounds, "{offset} ")?;
                        }
                    }
                    previous = (offset, next);
                }
                if !stops.is_empty() {
                    let encode = "0 1 ".repeat(bounds.split_whitespace().count() + 1);
                    writeln!(out, "] /Bounds [{bounds}] /Encode [{encode}] >>")?;
                }
                out.push_str(">> shfill\ngrestore\n");
            } else {
                color(&mut out, s.color)?;
                out.push_str("gsave eofill grestore\n");
            }
        }
        if let Some(edge) = if s.fill {
            s.appearance.edge
        } else {
            Some(s.color)
        } {
            color(&mut out, edge)?;
            let dash = if s.appearance.dashed {
                dash_list(&s.appearance)
            } else {
                String::new()
            };
            writeln!(
                out,
                "{} setlinewidth {} setlinecap {} setlinejoin [{dash}] 0 setdash stroke",
                s.appearance.width, s.appearance.cap, s.appearance.join
            )?;
        }
    }
    if out.contains("shfill") {
        out = out.replacen("%%EndComments", "%%LanguageLevel: 3\n%%EndComments", 1);
    }
    out.push_str("grestore\n%%EOF\n");
    Ok(Some(out.into_bytes()))
}
// Keep unaffected objects vector-based. Render variable-opacity gradients
// with the same compositor as PNG, independently of PDF soft-mask handling.
fn pdf_artwork(doc: &Doc, dpi: u32) -> Result<String> {
    let needs_image = |s: &Shape| {
        !s.hidden
            && !s.no_print
            && s.fill
            && s.raster.is_none()
            && s.appearance.gradient.is_some()
            && s.appearance.gradient_alpha.iter().any(|&a| a < 100)
    };
    if !doc.shapes.iter().any(needs_image) {
        return Ok(artwork(doc, true));
    }
    let mut view = doc.clone();
    let ppm = dpi.max(300) as f64 / 25.4;
    let mut budget = 50_000_000u64;
    for s in view.shapes.iter_mut().filter(|s| needs_image(s)) {
        let bounds = s.bbox().pad(s.appearance.width as f64 + 1.);
        let min = bounds.min.map(|v| (v.max(0.) * ppm).floor() / ppm);
        let max: Pt = std::array::from_fn(|i| (bounds.max[i].min(doc.size[i]) * ppm).ceil() / ppm);
        if (0..2).any(|i| max[i] <= min[i]) {
            s.hidden = true;
            continue;
        }
        let area = Bounds { min, max };
        let size = area.size();
        let [w, h] = size.map(|v| (v * ppm).round().max(1.) as u32);
        budget = budget
            .checked_sub(w as u64 * h as u64)
            .context("Degradês transparentes excedem 50 megapixels. Reduza o DPI.")?;
        let mut local = s.clone();
        local.translate([-min[0], -min[1]]);
        let fragment = Doc {
            size,
            shapes: vec![local],
            ..Default::default()
        };
        let tree = usvg::Tree::from_str(&artwork(&fragment, true), &Default::default())?;
        let mut pix = tiny_skia::Pixmap::new(w, h).context("Dimensão inválida")?;
        let scale = (ppm * 25.4 / 96.) as f32;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pix.as_mut(),
        );
        s.raster = Some(std::sync::Arc::new(crate::picture::Picture::from_png(
            &pix.encode_png()?,
        )));
        s.paths = vec![area.rect()];
        s.appearance.opacity = 100;
    }
    Ok(artwork(&view, true))
}
/// A página como sai na impressão, em SVG.
pub fn print_svg(doc: &Doc) -> Result<String> {
    doc.validate()?;
    pdf_artwork(&crate::shadow::cast(&doc.with_art()), 300)
}
/// O desenho em pontos, com fundo transparente. É o que as camadas do Avançado usam.
pub fn pixels(doc: &Doc, dpi: u32) -> Result<image::RgbaImage> {
    let xml = artwork(&crate::shadow::cast(doc), true);
    let tree = usvg::Tree::from_str(&xml, &usvg::Options::default())?;
    let [w, h] = (doc.size).map(|x| (x * f64::from(dpi) / 25.4).round().max(1.) as u32);
    ensure!(
        u64::from(w) * u64::from(h) <= 120_000_000,
        "Imagem muito grande"
    );
    let mut pix = tiny_skia::Pixmap::new(w, h).context("Dimensão inválida")?;
    let scale = dpi as f32 / 96.;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pix.as_mut(),
    );
    let mut px = pix.take();
    for p in px.as_chunks_mut::<4>().0 {
        let a = u32::from(p[3]);
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    image::RgbaImage::from_raw(w, h, px).context("Dimensão inválida")
}
/// Extensão dos projetos novos. O conteúdo é o mesmo JSON dos antigos.
pub const PROJECT_EXT: &str = "cisnel";
/// Extensões usadas pelas versões anteriores. Continuam abrindo e salvando.
pub const OLD_PROJECT_EXTS: [&str; 2] = ["rustcut", "srust"];
/// Projetos do Cisnel e das versões anteriores.
pub fn is_project(ext: &str) -> bool {
    [PROJECT_EXT, OLD_PROJECT_EXTS[0], OLD_PROJECT_EXTS[1]]
        .iter()
        .any(|e| ext.eq_ignore_ascii_case(e))
}
pub fn encode(doc: &Doc, ext: &str, dpi: u32) -> Result<Vec<u8>> {
    doc.validate()?;
    ensure!(
        !doc.marks
            || doc.registration_valid()
            || is_project(ext)
            || matches!(ext, "dxf" | "plt" | "hpgl" | "studio3"),
        "As marcas de registro não cabem na página."
    );
    let whole = match ext {
        _ if is_project(ext) => doc.settled(),
        "dxf" | "plt" | "hpgl" => doc.settled(),
        _ => doc.with_art(),
    };
    let doc = &*whole;
    let shaded = match ext {
        _ if is_project(ext) => std::borrow::Cow::Borrowed(doc),
        "dxf" | "plt" | "hpgl" => {
            let doc = crate::send_actions::cut_pictures(std::borrow::Cow::Borrowed(doc));
            let doc = crate::shadow::cut_around(doc);
            if ext == "dxf" {
                crate::looks::spread(doc)
            } else {
                crate::looks::follow(doc)
            }
        }
        "studio3" => crate::send_actions::cut_pictures(crate::shadow::cast(doc)),
        _ => crate::shadow::cast(doc),
    };
    let doc = &*shaded;
    if ext == "eps"
        && let Some(data) = vector_eps(doc)?
    {
        return Ok(data);
    }
    match ext {
        _ if is_project(ext) => Ok(serde_json::to_vec(doc)?),
        "svg" => Ok(svg(doc).into_bytes()),
        "dxf" => Ok(dxf(doc).into_bytes()),
        "studio3" => crate::import::studio3::encode(doc),
        "plt" | "hpgl" => Ok(hpgl(doc)?.into_bytes()),
        "pdf" | "png" | "jpg" | "webp" | "bmp" | "tiff" | "eps" => {
            let xml = if ext == "pdf" {
                pdf_artwork(doc, dpi)?
            } else {
                artwork(doc, true)
            };
            // Em outra densidade o conversor tira os degradês do lugar.
            let points = usvg::Options {
                dpi: if ext == "pdf" { 72. } else { 96. },
                ..Default::default()
            };
            let tree = usvg::Tree::from_str(&xml, &points)?;
            if ext == "pdf" {
                return svg2pdf::to_pdf(
                    &tree,
                    Default::default(),
                    svg2pdf::PageOptions { dpi: 72. },
                )
                .map_err(|e| anyhow::anyhow!("{e}"));
            }
            let scale = dpi as f32 / 96.;
            let [w, h] = doc
                .size
                .map(|x| (x * dpi as f64 / 25.4).round().max(1.) as u32);
            ensure!(
                w as u64 * h as u64 <= 50_000_000,
                "Imagem muito grande. Reduza o DPI."
            );
            let mut pix =
                tiny_skia::Pixmap::new(w, h).ok_or_else(|| anyhow::anyhow!("Dimensão inválida"))?;
            if matches!(ext, "jpg" | "eps") {
                pix.fill(tiny_skia::Color::WHITE)
            }
            resvg::render(
                &tree,
                tiny_skia::Transform::from_scale(scale, scale),
                &mut pix.as_mut(),
            );
            if ext == "png" {
                return Ok(pix.encode_png()?);
            }
            if matches!(ext, "webp" | "bmp" | "tiff") {
                let mut buf = Cursor::new(Vec::new());
                image::load_from_memory(&pix.encode_png()?)?
                    .write_to(&mut buf, image::ImageFormat::from_extension(ext).unwrap())?;
                return Ok(buf.into_inner());
            }
            let rgb: Vec<u8> = pix
                .data()
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| p[..3].iter().copied())
                .collect();
            if ext == "eps" {
                let [a, b] = doc.size.map(|x| x * 72. / 25.4);
                let mut out = format!(
                    "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 {} {}\n{a} {b} scale\n{w} {h} 8 [{w} 0 0 -{h} 0 {h}]\n{{currentfile 3 string readhexstring pop}} false 3 colorimage\n",
                    a.ceil(),
                    b.ceil()
                );
                for chunk in rgb.chunks(36) {
                    for byte in chunk {
                        write!(out, "{byte:02X}")?;
                    }
                    out.push('\n');
                }
                out.push_str("%%EOF\n");
                return Ok(out.into_bytes());
            }
            let mut bytes = vec![];
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95).encode(
                &rgb,
                w,
                h,
                image::ExtendedColorType::Rgb8,
            )?;
            Ok(bytes)
        }
        _ => bail!("Extensão inválida"),
    }
}
#[cfg(test)]
pub fn tiles(doc: &Doc, size: Pt, overlap: f64) -> Result<Vec<u8>> {
    crate::tiles::Layout::default().archive(doc, size, overlap)
}
#[cfg(test)]
mod interchange {
    use super::*;
    #[test]
    fn independent_paint_alpha_composes_before_object_opacity() -> Result<()> {
        let rect = Bounds::between([5., 5.], [20., 20.]).rect();
        let mut shape = Shape::new("Cores", vec![rect], [255, 0, 0]);
        shape.fill = true;
        shape.appearance.edge = Some([0, 0, 255]);
        shape.appearance.width = 4.;
        shape.appearance.opacity = 50;
        shape.appearance.fill_opacity = 40;
        shape.appearance.stroke_opacity = 60;
        let mut doc = Doc {
            size: [25.4; 2],
            shapes: vec![shape],
            marks: false,
            ..Default::default()
        };
        let dir = tempfile::tempdir()?;
        for gradient in [false, true] {
            if gradient {
                let style = &mut doc.shapes[0].appearance;
                style.gradient = Some([255, 0, 0]);
                style.gradient_alpha = vec![25, 75];
            }
            let png = image::load_from_memory(&encode(&doc, "png", 254)?)?.to_rgba8();
            let samples = [10, 40, 60, 125];
            // Outside, stroke alone, stroke over fill, fill alone.
            let expected = if gradient {
                [0, 77, 82, 26]
            } else {
                [0, 77, 97, 51]
            };
            for (x, alpha) in samples.into_iter().zip(expected) {
                let pixel = png.get_pixel(x, 125);
                assert!(
                    pixel[3].abs_diff(alpha) <= 3,
                    "gradient={gradient}, x={x}, {pixel:?}"
                );
            }
            let pdf = encode(&doc, "pdf", 254)?;
            assert!(pdf.starts_with(b"%PDF"));
            std::fs::write(dir.path().join("paint.pdf"), pdf)?;
            let result = std::process::Command::new("pdftoppm")
                .current_dir(dir.path())
                .args(["-singlefile", "-r", "254", "-png", "paint.pdf", "page"])
                .output();
            if matches!(&result, Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
                eprintln!("pdftoppm ausente, comparação de pixels do PDF indisponível");
                continue;
            }
            let result = result?;
            ensure!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let page = image::open(dir.path().join("page.png"))?.to_rgb8();
            for x in samples {
                let rgba = png.get_pixel(x, 125);
                for channel in 0..3 {
                    let alpha = f32::from(rgba[3]) / 255.;
                    let white =
                        (255. * (1. - alpha) + f32::from(rgba[channel]) * alpha).round() as u8;
                    let actual = page.get_pixel(x, 125)[channel];
                    assert!(
                        actual.abs_diff(white) <= 6,
                        "gradient={gradient}, x={x}, channel={channel}, {actual} vs {white}"
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn embedded_image_opacity_in_svg_and_print() -> Result<()> {
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 128]))
            .write_to(&mut png, image::ImageFormat::Png)?;
        let mut shape = crate::images::bitmap(png.get_ref(), 10., "Foto")?;
        shape.appearance.opacity = 50;
        let doc = Doc {
            size: [30., 30.],
            shapes: vec![shape],
            ..Default::default()
        };
        for print in [false, true] {
            let xml = artwork(&doc, print);
            let tree = usvg::roxmltree::Document::parse(&xml)?;
            let image = tree
                .descendants()
                .find(|n| n.has_tag_name("image"))
                .unwrap();
            assert_eq!(image.attribute("opacity"), Some("0.5"));
            let reopened = crate::import::svg(xml.as_bytes(), &usvg::Options::default())?;
            assert_eq!(reopened[0].appearance.opacity, 50);
        }
        let rendered = image::load_from_memory(&encode(&doc, "png", 254)?)?.into_rgba8();
        assert!(rendered.get_pixel(150, 150)[3].abs_diff(64) <= 1);
        assert!(encode(&doc, "pdf", 96)?.starts_with(b"%PDF"));
        Ok(())
    }
    #[test]
    fn complete_dash_patterns_in_vector_exports() -> Result<()> {
        let mut doc = Doc::default();
        for tail in [vec![1., 2., 1., 2.], vec![1., 3.]] {
            let mut shape = Shape::new("Linha", vec![vec![[1., 1.], [40., 1.]]], INK);
            shape.fill = false;
            shape.appearance.dashed = true;
            shape.appearance.dash = [4., 1.5];
            shape.appearance.dash_tail = tail;
            doc.shapes.push(shape);
        }
        let xml = svg(&doc);
        let eps = String::from_utf8(encode(&doc, "eps", 96)?)?;
        for pattern in ["4 1.5 1 2 1 2", "4 1.5 1 3"] {
            assert!(xml.contains(&format!(r#"stroke-dasharray="{pattern}""#)));
            assert!(eps.contains(&format!("[{pattern}] 0 setdash")));
        }
        let data = dxf(&doc);
        assert_eq!(data.matches("\n0\nLTYPE\n").count(), 2);
        assert!(data.contains("\n73\n6\n40\n11.5\n49\n4\n74\n0\n49\n-1.5\n74\n0\n49\n1\n74\n0\n49\n-2\n74\n0\n49\n1\n74\n0\n49\n-2\n74\n0\n"));
        assert!(data.contains("\n73\n4\n40\n9.5\n"));
        for imported in [
            crate::import::svg(xml.as_bytes(), &Default::default())?,
            crate::import::dxf(&data)?,
        ] {
            assert_eq!(imported.len(), doc.shapes.len());
            for (actual, expected) in imported.iter().zip(&doc.shapes) {
                assert!(actual.appearance.dashed);
                let pattern = actual.appearance.dash_pattern();
                let original = expected.appearance.dash_pattern();
                assert_eq!(pattern.len(), original.len());
                for (a, b) in pattern.iter().zip(original) {
                    assert!((a - b).abs() < 0.001, "{pattern:?}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn dxf_dash_patterns_are_shared_only_when_equal() {
        let mut doc = Doc::default();
        for dash in [Some([4., 1.5]), None, Some([4., 1.5]), Some([1., 2.])] {
            let mut shape = Shape::new("Linha", vec![vec![[0., 0.], [20., 0.]]], INK);
            if let Some(pattern) = dash {
                shape.appearance.dashed = true;
                shape.appearance.dash = pattern;
            }
            doc.shapes.push(shape);
        }
        let data = dxf(&doc);
        let imported = crate::import::dxf(&data).unwrap();
        assert_eq!(imported.len(), doc.shapes.len());
        for (actual, expected) in imported.iter().zip(&doc.shapes) {
            assert_eq!(actual.appearance.dashed, expected.appearance.dashed);
            if expected.appearance.dashed {
                assert_eq!(actual.appearance.dash, expected.appearance.dash);
            }
        }
        assert_eq!(data.matches("\n0\nLTYPE\n").count(), 2);
        assert_eq!(data.matches("\n6\nCISNEL_DASH_1\n").count(), 2);
        assert_eq!(data.matches("\n6\nCISNEL_DASH_2\n").count(), 1);
        assert!(data.contains("\n40\n5.5\n49\n4\n74\n0\n49\n-1.5\n74\n0\n"));
        assert!(data.contains("\n40\n3\n49\n1\n74\n0\n49\n-2\n74\n0\n"));
    }

    #[test]
    fn dxf_lineweight_uses_nearest_valid_width() {
        let mut doc = Doc::default();
        let cases = [
            (0., 0),
            (0.13, 13),
            (0.23, 25),
            (0.51, 50),
            (1.58, 158),
            (100., 211),
        ];
        for (width, _) in cases {
            let mut shape = Shape::new("Linha", vec![vec![[0., 0.], [10., 10.]]], INK);
            shape.appearance.width = width;
            doc.shapes.push(shape);
        }
        let data = dxf(&doc);
        let weights: Vec<u16> = data
            .split("\n370\n")
            .skip(1)
            .map(|rest| rest.lines().next().unwrap().parse().unwrap())
            .collect();
        assert_eq!(weights, cases.map(|(_, weight)| weight));
    }

    #[test]
    fn dxf_true_color_for_each_entity() {
        let mut curve = crate::curves::Contour::from_path(&vec![[1., 1.], [5., 5.]]);
        curve.nodes[0].outgoing = Some([1., 4.]);
        let mut polygon = Shape::new(
            "Área",
            vec![Bounds::between([0., 0.], [5., 5.]).rect()],
            INK,
        );
        polygon.fill = true;
        polygon.appearance.edge = Some([0, 255, 0]);
        let doc = Doc {
            shapes: vec![
                Shape::new("Linha", vec![vec![[0., 0.], [1., 2.]]], [255, 0, 0]),
                polygon,
                Shape::from_curves("Curva", vec![curve], [0, 0, 255]),
            ],
            ..Default::default()
        };
        let data = dxf(&doc);
        assert!(data.contains("\nAC1018\n"));
        let imported = crate::import::dxf(&data).unwrap();
        assert_eq!(
            imported.iter().map(|s| s.color).collect::<Vec<_>>(),
            [[255, 0, 0], [0, 255, 0], [0, 0, 255]]
        );
        for (kind, rgb) in [
            ("LINE", 0xff0000),
            ("LWPOLYLINE", 0x00ff00),
            ("SPLINE", 0x0000ff),
        ] {
            let marker = format!("\n{kind}\n100\nAcDbEntity\n8\n1\n420\n{rgb}\n370\n20\n100\n");
            assert!(data.contains(&marker), "{kind}");
        }
    }

    #[test]
    fn dxf_line_and_polyline_preserve_vertices() -> Result<()> {
        let paths = vec![
            vec![[1.000001, 2.000002], [30.123456789, 42.000001]],
            vec![[2., 3.], [2.000001, 3.000001], [5., 6.]],
        ];
        let mut shape = Shape::new("Traços", paths.clone(), INK);
        shape.layer = 7;
        let doc = Doc {
            shapes: vec![shape],
            ..Default::default()
        };
        let data = dxf(&doc);
        assert_eq!(data.matches("\nLINE\n").count(), 1);
        assert_eq!(data.matches("\nLWPOLYLINE\n").count(), 1);
        let imported = crate::import::dxf(&data)?;
        assert_eq!(imported.len(), paths.len());
        for (item, expected) in imported.iter().zip(paths) {
            assert_eq!(item.layer, 7);
            assert_eq!(item.paths[0].len(), expected.len());
            for (&[x, y], point) in item.paths[0].iter().zip(expected) {
                assert!(distance([x, y + doc.size[1]], point) < 1e-10);
            }
        }
        Ok(())
    }

    #[test]
    fn dxf_layer_names_round_trip() -> Result<()> {
        let mut doc = Doc::default();
        for (id, label) in [
            (1, "Vinil\nA"),
            (2, "VINIL/A"),
            (3, "01"),
            (4, "0"),
            (1, "Vinil\nA"),
        ] {
            doc.layer_names.insert(id, label.into());
            let mut shape = Shape::new("Line", vec![vec![[0., 0.], [2., 2.]]], INK);
            shape.layer = id;
            doc.shapes.push(shape);
        }
        let data = dxf(&doc);
        assert!(data.contains("\n8\nVinil_A\n"));
        assert!(data.contains("\n8\nVINIL_A_2\n"));
        let shapes = crate::import::dxf(&data)?;
        let ids: std::collections::BTreeSet<_> = shapes.iter().map(|s| s.layer).collect();
        assert_eq!(ids.len(), 4);
        assert_eq!(shapes[0].layer, shapes[4].layer);
        Ok(())
    }

    #[test]
    fn spline_dxf_preserves_open_and_closed_controls() -> Result<()> {
        use crate::curves::Contour;
        let mut open = Contour::from_path(&vec![[2., 2.], [18., 6.], [24., 8.]]);
        open.nodes[0].outgoing = Some([5., 9.]);
        open.nodes[1].incoming = Some([12., 1.]);
        let mut ring = open.clone();
        ring.closed = true;
        ring.nodes[0].incoming = Some([4., 12.]);
        let rect = Contour::from_path(&Bounds::between([2., 2.], [20., 20.]).rect());
        let doc = Doc {
            shapes: vec![Shape::from_curves("Test", vec![open, ring, rect], INK)],
            ..Default::default()
        };
        let data = dxf(&doc);
        std::fs::create_dir_all("target/validation-art")?;
        std::fs::write("target/validation-art/curvas.dxf", &data)?;
        assert_eq!(data.matches("\nSPLINE\n").count(), 2);
        assert_eq!(data.matches("\nLWPOLYLINE\n").count(), 1);
        assert!(data.contains("70\n8\n71\n3\n72\n11\n73\n7\n74\n0"));
        assert!(data.contains("70\n9\n71\n3\n72\n14\n73\n10\n74\n0"));
        let shapes = crate::import::dxf(&data)?;
        assert_eq!(shapes.len(), 3);
        for (i, shape) in shapes.iter().take(2).enumerate() {
            let c = &shape.curves[0];
            assert_eq!(c.closed, i == 1);
            assert_eq!(c.nodes.len(), 3);
            assert_eq!(c.nodes[0].outgoing, Some([5., 9. - doc.size[1]]));
            assert_eq!(c.nodes[1].incoming, Some([12., 1. - doc.size[1]]));
            if c.closed {
                assert_eq!(c.nodes[0].incoming, Some([4., 12. - doc.size[1]]));
            }
        }
        Ok(())
    }

    #[test]
    fn svg_editable_text_keeps_visible_outlines() -> Result<()> {
        let mut app = crate::App::default();
        app.text_style.tracking = 8.;
        app.text_style.bold = true;
        let mut shape = app.styled_text("A & <B>\n\"Água\"", INK)?;
        let transform = |[x, y]: Pt| [90. - y, 5. + x];
        shape.transform(transform);
        let doc = Doc {
            shapes: vec![shape],
            ..Default::default()
        };
        let xml = svg(&doc);
        assert!(!xml.contains("<text"));
        assert_eq!(xml.matches("data-cisnel-text=").count(), 1);
        assert!(!artwork(&doc, true).contains("data-cisnel-text="));
        let mut shapes = crate::import::svg(xml.as_bytes(), &Default::default())?;
        assert_eq!(shapes.len(), 1);
        assert!(!shapes[0].curves.is_empty());
        assert_eq!(shapes[0].text, doc.shapes[0].text);
        app.text = "Novo".into();
        app.update_text(&mut shapes[0])?;
        let mut expected = app.styled_text(&app.text, INK)?;
        expected.transform(transform);
        assert_eq!(shapes[0].text, expected.text);
        for i in 0..2 {
            assert!((expected.bbox().min[i] - shapes[0].bbox().min[i]).abs() < 0.01);
            assert!((expected.bbox().max[i] - shapes[0].bbox().max[i]).abs() < 0.01);
        }
        Ok(())
    }
    #[test]
    fn svg_nested_groups_are_scoped_to_each_parent() -> Result<()> {
        let mut doc = Doc::default();
        let branches = [vec![1, 5], vec![1, 5], vec![2, 5], vec![], vec![1, 5]];
        for branch in &branches {
            let mut shape = Shape::new("Linha", vec![vec![[0., 0.], [2., 2.]]], INK);
            shape.group = 9;
            shape.subgroups = branch.clone();
            doc.shapes.push(shape);
        }
        let xml = svg(&doc);
        let tree = usvg::roxmltree::Document::parse(&xml)?;
        let mut ids = std::collections::BTreeSet::new();
        for id in tree.descendants().filter_map(|n| n.attribute("id")) {
            assert!(ids.insert(id));
        }
        let paths: Vec<_> = tree
            .descendants()
            .filter(|n| n.has_tag_name("path"))
            .collect();
        assert_eq!(paths.len(), branches.len());
        assert_eq!(paths[0].parent(), paths[1].parent());
        assert_ne!(paths[1].parent(), paths[2].parent());
        assert_ne!(paths[0].parent(), paths[4].parent());
        for (path, branch) in paths.iter().zip(branches) {
            let mut groups = path
                .ancestors()
                .filter(|n| n.has_tag_name("g"))
                .filter_map(|n| n.attribute("data-group"))
                .map(|id| id.parse::<u32>().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(groups.pop(), Some(9));
            groups.reverse();
            assert_eq!(groups, branch);
        }
        Ok(())
    }

    #[test]
    fn svg_layer_runs_preserve_order_and_labels() -> Result<()> {
        let ns = "http://www.inkscape.org/namespaces/inkscape";
        let mut doc = Doc::default();
        doc.layer_names.insert(2, "A & B".into());
        for (name, layer, group) in [
            ("Á <B> \"x\"\n", 2, 9),
            ("B", 2, 9),
            ("C", 1, 0),
            ("D", 2, 9),
        ] {
            let mut shape = Shape::new(name, vec![vec![[0., 0.], [2., 2.]]], INK);
            shape.layer = layer;
            shape.group = group;
            doc.shapes.push(shape);
        }
        let xml = svg(&doc);
        let tree = usvg::roxmltree::Document::parse(&xml)?;
        let layers: Vec<_> = tree
            .root_element()
            .children()
            .filter(|n| n.is_element())
            .collect();
        assert_eq!(layers.len(), 3);
        assert_eq!(layers[0].attribute((ns, "groupmode")), Some("layer"));
        assert_eq!(layers[0].attribute((ns, "label")), Some("A & B"));
        let paths: Vec<_> = tree
            .descendants()
            .filter(|n| n.has_tag_name("path"))
            .collect();
        assert_eq!(paths.len(), 4);
        assert_eq!(paths[0].parent(), paths[1].parent());
        assert_eq!(
            paths[0].parent().unwrap().attribute("data-group"),
            Some("9")
        );
        for (node, shape) in paths.iter().zip(&doc.shapes) {
            assert_eq!(node.attribute((ns, "label")), Some(shape.name.as_str()));
        }
        let selection = String::from_utf8(encode_selection(&doc, &[3], "svg", 96)?)?;
        assert!(selection.contains(r#"inkscape:label="A &amp; B""#));
        Ok(())
    }
    #[test]
    fn radial_gradient_exports() -> Result<()> {
        let rect = Bounds::between([0., 0.], [25.4, 25.4]).rect();
        let mut shape = Shape::new("Gradient", vec![rect], [255, 0, 0]);
        shape.fill = true;
        shape.appearance.gradient = Some([0, 0, 255]);
        shape.appearance.radial_gradient = Some([0.25, 0.5, 0.5, 0.25]);
        shape.appearance.gradient_stops = vec![(0.5, [0, 255, 0])];
        let mut doc = Doc {
            size: [25.4, 25.4],
            shapes: vec![shape],
            marks: false,
            ..Default::default()
        };
        let eps = String::from_utf8(encode(&doc, "eps", 96)?)?;
        assert!(eps.contains("colorimage"));
        doc.shapes[0].appearance.gradient_alpha = vec![100, 50, 100];
        let xml = svg(&doc);
        assert!(xml.contains("<radialGradient"));
        assert!(xml.contains("matrix(0.5 0 0 0.25 0.25 0.5)"));
        assert!(xml.contains(r##"stop-color="#00ff00" stop-opacity="0.5""##));
        let png = image::load_from_memory(&encode(&doc, "png", 100)?)?.to_rgba8();
        assert!(png.get_pixel(25, 50)[0] > 235);
        for (x, y) in [(50, 50), (25, 62)] {
            let pixel = png.get_pixel(x, y);
            assert!(pixel[1] > 235 && pixel[3].abs_diff(128) < 6, "{pixel:?}");
        }
        assert!(png.get_pixel(25, 76)[2] > 245);
        Ok(())
    }

    #[test]
    fn gradient_stop_opacity_exports() -> Result<()> {
        let rect = Bounds::between([0., 0.], [25.4, 25.4]).rect();
        let mut shape = Shape::new("Gradient", vec![rect], [255, 0, 0]);
        shape.fill = true;
        shape.appearance.gradient = Some([0, 0, 255]);
        shape.appearance.gradient_stops = vec![(0.5, [0, 255, 0])];
        shape.appearance.gradient_alpha = vec![0, 50, 80];
        let doc = Doc {
            size: [25.4, 25.4],
            shapes: vec![shape],
            marks: false,
            ..Default::default()
        };
        let xml = svg(&doc);
        for (color, opacity) in [("ff0000", "0"), ("00ff00", "0.5"), ("0000ff", "0.8")] {
            assert!(xml.contains(&format!(
                r##"stop-color="#{color}" stop-opacity="{opacity}""##
            )));
        }
        let png = image::load_from_memory(&encode(&doc, "png", 100)?)?.to_rgba8();
        assert!(png.get_pixel(50, 50)[3].abs_diff(128) <= 3);
        let eps = String::from_utf8(encode(&doc, "eps", 96)?)?;
        assert!(eps.contains("colorimage"));
        Ok(())
    }

    #[test]
    fn multicolor_gradient_exports() -> Result<()> {
        let rect = Bounds::between([0., 0.], [25.4, 25.4]).rect();
        let mut shape = Shape::new("Gradient", vec![rect], [255, 0, 0]);
        shape.fill = true;
        shape.appearance.gradient = Some([0, 0, 255]);
        shape.appearance.gradient_stops = vec![(0.25, [0, 255, 0]), (0.75, [255, 255, 0])];
        let doc = Doc {
            size: [25.4, 25.4],
            shapes: vec![shape],
            marks: false,
            ..Default::default()
        };
        let xml = svg(&doc);
        assert!(xml.contains(r##"<stop offset="0.25" stop-color="#00ff00"/><stop offset="0.75" stop-color="#ffff00"/>"##));
        let png = image::load_from_memory(&encode(&doc, "png", 100)?)?.to_rgb8();
        assert!(png.get_pixel(25, 50)[1] > 245);
        assert!(png.get_pixel(75, 50)[0] > 245);
        assert!(encode(&doc, "pdf", 96)?.starts_with(b"%PDF"));
        let eps = String::from_utf8(encode(&doc, "eps", 96)?)?;
        assert!(eps.contains("/Bounds [0.25 0.75 ] /Encode [0 1 0 1 0 1 ]"));
        assert!(eps.contains("/C0 [0 1 0] /C1 [1 1 0]"));
        Ok(())
    }

    #[test]
    fn eps_compound_gradient() -> Result<()> {
        use crate::curves::Contour;
        let mut outer = Contour::from_path(&Bounds::between([2., 2.], [20., 20.]).rect());
        outer.nodes[0].incoming = Some([3., 8.]);
        let hole = Contour::from_path(&Bounds::between([6., 6.], [9., 9.]).rect());
        let mut shape = Shape::from_curves("Gradient", vec![outer, hole], [255, 0, 0]);
        shape.fill = true;
        shape.appearance.gradient = Some([0, 0, 255]);
        shape.appearance.edge = Some([0, 0, 0]);
        let doc = Doc {
            shapes: vec![shape],
            marks: false,
            ..Default::default()
        };
        let eps = String::from_utf8(encode(&doc, "eps", 96)?)?;
        assert_eq!(eps.matches("moveto").count(), 2);
        assert!(eps.contains("2 20 3 8 2 2 curveto\nclosepath"));
        assert!(eps.contains("eoclip") && eps.contains("/Coords [2 11 20 11]"));
        assert!(eps.contains("/C0 [1 0 0] /C1 [0 0 1]"));
        assert!(eps.contains("shfill\ngrestore") && eps.contains("setdash stroke"));
        assert!(!eps.contains("colorimage"));
        Ok(())
    }

    #[test]
    fn selection_curves() -> Result<()> {
        let input = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><path d="M0 0L1 2"/><path transform="translate(20 30)" d="M0 0 Q3 9 12 0 C10 4 5 2 0 0Z M2 2L3 4"/></svg>"#;
        let doc = Doc {
            marks: true,
            shapes: crate::import::svg(input, &Default::default())?,
            ..Default::default()
        };
        let c = &doc.shapes[1].curves[0];
        assert_eq!(c.nodes.len(), 2);
        assert!(c.closed && c.nodes[0].incoming.is_some());
        assert!((c.nodes[0].outgoing.unwrap()[0] - 22. * 25.4 / 96.).abs() < 1e-5);
        let bytes = encode_selection(&doc, &[1, 1], "svg", 96)?;
        let result = crate::import::svg(&bytes, &Default::default())?;
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].curves.len(), 2);
        assert!(result[0].bbox().min[0].abs() < 0.001);
        assert!(encode_selection(&doc, &[1], "pdf", 96)?.starts_with(b"%PDF"));
        assert_eq!(
            image::load_from_memory(&encode_selection(&doc, &[1], "png", 96)?)?.width(),
            12
        );
        assert!(encode_selection(&doc, &[], "svg", 96).is_err());
        let eps = String::from_utf8(encode(&doc, "eps", 96)?)?;
        assert!(eps.contains("curveto") && eps.contains("eofill") && !eps.contains("colorimage"));
        Ok(())
    }
}

#[test]
fn angled_paint_roundtrip() -> Result<()> {
    let mut s = Shape::new(
        "A",
        vec![Bounds::between([10., 20.], [60., 40.]).rect()],
        [255, 0, 0],
    );
    s.appearance.gradient = Some([0, 0, 255]);
    s.appearance.edge = Some(INK);
    s.appearance.dashed = true;
    s.appearance.dash = [4., 1.5];
    let mut doc = Doc {
        shapes: vec![s],
        ..Default::default()
    };
    for angle in [30., 90., 135., 270.] {
        doc.shapes[0].appearance.gradient_angle = angle;
        let svg = svg(&doc);
        let imported = crate::import::svg(svg.as_bytes(), &Default::default())?;
        let style = &imported[0].appearance;
        assert!((style.gradient_angle - angle).abs() < 0.001, "{style:?}");
        assert!((style.dash[0] - 4.).abs() < 0.001 && (style.dash[1] - 1.5).abs() < 0.001);
        if angle == 90. {
            let eps = String::from_utf8(encode(&doc, "eps", 96)?)?;
            assert!(eps.contains("/Coords [35 20 35 40]") && eps.contains("[4 1.5] 0 setdash"));
            let img = image::load_from_memory(&encode(&doc, "png", 254)?)?.to_rgba8();
            assert!(img.get_pixel(350, 225)[0] > 200);
            assert!(img.get_pixel(350, 375)[2] > 200);
        }
    }
    Ok(())
}
