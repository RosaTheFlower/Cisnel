// SPDX-License-Identifier: GPL-3.0-or-later
use eframe::egui;
use resvg::tiny_skia::{Paint, PathBuilder, Pixmap, Transform};

/// A marca sobre um quadrado preto de cantos redondos, no tamanho pedido.
fn draw(edge: u32) -> image::RgbaImage {
    let mut image = Pixmap::new(edge, edge).unwrap();
    let side = edge as f32;
    let mut fill = |path: PathBuilder, color: egui::Color32, place: Transform| {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r(), color.g(), color.b(), 255);
        let path = path.finish().unwrap();
        image.fill_path(&path, &paint, Default::default(), place, None);
    };
    // Um arco de círculo por curva cúbica.
    let (r, k) = (side * 0.23, side * 0.23 * 0.448);
    let mut tile = PathBuilder::new();
    tile.move_to(r, 0.);
    tile.line_to(side - r, 0.);
    tile.cubic_to(side - k, 0., side, k, side, r);
    tile.line_to(side, side - r);
    tile.cubic_to(side, side - k, side - k, side, side - r, side);
    tile.line_to(r, side);
    tile.cubic_to(k, side, 0., side - k, 0., side - r);
    tile.line_to(0., r);
    tile.cubic_to(0., k, k, 0., r, 0.);
    tile.close();
    let c = &crate::theme::ESCURO;
    fill(tile, c.painel, Transform::identity());
    // Nos tamanhos da barra de tarefas a marca ocupa mais do quadrado.
    let part = if edge < 40 { 0.9 } else { 0.76 };
    let scale = side * part / 120.;
    let place = Transform::from_row(
        scale,
        0.,
        0.,
        scale,
        side / 2. - 60. * scale,
        side / 2. - 61. * scale,
    );
    for (face, points) in crate::logo::PIECES {
        let mut path = PathBuilder::new();
        path.move_to(points[0][0], points[0][1]);
        for [x, y] in &points[1..] {
            path.line_to(*x, *y);
        }
        path.close();
        fill(path, c.marca[face as usize], place);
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
    if std::env::var_os("CISNEL_WINDOWS_ICON").is_some() {
        std::fs::create_dir_all("target")?;
        std::fs::write("target/Cisnel.ico", result)?;
    }
    Ok(())
}

/// A 16 px ainda se veem o fundo preto, o cisne branco e o bico vermelho.
#[test]
fn small_icon_keeps_the_three_colours() {
    let icon = draw(16);
    let count = |is: fn([u8; 4]) -> bool| icon.pixels().filter(|p| is(p.0)).count();
    assert!(count(|[r, g, b, a]| a > 240 && r < 60 && g < 60 && b < 60) > 60);
    assert!(count(|[r, g, b, _]| r > 190 && g > 190 && b > 190) > 25);
    assert!(count(|[r, g, _, _]| r > 100 && g < 60) > 3);
    assert_eq!(icon.get_pixel(0, 0).0[3], 0);
}
