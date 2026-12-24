// SPDX-License-Identifier: GPL-3.0-or-later
use eframe::egui;
use resvg::tiny_skia::{Paint, PathBuilder, Pixmap, Transform};

/// A marca desenhada no tamanho pedido, com fundo transparente.
fn draw(edge: u32) -> image::RgbaImage {
    let mut image = Pixmap::new(edge, edge).unwrap();
    let scale = edge as f32 / 64.;
    for (color, points) in crate::logo::PIECES {
        let mut path = PathBuilder::new();
        path.move_to(points[0][0], points[0][1]);
        for [x, y] in &points[1..] {
            path.line_to(*x, *y);
        }
        path.close();
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r(), color.g(), color.b(), 255);
        image.fill_path(
            &path.finish().unwrap(),
            &paint,
            Default::default(),
            Transform::from_scale(scale, scale),
            None,
        );
    }
    let straight = image
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    image::RgbaImage::from_raw(edge, edge, straight).unwrap()
}
pub(crate) fn mark() -> egui::IconData {
    egui::IconData {
        rgba: draw(256).into_raw(),
        width: 256,
        height: 256,
    }
}

#[test]
fn windows_release_icon() -> anyhow::Result<()> {
    let sizes = [16u32, 24, 32, 48, 64, 256];
    let mut result = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for size in sizes {
        let offset = (6 + 16 * sizes.len() + images.len()) as u32;
        let mut data = std::io::Cursor::new(Vec::new());
        draw(size).write_to(&mut data, image::ImageFormat::Png)?;
        // No ICO, a medida 256 é gravada como 0.
        let edge = size as u8;
        result.extend([edge, edge, 0, 0, 1, 0, 32, 0]);
        result.extend((data.get_ref().len() as u32).to_le_bytes());
        result.extend(offset.to_le_bytes());
        images.extend(data.into_inner());
    }
    result.extend(images);
    assert_eq!(&result[102..106], b"\x89PNG");
    if std::env::var_os("RUSTCUT_WINDOWS_ICON").is_some() {
        std::fs::create_dir_all("target")?;
        std::fs::write("target/RustCut.ico", result)?;
    }
    Ok(())
}

/// A 16 px os pedaços continuam separados e com as duas cores.
#[test]
fn small_icon_keeps_the_three_pieces() {
    let icon = draw(16);
    let solid = |x, y| {
        let p = icon.get_pixel(x, y).0;
        assert!(p[3] > 240, "{x},{y} {p:?}");
        [p[0], p[1], p[2]]
    };
    let (top, right, left) = (solid(3, 5), solid(12, 12), solid(3, 13));
    assert_eq!(top, left);
    assert_ne!(top, right);
    // Um corte atravessa o desenho de cima a baixo e outro de lado a lado.
    assert!((8..13).any(|y| icon.get_pixel(3, y).0[3] < 140));
    assert!((4..12).any(|x| icon.get_pixel(x, 13).0[3] < 140));
    assert_eq!(icon.get_pixel(0, 0).0[3], 0);
}
