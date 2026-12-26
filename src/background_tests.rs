// SPDX-License-Identifier: GPL-3.0-or-later
use super::mask::{Hints, automatic};
use super::*;
use std::time::Instant;

/// Ruído repetível de -1 a 1.
fn noise(x: u32, y: u32, k: u32) -> f32 {
    let mut v = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ k.wrapping_mul(2147483647);
    v = (v ^ (v >> 13)).wrapping_mul(1274126177);
    ((v ^ (v >> 16)) & 0xffff) as f32 / 32767.5 - 1.
}
/// Monta a foto e a opacidade verdadeira a partir da cobertura da figura.
fn scene(
    [w, h]: [u32; 2],
    grain: f32,
    back: impl Fn(f32, f32) -> [f32; 3],
    front: impl Fn(f32, f32) -> [f32; 3],
    cover: impl Fn(f32, f32) -> f32,
) -> (RgbaImage, Vec<u8>) {
    let mut truth = Vec::new();
    let photo = RgbaImage::from_fn(w, h, |x, y| {
        let (u, v) = (x as f32 + 0.5, y as f32 + 0.5);
        let a = cover(u, v).clamp(0., 1.);
        let (b, f) = (
            back(u / w as f32, v / h as f32),
            front(u / w as f32, v / h as f32),
        );
        let c: [u8; 3] = std::array::from_fn(|i| {
            (b[i] * (1. - a) + f[i] * a + noise(x, y, i as u32) * grain).clamp(0., 255.) as u8
        });
        image::Rgba([c[0], c[1], c[2], 255])
    });
    for y in 0..h {
        for x in 0..w {
            truth.push((cover(x as f32 + 0.5, y as f32 + 0.5).clamp(0., 1.) * 255.) as u8);
        }
    }
    (photo, truth)
}
fn iou(a: &[u8], b: &[u8]) -> f32 {
    let both = a
        .iter()
        .zip(b)
        .filter(|(a, b)| **a > 127 && **b > 127)
        .count();
    let any = a
        .iter()
        .zip(b)
        .filter(|(a, b)| **a > 127 || **b > 127)
        .count();
    both as f32 / any.max(1) as f32
}
fn gap(a: &[u8], b: &[u8]) -> f32 {
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    sum as f32 / a.len() as f32 / 255.
}
fn disc(cx: f32, cy: f32, r: f32, soft: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| (r - (x - cx).hypot(y - cy)) / soft + 0.5
}
fn cut_of(photo: &RgbaImage) -> Vec<u8> {
    automatic(photo, None, &Hints::default(), &Watch::default()).unwrap()
}
fn sky(u: f32, v: f32) -> [f32; 3] {
    [90. + 90. * u, 140. + 60. * v, 220. - 50. * u]
}

#[test]
fn automatic_cut_matches_known_masks() {
    let coat = |u: f32, v: f32| {
        let stripe = if ((u * 40.) as i32 + (v * 22.) as i32) % 2 == 0 {
            40.
        } else {
            0.
        };
        [190. + stripe, 70. + stripe, 50.]
    };
    let ellipse = |x: f32, y: f32| (1. - ((x - 260.) / 120.).hypot((y - 200.) / 140.)) * 125. + 0.5;
    let person = |x: f32, y: f32| {
        let head = disc(300., 130., 62., 1.)(x, y);
        let body = (1. - ((x - 300.) / 150.).hypot((y - 400.) / 210.)) * 170.;
        head.max(body)
    };
    let ring = |x: f32, y: f32| {
        let d = (x - 250.).hypot(y - 190.);
        (130. - d).min(d - 60.) + 0.5
    };
    // Fundo de folhas borradas, com manchas em toda parte.
    let leaves = |u: f32, v: f32| {
        let k = ((u * 23.).sin() * (v * 17.).cos() + (u * 9. + v * 13.).sin()) * 0.25 + 0.5;
        [40. + 70. * k, 80. + 90. * k, 30. + 50. * k]
    };
    let wood = |u: f32, v: f32| {
        let k = (v * 60. + (u * 8.).sin() * 2.).sin() * 9.;
        [150. + 20. * u + k, 112. + 14. * u + k, 78. + k]
    };
    type Case<'a> = (&'a str, f32, (RgbaImage, Vec<u8>));
    let cases: Vec<Case> = vec![
        ("degradê", 0.985, scene([520, 400], 0., sky, coat, ellipse)),
        ("ruído", 0.97, scene([520, 400], 22., sky, coat, ellipse)),
        (
            "retrato",
            0.97,
            scene(
                [600, 480],
                8.,
                sky,
                |_, v| [215. - 60. * v, 165. - 70. * v, 130.],
                person,
            ),
        ),
        (
            "fundo manchado",
            0.96,
            scene([520, 400], 10., leaves, coat, ellipse),
        ),
        (
            "mesma cor",
            0.93,
            scene(
                [520, 400],
                6.,
                wood,
                |_, v| [196. - 20. * v, 138., 84.],
                ellipse,
            ),
        ),
        ("com furo", 0.95, scene([500, 380], 8., sky, coat, ring)),
    ];
    for (name, least, (photo, truth)) in cases {
        let score = iou(&cut_of(&photo), &truth);
        println!("{name}: IoU {score:.4}");
        assert!(score >= least, "{name}: {score}");
    }
}

#[test]
fn light_details_inside_the_subject_stay() {
    // Desenho de rosto em fundo branco: olhos brancos ficam, o vão do braço sai.
    let white = |_: f32, _: f32| [252.; 3];
    let face = |x: f32, y: f32| {
        let eyes = disc(180., 160., 16., 1.)(x, y).max(disc(240., 160., 16., 1.)(x, y));
        let gap = disc(330., 220., 45., 1.)(x, y);
        let body = disc(210., 180., 95., 1.)(x, y).max(disc(320., 220., 70., 1.)(x, y));
        body.min(1. - eyes).min(1. - gap)
    };
    let (photo, _) = scene([460, 360], 2., white, |_, _| [240., 180., 60.], face);
    let mask = cut_of(&photo);
    let at = |x: usize, y: usize| mask[y * 460 + x];
    assert_eq!([at(180, 160), at(240, 160), at(210, 200)], [255; 3]);
    assert_eq!([at(335, 220), at(20, 20)], [0; 2]);
}

#[test]
fn soft_edges_and_existing_alpha() {
    let red = |_: f32, _: f32| [200., 60., 60.];
    let (photo, truth) = scene([420, 360], 3., sky, red, disc(210., 180., 100., 5.));
    let mask = cut_of(&photo);
    let error = gap(&mask, &truth);
    let band: Vec<_> = truth
        .iter()
        .zip(&mask)
        .filter(|(t, _)| (20..235).contains(*t))
        .map(|(t, m)| f32::from(t.abs_diff(*m)) / 255.)
        .collect();
    let edge = band.iter().sum::<f32>() / band.len() as f32;
    let lean = truth
        .iter()
        .zip(&mask)
        .map(|(t, m)| f32::from(*m) - f32::from(*t))
        .sum::<f32>()
        / 255.
        / (std::f32::consts::TAU * 100.);
    println!("borda macia: linha deslocada {lean:.2} px");
    println!("borda macia: erro médio {error:.4}, na faixa {edge:.4}");
    assert!(error < 0.006 && edge < 0.16, "{error} {edge}");

    // Metade da figura já chega meio transparente, e um canto do fundo já saiu.
    let mut photo = photo;
    for (x, y, p) in photo.enumerate_pixels_mut() {
        p[3] = if x < 60 && y < 60 {
            0
        } else if x > 210 {
            140
        } else {
            255
        };
    }
    let photo = Arc::new(photo);
    let mut engine = Engine::new(photo.clone());
    let out = engine
        .render(&Recipe::default(), &Watch::default())
        .unwrap();
    for (m, p) in out.mask.iter().zip(photo.pixels()) {
        assert!(*m <= p[3]);
    }
    assert_eq!(out.mask[180 * 420 + 180], 255);
    assert_eq!(out.mask[180 * 420 + 240], 140);
    assert_eq!(out.mask[10], 0);
    let mut filled = out.cut[0].clone();
    recipe::fill_removed(&photo, &mut filled, [1, 2, 3]);
    assert_eq!(filled[(10, 10)][3], 0);
    assert_eq!(filled[(100, 10)].0, [1, 2, 3, 255]);

    // Recorte pronto: o automático não come a figura.
    let ready = RgbaImage::from_fn(200, 200, |x, y| {
        let a = disc(100., 100., 70., 1.)(x as f32, y as f32).clamp(0., 1.);
        image::Rgba([20, 90, 200, (a * 255.) as u8])
    });
    assert!(mask::already_clear(&ready));
    assert!(cut_of(&ready).iter().all(|v| *v == 255));
}

fn picked(color: Color, at: Option<[u32; 2]>) -> Picked {
    Picked {
        color,
        at,
        flip: false,
    }
}
fn manual() -> Recipe {
    Recipe {
        automatic: false,
        islands: 0.,
        ..Default::default()
    }
}

#[test]
fn colors_wand_brush_and_finish_combine() {
    // Fundo branco, anel azul e branco também dentro do anel.
    let (photo, _) = scene(
        [300, 200],
        0.,
        |_, _| [250.; 3],
        |_, _| [30., 60., 190.],
        |x, y| {
            let d = (x - 150.).hypot(y - 100.);
            (80. - d).min(d - 40.) + 0.5
        },
    );
    let photo = Arc::new(photo);
    let mut engine = Engine::new(photo.clone());
    let at = |x: usize, y: usize| y * 300 + x;
    let (outside, ring, inside) = (at(5, 5), at(150, 40), at(150, 100));
    let mut run = |r: &Recipe| engine.mask(r, &Watch::default()).unwrap();

    let mut r = manual();
    assert!(run(&r).iter().all(|v| *v == 255));
    r.colors.push(picked([250; 3], Some([5, 5])));
    let m = run(&r);
    assert_eq!([m[outside], m[ring], m[inside]], [0, 255, 255]);
    r.linked = false;
    let m = run(&r);
    assert_eq!([m[outside], m[ring], m[inside]], [0, 255, 0]);
    // Cor da paleta começa pelas bordas.
    r.linked = true;
    r.colors = vec![picked([250; 3], None)];
    let m = run(&r);
    assert_eq!([m[outside], m[ring], m[inside]], [0, 255, 255]);
    // Duas cores tiram tudo.
    r.linked = false;
    r.colors.push(picked([30, 60, 190], None));
    // Sobra no máximo a linha de pixels que mistura as duas.
    assert!(run(&r).iter().filter(|v| **v > 40).count() < 1200);

    // Varinha tira o miolo, o pincel devolve um pedaço e apaga outro.
    let mut r = manual();
    let wand = |x, y, keep| {
        Edit::Wand(Wand {
            at: [x, y],
            tolerance: 10.,
            linked: true,
            keep,
        })
    };
    let stroke = |x: f32, y: f32, radius: f32, keep| {
        Edit::Stroke(Stroke {
            points: vec![[x, y]],
            radius,
            hardness: 1.,
            keep,
        })
    };
    r.edits = vec![wand(150, 100, false)];
    let m = run(&r);
    assert_eq!([m[outside], m[ring], m[inside]], [255, 255, 0]);
    r.edits.push(stroke(150., 100., 6., true));
    r.edits.push(stroke(150., 40., 6., false));
    let m = run(&r);
    assert_eq!([m[outside], m[ring], m[inside]], [255, 0, 255]);
    // Manchas somem, mas o que foi pintado fica.
    r.edits.push(wand(5, 5, false));
    r.islands = 1.;
    let m = run(&r);
    assert_eq!([m[outside], m[inside]], [0, 255]);
    r.holes = 1.;
    assert_eq!(run(&r)[ring], 0);
    let mut plain = manual();
    plain.edits = vec![wand(150, 100, false)];
    plain.holes = 20.;
    assert_eq!(run(&plain)[inside], 255);

    // Inverter duas vezes não muda nada. Invertido, o pincel vale pelo que se vê.
    r.holes = 0.;
    r.islands = 0.;
    let straight = run(&r);
    r.edits.push(Edit::Invert);
    let m = run(&r);
    assert!(m.iter().zip(&straight).all(|(a, b)| *a == 255 - b));
    r.edits.push(stroke(5., 5., 4., false));
    assert_eq!(run(&r)[outside], 0);
    r.edits.pop();
    r.edits.push(Edit::Invert);
    assert_eq!(run(&r), straight);

    // Acabamento: área cresce e encolhe na medida pedida.
    let mut r = manual();
    r.colors = vec![picked([250; 3], Some([5, 5]))];
    let area = |m: &[u8]| m.iter().map(|v| f64::from(*v) / 255.).sum::<f64>();
    let radius = |m: &[u8]| (area(m) / std::f64::consts::PI).sqrt();
    let start = radius(&run(&r));
    assert!((start - 80.).abs() < 0.5, "{start}");
    for amount in [-7.5f32, -2., 0.5, 3., 9.] {
        r.grow = amount;
        let now = radius(&run(&r)) - start;
        assert!(
            (now - f64::from(amount)).abs() < 0.35 + 0.06 * f64::from(amount.abs()),
            "{amount}: {now}"
        );
    }
    r.grow = 0.;
    for (smooth, feather) in [(4., 0.), (0., 6.)] {
        r.smooth = smooth;
        r.feather = feather;
        let m = run(&r);
        assert!((radius(&m) - start).abs() < 0.6);
        let partial = m.iter().filter(|v| (10..245).contains(*v)).count();
        assert!(
            if feather > 0. {
                partial > 4000
            } else {
                partial < 2200
            },
            "{partial}"
        );
    }
}

#[test]
fn halo_color_is_removed_from_edges() {
    // Figura escura e lisa sobre fundo claro: na beirada só pode sobrar a cor da figura.
    let (photo, truth) = scene(
        [360, 300],
        0.,
        |_, _| [240., 245., 90.],
        |_, _| [40., 30., 120.],
        disc(180., 150., 90., 3.),
    );
    let photo = Arc::new(photo);
    let mut engine = Engine::new(photo);
    let mut error = |clean: f32| {
        let recipe = Recipe {
            clean,
            ..Default::default()
        };
        let out = engine.render(&recipe, &Watch::default()).unwrap();
        assert!(iou(&out.mask, &truth) > 0.98);
        // Peso pela opacidade: é o que aparece sobre um fundo novo.
        let (mut sum, mut total) = (0., 0.);
        for p in out.cut[0].pixels().filter(|p| p[3] > 0 && p[3] < 255) {
            let far = f32::from(p[0].abs_diff(40))
                + f32::from(p[1].abs_diff(30))
                + f32::from(p[2].abs_diff(120));
            sum += far * f32::from(p[3]);
            total += f32::from(p[3]);
        }
        sum / total
    };
    let (dirty, clean) = (error(0.), error(100.));
    println!("halo: {dirty:.1} antes, {clean:.1} depois");
    assert!(clean < dirty * 0.35 && clean < 45., "{dirty} {clean}");
}

fn photo_on_page(turn: f64) -> Result<(App, RgbaImage)> {
    let (photo, _) = scene(
        [400, 300],
        4.,
        sky,
        |_, _| [205., 60., 50.],
        disc(160., 120., 80., 1.),
    );
    let base = Shape::new("Foto", vec![Bounds::between([0.; 2], [1.; 2]).rect()], INK);
    // 200 x 150 mm: cada pixel vale meio milímetro.
    let mut shape = images::raster_shape(&base, &photo, Bounds::between([40., 30.], [240., 180.]))?;
    shape.layer = 3;
    shape.group = 7;
    shape.rotate([100., 90.], turn);
    let mut app = App::default();
    app.new_design();
    app.doc.shapes = vec![
        shape,
        Shape::new("Outra", vec![Bounds::between([1.; 2], [9.; 2]).rect()], INK),
    ];
    app.sel = vec![0];
    Ok((app, photo))
}
fn wait(app: &mut App, ctx: &egui::Context) {
    let start = Instant::now();
    loop {
        frame(app, ctx, vec2(1366., 768.), vec![]);
        let Some(s) = &app.background.session else {
            return;
        };
        if !s.busy() && s.current() {
            return;
        }
        assert!(start.elapsed().as_secs() < 120, "cálculo não terminou");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
fn frame(
    app: &mut App,
    ctx: &egui::Context,
    size: Vec2,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ctx| app.render(ctx),
    )
}
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    crate::ui::style(&ctx);
    ctx
}

#[test]
fn apply_keeps_geometry_and_one_undo_restores() -> Result<()> {
    for what in [Finish::Replace, Finish::Copy, Finish::Outline] {
        let ctx = context();
        let (mut app, _) = photo_on_page(33.)?;
        let before = app.doc.clone();
        app.open_background_remover();
        wait(&mut app, &ctx);
        assert!(app.doc == before && app.undo.is_empty());
        let page = app.doc.size;
        let session = app.background.session.as_mut().unwrap();
        assert!(session.error.is_none(), "{:?}", session.error);
        session.finish(None, what.clone(), page, TEAL);
        wait(&mut app, &ctx);
        assert!(!app.background_open());
        let art = &before.shapes[0];
        app.doc.validate()?;
        assert_eq!(app.undo.len(), 1);
        let same = |s: &Shape| s.paths == art.paths && s.angle == art.angle && s.layer == art.layer;
        match what {
            Finish::Copy => {
                assert_eq!(app.doc.shapes.len(), 3);
                assert_eq!(app.doc.shapes[0], *art);
                assert_eq!(app.doc.shapes[1].angle, art.angle);
            }
            _ => {
                assert!(same(&app.doc.shapes[0]));
                assert_eq!(app.doc.shapes[0].group, 7);
                let mut old = app.doc.shapes[0].clone();
                old.raster = art.raster.clone();
                assert_eq!(old, *art);
                let img = images::decode(app.doc.shapes[0].raster.as_ref().unwrap())?;
                assert_eq!(img.dimensions(), (400, 300));
                assert_eq!([img[(5, 5)][3], img[(160, 120)][3]], [0, 255]);
            }
        }
        app.history(true);
        assert!(app.doc == before);
        app.history(false);
        assert!(app.doc != before);
    }
    Ok(())
}

#[test]
fn outline_follows_the_image_even_when_turned() -> Result<()> {
    for turn in [0., 33., 180.] {
        for offset in [0., 2., -3.] {
            let ctx = context();
            let (mut app, _) = photo_on_page(turn)?;
            let q = app.doc.shapes[0].paths[0].clone();
            // Centro da figura na foto: 160/400 e 120/300.
            let center: Pt = std::array::from_fn(|i| {
                q[0][i] + (q[1][i] - q[0][i]) * 0.4 + (q[3][i] - q[0][i]) * 0.4
            });
            app.open_background_remover();
            wait(&mut app, &ctx);
            let page = app.doc.size;
            let session = app.background.session.as_mut().unwrap();
            session.offset = offset;
            session.with_cut = false;
            session.finish(None, Finish::Outline, page, TEAL);
            wait(&mut app, &ctx);
            let line = &app.doc.shapes[1];
            assert!(line.raster.is_none() && line.no_print && !line.fill);
            assert_eq!((line.action, line.color), (Action::Cut, TEAL));
            assert_eq!(line.paths.len(), 1);
            let worst = line.paths[0]
                .iter()
                .map(|p| (distance(*p, center) - 40. - offset).abs())
                .fold(0., f64::max);
            println!("giro {turn}, distância {offset}: desvio máximo {worst:.3} mm");
            assert!(worst < 0.5, "{turn} {offset}: {worst}");
        }
    }
    // Figura encostada na borda fecha no limite da imagem.
    let mask: Vec<u8> = (0..100 * 80)
        .map(|i| if i % 100 < 50 { 255 } else { 0 })
        .collect();
    let frame = Bounds::between([10., 10.], [110., 90.]).rect();
    let line = recipe::outline(&mask, [100, 80], &frame, 0., true, INK)?;
    let b = line.bbox();
    assert!(
        (b.min[0] - 10.).abs() < 0.01
            && (b.max[0] - 60.).abs() < 0.1
            && (b.max[1] - 90.).abs() < 0.01
    );
    assert!(recipe::outline(&[0; 8000], [100, 80], &frame, 0., true, INK).is_err());
    Ok(())
}

#[test]
fn every_control_fits_in_small_windows() -> Result<()> {
    let ctx = context();
    let (mut app, _) = photo_on_page(0.)?;
    app.open_background_remover();
    wait(&mut app, &ctx);
    let foot = ["Inserir como cópia", "Salvar PNG…", "Cancelar"];
    let tabs: [(Tab, &[&str]); 6] = [
        (
            Tab::Automatic,
            &[
                "Desfazer o automático",
                "Manter",
                "Apagar",
                "Área",
                "Tamanho",
                "Força",
                "Cabelo e pelo",
                "Limpar marcas",
            ],
        ),
        (
            Tab::Color,
            &["Tolerância", "Suavidade", "Só áreas ligadas", "Adicionar"],
        ),
        (
            Tab::Wand,
            &["Tolerância", "Só áreas ligadas", "Manter", "Apagar"],
        ),
        (Tab::Brush, &["Tamanho", "Dureza", "Manter", "Apagar"]),
        (
            Tab::Finish,
            &[
                "Alisar borda",
                "Folga da borda",
                "Desfocar borda",
                "Tirar sobras",
                "Fechar furos",
                "Limpar halo",
                "Pôr uma cor no fundo",
            ],
        ),
        (
            Tab::Outline,
            &[
                "Distância",
                "Sem furos",
                "Tirar o fundo junto",
                "Criar contorno de corte",
            ],
        ),
    ];
    for size in [
        vec2(780., 480.),
        vec2(1024., 640.),
        vec2(1366., 768.),
        vec2(1920., 1080.),
    ] {
        for (tema, _) in theme::TEMAS {
            app.desktop.tema = tema;
            for (tab, own) in tabs {
                app.background.session.as_mut().unwrap().tab = tab;
                // Rola o painel até o fim: em janela baixa, parte dos controles fica abaixo.
                let mut seen = std::collections::BTreeSet::new();
                for step in 0..40 {
                    let at = egui::pos2(size.x - 160., size.y * 0.4);
                    // Sobe tudo primeiro: a rolagem do tema anterior continua valendo.
                    let wheel = egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0., if step < 6 { 400. } else { -30. }),
                        modifiers: Default::default(),
                    };
                    let events = vec![egui::Event::PointerMoved(at), wheel];
                    let out = frame(&mut app, &ctx, size, events);
                    let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
                    for s in &out.shapes {
                        if let egui::Shape::Text(t) = &s.shape {
                            let r = t.galley.rect.translate(t.pos.to_vec2());
                            if s.clip_rect.contains_rect(r.shrink(1.)) && screen.contains_rect(r) {
                                seen.insert(t.galley.text().to_owned());
                            }
                        }
                    }
                }
                for want in ["Remover fundo", tab.name()].iter().chain(&foot).chain(own) {
                    assert!(
                        seen.contains(*want),
                        "{want} não cabe em {size:?} na aba {tab:?}"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn drag_counts_as_one_undo_step() {
    let mut s = Session::new("Teste".into());
    let set = |s: &mut Session, v: f32, held: bool| {
        let old = s.recipe.clone();
        s.recipe.feather = v;
        s.record(old, held);
    };
    for v in [1., 2., 3.] {
        set(&mut s, v, true);
    }
    set(&mut s, 3., false);
    set(&mut s, 5., false);
    assert_eq!(s.undo.len(), 2);
    s.history(true);
    assert_eq!(s.recipe.feather, 3.);
    s.history(true);
    assert_eq!(s.recipe.feather, 0.);
    s.history(false);
    s.history(false);
    assert_eq!(s.recipe.feather, 5.);
    assert!(s.redo.is_empty());
}

#[test]
fn large_photo_is_quick_to_adjust_and_cancel() {
    let (photo, truth) = scene(
        [4000, 3000],
        10.,
        sky,
        |u, v| {
            [
                200. + 30. * (u * 90.).sin(),
                80. + 20. * (v * 70.).sin(),
                60.,
            ]
        },
        disc(1900., 1500., 1000., 2.),
    );
    let photo = Arc::new(photo);
    let mut engine = Engine::new(photo.clone());
    let mut recipe = Recipe::default();
    let watch = Watch::default();
    let start = Instant::now();
    let out = engine.render(&recipe, &watch).unwrap();
    println!("12 MP automático: {:?}", start.elapsed());
    assert!(iou(&out.mask, &truth) > 0.99);
    drop(out);
    for (name, change) in [
        (
            "desfocar",
            Box::new(|r: &mut Recipe| r.feather = 8.) as Box<dyn Fn(&mut Recipe)>,
        ),
        ("expandir 15", Box::new(|r| r.grow = 15.)),
        (
            "pincel",
            Box::new(|r| {
                r.edits.push(Edit::Stroke(Stroke {
                    points: vec![[300., 300.], [900., 700.]],
                    radius: 80.,
                    hardness: 0.8,
                    keep: true,
                }))
            }),
        ),
        (
            "varinha",
            Box::new(|r| {
                r.edits.push(Edit::Wand(Wand {
                    at: [100, 100],
                    tolerance: 12.,
                    linked: true,
                    keep: false,
                }))
            }),
        ),
        (
            "cor",
            Box::new(|r| r.colors.push(picked([170, 190, 180], None))),
        ),
    ] {
        change(&mut recipe);
        let start = Instant::now();
        engine.render(&recipe, &watch).unwrap();
        println!("12 MP {name}: {:?}", start.elapsed());
    }
    let start = Instant::now();
    let watch = Arc::new(Watch::default());
    let flag = watch.clone();
    let (sender, stopped) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let hints = Hints {
            strength: 0.3,
            ..Default::default()
        };
        let out = automatic(&photo, None, &hints, &flag);
        sender.send(()).unwrap();
        out
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    let asked = Instant::now();
    watch
        .cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    stopped.recv().unwrap();
    println!("12 MP cancelar: {:?} depois do pedido", asked.elapsed());
    assert!(
        worker.join().unwrap().is_none(),
        "terminou antes: {:?}",
        start.elapsed()
    );
}

/// Retrato da NASA em tamanho pequeno: bandeira à esquerda, nave à direita e capacete
/// escuro sobre fundo escuro, encostado na borda da foto.
#[cfg(feature = "rede-neural")]
fn astronaut() -> RgbaImage {
    let bytes = include_bytes!("../modelos/teste-astronauta.jpg");
    image::load_from_memory(bytes).unwrap().into_rgba8()
}
#[cfg(feature = "rede-neural")]
fn opacity(mask: &[u8], [x, y]: [usize; 2]) -> u8 {
    mask[y * 224 + x]
}

#[cfg(feature = "rede-neural")]
#[test]
fn network_finds_the_person_and_strokes_win() {
    let photo = Arc::new(astronaut());
    let watch = Watch::default();
    let mut engine = Engine::new(photo.clone());
    let mut recipe = Recipe::default();
    let mask = engine.mask(&recipe, &watch).unwrap();
    // Rosto, traje e capacete ficam.
    for p in [[98, 45], [60, 160], [170, 180], [150, 200]] {
        assert_eq!(opacity(&mask, p), 255, "{p:?}");
    }
    // Parede, nave, bandeira e móvel escuro saem.
    for p in [[140, 15], [185, 70], [12, 20], [205, 140]] {
        assert_eq!(opacity(&mask, p), 0, "{p:?}");
    }
    // A mesma foto dá sempre o mesmo resultado.
    let again = Engine::new(photo).mask(&recipe, &watch).unwrap();
    assert_eq!(mask, again);
    // A marca da pessoa vale mais que a rede, para tirar e para devolver.
    let line = |points: Vec<[f32; 2]>, keep| Stroke {
        points,
        radius: 5.,
        hardness: 1.,
        keep,
    };
    recipe.hints.strokes = vec![
        line(vec![[150., 185.], [200., 190.]], false),
        line(vec![[185., 20.], [185., 90.]], true),
    ];
    let mask = engine.mask(&recipe, &watch).unwrap();
    assert_eq!(opacity(&mask, [170, 187]), 0);
    assert_eq!(opacity(&mask, [185, 60]), 255);
    assert_eq!(opacity(&mask, [98, 45]), 255);
    // Só a área marcada interessa.
    recipe.hints.strokes.clear();
    recipe.hints.area = Some([60., 0., 140., 75.]);
    let mask = engine.mask(&recipe, &watch).unwrap();
    assert_eq!(opacity(&mask, [98, 45]), 255);
    assert_eq!(opacity(&mask, [60, 160]), 0);
}

#[cfg(feature = "rede-neural")]
#[test]
fn network_gives_way_to_colors_and_stops_when_asked() {
    // Cinza liso: a rede não acha figura, e o caminho das cores assume.
    let blank = RgbaImage::from_pixel(120, 90, image::Rgba([128, 128, 128, 255]));
    assert_eq!(net::find(&blank, None, &Watch::default()), Some(None));
    let mask = Engine::new(Arc::new(blank)).mask(&Recipe::default(), &Watch::default());
    assert!(mask.is_some());
    // Cancelamento no meio da rede, sem guardar resultado pela metade.
    let photo = Arc::new(astronaut());
    let (flag, picture) = (Arc::new(Watch::default()), photo.clone());
    let watch = flag.clone();
    let worker = std::thread::spawn(move || {
        let mut engine = Engine::new(picture);
        let out = engine.mask(&Recipe::default(), &watch);
        (engine, out.is_none())
    });
    let start = Instant::now();
    while flag.progress() < 0.05 {
        assert!(start.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let asked = Instant::now();
    flag.cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let (mut engine, stopped) = worker.join().unwrap();
    println!("rede: parou {:?} depois do pedido", asked.elapsed());
    assert!(stopped);
    let mask = engine.mask(&Recipe::default(), &Watch::default()).unwrap();
    assert_eq!(opacity(&mask, [98, 45]), 255);
}

#[test]
fn drawings_are_told_from_photos() {
    // Logotipo chapado em fundo branco.
    let (logo, _) = scene(
        [400, 300],
        0.,
        |_, _| [255.; 3],
        |u, _| {
            if u < 0.5 {
                [220., 40., 60.]
            } else {
                [30., 60., 160.]
            }
        },
        disc(200., 150., 100., 1.),
    );
    assert!(mask::flat_art(&logo));
    // Foto de produto: fundo liso, mas a peça tem textura.
    let (product, _) = scene(
        [400, 300],
        0.,
        |_, _| [255.; 3],
        |u, v| {
            let k = (u * 160.).sin() * (v * 130.).cos() * 40.;
            [150. + k, 110. + k, 80. + k]
        },
        disc(200., 150., 100., 1.),
    );
    assert!(!mask::flat_art(&product));
    let (outdoors, _) = scene(
        [400, 300],
        4.,
        sky,
        |_, _| [205., 60., 50.],
        disc(160., 120., 80., 1.),
    );
    assert!(!mask::flat_art(&outdoors));
}

/// Letras vazadas e um selo com detalhe claro, em fundo branco.
fn logo() -> RgbaImage {
    RgbaImage::from_fn(400, 200, |x, y| {
        let (u, v) = (x as f32 + 0.5, y as f32 + 0.5);
        let edge = |r: f32, d: f32| (r + 0.5 - d).clamp(0., 1.);
        let mut c = [255f32; 3];
        let mut put = |ink: [f32; 3], a: f32| {
            for k in 0..3 {
                c[k] += (ink[k] - c[k]) * a;
            }
        };
        // Uma letra O e um selo com um traço branco no meio.
        let d = (u - 100.).hypot(v - 100.);
        put([20., 60., 120.], edge(70., d) * (1. - edge(38., d)));
        let e = (u - 290.).hypot(v - 100.);
        put([180., 20., 40.], edge(80., e));
        if (v - 100.).abs() < 7. {
            put([255.; 3], edge(40., (u - 290.).abs()));
        }
        image::Rgba([c[0] as u8, c[1] as u8, c[2] as u8, 255])
    })
}
fn shown(mask: &[u8], [x, y]: [usize; 2]) -> u8 {
    mask[y * 400 + x]
}
#[test]
fn logos_lose_the_inside_of_letters_and_keep_drawn_details() {
    use super::flat::{Gaps, separate};
    let photo = logo();
    assert!(super::mask::flat_art(&photo));
    let cut = |gaps, strokes| {
        let hints = Hints {
            art: true,
            gaps,
            strokes,
            ..Default::default()
        };
        separate(&photo, &hints, &Watch::default())
            .expect("não foi cancelado")
            .expect("a moldura é lisa")
    };
    let mask = cut(Gaps::Auto, vec![]);
    assert_eq!(shown(&mask, [5, 5]), 0);
    assert_eq!(shown(&mask, [100, 100]), 0, "miolo do O");
    assert_eq!(shown(&mask, [48, 100]), 255);
    assert_eq!(shown(&mask, [290, 100]), 255, "traço do selo");
    // Na beirada a transparência é a mistura exata.
    let (mut half, mut wrong) = (0, 0);
    for (i, p) in photo.pixels().enumerate().filter(|(i, _)| i % 400 < 200) {
        let want = (255. - f32::from(p[0])) / 235. * 255.;
        if (20.0..235.).contains(&want) {
            half += 1;
            wrong += usize::from((want - f32::from(mask[i])).abs() > 8.);
        }
    }
    assert!(half > 200 && wrong * 20 < half, "{wrong} de {half}");
    assert_eq!(shown(&cut(Gaps::Keep, vec![]), [100, 100]), 255);
    assert_eq!(shown(&cut(Gaps::Remove, vec![]), [290, 100]), 0);
    // Um risco decide o que o automático não acertou.
    let stroke = |keep, at: [f32; 2]| Stroke {
        points: vec![at],
        radius: 4.,
        hardness: 1.,
        keep,
    };
    let hand = cut(
        Gaps::Auto,
        vec![stroke(true, [100., 100.]), stroke(false, [290., 100.])],
    );
    assert_eq!(shown(&hand, [110, 100]), 255);
    assert_eq!(shown(&hand, [270, 100]), 0);
    assert_eq!(shown(&hand, [290, 60]), 255);
}
#[test]
fn opening_cut_can_be_undone() -> Result<()> {
    let ctx = context();
    let mut session = Session::new("Logo".into());
    session.load_pixels(&ctx, &logo())?;
    for _ in 0..600 {
        session.advance(&ctx);
        if session.photo.is_some() && !session.busy() && session.current() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(session.recipe.automatic && session.undo.len() == 1);
    assert_eq!(session.recipe.islands, 0., "pontos e acentos ficam");
    session.history(true);
    assert!(!session.recipe.automatic);
    let mut command = None;
    session.close(&mut command);
    assert!(
        command.is_some(),
        "nada foi feito à mão: fecha sem perguntar"
    );
    session.history(false);
    assert!(session.recipe.automatic);
    Ok(())
}
/// Mede o recorte em logotipos de verdade: `CISNEL_LOGOS` tem PNG com fundo transparente.
#[test]
fn own_logos() -> Result<()> {
    let Some(dir) = std::env::var_os("CISNEL_LOGOS").map(std::path::PathBuf::from) else {
        return Ok(());
    };
    let mut files: Vec<_> = std::fs::read_dir(&dir)?
        .flatten()
        .map(|f| f.path())
        .collect();
    files.sort();
    for file in files {
        if file.extension().is_none_or(|e| e != "png") || file.to_string_lossy().contains("-sai") {
            continue;
        }
        let art = image::open(&file)?.into_rgba8();
        for (name, ground, jpeg) in [
            ("branco", [255u8; 3], false),
            ("azul", [205, 228, 240], false),
            ("jpeg", [255; 3], true),
        ] {
            let mut photo = art.clone();
            for p in photo.pixels_mut() {
                let a = f32::from(p[3]) / 255.;
                for c in 0..3 {
                    p[c] = (f32::from(p[c]) * a + f32::from(ground[c]) * (1. - a)).round() as u8;
                }
                p[3] = 255;
            }
            if jpeg {
                let mut data = std::io::Cursor::new(vec![]);
                let plain = image::DynamicImage::from(photo).into_rgb8();
                let mut to = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 70);
                to.encode_image(&plain)?;
                photo = image::load_from_memory(data.get_ref())?.into_rgba8();
            }
            let hints = Hints {
                art: true,
                ..Default::default()
            };
            let error = |mask: &[u8]| {
                let sum: u64 = (mask.iter().zip(art.pixels()))
                    .map(|(m, p)| u64::from(m.abs_diff(p[3])))
                    .sum();
                sum as f64 / 255. / mask.len() as f64 * 1000.
            };
            let watch = Watch::default();
            let old = automatic(&photo, None, &hints, &watch).unwrap();
            let t = std::time::Instant::now();
            let new = super::flat::separate(&photo, &hints, &watch).unwrap();
            let took = t.elapsed();
            eprintln!(
                "{} {name}: antes {:.2} agora {:.2?} em {took:?} arte {}",
                file.file_name().unwrap().to_string_lossy(),
                error(&old),
                new.as_ref().map(|m| error(m)),
                super::mask::flat_art(&photo)
            );
            let show = |mask: &[u8]| {
                let recipe = Recipe::default();
                let mut out = super::recipe::finish_for_test(&photo, mask, &recipe);
                for p in out.pixels_mut() {
                    let a = f32::from(p[3]) / 255.;
                    for (c, v) in [60., 160., 90.].into_iter().enumerate() {
                        p[c] = (f32::from(p[c]) * a + v * (1. - a)) as u8;
                    }
                    p[3] = 255;
                }
                out
            };
            let (w, h) = photo.dimensions();
            let mut both = RgbaImage::new(w * 2, h);
            image::imageops::replace(&mut both, &show(&old), 0, 0);
            if let Some(new) = &new {
                image::imageops::replace(&mut both, &show(new), i64::from(w), 0);
            }
            both.save(file.with_file_name(format!(
                "{}-sai-{name}.png",
                file.file_stem().unwrap().to_string_lossy()
            )))?;
        }
    }
    Ok(())
}
