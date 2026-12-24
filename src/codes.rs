// SPDX-License-Identifier: GPL-3.0-or-later
//! Códigos de barras e QR em vetor, com zona livre.
use crate::model::*;
use anyhow::{Context, Result, bail, ensure};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Qr,
    Code128,
    Code39,
    Ean13,
}
impl Kind {
    pub const ALL: [(Self, &str); 4] = [
        (Self::Qr, "QR Code"),
        (Self::Code128, "Code 128"),
        (Self::Code39, "Code 39"),
        (Self::Ean13, "EAN-13"),
    ];
}
// Larguras alternadas de barra e espaço, valores 0 a 105 e parada.
const C128: &str = "212222222122222221121223121322131222122213122312132212221213221312231212112232122132122231113222123122123221223211221132221231213212223112312131311222321122321221312212322112322211212123212321232121111323131123131321112313132113132311211313231113231311112133112331132131113123113321133121313121211331231131213113213311213131311123311321331121312113312311332111314111221411431111111224111422121124121421141122141221112214112412122114122411142112142211241211221114413111241112134111111242121142121241114212124112124211411212421112421211212141214121412121111143111341131141114113114311411113411311113141114131311141411131211412211214211232";
const C39: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%*";
const C39_BITS: [u16; 44] = [
    0x034, 0x121, 0x061, 0x160, 0x031, 0x130, 0x070, 0x025, 0x124, 0x064, 0x109, 0x049, 0x148,
    0x019, 0x118, 0x058, 0x00D, 0x10C, 0x04C, 0x01C, 0x103, 0x043, 0x142, 0x013, 0x112, 0x052,
    0x007, 0x106, 0x046, 0x016, 0x181, 0x0C1, 0x1C0, 0x091, 0x190, 0x0D0, 0x085, 0x184, 0x0C4,
    0x0A8, 0x0A2, 0x08A, 0x02A, 0x094,
];
const EAN: [&str; 10] = [
    "3211", "2221", "2122", "1411", "1132", "1231", "1114", "1312", "1213", "3112",
];
const EAN_SIDE: [u8; 10] = [0, 11, 13, 14, 19, 25, 28, 21, 22, 26];

/// Módulos alternados, a começar por barra, e o conteúdo final.
fn widths(kind: Kind, text: &str) -> Result<(Vec<u8>, String)> {
    let digits = |s: &str| s.bytes().map(|b| b - b'0').collect::<Vec<_>>();
    let mut out = Vec::new();
    Ok(match kind {
        Kind::Code128 => {
            ensure!(
                (1..=80).contains(&text.len()) && text.bytes().all(|b| (32..127).contains(&b)),
                "Code 128 aceita de 1 a 80 letras sem acento, números e sinais"
            );
            let all = text.len() >= 4
                && text.len().is_multiple_of(2)
                && text.bytes().all(|b| b.is_ascii_digit());
            let mut values: Vec<usize> = vec![if all { 105 } else { 104 }];
            if all {
                values.extend(digits(text).chunks(2).map(|p| (p[0] * 10 + p[1]) as usize));
            } else {
                values.extend(text.bytes().map(|b| (b - 32) as usize));
            }
            let sum: usize = values[0]
                + values
                    .iter()
                    .enumerate()
                    .skip(1)
                    .map(|(i, v)| i * v)
                    .sum::<usize>();
            values.push(sum % 103);
            values.push(106);
            for v in values {
                let end = if v == 106 { C128.len() } else { v * 6 + 6 };
                let part = if v == 106 {
                    "2331112"
                } else {
                    &C128[v * 6..end]
                };
                out.extend(digits(part));
            }
            (out, text.to_owned())
        }
        Kind::Code39 => {
            let text = text.to_uppercase();
            ensure!(
                (1..=40).contains(&text.chars().count())
                    && text.chars().all(|c| c != '*' && C39.contains(c)),
                "Code 39 aceita de 1 a 40 letras sem acento, números e - . $ / + % e espaço"
            );
            for c in format!("*{text}*").chars() {
                let bits = C39_BITS[C39.find(c).unwrap()];
                out.extend((0..9).rev().map(|i| if bits >> i & 1 == 1 { 3 } else { 1 }));
                out.push(1);
            }
            out.pop();
            (out, text)
        }
        Kind::Ean13 => {
            ensure!(
                matches!(text.len(), 12 | 13) && text.bytes().all(|b| b.is_ascii_digit()),
                "EAN-13 usa 12 dígitos, ou 13 com o verificador"
            );
            let mut d = digits(text);
            let sum: u32 = d[..12]
                .iter()
                .enumerate()
                .map(|(i, &v)| u32::from(v) * if i % 2 == 1 { 3 } else { 1 })
                .sum();
            let check = ((10 - sum % 10) % 10) as u8;
            if let Some(&given) = d.get(12) {
                ensure!(
                    given == check,
                    "Dígito verificador inválido. O correto é {check}."
                );
            } else {
                d.push(check);
            }
            let side = EAN_SIDE[d[0] as usize];
            out.extend([1, 1, 1]);
            for (i, &v) in d[1..7].iter().enumerate() {
                let mut w = digits(EAN[v as usize]);
                if side >> (5 - i) & 1 == 1 {
                    w.reverse();
                }
                out.extend(w);
            }
            out.extend([1; 5]);
            for &v in &d[7..] {
                out.extend(digits(EAN[v as usize]));
            }
            out.extend([1, 1, 1]);
            (out, d.iter().map(u8::to_string).collect())
        }
        Kind::Qr => bail!("QR não usa barras"),
    })
}
/// `size` é a largura total com zona livre. A altura vale só para barras.
pub fn encode(kind: Kind, text: &str, size: f64, height: f64) -> Result<Shape> {
    ensure!((5. ..=2000.).contains(&size), "Largura inválida");
    ensure!(!text.is_empty(), "Digite o conteúdo do código");
    let bar = |x: f64, y: f64, w: f64, h: f64| Bounds::between([x, y], [x + w, y + h]).rect();
    let mut paths = Vec::new();
    let mut label = text.to_owned();
    if kind == Kind::Qr {
        let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium)
            .ok()
            .context("Conteúdo longo demais para um QR Code")?;
        let n = code.size();
        let k = size / (n + 8) as f64;
        // Um só contorno por mancha evita cortes entre módulos vizinhos.
        let mut cells = Vec::new();
        for y in 0..n {
            let mut x = 0;
            while x < n {
                let start = x;
                while x < n && code.get_module(x, y) {
                    x += 1;
                }
                if x > start {
                    cells.push(geo::Polygon::new(
                        geo::LineString::from(bar(start as f64, y as f64, (x - start) as f64, 1.)),
                        vec![],
                    ));
                }
                x += 1;
            }
        }
        paths = rings(&geo::unary_union(&cells));
        for p in paths.iter_mut().flatten() {
            *p = p.map(|v| (v + 4.) * k + 10.);
        }
    } else {
        ensure!((3. ..=1000.).contains(&height), "Altura inválida");
        let (w, full) = widths(kind, text)?;
        label = full;
        let total: u32 = w.iter().map(|&v| u32::from(v)).sum();
        let k = size / f64::from(total + 20);
        ensure!(
            k >= 0.15,
            "Aumente a largura. As barras ficam menores que 0,15 mm."
        );
        let mut x = 10. + 10. * k;
        for (i, &v) in w.iter().enumerate() {
            let v = f64::from(v) * k;
            if i % 2 == 0 {
                paths.push(bar(x, 10., v, height));
            }
            x += v;
        }
    }
    let mut s = Shape::new(&format!("Código • {label}"), paths, [0; 3]);
    s.action = Action::Print;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tables_are_complete_and_checks_match() -> Result<()> {
        assert_eq!(C128.len(), 106 * 6);
        let mut seen = std::collections::HashSet::new();
        for i in 0..106 {
            let part = &C128[i * 6..i * 6 + 6];
            assert_eq!(part.bytes().map(|b| b - b'0').sum::<u8>(), 11, "{i}");
            assert!(seen.insert(part));
        }
        assert!(C39_BITS.iter().all(|b| b.count_ones() == 3));
        assert_eq!(widths(Kind::Ean13, "789100031550")?.1, "7891000315507");
        assert!(widths(Kind::Ean13, "7891000315508").is_err());
        assert!(encode(Kind::Code128, "ação", 60., 15.).is_err());
        assert!(encode(Kind::Code128, "muito texto para esta largura", 10., 15.).is_err());
        let s = encode(Kind::Qr, "https://exemplo.com.br/ação", 40., 0.)?;
        assert!(s.fill && s.action == Action::Print);
        assert!(s.bbox().size().iter().all(|v| (30. ..40.).contains(v)));
        if let Ok(dir) = std::env::var("RUSTCUT_CODES") {
            for (i, (kind, text)) in [
                (Kind::Qr, "https://exemplo.com.br/ação"),
                (Kind::Code128, "Lote-29/A"),
                (Kind::Code128, "20261223"),
                (Kind::Code39, "PECA-42"),
                (Kind::Ean13, "789100031550"),
            ]
            .into_iter()
            .enumerate()
            {
                let doc = Doc {
                    size: [100., 60.],
                    shapes: vec![encode(
                        kind,
                        text,
                        if kind == Kind::Qr { 45. } else { 80. },
                        25.,
                    )?],
                    ..Default::default()
                };
                std::fs::write(
                    format!("{dir}/{i}.png"),
                    crate::output::encode(&doc, "png", 300)?,
                )?;
            }
        }
        Ok(())
    }
}
