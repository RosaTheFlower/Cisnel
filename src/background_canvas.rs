// SPDX-License-Identifier: GPL-3.0-or-later
//! Área da prévia: mouse, traços, comparação e avisos sobre a foto.
use super::panel::Command;
use super::*;
use crate::icons::Icon;
use crate::shell::{
    command_bar::{command_button, command_icon, divider},
    edit_sections::wide,
};
use crate::theme::{self, t};
use crate::ui::{note, rgb};
use egui::{Button, Color32, CursorIcon, Key, RichText, Sense, Ui};

impl Session {
    pub(super) fn preview(&mut self, ui: &mut Ui, command: &mut Option<Command>) {
        let rect = ui.available_rect_before_wrap();
        let area = t(ui).area;
        let around = [area.r(), area.g(), area.b()];
        if self.photo.is_none() {
            self.empty(ui, rect, command);
            return;
        }
        let photo = self.photo.clone().unwrap();
        let [w, h] = self.size();
        let response = ui.interact(rect, ui.id().with("photo"), Sense::click_and_drag());
        let mut camera = self
            .camera
            .unwrap_or_else(|| Camera::fit(rect, vec2(w as f32, h as f32)));
        let start = camera;
        if let Some(p) = response.hover_pos() {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch * (wheel / 260.).exp();
            if factor != 1. {
                camera.zoom_at(rect, p, factor);
            }
        }
        let space = ui.input(|i| i.key_down(Key::Space));
        let hand = space
            || response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary);
        if hand && response.dragged() {
            camera.center -= response.drag_delta() / camera.zoom;
        }
        let limit = vec2(w as f32, h as f32);
        camera.center = camera.center.clamp(Vec2::ZERO, limit);
        if camera != start {
            self.camera = Some(camera);
        }
        if self.finish.is_none() && !hand {
            self.pointer(ui, rect, camera, &response);
        }
        self.paint(ui, rect, camera, &photo, around);
        self.overlay(ui, rect, camera, &response, hand);
        self.notices(ui, rect, command);
    }
    fn empty(&mut self, ui: &mut Ui, rect: Rect, command: &mut Option<Command>) {
        let card = Rect::from_center_size(rect.center(), vec2(330_f32.min(rect.width()), 226.));
        sheet(ui, card, |ui| {
            ui.vertical_centered(|ui| {
                if self.loading.is_some() {
                    ui.add_space(82.);
                    ui.add(egui::Spinner::new().color(t(ui).primaria));
                    ui.label("Abrindo a imagem…");
                    return;
                }
                ui.add_space(4.);
                let (icon_rect, _) = ui.allocate_exact_size(vec2(72., 72.), Sense::hover());
                let ink = t(ui).primaria;
                crate::icons::paint(ui.painter(), icon_rect.center(), 56., Icon::Person, ink);
                ui.label("Escolha uma foto para tirar o fundo.");
                ui.add_space(2.);
                if ui
                    .add_sized([180., 31.], wide("Escolher imagem…", true))
                    .clicked()
                {
                    *command = Some(Command::Pick);
                }
                note(ui, "Também dá para arrastar o arquivo até aqui.");
                if let Some(e) = &self.error {
                    ui.colored_label(t(ui).erro, e);
                }
            });
        });
    }
    fn mark(&self) -> Option<Mark> {
        match self.tab {
            Tab::Automatic if self.recipe.automatic => Some(self.brush.mark),
            Tab::Brush => Some(if self.brush.mark == Mark::Area {
                Mark::Keep
            } else {
                self.brush.mark
            }),
            _ => None,
        }
    }
    fn radius(&self) -> f32 {
        self.brush.size * self.unit() / 2.
    }
    fn pointer(&mut self, ui: &Ui, rect: Rect, camera: Camera, response: &egui::Response) {
        let [w, h] = self.size();
        let left = egui::PointerButton::Primary;
        let place = response.interact_pointer_pos();
        // A linha da comparação tem preferência quando o clique começa nela.
        if let Some(split) = self.compare {
            let x = rect.min.x + rect.width() * split;
            if response.drag_started_by(left)
                && ui
                    .input(|i| i.pointer.press_origin())
                    .is_some_and(|p| (p.x - x).abs() < 12.)
            {
                self.sliding = true;
            }
            if self.sliding {
                if let Some(p) = place {
                    self.compare = Some(((p.x - rect.min.x) / rect.width()).clamp(0.02, 0.98));
                }
                if !response.dragged_by(left) {
                    self.sliding = false;
                }
                return;
            }
        }
        match self.mark() {
            Some(Mark::Area) => {
                if response.drag_started_by(left)
                    && let Some(p) = ui.input(|i| i.pointer.press_origin())
                {
                    self.area = Some([p, p]);
                }
                if let (Some(area), Some(p)) = (&mut self.area, place) {
                    area[1] = p;
                }
                if response.drag_stopped_by(left)
                    && let Some([a, b]) = self.area.take()
                {
                    let (a, b) = (camera.image(rect, a), camera.image(rect, b));
                    let size = [w as f32, h as f32];
                    let lo: [f32; 2] = std::array::from_fn(|i| a[i].min(b[i]).clamp(0., size[i]));
                    let hi: [f32; 2] = std::array::from_fn(|i| a[i].max(b[i]).clamp(0., size[i]));
                    if hi[0] - lo[0] > 8. && hi[1] - lo[1] > 8. {
                        self.recipe.hints.area = Some([lo[0], lo[1], hi[0], hi[1]]);
                        // Depois da área, o passo natural é corrigir com o pincel.
                        self.brush.mark = Mark::Keep;
                    }
                }
            }
            Some(mark) => {
                let begin = response.drag_started_by(left) || response.clicked_by(left);
                if begin && self.stroke.is_none() {
                    let origin = ui.input(|i| i.pointer.press_origin()).or(place);
                    if let Some(p) = origin {
                        self.stroke = Some(Stroke {
                            points: vec![camera.image(rect, p)],
                            radius: self.radius(),
                            hardness: self.brush.hardness / 100.,
                            keep: mark == Mark::Keep,
                        });
                    }
                }
                if let (Some(s), Some(p)) = (&mut self.stroke, place) {
                    let p = camera.image(rect, p);
                    let last = s.points[s.points.len() - 1];
                    if (p[0] - last[0]).hypot(p[1] - last[1]) > (s.radius * 0.12).max(0.3) {
                        s.points.push(p);
                    }
                }
                if !response.dragged_by(left)
                    && let Some(stroke) = self.stroke.take()
                {
                    self.commit(stroke);
                }
            }
            None => {
                let clicked =
                    response.clicked_by(left) && matches!(self.tab, Tab::Color | Tab::Wand);
                if clicked && let Some(p) = place {
                    let [x, y] = camera.image(rect, p);
                    if x >= 0. && y >= 0. && x < w as f32 && y < h as f32 {
                        self.touch([x as u32, y as u32]);
                    }
                }
            }
        }
    }
    fn commit(&mut self, mut stroke: Stroke) {
        if self.tab == Tab::Automatic {
            // A marca vale para o que se vê, mesmo com o recorte invertido.
            stroke.keep ^= self.recipe.inverted();
            self.recipe.hints.strokes.push(stroke);
        } else {
            self.recipe.edits.push(Edit::Stroke(stroke));
        }
    }
    /// Clique do conta-gotas ou da varinha em um pixel da imagem.
    pub(super) fn touch(&mut self, at: [u32; 2]) {
        let Some(photo) = &self.photo else { return };
        if photo[0].get_pixel(at[0], at[1])[3] == 0 {
            self.error = Some("Aí a imagem já é transparente. Clique em uma parte visível.".into());
            return;
        }
        if self.tab == Tab::Wand {
            let wand = Wand {
                at,
                ..self.wand.clone()
            };
            self.recipe.edits.push(Edit::Wand(wand));
        } else {
            let color = recipe::average(&photo[0], at);
            self.manual = color;
            self.recipe.colors.push(Picked {
                color,
                at: Some(at),
                flip: self.recipe.inverted(),
            });
        }
        self.error = None;
    }
    fn paint(
        &mut self,
        ui: &Ui,
        rect: Rect,
        camera: Camera,
        photo: &Arc<Vec<RgbaImage>>,
        around: Color,
    ) {
        let mut strokes: Vec<Stroke> = Vec::new();
        // Traços feitos depois do último resultado aparecem na hora.
        let ready = self.shown.as_ref().map_or(&[][..], |r| &r.edits);
        if let Some(rest) = self.recipe.edits.strip_prefix(ready) {
            let count = rest
                .iter()
                .take_while(|e| matches!(e, Edit::Stroke(_)))
                .count();
            strokes.extend(rest[..count].iter().filter_map(|e| match e {
                Edit::Stroke(s) => Some(s.clone()),
                _ => None,
            }));
        }
        let mut hints: Vec<Stroke> = vec![];
        if self.tab == Tab::Automatic && self.recipe.automatic {
            let flip = self.recipe.inverted();
            hints.extend(self.recipe.hints.strokes.iter().cloned().map(|mut s| {
                s.keep ^= flip;
                s
            }));
            hints.extend(self.stroke.clone());
        } else {
            strokes.extend(self.stroke.clone());
        }
        let mut density = ui.ctx().pixels_per_point();
        let moving = ui.input(|i| i.pointer.any_down());
        // Em telas enormes, a prévia fica mais simples só durante o arrasto.
        while moving && rect.area() * density * density > 1.6e6 {
            density /= 2.;
        }
        let key = ViewKey {
            version: self.version,
            camera,
            size: rect.size(),
            density,
            backdrop: (self.backdrop, self.backdrop_color, self.recipe.fill),
            compare: self.compare,
            strokes,
            hints,
            around,
        };
        if self.texture.as_ref().is_none_or(|t| t.0 != key) {
            let output = self.output.clone();
            let picture = Scene {
                photo,
                cut: output.as_ref().map_or(&photo[..], |o| &o.cut),
                camera,
                backdrop: self.backdrop,
                color: self.backdrop_color,
                fill: self.recipe.fill,
                compare: self.compare,
                strokes: key.strokes.iter().collect(),
                hints: key.hints.iter().collect(),
                around,
                // As marcas antigas ficam mais fracas para não esconder o resultado.
                tint: if self.stroke.is_some() { 0.5 } else { 0.28 },
            }
            .draw(rect.size(), density);
            match &mut self.texture {
                Some((old, texture)) => {
                    texture.set(picture, egui::TextureOptions::LINEAR);
                    *old = key;
                }
                none => {
                    let options = egui::TextureOptions::LINEAR;
                    *none = Some((
                        key,
                        ui.ctx().load_texture("remover fundo", picture, options),
                    ));
                }
            }
        }
        if let Some((_, texture)) = &self.texture {
            let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
            ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
        }
    }
    fn overlay(&self, ui: &Ui, rect: Rect, camera: Camera, response: &egui::Response, hand: bool) {
        let p = ui.painter_at(rect);
        // Sobre a foto valem preto, branco e as cores das marcas, para aparecer em qualquer imagem.
        let double = |a: egui::Pos2, b: egui::Pos2| {
            p.line_segment(
                [a, b],
                egui::Stroke::new(3_f32, Color32::from_black_alpha(150)),
            );
            p.line_segment([a, b], egui::Stroke::new(1.4_f32, Color32::WHITE));
        };
        let frame = |r: Rect| {
            for (a, b) in [
                (r.left_top(), r.right_top()),
                (r.right_top(), r.right_bottom()),
                (r.right_bottom(), r.left_bottom()),
                (r.left_bottom(), r.left_top()),
            ] {
                double(a, b);
            }
        };
        if let Some([a, b]) = self.area {
            frame(Rect::from_two_pos(a, b));
        } else if let Some([x, y, u, v]) = self.recipe.hints.area
            && self.tab == Tab::Automatic
            && self.recipe.automatic
        {
            frame(Rect::from_min_max(
                camera.screen(rect, [x, y]),
                camera.screen(rect, [u, v]),
            ));
        }
        if let Some(split) = self.compare {
            let x = rect.min.x + rect.width() * split;
            double(pos2(x, rect.min.y), pos2(x, rect.max.y));
            p.circle_filled(
                pos2(x, rect.center().y),
                11.,
                Color32::from_black_alpha(150),
            );
            p.circle_filled(pos2(x, rect.center().y), 9.5, Color32::WHITE);
            for side in [-1., 1.] {
                let c = pos2(x + side * 4., rect.center().y);
                p.line_segment(
                    [c + vec2(-side * 2., -3.5), c + vec2(side * 1.5, 0.)],
                    egui::Stroke::new(1.6_f32, Color32::DARK_GRAY),
                );
                p.line_segment(
                    [c + vec2(-side * 2., 3.5), c + vec2(side * 1.5, 0.)],
                    egui::Stroke::new(1.6_f32, Color32::DARK_GRAY),
                );
            }
            for (label, right) in [("Antes", true), ("Depois", false)] {
                let align = if right {
                    egui::Align2::RIGHT_TOP
                } else {
                    egui::Align2::LEFT_TOP
                };
                let at = pos2(x + if right { -9. } else { 9. }, rect.min.y + 9.);
                let font = egui::FontId::proportional(12.);
                let text = p.layout_no_wrap(label.into(), font, Color32::WHITE);
                let back = align.anchor_size(at, text.size()).expand2(vec2(5., 2.));
                p.rect_filled(back, 4., Color32::from_black_alpha(150));
                p.galley(back.min + vec2(5., 2.), text, Color32::WHITE);
            }
        }
        let Some(pos) = response.hover_pos() else {
            return;
        };
        let split = self.compare.map(|s| rect.min.x + rect.width() * s);
        if self.sliding || split.is_some_and(|x| (pos.x - x).abs() < 12.) {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        } else if hand {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else {
            match self.mark() {
                Some(Mark::Area) => ui.ctx().set_cursor_icon(CursorIcon::Crosshair),
                Some(mark) => {
                    ui.ctx().set_cursor_icon(CursorIcon::None);
                    let r = self.radius() * camera.zoom;
                    let color = if mark == Mark::Keep {
                        Color32::from_rgb(40, 205, 105)
                    } else {
                        Color32::from_rgb(240, 70, 80)
                    };
                    p.circle_stroke(
                        pos,
                        r + 1.2,
                        egui::Stroke::new(1_f32, Color32::from_black_alpha(170)),
                    );
                    p.circle_stroke(pos, r, egui::Stroke::new(1.6_f32, color));
                    p.circle_filled(pos, 1.6, color);
                }
                None if matches!(self.tab, Tab::Color | Tab::Wand) => {
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                }
                None => {}
            }
        }
    }
    fn notices(&mut self, ui: &mut Ui, rect: Rect, command: &mut Option<Command>) {
        let size = |w: f32, h: f32| vec2(w.min(rect.width() - 16.), h);
        let low =
            |s: Vec2| Rect::from_center_size(pos2(rect.center().x, rect.max.y - 10. - s.y / 2.), s);
        if self.finish.is_some() {
            sheet(ui, low(size(230., 42.)), |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(t(ui).primaria));
                    ui.label("Preparando a imagem…");
                });
            });
        } else if let Some(progress) = self.render.as_ref().map(|r| r.watch.progress()) {
            let mut stop = false;
            sheet(ui, low(size(340., 56.)), |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui
                        .allocate_exact_size(vec2(ui.available_width() - 90., 34.), Sense::hover());
                    ui.painter().text(
                        r.left_top() + vec2(2., 9.),
                        egui::Align2::LEFT_CENTER,
                        format!("Calculando o recorte… {:.0}%", progress * 100.),
                        egui::FontId::proportional(12.5),
                        ui.visuals().text_color(),
                    );
                    let track =
                        Rect::from_min_size(r.min + vec2(2., 23.), vec2(r.width() - 4., 5.));
                    let mut done = track;
                    done.set_width(track.width() * progress.clamp(0.02, 1.));
                    ui.painter().rect_filled(track, 2.5, t(ui).borda);
                    ui.painter().rect_filled(done, 2.5, t(ui).primaria);
                    stop = ui.add_sized([84., 31.], wide("Cancelar", true)).clicked();
                });
            });
            if stop {
                self.give_up();
            }
        }
        let high =
            |s: Vec2| Rect::from_min_size(rect.min + vec2((rect.width() - s.x) / 2., 10.), s);
        if self.leaving {
            let mut stay = false;
            sheet(ui, high(size(330., 74.)), |ui| {
                ui.label("Descartar este recorte?");
                ui.horizontal(|ui| {
                    let half = (ui.available_width() - 5.) / 2.;
                    stay = ui.add_sized([half, 31.], wide("Continuar", true)).clicked();
                    if ui.add_sized([half, 31.], wide("Descartar", true)).clicked() {
                        *command = Some(Command::Close);
                    }
                });
            });
            if stay {
                self.leaving = false;
            }
        } else if let Some(error) = self.error.clone() {
            let mut ok = false;
            sheet(ui, high(size(440., 60.)), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    let room = vec2(ui.available_width() - 70., 36.);
                    ui.allocate_ui_with_layout(
                        room,
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(room.x);
                            ui.add(egui::Label::new(RichText::new(&error).size(12.5)).wrap())
                        },
                    );
                    ok = ui.add_sized([58., 31.], wide("OK", true)).clicked();
                });
            });
            if ok {
                self.error = None;
            }
        }
    }
    /// Zoom, fundo da prévia e comparação, na barra de cima.
    pub(super) fn view_bar(&mut self, ui: &mut Ui, rect: Rect) {
        let [w, h] = self.size();
        let on = self.photo.is_some();
        let camera = self
            .camera
            .unwrap_or_else(|| Camera::fit(rect, vec2(w as f32, h as f32)));
        let mut factor = 1.;
        if command_icon(ui, Icon::Plus, "Ampliar", false, on).clicked() {
            factor = 1.25;
        }
        if command_icon(ui, Icon::Minus, "Reduzir", false, on).clicked() {
            factor = 0.8;
        }
        let percent = if on {
            camera.zoom * ui.ctx().pixels_per_point() * 100.
        } else {
            100.
        };
        let text = RichText::new(format!("{percent:.0}%")).size(12.5);
        let tip = "Clique para ver no tamanho real. A roda do mouse aproxima e o botão direito move a foto.";
        let button = Button::new(text).frame(false).min_size(vec2(46., 32.));
        let real = ui.add_enabled(on, button);
        if real.on_hover_text(tip).clicked() {
            let zoom = 1. / ui.ctx().pixels_per_point();
            self.camera = Some(Camera { zoom, ..camera });
        }
        if command_icon(ui, Icon::Fit, "Enquadrar a imagem", false, on).clicked() {
            self.camera = None;
        }
        if factor != 1. {
            let mut next = camera;
            next.zoom_at(rect, rect.center(), factor);
            next.center = next.center.clamp(Vec2::ZERO, vec2(w as f32, h as f32));
            self.camera = Some(next);
        }
        divider(ui);
        ui.add_space(4.);
        for (kind, tip) in Backdrop::ALL {
            let (r, res) = ui.allocate_exact_size(vec2(26., 26.), Sense::click());
            let box_ = r.shrink(4.);
            let p = ui.painter();
            // Amostras do que vai atrás da figura: cores da prévia, não do tema.
            match kind {
                Backdrop::Checker => {
                    for i in 0..4 {
                        for k in 0..4 {
                            let size = box_.size() / 4.;
                            let min = box_.min + vec2(i as f32 * size.x, k as f32 * size.y);
                            let g = if (i + k) % 2 == 0 { 255 } else { 180 };
                            p.rect_filled(
                                Rect::from_min_size(min, size),
                                0.,
                                Color32::from_gray(g),
                            );
                        }
                    }
                }
                Backdrop::White => _ = p.rect_filled(box_, 2., Color32::WHITE),
                Backdrop::Black => _ = p.rect_filled(box_, 2., Color32::BLACK),
                Backdrop::Custom => _ = p.rect_filled(box_, 2., rgb(self.backdrop_color)),
                Backdrop::Ghost => {
                    p.rect_filled(box_, 2., Color32::from_gray(225));
                    p.circle_filled(box_.center(), 5.5, Color32::from_gray(185));
                    p.circle_filled(box_.center() + vec2(0., 2.), 3., theme::SELECAO);
                }
                Backdrop::Mask => {
                    p.rect_filled(box_, 2., Color32::BLACK);
                    p.circle_filled(box_.center(), 5., Color32::WHITE);
                }
            }
            let line = if self.backdrop == kind {
                egui::Stroke::new(2_f32, t(ui).primaria)
            } else {
                egui::Stroke::new(1_f32, t(ui).borda_forte)
            };
            p.rect_stroke(r.shrink(3.), 3., line, egui::StrokeKind::Middle);
            crate::help::info(&res, || {
                let on = self.backdrop == kind;
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, tip)
            });
            let res = res.on_hover_text(format!("Ver sobre: {tip}"));
            // Segundo clique na cor abre a paleta.
            let menu = ui.id().with("cor da prévia");
            if res.clicked() {
                if kind == Backdrop::Custom {
                    ui.memory_mut(|m| m.toggle_popup(menu));
                }
                self.backdrop = kind;
            }
            if kind == Backdrop::Custom {
                egui::popup_below_widget(
                    ui,
                    menu,
                    &res,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        crate::shell::chrome(ui);
                        ui.set_min_width(180.);
                        let [r, g, b] = self.backdrop_color;
                        let mut color = [r, g, b, 255];
                        if crate::shell::color_picker::body(ui, &mut color, false) {
                            self.backdrop_color = [color[0], color[1], color[2]];
                        }
                    },
                );
            }
        }
        ui.add_space(4.);
        divider(ui);
        let split = self.compare.is_some();
        let tip = "Antes e depois: arraste a linha para comparar com a foto original";
        if command_button(ui, tip, split, on, compare).clicked() {
            self.compare = if split { None } else { Some(0.5) };
        }
    }
}
/// Cartão sobre a área da foto.
fn sheet(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    let c = t(ui);
    let shadow = ui.visuals().popup_shadow;
    ui.painter().add(shadow.as_shape(rect, theme::RAIO_JANELA));
    ui.painter().rect(
        rect,
        theme::RAIO_JANELA,
        c.painel,
        egui::Stroke::new(1_f32, c.borda),
        egui::StrokeKind::Inside,
    );
    // Clique no cartão não vira risco na foto.
    ui.interact(rect, ui.id().with("cartão"), Sense::click_and_drag());
    let inner = egui::UiBuilder::new().max_rect(rect.shrink2(vec2(10., 8.)));
    ui.allocate_new_ui(inner, add);
}
fn compare(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let line = egui::Stroke::new(1.5_f32, ink);
    let r = Rect::from_center_size(c, vec2(19., 16.));
    p.rect_stroke(r, 2., line, egui::StrokeKind::Middle);
    p.rect_filled(Rect::from_min_max(r.min, pos2(c.x, r.max.y)), 2., ink);
    p.vline(c.x, r.min.y - 3.5..=r.max.y + 3.5, line);
}
