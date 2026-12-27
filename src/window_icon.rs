// SPDX-License-Identifier: GPL-3.0-or-later
use eframe::egui;
use resvg::tiny_skia::{Paint, PathBuilder, Pixmap, Transform};

/// Caminho fechado pelos pontos dados.
fn outline(points: &[[f32; 2]]) -> PathBuilder {
    let mut path = PathBuilder::new();
    path.move_to(points[0][0], points[0][1]);
    for [x, y] in &points[1..] {
        path.line_to(*x, *y);
    }
    path.close();
    path
}
fn fill(image: &mut Pixmap, path: PathBuilder, color: egui::Color32, place: Transform) {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r(), color.g(), color.b(), 255);
    let path = path.finish().unwrap();
    image.fill_path(&path, &paint, Default::default(), place, None);
}
/// Cores sem a multiplicação pela transparência, como os arquivos de imagem pedem.
fn straight(image: Pixmap) -> image::RgbaImage {
    let colors = image
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    image::RgbaImage::from_raw(image.width(), image.height(), colors).unwrap()
}
/// Quanto um canto redondo recua no traço de uma curva cúbica.
const ROUND: f32 = 0.448;

/// O ícone do programa: a marca sobre um quadrado preto de cantos redondos.
fn draw(edge: u32) -> image::RgbaImage {
    let mut image = Pixmap::new(edge, edge).unwrap();
    let side = edge as f32;
    let (r, k) = (side * 0.23, side * 0.23 * ROUND);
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
    fill(&mut image, tile, c.painel, Transform::identity());
    // Nos tamanhos da barra de tarefas a marca ocupa mais do quadrado.
    let part = if edge < 40 { 0.9 } else { 0.76 };
    swan(&mut image, &c.marca, [side / 2., side / 2.], side * part);
    straight(image)
}
/// A marca com o meio em `at` e `size` de largura.
fn swan(image: &mut Pixmap, colors: &[egui::Color32; 3], at: [f32; 2], size: f32) {
    let k = size / 120.;
    let place = Transform::from_row(k, 0., 0., k, at[0] - 60. * k, at[1] - 61. * k);
    for (face, points) in crate::logo::PIECES {
        fill(image, outline(&points), colors[face as usize], place);
    }
}

/// O ícone dos arquivos `.cisnel`: uma folha preta com a ponta dobrada e o cisne branco e
/// vermelho da marca, que sumiria em uma folha branca.
fn sheet(edge: u32) -> image::RgbaImage {
    let mut image = Pixmap::new(edge, edge).unwrap();
    let c = &crate::theme::ESCURO;
    // Medidas em uma grade de 256. Nos tamanhos de lista tudo fica mais cheio.
    let small = edge < 40;
    let k = edge as f32 / 256.;
    let scale = Transform::from_scale(k, k);
    let (left, right) = if small { (16., 224.) } else { (28., 216.) };
    let (top, bottom, ear) = (4., 252., 62.);
    // A borda clara separa a folha preta de uma janela escura.
    let rim = egui::Color32::from_gray(0x7c);
    for (inset, color) in [(0., rim), (edge_line(edge), c.painel)] {
        let (l, r, t, b) = (left + inset, right - inset, top + inset, bottom - inset);
        let corner = (18_f32 - inset).max(2.);
        let bend = corner * ROUND;
        let e = ear - inset * 0.2;
        let mut page = PathBuilder::new();
        page.move_to(l + corner, t);
        page.line_to(r - e, t);
        page.line_to(r, t + e);
        page.line_to(r, b - corner);
        page.cubic_to(r, b - bend, r - bend, b, r - corner, b);
        page.line_to(l + corner, b);
        page.cubic_to(l + bend, b, l, b - bend, l, b - corner);
        page.line_to(l, t + corner);
        page.cubic_to(l, t + bend, l + bend, t, l + corner, t);
        page.close();
        fill(&mut image, page, color, scale);
    }
    let fold = [
        [right - ear, top],
        [right - ear, top + ear],
        [right, top + ear],
    ];
    let paper = egui::Color32::from_rgb(0xb0, 0xb0, 0xb8);
    fill(&mut image, outline(&fold), paper, scale);
    let (at, size) = if small {
        ([120., 160.], 188.)
    } else {
        ([122., 164.], 166.)
    };
    swan(&mut image, &c.marca, at.map(|v| v * k), size * k);
    straight(image)
}
/// Um pixel de borda nos tamanhos pequenos, e um traço fino nos grandes.
fn edge_line(edge: u32) -> f32 {
    (256. / edge as f32).clamp(4., 16.)
}

/// Um arquivo ICO com o desenho em cada tamanho que o Windows pede.
fn ico(draw: fn(u32) -> image::RgbaImage) -> image::ImageResult<Vec<u8>> {
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 256];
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
    Ok(result)
}
/// Ícone dos projetos, para o Windows mostrar nas pastas.
pub(crate) fn project_ico() -> image::ImageResult<Vec<u8>> {
    ico(sheet)
}
pub(crate) fn mark() -> egui::IconData {
    egui::IconData {
        rgba: draw(256).into_raw(),
        width: 256,
        height: 256,
    }
}

/// A faixa ao lado da última página do instalador, na proporção que o Inno Setup usa.
#[cfg(test)]
fn banner() -> image::RgbaImage {
    let (wide, high) = (492, 942);
    let mut image = Pixmap::new(wide, high).unwrap();
    let c = &crate::theme::ESCURO;
    let (w, h) = (wide as f32, high as f32);
    let page = outline(&[[0., 0.], [w, 0.], [w, h], [0., h]]);
    fill(&mut image, page, c.painel, Transform::identity());
    swan(&mut image, &c.marca, [w / 2., h * 0.42], w * 0.7);
    straight(image)
}

/// Confere os ícones e, na montagem do EXE, grava os arquivos que ela e o instalador usam.
#[test]
fn windows_release_icon() -> anyhow::Result<()> {
    let app = ico(draw)?;
    let first = 6 + 16 * app[4] as usize;
    assert_eq!(&app[first..first + 4], b"\x89PNG");
    if std::env::var_os("CISNEL_WINDOWS_ICON").is_some() {
        std::fs::create_dir_all("target")?;
        std::fs::write("target/Cisnel.ico", app)?;
        std::fs::write("target/projeto.ico", project_ico()?)?;
        draw(256).save("target/instalador-marca.png")?;
        banner().save("target/instalador-lado.png")?;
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

/// O ícone do projeto mostra a marca em branco e vermelho sobre uma folha, com o canto dobrado
/// e os lados vazios que o separam do quadrado do programa.
#[test]
fn the_project_icon_is_a_sheet_with_the_white_and_red_swan() {
    for edge in [16, 24, 32, 48, 256] {
        let icon = sheet(edge);
        let area = (edge * edge) as usize;
        let part =
            |is: fn([u8; 4]) -> bool| icon.pixels().filter(|p| is(p.0)).count() * 1000 / area;
        assert!(
            part(|[r, g, b, a]| a > 240 && r < 60 && g < 60 && b < 60) >= 200,
            "{edge}"
        );
        assert!(
            part(|[r, g, b, _]| r > 190 && g > 190 && b > 190) >= 60,
            "{edge}"
        );
        assert!(
            part(|[r, g, b, _]| r > 120 && g < 70 && b < 70) >= 7,
            "{edge}"
        );
        assert_eq!(icon.get_pixel(0, edge / 2).0[3], 0);
        assert_eq!(icon.get_pixel(edge * 7 / 8 - 1, 0).0[3], 0, "canto dobrado");
    }
}

/// Os números que o Windows mostra em Propriedades são os do `Cargo.toml`.
#[test]
fn windows_shows_the_right_version() {
    let rc = include_str!("windows.rc");
    let version = env!("CARGO_PKG_VERSION");
    let commas = version.replace('.', ",");
    assert!(rc.contains(&format!("FILEVERSION {commas},0\n")));
    assert!(rc.contains(&format!("PRODUCTVERSION {commas},0\n")));
    assert_eq!(rc.matches(&format!("\"{version}\\0\"")).count(), 2);
}
