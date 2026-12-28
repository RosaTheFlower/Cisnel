// SPDX-License-Identifier: GPL-3.0-or-later
use crate::curves::{Contour, Node};
use crate::model::*;
use anyhow::{Context, Result, bail, ensure};
use resvg::{tiny_skia::PathSegment, usvg};
use std::{fs, path::Path as FilePath};

pub fn fonts() -> usvg::Options<'static> {
    let mut opts = usvg::Options::default();
    opts.fontdb_mut().load_system_fonts();
    opts.font_family = "Arial".into();
    opts
}
fn valid_lettering(value: &Lettering) -> bool {
    let style = &value.style;
    !value.content.trim().is_empty()
        && !value.font.trim().is_empty()
        && value.height.is_finite()
        && value.height > 0.
        && style.alignment <= 2
        && (0.5..=4.).contains(&style.leading)
        && (-20.0..=100.).contains(&style.tracking)
        && (-20.0..=200.).contains(&style.word_spacing)
        && [style.scale_x, style.scale_y]
            .iter()
            .all(|v| (10.0..=400.).contains(v))
}

fn svg_lettering(t: &usvg::Text, shape: &Shape) -> Option<Lettering> {
    let [chunk] = t.chunks() else { return None };
    let [span] = chunk.spans() else { return None };
    if !matches!(chunk.text_flow(), usvg::TextFlow::Linear)
        || !matches!(t.writing_mode(), usvg::WritingMode::LeftToRight)
        || t.dx()
            .iter()
            .chain(t.dy())
            .chain(t.rotate())
            .any(|v| *v != 0.)
        || span.text_length().is_some()
        || span.small_caps()
        || span.decoration().overline().is_some()
        || !matches!(span.font().stretch(), usvg::FontStretch::Normal)
        || shape.curves.is_empty()
    {
        return None;
    }
    let family = span.font().families().first()?;
    let font = match family {
        usvg::FontFamily::Named(name) => name.clone(),
        other => other.to_string(),
    };
    let percent = 100. / f64::from(span.font_size().get());
    let value = Lettering {
        size: None,
        content: chunk.text().to_owned(),
        font,
        height: shape.bbox().size()[1],
        style: crate::typography::TextStyle {
            bold: span.font().weight() >= 600,
            italic: !matches!(span.font().style(), usvg::FontStyle::Normal),
            kerning: span.apply_kerning(),
            underline: span.decoration().underline().is_some(),
            strikeout: span.decoration().line_through().is_some(),
            alignment: match chunk.anchor() {
                usvg::TextAnchor::Start => 0,
                usvg::TextAnchor::Middle => 1,
                usvg::TextAnchor::End => 2,
            },
            tracking: f64::from(span.letter_spacing()) * percent,
            word_spacing: f64::from(span.word_spacing()) * percent,
            ..Default::default()
        },
    };
    valid_lettering(&value).then_some(value)
}

fn svg_nodes(
    g: &usvg::Group,
    out: &mut Vec<Shape>,
    parent_opacity: f32,
    viewport: usvg::Transform,
    apply: &dyn Fn(&str, &mut Shape),
) {
    let opacity = parent_opacity * g.opacity().get();
    for node in g.children() {
        match node {
            usvg::Node::Group(group) => svg_nodes(group, out, opacity, viewport, apply),
            usvg::Node::Text(t) => {
                let start = out.len();
                // Os traços do texto não trazem a escala do desenho nem a dos grupos em volta.
                let inside = viewport.pre_concat(t.abs_transform());
                svg_nodes(t.flattened(), out, opacity, inside, apply);
                // Keep usvg's actual outlines even for editable text.
                if let [shape] = &mut out[start..]
                    && let Some(value) = svg_lettering(t, shape)
                {
                    shape.name = value.content.clone();
                    shape.text = Some(value);
                    apply(t.id(), shape);
                }
            }
            usvg::Node::Image(im) if im.is_visible() => {
                use usvg::ImageKind::*;
                let image_id = if im.id().is_empty() { g.id() } else { im.id() };
                let bytes = match im.kind() {
                    JPEG(v) | PNG(v) | WEBP(v) | GIF(v) => v,
                    SVG(tree) => {
                        // Image subtrees have their own coordinate system and ID namespace.
                        svg_nodes(
                            tree.root(),
                            out,
                            opacity,
                            viewport.pre_concat(im.abs_transform()),
                            &|_, shape| apply(image_id, shape),
                        );
                        continue;
                    }
                };
                if let Ok(mut item) = crate::images::bitmap(bytes, 1., "Imagem SVG") {
                    let size = im.size();
                    item.paths = vec![
                        Bounds {
                            min: [0.; 2],
                            max: [size.width() as f64, size.height() as f64],
                        }
                        .rect(),
                    ];
                    item.transform(|[x, y]| {
                        let mut pt = resvg::tiny_skia::Point::from_xy(x as f32, y as f32);
                        viewport.pre_concat(im.abs_transform()).map_point(&mut pt);
                        [pt.x as f64 * 25.4 / 96., pt.y as f64 * 25.4 / 96.]
                    });
                    item.appearance.opacity = (opacity * 100.).round() as u8;
                    apply(image_id, &mut item);
                    out.push(item)
                }
            }
            usvg::Node::Path(p) if p.is_visible() => {
                let map = |mut pt: resvg::tiny_skia::Point| {
                    viewport.pre_concat(p.abs_transform()).map_point(&mut pt);
                    [pt.x as f64 * 25.4 / 96., pt.y as f64 * 25.4 / 96.]
                };
                let mut contours = Vec::new();
                let mut current = Contour::default();
                let mut finish = |c: &mut Contour| {
                    let mut contour = std::mem::take(c);
                    if contour.nodes.len() < 2 {
                        return;
                    }
                    if contour.closed
                        && contour.nodes.len() > 2
                        && contour.nodes[0].point == contour.nodes.last().unwrap().point
                    {
                        let end = contour.nodes.pop().unwrap();
                        contour.nodes[0].incoming = end.incoming;
                    }
                    contours.push(contour);
                };
                for seg in p.data().segments() {
                    match seg {
                        PathSegment::MoveTo(a) => {
                            finish(&mut current);
                            current.nodes.push(Node::corner(map(a)));
                        }
                        PathSegment::LineTo(a) => current.nodes.push(Node::corner(map(a))),
                        PathSegment::QuadTo(a, b) => {
                            let Some(prev) = current.nodes.last_mut() else {
                                continue;
                            };
                            let control = map(a);
                            let elevate =
                                |pt: Pt| std::array::from_fn(|i| (pt[i] + 2. * control[i]) / 3.);
                            prev.outgoing = Some(elevate(prev.point));
                            let mut end = Node::corner(map(b));
                            end.incoming = Some(elevate(end.point));
                            current.nodes.push(end);
                        }
                        PathSegment::CubicTo(a, b, c) => {
                            let Some(prev) = current.nodes.last_mut() else {
                                continue;
                            };
                            prev.outgoing = Some(map(a));
                            let mut end = Node::corner(map(c));
                            end.incoming = Some(map(b));
                            current.nodes.push(end);
                        }
                        PathSegment::Close => current.closed = true,
                    }
                }
                finish(&mut current);
                if contours.is_empty() {
                    continue;
                }
                let paint = p
                    .fill()
                    .map(|f| f.paint())
                    .or_else(|| p.stroke().map(|s| s.paint()));
                let color = match paint {
                    Some(usvg::Paint::Color(c)) => [c.red, c.green, c.blue],
                    _ => INK,
                };
                let mut shape = Shape::from_curves(
                    if p.id().is_empty() { "Vetor" } else { p.id() },
                    contours,
                    color,
                );
                shape.fill = p.fill().is_some();
                shape.appearance.opacity = (100. * opacity).round() as u8;
                if let Some(fill) = p.fill() {
                    shape.appearance.fill_opacity = (100. * fill.opacity().get()).round() as u8;
                }
                if let Some(stroke) = p.stroke() {
                    shape.appearance.stroke_opacity = (100. * stroke.opacity().get()).round() as u8;
                }
                let stops = match paint {
                    Some(usvg::Paint::LinearGradient(g)) => Some(g.stops()),
                    Some(usvg::Paint::RadialGradient(g)) => Some(g.stops()),
                    _ => None,
                };
                if let Some(stops) = stops {
                    let color = |stop: &usvg::Stop| {
                        let c = stop.color();
                        [c.red, c.green, c.blue]
                    };
                    if let Some(first) = stops.first() {
                        shape.color = color(first)
                    }
                    shape.appearance.gradient = stops.last().map(color);
                    // SVG extends the outer colors up to the first and last
                    // offsets. Keep those stops too when inset from the ends.
                    let middle = stops
                        .iter()
                        .enumerate()
                        .filter(|(i, stop)| {
                            (*i != 0 || stop.offset().get() > 0.)
                                && (*i + 1 != stops.len() || stop.offset().get() < 1.)
                        })
                        .take(64);
                    shape.appearance.gradient_stops = middle
                        .clone()
                        .map(|(_, stop)| (stop.offset().get(), color(stop)))
                        .collect();
                    let alpha: Vec<_> = stops
                        .first()
                        .into_iter()
                        .chain(middle.map(|(_, stop)| stop))
                        .chain(stops.last())
                        .map(|stop| (stop.opacity().get() * 100.).round() as u8)
                        .collect();
                    if alpha.iter().any(|&v| v != 100) {
                        shape.appearance.gradient_alpha = alpha;
                    }
                }
                if let Some(usvg::Paint::LinearGradient(gradient)) = paint {
                    // The gradient is normal to the equal-color lines. Transform
                    // this normal by the inverse transpose, including bbox scaling.
                    let transform = viewport
                        .pre_concat(p.abs_transform())
                        .pre_concat(gradient.transform());
                    if let Some(inv) = transform.invert() {
                        let dx = f64::from(gradient.x2() - gradient.x1());
                        let dy = f64::from(gradient.y2() - gradient.y1());
                        let x = f64::from(inv.sx) * dx + f64::from(inv.ky) * dy;
                        let y = f64::from(inv.kx) * dx + f64::from(inv.sy) * dy;
                        if x != 0. || y != 0. {
                            shape.appearance.gradient_angle =
                                y.atan2(x).to_degrees().rem_euclid(360.);
                        }
                    }
                } else if let Some(usvg::Paint::RadialGradient(g)) = paint {
                    let bounds = shape.bbox();
                    let [w, h] = bounds.size();
                    if w > 0. && h > 0. {
                        let mut center = resvg::tiny_skia::Point::from_xy(g.cx(), g.cy());
                        g.transform().map_point(&mut center);
                        let [x, y] = map(center);
                        let t = viewport
                            .pre_concat(p.abs_transform())
                            .pre_concat(g.transform());
                        let r = f64::from(g.r().get()) * 25.4 / 96.;
                        // Axis-aligned extents approximate rotated ellipses.
                        shape.appearance.radial_gradient = Some([
                            ((x - bounds.min[0]) / w).clamp(-10000., 10000.),
                            ((y - bounds.min[1]) / h).clamp(-10000., 10000.),
                            (r * f64::from(t.sx.hypot(t.kx)) / w).clamp(1e-6, 10000.),
                            (r * f64::from(t.ky.hypot(t.sy)) / h).clamp(1e-6, 10000.),
                        ]);
                    }
                }
                if let Some(stroke) = p.stroke() {
                    if shape.fill
                        && let usvg::Paint::Color(c) = stroke.paint()
                    {
                        shape.appearance.edge = Some([c.red, c.green, c.blue]);
                    }
                    let transform = viewport.pre_concat(p.abs_transform());
                    shape.appearance.width =
                        (stroke.width().get() * transform.sx.hypot(transform.ky) * 25.4 / 96.)
                            .clamp(0.01, 100.);
                    if let Some([dash, gap, tail @ ..]) = stroke.dasharray() {
                        let mm = transform.sx.hypot(transform.ky) * 25.4 / 96.;
                        shape.appearance.dashed = true;
                        let length = |v: f32| (v * mm).clamp(0.01, 1000.);
                        shape.appearance.dash = [*dash, *gap].map(length);
                        shape.appearance.dash_tail =
                            tail.iter().take(62).copied().map(length).collect();
                    }
                }
                apply(p.id(), &mut shape);
                out.push(shape);
            }
            _ => {}
        }
    }
}
pub fn svg(data: &[u8], opts: &usvg::Options) -> Result<Vec<Shape>> {
    svg_layers(data, opts, &mut LayerNames::new())
}
pub(crate) fn svg_layers(
    data: &[u8],
    opts: &usvg::Options,
    names: &mut LayerNames,
) -> Result<Vec<Shape>> {
    let decoded;
    let data = if data.starts_with(&[31, 139]) {
        decoded = usvg::decompress_svgz(data)?;
        &decoded[..]
    } else {
        data
    };
    let doc = usvg::roxmltree::Document::parse_with_options(
        std::str::from_utf8(data)?,
        usvg::roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )?;
    // usvg may flatten groups. Keep a link from anonymous graphics to the
    // source XML so their parents survive flattening, including unnamed <g>.
    let source = std::str::from_utf8(data)?;
    let mut tagged = String::new();
    let mut cursor = 0;
    let mut prefix = String::from("cisnel-auto-");
    while source.contains(&prefix) {
        prefix.push('_');
    }
    for node in doc.descendants().filter(|n| {
        n.is_element()
            && n.attribute("id").is_none()
            && matches!(
                n.tag_name().name(),
                "path"
                    | "rect"
                    | "circle"
                    | "ellipse"
                    | "line"
                    | "polygon"
                    | "polyline"
                    | "image"
                    | "text"
                    | "use"
            )
            && n.ancestors().any(|p| p.has_tag_name("g"))
    }) {
        let start = node.range().start;
        let pos = start
            + source[start..]
                .find([' ', '\t', '\r', '\n', '/', '>'])
                .context("Elemento SVG inválido")?;
        tagged.push_str(&source[cursor..pos]);
        tagged.push_str(&format!(r#" id="{prefix}{start}""#));
        cursor = pos;
    }
    let doc = if cursor == 0 {
        doc
    } else {
        tagged.push_str(&source[cursor..]);
        usvg::roxmltree::Document::parse_with_options(
            &tagged,
            usvg::roxmltree::ParsingOptions {
                allow_dtd: true,
                ..Default::default()
            },
        )?
    };
    let tree = usvg::Tree::from_xmltree(&doc, opts)?;
    let mut out = vec![];
    let mut ids = std::collections::HashMap::new();
    let ns = "http://www.inkscape.org/namespaces/inkscape";
    let mut groups = std::collections::HashMap::new();
    let reserved = doc
        .descendants()
        .filter_map(|n| n.attribute("data-group")?.parse::<u32>().ok())
        .collect::<std::collections::HashSet<_>>();
    let mut available = (1..=u32::MAX).filter(|i| !reserved.contains(i));
    for node in doc.descendants().filter(|n| n.is_element()) {
        if let Some(id) = node.attribute("id") {
            ids.insert(id, node);
        }
        if node.has_tag_name("g") && node.attribute((ns, "groupmode")) != Some("layer") {
            let group = node
                .attribute("data-group")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or_else(|| available.next().unwrap());
            if group != 0 {
                groups.insert(node.id(), group);
            }
        }
        if node.attribute((ns, "groupmode")) == Some("layer")
            && let Some(layer) = node
                .attribute("data-layer")
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|id| *id > 0)
            && let Some(label) = node.attribute((ns, "label"))
        {
            names.insert(layer, label.to_owned());
        }
    }
    svg_nodes(
        tree.root(),
        &mut out,
        1.,
        usvg::Transform::identity(),
        &|id, s| {
            let Some(node) = ids.get(id) else { return };
            if let Some(label) = node.attribute((ns, "label")) {
                s.name = label.to_owned();
            }
            if node.has_tag_name("path")
                && !s.curves.is_empty()
                && let Some(text) = node
                    .attribute("data-cisnel-text")
                    .or_else(|| node.attribute("data-rustcut-text"))
                    .or_else(|| node.attribute("data-srust-text"))
                    .and_then(|v| serde_json::from_str::<Lettering>(v).ok())
                    .filter(valid_lettering)
            {
                s.text = Some(text);
            }
            let attr = |key: &str| node.ancestors().find_map(|n| n.attribute(key));
            if let Some(layer) = attr("data-layer").and_then(|v| v.parse::<u32>().ok()) {
                s.layer = layer.max(1);
            }
            if id.starts_with(&prefix) && s.name == id {
                s.name = "Vetor".to_owned();
            }
            let mut hierarchy = node
                .ancestors()
                .skip(1)
                .filter_map(|p| groups.get(&p.id()).copied())
                .collect::<Vec<_>>();
            hierarchy.reverse();
            // Exported leaves repeat the outer group ID for compatibility.
            if hierarchy.is_empty()
                && let Some(group) = node
                    .attribute("data-group")
                    .and_then(|v| v.parse::<u32>().ok())
                && group != 0
            {
                hierarchy.push(group);
            }
            if let Some((&group, children)) = hierarchy.split_first() {
                s.group = group;
                s.subgroups = children.iter().take(63).copied().collect();
            }
            if let Some(action) = [Action::Cut, Action::Score, Action::Draw, Action::Print]
                .into_iter()
                .find(|a| Some(a.name()) == attr("data-action"))
            {
                s.action = action;
            }
        },
    );
    ensure!(!out.is_empty(), "Sem vetores legíveis");
    Ok(out)
}
pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub fn text_shape(
    text: &str,
    font: &str,
    height: f64,
    color: Color,
    opts: &usvg::Options,
) -> Result<Shape> {
    ensure!(!text.trim().is_empty(), "Digite o texto");
    let mut markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="25000" height="{}">"#,
        text.lines().count() * 160 + 120
    );
    for (line, content) in text.lines().enumerate() {
        markup.push_str(&format!(
            r#"<text x="0" y="{}" font-size="120" font-family="{}" xml:space="preserve">{}</text>"#,
            140 + line * 160,
            escape(font),
            escape(content)
        ));
    }
    markup.push_str("</svg>");
    let shapes = svg(markup.as_bytes(), opts)?;
    let mut s = Shape::from_curves(
        text,
        shapes.into_iter().flat_map(|s| s.curves).collect(),
        color,
    );
    s.text = Some(Lettering {
        size: None,
        content: text.into(),
        style: Default::default(),
        font: font.into(),
        height,
    });
    let b = s.bbox();
    let scale = height / b.size()[1].max(0.01);
    s.transform(|[x, y]| [(x - b.min[0]) * scale + 10., (y - b.min[1]) * scale + 10.]);
    Ok(s)
}

#[path = "studio3.rs"]
pub(crate) mod studio3;
#[cfg(test)]
pub use studio3::studio;
pub use studio3::{load_companion, save_companion, studio_page};

fn hpgl(data: &str) -> Result<Vec<Shape>> {
    let mut shapes = Vec::new();
    let mut path = Path::new();
    let mut pos = [0., 0.];
    let (mut down, mut relative, mut pen) = (false, false, 1);
    let flush = |path: &mut Path, pen, shapes: &mut Vec<Shape>| {
        if path.len() > 1 {
            let mut s = Shape::new("HPGL", vec![std::mem::take(path)], INK);
            s.action = match pen {
                2 => Action::Score,
                3 => Action::Draw,
                _ => Action::Cut,
            };
            shapes.push(s);
        }
    };
    for command in data.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let (name, args) = command.split_at_checked(2).context("HPGL inválido")?;
        match name.to_ascii_uppercase().as_str() {
            "IN" => {
                flush(&mut path, pen, &mut shapes);
                down = false;
                relative = false;
                pos = [0., 0.];
                pen = 1;
                continue;
            }
            "SP" => {
                flush(&mut path, pen, &mut shapes);
                pen = args.trim().parse().unwrap_or(1);
                continue;
            }
            "PU" => {
                flush(&mut path, pen, &mut shapes);
                down = false
            }
            "PD" => down = true,
            "PA" => relative = false,
            "PR" => relative = true,
            _ => continue,
        }
        let mut numbers = args
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|v| !v.is_empty())
            .map(str::parse::<f64>);
        while let Some(x) = numbers.next() {
            let mut next = [x? / 40., -numbers.next().context("HPGL sem Y")?? / 40.];
            if relative {
                next[0] += pos[0];
                next[1] += pos[1];
            }
            ensure!(next.iter().all(|n| n.is_finite()), "HPGL inválido");
            if down {
                if path.is_empty() {
                    path.push(pos);
                }
                path.push(next);
            }
            pos = next;
        }
    }
    flush(&mut path, pen, &mut shapes);
    ensure!(!shapes.is_empty(), "HPGL sem linhas");
    Ok(shapes)
}
fn number(fields: &[(i32, &str)], id: i32) -> Result<f64> {
    Ok(fields
        .iter()
        .find(|p| p.0 == id)
        .context("Coordenada DXF ausente")?
        .1
        .parse()?)
}
fn dxf_vertex(fields: &[(i32, &str)]) -> Result<(Pt, f64)> {
    let bulge = fields
        .iter()
        .find(|f| f.0 == 42)
        .map(|f| f.1.parse::<f64>())
        .transpose()?
        .unwrap_or(0.);
    ensure!(bulge.is_finite(), "Curvatura DXF inválida");
    Ok(([number(fields, 10)?, -number(fields, 20)?], bulge))
}

fn dxf_polyline(emit: impl FnOnce(Shape), vertices: &[(Pt, f64)], close: bool) -> Result<()> {
    if vertices.len() < 2 {
        return Ok(());
    }
    let mut nodes = vec![Node::corner(vertices[0].0)];
    for (i, &(a, bulge)) in vertices.iter().enumerate() {
        if i + 1 == vertices.len() && !close {
            break;
        }
        let b = vertices[(i + 1) % vertices.len()].0;
        if a == b {
            continue;
        }
        if bulge.abs() < 1e-10 {
            nodes.push(Node::corner(b));
            continue;
        }
        // DXF stores tan(sweep/4). Inverting Y reverses the sweep.
        let sweep = -4. * bulge.atan().to_degrees();
        let offset = (bulge - bulge.recip()) / 4.;
        let center = [
            (a[0] + b[0]) / 2. - (b[1] - a[1]) * offset,
            (a[1] + b[1]) / 2. + (b[0] - a[0]) * offset,
        ];
        let radius = distance(a, center);
        ensure!(
            radius.is_finite() && sweep.abs() < 360.,
            "Arco DXF inválido"
        );
        let start = (a[1] - center[1]).atan2(a[0] - center[0]).to_degrees();
        let arc = crate::canvas::arc(Bounds::between(center, center).pad(radius), start, sweep);
        nodes.last_mut().unwrap().outgoing = arc.nodes[0].outgoing;
        nodes.extend(arc.nodes.into_iter().skip(1));
        nodes.last_mut().unwrap().point = b;
    }
    if nodes.len() < 2 {
        return Ok(());
    }
    let closed = nodes[0].point == nodes.last().unwrap().point;
    if closed {
        nodes[0].incoming = nodes.pop().unwrap().incoming;
    }
    let mut shape = Shape::from_curves("DXF", vec![Contour { nodes, closed }], INK);
    shape.fill = false;
    emit(shape);
    Ok(())
}
type LayerNames = std::collections::BTreeMap<u32, String>;
// Evaluate each nonempty knot span with de Boor in homogeneous coordinates.
fn dxf_sample_spline(
    points: &[Pt],
    knots: &[f64],
    weights: &[f64],
    degree: usize,
    budget: &mut usize,
) -> Result<Vec<Pt>> {
    ensure!(
        weights.is_empty()
            || (weights.len() == points.len() && weights.iter().all(|w| w.is_finite() && *w > 0.)),
        "Pesos SPLINE inválidos"
    );
    let mut path = Vec::new();
    let mut work = vec![[0.; 3]; degree + 1];
    let steps = if degree == 1 { 1 } else { 16 };
    for span in degree..points.len() {
        let (a, b) = (knots[span], knots[span + 1]);
        if a == b {
            continue;
        }
        let first = usize::from(!path.is_empty());
        *budget = budget
            .checked_sub(steps + 1 - first)
            .context("Limite de amostras SPLINE excedido")?;
        for step in first..=steps {
            let t = if step == steps {
                b
            } else {
                a + (b - a) * (step as f64 / steps as f64)
            };
            for (j, p) in work.iter_mut().enumerate() {
                let i = span - degree + j;
                let w = weights.get(i).copied().unwrap_or(1.);
                *p = [points[i][0] * w, points[i][1] * w, w];
            }
            for r in 1..=degree {
                for j in (r..=degree).rev() {
                    let i = span - degree + j;
                    let alpha = (t - knots[i]) / (knots[i + degree + 1 - r] - knots[i]);
                    work[j] =
                        std::array::from_fn(|k| (1. - alpha) * work[j - 1][k] + alpha * work[j][k]);
                }
            }
            let [x, y, w] = work[degree];
            let point = [x / w, y / w];
            ensure!(
                point.into_iter().all(f64::is_finite),
                "Ponto SPLINE inválido"
            );
            path.push(point);
        }
    }
    Ok(path)
}

#[cfg(test)]
pub fn dxf(content: &str) -> Result<Vec<Shape>> {
    dxf_layers(content, &mut LayerNames::new())
}
// Use the light-background convention for ACI 7. Other indexed shades
// approximate the AutoCAD palette with 24 hues and five brightness levels.
fn dxf_color(fields: &[(i32, &str)], by_layer: Color, by_block: Color) -> Color {
    let value = |code| fields.iter().find(|f| f.0 == code)?.1.parse::<i32>().ok();
    if let Some(rgb @ 0..=0xffffff) = value(420) {
        let [_, r, g, b] = rgb.to_be_bytes();
        return [r, g, b];
    }
    match value(62).unwrap_or(256).unsigned_abs() {
        0 => by_block,
        1 => [255, 0, 0],
        2 => [255, 255, 0],
        3 => [0, 255, 0],
        4 => [0, 255, 255],
        5 => [0, 0, 255],
        6 => [255, 0, 255],
        7 => [0; 3],
        8 => [128; 3],
        9 => [192; 3],
        i @ 10..=249 => {
            let hue = (i / 10 - 1) as usize;
            let high = [255u16, 165, 127, 76, 38][(i as usize % 10) / 2];
            let low = if i % 2 == 1 { high / 2 } else { 0 };
            let step = (hue % 4) as u16;
            let rising = low + (high - low) * step / 4;
            let falling = low + (high - low) * (4 - step) / 4;
            match hue / 4 {
                0 => [high, rising, low],
                1 => [falling, high, low],
                2 => [low, high, rising],
                3 => [low, falling, high],
                4 => [rising, low, high],
                _ => [high, low, falling],
            }
            .map(|v| v as u8)
        }
        i @ 250..=255 => [[51, 80, 105, 130, 190, 255][i as usize - 250]; 3],
        _ => by_layer,
    }
}

#[derive(Clone, Copy)]
struct DxfStroke<'a> {
    color: Color,
    width: Option<f32>,
    dash: Option<(&'a [f64], f64)>,
}

impl<'a> DxfStroke<'a> {
    const DEFAULT: Self = Self {
        color: INK,
        width: None,
        dash: None,
    };

    fn read(
        fields: &[(i32, &str)],
        layer: Self,
        block: Self,
        patterns: &'a std::collections::BTreeMap<String, Vec<f64>>,
    ) -> Self {
        let kind = fields.iter().find(|f| f.0 == 6).map(|f| f.1.to_uppercase());
        let scale = number(fields, 48)
            .ok()
            .filter(|v| v.is_finite() && *v > 0.)
            .unwrap_or(1.);
        let dash = match kind.as_deref() {
            None | Some("BYLAYER") => layer.dash,
            Some("BYBLOCK") => block.dash,
            Some("CONTINUOUS") => None,
            Some(name) => patterns.get(name).map(|v| (v.as_slice(), 1.)),
        }
        .map(|(values, inherited)| (values, inherited * scale));
        // DXF lineweights are hundredths of a millimetre, independent of
        // drawing units and INSERT scaling. Zero means the thinnest stroke.
        let width = match fields
            .iter()
            .find(|f| f.0 == 370)
            .and_then(|f| f.1.parse::<i32>().ok())
        {
            None | Some(-1) => layer.width,
            Some(-2) => block.width,
            Some(0) => Some(0.01),
            Some(value @ 1..=211) => Some(value as f32 / 100.),
            _ => None,
        };
        Self {
            color: dxf_color(fields, layer.color, block.color),
            dash,
            width,
        }
    }
}

fn dxf_layers(content: &str, names: &mut LayerNames) -> Result<Vec<Shape>> {
    let lines: Vec<_> = content.lines().map(str::trim).collect();
    let pairs: Vec<_> = lines
        .as_chunks::<2>()
        .0
        .iter()
        .filter_map(|p| Some((p[0].parse::<i32>().ok()?, p[1])))
        .collect();
    let mut out = vec![];
    let units = pairs
        .windows(2)
        .find(|w| w[0] == (9, "$INSUNITS") && w[1].0 == 70)
        .and_then(|w| w[1].1.parse::<u8>().ok())
        .unwrap_or(0);
    let mm = match units {
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.,
        5 => 10.,
        6 => 1000.,
        7 => 1e6,
        8 => 0.0000254,
        9 => 0.0254,
        10 => 914.4,
        11 => 1e-7,
        12 => 1e-6,
        13 => 0.001,
        14 => 100.,
        15 => 10000.,
        16 => 100000.,
        17 => 1e12,
        18 => 1.495978707e14,
        19 => 9.4607304725808e18,
        20 => 3.085677581491367e19,
        21 => 1200000. / 3937.,
        22 => 100000. / 3937.,
        23 => 3600000. / 3937.,
        24 => 6336000000. / 3937.,
        _ => 1.,
    };
    let reserved: std::collections::BTreeSet<_> = pairs
        .iter()
        .filter(|p| p.0 == 8)
        .filter_map(|p| p.1.parse::<u32>().ok())
        .collect();
    let mut next = 2;
    let mut ids = std::collections::BTreeMap::new();
    let mut poly_layer = 1;
    let mut poly_stroke = DxfStroke::DEFAULT;
    let mut layer_strokes = std::collections::BTreeMap::new();
    let mut poly = vec![];
    let mut close = false;
    let records: Vec<_> = pairs.chunk_by(|_, b| b.0 != 0).collect();
    let mut blocks = std::collections::BTreeMap::new();
    let mut entities = Vec::new();
    let mut block_start = None;
    let name =
        |fields: &[(i32, &str)]| fields.iter().find(|f| f.0 == 2).map(|f| f.1.to_uppercase());
    let line_scale = pairs
        .windows(2)
        .find(|w| w[0] == (9, "$LTSCALE") && w[1].0 == 40)
        .and_then(|w| w[1].1.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.)
        .unwrap_or(1.);
    // Resolve definitions before layers, regardless of table order.
    let mut patterns = std::collections::BTreeMap::new();
    for &record in records.iter().filter(|r| r[0].1 == "LTYPE") {
        let lengths = record
            .iter()
            .filter(|f| f.0 == 49)
            .take(64)
            .map(|f| f.1.parse::<f64>())
            .collect::<Result<Vec<_>, _>>();
        if let (Some(key), Ok(values)) = (name(record), lengths)
            && !values.is_empty()
            && values.len().is_multiple_of(2)
            && values.as_chunks::<2>().0.iter().all(|pair| {
                pair[0].is_finite() && pair[1].is_finite() && pair[0] >= 0. && pair[1] < 0.
            })
        {
            patterns.insert(key, values.into_iter().map(f64::abs).collect::<Vec<_>>());
        }
    }
    for (i, &record) in records.iter().enumerate() {
        match record[0].1 {
            "LAYER" => {
                if let Some(key) = name(record) {
                    layer_strokes.insert(
                        key,
                        DxfStroke::read(record, DxfStroke::DEFAULT, DxfStroke::DEFAULT, &patterns),
                    );
                }
            }
            "BLOCK" => block_start = Some(i),
            "ENDBLK" => {
                if let Some(start) = block_start.take()
                    && let Some(key) = name(records[start])
                {
                    blocks.insert(key, &records[start..i]);
                }
            }
            _ if block_start.is_none() => entities.push(record),
            _ => {}
        }
    }
    // Bound work across all INSERTs, including repeated references to large blocks.
    let mut remaining_fields = 1_000_000usize;
    let mut remaining_samples = 1_000_000usize;
    // Share each instance's ancestry between siblings. Apply transforms inside out.
    use std::rc::Rc;
    struct Instance<'a> {
        key: &'a str,
        parent: Option<Rc<Instance<'a>>>,
        origin: Pt,
        position: Pt,
        scale: Pt,
        rotation: (f64, f64),
        reflect_x: bool,
        stroke: DxfStroke<'a>,
        offset: Pt,
    }
    let mut pending: Vec<_> = entities
        .into_iter()
        .rev()
        .map(|record| (record, "0", None::<Rc<Instance<'_>>>))
        .collect();
    while let Some((fields, inherited, parent)) = pending.pop() {
        let label = fields.iter().find(|f| f.0 == 8).map_or("0", |f| f.1);
        let label = if label == "0" { inherited } else { label };
        let stroke = if fields[0].1 == "SEQEND" {
            poly_stroke
        } else {
            let by_layer = layer_strokes
                .get(&label.to_uppercase())
                .copied()
                .unwrap_or(DxfStroke::DEFAULT);
            DxfStroke::read(
                fields,
                by_layer,
                parent.as_ref().map_or(DxfStroke::DEFAULT, |p| p.stroke),
                &patterns,
            )
        };
        if fields[0].1 == "INSERT" {
            let entity = fields;
            let Some((key, block)) = name(entity).and_then(|key| blocks.get_key_value(&key)) else {
                continue;
            };
            let mut ancestor = parent.as_deref();
            let mut depth = 1;
            while let Some(instance) = ancestor {
                ensure!(instance.key != key, "Referência circular DXF em {key}");
                depth += 1;
                ensure!(depth <= 32, "Profundidade INSERT DXF excede 32");
                ancestor = instance.parent.as_deref();
            }
            let count = |code| -> Result<usize> {
                let value = entity
                    .iter()
                    .find(|f| f.0 == code)
                    .map(|f| f.1.parse::<usize>())
                    .transpose()?
                    .unwrap_or(1);
                ensure!(
                    (1..=10_000).contains(&value),
                    "Dimensão INSERT DXF inválida"
                );
                Ok(value)
            };
            let cols = count(70)?;
            let rows = count(71)?;
            ensure!(
                cols * rows <= 10_000,
                "Matriz INSERT DXF excede 10000 instâncias"
            );
            let fields = block.iter().map(|record| record.len()).sum::<usize>();
            remaining_fields = remaining_fields
                .checked_sub(fields.saturating_mul(cols * rows))
                .context("Expansão de blocos DXF excessiva")?;
            let offset = |code| {
                entity
                    .iter()
                    .find(|f| f.0 == code)
                    .map(|f| f.1.parse::<f64>())
                    .transpose()
            };
            let spacing = [offset(44)?.unwrap_or(0.), offset(45)?.unwrap_or(0.)];
            ensure!(
                (spacing[0] * (cols - 1) as f64).is_finite()
                    && (spacing[1] * (rows - 1) as f64).is_finite(),
                "Espaçamento INSERT DXF inválido"
            );
            let base = block[0];
            let origin = [
                number(base, 10).unwrap_or(0.),
                number(base, 20).unwrap_or(0.),
            ];
            let position = [number(entity, 10)?, number(entity, 20)?];
            let scale = [
                number(entity, 41).unwrap_or(1.),
                number(entity, 42).unwrap_or(1.),
            ];
            let angle = number(entity, 50).unwrap_or(0.).to_radians();
            ensure!(
                origin
                    .into_iter()
                    .chain(position)
                    .chain(scale)
                    .all(f64::is_finite)
                    && angle.is_finite()
                    && !scale.contains(&0.),
                "Transformação DXF inválida"
            );
            // INSERT coordinates are local to the extrusion plane. For -Z
            // the DXF arbitrary axis algorithm gives X = -world X, Y = world Y.
            // Reflect the whole instance, including its insertion point and
            // rotated array offsets, before applying any parent transform.
            let normal = [
                offset(210)?.unwrap_or(0.),
                offset(220)?.unwrap_or(0.),
                offset(230)?.unwrap_or(1.),
            ];
            ensure!(
                normal.iter().all(|v| v.is_finite()) && normal != [0.; 3],
                "Normal INSERT DXF inválida"
            );
            let reflect_x = normal[0] == 0. && normal[1] == 0. && normal[2] < 0.;
            let rotation = angle.sin_cos();
            for index in (0..cols * rows).rev() {
                let instance = Rc::new(Instance {
                    key,
                    parent: parent.clone(),
                    stroke,
                    origin,
                    position,
                    scale,
                    rotation,
                    reflect_x,
                    offset: [
                        (index % cols) as f64 * spacing[0],
                        (index / cols) as f64 * spacing[1],
                    ],
                });
                pending.extend(
                    block[1..]
                        .iter()
                        .rev()
                        .map(|&child| (child, label, Some(instance.clone()))),
                );
            }
            continue;
        }
        let n = |id| number(fields, id);
        let layer = if fields[0].1 == "SEQEND" {
            poly_layer
        } else if let Ok(id) = label.parse::<u32>() {
            id.max(1)
        } else {
            *ids.entry(label.to_lowercase()).or_insert_with(|| {
                while reserved.contains(&next) {
                    next += 1;
                }
                let id = next;
                names.insert(id, label.to_owned());
                next += 1;
                id
            })
        };
        let mut emit = |mut s: Shape| {
            s.layer = layer;
            s.color = stroke.color;
            if let Some(width) = stroke.width {
                s.appearance.width = width;
            }
            if let Some(([dash, gap, tail @ ..], scale)) = stroke.dash {
                let length = |v: f64| (v * scale * mm * line_scale).clamp(0.01, 1000.) as f32;
                s.appearance.dashed = true;
                s.appearance.dash = [*dash, *gap].map(length);
                s.appearance.dash_tail = tail.iter().copied().map(length).collect();
            }
            if parent.is_some() || mm != 1. {
                s.transform(|[mut u, mut v]| {
                    let mut current = parent.as_deref();
                    while let Some(instance) = current {
                        let (sin, cos) = instance.rotation;
                        let dx = (u - instance.origin[0]) * instance.scale[0] + instance.offset[0];
                        let dy = (-v - instance.origin[1]) * instance.scale[1] + instance.offset[1];
                        u = instance.position[0] + dx * cos - dy * sin;
                        if instance.reflect_x {
                            u = -u;
                        }
                        v = -instance.position[1] - dx * sin - dy * cos;
                        current = instance.parent.as_deref();
                    }
                    [u * mm, v * mm]
                });
            }
            out.push(s);
        };
        let path = match fields[0].1 {
            "LINE" => vec![[n(10)?, -n(20)?], [n(11)?, -n(21)?]],
            "ELLIPSE" => {
                use std::f64::consts::TAU;
                let (cx, cy) = (n(10)?, n(20)?);
                let (ax, ay) = (n(11)?, n(21)?);
                let ratio = n(40)?;
                let start = if fields.iter().any(|f| f.0 == 41) {
                    n(41)?
                } else {
                    0.
                };
                let end = if fields.iter().any(|f| f.0 == 42) {
                    n(42)?
                } else {
                    TAU
                };
                let delta = end - start;
                ensure!(
                    [cx, cy, ax.hypot(ay), delta]
                        .into_iter()
                        .all(f64::is_finite)
                        && (ax != 0. || ay != 0.)
                        && ratio > 0.
                        && ratio <= 1.,
                    "Elipse DXF inválida"
                );
                if delta == 0. {
                    continue;
                }
                let sweep = if (delta.abs() - TAU).abs() < 1e-9 {
                    360.
                } else {
                    delta.rem_euclid(TAU).to_degrees()
                };
                let curve = crate::canvas::arc(
                    Bounds::between([-1., -1.], [1., 1.]),
                    start.rem_euclid(TAU).to_degrees(),
                    sweep,
                );
                let mut shape = Shape::from_curves("DXF", vec![curve], INK);
                // Map unit circle onto the DXF axes, then flip Y for the canvas.
                let minor = if n(230).unwrap_or(1.) < 0. {
                    -ratio
                } else {
                    ratio
                };
                shape.transform(|[u, v]| {
                    [cx + ax * u - ay * minor * v, -cy - ay * u - ax * minor * v]
                });
                shape.fill = false;
                emit(shape);
                continue;
            }
            "CIRCLE" | "ARC" => {
                let center = [n(10)?, -n(20)?];
                let r = n(40)?;
                ensure!(r.is_finite() && r > 0., "Raio DXF inválido");
                let (start, sweep) = if fields[0].1 == "CIRCLE" {
                    // Preserve the old circle's top anchor and clockwise winding.
                    (-90., 360.)
                } else {
                    let a = n(50)?;
                    let delta = n(51)? - a;
                    ensure!(delta.is_finite(), "Ângulo DXF inválido");
                    if delta == 0. {
                        continue;
                    }
                    let span = delta.rem_euclid(360.);
                    // DXF arcs run counterclockwise, with Y pointing up.
                    (-a.rem_euclid(360.), if span == 0. { -360. } else { -span })
                };
                let curve =
                    crate::canvas::arc(Bounds::between(center, center).pad(r), start, sweep);
                let mut shape = Shape::from_curves("DXF", vec![curve], INK);
                shape.fill = false;
                emit(shape);
                continue;
            }
            "SPLINE" => {
                let flags = n(70).unwrap_or(0.) as i32;
                let order = n(71)?;
                if !(1.0..=10.0).contains(&order) || order.fract() != 0. {
                    continue;
                }
                let degree = order as usize;
                let points = fields
                    .chunk_by(|_, next| next.0 != 10)
                    .filter(|v| v[0].0 == 10)
                    .map(|v| Ok([number(v, 10)?, -number(v, 20)?]))
                    .collect::<Result<Vec<Pt>>>()?;
                let knots = fields
                    .iter()
                    .filter(|v| v.0 == 40)
                    .map(|v| v.1.parse::<f64>())
                    .collect::<Result<Vec<_>, _>>()?;
                if points.len() <= degree
                    || knots.len() != points.len() + degree + 1
                    || !knots.iter().all(|v| v.is_finite())
                    || !knots.is_sorted()
                    || knots[degree] >= knots[points.len()]
                    || !points.iter().flatten().all(|v| v.is_finite())
                {
                    continue;
                }
                let weights = fields
                    .iter()
                    .filter(|v| v.0 == 41)
                    .map(|v| v.1.parse::<f64>())
                    .collect::<Result<Vec<_>, _>>()?;
                let spans = knots.chunk_by(|a, b| a == b).collect::<Vec<_>>();
                let bezier = degree == 3
                    && flags & 6 == 0
                    && weights.iter().all(|&w| w == 1.)
                    && points.len() % 3 == 1
                    && spans.len() == points.len() / 3 + 1
                    && spans.iter().enumerate().all(|(i, span)| {
                        let endpoint = i == 0 || i + 1 == spans.len();
                        span.len() == if endpoint { 4 } else { 3 }
                    });
                if !bezier {
                    // A discontinuity must not create an artificial cutting line.
                    if spans[1..spans.len() - 1]
                        .iter()
                        .any(|span| span.len() > degree)
                    {
                        continue;
                    }
                    let mut path = dxf_sample_spline(
                        &points,
                        &knots,
                        &weights,
                        degree,
                        &mut remaining_samples,
                    )?;
                    if flags & 3 != 0 && distance(path[0], *path.last().unwrap()) > 1e-8 {
                        path.push(path[0]);
                    }
                    let mut shape = Shape::new("DXF", vec![path], INK);
                    shape.fill = false;
                    emit(shape);
                    continue;
                }
                let mut nodes = vec![Node::corner(points[0])];
                for &[a, b, end] in points[1..].as_chunks::<3>().0 {
                    nodes.last_mut().unwrap().outgoing = Some(a);
                    let mut node = Node::corner(end);
                    node.incoming = Some(b);
                    nodes.push(node);
                }
                let closed = flags & 1 != 0;
                if closed {
                    if distance(points[0], *points.last().unwrap()) > 1e-8 {
                        continue;
                    }
                    nodes[0].incoming = nodes.pop().unwrap().incoming;
                }
                let mut shape = Shape::from_curves("DXF", vec![Contour { nodes, closed }], INK);
                shape.fill = false;
                emit(shape);
                continue;
            }
            "LWPOLYLINE" => {
                let vertices = fields
                    .chunk_by(|_, next| next.0 != 10)
                    .filter(|v| v[0].0 == 10)
                    .map(dxf_vertex)
                    .collect::<Result<Vec<_>>>()?;
                dxf_polyline(emit, &vertices, n(70).unwrap_or(0.) as i32 & 1 == 1)?;
                continue;
            }
            "POLYLINE" => {
                poly_layer = layer;
                poly_stroke = stroke;
                poly.clear();
                close = n(70).unwrap_or(0.) as i32 & 1 == 1;
                continue;
            }
            "VERTEX" => {
                poly.push(dxf_vertex(fields)?);
                continue;
            }
            "SEQEND" => {
                dxf_polyline(emit, &poly, close)?;
                poly.clear();
                continue;
            }
            _ => continue,
        };
        if path.len() > 1 {
            let mut s = Shape::new("DXF", vec![path], INK);
            s.fill = false;
            emit(s)
        }
    }

    ensure!(!out.is_empty(), "Sem entidades DXF compatíveis");
    Ok(out)
}
pub fn trace(data: &[u8], threshold: f64, width: f64, color: Color) -> Result<Shape> {
    let src = image::load_from_memory(data)?;
    let img = if src.width().max(src.height()) > 1600 {
        src.thumbnail(1600, 1600)
    } else {
        src
    }
    .into_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    trace_values(&darkness(&img), [w, h], 255. - threshold, width, color)
}
/// Quanto cada pixel é escuro, de 0 a 255. O transparente conta como claro.
pub fn darkness(img: &image::RgbaImage) -> Vec<f64> {
    img.pixels()
        .map(|p| {
            let [r, g, b, a] = p.0;
            (255. - (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64)) * a as f64 / 255.
        })
        .collect()
}
pub fn trace_values(
    values: &[f64],
    [w, h]: [usize; 2],
    level: f64,
    width: f64,
    color: Color,
) -> Result<Shape> {
    let contours = contour::ContourBuilder::new(w, h, true).contours(values, &[level])?;
    let mut paths = rings(contours[0].geometry());
    // Discard isolated subpixel islands from compression noise.
    paths.retain(|p| {
        p.windows(2)
            .map(|e| e[0][0] * e[1][1] - e[1][0] * e[0][1])
            .sum::<f64>()
            .abs()
            >= 2.
    });
    ensure!(!paths.is_empty(), "Ajuste a sensibilidade");
    let mut shape = Shape::new("Rastreamento", paths, color);
    shape.transform(|p| p.map(|x| x * width / w as f64 + 10.));
    shape.simplify(0.08);
    Ok(shape)
}
/// Formatos de arte que o programa abre.
pub(crate) const ART: &[&str] = &[
    "cisnel", "rustcut", "srust", "studio3", "svg", "svgz", "dxf", "png", "jpg", "jpeg", "gif",
    "bmp", "webp", "tif", "tiff", "psd", "ora", "ai", "eps", "cdr", "pdf", "plt", "hpgl", "pes",
    "dst", "exp", "jef", "xxx",
];
pub(crate) fn supported(ext: &str) -> bool {
    ART.iter().any(|known| known.eq_ignore_ascii_case(ext))
}
#[cfg(test)]
pub fn import(
    file: &FilePath,
    opts: &usvg::Options,
    threshold: f64,
    width: f64,
    color: Color,
) -> Result<Vec<Shape>> {
    Ok(import_with_layers(file, opts, threshold, width, color)?.0)
}
/// Conversor instalado no Windows. A pasta do documento nunca entra na busca.
fn installed_converter(programs: &FilePath, name: &str) -> Option<std::path::PathBuf> {
    if name == "Inkscape" {
        return Some(programs.join("Inkscape/bin/inkscape.com")).filter(|p| p.is_file());
    }
    // As pastas são gs10.08.1, gs9.56.1. Vale a versão maior, comparada por número.
    let version = |folder: &FilePath| -> Option<Vec<u32>> {
        let name = folder.file_name()?.to_str()?.strip_prefix("gs")?;
        name.split('.').map(|n| n.parse().ok()).collect()
    };
    fs::read_dir(programs.join("gs"))
        .ok()?
        .flatten()
        .map(|item| item.path())
        .filter(|p| p.join("bin/gswin64c.exe").is_file())
        .filter_map(|p| Some((version(&p)?, p)))
        .max()
        .map(|(_, p)| p.join("bin/gswin64c.exe"))
}
/// Vale o conversor do pacote ou da pasta de componentes, depois o instalado, depois o do PATH.
fn converter_command(name: &str, component: &str, fallback: &str) -> Result<std::process::Command> {
    let programs = FilePath::new(r"C:\Program Files");
    let app = crate::components::root(component)
        .map(|root| root.join(component))
        .or_else(|| installed_converter(programs, name))
        .or_else(|| (!crate::components::portable()).then(|| fallback.into()))
        .with_context(|| missing_converter(name))?;
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = std::process::Command::new(app);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    Ok(command)
}

fn missing_converter(name: &str) -> String {
    format!("Para abrir este formato, instale o {name}.")
}

fn converter_error(name: &str, error: std::io::Error) -> anyhow::Error {
    if error.kind() == std::io::ErrorKind::NotFound {
        anyhow::anyhow!(missing_converter(name))
    } else {
        anyhow::Error::from(error).context(format!("O {name} não abriu"))
    }
}

pub(crate) fn postscript_pdf(file: &FilePath, dir: &FilePath) -> Result<()> {
    let fallback = if cfg!(windows) { "gswin64c.exe" } else { "gs" };
    let output = converter_command("Ghostscript", "ghostscript/bin/gswin64c.exe", fallback)?
        .current_dir(dir)
        .stdin(fs::File::open(file)?)
        .stdout(std::process::Stdio::null())
        .args([
            "-dSAFER",
            "-dBATCH",
            "-dNOPAUSE",
            "-dEPSCrop",
            "-sDEVICE=pdfwrite",
            "-sOutputFile=source.pdf",
            "-",
        ])
        .output()
        .map_err(|e| converter_error("Ghostscript", e))?;
    ensure!(
        output.status.success() && dir.join("source.pdf").is_file(),
        "Ghostscript não converteu o PostScript. {}",
        String::from_utf8_lossy(&output.stderr)
            .chars()
            .take(500)
            .collect::<String>()
    );
    Ok(())
}

fn inkscape() -> Result<std::process::Command> {
    converter_command("Inkscape", "inkscape/bin/inkscape.com", "inkscape")
}
/// Se há um Inkscape para tentar quando o leitor próprio não basta.
fn has_inkscape() -> bool {
    inkscape().is_ok_and(|mut c| {
        c.arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok()
    })
}
/// O PDF de um PDF, AI ou EPS. `None` para os outros formatos.
pub(crate) fn pdf_data(file: &FilePath, ext: &str, data: &[u8]) -> Result<Option<Vec<u8>>> {
    if !matches!(ext, "pdf" | "ai" | "eps") {
        return Ok(None);
    }
    if ext != "pdf" && !data.starts_with(b"%PDF-") {
        let temp = tempfile::tempdir()?;
        postscript_pdf(file, temp.path())?;
        return Ok(Some(fs::read(temp.path().join("source.pdf"))?));
    }
    Ok(Some(data.to_vec()))
}

pub fn import_with_layers(
    file: &FilePath,
    opts: &usvg::Options,
    threshold: f64,
    width: f64,
    color: Color,
) -> Result<(Vec<Shape>, LayerNames)> {
    let mut layers = LayerNames::new();
    let ext = file
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    ensure!(fs::metadata(file)?.len() < 256_000_000, "Limite de 256 MB");
    let data = fs::read(file)?;
    let mut items = match ext.as_str() {
        "svg" | "svgz" => svg_layers(&data, opts, &mut layers)?,
        "studio3" if let Some(project) = load_companion(file, &data) => {
            layers = project.layer_names;
            project.shapes
        }
        "studio3" => studio3::studio_layers(&data, &mut layers)
            .or_else(|_| crate::images::studio_preview(&data, width).map(|s| vec![s]))?,
        "plt" | "hpgl" => hpgl(&String::from_utf8_lossy(&data))?,
        "psd" | "ora" => crate::arte::layered::open(&data, &ext)?.0.shapes,
        "dxf" => dxf_layers(&String::from_utf8_lossy(&data), &mut layers)?,
        "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif" | "tif" | "tiff" => {
            if threshold > 0. {
                vec![trace(&data, threshold, width, color)?]
            } else {
                let mut photo = crate::images::bitmap(&data, width, "Imagem")?;
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                photo.photo = Some(std::sync::Arc::new(crate::origin::Origin::read(
                    &data, &name,
                )));
                vec![photo]
            }
        }
        "ai" | "eps" | "pdf" | "cdr" => {
            let pdf = pdf_data(file, &ext, &data)?;
            // O próprio programa lê o PDF. O Inkscape, que demora para abrir, fica para o CDR
            // e para o arquivo que não rendeu nenhuma peça.
            if let Some(pdf) = &pdf {
                match crate::pdf::read(pdf.clone(), 0) {
                    Ok(page) if !page.items.is_empty() => {
                        return settled(page.items, layers);
                    }
                    Ok(_) => {}
                    Err(e) if !has_inkscape() => return Err(e),
                    Err(_) => {}
                }
                ensure!(has_inkscape(), "A primeira página deste arquivo está vazia");
            }
            let mut converter = inkscape()?;
            // Keep the PDF alive until Inkscape finishes reading it.
            let temp;
            let source = match &pdf {
                Some(pdf) => {
                    temp = tempfile::tempdir()?;
                    let path = temp.path().join("source.pdf");
                    fs::write(&path, pdf)?;
                    path
                }
                None => std::path::absolute(file)?,
            };
            let output = converter
                .arg(source)
                .args([
                    "--export-plain-svg",
                    "--export-type=svg",
                    "--export-filename=-",
                ])
                .output()
                .map_err(|e| converter_error("Inkscape", e))?;
            ensure!(
                output.status.success(),
                "Inkscape não converteu {ext}. {}",
                String::from_utf8_lossy(&output.stderr)
                    .chars()
                    .take(500)
                    .collect::<String>()
            );
            svg(&output.stdout, opts)?
        }
        _ => bail!("Formato incompatível"),
    };
    settled(std::mem::take(&mut items), layers)
}
/// Traz para a folha o que ficou à esquerda ou acima dela, e confere tudo.
fn settled(mut items: Vec<Shape>, layers: LayerNames) -> Result<(Vec<Shape>, LayerNames)> {
    if let Some(b) = bounds(&items) {
        let offset = b.min.map(|x| if x < 0. { 10. - x } else { 0. });
        for s in &mut items {
            s.translate(offset)
        }
    }
    let doc = Doc {
        shapes: items,
        ..Default::default()
    };
    doc.validate()?;
    Ok((doc.shapes, layers))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    pub machine: String,
    pub pressure: u8,
    pub speed: f64,
    pub blade: u8,
    pub passes: u8,
}

impl Material {
    pub fn applies_to(&self, machine: &str) -> bool {
        let plain = |s: &str| {
            s.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        };
        self.machine.is_empty() || plain(&self.machine) == plain(machine)
    }
    fn from_row(cells: [&str; 6]) -> Option<Self> {
        let [name, machine, blade, pressure, speed, passes] = cells.map(str::trim);
        let within = |text: &str, range: std::ops::RangeInclusive<u8>| {
            text.parse().ok().filter(|v| range.contains(v))
        };
        Some(Self {
            name: Some(name).filter(|n| !n.is_empty())?.into(),
            machine: machine.into(),
            blade: within(blade, 0..=10)?,
            pressure: within(pressure, 1..=40)?,
            speed: crate::speed::read(speed)?,
            passes: within(passes, 1..=10)?,
        })
    }
}

// Starting points for a test cut, selected manually. An empty machine
// identifies a generic profile independent of the installed device catalog.
fn generic_materials() -> Vec<Material> {
    [
        ("Adesivo de papel", 1, 6, 3.),
        ("Cartolina leve", 2, 12, 3.),
        ("Papel comum", 1, 8, 4.),
        ("Vinil adesivo", 1, 5, 3.),
    ]
    .into_iter()
    .map(|(name, blade, pressure, speed)| Material {
        name: format!("{name} (teste)"),
        machine: String::new(),
        pressure,
        speed,
        blade,
        passes: 1,
    })
    .collect()
}

const COLUMNS: [&str; 6] = [
    "nome",
    "maquina",
    "lamina",
    "forca",
    "velocidade",
    "passadas",
];
/// Lê uma tabela separada por `;`, `,` ou tabulação. Devolve também quantas linhas não servem.
fn read_materials(bytes: Vec<u8>) -> (Vec<Material>, usize) {
    // Planilhas antigas gravam em Latin-1.
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|e| e.into_bytes().into_iter().map(char::from).collect());
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let delimiter = *b";\t,"
        .iter()
        .rev()
        .max_by_key(|&&d| first.bytes().filter(|&b| b == d).count())
        .unwrap();
    let rows = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes())
        .into_records();
    let plain = |s: &str| {
        s.trim()
            .to_lowercase()
            .replace(['á', 'â'], "a")
            .replace('ç', "c")
    };
    let (mut order, mut start) = ([0, 1, 2, 3, 4, 5].map(Some), true);
    let (mut good, mut bad) = (Vec::new(), 0);
    for row in rows {
        let row = row.unwrap_or_default();
        if std::mem::take(&mut start) && row.iter().any(|c| plain(c) == COLUMNS[0]) {
            order = COLUMNS.map(|name| row.iter().position(|c| plain(c) == name));
            continue;
        }
        if !row.is_empty() && row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let cells = order.map(|i| i.and_then(|i| row.get(i)).unwrap_or(""));
        match Material::from_row(cells) {
            Some(m) => good.push(m),
            None => bad += 1,
        }
    }
    (good, bad)
}
fn write_materials(items: &[Material]) -> Result<Vec<u8>> {
    let mut out = csv::WriterBuilder::new()
        .delimiter(b';')
        .from_writer(Vec::new());
    out.write_record(COLUMNS)?;
    for m in items {
        let numbers = [
            m.blade.to_string(),
            m.pressure.to_string(),
            crate::speed::show(m.speed),
            m.passes.to_string(),
        ];
        out.write_record([&m.name, &m.machine].into_iter().chain(&numbers))?;
    }
    Ok(out.into_inner()?)
}
fn own_path() -> Result<std::path::PathBuf> {
    Ok(crate::data_dir::dir()?.join("materiais.csv"))
}
/// Perfis genéricos e os da pessoa.
pub fn materials() -> Vec<Material> {
    let mut all = generic_materials();
    if !cfg!(test)
        && let Ok(bytes) = own_path().and_then(|p| Ok(fs::read(p)?))
    {
        all.extend(read_materials(bytes).0);
    }
    all
}
/// Regrava a tabela da pessoa depois de uma mudança.
fn edit_materials(path: &FilePath, edit: impl FnOnce(&mut Vec<Material>)) -> Result<()> {
    let (mut own, bad) = match fs::read(path) {
        Ok(bytes) => read_materials(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(e) => return Err(e).context("Tabela de materiais ilegível"),
    };
    if bad > 0 {
        // A tabela foi editada à mão. Guarda o original antes de regravar.
        fs::copy(path, path.with_extension("csv.bak"))?;
    }
    edit(&mut own);
    own.sort_by(|a, b| a.name.cmp(&b.name));
    fs::create_dir_all(path.parent().context("Pasta inválida")?)?;
    crate::write_atomic(path, &write_materials(&own)?)
}
/// Junta perfis à tabela. O mesmo nome na mesma máquina é substituído.
fn store_materials(path: &FilePath, new: Vec<Material>) -> Result<()> {
    edit_materials(path, |own| {
        for m in new {
            own.retain(|o| o.name != m.name || o.machine != m.machine);
            own.push(m);
        }
    })
}
impl crate::App {
    /// Máquina cujos perfis aparecem na lista. Sem escolha, a máquina atual.
    pub(crate) fn material_machine(&self) -> &str {
        if self.machine.is_empty() {
            &self.fleet.setup.model
        } else {
            &self.machine
        }
    }
    pub(crate) fn keep_material(&mut self) -> Result<()> {
        let name = self.doc.material.trim().to_owned();
        ensure!(!name.is_empty(), "Dê um nome ao material");
        let message = format!("Material “{name}” guardado");
        store_materials(
            &own_path()?,
            vec![Material {
                name,
                machine: self.fleet.setup.model.clone(),
                pressure: self.doc.pressure,
                speed: self.doc.speed,
                blade: self.doc.blade,
                passes: self.doc.passes,
            }],
        )?;
        self.materials = materials();
        self.message = message;
        Ok(())
    }
    /// Perfil escolhido, quando foi a própria pessoa que guardou.
    pub(crate) fn own_material(&self) -> Option<&Material> {
        self.materials
            .iter()
            .skip(generic_materials().len())
            .find(|m| m.name == self.doc.material && m.applies_to(self.material_machine()))
    }
    pub(crate) fn drop_material(&mut self, item: &Material) -> Result<()> {
        edit_materials(&own_path()?, |own| own.retain(|m| m != item))?;
        self.materials = materials();
        self.message = format!("Material “{}” apagado", item.name);
        Ok(())
    }
    pub(crate) fn return_material(&mut self, item: Material) -> Result<()> {
        self.message = format!("Material “{}” de volta", item.name);
        store_materials(&own_path()?, vec![item])?;
        self.materials = materials();
        Ok(())
    }
    pub(crate) fn import_materials(&mut self) -> Result<()> {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Tabela de materiais", &["csv", "tsv", "txt"])
            .pick_file()
        else {
            return Ok(());
        };
        ensure!(fs::metadata(&path)?.len() < 4_000_000, "Limite de 4 MB");
        let (new, bad) = read_materials(fs::read(path)?);
        let good = new.len();
        if good > 0 {
            store_materials(&own_path()?, new)?;
            self.materials = materials();
        }
        self.message = format!("Importados: {good}. Ignorados: {bad}.");
        Ok(())
    }
}

#[test]
fn converters_come_from_the_program_folder_with_the_highest_version() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let programs = temp.path();
    assert!(installed_converter(programs, "Inkscape").is_none());
    assert!(installed_converter(programs, "Ghostscript").is_none());
    for file in [
        "Inkscape/bin/inkscape.com",
        "gs/gs9.56.1/bin/gswin64c.exe",
        "gs/gs10.08.1/bin/gswin64c.exe",
        "gs/gs10.3.0/bin/gswin64c.exe",
        "gs/gs99.0/bin/outro.exe",
        "gs/antigo/bin/gswin64c.exe",
    ] {
        let path = programs.join(file);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, "")?;
    }
    let found = |name| installed_converter(programs, name).unwrap();
    assert_eq!(
        found("Inkscape"),
        programs.join("Inkscape/bin/inkscape.com")
    );
    assert_eq!(
        found("Ghostscript"),
        programs.join("gs/gs10.08.1/bin/gswin64c.exe")
    );
    Ok(())
}
#[test]
fn standalone_materials() {
    let profiles = generic_materials();
    assert!(profiles.len() >= 4);
    for m in &profiles {
        assert!(m.applies_to("cameo") && m.applies_to("portrait"));
        assert!((1..=33).contains(&m.pressure));
        assert!((1. ..=10.).contains(&m.speed));
        assert!((1..=10).contains(&m.blade));
        assert_eq!(m.passes, 1);
    }
    assert_eq!(materials(), profiles);
}

#[test]
fn own_materials_roundtrip_and_reject_bad_rows() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Cisnel/materiais.csv");
    let vinyl = Material {
        name: "Vinil; fosco \"A\"".into(),
        machine: "Cameo4".into(),
        pressure: 9,
        speed: 2.5,
        blade: 0,
        passes: 2,
    };
    store_materials(&path, vec![vinyl.clone()])?;
    assert_eq!(read_materials(fs::read(&path)?), (vec![vinyl.clone()], 0));
    // Vale para a máquina gravada, com ou sem espaço no nome.
    assert!(vinyl.applies_to("Cameo4") && !vinyl.applies_to("Cameo5"));
    let sheet = "\u{feff}Nome\tVelocidade\tForça\tLâmina\tPassadas\tMáquina\nFeltro\t3\t20\t5\t2\tcameo 4\nPapel\t4\t8\t1\t1\t\n";
    let (items, bad) = read_materials(sheet.into());
    assert_eq!((items.len(), bad), (2, 0));
    assert!(items[0].applies_to("Cameo4") && !items[0].applies_to("Portrait3"));
    assert!(items[1].applies_to("Portrait3"));
    assert_eq!(
        (
            items[0].blade,
            items[0].pressure,
            items[0].speed,
            items[0].passes
        ),
        (5, 20, 3., 2)
    );
    // Sem cabeçalho, vale a ordem das colunas. Linhas ruins não derrubam o resto.
    let mixed = "Bom,,2,10,5,1\nLâmina,,11,10,5,1\nForça,,1,41,5,1\nVel,,1,10,0,1\nPassadas,,1,10,5,11\n,,1,10,5,1\ncurta,Cameo4\nletra,,x,10,5,1\n,,,,,\nFim,Cameo4,0,33,10,10\n";
    let (items, bad) = read_materials(mixed.into());
    assert_eq!(
        items.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
        ["Bom", "Fim"]
    );
    assert_eq!(bad, 7);
    // Latin-1 e troca do mesmo material, com cópia da tabela que tinha erro.
    let latin: Vec<u8> = "Algodão;Cameo4;1;5;5;1\nruim"
        .chars()
        .map(|c| c as u8)
        .collect();
    fs::write(&path, &latin)?;
    let mut other = vinyl.clone();
    other.name = "Algodão".into();
    store_materials(&path, vec![vinyl.clone(), other.clone()])?;
    assert_eq!(
        read_materials(fs::read(&path)?),
        (vec![other.clone(), vinyl.clone()], 0)
    );
    assert_eq!(fs::read(path.with_extension("csv.bak"))?, latin);
    // Só o material guardado pela pessoa pode ser apagado.
    let mut app = crate::App::default();
    app.materials.push(vinyl.clone());
    app.machine = "Cameo 4".into();
    app.doc.material = app.materials[0].name.clone();
    assert!(app.own_material().is_none());
    app.doc.material = vinyl.name.clone();
    assert_eq!(app.own_material(), Some(&vinyl));
    edit_materials(&path, |own| own.retain(|m| *m != vinyl))?;
    assert_eq!(read_materials(fs::read(&path)?), (vec![other], 0));
    Ok(())
}

#[test]
fn eps_and_postscript_ai_preserve_size() -> Result<()> {
    if !FilePath::new("target/inkscape/bin/inkscape.com").is_file()
        || !FilePath::new("target/ghostscript/bin/gswin64c.exe").is_file()
    {
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let eps = b"%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 100 60\n10 10 72 36 rectfill\nshowpage\n%%EOF\n";
    for ext in ["eps", "ai"] {
        let file = dir.path().join(format!("arte teste.{ext}"));
        fs::write(&file, eps)?;
        let imported = import(&file, &Default::default(), 0., 100., INK)?;
        let size = bounds(&imported).context("Retângulo ausente")?.size();
        assert!((size[0] - 25.4).abs() < 0.05, "{ext}: {size:?}");
        assert!((size[1] - 12.7).abs() < 0.05, "{ext}: {size:?}");
    }
    Ok(())
}

#[test]
fn pdf_compatible_ai() -> Result<()> {
    let input=br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><path d="M5 5 C10 50 50 50 60 5Z"/></svg>"#;
    let opts = Default::default();
    let doc = Doc {
        shapes: svg(input, &opts)?,
        ..Default::default()
    };
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("arte.ai");
    fs::write(&file, crate::output::encode(&doc, "pdf", 96)?)?;
    let imported = import(&file, &opts, 0., 100., INK)?;
    assert!((bounds(&imported).unwrap().size()[0] - 55. * 25.4 / 96.).abs() < 0.05);
    assert!(
        imported
            .iter()
            .flat_map(|s| &s.curves)
            .flat_map(|c| &c.nodes)
            .any(|n| n.outgoing.is_some())
    );
    Ok(())
}

#[test]
fn svg_nested_groups() -> Result<()> {
    let input = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">
      <g data-group="7"><g><rect width="4" height="4"/><circle id="b" cx="5" cy="5" r="2"/></g>
        <g><path d="M0 0L10 0L10 5Z"/></g><rect data-group="7" width="1" height="1"/></g>
      <g><rect width="3" height="3"/></g></svg>"#;
    let items = svg(input, &Default::default())?;
    assert_eq!(items.len(), 5);
    assert!(items[..4].iter().all(|s| s.group == 7));
    assert_eq!(items[0].subgroups.len(), 1);
    assert_eq!(items[0].subgroups, items[1].subgroups);
    assert_ne!(items[0].subgroups, items[2].subgroups);
    assert!(items[3].subgroups.is_empty());
    assert!(![0, 7].contains(&items[4].group));
    assert_eq!(items[0].name, "Vetor");
    let deep = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{}<rect width="1" height="1"/>{}</svg>"#,
        "<g>".repeat(70),
        "</g>".repeat(70)
    );
    assert_eq!(
        svg(deep.as_bytes(), &Default::default())?[0]
            .subgroups
            .len(),
        63
    );
    Ok(())
}

#[test]
fn svg_embedded_vector() -> Result<()> {
    use base64::Engine;
    let nested = base64::engine::general_purpose::STANDARD.encode(
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <rect id="inside" width="20" height="10" fill="#123456" stroke="red" stroke-width="2"/>
        </svg>"##,
    );
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="100">
        <g opacity="0.5" transform="translate(3 4)">
            <image id="outer" data-layer="7" x="10" y="20" width="40" height="20" xlink:href="data:image/svg+xml;base64,{nested}"/>
        </g></svg>"#
    );
    let shapes = svg(data.as_bytes(), &usvg::Options::default())?;
    assert_eq!(shapes.len(), 1);
    let s = &shapes[0];
    assert_eq!(s.layer, 7);
    assert_eq!(s.color, [0x12, 0x34, 0x56]);
    assert_eq!(s.appearance.opacity, 50);
    assert!(s.curves[0].closed);
    let mm = 25.4 / 96.;
    assert!(distance(s.bbox().min, [13. * mm, 24. * mm]) < 1e-5);
    assert!(distance(s.bbox().size(), [40. * mm, 20. * mm]) < 1e-5);
    assert!((f64::from(s.appearance.width) - 4. * mm).abs() < 1e-5);
    Ok(())
}

#[test]
fn svg_radial_gradient() -> Result<()> {
    let input = br##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300">
        <defs>
          <radialGradient id="g" gradientUnits="userSpaceOnUse" cx="60" cy="95" r="40">
            <stop stop-color="#112233"/>
            <stop offset="25%" stop-color="#445566" stop-opacity=".6"/>
            <stop offset="1" stop-color="#778899" stop-opacity="0"/>
          </radialGradient>
        </defs>
        <rect x="10" y="20" width="200" height="100" fill="url(#g)" transform="translate(240 0) rotate(90)"/>
    </svg>"##;
    let shapes = svg(input, &Default::default())?;
    let a = &shapes[0].appearance;
    assert_eq!(shapes[0].color, [0x11, 0x22, 0x33]);
    assert_eq!(a.gradient, Some([0x77, 0x88, 0x99]));
    assert_eq!(a.gradient_stops, [(0.25, [0x44, 0x55, 0x66])]);
    assert_eq!(a.gradient_alpha, [100, 60, 0]);
    for (got, expected) in a
        .radial_gradient
        .unwrap()
        .into_iter()
        .zip([0.25, 0.25, 0.4, 0.2])
    {
        assert!((got - expected).abs() < 1e-5);
    }
    Ok(())
}

#[test]
fn svg_linear_gradient_angle() -> Result<()> {
    let input = br##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="300">
        <defs>
          <linearGradient id="g" x2="100%" y2="100%">
            <stop stop-color="#123456" stop-opacity="0"/>
            <stop offset="25%" stop-color="#ff8811" stop-opacity=".375"/>
            <stop offset=".75" stop-color="#11ee88"/>
            <stop offset="1" stop-color="#abcdef" stop-opacity=".8"/>
          </linearGradient>
          <linearGradient id="r" gradientUnits="userSpaceOnUse" gradientTransform="rotate(-90)">
            <stop stop-color="red"/><stop offset="1" stop-color="blue"/>
          </linearGradient>
        </defs>
        <rect width="200" height="100" fill="url(#g)" transform="rotate(90 100 100)"/>
        <rect width="100" height="100" fill="url(#r)" stroke="red" stroke-dasharray="12 6 3 6" transform="scale(2)"/>
    </svg>"##;
    let shapes = svg(input, &Default::default())?;
    assert_eq!(shapes[0].color, [0x12, 0x34, 0x56]);
    assert_eq!(shapes[0].appearance.gradient, Some([0xab, 0xcd, 0xef]));
    assert_eq!(
        shapes[0].appearance.gradient_stops,
        vec![(0.25, [0xff, 0x88, 0x11]), (0.75, [0x11, 0xee, 0x88])]
    );
    assert_eq!(shapes[0].appearance.gradient_alpha, [0, 38, 100, 80]);
    assert!(shapes[1].appearance.gradient_alpha.is_empty());
    assert!(shapes[1].appearance.gradient_stops.is_empty());
    let expected = 90. + 2_f64.atan().to_degrees();
    assert!((shapes[0].appearance.gradient_angle - expected).abs() < 1e-4);
    assert!(shapes[1].appearance.dashed);
    assert_eq!(shapes[1].appearance.dash_tail.len(), 2);
    assert!((shapes[1].appearance.dash_tail[0] - 1.5875).abs() < 1e-4);
    assert!((shapes[1].appearance.dash_tail[1] - 3.175).abs() < 1e-4);
    let [dash, gap] = shapes[1].appearance.dash;
    assert!((dash - 6.35).abs() < 1e-4 && (gap - 3.175).abs() < 1e-4);
    assert!((shapes[1].appearance.gradient_angle - 270.).abs() < 1e-4);
    Ok(())
}

#[test]
fn dxf_bulge_curves() -> Result<()> {
    let shapes = dxf(
        "0\nLWPOLYLINE\n70\n0\n10\n0\n20\n0\n42\n1\n10\n10\n20\n0\n42\n2\n0\nPOLYLINE\n70\n1\n0\nVERTEX\n10\n0\n20\n0\n0\nVERTEX\n10\n10\n20\n0\n42\n-1\n0\nSEQEND\n0\nEOF",
    )?;
    assert_eq!(shapes.len(), 2);
    let open = &shapes[0].curves[0];
    assert!(!open.closed);
    assert_eq!(open.nodes.len(), 3);
    assert!(distance(open.nodes[1].point, [5., 5.]) < 1e-8);
    let closed = &shapes[1].curves[0];
    assert!(closed.closed);
    assert!(closed.nodes[0].incoming.is_some());
    assert!(distance(closed.nodes[2].point, [5., 5.]) < 1e-8);
    Ok(())
}

#[test]
fn dxf_linetypes() -> Result<()> {
    let shapes = dxf(concat!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n9\n$LTSCALE\n40\n2\n0\nENDSEC\n",
        "0\nLAYER\n2\nVinil\n6\nPicote\n",
        "0\nLTYPE\n2\nPICOTE\n73\n4\n49\n0.5\n74\n0\n49\n-0.25\n74\n0\n49\n0.125\n49\n-0.25\n",
        "0\nLINE\n8\nvinil\n10\n0\n20\n0\n11\n1\n21\n1\n",
        "0\nLINE\n8\nvinil\n6\nCONTINUOUS\n10\n0\n20\n0\n11\n1\n21\n1\n",
        "0\nCIRCLE\n6\npicote\n48\n0.5\n10\n0\n20\n0\n40\n1\n",
        "0\nBLOCK\n2\nB\n0\nLINE\n6\nBYBLOCK\n10\n0\n20\n0\n11\n1\n21\n1\n0\nENDBLK\n",
        "0\nINSERT\n2\nB\n6\npicote\n10\n0\n20\n0\n0\nEOF"
    ))?;
    assert_eq!(shapes.len(), 4);
    for i in [0, 3] {
        assert!(shapes[i].appearance.dashed);
        assert_eq!(shapes[i].appearance.dash, [25.4, 12.7]);
        assert_eq!(shapes[i].appearance.dash_tail, [6.35, 12.7]);
    }
    assert!(!shapes[1].appearance.dashed);
    assert!(shapes[2].appearance.dashed);
    assert_eq!(shapes[2].appearance.dash, [12.7, 6.35]);
    assert_eq!(shapes[2].appearance.dash_tail, [3.175, 6.35]);
    Ok(())
}

#[test]
fn dxf_lineweights() -> Result<()> {
    let shapes = dxf(concat!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n",
        "0\nLAYER\n2\nVinil\n370\n35\n",
        "0\nBLOCK\n2\nB\n0\nLINE\n370\n-2\n10\n0\n20\n0\n11\n1\n21\n1\n",
        "0\nLINE\n8\n0\n370\n-1\n10\n0\n20\n0\n11\n1\n21\n2\n0\nENDBLK\n",
        "0\nINSERT\n2\nB\n8\nVINIL\n41\n2\n370\n50\n10\n0\n20\n0\n",
        "0\nCIRCLE\n8\nVinil\n370\n25\n10\n0\n20\n0\n40\n1\n",
        "0\nPOLYLINE\n8\nVinil\n0\nVERTEX\n10\n0\n20\n0\n0\nVERTEX\n10\n2\n20\n0\n0\nSEQEND\n",
        "0\nLINE\n8\nVinil\n370\n-3\n10\n0\n20\n0\n11\n1\n21\n1\n0\nEOF"
    ))?;
    let widths = shapes
        .iter()
        .map(|s| s.appearance.width)
        .collect::<Vec<_>>();
    assert_eq!(widths, [0.5, 0.35, 0.25, 0.35, Appearance::default().width]);
    Ok(())
}

#[test]
fn dxf_stroke_colors() -> Result<()> {
    let shapes = dxf(concat!(
        "0\nLAYER\n2\nVinil\n62\n3\n",
        "0\nBLOCK\n2\nB\n0\nLINE\n62\n0\n10\n0\n20\n0\n11\n1\n21\n1\n",
        "0\nLINE\n8\n0\n62\n256\n10\n0\n20\n0\n11\n1\n21\n2\n0\nENDBLK\n",
        "0\nINSERT\n2\nB\n8\nVINIL\n62\n5\n10\n0\n20\n0\n",
        "0\nCIRCLE\n8\nVinil\n62\n1\n420\n1193046\n10\n0\n20\n0\n40\n1\n",
        "0\nPOLYLINE\n62\n30\n0\nVERTEX\n10\n0\n20\n0\n0\nVERTEX\n10\n2\n20\n0\n0\nSEQEND\n",
        "0\nLINE\n10\n0\n20\n0\n11\n1\n21\n1\n0\nEOF"
    ))?;
    let colors = shapes.iter().map(|s| s.color).collect::<Vec<_>>();
    assert_eq!(
        colors,
        [
            [0, 0, 255],
            [0, 255, 0],
            [0x12, 0x34, 0x56],
            [255, 127, 0],
            INK
        ]
    );
    Ok(())
}

#[test]
fn dxf_nested_inserts() -> Result<()> {
    let source = concat!(
        "0\nBLOCK\n2\nA\n0\nINSERT\n2\nB\n10\n2\n20\n1\n70\n2\n44\n5\n0\nENDBLK\n",
        "0\nBLOCK\n2\nB\n0\nLINE\n10\n0\n20\n0\n11\n1\n21\n0\n0\nENDBLK\n",
        "0\nINSERT\n2\nA\n8\n8\n10\n1\n20\n2\n41\n3\n50\n90\n0\nEOF"
    );
    let shapes = dxf(source)?;
    assert_eq!(shapes.len(), 2);
    assert!(shapes.iter().all(|s| s.layer == 8));
    assert!(distance(shapes[0].paths[0][0], [0., -8.]) < 1e-8);
    assert!(distance(shapes[1].paths[0][1], [0., -26.]) < 1e-8);
    let cycle = source.replace("0\nLINE", "0\nINSERT\n2\nA");
    assert!(dxf(&cycle).err().unwrap().to_string().contains("circular"));
    let huge = source
        .replace("70\n2", "70\n10000")
        .replace("8\n8", "70\n10000");
    assert!(dxf(&huge).err().unwrap().to_string().contains("excessiva"));
    let mut deep = String::from("0\nINSERT\n2\n0\n10\n0\n20\n0\n");
    for i in 0..33 {
        deep.push_str(&format!(
            "0\nBLOCK\n2\n{i}\n0\nINSERT\n2\n{}\n10\n0\n20\n0\n0\nENDBLK\n",
            i + 1
        ));
    }
    assert!(
        dxf(&deep)
            .err()
            .unwrap()
            .to_string()
            .contains("Profundidade")
    );
    Ok(())
}

#[test]
fn dxf_insert_array() -> Result<()> {
    let base = concat!(
        "0\nBLOCK\n2\nA\n0\nLINE\n10\n0\n20\n0\n11\n1\n21\n0\n0\nENDBLK\n",
        "0\nINSERT\n2\nA\n10\n1\n20\n2\n41\n3\n50\n90\n44\n5\n45\n7\n"
    );
    let shapes = dxf(&format!("{base}70\n2\n71\n2\n0\nEOF"))?;
    assert_eq!(shapes.len(), 4);
    for (shape, point) in shapes
        .iter()
        .zip([[1., -2.], [1., -7.], [-6., -2.], [-6., -7.]])
    {
        assert!(distance(shape.paths[0][0], point) < 1e-8);
        assert!(distance(shape.paths[0][1], [point[0], point[1] - 3.]) < 1e-8);
    }
    for invalid in ["70\n0", "71\n-1", "70\n101\n71\n100", "70\n10001"] {
        assert!(dxf(&format!("{base}{invalid}\n0\nEOF")).is_err());
    }
    Ok(())
}

#[test]
fn dxf_negative_extrusion_nested_array() -> Result<()> {
    let source = concat!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n5\n0\nENDSEC\n",
        "0\nBLOCK\n2\nPart\n10\n1\n20\n2\n",
        "0\nLINE\n10\n1\n20\n2\n11\n3\n21\n3\n0\nENDBLK\n",
        "0\nBLOCK\n2\nAssembly\n0\nINSERT\n2\nPart\n10\n10\n20\n20\n",
        "41\n2\n42\n3\n50\n90\n71\n2\n45\n5\n210\n0\n220\n0\n230\n-1\n0\nENDBLK\n",
        "0\nINSERT\n2\nAssembly\n10\n30\n20\n5\n0\nEOF"
    );
    let shapes = dxf(source)?;
    assert_eq!(shapes.len(), 2);
    for (shape, x) in shapes.iter().zip([200., 250.]) {
        assert!(distance(shape.paths[0][0], [x, -250.]) < 1e-8);
        assert!(distance(shape.paths[0][1], [x + 30., -290.]) < 1e-8);
    }
    assert!(dxf(&source.replace("230\n-1", "230\n0")).is_err());
    Ok(())
}

#[test]
fn dxf_block_instances() -> Result<()> {
    let shapes = dxf(concat!(
        "0\nBLOCK\n2\nPart\n10\n1\n20\n2\n",
        "0\nLINE\n8\n0\n10\n1\n20\n2\n11\n3\n21\n3\n0\nENDBLK\n",
        "0\nINSERT\n2\nPART\n8\n5\n10\n10\n20\n20\n41\n2\n42\n3\n50\n90\n",
        "0\nINSERT\n2\nPart\n10\n0\n20\n0\n0\nEOF"
    ))?;
    assert_eq!(shapes.len(), 2);
    assert_eq!(shapes[0].layer, 5);
    assert!(distance(shapes[0].paths[0][0], [10., -20.]) < 1e-8);
    assert!(distance(shapes[0].paths[0][1], [7., -24.]) < 1e-8);
    assert!(distance(shapes[1].paths[0][1], [2., -1.]) < 1e-8);
    Ok(())
}

#[test]
fn dxf_rotated_ellipses() -> Result<()> {
    let base = "0\nELLIPSE\n10\n2\n20\n3\n11\n4\n21\n2\n40\n0.5\n";
    let shapes = dxf(&format!(
        "{base}{base}41\n4.71238898038469\n42\n1.5707963267948966\n0\nEOF"
    ))?;
    assert_eq!(shapes.len(), 2);
    let full = &shapes[0].curves[0];
    assert!(full.closed && !shapes[0].fill);
    assert!(distance(full.nodes[1].point, [1., -5.]) < 1e-8);
    let arc = &shapes[1].curves[0];
    assert!(!arc.closed && arc.nodes[0].outgoing.is_some());
    assert_eq!(arc.nodes.len(), 3);
    for (node, point) in arc.nodes.iter().zip([[3., -1.], [6., -5.], [1., -5.]]) {
        assert!(distance(node.point, point) < 1e-8);
    }
    Ok(())
}

#[test]
fn dxf_editable_arc_and_circle() -> Result<()> {
    let shapes = dxf(
        "0\nARC\n10\n2\n20\n3\n40\n5\n50\n270\n51\n90\n0\nCIRCLE\n10\n2\n20\n3\n40\n5\n0\nEOF",
    )?;
    assert_eq!(shapes.len(), 2);
    assert!(shapes.iter().all(|s| !s.fill));
    let arc = &shapes[0].curves[0];
    assert!(!arc.closed);
    assert_eq!(arc.nodes.len(), 3);
    assert!(arc.nodes[0].outgoing.is_some());
    for (node, point) in arc.nodes.iter().zip([[2., 2.], [7., -3.], [2., -8.]]) {
        assert!(distance(node.point, point) < 1e-8);
    }
    let circle = &shapes[1].curves[0];
    assert!(circle.closed);
    assert_eq!(circle.nodes.len(), 4);
    assert!(
        circle
            .nodes
            .iter()
            .all(|n| n.incoming.is_some() && n.outgoing.is_some())
    );
    assert!(distance(circle.nodes[0].point, [2., -8.]) < 1e-8);
    assert!(distance(circle.nodes[1].point, [7., -3.]) < 1e-8);
    Ok(())
}

#[test]
fn dxf_inch_layers() -> Result<()> {
    let mut names = LayerNames::new();
    let shapes = dxf_layers(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n0\nLINE\n8\nVinil\n10\n0\n20\n0\n11\n1\n21\n0\n0\nCIRCLE\n8\nVINIL\n10\n0\n20\n0\n40\n1\n0\nLINE\n8\n2\n10\n0\n20\n0\n11\n1\n21\n1\n",
        &mut names,
    )?;
    assert_eq!(names[&shapes[0].layer], "Vinil");
    assert_eq!(shapes[0].layer, shapes[1].layer);
    assert_ne!(shapes[0].layer, shapes[2].layer);
    assert_eq!(shapes[2].layer, 2);
    assert!((shapes[0].bbox().size()[0] - 25.4).abs() < 1e-6);
    assert!((shapes[1].bbox().size()[1] - 50.8).abs() < 1e-6);
    Ok(())
}
#[test]
fn svg_text_follows_the_scale_of_the_drawing() -> Result<()> {
    let opts = fonts();
    let one = |head: &str| -> Result<Bounds> {
        let text = r#"<text x="10" y="30" font-family="Arial" font-size="20">Festa</text>"#;
        let head = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {head}>{text}</svg>"#);
        Ok(svg(head.as_bytes(), &opts)?[0].bbox())
    };
    let small = one(r#"width="100mm" height="50mm" viewBox="0 0 100 50""#)?;
    let big = one(r#"width="200mm" height="100mm" viewBox="0 0 100 50""#)?;
    for k in 0..2 {
        assert!((big.size()[k] / small.size()[k] - 2.).abs() < 1e-3);
        assert!((big.min[k] / small.min[k] - 2.).abs() < 1e-3);
    }
    // Letras de 20 mm em uma folha medida em milímetros.
    assert!((10. ..20.).contains(&small.size()[1]), "{small:?}");
    Ok(())
}
#[test]
fn svg_editable_text() -> Result<()> {
    let opts = fonts();
    let shapes=svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="100">
        <text x="100" y="30" text-anchor="middle" font-family="Arial" font-weight="bold" font-size="20">A &amp; B</text>
        <text x="10" y="70" font-family="Arial" font-size="20">X<tspan fill="red">Y</tspan></text>
    </svg>"#,&opts)?;
    let text = shapes[0].text.as_ref().context("Texto simples")?;
    assert_eq!(text.content, "A & B");
    assert_eq!(text.font, "Arial");
    assert!(text.style.bold);
    assert_eq!(text.style.alignment, 1);
    assert!(shapes.len() > 1);
    assert!(
        shapes[1..]
            .iter()
            .all(|s| s.text.is_none() && !s.curves.is_empty())
    );
    assert_eq!(text.height, shapes[0].bbox().size()[1]);
    Ok(())
}

#[test]
fn svg_path_lettering() -> Result<()> {
    let shapes=svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">
    <path id="a" data-cisnel-text='{"content":"ABC","font":"Arial","height":10}' d="M0 0L20 0L20 10Z"/>
    <path id="b" data-cisnel-text='{"content":"ABC","font":"Arial","height":-10}' d="M0 0L20 0L20 10Z"/>
    </svg>"#,&Default::default())?;
    assert_eq!(shapes[0].text.as_ref().unwrap().content, "ABC");
    assert!(shapes[1].text.is_none());
    assert_eq!(shapes[0].paths, shapes[1].paths);
    Ok(())
}

#[test]
fn old_svg_text_is_editable() -> Result<()> {
    let mut app = crate::App::default();
    app.text_style.bold = true;
    let shape = app.styled_text("Olá & \"tchau\"", INK)?;
    let doc = Doc {
        shapes: vec![shape],
        ..Default::default()
    };
    let new = crate::output::svg(&doc);
    let old =
        ["data-rustcut-text", "data-srust-text"].map(|name| new.replace("data-cisnel-text", name));
    assert!(!old.contains(&new));
    for xml in [&new, &old[0], &old[1]] {
        let shapes = svg(xml.as_bytes(), &Default::default())?;
        assert_eq!(shapes[0].text, doc.shapes[0].text);
    }
    Ok(())
}
#[test]
fn svg_metadata_import() -> Result<()> {
    let mut names = LayerNames::new();
    let shapes=svg_layers(br#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="10" height="10"><g data-layer="3" inkscape:groupmode="layer" inkscape:label="Teste"><g data-group="7"><path id="a" inkscape:label="A &amp; B" data-action="Vincar" d="M0 0L9 0L9 9Z"/></g></g></svg>"#,&Default::default(),&mut names)?;
    assert_eq!(names[&3], "Teste");
    assert_eq!(shapes[0].layer, 3);
    assert_eq!(shapes[0].group, 7);
    assert_eq!(shapes[0].name, "A & B");
    assert!(shapes[0].action == Action::Score);
    Ok(())
}
#[test]
fn dxf_sampled_splines() -> Result<()> {
    let mut input = String::from("0\nSPLINE\n71\n3\n");
    for k in [0, 0, 0, 0, 1, 2, 2, 2, 2] {
        input.push_str(&format!("40\n{k}\n"));
    }
    for [x, y] in [[0, 0], [1, 2], [2, 4], [3, 2], [4, 0]] {
        input.push_str(&format!("10\n{x}\n20\n{y}\n"));
    }
    let shapes = dxf(&input)?;
    let path = &shapes[0].paths[0];
    assert_eq!(path.len(), 33);
    assert!(distance(path[16], [2., -3.]) < 1e-8);
    assert_eq!(path[32], [4., 0.]);
    let quarter = concat!(
        "0\nSPLINE\n70\n4\n71\n2\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n",
        "41\n1\n41\n0.7071067811865476\n41\n1\n10\n1\n20\n0\n10\n1\n20\n1\n10\n0\n20\n1\n"
    );
    let arc = dxf(quarter)?;
    assert!(
        arc[0].paths[0]
            .iter()
            .all(|&p| (distance(p, [0., 0.]) - 1.).abs() < 1e-8)
    );
    assert!(dxf(&quarter.replace("41\n1", "41\n0")).is_err());
    Ok(())
}

#[test]
fn dxf_closed_spline() -> Result<()> {
    let mut input = String::from("0\nSPLINE\n70\n9\n71\n3\n");
    for k in [0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 2] {
        input.push_str(&format!("40\n{k}\n"));
    }
    for [x, y] in [[0, 0], [1, 2], [3, 2], [4, 0], [3, -2], [1, -2], [0, 0]] {
        input.push_str(&format!("10\n{x}\n20\n{y}\n"));
    }
    let shapes = dxf(&input)?;
    let c = &shapes[0].curves[0];
    assert!(c.closed);
    assert_eq!(c.nodes.len(), 2);
    assert_eq!(c.nodes[0].incoming, Some([1., 2.]));
    assert_eq!(c.nodes[0].outgoing, Some([1., -2.]));
    Ok(())
}
