// SPDX-License-Identifier: GPL-3.0-or-later
//! Textos STUDIO3 guardam contornos por letra e um valor UTF-32.
//! As curvas ficam como estão, mesmo sem a fonte no computador.
use super::*;

fn read_run(props: &[u8]) -> Option<(String, String, String, usize)> {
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
    let mut face = None;
    let mut text = String::new();
    let mut outlined = 0;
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
        if !ch.is_whitespace() {
            if name.trim().is_empty() {
                return None;
            }
            let current = (name, variant);
            if face.as_ref().is_some_and(|v| v != &current) {
                return None;
            }
            face = Some(current);
            outlined += 1;
        }
        text.push(ch);
    }
    let (font, variant) = face?;
    (pos == end - list).then_some((text, font, variant, outlined))
}

pub(super) fn restore_text(props: &[u8], shapes: &mut Vec<Shape>) {
    let Some(first) = shapes.first() else { return };
    let Some((content, font, variant, outlined)) = read_run(props) else {
        return;
    };
    // A single editable run cannot represent mixed styles. In that case
    // retain each individual path without discarding attributes.
    if outlined != shapes.len()
        || shapes.iter().any(|s| {
            s.raster.is_some()
                || s.appearance != first.appearance
                || s.color != first.color
                || s.fill != first.fill
                || s.action != first.action
                || s.layer != first.layer
                || s.hidden != first.hidden
                || s.locked != first.locked
                || s.group != first.group
                || s.subgroups != first.subgroups
        })
    {
        return;
    }
    let Some(bounds) = bounds(shapes.iter()) else {
        return;
    };
    let height = bounds.size()[1];
    if !height.is_finite() || height <= 0. {
        return;
    }
    let variant = variant.to_ascii_lowercase();
    let mut glyphs = shapes.drain(..);
    let mut run = glyphs.next().unwrap();
    for glyph in glyphs {
        run.append_paths(glyph);
    }
    run.name = content.chars().take(64).collect();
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
