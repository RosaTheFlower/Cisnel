// SPDX-License-Identifier: GPL-3.0-or-later
//! Textos STUDIO3 guardam contornos por letra e um valor UTF-32.
//! As curvas ficam como estão, mesmo sem a fonte no computador.
use super::*;

/// Fonte e estilo de uma letra visível. Espaços e quebras não têm contorno.
type Face = Option<(String, String)>;

fn read_letters(props: &[u8]) -> Option<Vec<(char, Face)>> {
    if props.get(5) != Some(&7) {
        return None;
    }
    let list = 6 + u32_at(props, 6)? as usize;
    let end = block_end(props, list)?;
    let bytes = props.get(list..end)?;
    let count = u32_at(bytes, 5)?.checked_add(1)? as usize;
    if count > bytes.len() / 20 {
        return None;
    }
    let mut pos = 9;
    let mut letters = Vec::with_capacity(count);
    for index in 0..count {
        let next = block_end(bytes, pos)?;
        let item = bytes.get(pos..next)?;
        pos = next;
        let d = item.get(11..)?;
        let limit = block_end(d, 0)?;
        let glyph = d.get(..limit)?;
        if glyph.get(5) != Some(&6) || glyph.get(16) != Some(&2) {
            return None;
        }
        let style_end = block_end(glyph, 11)?;
        let mut family = 17 + u32_at(glyph, 17)? as usize;
        let style = glyph.get(..style_end)?;
        let name = text_at(style, &mut family)?;
        let variant = text_at(style, &mut family)?;
        if 6 + u32_at(glyph, 6)? as usize + 4 != limit {
            return None;
        }
        let ch = char::from_u32(u32_at(glyph, limit - 4)?)?;
        if ch == '\0' && index == 0 {
            continue;
        }
        if ch.is_control() && !matches!(ch, '\r' | '\n' | '\t') {
            return None;
        }
        let face = (!ch.is_whitespace()).then_some((name, variant));
        if face
            .as_ref()
            .is_some_and(|(name, _)| name.trim().is_empty())
        {
            return None;
        }
        letters.push((ch, face));
    }
    (pos == end - list).then_some(letters)
}

fn same_look(a: &Shape, b: &Shape) -> bool {
    a.appearance == b.appearance
        && a.color == b.color
        && a.fill == b.fill
        && a.action == b.action
        && a.layer == b.layer
        && a.hidden == b.hidden
        && a.locked == b.locked
        && a.group == b.group
        && a.subgroups == b.subgroups
}

/// Junta as letras em textos editáveis. Cada troca de fonte, estilo ou aparência
/// começa outro texto, e todos continuam no mesmo grupo.
pub(super) fn restore_text(props: &[u8], shapes: &mut Vec<Shape>) {
    let Some(letters) = read_letters(props) else {
        return;
    };
    if letters.iter().filter(|l| l.1.is_some()).count() != shapes.len()
        || shapes.iter().any(|s| s.raster.is_some())
    {
        return;
    }
    let mut runs: Vec<(String, (String, String), Vec<Shape>)> = Vec::new();
    let mut glyphs = std::mem::take(shapes).into_iter();
    let mut blank = String::new();
    for (ch, face) in letters {
        let Some(face) = face else {
            blank.push(ch);
            continue;
        };
        let glyph = glyphs.next().expect("uma forma por letra visível");
        let gap = std::mem::take(&mut blank);
        match runs.last_mut() {
            Some((text, last, items)) if *last == face && same_look(&items[0], &glyph) => {
                text.push_str(&gap);
                text.push(ch);
                items.push(glyph);
            }
            before => {
                // O espaço entre dois textos fica com o primeiro.
                let mut text = String::new();
                match before {
                    Some((last, ..)) => last.push_str(&gap),
                    None => text = gap,
                }
                text.push(ch);
                runs.push((text, face, vec![glyph]));
            }
        }
    }
    if let Some((text, ..)) = runs.last_mut() {
        text.push_str(&blank);
    }
    for (content, (font, variant), items) in runs {
        let height = bounds(items.iter()).map_or(0., |b| b.size()[1]);
        if !height.is_finite() || height <= 0. {
            shapes.extend(items);
            continue;
        }
        let variant = variant.to_ascii_lowercase();
        let mut items = items.into_iter();
        let mut run = items.next().expect("texto com letra");
        for glyph in items {
            run.append_paths(glyph);
        }
        run.name = content.trim().chars().take(64).collect();
        run.text = Some(Lettering {
            size: None,
            content,
            font,
            height,
            style: crate::typography::TextStyle {
                bold: variant.contains("bold"),
                italic: variant.contains("italic") || variant.contains("oblique"),
                ..Default::default()
            },
        });
        shapes.push(run);
    }
}

#[test]
fn mixed_fonts_become_separate_texts() {
    let int = |out: &mut Vec<u8>, v: usize| out.extend((v as u32).to_le_bytes());
    let block = |body: Vec<u8>| {
        let mut out = vec![1];
        sized(&mut out, |out| out.extend(body));
        out
    };
    let letter = |ch: char, font: &str, variant: &str| {
        // Estilo em 11, com o deslocamento da fonte contado a partir de 17.
        let mut style = vec![2];
        int(&mut style, 4);
        string(&mut style, font);
        string(&mut style, variant);
        let mut body = vec![6];
        int(&mut body, 0);
        body.push(0);
        body.extend(block(style));
        let size = 5 + body.len() + 4 - 6 - 4;
        body[1..5].copy_from_slice(&(size as u32).to_le_bytes());
        int(&mut body, ch as usize);
        let mut item = vec![0; 6];
        item.extend(block(body));
        block(item)
    };
    let text = [
        ('A', "Arial", "Regular"),
        ('b', "Arial", "Regular"),
        (' ', "Arial", "Regular"),
        ('C', "Georgia", "Bold Italic"),
        ('d', "Georgia", "Bold Italic"),
        ('e', "Arial", "Regular"),
    ];
    let mut list = Vec::new();
    int(&mut list, text.len() - 1);
    for (ch, font, variant) in text {
        list.extend(letter(ch, font, variant));
    }
    let mut body = vec![7];
    int(&mut body, 4);
    body.extend(block(list));
    let props = block(body);
    let glyph = |i: usize| {
        let x = i as f64 * 5.;
        Shape::new(
            "l",
            vec![Bounds::between([x, 0.], [x + 4., 6.]).rect()],
            TEAL,
        )
    };
    let mut shapes: Vec<_> = (0..5).map(glyph).collect();
    restore_text(&props, &mut shapes);
    let found: Vec<_> = shapes
        .iter()
        .map(|s| {
            let t = s.text.as_ref().unwrap();
            let style = (t.style.bold, t.style.italic);
            (t.content.as_str(), t.font.as_str(), style, s.paths.len())
        })
        .collect();
    assert_eq!(
        found,
        [
            ("Ab ", "Arial", (false, false), 2),
            ("Cd", "Georgia", (true, true), 2),
            ("e", "Arial", (false, false), 1),
        ]
    );
    // Sem uma forma por letra, nada é mudado.
    let mut shapes: Vec<_> = (0..3).map(glyph).collect();
    restore_text(&props, &mut shapes);
    assert!(shapes.len() == 3 && shapes.iter().all(|s| s.text.is_none()));
}
