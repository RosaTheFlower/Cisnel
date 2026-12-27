// SPDX-License-Identifier: GPL-3.0-or-later
//! Janelas centrais do programa, com o mesmo cabeçalho e um X grande de acertar.
use crate::{App, theme};
use eframe::egui::{self, Align2, Rect, Sense, Stroke, Ui, pos2, vec2};

/// Lado do botão de fechar.
const X: f32 = 38.;

/// Mostra a janela e devolve se ela continua aberta.
pub(crate) fn show(
    ctx: &egui::Context,
    title: &str,
    width: f32,
    body: impl FnOnce(&mut Ui),
) -> bool {
    show_at(ctx, title, width, false, body)
}
/// `aside` abre a janela no canto direito, para o desenho continuar à vista.
pub(crate) fn show_at(
    ctx: &egui::Context,
    title: &str,
    width: f32,
    aside: bool,
    body: impl FnOnce(&mut Ui),
) -> bool {
    let screen = ctx.screen_rect();
    let (pivot, at) = if aside && screen.width() > 1000. {
        (Align2::RIGHT_TOP, screen.right_top() + vec2(-104., 118.))
    } else {
        (Align2::CENTER_CENTER, screen.center())
    };
    let mut open = true;
    egui::Window::new(title)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .pivot(pivot)
        .default_pos(at)
        .show(ctx, |ui| {
            ui.set_width(width);
            open = !header(ui, title);
            body(ui);
        });
    open
}
/// Título no meio e X à direita. Devolve se o X foi usado.
pub(crate) fn header(ui: &mut Ui, title: &str) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), X), Sense::hover());
    let c = theme::of(ui.ctx());
    let font = theme::titulo(17.);
    ui.painter()
        .text(row.center(), Align2::CENTER_CENTER, title, font, c.tinta);
    let spot = Rect::from_min_max(pos2(row.right() - X, row.top()), row.max);
    let close = ui.interact(spot, ui.id().with("fechar"), Sense::click());
    crate::help::info(&close, || {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Fechar")
    });
    crate::ui::marca(ui, "janela.fechar", spot);
    let near = crate::motion::fade(ui.ctx(), close.id, close.hovered() || close.has_focus());
    let face = c.elevado.gamma_multiply(near);
    ui.painter().rect_filled(spot, theme::RAIO, face);
    let (m, r) = (spot.center(), 6.);
    let line = Stroke::new(1.75_f32, c.tinta);
    for k in [-1., 1.] {
        let ends = [m + vec2(-r, -r * k), m + vec2(r, r * k)];
        ui.painter().line_segment(ends, line);
    }
    close.on_hover_text("Fechar • Esc").clicked()
}

impl App {
    /// Esc fecha a janela aberta antes de mexer no desenho.
    pub(crate) fn dismiss_dialog(&mut self) -> bool {
        if self.error.take().is_some() {
            return true;
        }
        if self.pages.asking.take().is_some() {
            return true;
        }
        [
            &mut self.converter.open,
            &mut self.nesting.open,
            &mut self.checker.open,
            &mut self.settings.show,
            &mut self.desktop.about,
            &mut self.desktop.help,
            &mut self.desktop.keys,
            &mut self.pages.map,
            &mut self.update.open,
        ]
        .into_iter()
        .any(std::mem::take)
    }
}

#[test]
fn the_whole_corner_closes_the_window() {
    use egui::{Event, PointerButton, RawInput, Vec2};
    let ctx = egui::Context::default();
    crate::ui::style(&ctx);
    let frame = |time: f64, events| {
        let mut open = true;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Default::default(), vec2(800., 600.))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            open = show(ctx, "Teste", 300., |ui| {
                ui.label("Corpo");
            });
        });
        open
    };
    for n in 0..4 {
        frame(n as f64, vec![]);
    }
    let id = egui::Id::new("Teste");
    let window = ctx.memory(|m| m.area_rect(id)).unwrap();
    let margin = ctx.style().spacing.window_margin;
    let corner = window.right_top() + vec2(-margin.rightf(), margin.topf());
    // Perto das quatro beiradas do botão, com um clique lento e a mão tremendo.
    let mut time = 10.;
    for (x, y) in [(3., 3.), (X - 3., 3.), (3., X - 3.), (X - 3., X - 3.)] {
        let pos = corner + vec2(-x, y);
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        assert!(frame(time, vec![Event::PointerMoved(pos)]));
        assert!(frame(time + 0.1, vec![press(pos, true)]));
        let shake = pos + Vec2::splat(1.5) * if x < 9. { vec2(-1., 1.) } else { vec2(1., 1.) };
        assert!(frame(time + 0.6, vec![Event::PointerMoved(shake)]));
        assert!(!frame(time + 1.6, vec![press(shake, false)]), "{x} {y}");
        time += 5.;
    }
}

/// Tab percorre cada tela inteira, sem prender o foco nem cair em algo invisível.
#[test]
fn tab_goes_around_every_screen() {
    use egui::{Event, Key, Modifiers, RawInput};
    let mut problems = Vec::new();
    type Setup = Box<dyn Fn(&mut App)>;
    let mut screens: Vec<(String, Setup)> = vec![
        ("início".into(), Box::new(|a| a.desktop.home = true)),
        (
            "biblioteca".into(),
            Box::new(|a| a.workspace.library = true),
        ),
        ("preferências".into(), Box::new(|a| a.settings.show = true)),
        ("sobre".into(), Box::new(|a| a.desktop.about = true)),
        ("atalhos".into(), Box::new(|a| a.desktop.keys = true)),
        ("enviar".into(), Box::new(|a| a.panel_to(crate::Panel::Cut))),
        ("avançado".into(), Box::new(|a| a.open_studio())),
        (
            "ajuste, histórico e filtro".into(),
            Box::new(|a| {
                a.open_studio();
                a.studio_windows();
            }),
        ),
        ("mapa".into(), Box::new(|a| a.open_board_map())),
        ("manual".into(), Box::new(App::open_manual)),
        ("transformar".into(), Box::new(App::start_reshape)),
        ("conversor".into(), Box::new(|a| a.converter.open = true)),
        ("encaixe de peças".into(), Box::new(App::open_nesting)),
        (
            "verificador de corte".into(),
            Box::new(|a| {
                let tiny = crate::model::Bounds::between([80., 80.], [81., 81.]).rect();
                a.doc.shapes[0].paths.push(tiny);
                a.open_checker();
            }),
        ),
        (
            "camadas fixas".into(),
            Box::new(|a| a.settings.layers_pinned = true),
        ),
        (
            "escolha de prancheta".into(),
            Box::new(|a| {
                let sheet = crate::boards::Sheet::blank([50.; 2]);
                a.doc.add_board(sheet, "Verso".into()).unwrap();
                a.panel_to(crate::Panel::Cut);
            }),
        ),
    ];
    for s in &crate::sections::SECTIONS {
        screens.push((
            s.name.into(),
            Box::new(move |a| {
                a.desktop.inspector = true;
                a.open_section(s);
            }),
        ));
    }
    for (name, setup) in screens {
        let mut app = App::default();
        app.desktop.home = false;
        app.doc.shapes = vec![crate::model::Shape::new(
            "Peça",
            vec![crate::model::Bounds::between([20., 20.], [60., 50.]).rect()],
            crate::model::INK,
        )];
        app.sel = vec![0];
        setup(&mut app);
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let screen = Rect::from_min_size(Default::default(), vec2(1366., 768.));
        let mut time = 0.;
        let mut frame = |app: &mut App, events| {
            time += 0.1;
            let input = RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.render(ctx));
        };
        for _ in 0..3 {
            frame(&mut app, vec![]);
        }
        let mut seen: Vec<egui::Id> = Vec::new();
        let mut hidden = 0;
        let mut back = false;
        for _ in 0..600 {
            frame(
                &mut app,
                vec![Event::Key {
                    key: Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
            // A rolagem até o controle é animada.
            for _ in 0..6 {
                frame(&mut app, vec![]);
            }
            let Some(id) = ctx.memory(|m| m.focused()) else {
                continue;
            };
            if let Some(start) = seen.iter().position(|s| *s == id) {
                // O primeiro controle pode ser da abertura da tela e não voltar.
                back = start < 3;
                break;
            }
            let shown = ctx
                .read_response(id)
                .is_some_and(|r| r.rect.intersect(r.interact_rect).is_positive());
            if !shown {
                hidden += 1;
            }
            seen.push(id);
        }
        if !back || hidden > 0 {
            problems.push(format!(
                "{name}: deu a volta {back}, fora da vista {hidden}"
            ));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
