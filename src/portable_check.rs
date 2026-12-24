// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

pub(crate) fn verify() -> anyhow::Result<()> {
    ensure!(
        crate::components::portable(),
        "EXE sem componentes incorporados"
    );
    let rect = Bounds {
        min: [10., 10.],
        max: [80., 40.],
    };
    let doc = Doc {
        size: [100., 80.],
        shapes: vec![Shape::new("Quadro", vec![rect.rect()], TEAL)],
        ..Doc::default()
    };
    let raw = output::encode(&doc, "studio3", 96).context("Exportação STUDIO3")?;
    let page = import::studio_page(&raw).context("Página STUDIO3 ausente")?;
    let shapes =
        import::studio3::studio_layers(&raw, &mut Default::default()).context("Leitura STUDIO3")?;
    ensure!(
        distance(page, doc.size) < 0.001
            && shapes.len() == 1
            && shapes[0].raster.is_none()
            && distance(shapes[0].bbox().min, rect.min) < 0.01
            && distance(shapes[0].bbox().max, rect.max) < 0.01,
        "Página ou retângulo alterado no STUDIO3"
    );

    let temp = tempfile::tempdir()?;
    // O pacote público não traz os conversores.
    let has = |component| crate::components::root(component).is_some();
    let inkscape = has("inkscape/bin/inkscape.com");
    for (ext, on) in [
        ("pdf", inkscape),
        ("eps", inkscape && has("ghostscript/bin/gswin64c.exe")),
    ] {
        if !on {
            continue;
        }
        let path = temp.path().join(format!("quadro.{ext}"));
        fs::write(&path, output::encode(&doc, ext, 96)?)?;
        let (items, _) = import::import_with_layers(&path, &Default::default(), 0., 100., TEAL)
            .with_context(|| format!("Conversão de {ext}"))?;
        ensure!(
            items
                .iter()
                .any(|s| s.raster.is_none() && distance(s.bbox().size(), rect.size()) < 0.5),
            "Retângulo vetorial ausente ou fora de escala em {ext}"
        );
    }

    let job = plotter::job(&doc, &plotter::Setup::default(), true)?;
    plotter::run_job(job).context("Simulação offline da plotter")?;

    let photo = image::GrayImage::from_fn(400, 300, |x, y| {
        image::Luma([if (50..350).contains(&x) && (40..260).contains(&y) {
            240
        } else {
            15
        }])
    });
    let mut data = std::io::Cursor::new(vec![]);
    photo.write_to(&mut data, image::ImageFormat::Png)?;
    let shape = images::bitmap(data.get_ref(), 100., "Teste")?;
    let sheet = vision::correct(&shape, [150., 110.], None).context("Correção da foto")?;
    ensure!(
        sheet.bbox().size() == [150., 110.],
        "Dimensão incorreta da folha"
    );

    // Melco EXP stores relative stitch movements in tenths of a millimetre.
    let file = temp.path().join("pontos.exp");
    fs::write(&file, [0u8, 0, 30, 0, 0, 20])?;
    let threads = embroidery::load(&file).context("Importação de bordado EXP")?;
    ensure!(
        threads.len() == 1
            && threads[0].embroidery_thread == Some(1)
            && distance(threads[0].bbox().size(), [3., 2.]) < 0.001,
        "Pontos de bordado inconsistentes"
    );
    Ok(())
}
