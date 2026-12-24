// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::fmt::Write as _;

pub(super) fn assembly_svg(
    doc: &Doc,
    frames: &[Bounds],
    cols: usize,
    included: &BTreeSet<usize>,
) -> String {
    let cols = cols.max(1);
    let [w, h] = doc.size;
    let scale = (273. / w).min(149. / h);
    let x0 = (297. - w * scale) / 2.;
    let y0 = 30. + (149. - h * scale) / 2.;
    let count = (0..frames.len()).filter(|i| included.contains(i)).count();
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="297mm" height="210mm" viewBox="0 0 297 210">
<title>Mapa de montagem</title>
<defs>
<pattern id="skip" width="3" height="3" patternUnits="userSpaceOnUse"><path d="M0 3L3 0" stroke="#a1aab3" stroke-width=".35"/></pattern>
</defs>
<rect width="297" height="210" fill="white"/>
<g font-family="Arial, sans-serif" fill="#18394a" font-size="3.6">
<text x="12" y="14" font-size="6" font-weight="bold">Mapa de montagem</text>
<text x="285" y="14" text-anchor="end">{count} de {total} painéis incluídos</text>
<text x="12" y="22">Projeto {w:.2} × {h:.2} mm · Linha-coluna · Origem no canto superior esquerdo</text>
<text x="285" y="22" text-anchor="end">A4 · Referência para montagem</text>
"##,
        total = frames.len()
    );
    let mut labels = String::new();
    let mut overlap = [0_f64; 2];
    for (i, frame) in frames.iter().enumerate() {
        let x = x0 + frame.min[0] * scale;
        let y = y0 + frame.min[1] * scale;
        let [fw, fh] = frame.size();
        let width = fw * scale;
        let height = fh * scale;
        let right = (i % cols + 1 < cols).then(|| frames.get(i + 1)).flatten();
        let below = frames.get(i + cols);
        let dx = right.map_or(0., |f| (frame.max[0] - f.min[0]).max(0.));
        let dy = below.map_or(0., |f| (frame.max[1] - f.min[1]).max(0.));
        overlap[0] = overlap[0].max(dx);
        overlap[1] = overlap[1].max(dy);
        let id = format!("{:02}-{:02}", i / cols + 1, i % cols + 1);
        let (fill, status) = if included.contains(&i) {
            ("#e0f1f6", "Incluído")
        } else {
            ("url(#skip)", "Excluído")
        };
        writeln!(svg,r##"<g><title>painel-{id}.svg · {status} · {fw:.2} × {fh:.2} mm · x={:.2} y={:.2} mm</title><rect x="{x}" y="{y}" width="{width}" height="{height}" fill="{fill}" stroke="#335266" stroke-width=".3"/></g>"##,frame.min[0],frame.min[1]).unwrap();
        for (sx, sy, sw, sh) in [
            (x + width - dx * scale, y, dx * scale, height),
            (x, y + height - dy * scale, width, dy * scale),
        ] {
            if sw > 0. && sh > 0. {
                writeln!(labels,r##"<rect x="{sx}" y="{sy}" width="{sw}" height="{sh}" fill="#dc8717" fill-opacity=".48"/>"##).unwrap();
            }
        }
        let bw = width - dx * scale;
        let bh = height - dy * scale;
        let font = (bw / 4.5).min(bh / 2.6).min(5.);
        let small = (bw / 11.).min(font * 0.7);
        writeln!(labels,r#"<g text-anchor="middle" transform="translate({} {})"><text font-weight="bold" font-size="{font}">{id}</text><text y="{}" font-size="{small}">{fw:.2} × {fh:.2} mm</text></g>"#,x+bw/2.,y+bh/2.,small*1.3).unwrap();
    }
    svg.push_str(&labels);
    writeln!(svg,r##"<path d="M12 184H285" stroke="#879aa3" stroke-width=".25"/>
<rect x="12" y="189" width="6" height="4" fill="#e0f1f6" stroke="#335266" stroke-width=".3"/><text x="20" y="192.5">Incluído</text>
<rect x="50" y="189" width="6" height="4" fill="url(#skip)" stroke="#335266" stroke-width=".3"/><text x="58" y="192.5">Excluído</text>
<rect x="90" y="189" width="6" height="4" fill="#efbc76"/><text x="98" y="192.5">Sobreposição máxima · horizontal {:.2} mm · vertical {:.2} mm</text>
<text x="12" y="201">Exemplo de nome: painel-01-02.svg = linha 1, coluna 2. Use as medidas indicadas, sem medir o desenho.</text>
</g></svg>"##,overlap[0],overlap[1]).unwrap();
    svg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_keeps_original_panel_indices_and_overlap() -> Result<()> {
        let doc = Doc {
            size: [100., 80.],
            ..Doc::default()
        };
        let frames = Layout::default().frames(doc.size, [52., 42.], 4.)?;
        let svg = assembly_svg(&doc, &frames, 2, &BTreeSet::from([1, 2]));
        assert!(svg.contains("painel-01-01.svg · Excluído"));
        assert!(svg.contains("painel-01-02.svg · Incluído · 52.00 × 42.00 mm · x=48.00 y=0.00"));
        assert!(svg.contains("painel-02-01.svg · Incluído"));
        assert!(svg.contains("horizontal 4.00 mm · vertical 4.00 mm"));
        assert!(svg.contains("2 de 4 painéis incluídos"));
        Ok(())
    }

    #[test]
    fn map_single_column_without_overlap() -> Result<()> {
        let doc = Doc {
            size: [60., 90.],
            ..Doc::default()
        };
        let frames = Layout::default().frames(doc.size, [60., 50.], 0.)?;
        let svg = assembly_svg(&doc, &frames, 1, &BTreeSet::from([0, 1]));
        assert!(svg.contains("painel-02-01.svg · Incluído · 60.00 × 40.00 mm"));
        assert!(!svg.contains("fill-opacity"));
        assert!(svg.ends_with("</svg>\n"));
        Ok(())
    }
}
