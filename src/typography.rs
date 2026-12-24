// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikeout: bool,
    pub vertical: bool,
    pub kerning: bool,
    pub alignment: usize,
    pub tracking: f64,
    pub word_spacing: f64,
    pub leading: f64,
    pub scale_x: f64,
    pub scale_y: f64,
}
impl Default for TextStyle {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strikeout: false,
            vertical: false,
            kerning: true,
            alignment: 0,
            tracking: 0.,
            word_spacing: 0.,
            leading: 1.33,
            scale_x: 100.,
            scale_y: 100.,
        }
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
// Recover the placement from corresponding glyph nodes. Flattened curves can
// change their sample count when scaled, so prefer the original Bézier nodes.
pub(crate) fn placement(source: &Shape, placed: &Shape) -> Option<impl Fn(Pt) -> Pt + use<>> {
    let points = |shape: &Shape| -> Vec<Pt> {
        if source.curves.is_empty() || placed.curves.is_empty() {
            shape.paths.iter().flatten().copied().collect()
        } else {
            shape
                .curves
                .iter()
                .flat_map(|c| c.nodes.iter().map(|n| n.point))
                .collect()
        }
    };
    let a = points(source);
    let b = points(placed);
    if a.len() != b.len() || a.len() < 3 {
        return None;
    }
    let sub = |p: Pt, q: Pt| [p[0] - q[0], p[1] - q[1]];
    let cross = |p: Pt, q: Pt| p[0] * q[1] - p[1] * q[0];
    let origin = a[0];
    let farthest = |measure: fn(Pt) -> f64| {
        (1..a.len())
            .max_by(|&i, &j| measure(sub(a[i], origin)).total_cmp(&measure(sub(a[j], origin))))
    };
    let i = farthest(|[x, y]| x * x + y * y)?;
    let u = sub(a[i], origin);
    let area = |k: usize| cross(u, sub(a[k], origin)).abs();
    let j = (1..a.len()).max_by(|&k, &l| area(k).total_cmp(&area(l)))?;
    let v = sub(a[j], origin);
    let det = cross(u, v);
    let base = b[0];
    let du = sub(b[i], base);
    let dv = sub(b[j], base);
    if det.abs() < 1e-9 || cross(du, dv).abs() < 1e-9 {
        return None;
    }
    let map = move |p: Pt| -> Pt {
        let q = sub(p, origin);
        let x = cross(q, v) / det;
        let y = cross(u, q) / det;
        std::array::from_fn(|k| base[k] + x * du[k] + y * dv[k])
    };
    a.into_iter()
        .zip(b)
        .all(|(p, q)| {
            let [x, y] = sub(map(p), q);
            x.hypot(y) < 0.001
        })
        .then_some(map)
}

// usvg appends Serif when a named family is unavailable. Resolve the requested
// family first so editing never silently replaces stored cutting contours.
fn installed_font<'a>(fonts: &'a resvg::usvg::Options<'_>, requested: &str) -> Option<&'a str> {
    use resvg::usvg::fontdb::Family;
    let requested = requested.trim();
    let db = &fonts.fontdb;
    let name = match requested.to_ascii_lowercase().as_str() {
        "serif" => db.family_name(&Family::Serif),
        "sans-serif" => db.family_name(&Family::SansSerif),
        "monospace" => db.family_name(&Family::Monospace),
        "cursive" => db.family_name(&Family::Cursive),
        "fantasy" => db.family_name(&Family::Fantasy),
        _ => requested,
    };
    db.faces()
        .flat_map(|face| &face.families)
        .map(|(family, _)| family.as_str())
        .find(|family| family.eq_ignore_ascii_case(name))
}

impl App {
    pub fn update_text(&self, selected: &mut Shape) -> Result<()> {
        let old = selected.text.as_ref().context("Selecione um texto")?;
        ensure!(
            installed_font(&self.fonts, &old.font).is_some(),
            "Fonte ausente “{}”. Os contornos foram mantidos. No painel Texto, escolha uma fonte e use “Substituir fonte” antes de atualizar.",
            old.font
        );
        let mut next = self.styled_text(&self.text, selected.color)?;
        let transform = self
            .render_lettering(old, selected.color)
            .ok()
            .and_then(|original| placement(&original, selected));
        if let Some(map) = transform {
            next.transform(map);
        } else {
            let origin = selected.bbox().min;
            let p = next.bbox().min;
            next.translate([origin[0] - p[0], origin[1] - p[1]]);
        }
        selected.text = next.text;
        selected.name = next.name;
        selected.curves = next.curves;
        selected.paths = next.paths;
        Ok(())
    }
    fn replace_missing_font(&mut self) -> Result<()> {
        let [index] = self.sel[..] else {
            anyhow::bail!("Selecione um texto");
        };
        let mut shape = self.doc.shapes[index].clone();
        let settings = shape.text.as_mut().context("Selecione um texto")?;
        ensure!(
            installed_font(&self.fonts, &settings.font).is_none(),
            "A fonte original está disponível"
        );
        settings.font.clone_from(&self.font);
        let mut rendered = self.render_lettering(settings, shape.color)?;
        // Without the original glyphs, placement cannot recover an affine map.
        let origin = shape.bbox().min;
        let p = rendered.bbox().min;
        rendered.translate([origin[0] - p[0], origin[1] - p[1]]);
        shape.curves = rendered.curves;
        shape.paths = rendered.paths;
        self.replace(vec![shape]);
        Ok(())
    }

    pub(crate) fn font_warning(&mut self, ui: &mut egui::Ui) {
        let warn = ui.visuals().warn_fg_color;
        let available = installed_font(&self.fonts, &self.font).is_some();
        if self.inline.is_none()
            && let [index] = self.sel[..]
            && let Some(old) = &self.doc.shapes[index].text
            && installed_font(&self.fonts, &old.font).is_none()
        {
            ui.colored_label(warn, format!(
                "Fonte ausente na seleção “{}”. Os contornos salvos serão mantidos até a substituição.",
                old.font
            ));
            if available {
                ui.label("A troca usa o texto salvo e mantém o canto superior esquerdo. Confira o tamanho e a rotação.");
                if ui
                    .button(format!("Substituir fonte por “{}”", self.font))
                    .clicked()
                {
                    self.run(Self::replace_missing_font);
                }
            } else {
                ui.label("Escolha uma fonte instalada na lista para substituir a original.");
            }
        } else if !available {
            ui.colored_label(warn, format!(
                "Fonte ausente “{}”. Escolha uma fonte instalada no painel Texto antes de aplicar as alterações.",
                self.font
            ));
        }
    }

    /// Passa os ajustes de um texto para os controles.
    pub(crate) fn load_lettering(&mut self, settings: &Lettering) {
        self.pt = settings.size.unwrap_or_else(|| {
            // Projetos antigos guardam a altura do bloco. Mede uma vez para achar o corpo.
            let probe = Lettering {
                size: Some(72.),
                ..settings.clone()
            };
            self.render_lettering(&probe, INK).map_or(72., |s| {
                let scale = settings.style.scale_y / 100.;
                (72. * settings.height * scale / s.bbox().size()[1].max(0.01)).clamp(1., 5000.)
            })
        });
        self.text.clone_from(&settings.content);
        self.font.clone_from(&settings.font);
        self.height = settings.height;
        self.text_style = settings.style.clone();
    }
    pub fn styled_text(&self, text: &str, color: Color) -> Result<Shape> {
        self.render_lettering(
            &Lettering {
                content: text.into(),
                font: self.font.clone(),
                height: self.height,
                size: Some(self.pt),
                style: self.text_style.clone(),
            },
            color,
        )
    }
    pub(crate) fn render_lettering(&self, settings: &Lettering, color: Color) -> Result<Shape> {
        render_with(&self.fonts, settings, color)
    }
}

pub(crate) fn render_with(
    fonts: &resvg::usvg::Options<'_>,
    settings: &Lettering,
    color: Color,
) -> Result<Shape> {
    let style = &settings.style;
    ensure!(
        [style.scale_x, style.scale_y]
            .iter()
            .all(|v| (10.0..=400.).contains(v)),
        "Escala de texto inválida"
    );
    let layout = TextStyle {
        scale_x: 100.,
        scale_y: 100.,
        ..style.clone()
    };
    let family = installed_font(fonts, &settings.font).with_context(|| {
        format!(
            "Fonte ausente “{}”. Escolha uma fonte instalada no painel Texto.",
            settings.font
        )
    })?;
    // Quote the actual name for the SVG parser, but keep the project's spelling
    // and generic family (e.g. sans-serif) in the editable metadata.
    let svg_family = resvg::usvg::FontFamily::Named(family.to_owned()).to_string();
    let mut item = layout_text(fonts, settings, color, &layout, &svg_family)?;
    if style.scale_x != 100. || style.scale_y != 100. {
        let [left, top] = item.bbox().min;
        item.transform(|[x, y]| {
            [
                left + (x - left) * style.scale_x / 100.,
                top + (y - top) * style.scale_y / 100.,
            ]
        });
    }
    let mut saved = settings.clone();
    if saved.size.is_some() {
        saved.height = item.bbox().size()[1].max(0.01);
    }
    item.text = Some(saved);
    Ok(item)
}
fn layout_text(
    fonts: &resvg::usvg::Options<'_>,
    settings: &Lettering,
    color: Color,
    style: &TextStyle,
    svg_family: &str,
) -> Result<Shape> {
    let text = settings.content.as_str();
    if settings.size.is_none() && style == &TextStyle::default() {
        return import::text_shape(text, svg_family, settings.height, color, fonts);
    }
    ensure!(!text.trim().is_empty(), "Digite o texto");
    // No justificado, a sobra de cada linha vai para os espaços entre palavras.
    let mut slack = vec![0.; text.lines().count()];
    if style.alignment == 3 && !style.vertical {
        let plain = TextStyle {
            alignment: 0,
            ..style.clone()
        };
        let widths = text
            .lines()
            .map(|line| {
                if line.trim().is_empty() {
                    return Ok(0.);
                }
                let line = Lettering {
                    content: line.trim().into(),
                    size: Some(120.),
                    ..settings.clone()
                };
                let item = layout_text(fonts, &line, color, &plain, svg_family)?;
                Ok(item.bbox().size()[0] * 72. / 25.4)
            })
            .collect::<Result<Vec<f64>>>()?;
        let widest = widths.iter().copied().fold(0., f64::max);
        let last = widths.len() - 1;
        for (i, (line, width)) in text.lines().zip(widths).enumerate() {
            let gaps = line.trim().matches(' ').count();
            if i != last && gaps > 0 {
                slack[i] = (widest - width) / gaps as f64;
            }
        }
    }
    let anchor = ["start", "middle", "end", "start"]
        .get(style.alignment)
        .context("Alinhamento inválido")?;
    let breadth = 200. + text.lines().count() as f64 * 120. * style.leading;
    let (width, height, mode) = if style.vertical {
        (breadth, 50000., "vertical-rl")
    } else {
        (50000., breadth, "horizontal-tb")
    };
    let mut markup =
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">"#);
    for (i, line) in text.lines().enumerate() {
        let offset = i as f64 * 120. * style.leading;
        let (x, y) = if style.vertical {
            (width - 150. - offset, 25000.)
        } else {
            (25000., 150. + offset)
        };
        write!(
            markup,
            r#"<text x="{x}" y="{y}" writing-mode="{mode}" style="font-kerning:{}" text-anchor="{anchor}" font-family="{}" font-size="120" font-weight="{}" font-style="{}" text-decoration="{}" letter-spacing="{}" word-spacing="{}" xml:space="preserve">{}</text>"#,
            if style.kerning { "normal" } else { "none" },
            escape(svg_family),
            if style.bold { "bold" } else { "normal" },
            if style.italic { "italic" } else { "normal" },
            match (style.underline, style.strikeout) {
                (true, true) => "underline line-through",
                (true, false) => "underline",
                (false, true) => "line-through",
                (false, false) => "none",
            },
            style.tracking * 1.2,
            style.word_spacing * 1.2 + slack[i],
            escape(if style.alignment == 3 {
                line.trim()
            } else {
                line
            })
        )?;
    }
    markup.push_str("</svg>");
    let glyphs = import::svg(markup.as_bytes(), fonts)?;
    let mut item = Shape::from_curves(
        text,
        glyphs.into_iter().flat_map(|s| s.curves).collect(),
        color,
    );
    let rect = item.bbox();
    let scale = settings.size.map_or_else(
        || settings.height / rect.size()[1].max(0.01),
        // O SVG acima usa 120 px de corpo, lidos a 96 px por polegada.
        |pt| pt * 96. / 72. / 120.,
    );
    item.transform(|p| std::array::from_fn(|axis| (p[axis] - rect.min[axis]) * scale + 10.));
    Ok(item)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_font_preserves_saved_art_until_explicit_replacement() -> Result<()> {
        let mut app = App::default();
        app.text_style.bold = true;
        let mut shape = app.styled_text("Ação", TEAL)?;
        shape.translate([27., 52.]);
        shape.name = "Legenda".into();
        shape.text.as_mut().unwrap().font = "Fonte de teste inexistente 29".into();
        let saved: Shape = serde_json::from_slice(&serde_json::to_vec(&shape)?)?;
        app.text = "Rascunho".into();
        app.text_style.bold = false;
        let error = app.update_text(&mut shape).unwrap_err().to_string();
        assert!(error.contains(&saved.text.as_ref().unwrap().font));
        assert_eq!(shape, saved);

        app.sel = vec![0];
        app.doc.shapes.push(shape);
        app.font.clone_from(&saved.text.as_ref().unwrap().font);
        assert!(app.styled_text("Novo", INK).is_err());
        assert!(app.replace_missing_font().is_err());
        assert_eq!(app.doc.shapes[0], saved);
        assert!(app.undo.is_empty());

        app.font = "Arial".into();
        app.replace_missing_font()?;
        let changed = &app.doc.shapes[0];
        let mut expected = saved.text.clone().unwrap();
        expected.font.clone_from(&app.font);
        assert_eq!(changed.text.as_ref(), Some(&expected));
        assert_eq!(changed.name, saved.name);
        assert!(distance(changed.bbox().min, saved.bbox().min) < 1e-6);
        assert_eq!(app.undo.len(), 1);
        app.history(true);
        assert_eq!(app.doc.shapes[0], saved);
        Ok(())
    }

    #[test]
    fn svg_generic_and_case_variants_use_installed_family_without_renaming() -> Result<()> {
        let mut app = App::default();
        Arc::get_mut(&mut app.fonts)
            .unwrap()
            .fontdb_mut()
            .set_sans_serif_family("Arial");
        let reference = app.styled_text("Água", INK)?;
        for family in ["sans-serif", "aRiaL"] {
            app.font = family.into();
            let rendered = app.styled_text("Água", INK)?;
            assert_eq!(rendered.curves, reference.curves);
            assert_eq!(rendered.text.unwrap().font, family);
        }
        Ok(())
    }

    #[test]
    fn strikeout_adds_contours_and_preserves_legacy_style() -> Result<()> {
        let mut app = App {
            text_style: serde_json::from_str(r#"{"underline":true}"#)?,
            ..Default::default()
        };
        assert!(!app.text_style.strikeout);
        let underlined = app.styled_text("Teste", INK)?;
        app.text_style.strikeout = true;
        let combined = app.styled_text("Teste", INK)?;
        assert!(combined.curves.len() > underlined.curves.len());
        let saved: Shape = serde_json::from_slice(&serde_json::to_vec(&combined)?)?;
        assert_eq!(saved.text.unwrap().style, app.text_style);
        Ok(())
    }
    #[test]
    fn vertical_columns_preserve_editable_text() -> Result<()> {
        let mut app = App {
            text_style: serde_json::from_str(r#"{"alignment":1}"#)?,
            text: "Água & chá".into(),
            ..Default::default()
        };
        assert!(!app.text_style.vertical);
        let horizontal = app.styled_text(&app.text, INK)?;
        app.text_style.vertical = true;
        let vertical = app.styled_text(&app.text, INK)?;
        assert!(vertical.bbox().size()[0] < horizontal.bbox().size()[0]);
        assert!((vertical.bbox().size()[1] - vertical.text.as_ref().unwrap().height).abs() < 0.01);
        let content = "Água & chá\nÁgua & chá";
        let pair = app.styled_text(content, INK)?;
        assert!(pair.bbox().size()[0] > vertical.bbox().size()[0]);
        let mut saved: Shape = serde_json::from_slice(&serde_json::to_vec(&pair)?)?;
        let old = saved.text.as_ref().unwrap();
        assert_eq!(old.content, content);
        assert_eq!(old.style, app.text_style);
        app.text_style.vertical = false;
        app.update_text(&mut saved)?;
        assert_eq!(saved.text, horizontal.text);
        assert!((saved.bbox().size()[0] - horizontal.bbox().size()[0]).abs() < 0.01);
        Ok(())
    }
    #[test]
    fn kerning_uses_font_pair_distances_by_default() -> Result<()> {
        let mut app = App {
            text_style: serde_json::from_str(r#"{"alignment":1}"#)?,
            ..Default::default()
        };
        assert!(app.text_style.kerning);
        let text = "AVATAR ToTo";
        let kerned = app.styled_text(text, INK)?;
        app.text_style.kerning = false;
        let unkerned = app.styled_text(text, INK)?;
        assert!(kerned.bbox().size()[0] < unkerned.bbox().size()[0]);
        let saved: Shape = serde_json::from_slice(&serde_json::to_vec(&unkerned)?)?;
        assert_eq!(saved.text.unwrap().style, app.text_style);
        Ok(())
    }
    #[test]
    fn update_preserves_affine_placement() -> Result<()> {
        let mut app = App {
            text: "Nova".into(),
            ..Default::default()
        };
        let mut old = app.styled_text("Antes", INK)?;
        let transform = |[x, y]: Pt| [35. - 0.4 * x + 1.2 * y, 12. + 2. * x + 0.3 * y];
        old.transform(transform);
        app.pt *= 1.5;
        app.text_style.scale_x = 130.;
        let mut expected = app.styled_text(&app.text, INK)?;
        expected.transform(transform);
        app.update_text(&mut old)?;
        assert_eq!(old.text, expected.text);
        assert_eq!(old.curves.len(), expected.curves.len());
        for (a, b) in old.curves.iter().zip(expected.curves) {
            for (p, q) in a.nodes.iter().zip(b.nodes) {
                for k in 0..2 {
                    assert!((p.point[k] - q.point[k]).abs() < 1e-6);
                }
            }
        }
        Ok(())
    }
    #[test]
    fn text_scale_preserves_legacy_layout() -> Result<()> {
        let mut app = App {
            text_style: serde_json::from_str(r#"{"tracking":12.0}"#)?,
            ..Default::default()
        };
        assert_eq!(
            [app.text_style.scale_x, app.text_style.scale_y],
            [100., 100.]
        );
        let plain = app.styled_text("Texto\nÁgua", INK)?;
        app.text_style.scale_x = 150.;
        app.text_style.scale_y = 75.;
        let scaled = app.styled_text("Texto\nÁgua", INK)?;
        assert!(!scaled.curves.is_empty());
        for (i, factor) in [1.5, 0.75].into_iter().enumerate() {
            assert!((scaled.bbox().size()[i] - plain.bbox().size()[i] * factor).abs() < 0.05);
        }
        let saved: Shape = serde_json::from_slice(&serde_json::to_vec(&scaled)?)?;
        assert_eq!(saved.text.unwrap().style, app.text_style);
        Ok(())
    }
    #[test]
    fn styled_text_spacing_and_persistence() -> Result<()> {
        let mut app = App::default();
        let plain = app.styled_text("Água & mel", INK)?;
        app.text_style.tracking = 30.;
        let wide = app.styled_text("Água & mel", INK)?;
        assert!(wide.bbox().size()[0] > plain.bbox().size()[0]);
        app.text_style.italic = true;
        app.text_style.bold = true;
        app.text_style.underline = true;
        app.text_style.alignment = 1;
        let item = app.styled_text("A < B\nC", TEAL)?;
        let restored: Shape = serde_json::from_slice(&serde_json::to_vec(&item)?)?;
        assert_eq!(restored.text.unwrap().style, app.text_style);
        Ok(())
    }
    #[test]
    fn point_size_keeps_letters_equal_and_justifies_lines() -> Result<()> {
        let mut app = App::default();
        // 72 pt dão um corpo de 25,4 mm; o "A" da Arial tem 0,716 do corpo.
        let a = app.styled_text("A", INK)?;
        assert!(
            (a.bbox().size()[1] - 25.4 * 0.716).abs() < 0.8,
            "{:?}",
            a.bbox()
        );
        let both = app.styled_text("Ap", INK)?;
        assert!(both.bbox().size()[1] > a.bbox().size()[1] * 1.2);
        app.pt = 36.;
        let half = app.styled_text("A", INK)?;
        assert!((half.bbox().size()[1] * 2. - a.bbox().size()[1]).abs() < 1e-3);
        // Projeto antigo, só com altura, volta com o mesmo tamanho.
        let mut old = a.text.clone().unwrap();
        old.size = None;
        let json = serde_json::to_string(&old)?;
        assert!(!json.contains("size"));
        app.load_lettering(&serde_json::from_str(&json)?);
        assert!((app.pt - 72.).abs() < 0.01, "{}", app.pt);

        let text = "uma linha bem comprida aqui\na b c\nfim";
        let left = app.styled_text(text, INK)?.bbox().size()[0];
        app.text_style.alignment = 3;
        let full = app.styled_text(text, INK)?;
        assert!((full.bbox().size()[0] - left).abs() < 0.6);
        let reach = |s: &Shape, lo: f64, hi: f64| {
            let b = s.bbox();
            let h = b.size()[1];
            s.paths
                .iter()
                .flatten()
                .filter(|p| (b.min[1] + h * lo..b.min[1] + h * hi).contains(&p[1]))
                .map(|p| p[0] - b.min[0])
                .fold(0., f64::max)
        };
        assert!(
            (reach(&full, 0.42, 0.6) - left).abs() < 1.5,
            "{} {left}",
            reach(&full, 0.42, 0.6)
        );
        assert!(reach(&full, 0.85, 1.) < left * 0.4);
        Ok(())
    }
}
