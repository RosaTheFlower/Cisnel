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
    let mut open = true;
    egui::Window::new(title)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(ctx.screen_rect().center())
        .show(ctx, |ui| {
            ui.set_width(width);
            open = !header(ui, title);
            body(ui);
        });
    open
}
/// Título no meio e X à direita. Devolve se o X foi usado.
fn header(ui: &mut Ui, title: &str) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), X), Sense::hover());
    let c = theme::of(ui.ctx());
    let font = theme::titulo(17.);
    ui.painter()
        .text(row.center(), Align2::CENTER_CENTER, title, font, c.tinta);
    let spot = Rect::from_min_max(pos2(row.right() - X, row.top()), row.max);
    let close = ui.interact(spot, ui.id().with("fechar"), Sense::click());
    close.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Fechar"));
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
        [
            &mut self.settings.show,
            &mut self.desktop.about,
            &mut self.desktop.help,
            &mut self.desktop.keys,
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
