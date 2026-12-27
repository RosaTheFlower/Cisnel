// SPDX-License-Identifier: GPL-3.0-or-later
//! O seletor de cor de todas as janelas: amostras, espectro, código e opacidade.
use super::color_strip::spectrum;
use crate::theme::{self, t};
use eframe::egui::{self, Color32, Response, Sense, Stroke, StrokeKind, Ui, vec2};

const WIDTH: f32 = 252.;
/// Código pela metade, enquanto a pessoa digita.
#[derive(Clone)]
struct Typed(String);

/// O seletor com o quadrado riscado, que tira a cor. Devolve se a escolha mudou.
pub(crate) fn body_or_none(ui: &mut Ui, color: &mut Option<[u8; 3]>, rest: [u8; 3]) -> bool {
    crate::shell::chrome(ui);
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing = vec2(6., 6.);
    let before = *color;
    if let Some(chosen) = super::fill_panel::samples_or_none(ui, *color) {
        *color = chosen;
    }
    let [r, g, b] = color.unwrap_or(rest);
    let mut full = [r, g, b, 255];
    if mixer(ui, &mut full, false) {
        *color = Some([full[0], full[1], full[2]]);
    }
    before != *color
}
/// Conteúdo do seletor. Devolve se a cor mudou.
pub(crate) fn body(ui: &mut Ui, color: &mut [u8; 4], alpha: bool) -> bool {
    let before = *color;
    crate::shell::chrome(ui);
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing = vec2(6., 6.);
    if let Some(c) = super::fill_panel::samples(ui, [color[0], color[1], color[2]]) {
        color[..3].copy_from_slice(&c);
    }
    mixer(ui, color, alpha);
    before != *color
}
/// Espectro, opacidade e código.
fn mixer(ui: &mut Ui, color: &mut [u8; 4], alpha: bool) -> bool {
    let before = *color;
    let mut c = Color32::from_rgb(color[0], color[1], color[2]);
    if spectrum(ui, &mut c) {
        *color = [c.r(), c.g(), c.b(), color[3]];
    }
    if alpha {
        let mut opacity = f64::from(color[3]) / 2.55;
        let was = opacity;
        super::edit_sections::amount(ui, "Opacidade", &mut opacity, 0. ..=100., "%", 0);
        if opacity != was {
            color[3] = (opacity * 2.55).round() as u8;
        }
    }
    ui.horizontal(|ui| {
        ui.label("Código");
        let id = ui.id().with("código da cor");
        let shown = crate::arte::color_code(*color);
        // Enquanto a pessoa digita, o texto incompleto fica guardado.
        let typing = ui.memory(|m| m.has_focus(id));
        let kept = ui.data(|d| d.get_temp::<Typed>(id)).map(|t| t.0);
        let mut text = kept.filter(|_| typing).unwrap_or(shown);
        let field = egui::TextEdit::singleline(&mut text)
            .id(id)
            .char_limit(9)
            .desired_width(92.);
        let edited = ui.add(field).changed();
        text.retain(|c| c == '#' || c.is_ascii_hexdigit());
        if edited && let Some(new) = crate::arte::color_from(&text) {
            *color = [
                new[0],
                new[1],
                new[2],
                if alpha { new[3] } else { color[3] },
            ];
        }
        ui.data_mut(|d| d.insert_temp(id, Typed(text)));
    });
    before != *color
}
/// O quadrado da cor, que serve de botão.
pub(crate) fn sample(ui: &mut Ui, color: [u8; 4]) -> Response {
    let (r, res) = ui.allocate_exact_size(vec2(36., 24.), Sense::click());
    crate::help::info(&res, || {
        egui::WidgetInfo::labeled(egui::WidgetType::ColorButton, true, "Cor")
    });
    let inside = r.shrink(3.);
    let p = ui.painter();
    let c = t(ui);
    let hot = res.hovered() || res.has_focus();
    let edge = Stroke::new(1_f32, if hot { c.tinta } else { c.contorno });
    p.rect(r, theme::RAIO, c.elevado, edge, StrokeKind::Inside);
    crate::arte::color_sample(p, inside, color);
    res
}
pub(crate) fn button_rgba(ui: &mut Ui, color: &mut [u8; 4], alpha: bool) -> Response {
    let mut res = sample(ui, *color);
    let id = res.id.with("seletor");
    if res.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let changed = egui::popup_below_widget(
        ui,
        id,
        &res,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| body(ui, color, alpha),
    );
    if changed == Some(true) {
        res.mark_changed();
    }
    res
}
pub(crate) fn button(ui: &mut Ui, color: &mut [u8; 3]) -> Response {
    let [r, g, b] = *color;
    let mut full = [r, g, b, 255];
    let res = button_rgba(ui, &mut full, false);
    color.copy_from_slice(&full[..3]);
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Key, Modifiers};

    fn frame(ctx: &egui::Context, color: &mut [u8; 4], events: Vec<Event>) -> bool {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut changed = false;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| changed |= body(ui, color, true));
        });
        changed
    }
    #[test]
    fn a_typed_code_becomes_the_color() {
        let ctx = egui::Context::default();
        let mut color = [200, 10, 20, 255];
        assert!(!frame(&ctx, &mut color, vec![]));
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        // Tab até o campo do código, que é o último controle.
        for _ in 0..200 {
            frame(&ctx, &mut color, vec![key(Key::Tab, Modifiers::NONE)]);
            if ctx.wants_keyboard_input() && color == [200, 10, 20, 255] {
                frame(&ctx, &mut color, vec![key(Key::A, Modifiers::COMMAND)]);
                if frame(&ctx, &mut color, vec![Event::Text("#00FF80".into())]) {
                    break;
                }
            }
        }
        assert_eq!(color, [0, 255, 128, 255]);
        assert!(!frame(&ctx, &mut color, vec![]));
    }
}
