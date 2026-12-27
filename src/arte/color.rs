// SPDX-License-Identifier: GPL-3.0-or-later
//! Escolha de cor em RGBA: quadro, matiz, transparência, números e código.
use super::tools::Studio;
use crate::theme::t;
use eframe::egui::{
    self, Color32, Mesh, Painter, Rect, Sense, Stroke, StrokeKind, Ui, ecolor, lerp, pos2, vec2,
};

pub(super) fn rgba([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
/// Xadrez que mostra a transparência.
pub(super) fn checks(p: &Painter, r: Rect, side: f32) {
    p.rect_filled(r, 0., Color32::from_gray(255));
    let mut m = Mesh::default();
    let (cols, rows) = (
        (r.width() / side).ceil() as i32,
        (r.height() / side).ceil() as i32,
    );
    for y in 0..rows {
        for x in (y % 2..cols).step_by(2) {
            let at = r.min + vec2(x as f32, y as f32) * side;
            let cell = Rect::from_min_size(at, vec2(side, side)).intersect(r);
            m.add_colored_rect(cell, Color32::from_gray(228));
        }
    }
    p.add(m);
}
pub(crate) fn swatch(p: &Painter, r: Rect, color: [u8; 4]) {
    if color[3] < 255 {
        checks(p, r, 5.);
    }
    p.rect_filled(r, 0., rgba(color));
}
/// Faixa ou quadro com a cor calculada em cada cruzamento.
fn shade(p: &Painter, r: Rect, [nx, ny]: [u32; 2], f: impl Fn(f32, f32) -> Color32) {
    let mut m = Mesh::default();
    for y in 0..=ny {
        for x in 0..=nx {
            let (u, v) = (x as f32 / nx as f32, y as f32 / ny as f32);
            m.colored_vertex(pos2(lerp(r.x_range(), u), lerp(r.y_range(), v)), f(u, v));
        }
    }
    for y in 0..ny {
        for x in 0..nx {
            let i = y * (nx + 1) + x;
            m.add_triangle(i, i + 1, i + nx + 1);
            m.add_triangle(i + 1, i + nx + 1, i + nx + 2);
        }
    }
    p.add(m);
}
/// Matiz, saturação e brilho de 0 a 1.
pub(super) fn to_hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let d = high - low;
    let h = if d <= 0. {
        0.
    } else if high == r {
        ((g - b) / d).rem_euclid(6.)
    } else if high == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    [h / 6., if high > 0. { d / high } else { 0. }, high]
}
pub(super) fn from_hsv([h, s, v]: [f32; 3]) -> [f32; 3] {
    [5., 3., 1.].map(|n| {
        let k = (n + h * 6.).rem_euclid(6.);
        v - v * s * k.min(4. - k).clamp(0., 1.)
    })
}
fn hsv([h, s, v]: [f32; 3]) -> [u8; 3] {
    let c = ecolor::Hsva::new(h, s, v, 1.).to_srgb();
    [c[0], c[1], c[2]]
}
fn handle(p: &Painter, at: egui::Pos2, fill: Color32) {
    p.circle(at, 7., fill, Stroke::new(2.5_f32, Color32::WHITE));
    p.circle_stroke(at, 8.5, Stroke::new(1_f32, Color32::from_black_alpha(140)));
}
/// `#RRGGBB`, com ou sem transparência no fim.
pub(crate) fn code(c: [u8; 4]) -> String {
    let [r, g, b, a] = c;
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}
pub(crate) fn parse(text: &str) -> Option<[u8; 4]> {
    let t = text.trim().trim_start_matches('#');
    if !t.is_ascii() {
        return None;
    }
    let two = |i: usize| u8::from_str_radix(t.get(i..i + 2)?, 16).ok();
    match t.len() {
        3 => {
            let one = |i: usize| u8::from_str_radix(t.get(i..=i)?, 16).ok().map(|v| v * 17);
            Some([one(0)?, one(1)?, one(2)?, 255])
        }
        6 => Some([two(0)?, two(2)?, two(4)?, 255]),
        8 => Some([two(0)?, two(2)?, two(4)?, two(6)?]),
        _ => None,
    }
}
const BASIC: [[u8; 4]; 12] = [
    [0, 0, 0, 255],
    [255, 255, 255, 255],
    [128, 128, 128, 255],
    [208, 20, 24, 255],
    [240, 120, 30, 255],
    [250, 205, 50, 255],
    [60, 165, 80, 255],
    [30, 160, 165, 255],
    [45, 105, 215, 255],
    [115, 75, 190, 255],
    [235, 110, 165, 255],
    [130, 85, 50, 255],
];
impl Studio {
    pub(super) fn picker(&mut self, ui: &mut Ui, tall: f32) {
        let c = t(ui);
        if self.hsv.0 != self.ink {
            let [r, g, b, _] = self.ink;
            let new = ecolor::Hsva::from_srgb([r, g, b]);
            // No cinza e no preto não há matiz: fica o último escolhido.
            let old = self.hsv.1;
            let h = if new.s > 0.001 && new.v > 0.001 {
                new.h
            } else {
                old[0]
            };
            let s = if new.v > 0.001 { new.s } else { old[1] };
            self.hsv = (self.ink, [h, s, new.v]);
        }
        let mut now = self.hsv.1;
        let mut alpha = f32::from(self.ink[3]) / 255.;
        let mut touched = false;
        let wide = ui.available_width();
        let area = |ui: &mut Ui, height: f32, name: &str| {
            let (r, res) = ui.allocate_exact_size(vec2(wide, height), Sense::click_and_drag());
            crate::help::info(&res, || {
                egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, name)
            });
            let at = res.interact_pointer_pos().map(|p| {
                [
                    ((p.x - r.left()) / r.width()).clamp(0., 1.),
                    ((p.y - r.top()) / r.height()).clamp(0., 1.),
                ]
            });
            (r, at, res)
        };
        let step = |ui: &Ui, res: &egui::Response| {
            if !res.has_focus() {
                return 0.;
            }
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    res.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                );
            });
            ui.input(|i| {
                f32::from(
                    i8::from(i.key_pressed(egui::Key::ArrowRight))
                        - i8::from(i.key_pressed(egui::Key::ArrowLeft)),
                ) * 0.02
            })
        };
        let (r, at, res) = area(ui, tall, "Saturação e brilho");
        if let Some([x, y]) = at {
            (now[1], now[2], touched) = (x, 1. - y, true);
        }
        let d = step(ui, &res);
        if d != 0. {
            (now[1], touched) = ((now[1] + d).clamp(0., 1.), true);
        }
        shade(ui.painter(), r, [12, 12], |u, v| {
            let [r, g, b] = hsv([now[0], u, 1. - v]);
            Color32::from_rgb(r, g, b)
        });
        let edge = Stroke::new(1_f32, c.contorno);
        ui.painter().rect_stroke(r, 0., edge, StrokeKind::Outside);
        let (hr, at, res) = area(ui, 14., "Matiz");
        if let Some([x, _]) = at {
            (now[0], touched) = (x.min(0.9999), true);
        }
        let d = step(ui, &res);
        if d != 0. {
            (now[0], touched) = ((now[0] + d).clamp(0., 0.9999), true);
        }
        shade(ui.painter(), hr, [24, 1], |u, _| {
            let [r, g, b] = hsv([u, 1., 1.]);
            Color32::from_rgb(r, g, b)
        });
        let (ar, at, res) = area(ui, 14., "Transparência");
        if let Some([x, _]) = at {
            (alpha, touched) = (x, true);
        }
        let d = step(ui, &res);
        if d != 0. {
            (alpha, touched) = ((alpha + d).clamp(0., 1.), true);
        }
        checks(ui.painter(), ar, 7.);
        let [cr, cg, cb] = hsv(now);
        shade(ui.painter(), ar, [16, 1], |u, _| {
            rgba([cr, cg, cb, (u * 255.) as u8])
        });
        let solid = Color32::from_rgb(cr, cg, cb);
        let spot = pos2(lerp(r.x_range(), now[1]), lerp(r.y_range(), 1. - now[2]));
        handle(ui.painter(), spot, solid);
        let [hx, hy, hz] = hsv([now[0], 1., 1.]);
        let x = |r: Rect, u: f32| pos2(lerp(r.shrink(6.).x_range(), u), r.center().y);
        handle(ui.painter(), x(hr, now[0]), Color32::from_rgb(hx, hy, hz));
        handle(ui.painter(), x(ar, alpha), solid);
        if touched {
            let [r, g, b] = hsv(now);
            self.ink = [r, g, b, (alpha * 255.).round() as u8];
            self.hsv = (self.ink, now);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let cell = vec2((ui.available_width() - 12.) / 4., 24.);
            for (i, name) in ["R", "G", "B", "A"].into_iter().enumerate() {
                let v = &mut self.ink[i];
                let drag = egui::DragValue::new(v)
                    .prefix(format!("{name} "))
                    .speed(0.6);
                ui.add_sized(cell, drag)
                    .on_hover_text(["Vermelho", "Verde", "Azul", "Opacidade, de 0 a 255"][i]);
            }
        });
        ui.horizontal(|ui| {
            let id = ui.id().with("código da cor");
            let editing = ui.memory(|m| m.has_focus(id));
            let mut text = ui
                .data(|d| d.get_temp::<String>(id))
                .filter(|_| editing)
                .unwrap_or_else(|| code(self.ink));
            let field = egui::TextEdit::singleline(&mut text)
                .id(id)
                .desired_width(92.);
            let res = ui
                .add(field)
                .on_hover_text("Código da cor. Com oito dígitos, os dois últimos são a opacidade.");
            if res.changed()
                && let Some(new) = parse(&text)
            {
                self.ink = new;
            }
            ui.data_mut(|d| d.insert_temp(id, text));
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
            swatch(ui.painter(), r, self.ink);
            let edge = Stroke::new(1_f32, c.contorno);
            ui.painter().rect_stroke(r, 0., edge, StrokeKind::Outside);
        });
        // Usadas há pouco e, completando a fileira, as básicas.
        let cols = 12;
        let side = ((ui.available_width() - 11. * 3.) / 12.).floor();
        ui.spacing_mut().item_spacing = vec2(3., 3.);
        let mut picked = None;
        for list in [&self.recent[..], &BASIC[..]] {
            // A fileira já existe vazia, para o painel não pular depois da primeira cor.
            if list.is_empty() {
                let size = vec2(ui.available_width(), side);
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                let font = egui::FontId::proportional(11.);
                let place = r.left_center();
                let text = "As cores usadas aparecem aqui";
                ui.painter()
                    .text(place, egui::Align2::LEFT_CENTER, text, font, c.apoio);
                continue;
            }
            ui.horizontal(|ui| {
                for &color in list.iter().take(cols) {
                    let (r, res) = ui.allocate_exact_size(vec2(side, side), Sense::click());
                    let name = code(color);
                    crate::help::info(&res, || {
                        egui::WidgetInfo::labeled(egui::WidgetType::ColorButton, true, &name)
                    });
                    swatch(ui.painter(), r, color);
                    let line = if res.hovered() {
                        c.primaria
                    } else {
                        c.contorno
                    };
                    let edge = Stroke::new(1_f32, line);
                    ui.painter().rect_stroke(r, 0., edge, StrokeKind::Outside);
                    if res.on_hover_text(name).clicked() {
                        picked = Some(color);
                    }
                }
            });
        }
        if let Some(c) = picked {
            self.ink = c;
        }
    }
}

#[test]
fn color_codes_go_and_come_back() {
    for c in [[1, 2, 3, 255], [250, 0, 16, 7], [0; 4]] {
        assert_eq!(parse(&code(c)), Some(c));
    }
    assert_eq!(parse("fa0"), Some([255, 170, 0, 255]));
    assert_eq!(parse("ção123"), None);
    assert_eq!(parse("#12345"), None);
}

#[test]
fn hsv_goes_and_comes_back() {
    for c in [
        [0.2, 0.5, 0.9],
        [1., 0., 0.],
        [0.3, 0.3, 0.3],
        [0.7, 0.1, 0.6],
    ] {
        let back = from_hsv(to_hsv(c));
        assert!(
            (0..3).all(|i| (c[i] - back[i]).abs() < 1e-5),
            "{c:?} {back:?}"
        );
    }
}
