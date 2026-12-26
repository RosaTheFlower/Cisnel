// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::object_ops::ObjectOp;
use geo::{Area, BooleanOps};
fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::new(
        "Quadro",
        vec![
            Bounds {
                min: [x, y],
                max: [x + w, y + h],
            }
            .rect(),
        ],
        TEAL,
    )
}
fn sample() -> Doc {
    Doc {
        size: [100., 80.],
        shapes: vec![rect(5., 10., 70., 30.), rect(30., 55., 20., 10.)],
        ..Doc::default()
    }
}
#[test]
fn studio3_control_files() -> Result<()> {
    use crate::import::studio3;
    if std::env::var_os("CISNEL_STUDIO3_FIXTURE").is_none() {
        return Ok(());
    }
    fn check(raw: &[u8], size: Pt) -> Result<()> {
        let page = studio3::studio_page(raw).context("Página ausente")?;
        assert!(
            distance(page, size) < 0.001,
            "Página {page:?}, esperada {size:?}"
        );
        let shapes = studio3::studio(raw)?;
        assert_eq!(shapes.len(), 2);
        let boxes: Vec<_> = shapes.iter().map(|s| bounds([s]).unwrap()).collect();
        for expected in &sample().shapes {
            let b = bounds([expected]).unwrap();
            assert!(
                boxes
                    .iter()
                    .any(|a| distance(a.min, b.min) < 0.01 && distance(a.max, b.max) < 0.01),
                "Objeto fora da posição esperada em {page:?}"
            );
        }
        Ok(())
    }
    let dir = std::path::Path::new("target/validation-art");
    std::fs::create_dir_all(dir)?;
    for (name, size) in [
        ("100x80", [100., 80.]),
        ("A4", [210., 297.]),
        ("12x12", [304.8, 304.8]),
    ] {
        let raw = studio3::encode(&Doc { size, ..sample() })?;
        check(&raw, size)?;
        write_atomic(&dir.join(format!("controle-{name}.studio3")), &raw)?;
        let returned = dir.join(format!("retorno-{name}.studio3"));
        if returned.exists() {
            println!("Verificando {}", returned.display());
            check(&std::fs::read(returned)?, size)?;
        }
    }
    Ok(())
}
#[test]
fn key_chords_use_modifiers_at_press() {
    let mut app = App::default();
    app.desktop.home = false;
    app.pan = Vec2::new(398., 189.);
    let ctx = egui::Context::default();
    let key = |modifiers, repeat| egui::Event::Key {
        key: egui::Key::N,
        physical_key: None,
        pressed: true,
        repeat,
        modifiers,
    };
    let frame = |a: &mut App, events| {
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| a.shortcuts(ctx),
        );
    };
    frame(
        &mut app,
        vec![
            key(egui::Modifiers::CTRL, false),
            key(egui::Modifiers::CTRL, true),
        ],
    );
    assert_eq!(app.pan, Vec2::ZERO);
    assert!(app.tool == Tool::Select);
    app.activate(0);
    assert_eq!(app.pan, Vec2::new(398., 189.));
    frame(
        &mut app,
        vec![
            egui::Event::Key {
                key: egui::Key::N,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            key(egui::Modifiers::NONE, false),
        ],
    );
    assert!(app.tool == Tool::Edit);
    assert_eq!(app.pan, Vec2::new(398., 189.));
}

#[test]
fn production_geometry() -> Result<()> {
    let two = [rect(0., 0., 10., 10.), rect(5., 0., 10., 10.)];
    for (op, area) in [
        (ObjectOp::Weld, 150.),
        (ObjectOp::Subtract, 50.),
        (ObjectOp::Exclude, 100.),
        (ObjectOp::Intersect, 50.),
    ] {
        let units = two.clone().map(|s| vec![s]);
        let result = object_ops::blend(&units, op)?;
        let sum: f64 = (result.iter()).map(|s| s.polygons().unsigned_area()).sum();
        assert!((sum - area).abs() < 0.001, "{op:?} {sum}")
    }
    let result = combine(&two, "Contorno", 2.)?;
    assert!((result.bbox().size()[0] - 19.).abs() < 0.01);
    let mut packed = vec![rect(0., 0., 14., 7.), rect(0., 0., 14., 7.)];
    nest(&mut packed, [20., 18.], 1.)?;
    let frame = Bounds {
        min: [0.; 2],
        max: [20., 18.],
    };
    assert!(
        packed
            .iter()
            .all(|s| frame.contains(s.bbox().min) && frame.contains(s.bbox().max))
    );
    assert!(weed(&packed, 1.)?.paths.len() > 1);
    assert_eq!(stones(&two[..1], 3., 1.)?.paths.len(), 10);
    assert!(nest(&mut packed, [6.; 2], 1.).is_err());
    Ok(())
}
#[test]
fn interchange() -> Result<()> {
    let doc = sample();
    let folder = std::path::Path::new("target/validation-art");
    fs::create_dir_all(folder)?;
    for ext in [
        "cisnel", "rustcut", "srust", "svg", "png", "jpg", "dxf", "pdf", "plt",
    ] {
        let bytes = output::encode(&doc, ext, 96)?;
        fs::write(folder.join(format!("test.{ext}")), &bytes)?;
        match ext {
            "cisnel" | "rustcut" | "srust" => {
                assert_eq!(serde_json::from_slice::<Doc>(&bytes)?, doc)
            }
            "svg" => {
                let shapes = import::svg(&bytes, &Default::default())?;
                assert!((shapes[0].bbox().size()[0] - 70.).abs() < 0.01)
            }
            "jpg" | "png" => {
                assert_eq!(image::load_from_memory(&bytes)?.width(), 378);
                let shape = import::trace(&bytes, 180., 100., INK)?;
                assert_eq!(shape.paths.len(), 2)
            }
            "dxf" => assert_eq!(import::dxf(std::str::from_utf8(&bytes)?)?.len(), 2),
            "plt" => assert!(bytes.starts_with(b"IN;PA;")),
            "pdf" => {
                assert!(bytes.starts_with(b"%PDF-"));
                let data = String::from_utf8_lossy(&bytes);
                let media = data
                    .split_once("/MediaBox")
                    .unwrap()
                    .1
                    .split_once('[')
                    .unwrap()
                    .1
                    .split_once(']')
                    .unwrap()
                    .0;
                let pts: Vec<f64> = media
                    .split_whitespace()
                    .map(|s| s.parse().unwrap())
                    .collect();
                for axis in 0..2 {
                    assert!((pts[axis + 2] * 25.4 / 72. - doc.size[axis]).abs() < 0.002);
                }
            }
            _ => unreachable!(),
        }
    }
    let data = output::tiles(&doc, [52., 80.], 4.)?;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data))?;
    assert_eq!(archive.len(), 2);
    let mut svg = String::new();
    std::io::Read::read_to_string(&mut archive.by_index(1)?, &mut svg)?;
    let shapes = import::svg(svg.as_bytes(), &Default::default())?;
    assert!((shapes[0].bbox().size()[0] - 27.).abs() < 0.01);
    Ok(())
}
#[test]
fn studio3_sample_layout() -> Result<()> {
    let triangle = Shape::new(
        "Triângulo",
        vec![vec![[2., 30.], [11., 30.], [6.5, 22.], [2., 30.]]],
        INK,
    );
    let doc = Doc {
        shapes: vec![rect(1., 5., 10., 10.), triangle],
        ..sample()
    };
    let bytes = import::studio3::encode(&doc)?;
    let paths = import::studio(&bytes)?;
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[0].paths[0].len(), 5);
    assert_eq!(paths[1].paths[0].len(), 4);
    assert!((paths[0].bbox().size()[0] - 10.).abs() < 0.001);
    assert!((paths[1].bbox().center()[0] - 6.5).abs() < 0.001);
    let body = 1024 + u64::from_le_bytes(bytes[16..24].try_into()?) as usize;
    for i in [0, 13, 24, 1024, body / 2, body - 1] {
        assert!(import::studio(&bytes[..i]).is_err(), "{i}")
    }
    Ok(())
}
#[test]
fn text_and_editor_history() -> Result<()> {
    let mut a = App::default();
    let s = import::text_shape("Ação", "Arial", 20., TEAL, &a.fonts)?;
    assert!((s.bbox().size()[1] - 20.).abs() < 0.001);
    a.add(vec![s], false);
    a.paste(a.chosen());
    assert_eq!(a.doc.shapes.len(), 2);
    a.history(true);
    assert_eq!(a.doc.shapes.len(), 1);
    a.history(false);
    assert_eq!(a.doc.shapes.len(), 2);
    a.all();
    a.delete();
    assert!(a.doc.shapes.is_empty());
    a.history(true);
    assert_eq!(a.doc.shapes.len(), 2);
    Ok(())
}
#[test]
fn editor_pointer_workflow() {
    use egui::{Event, Modifiers, PointerButton, RawInput, pos2};
    let ctx = egui::Context::default();
    ui::style(&ctx);
    let mut app = App::default();
    let frame = |app: &mut App, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                pos2(0., 0.),
                egui::vec2(1360., 860.),
            )),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.render(ctx));
        assert!(!ctx.tessellate(out.shapes, out.pixels_per_point).is_empty());
    };
    let event = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    app.settings.outline_only = false;
    frame(&mut app, vec![]);
    app.tool = Tool::Rect;
    let a = pos2(440., 300.);
    let b = pos2(600., 520.);
    frame(&mut app, vec![Event::PointerMoved(a), event(a, true)]);
    frame(&mut app, vec![Event::PointerMoved(b)]);
    frame(&mut app, vec![event(b, false)]);
    assert_eq!(app.doc.shapes.len(), 1);
    assert_eq!(app.sel, [0]);
    let start = app.bbox().unwrap().min;
    let c = pos2(510., 390.);
    let d = pos2(540., 410.);
    frame(&mut app, vec![Event::PointerMoved(c), event(c, true)]);
    frame(&mut app, vec![Event::PointerMoved(d)]);
    frame(&mut app, vec![event(d, false)]);
    assert!(app.bbox().unwrap().min[0] > start[0]);
    app.history(true);
    assert_eq!(app.doc.shapes[0].bbox().min, start);
    for tab in [
        Panel::Design,
        Panel::Pro,
        Panel::Layers,
        Panel::Text,
        Panel::Paint,
        Panel::Page,
        Panel::Grid,
        Panel::Image,
        Panel::Tiles,
        Panel::Warp,
        Panel::Data,
        Panel::Replicate,
        Panel::Effects,
        Panel::Rhinestones,
        Panel::Marks,
        Panel::Paths,
        Panel::Cut,
    ] {
        app.all();
        app.panel = tab;
        frame(&mut app, vec![]);
    }
}
#[test]
fn pdf_converter_round_trip() -> Result<()> {
    if !std::path::Path::new("target/inkscape/bin/inkscape.com").is_file() {
        return Ok(());
    }
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("input.pdf");
    fs::write(&path, output::encode(&sample(), "pdf", 300)?)?;
    let items = import::import(&path, &Default::default(), 128., 100., TEAL)?;
    let b = bounds(&items).unwrap();
    assert!((b.size()[0] - 70.).abs() < 0.05, "{b:?}");
    Ok(())
}
#[test]
fn contour_packing_and_group_integrity() -> Result<()> {
    let l = Shape::new(
        "L",
        vec![vec![
            [0., 0.],
            [30., 0.],
            [30., 8.],
            [8., 8.],
            [8., 30.],
            [0., 30.],
            [0., 0.],
        ]],
        TEAL,
    );
    let mut parts = vec![l, rect(0., 0., 15., 15.)];
    assert!(arrange(&mut parts, [34., 34.], 1., false).is_err());
    arrange(&mut parts, [34., 34.], 1., true)?;
    assert!(
        parts[0]
            .polygons()
            .intersection(&parts[1].polygons())
            .0
            .is_empty()
    );
    for item in &mut parts {
        item.group = 1;
    }
    let centers = |p: &[Shape]| distance(p[0].bbox().center(), p[1].bbox().center());
    let original = centers(&parts);
    arrange(&mut parts, [55., 40.], 2., false)?;
    assert!((centers(&parts) - original).abs() < 0.001);
    Ok(())
}
#[test]
fn offline_driver_and_operation_filters() -> Result<()> {
    let mut doc = sample();
    doc.shapes[1].action = Action::Print;
    doc.passes = 2;
    let mut setup = plotter::Setup::default();
    assert!(plotter::job(&doc, &setup, false).is_err());
    setup.layer = Some(2);
    assert!(plotter::selected_paths(&doc, &setup).is_empty());
    setup.layer = None;
    setup.color = Some([12, 34, 56]);
    assert!(plotter::job(&doc, &setup, true).is_err());
    doc.shapes[0].appearance.edge = setup.color;
    doc.shapes[0].fill = true;
    setup.by_line = true;
    assert_eq!(plotter::selected_paths(&doc, &setup).len(), 1);
    setup.color = None;
    setup.link = "BLE".into();
    assert!(plotter::job(&doc, &setup, false).is_err());
    if std::path::Path::new("target/plotter-libs/usb").exists() {
        let result = plotter::run_job(plotter::job(&doc, &setup, true)?)?;
        assert!(result.contains("2 caminhos"), "{result}");
        doc.size = [210., 297.];
        doc.marks = true;
        doc.shapes[0].translate([40., 40.]);
        for model in ["Cameo3", "Cameo4", "Cameo5", "Cameo5_Alpha", "Portrait4"] {
            setup.model = model.into();
            doc.registration_settings.four = plotter::four_marks(model);
            if model == "Portrait4" {
                setup.mat = "portrait_8_5x12".into();
            }
            let result = plotter::run_job(plotter::job(&doc, &setup, true)?)?;
            assert!(result.contains("10 pontos"), "{model} {result}");
        }
    }
    doc.shapes[0].translate([-150., 0.]);
    assert!(plotter::job(&doc, &setup, true).is_err());
    Ok(())
}
#[test]
fn raster_workflow() -> Result<()> {
    let mut pixels = image::RgbaImage::new(100, 80);
    for y in 10..70 {
        for x in 10..80 {
            pixels.put_pixel(x, y, image::Rgba([230, 36, 52, 255]));
        }
    }
    let mut bytes = std::io::Cursor::new(vec![]);
    pixels.write_to(&mut bytes, image::ImageFormat::Png)?;
    let art = images::bitmap(bytes.get_ref(), 100., "Foto")?;
    let calibrated = images::rectify(&art, &art.paths[0][..4], [100., 80.])?;
    assert_eq!(calibrated.frame().min, [0., 0.]);
    // Só o desenho conta na seleção: a sobra transparente fica de fora.
    assert!(distance(calibrated.bbox().min, [10., 10.]) < 0.3);
    let outline = images::outline(&calibrated, 128., TEAL, true, true)?;
    assert!((outline.bbox().size()[0] - 70.).abs() < 1.);
    let mut doc = Doc {
        size: [100., 80.],
        shapes: vec![calibrated, outline],
        ..Default::default()
    };
    let raw = output::encode(&doc, output::PROJECT_EXT, 96)?;
    assert_eq!(serde_json::from_slice::<Doc>(&raw)?, doc);
    assert_eq!(output::cut_paths(&doc).len(), 1);
    let png = image::load_from_memory(&output::encode(&doc, "png", 96)?)?.into_rgba8();
    assert!(png.get_pixel(180, 120).0[0] > 220);
    assert_eq!(png.get_pixel(0, 0).0[3], 0);
    let pdf = output::encode(&doc, "pdf", 96)?;
    assert!(pdf.starts_with(b"%PDF"));
    doc.shapes[0].rotate([50., 40.], 90.);
    let svg = output::encode(&doc, "svg", 96)?;
    let items = import::svg(&svg, &Default::default())?;
    assert!(items[0].raster.is_some());
    assert!((items[0].frame().size()[0] - 80.).abs() < 0.01);
    Ok(())
}
#[test]
fn backwards_compatible_document() -> Result<()> {
    let json = serde_json::to_string(&sample())?.replace("\"no_print\":false,", "");
    let old: Doc = serde_json::from_str(&json)?;
    assert_eq!(old, sample());
    Ok(())
}

#[test]
fn tools_and_undo() -> Result<()> {
    let mut a = App::default();
    a.add(vec![rect(0., 0., 20., 20.)], false);
    a.edit_node([10., 0.], 1., false);
    assert_eq!(a.doc.shapes[0].paths[0].len(), 6);
    a.edit_node([10., 0.], 1., true);
    assert_eq!(a.doc.shapes[0].paths[0].len(), 5);
    a.slice(vec![[10., -5.], [10., 25.]], 0.02);
    assert_eq!(a.doc.shapes.len(), 2);
    a.history(true);
    assert_eq!(a.doc.shapes.len(), 1);
    let stripes = editing::hatch(&a.doc.shapes[0], 2., 0.)?;
    assert_eq!(stripes.paths.len(), 10);
    assert_eq!(stripes.action, Action::Draw);
    let text = import::text_shape("Linha\nDois", "Arial", 10., INK, &a.fonts)?;
    let bend = editing::deform_text(&text, &vec![[0., 10.], [50., 10.], [95., 45.]])?;
    assert!(bend.text.is_none());
    assert!(bend.bbox().min[0] > 0.);
    Ok(())
}
#[test]
fn independent_tabs_and_library() -> Result<()> {
    let mut a = App::default();
    a.add(vec![rect(4., 5., 15., 16.)], false);
    a.zoom = 2.;
    a.new_tab(Doc::default(), None);
    a.add(vec![rect(50., 40., 25., 25.)], false);
    a.new_tab(sample(), None);
    a.activate(0);
    assert_eq!(a.zoom, 2.);
    assert_eq!(a.sel, [0]);
    a.history(true);
    assert!(a.doc.shapes.is_empty());
    a.activate(1);
    assert_eq!(a.doc.shapes[0].bbox().min, [50., 40.]);
    a.activate(2);
    assert_eq!(a.doc, sample());
    a.close_tab();
    assert_eq!(a.doc.shapes[0].bbox().min, [50., 40.]);
    a.activate(0);
    a.history(false);
    assert_eq!(a.doc.shapes[0].bbox().min, [4., 5.]);
    let folder = tempfile::tempdir()?;
    fs::write(
        folder.path().join("sample.cisnel"),
        serde_json::to_vec(&sample())?,
    )?;
    a.workspace.list(folder.path().into())?;
    a.workspace.library = true;
    let ctx = egui::Context::default();
    ui::style(&ctx);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200., 760.),
        )),
        ..Default::default()
    };
    let out = ctx.run(raw, |ctx| a.render(ctx));
    assert!(!out.shapes.is_empty());
    Ok(())
}
#[test]
fn styled_svg_and_compound_studio3_document() -> Result<()> {
    let mut doc = sample();
    let style = Appearance {
        opacity: 63,
        fill_opacity: 0,
        stroke_opacity: 78,
        width: 1.5,
        dashed: true,
        edge: Some(INK),
        gradient: Some([250, 170, 5]),
        ..Default::default()
    };
    doc.shapes[0].appearance = style.clone();
    let items = import::svg(output::svg(&doc).as_bytes(), &Default::default())?;
    let read = &items[0].appearance;
    assert_eq!(read.gradient, style.gradient);
    assert_eq!(read.edge, style.edge);
    assert!(read.dashed);
    assert_eq!(read.opacity, style.opacity);
    assert_eq!(read.fill_opacity, 0);
    assert_eq!(read.stroke_opacity, 78);
    assert!((read.width - style.width).abs() < 0.001);
    // Um anel de quatro contornos em uma página A4, na ida e volta do STUDIO3.
    let ring = [
        [20., 20., 60.],
        [30., 30., 40.],
        [90., 20., 9.],
        [90., 60., 9.],
    ];
    let shape = Shape::new(
        "Alvo",
        ring.map(|[x, y, w]| Bounds::between([x, y], [x + w, y + w]).rect())
            .into(),
        INK,
    );
    let page = Doc {
        size: [210., 297.],
        shapes: vec![shape.clone()],
        ..Default::default()
    };
    let data = import::studio3::encode(&page)?;
    assert_eq!(import::studio_page(&data), Some([210., 297.]));
    let shapes = import::studio(&data)?;
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].paths.len(), 4);
    assert!(distance(shapes[0].bbox().min, shape.bbox().min) < 0.001);
    assert!(distance(shapes[0].bbox().max, shape.bbox().max) < 0.001);
    Ok(())
}
#[test]
fn open_merge_and_recover() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let file = temp.path().join("art.svg");
    fs::write(&file, output::svg(&sample()))?;
    let mut a = App::default();
    a.add(vec![rect(0., 0., 10., 10.)], false);
    let first = a.doc.clone();
    a.load_art(file.clone(), false)?;
    assert_eq!(a.doc.shapes.len(), 2);
    a.activate(0);
    assert_eq!(a.doc, first);
    assert!(a.load_art(temp.path().join("missing.svg"), false).is_err());
    assert_eq!(a.doc, first);
    a.load_art(file, true)?;
    assert_eq!(a.doc.shapes.len(), 3);
    a.history(true);
    assert_eq!(a.doc, first);
    Ok(())
}

#[test]
fn open_svg_preserves_named_layers_and_groups() -> Result<()> {
    let mut d = Doc::default();
    d.layer_names.insert(7, "Azul & verde".into());
    let mut shape = Shape::new(
        "Peça especial",
        vec![Bounds::between([2., 3.], [12., 13.]).rect()],
        TEAL,
    );
    shape.layer = 7;
    shape.group = 3;
    d.shapes.push(shape);
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("arte.svg");
    fs::write(&path, output::svg(&d))?;
    let mut app = App {
        layer: 4,
        ..App::default()
    };
    app.open(path.clone())?;
    assert_eq!(app.doc.layer_names.get(&7), d.layer_names.get(&7));
    assert_eq!(app.doc.shapes[0].name, "Peça especial");
    assert_eq!(app.doc.shapes[0].layer, 7);
    app.open(path)?;
    assert_ne!(app.doc.shapes[0].group, app.doc.shapes[1].group);
    app.history(true);
    assert_eq!(app.doc.shapes.len(), 1);
    Ok(())
}

#[test]
fn staging_area_keeps_partial_overruns_for_validation() {
    let mut doc = sample();
    for delta in [[-100., 0.], [100., 0.], [0., -80.], [0., 80.]] {
        let mut parked = doc.shapes[0].clone();
        parked.translate(delta);
        doc.shapes.push(parked);
    }
    assert_eq!(output::cut_paths(&doc).len(), 2);
    doc.shapes[0].translate([-10., 0.]);
    assert_eq!(output::cut_paths(&doc).len(), 2);
    assert!(plotter::job(&doc, &plotter::Setup::default(), true).is_err());
}

#[test]
fn gradient_pdf_pixels_on_white() -> Result<()> {
    let mut s = rect(0., 0., 25.4, 25.4);
    s.fill = true;
    s.color = [255, 0, 0];
    s.appearance.gradient = Some([0, 0, 255]);
    s.appearance.gradient_stops = vec![(0.25, [0, 255, 0]), (0.75, [255, 255, 0])];
    s.appearance.gradient_alpha = vec![100, 40, 80, 10];
    let doc = Doc {
        size: [25.4; 2],
        shapes: vec![s],
        ..Default::default()
    };
    let dir = tempfile::tempdir()?;
    let pdf = dir.path().join("gradient.pdf");
    fs::write(&pdf, output::encode(&doc, "pdf", 200)?)?;
    let png = image::load_from_memory(&output::encode(&doc, "png", 200)?)?.to_rgba8();
    let rendered = std::process::Command::new("pdftoppm")
        .current_dir(dir.path())
        .args(["-singlefile", "-r", "200", "-png", "gradient.pdf", "page"])
        .output();
    if matches!(&rendered,Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        eprintln!("pdftoppm ausente, comparação visual indisponível");
        return Ok(());
    }
    let result = rendered?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let page = image::open(dir.path().join("page.png"))?.to_rgb8();
    assert!(page.width().abs_diff(200) <= 1 && page.height().abs_diff(200) <= 1);
    let mut max_delta = 0;
    for x in 2..198 {
        let rgba = png.get_pixel(x, 100).0;
        for (channel, &v) in page.get_pixel(x, 100).0.iter().enumerate() {
            let a = rgba[3] as f32 / 255.;
            let expected = (rgba[channel] as f32 * a + 255. * (1. - a)).round() as u8;
            max_delta = max_delta.max(v.abs_diff(expected));
        }
    }
    println!("PDF versus PNG, diferença máxima por canal: {max_delta}");
    assert!(max_delta <= 12);
    Ok(())
}

#[test]
fn send_outline_keeps_editable_sources() {
    let mut app = App::default();
    app.doc.shapes = vec![rect(0., 0., 20., 20.), rect(10., 0., 20., 20.)];
    for shape in &mut app.doc.shapes {
        shape.send_outline = true;
    }
    let before = app.doc.clone();
    let output = app.cut_document();
    assert_eq!(output.shapes.len(), 1);
    assert_eq!(output.shapes[0].paths.len(), 1);
    assert_eq!(app.doc, before);
}
#[test]
fn send_editor_labels_fit_both_layouts() {
    for (width, height) in [(780., 480.), (1366., 768.), (1920., 1080.), (3392., 1417.)] {
        for standard in [false, true] {
            let mut app = App {
                panel: Panel::Cut,
                ..Default::default()
            };
            app.desktop.send_standard = standard;
            let ctx = egui::Context::default();
            ui::style(&ctx);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let _ = ctx.run(input.clone(), |ctx| app.editor(ctx));
            let output = ctx.run(input, |ctx| app.editor(ctx));
            let action = if standard { "Teste" } else { "Conectar" };
            for label in [
                "Conexão",
                "Corte",
                action,
                "Todas",
                "Só a borda",
                "Não cortar",
            ] {
                if width < 1000. && ["Todas", "Só a borda", "Não cortar"].contains(&label) {
                    // Sem espaço para os nomes, ficam o número, o desenho e a dica.
                    continue;
                }
                let visible = output.shapes.iter().any(|clipped| {
                    let egui::Shape::Text(text) = &clipped.shape else {
                        return false;
                    };
                    text.galley.text().trim() == label
                        && screen
                            .intersect(clipped.clip_rect)
                            .expand(0.5)
                            .contains_rect(text.visual_bounding_rect())
                });
                assert!(
                    visible,
                    "{label} ausente ou cortado em {width}x{height}, padrão={standard}"
                );
            }
        }
    }
}

#[test]
fn navigation_and_send_controls_at_every_size() -> Result<()> {
    use egui::{Event, PointerButton, Pos2, RawInput, Rect, vec2};
    for (width, height) in [(1366., 768.), (1536., 864.), (1920., 1080.), (3392., 1417.)] {
        let mut app = App::default();
        app.doc.size = [304.8; 2];
        app.saved = app.doc.clone();
        let ctx = egui::Context::default();
        ui::style(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
        let frame = |app: &mut App, events| {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| app.render(ctx),
            )
        };
        let find = |out: &egui::FullOutput, name: &str| -> Result<Pos2> {
            out.shapes
                .iter()
                .find_map(|s| {
                    let egui::Shape::Text(t) = &s.shape else {
                        return None;
                    };
                    let rect = t.visual_bounding_rect();
                    (t.galley.text() == name
                        && s.clip_rect.intersect(screen).expand(1.).contains_rect(rect))
                    .then(|| rect.center())
                })
                .with_context(|| {
                    format!("Controle ausente ou cortado em {width} × {height} · {name}")
                })
        };
        let click = |app: &mut App, at: Pos2| {
            let press = |pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(app, vec![Event::PointerMoved(at)]);
            frame(app, vec![press(true)]);
            frame(app, vec![press(false)]);
            frame(app, vec![]);
            frame(app, vec![])
        };
        frame(&mut app, vec![]);
        let design = frame(&mut app, vec![]);
        for name in ["Desenhar", "Biblioteca", "Enviar", "Sem título-1"] {
            find(&design, name)?;
        }
        let place = |name: &str| ui::marcado(&ctx, name).unwrap();
        let (area, paper) = (place("área"), place("papel"));
        assert!(area.shrink(8.).contains_rect(paper), "{paper:?}");
        assert!((area.center() - paper.center()).length() < 1.);
        app.doc.shapes = vec![rect(40., 40., 20., 20.)];
        let guide = click(&mut app, place("nav.enviar").center());
        assert!(app.panel == Panel::Cut);
        find(&guide, "Escolha a máquina")?;
        let (bar, paper) = (place("linha 0"), place("papel"));
        assert!(bar.bottom() < paper.top(), "{bar:?} {paper:?}");
        assert!(place("área").contains_rect(paper));
        find(&guide, "Conectar")?;
        let standard = click(&mut app, find(&guide, "Corte")?);
        assert!(app.desktop.send_standard);
        for name in [
            "Suporte 1",
            "Suporte 2",
            "Material",
            "Desenhar",
            "Teste",
            "Enviar para a máquina",
            "Todos os ajustes",
        ] {
            find(&standard, name)?;
        }
        let holder = click(&mut app, find(&standard, "Suporte 2")?);
        assert_eq!(app.fleet.setup.finishing.holder, 2);
        let advanced = click(&mut app, find(&holder, "Todos os ajustes")?);
        assert!(app.desktop.expanded_send);
        find(&advanced, "Cortar somente a seleção")?;
        find(&advanced, "Teste")?;
        app.sel = vec![0];
        frame(&mut app, vec![]);
        // Um clique em cada ação da faixa.
        for (i, action, holder, outline) in [
            (2, Action::Cut, 2, false),
            (1, Action::Cut, 1, true),
            (3, Action::Cut, 2, true),
            (0, Action::Cut, 1, false),
            (4, Action::Print, 0, false),
        ] {
            click(&mut app, place(&format!("linha {i}")).center());
            assert_eq!(app.sel, [0]);
            let s = &app.doc.shapes[0];
            assert_eq!(
                (s.action, s.send_holder, s.send_outline),
                (action, holder, outline)
            );
        }
        let back = click(&mut app, place("nav.desenhar").center());
        assert!(app.panel != Panel::Cut);
        find(&back, "Desenhar")?;
        let mark = |name: &str| place(name).center();
        click(&mut app, mark("combinar"));
        assert_eq!(app.desktop.section, Some(sections::COMBINAR));
        let offset = click(&mut app, mark("paralela"));
        assert_eq!(app.desktop.section, Some(sections::PARALELA));
        find(&offset, "Por fora")?;
        click(&mut app, mark("paralela"));
        assert!(!app.desktop.inspector);
        click(&mut app, mark("Lápis • F"));
        assert!(app.tool == Tool::Pencil);
        click(&mut app, mark("Seleção • V"));
        assert!(app.tool == Tool::Select);
        click(&mut app, mark("nav.biblioteca"));
        assert!(app.workspace.library);
        assert!(!app.fleet.busy());
    }
    Ok(())
}

#[test]
fn selection_does_not_change_imported_art() -> Result<()> {
    let mut app = App::default();
    let original = app.doc.clone();
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("arte.studio3");
    let mut art = rect(1., 1., 30., 20.);
    art.fill = false;
    art.appearance.width = 0.;
    let doc = Doc {
        shapes: vec![art],
        ..Default::default()
    };
    fs::write(&path, import::studio3::encode(&doc)?)?;
    app.load_art(path, false)?;
    assert_eq!(app.doc.shapes.len(), 1);
    assert_eq!(app.doc.shapes[0].appearance.width, 0.);
    let context = egui::Context::default();
    ui::style(&context);
    let imported = app.doc.clone();
    for _ in 0..5 {
        let _ = context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1366., 768.),
                )),
                ..Default::default()
            },
            |ctx| app.render(ctx),
        );
        assert_eq!(app.doc, imported);
        assert_eq!(app.undo.len(), 1);
    }
    app.history(true);
    assert_eq!(app.doc, original);
    Ok(())
}

#[test]
fn imported_art_names_its_tab_without_becoming_the_project_file() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let svg = |name: &str| -> Result<std::path::PathBuf> {
        let path = temp.path().join(name);
        std::fs::write(
            &path,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10"><path d="M1 1H9V9Z"/></svg>"#,
        )?;
        Ok(path)
    };
    let mut app = App::default();
    app.load_art(svg("Flor da Mãe.svg")?, false)?;
    assert_eq!(app.title(), "Flor da Mãe");
    // Salvar continua pedindo destino: o original importado não é sobrescrito.
    assert!(app.file.is_none());
    app.load_art(svg("Selo.svg")?, true)?;
    assert_eq!(app.title(), "Flor da Mãe");
    app.load_art(svg("Outra.svg")?, false)?;
    assert_eq!(app.title(), "Outra");
    app.activate(0);
    assert_eq!(app.title(), "Flor da Mãe");
    app.new_design();
    assert_eq!(app.title(), "Sem título");
    Ok(())
}

#[test]
fn menus_show_and_run_object_commands() {
    use eframe::egui::{
        Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape as Paint, vec2,
    };
    for size in [vec2(1366., 768.), vec2(1920., 1080.), vec2(3392., 1417.)] {
        let ctx = eframe::egui::Context::default();
        crate::ui::style(&ctx);
        let mut app = App::default();
        app.new_design();
        let rect = |x: f64| {
            Shape::new(
                "R",
                vec![Bounds::between([x, 10.], [x + 20., 30.]).rect()],
                INK,
            )
        };
        app.doc.shapes = vec![rect(10.), rect(20.)];
        app.sel = vec![0, 1];
        let frame = |app: &mut App, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                },
                |ctx| app.render(ctx),
            )
        };
        let find = |app: &mut App, label: &str| -> Pos2 {
            for _ in 0..3 {
                frame(app, vec![]);
            }
            let out = frame(app, vec![]);
            let hits: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Paint::Text(t) if t.galley.text().trim() == label => {
                        Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                    }
                    _ => None,
                })
                .collect();
            // Menus são desenhados por último, acima dos painéis.
            *hits
                .last()
                .unwrap_or_else(|| panic!("{label} ausente em {size:?}"))
        };
        let click = |app: &mut App, pos: Pos2| {
            for pressed in [true, false] {
                frame(app, vec![Event::PointerMoved(pos)]);
                frame(
                    app,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::default(),
                    }],
                );
            }
        };
        let camera = (app.zoom, app.pan);
        for label in ["Objeto", "Combinar", "Subtrair tudo"] {
            let pos = find(&mut app, label);
            assert!(Rect::from_min_size(Pos2::ZERO, size).contains(pos));
            click(&mut app, pos);
        }
        let widths: Vec<_> = app.doc.shapes.iter().map(|s| s.bbox().size()[0]).collect();
        assert_eq!(widths, [10., 20.], "{size:?}");
        assert_eq!((app.zoom, app.pan), camera);
        for label in ["Exibir", "Zoom", "200%"] {
            let pos = find(&mut app, label);
            click(&mut app, pos);
        }
        assert_eq!(app.zoom, 2.);
    }
}

#[test]
fn four_registration_marks_follow_the_machine() -> Result<()> {
    let mut app = App::default();
    app.fleet.setup.model = "Cameo5_Alpha".into();
    app.settings.default_marks = true;
    app.settings.default_size = Some([210., 297.]);
    app.new_design();
    // A aba nova herda o modelo e já nasce com quatro marcas.
    assert_eq!(app.fleet.setup.model, "Cameo5_Alpha");
    assert!(app.doc.marks && app.doc.registration_settings.four);
    let marks = app.doc.registration();
    assert_eq!(marks.len(), 1);
    let mut corners: Vec<_> = marks[0].paths.iter().map(|p| p[1]).collect();
    corners.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(
        corners,
        [[10., 10.], [10., 287.], [200., 10.], [200., 287.]]
    );
    for path in &marks[0].paths {
        assert!(path.len() == 3 && !marks[0].fill);
        for end in [path[0], path[2]] {
            assert_eq!(distance(end, path[1]), 20.);
            // Os braços apontam para dentro da folha.
            assert!((10. ..=200.).contains(&end[0]) && (10. ..=287.).contains(&end[1]));
        }
    }
    assert_eq!(app.doc.registration_zones().len(), 4);

    let line = |y: f64| Shape::new("Corte", vec![vec![[150., y], [190., y]]], INK);
    app.doc.shapes = vec![line(150.)];
    let setup = app.fleet.setup.clone();
    let plan = serde_json::to_value(plotter::job(&app.doc, &setup, true)?)?;
    assert_eq!(plan["quad"], true);
    // O quarto canto fica reservado só com quatro marcas.
    app.doc.shapes = vec![line(280.)];
    assert!(plotter::job(&app.doc, &setup, true).is_err());
    app.doc.registration_settings.four = false;
    let plan = serde_json::to_value(plotter::job(&app.doc, &setup, true)?)?;
    assert_eq!(plan["quad"], false);
    app.doc.shapes = vec![line(150.)];
    app.doc.registration_settings.four = true;
    let mut old = setup;
    old.model = "Cameo4".into();
    assert!(plotter::job(&app.doc, &old, true).is_err());

    // Projetos salvos antes desta opção continuam com três marcas.
    let mut saved = serde_json::to_value(&app.doc)?;
    saved["registration_settings"]
        .as_object_mut()
        .unwrap()
        .remove("four");
    let doc: Doc = serde_json::from_value(saved)?;
    assert!(!doc.registration_settings.four && doc.registration().len() == 2);
    Ok(())
}

#[test]
fn one_drag_is_one_undo_step() {
    let mut app = App::default();
    let rect = Bounds::between([10.; 2], [20.; 2]).rect();
    app.doc.shapes = vec![Shape::new("R", vec![rect], INK)];
    app.sel = vec![0];
    let before = app.doc.clone();
    app.pressing = true;
    for i in 1..200 {
        app.change(|s| s.appearance.width = i as f32 / 10.);
    }
    assert_eq!(app.undo.len(), 1);
    // Soltar e arrastar de novo abre outro passo.
    (app.pressing, app.held) = (false, false);
    app.change(|s| s.appearance.opacity = 50);
    app.change(|s| s.appearance.opacity = 40);
    assert_eq!(app.undo.len(), 3);
    for _ in 0..3 {
        app.history(true);
    }
    assert!(app.doc == before);
}

pub(crate) const PANELS: [Panel; 19] = [
    Panel::Page,
    Panel::Grid,
    Panel::Marks,
    Panel::Paint,
    Panel::Paths,
    Panel::Image,
    Panel::Text,
    Panel::Tiles,
    Panel::Media,
    Panel::Effects,
    Panel::Rhinestones,
    Panel::Warp,
    Panel::Replicate,
    Panel::Data,
    Panel::Design,
    Panel::Layers,
    Panel::Pro,
    Panel::Utility,
    Panel::Cut,
];
const SIZES: [[f32; 2]; 5] = [
    [780., 480.],
    [1097., 617.],
    [1366., 768.],
    [1920., 1080.],
    [3392., 1417.],
];
#[test]
fn every_panel_renders_at_every_size() {
    for size in SIZES {
        let ctx = egui::Context::default();
        ui::style(&ctx);
        let mut app = App {
            doc: sample(),
            ..Default::default()
        };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        let frame = |app: &mut App| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.render(ctx));
            assert!(!ctx.tessellate(out.shapes, out.pixels_per_point).is_empty());
        };
        for panel in PANELS {
            for sel in [vec![], vec![0], vec![0, 1]] {
                app.show_panel(panel, None);
                app.sel = sel;
                for _ in 0..3 {
                    frame(&mut app);
                }
                assert!(app.error.is_none(), "{:?}", app.error);
                assert_eq!(app.doc, sample());
                assert!(app.undo.is_empty());
                for name in ["nav.enviar", "aba.nova", "estado.enquadrar"] {
                    let r = ui::marcado(&ctx, name).unwrap();
                    assert!(screen.contains_rect(r), "{name} {r:?} em {size:?}");
                }
                // Sobra desenho mesmo na menor janela.
                let area = ui::marcado(&ctx, "área").unwrap();
                assert!(panel == Panel::Media || area.height() >= 320., "{area:?}");
            }
        }
    }
}
/// Projeto como a versão 0.2 gravava.
const LEGACY: &str = r#"{
 "registration_settings":{"inset":[12.0,12.0,12.0,12.0],"length":15.0,"width":0.6,"four":true},
 "guides":{"lines":[[50.0],[70.5]],"hidden":false,"locked":true,"ignore":false},
 "layer_names":{"2":"Vinil"},
 "size":[210.0,297.0],
 "shapes":[
  {"appearance":{"gradient_angle":0.0,"dash":[3.0,2.0],"opacity":100,"fill_opacity":100,
    "stroke_opacity":100,"edge":null,"width":0.2,"gradient":null,"dashed":false},
   "text":{"style":{},"content":"Olá","font":"Arial","height":20.0,"size":72.0},
   "no_print":false,"name":"Texto","paths":[[[20.0,20.0],[60.0,20.0],[60.0,40.0],[20.0,20.0]]],
   "color":[0,147,139],"fill":true,"action":"Cut","send_outline":false,"send_holder":0,
   "layer":1,"group":3,"hidden":false,"locked":false},
  {"appearance":{"gradient_angle":45.0,"dash":[3.0,2.0],"opacity":100,"fill_opacity":80,
    "stroke_opacity":100,"edge":[26,64,74],"width":0.5,"gradient":[251,188,73],
    "gradient_stops":[[0.0,[192,54,82]],[1.0,[251,188,73]]],"dashed":true},
   "no_print":false,"name":"Quadro","paths":[[[80.0,80.0],[120.0,80.0],[120.0,110.0],[80.0,110.0],[80.0,80.0]]],
   "angle":30.0,"color":[192,54,82],"fill":true,"action":"Draw","send_outline":true,"send_holder":2,
   "layer":2,"group":3,"subgroups":[1],"hidden":false,"locked":true}],
 "marks":true,"bleed":1.27,"material":"Vinil","pressure":12,"speed":4,"passes":2,"blade":3}"#;
#[test]
fn legacy_project_opens() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("antigo.srust");
    fs::write(&path, LEGACY)?;
    let mut app = App::default();
    app.open(path.clone())?;
    assert_eq!(app.file, Some(path));
    let doc = &app.doc;
    assert_eq!(*doc, app.saved);
    assert_eq!(
        (doc.size, doc.marks, doc.bleed),
        ([210., 297.], true, Some(1.27))
    );
    assert_eq!(
        doc.registration_settings,
        Registration {
            inset: [12.; 4],
            length: 15.,
            width: 0.6,
            four: true
        }
    );
    assert_eq!(doc.guides.lines, [vec![50.], vec![70.5]]);
    assert!(doc.guides.locked && !doc.guides.hidden);
    assert_eq!(doc.layer_names[&2], "Vinil");
    assert_eq!(
        (doc.pressure, doc.speed, doc.passes, doc.blade),
        (12, 4, 2, 3)
    );
    let [text, quad] = &doc.shapes[..] else {
        panic!("{} peças", doc.shapes.len())
    };
    let lettering = text.text.as_ref().unwrap();
    assert_eq!(
        (lettering.content.as_str(), lettering.size),
        ("Olá", Some(72.))
    );
    assert_eq!(
        (text.group, quad.group, &quad.subgroups[..]),
        (3, 3, &[1][..])
    );
    let look = &quad.appearance;
    assert_eq!(look.gradient, Some([251, 188, 73]));
    assert_eq!(
        look.gradient_stops,
        [(0., [192, 54, 82]), (1., [251, 188, 73])]
    );
    assert_eq!(
        (look.gradient_angle, look.fill_opacity, look.dashed),
        (45., 80, true)
    );
    assert_eq!((quad.angle, quad.send_holder, quad.locked), (30., 2, true));
    assert_eq!(quad.action, Action::Draw);
    // Gravar e reler não perde nada.
    let back: Doc = serde_json::from_slice(&output::encode(doc, output::PROJECT_EXT, 300)?)?;
    assert_eq!(back, *doc);
    Ok(())
}
#[test]
fn old_project_saves_in_place() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("antigo.SRUST");
    fs::write(&path, LEGACY)?;
    let mut app = App::default();
    app.open(path.clone())?;
    app.doc.material = "Papel".into();
    // Sem perguntar: o arquivo aberto já tem lugar.
    app.save(output::PROJECT_EXT, false)?;
    assert_eq!(app.file.as_ref(), Some(&path));
    assert_eq!(app.doc, app.saved);
    let saved: Doc = serde_json::from_slice(&fs::read(&path)?)?;
    assert_eq!(saved, app.doc);
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    Ok(())
}
#[test]
fn save_as_uses_the_new_extension() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App {
        doc: sample(),
        ..Default::default()
    };
    app.export_to(dir.path().join("Flor"), output::PROJECT_EXT, false)?;
    let new = dir.path().join("Flor.cisnel");
    assert_eq!(app.file.as_ref(), Some(&new));
    let old = dir.path().join("Flor.srust");
    app.export_to(old.clone(), output::PROJECT_EXT, false)?;
    assert_eq!(app.file.as_ref(), Some(&old));
    assert_eq!(fs::read(&new)?, fs::read(&old)?);
    let wrong = dir.path().join("Flor.svg");
    assert!(
        app.export_to(wrong.clone(), output::PROJECT_EXT, false)
            .is_err()
    );
    assert!(!wrong.exists());
    let mut other = App::default();
    other.open(new)?;
    assert_eq!(other.doc, sample());
    Ok(())
}

/// Tempos com um projeto grande. Só roda com o arquivo em CISNEL_MEDIR.
#[test]
fn time_a_large_project() -> Result<()> {
    let Some(file) = std::env::var_os("CISNEL_MEDIR") else {
        return Ok(());
    };
    let time = |name: &str, times: u32, work: &mut dyn FnMut()| {
        let start = std::time::Instant::now();
        (0..times).for_each(|_| work());
        let each = start.elapsed().as_secs_f64() * 1000. / f64::from(times);
        println!("{name}: {each:.1} ms");
    };
    let mut app = App::default();
    app.desktop.home = false;
    time("abrir", 1, &mut || app.open(PathBuf::from(&file)).unwrap());
    println!("{} peças", app.doc.shapes.len());
    let ctx = egui::Context::default();
    ui::style(&ctx);
    let mut clock = 0.;
    let spent = std::cell::Cell::default();
    let mut frame = |app: &mut App, events: Vec<egui::Event>| {
        clock += 0.02;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1920., 1080.),
            )),
            time: Some(clock),
            events,
            ..Default::default()
        };
        let began = std::time::Instant::now();
        let out = ctx.run(input, |ctx| app.render(ctx));
        let drawn = began.elapsed();
        std::hint::black_box(ctx.tessellate(out.shapes, 1.));
        spent.set((drawn, began.elapsed() - drawn));
    };
    time("primeiro quadro", 1, &mut || frame(&mut app, vec![]));
    time("quadro parado", 10, &mut || frame(&mut app, vec![]));
    println!("desenho e malha: {:?}", spent.get());
    app.all();
    time("quadro com tudo selecionado", 10, &mut || {
        frame(&mut app, vec![])
    });
    app.zoom = 6.;
    time("quadro de perto", 10, &mut || frame(&mut app, vec![]));
    app.zoom = 1.;
    time("mover tudo", 5, &mut || {
        app.change(|s| s.translate([1., 0.]))
    });
    time("desfazer", 5, &mut || app.history(true));
    time("salvar", 1, &mut || {
        output::encode(&app.doc, output::PROJECT_EXT, 300).unwrap();
    });
    time("SVG", 1, &mut || {
        output::svg(&app.doc);
    });
    time("STUDIO3", 1, &mut || {
        output::encode(&app.doc, "studio3", 300).unwrap();
    });
    Ok(())
}
