// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use egui::{
    Mesh, Rect, Sense, StrokeKind,
    ecolor::{hsv_from_rgb, rgb_from_hsv},
};

#[derive(Clone, Copy)]
struct Tone {
    hue: f32,
    saturation: f32,
    value: f32,
}

impl Tone {
    fn read(color: Color32) -> Self {
        let [r, g, b, _] = color.to_srgba_unmultiplied();
        let (hue, saturation, value) = hsv_from_rgb([r, g, b].map(|v| v as f32 / 255.));
        Self {
            hue,
            saturation,
            value,
        }
    }

    fn color(self, alpha: u8) -> Color32 {
        let [r, g, b] =
            rgb_from_hsv((self.hue, self.saturation, self.value)).map(|v| (255. * v).round() as u8);
        Color32::from_rgba_unmultiplied(r, g, b, alpha)
    }

    fn at(hue: f32, y: f32) -> Self {
        Self {
            hue,
            saturation: (2. - 2. * y).min(1.),
            value: (2. * y).min(1.),
        }
    }

    fn marker(self) -> egui::Vec2 {
        let y = if self.saturation == 1. {
            self.value * 0.5
        } else {
            1. - self.saturation * 0.5
        };
        vec2(self.hue, y)
    }
}

fn gradient(mesh: &mut Mesh, rect: Rect, colors: [Color32; 4]) {
    let start = mesh.vertices.len() as u32;
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    for (point, color) in corners.into_iter().zip(colors) {
        mesh.colored_vertex(point, color);
    }
    mesh.add_triangle(start, start + 1, start + 2);
    mesh.add_triangle(start, start + 2, start + 3);
}

fn field_background(ui: &Ui, area: Rect, ruler: Rect, full: Color32) {
    let mut mesh = Mesh::default();
    for n in 0..6 {
        let a = n as f32 / 6.;
        let b = (n + 1) as f32 / 6.;
        let left = Tone::at(a, 0.5).color(255);
        let right = Tone::at(b, 0.5).color(255);
        let band = Rect::from_min_max(area.lerp_inside(vec2(a, 0.)), area.lerp_inside(vec2(b, 1.)));
        gradient(&mut mesh, band, [left, right, right, left]);
    }
    // O espectro usa preto e branco puros: são cores que a pessoa escolhe, não do tema.
    // Overlay two translucent ramps so hue interpolation stays horizontal.
    let clear = Color32::TRANSPARENT;
    let black = Color32::BLACK;
    let white = Color32::WHITE;
    gradient(
        &mut mesh,
        Rect::from_min_max(area.min, area.right_center()),
        [black, black, clear, clear],
    );
    gradient(
        &mut mesh,
        Rect::from_min_max(area.left_center(), area.max),
        [clear, clear, white, white],
    );
    gradient(&mut mesh, ruler, [black, black, full, full]);
    ui.painter().add(egui::Shape::mesh(mesh));
}

fn pointer(ui: &Ui, id: egui::Id, rect: Rect) -> Option<egui::Vec2> {
    let response = ui
        .interact(rect, id, Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::Crosshair);
    if response.clicked() || response.is_pointer_button_down_on() || response.drag_stopped() {
        let pos = response.interact_pointer_pos()?;
        return Some((rect.clamp(pos) - rect.min) / rect.size());
    }
    None
}

fn field(ui: &Ui, id: egui::Id, area: Rect, ruler: Rect, color: &mut Color32) {
    if area.width() < 1. || ruler.width() < 1. {
        return;
    }
    // Keep the chosen hue even at black, white or the right-hand red endpoint.
    let mut tone = ui
        .data(|d| d.get_temp::<(Color32, Tone)>(id))
        .filter(|(stored, _)| *stored == *color)
        .map_or_else(|| Tone::read(*color), |(_, tone)| tone);
    let field_pos = pointer(ui, id.with("field"), area);
    let ruler_pos = pointer(ui, id.with("value"), ruler);
    if let Some(pos) = field_pos {
        tone = Tone::at(pos.x, pos.y);
        *color = tone.color(color.a());
    } else if let Some(pos) = ruler_pos {
        tone.value = pos.y;
        *color = tone.color(color.a());
    }
    ui.data_mut(|d| d.insert_temp(id, (*color, tone)));
    field_background(ui, area, ruler, Tone { value: 1., ..tone }.color(255));
    let radius = if area.height() < 50. { 3. } else { 5. };
    let marker = area.shrink(radius).clamp(area.lerp_inside(tone.marker()));
    let p = ui.painter();
    p.circle(
        marker,
        radius,
        Color32::WHITE,
        Stroke::new(1_f32, Color32::BLACK),
    );
    let tip = ruler.left_top() + vec2(-1., tone.value * ruler.height());
    p.add(egui::Shape::convex_polygon(
        vec![tip, tip - vec2(5., 4.), tip + vec2(-5., 4.)],
        t(ui).tinta,
        Stroke::NONE,
    ));
}

fn sample(ui: &Ui, rect: Rect, color: Color32) {
    ui.painter().rect_filled(rect, 0., color);
    ui.painter().rect_stroke(
        rect,
        0.,
        Stroke::new(1_f32, t(ui).borda_forte),
        StrokeKind::Inside,
    );
}

pub(super) fn spectrum(ui: &mut Ui, color: &mut Color32) -> bool {
    let original = *color;
    let (bounds, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 120.), Sense::hover());
    let width = 28_f32.min(bounds.width() * 0.25);
    let area = Rect::from_min_max(bounds.min, bounds.max - vec2(width + 7., 0.));
    let ruler = Rect::from_min_size(bounds.right_top() - vec2(width, 0.), vec2(width, 86.));
    field(ui, response.id, area, ruler, color);
    sample(
        ui,
        Rect::from_min_max(bounds.max - vec2(width, 28.), bounds.max),
        *color,
    );
    original != *color
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, pos2};

    #[test]
    fn hue_bands_shade_and_alpha() {
        for (n, expected) in [
            [255, 0, 0],
            [255, 255, 0],
            [0, 255, 0],
            [0, 255, 255],
            [0, 0, 255],
            [255, 0, 255],
            [255, 0, 0],
        ]
        .into_iter()
        .enumerate()
        {
            let hue = n as f32 / 6.;
            assert_eq!(Tone::at(hue, 0.).color(255), Color32::BLACK);
            assert_eq!(Tone::at(hue, 1.).color(255), Color32::WHITE);
            let [r, g, b] = expected;
            assert_eq!(
                Tone::at(hue, 0.5).color(123),
                Color32::from_rgba_unmultiplied(r, g, b, 123)
            );
        }
        let color = Color32::from_rgb(87, 131, 197);
        assert_eq!(Tone::read(color).color(255), color);
    }

    fn press(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn frame(ctx: &egui::Context, color: &mut Color32, events: Vec<Event>) -> bool {
        let input = egui::RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(278., 160.))),
            ..Default::default()
        };
        let mut changed = false;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(Frame::new())
                .show(ctx, |ui| {
                    changed |= spectrum(ui, color);
                });
        });
        changed
    }

    #[test]
    fn spectrum_drag_and_brightness_keep_alpha() {
        let ctx = egui::Context::default();
        let mut color = Color32::from_rgba_unmultiplied(0, 0, 0, 128);
        assert!(!frame(&ctx, &mut color, vec![]));
        let green = pos2(81., 60.);
        let blue = pos2(162., 60.);
        assert!(frame(
            &ctx,
            &mut color,
            vec![Event::PointerMoved(green), press(green, true)]
        ));
        assert_eq!(color, Color32::from_rgba_unmultiplied(0, 255, 0, 128));
        assert!(frame(&ctx, &mut color, vec![Event::PointerMoved(blue)]));
        assert_eq!(color, Color32::from_rgba_unmultiplied(0, 0, 255, 128));
        frame(&ctx, &mut color, vec![press(blue, false)]);
        let mid = pos2(264., 43.);
        assert!(frame(
            &ctx,
            &mut color,
            vec![
                Event::PointerMoved(mid),
                press(mid, true),
                press(mid, false)
            ]
        ));
        assert_eq!(color, Color32::from_rgba_unmultiplied(0, 0, 128, 128));
    }
}
