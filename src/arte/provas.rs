// SPDX-License-Identifier: GPL-3.0-or-later
//! A aba Avançado usada com o mouse e o teclado, sem janela.
use super::effects::{Effect, Kind};
use super::tests::square;
use super::tools::Tool;
use super::*;
use crate::{App, boards::Sheet};
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};

struct Table {
    ctx: egui::Context,
    app: App,
    time: f64,
}
impl Table {
    /// Folha de 101,6 mm a 100 dpi: 400 pontos de lado.
    fn new() -> Self {
        let mut app = App::default();
        app.doc.size = [101.6; 2];
        app.doc.art = Some(Arc::new(Art::new(100)));
        app.saved = app.doc.clone();
        app.open_studio();
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let mut t = Self { ctx, app, time: 0. };
        for _ in 0..3 {
            t.frame(vec![]);
        }
        t
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.keyed(events, Modifiers::NONE);
    }
    fn keyed(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366., 768.))),
            time: Some(self.time),
            events,
            modifiers,
            ..Default::default()
        };
        let app = &mut self.app;
        app.pressing = self.ctx.input(|i| i.pointer.primary_down());
        app.held &= app.pressing;
        let _ = self.ctx.run(input, |ctx| {
            app.pressing = ctx.input(|i| i.pointer.primary_down());
            app.held &= app.pressing;
            app.render(ctx);
        });
    }
    /// Ponto da imagem na tela.
    fn at(&self, [x, y]: [f32; 2]) -> Pos2 {
        let r = crate::ui::marcado(&self.ctx, "tela do avançado").unwrap();
        let fit = (r.width() - 48.).min(r.height() - 48.) / 400.;
        r.center() + self.app.pan + vec2(x - 200., y - 200.) * fit * self.app.zoom
    }
    fn drag(&mut self, path: &[[f32; 2]], m: Modifiers) {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: m,
        };
        let first = self.at(path[0]);
        self.keyed(vec![Event::PointerMoved(first)], m);
        self.keyed(vec![button(first, true)], m);
        for &p in &path[1..] {
            let p = self.at(p);
            self.keyed(vec![Event::PointerMoved(p)], m);
        }
        let last = self.at(path[path.len() - 1]);
        self.keyed(vec![button(last, false)], m);
        self.frame(vec![]);
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.keyed(vec![event(true)], modifiers);
        self.keyed(vec![event(false)], modifiers);
    }
    fn dot(&self, x: i32, y: i32) -> [u8; 4] {
        let art = self.app.doc.art.as_ref().unwrap();
        compose::part(art, Area::new(x, y, x + 1, y + 1))
            .try_into()
            .unwrap()
    }
}
const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::CTRL;

#[test]
fn painting_is_one_step_and_undo_keeps_the_project_clean() {
    let mut t = Table::new();
    assert!(t.app.arte.open && t.app.doc == t.app.saved);
    t.app.arte.ink = [200, 30, 40, 255];
    t.drag(
        &[[100., 200.], [150., 200.], [200., 200.], [300., 200.]],
        NONE,
    );
    assert_eq!(t.dot(200, 200), [200, 30, 40, 255]);
    assert_eq!(t.dot(200, 240)[3], 0);
    assert_eq!(t.app.undo.len(), 1);
    t.key(Key::Z, CTRL);
    assert!(t.app.doc == t.app.saved);
    t.key(Key::Y, CTRL);
    assert_eq!(t.dot(200, 200), [200, 30, 40, 255]);
    // E apaga, e a tecla escolhe a ferramenta daqui, não a do Desenhar.
    t.key(Key::E, NONE);
    assert_eq!(t.app.arte.tool, Tool::Eraser);
    t.drag(&[[200., 150.], [200., 250.]], NONE);
    assert_eq!(t.dot(200, 200)[3], 0);
    assert_eq!(t.dot(120, 200)[3], 255);
}
#[test]
fn a_locked_or_grouped_layer_is_not_painted() {
    let mut t = Table::new();
    t.app.look(1, |l| l.locked = true);
    let before = t.app.doc.clone();
    t.drag(&[[100., 200.], [300., 200.]], NONE);
    assert!(t.app.doc == before);
    assert!(t.app.message.contains("travada"), "{}", t.app.message);
    t.app.look(1, |l| l.locked = false);
    t.key(Key::G, CTRL);
    let steps = t.app.undo.len();
    t.drag(&[[100., 200.], [300., 200.]], NONE);
    assert!(t.app.message.contains("grupo"), "{}", t.app.message);
    assert_eq!(t.app.undo.len(), steps);
}
#[test]
fn selection_holds_the_bucket_and_moves_the_piece() {
    let mut t = Table::new();
    t.key(Key::M, NONE);
    t.drag(&[[100., 100.], [200., 200.]], NONE);
    assert_eq!(
        t.app.arte.sel.as_ref().unwrap().extent(),
        Some(Area::new(100, 100, 200, 200))
    );
    t.app.arte.ink = [10, 120, 200, 255];
    t.key(Key::G, NONE);
    t.drag(&[[150., 150.]], NONE);
    assert_eq!(t.dot(110, 190), [10, 120, 200, 255]);
    assert_eq!(t.dot(210, 150)[3], 0);
    // Metade da seleção anda com o que está nela.
    t.key(Key::M, NONE);
    t.drag(&[[150., 50.], [300., 300.]], NONE);
    t.key(Key::V, NONE);
    t.drag(&[[160., 150.], [210., 170.], [260., 150.]], NONE);
    assert_eq!(t.dot(120, 150)[3], 255);
    assert_eq!(t.dot(170, 150)[3], 0);
    assert_eq!(t.dot(270, 150), [10, 120, 200, 255]);
    t.key(Key::Z, CTRL);
    assert_eq!(t.dot(170, 150)[3], 255);
    // Varinha na pintura e Del limpa só ela.
    t.key(Key::D, CTRL);
    t.key(Key::W, NONE);
    t.drag(&[[150., 150.]], NONE);
    assert_eq!(
        t.app.arte.sel.as_ref().unwrap().extent(),
        Some(Area::new(100, 100, 200, 200))
    );
    t.key(Key::Delete, NONE);
    assert_eq!(t.dot(150, 150)[3], 0);
}
#[test]
fn transforming_applies_with_enter_and_goes_back_with_esc() {
    let mut t = Table::new();
    let id = t
        .app
        .edit_art(|a| square(a, "Q", Area::new(100, 100, 200, 160), [9, 9, 9, 255]));
    let before = t.app.doc.clone();
    let steps = t.app.undo.len();
    t.key(Key::T, CTRL);
    assert!(t.app.arte.turn.is_some());
    // O canto de baixo dobra o tamanho a partir do canto de cima.
    t.drag(&[[200., 160.], [250., 190.], [300., 220.]], NONE);
    let e = |t: &Table| t.app.doc.art.as_ref().unwrap().extent(id).unwrap();
    let near = |a: Area, b: Area| {
        [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)]
            .iter()
            .all(|(a, b)| (a - b).abs() <= 2)
    };
    assert!(near(e(&t), Area::new(100, 100, 300, 220)), "{:?}", e(&t));
    t.key(Key::Escape, NONE);
    assert!(t.app.arte.turn.is_none() && t.app.doc == before);
    assert_eq!(t.app.undo.len(), steps);
    t.key(Key::T, CTRL);
    t.drag(&[[150., 130.], [170., 150.]], NONE);
    t.key(Key::Enter, NONE);
    assert!(near(e(&t), Area::new(120, 120, 220, 180)), "{:?}", e(&t));
    assert_eq!(t.app.undo.len(), steps + 1);
    t.app.quick_turn([1., 1.], 90.);
    assert_eq!((e(&t).w(), e(&t).h()), (60, 100));
    t.app.history(true);
    t.app.history(true);
    assert!(t.app.doc == before);
}
#[test]
fn masks_merge_and_bake_keep_what_is_seen() {
    let mut t = Table::new();
    let id = t
        .app
        .edit_art(|a| square(a, "Q", Area::new(50, 50, 350, 350), [200, 90, 9, 255]));
    t.app.add_mask();
    assert!(t.app.arte.on_mask);
    t.key(Key::E, NONE);
    t.drag(&[[100., 200.], [300., 200.]], NONE);
    assert_eq!(t.dot(200, 200)[3], 0);
    assert_eq!(
        t.app
            .doc
            .art
            .as_ref()
            .unwrap()
            .get(id)
            .unwrap()
            .pixels
            .get(200, 200)[3],
        255
    );
    t.key(Key::B, NONE);
    t.drag(&[[180., 200.], [220., 200.]], NONE);
    assert_eq!(t.dot(200, 200), [200, 90, 9, 255]);
    t.app
        .look(id, |l| l.effects.push(Effect::new(Kind::Shadow)));
    let all = Area::new(0, 0, 400, 400);
    let seen = |t: &Table| compose::render(t.app.doc.art.as_ref().unwrap(), all);
    let close = |a: &[u8], b: &[u8]| {
        a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .all(|(a, b)| {
                a[3].abs_diff(b[3]) <= 1 && (a[3] < 8 || (0..3).all(|k| a[k].abs_diff(b[k]) <= 3))
            })
    };
    let before = seen(&t);
    t.app.bake();
    let l = t.app.doc.art.as_ref().unwrap().get(id).unwrap();
    assert!(l.effects.is_empty() && l.mask.is_none());
    assert!(close(&before, &seen(&t)));
    t.app.merge_layers();
    assert_eq!(t.app.doc.art.as_ref().unwrap().layers.len(), 1);
    assert!(close(&before, &seen(&t)));
}
#[test]
fn layers_go_to_the_drawing_and_come_back_in_place() -> Result<()> {
    let mut t = Table::new();
    let id = t
        .app
        .edit_art(|a| square(a, "Selo", Area::new(100, 80, 180, 140), [20, 90, 200, 255]));
    t.app
        .edit_art(|a| square(a, "Faixa", Area::new(0, 300, 400, 340), [9, 9, 9, 255]));
    t.app
        .look(id, |l| l.effects.push(Effect::new(Kind::Outline)));
    t.app.close_studio();
    // A camada em branco não vira peça. As outras ficam na mesma ordem.
    let names: Vec<_> = t.app.doc.shapes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Selo", "Faixa"]);
    let b = t.app.doc.shapes[0].frame();
    assert!((b.min[0] - 92. * 0.254).abs() < 0.01, "{b:?}");
    // No Desenhar a peça anda como qualquer outra.
    t.app.checkpoint();
    t.app.doc.shapes[0].translate([25.4, 0.]);
    t.app.open_studio();
    let art = t.app.doc.art.clone().unwrap();
    let l = art.layers.iter().find(|l| l.name == "Selo").unwrap();
    assert_eq!(l.effects.len(), 1);
    assert_eq!(art.extent(l.id), Some(Area::new(200, 80, 280, 140)));
    // Desfazer lá do outro lado volta a peça, já em forma de camada.
    t.app.history(true);
    t.frame(vec![]);
    let art = t.app.doc.art.clone().unwrap();
    let l = art.layers.iter().find(|l| l.name == "Selo").unwrap();
    assert_eq!(art.extent(l.id), Some(Area::new(100, 80, 180, 140)));
    // O que foi copiado e colado cai no mesmo lugar.
    let id = art.layers.iter().find(|l| l.name == "Faixa").unwrap().id;
    t.app.use_layer(id);
    t.app.copy_pixels(false).ok();
    t.app.studio_paste(Default::default())?;
    let art = t.app.doc.art.clone().unwrap();
    assert_eq!(art.extent(art.active), Some(Area::new(0, 300, 400, 340)));
    Ok(())
}
#[test]
fn a_drawing_is_a_layer_until_someone_paints_it() {
    let mut t = Table::new();
    t.app.close_studio();
    let mut star = Shape::new(
        "Estrela",
        vec![crate::model::Bounds::between([25.4; 2], [50.8; 2]).rect()],
        [200, 30, 40],
    );
    star.fill = true;
    t.app.doc.shapes.push(star.clone());
    t.app.saved = t.app.doc.clone();
    t.app.sel = vec![0];
    t.app.open_studio();
    assert!(t.app.doc == t.app.saved);
    let id = t.app.art_now().active;
    assert_eq!(t.app.art_now().get(id).unwrap().name, "Estrela");
    assert_eq!(t.dot(150, 150), [200, 30, 40, 255]);
    let before = t.app.doc.clone();
    t.drag(&[[100., 200.], [300., 200.]], NONE);
    assert!(t.app.doc == before && t.app.message.contains("pintura"));
    // Mover e girar mexem nos traços, não em uma foto deles.
    t.key(Key::V, NONE);
    t.drag(&[[150., 150.], [200., 170.], [250., 150.]], NONE);
    t.app.quick_turn([1., 1.], 90.);
    t.app.close_studio();
    let s = &t.app.doc.shapes[0];
    assert!(s.raster.is_none() && s.action == star.action);
    assert!((s.bbox().min[0] - 50.8).abs() < 0.2, "{:?}", s.bbox());
    assert!((s.bbox().size()[0] - 25.4).abs() < 0.01 && s.angle == 90.);
    t.app.open_studio();
    let id = t.app.art_now().layers[0].id;
    t.app.use_layer(id);
    t.app.paint_object();
    t.app.pour([1, 2, 3, 255]);
    t.app.close_studio();
    assert!(t.app.doc.shapes[0].raster.is_some());
}
/// Um quadrado vermelho de 100 a 200 na folha de 400, com a camada dele em uso.
fn with_square() -> (Table, u32) {
    let mut t = Table::new();
    let red = [200, 30, 40, 255];
    let id = (t.app).edit_art(|a| square(a, "Quadro", Area::new(100, 100, 200, 200), red));
    t.app.use_layer(id);
    t.frame(vec![]);
    (t, id)
}
#[test]
fn selection_tools_find_the_same_square() {
    let (mut t, _) = with_square();
    let full = |t: &Table, what: &str| {
        let s = t.app.arte.sel.as_ref().expect(what);
        assert_eq!(s.at(150, 150), 255, "{what}");
        assert_eq!((s.at(50, 150), s.at(250, 150)), (0, 0), "{what}");
    };
    // Laço de pontos: um clique por canto, e fecha no primeiro.
    t.app.arte.tool = Tool::Poly;
    for p in [
        [100., 100.],
        [200., 100.],
        [200., 200.],
        [100., 200.],
        [100., 100.],
    ] {
        t.drag(&[p], NONE);
        t.time += 1.;
    }
    full(&t, "pontos");
    // Magnético: passa perto da borda e a linha encosta nela.
    t.key(Key::D, CTRL);
    assert!(t.app.arte.sel.is_none());
    t.app.arte.tool = Tool::Magnet;
    t.drag(
        &[
            [98., 98.],
            [150., 96.],
            [203., 98.],
            [204., 150.],
            [202., 203.],
            [150., 204.],
            [97., 202.],
            [96., 150.],
            [98., 100.],
        ],
        NONE,
    );
    full(&t, "magnético");
    t.key(Key::D, CTRL);
    t.app.arte.tool = Tool::Quick;
    t.drag(&[[140., 140.], [150., 150.], [160., 160.]], NONE);
    full(&t, "rápida");
}
#[test]
fn cropping_changes_the_sheet_and_undo_brings_it_back() {
    let (mut t, id) = with_square();
    let before = t.app.doc.clone();
    t.app.arte.tool = Tool::Crop;
    t.drag(&[[80., 90.], [180., 160.], [280., 290.]], NONE);
    let steps = t.app.undo.len();
    t.key(Key::Enter, NONE);
    let size = t.app.doc.size.map(|v| (v / 0.254).round());
    assert_eq!(size, [200.; 2]);
    let art = t.app.doc.art.as_ref().unwrap();
    assert_eq!(art.extent(id), Some(Area::new(20, 10, 120, 110)));
    assert_eq!(t.app.undo.len(), steps + 1);
    t.key(Key::Z, CTRL);
    assert!(t.app.doc == before);
}
#[test]
fn a_filter_shows_first_and_only_then_counts() {
    use super::trial::What;
    let (mut t, _) = with_square();
    let before = t.app.doc.clone();
    let steps = t.app.undo.len();
    let wait = |t: &mut Table| {
        for _ in 0..200 {
            t.frame(vec![]);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    };
    // A prévia aparece sem ocupar um passo, e cancelar devolve tudo.
    t.app.start_trial(What::Effect(Kind::Blur));
    wait(&mut t);
    assert!(
        (1..255).contains(&t.dot(200, 150)[3]),
        "{:?}",
        t.dot(200, 150)
    );
    assert_eq!(t.app.undo.len(), steps);
    t.key(Key::Escape, NONE);
    assert!(t.app.arte.trial.is_none() && t.app.doc == before);
    t.app.start_trial(What::Effect(Kind::Blur));
    t.app.finish_trial();
    assert!((1..255).contains(&t.dot(200, 150)[3]));
    assert_eq!(t.app.undo.len(), steps + 1);
    t.key(Key::Z, CTRL);
    assert!(t.app.doc == before);
    // Dentro de uma seleção, só ela muda. Inverter não pede nada.
    let sel = select::Selection::rect([400; 2], [100., 100.], [150., 200.]);
    t.app.arte.set_selection(Some(sel));
    t.app.start_trial(What::Effect(Kind::Invert));
    assert_eq!(t.dot(120, 150), [55, 225, 215, 255]);
    assert_eq!(t.dot(180, 150), [200, 30, 40, 255]);
}
#[test]
fn an_adjustment_changes_what_is_below_and_leaves_the_paint() {
    let (mut t, id) = with_square();
    let paint = t.app.art_now().get(id).unwrap().pixels.clone();
    t.app.adjust_layer(Kind::Invert);
    assert_eq!(t.dot(150, 150), [55, 225, 215, 255]);
    assert!(t.app.art_now().get(id).unwrap().pixels == paint);
    // No Desenhar a peça continua sozinha e a impressão sai com o ajuste.
    t.app.close_studio();
    let doc = t.app.doc.clone();
    assert!(doc.art.is_none());
    let img = crate::output::pixels(&doc.with_art(), 100).unwrap();
    let p = img.get_pixel(150, 150).0;
    assert!(p[0] < 70 && p[1] > 210, "{p:?}");
}
#[test]
fn text_stays_text_from_here_to_the_drawing() {
    let mut t = Table::new();
    t.app.text = "Olá".into();
    t.app.arte.tool = Tool::Text;
    t.drag(&[[100., 200.]], NONE);
    let id = t.app.art_now().active;
    assert!(t.app.art_now().get(id).unwrap().object.is_some());
    let wide = t.app.art_now().extent(id).unwrap().w();
    t.frame(vec![]);
    // Escrito no campo da faixa de cima.
    let field = Pos2::new(120., 128.);
    let button = |pressed| Event::PointerButton {
        pos: field,
        button: PointerButton::Primary,
        pressed,
        modifiers: NONE,
    };
    t.frame(vec![Event::PointerMoved(field)]);
    t.frame(vec![button(true)]);
    t.frame(vec![button(false)]);
    t.key(Key::End, NONE);
    t.frame(vec![Event::Text(" a todos".into())]);
    t.frame(vec![]);
    assert!(t.app.art_now().extent(id).unwrap().w() > wide);
    t.app.close_studio();
    let s = &t.app.doc.shapes[0];
    assert!(s.raster.is_none());
    assert_eq!(s.text.as_ref().unwrap().content, "Olá a todos");
}
#[test]
fn strokes_mirror_and_stop_at_the_sheet() {
    let mut t = Table::new();
    t.app.arte.ink = [1, 2, 3, 255];
    t.app.arte.mirrored = 1;
    t.drag(&[[60., 200.], [100., 200.]], NONE);
    assert_eq!(t.dot(80, 200), [1, 2, 3, 255]);
    assert_eq!(t.dot(320, 200), [1, 2, 3, 255]);
    t.app.arte.mirrored = 0;
    t.drag(&[[20., 300.], [2., 300.], [-20., 300.]], NONE);
    let art = t.app.art_now();
    assert_eq!(art.extent(art.active).unwrap().x0, 0);
    // Um traço que não toca a folha não ocupa um passo.
    let steps = t.app.undo.len();
    t.drag(&[[-40., 300.], [-40., 350.]], NONE);
    assert_eq!(t.app.undo.len(), steps);
}
#[test]
fn the_history_brush_brings_the_past_back() {
    let (mut t, _) = with_square();
    t.app.arte.past = Some(Arc::new(t.app.doc.clone()));
    t.app.arte.tool = Tool::Eraser;
    t.drag(&[[80., 150.], [150., 150.], [220., 150.]], NONE);
    assert_eq!(t.dot(150, 150)[3], 0);
    t.app.arte.tool = Tool::Past;
    t.drag(&[[120., 150.], [150., 150.], [160., 150.]], NONE);
    assert_eq!(t.dot(150, 150), [200, 30, 40, 255]);
}
#[test]
fn layered_files_open_in_a_tab_with_their_sheet() -> Result<()> {
    let (mut t, _) = with_square();
    t.app.look(1, |l| l.name = "Fundo".into());
    let dir = std::env::temp_dir().join(format!("cisnel-camadas-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    for ext in layered::EXTS {
        let path = dir.join(format!("arte.{ext}"));
        std::fs::write(&path, layered::save(&t.app.art_now(), [400; 2], ext)?)?;
        let mut app = App::default();
        app.load_art(path, false)?;
        assert_eq!(app.doc.shapes.len(), 1, "{ext}");
        assert_eq!(app.doc.shapes[0].name, "Quadro");
        let b = app.doc.shapes[0].bbox();
        assert!((b.size()[0] - 25.4).abs() < 0.01, "{ext} {b:?}");
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn each_board_has_its_own_layers() {
    let mut t = Table::new();
    t.app
        .doc
        .add_board(Sheet::blank([50., 50.]), "Verso".into())
        .unwrap();
    t.drag(&[[100., 200.], [300., 200.]], NONE);
    let zoom = (t.app.zoom, t.app.pan);
    t.app.outside_studio(|a| a.go_board(1));
    assert!(t.app.arte.open && t.app.doc.art.is_none());
    assert_eq!(t.app.doc.board_shapes(0).len(), 1);
    t.frame(vec![]);
    // Desfazer volta à prancheta em que o traço foi feito.
    t.key(Key::Z, CTRL);
    assert_eq!(t.app.doc.board(), 0);
    assert!(t.app.arte.open && t.app.doc.settled().shapes.is_empty());
    t.app.close_studio();
    assert_eq!((t.app.zoom, t.app.pan), (zoom.0, zoom.1));
    // Com mais de uma, a aba pergunta em qual trabalhar.
    t.app.open_studio();
    assert!(!t.app.arte.open);
    assert_eq!(t.app.pages.asking, Some(crate::board_map::Ask::Paint));
}
/// Tempo do pincel em uma folha grande. Só mede com CISNEL_MEDIR ligado.
#[test]
fn time_a_large_painting() {
    if std::env::var_os("CISNEL_MEDIR").is_none() {
        return;
    }
    let mut t = Table::new();
    t.app.doc.size = [304.8; 2];
    let mut art = Art::new(300);
    for i in 0..8 {
        square(
            &mut art,
            "Fundo",
            Area::new(i * 50, i * 50, 3600, 3600),
            [200, 90 + i as u8, 9, 160],
        );
    }
    t.app.doc.art = Some(Arc::new(art));
    let time = |name: &str, f: &mut dyn FnMut()| {
        let now = std::time::Instant::now();
        f();
        println!("{name}: {:.1} ms", now.elapsed().as_secs_f64() * 1000.);
    };
    time("imagem inteira", &mut || {
        _ = compose::render(t.app.doc.art.as_ref().unwrap(), Area::new(0, 0, 3600, 3600))
    });
    for _ in 0..200 {
        t.frame(vec![]);
    }
    if let Some(b) = t.app.arte.tip() {
        b.size = 200.;
    }
    time("traço em 40 quadros", &mut || {
        let path: Vec<_> = (0..40).map(|i| [40. + 8. * i as f32, 200.]).collect();
        t.drag(&path, NONE);
    });
    time("gravar", &mut || {
        _ = crate::output::encode(&t.app.doc, "cisnel", 96)
    });
    time("gravar de novo", &mut || {
        _ = crate::output::encode(&t.app.doc, "cisnel", 96)
    });
}
