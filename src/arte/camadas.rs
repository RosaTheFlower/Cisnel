// SPDX-License-Identifier: GPL-3.0-or-later
//! Painel de camadas: lista, grupos, misturas e efeitos. Fica preso ao lado ou em janela solta.
use super::blend::{self, Blend};
use super::effects::{self, Class, Effect, SPECS, spec};
use super::pixels::Area;
use super::{Art, Drop, Layer};
use crate::App;
use crate::icons::{self, Icon};
use crate::shell::edit_sections::{icon_tile, tabs, title};
use crate::theme::{self, t};
use crate::ui::{Check, note};
use eframe::egui::{
    self, Color32, FontId, Frame, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::hash::{Hash, Hasher};

const ROW: f32 = 36.;
const KEY: Vec2 = vec2(26., 26.);

impl App {
    /// Cor e camadas à direita.
    pub(super) fn studio_side(&mut self, ctx: &egui::Context) {
        let wide = ctx.screen_rect().width();
        let base = if wide < 1000. { 232. } else { 276. };
        egui::SidePanel::right("arte.painel")
            .default_width(base)
            .width_range(220_f32.min(base)..=(wide * 0.4).clamp(240., 420.))
            .resizable(true)
            .frame(Frame::new().fill(theme::faixa()).inner_margin(10))
            .show(ctx, |ui| {
                crate::ui::marca(ui, "painel do avançado", ui.max_rect());
                crate::shell::chrome(ui);
                if self.settings.layers_loose {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        self.arte.picker(ui, 150.);
                        theme::follow_focus(ui);
                    });
                    return;
                }
                // Em janela baixa os dois não cabem juntos.
                let low = ui.available_height() < 640.;
                if low {
                    let list = [(Icon::Fill, "Cor"), (Icon::Layers, "Camadas")];
                    tabs(ui, &mut self.arte.shown, &list);
                }
                if !low || self.arte.shown == 0 {
                    self.arte.picker(ui, if low { 96. } else { 118. });
                }
                if !low {
                    ui.add_space(4.);
                    ui.separator();
                }
                if !low || self.arte.shown == 1 {
                    self.layers_panel(ui);
                }
            });
    }
    pub(super) fn layers_window(&mut self, ctx: &egui::Context) {
        if !self.settings.layers_loose {
            return;
        }
        let screen = ctx.screen_rect();
        let tall = (screen.height() - 220.).clamp(180., 560.);
        // Solta perto de uma borda, a janela encaixa nela no quadro seguinte.
        let key = egui::Id::new("camadas na borda");
        let put = ctx.data_mut(|d| d.remove_temp::<egui::Pos2>(key));
        let mut window = egui::Window::new("Camadas do Avançado");
        if let Some(at) = put {
            window = window.current_pos(at);
        }
        let shown = window
            .title_bar(false)
            .default_pos(pos2(screen.right() - 640., 130.))
            .default_size(vec2(290., tall))
            .min_width(230.)
            .show(ctx, |ui| {
                crate::shell::chrome(ui);
                ui.set_min_height(tall.min(260.));
                self.layers_panel(ui);
            });
        if let Some(r) = shown.map(|w| w.response.rect)
            && self.settings.panel_magnet.unwrap_or(true)
            && !ctx.input(|i| i.pointer.any_down())
        {
            let near = crate::shell::inspector::magnet(ctx.available_rect(), r);
            if near.min.distance(r.min) > 0.5 {
                ctx.data_mut(|d| d.insert_temp(key, near.min));
                ctx.request_repaint();
            }
        }
    }
    fn layers_panel(&mut self, ui: &mut Ui) {
        let art = self.art_now();
        let Some(l) = art.get(art.active).or(art.layers.last()).cloned() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Camadas").font(theme::titulo(14.)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let loose = self.settings.layers_loose;
                let (icon, tip) = if loose {
                    (Icon::Dock, "Prender ao lado")
                } else {
                    (Icon::Float, "Soltar em uma janela")
                };
                if icon_tile(ui, icon, tip, true, false, KEY) {
                    self.settings.layers_loose = !loose;
                }
            });
        });
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 92.).max(80.);
            egui::ComboBox::from_id_salt("mistura")
                .width(width)
                .truncate()
                .selected_text(l.blend.name())
                .show_ui(ui, |ui| {
                    for (mode, name, line) in blend::ALL {
                        if mode == Blend::Through && !l.group {
                            continue;
                        }
                        if line {
                            ui.separator();
                        }
                        if ui.selectable_label(l.blend == mode, name).clicked() {
                            self.try_art(|a| {
                                a.painted(l.id)?;
                                a.look(l.id, |l| l.blend = mode);
                                Ok(())
                            });
                        }
                    }
                })
                .response
                .on_hover_text("Como a camada se mistura com as de baixo");
            let mut v = l.opacity;
            let drag = egui::DragValue::new(&mut v)
                .range(0..=100)
                .suffix(" %")
                .speed(0.5);
            if ui
                .add_sized([84., 24.], drag)
                .on_hover_text("Opacidade")
                .changed()
            {
                self.look(l.id, |l| l.opacity = v);
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            for (icon, tip, on, act) in [
                (Icon::Lock, "Travar a camada", l.locked, 0),
                (Icon::Solid, "Pintar só onde já há pintura", l.keep_alpha, 1),
                (Icon::Clip, "Prender à camada de baixo", l.clip, 2),
                (
                    Icon::Mask,
                    "Máscara • com seleção, mostra só ela",
                    l.mask.is_some(),
                    3,
                ),
            ] {
                let usable = match act {
                    1 => !l.group && !l.adjust && l.object.is_none(),
                    2 | 3 => l.object.is_none(),
                    _ => true,
                };
                if icon_tile(ui, icon, tip, usable, on, KEY) {
                    match act {
                        0 => self.look(l.id, |l| l.locked = !l.locked),
                        1 => self.look(l.id, |l| l.keep_alpha = !l.keep_alpha),
                        2 => self.try_art(|a| {
                            a.painted(l.id)?;
                            a.look(l.id, |l| l.clip = !l.clip);
                            Ok(())
                        }),
                        _ => self.add_mask(),
                    }
                }
            }
            let mut v = l.fill;
            let drag = egui::DragValue::new(&mut v)
                .range(0..=100)
                .suffix(" %")
                .speed(0.5);
            let size = vec2(ui.available_width().min(84.), 24.);
            if ui
                .add_sized(size, drag)
                .on_hover_text("Opacidade só da pintura. Os efeitos continuam.")
                .changed()
            {
                self.look(l.id, |l| l.fill = v);
            }
        });
        egui::TopBottomPanel::bottom("arte.ações")
            .frame(Frame::new().inner_margin(egui::Margin {
                top: 6,
                ..Default::default()
            }))
            .show_separator_line(false)
            .show_inside(ui, |ui| self.layer_actions(ui, &l));
        egui::ScrollArea::vertical()
            .id_salt("lista de camadas")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                self.layer_list(ui, &art);
                if !l.effects.is_empty() {
                    self.effect_list(ui, &l);
                }
                theme::follow_focus(ui);
            });
    }
    /// Muda algo da camada, com desfazer. Um arraste inteiro vale um passo.
    pub(super) fn look(&mut self, id: u32, f: impl FnOnce(&mut Layer)) {
        self.edit_art(|a| {
            if let Some(l) = a.get_mut(id) {
                f(l);
            }
        });
    }
    fn layer_list(&mut self, ui: &mut Ui, art: &Art) {
        let mut rows = vec![];
        fn walk(
            art: &Art,
            parent: u32,
            depth: usize,
            folded: &std::collections::HashSet<u32>,
            out: &mut Vec<(u32, usize)>,
        ) {
            for l in art.children(parent).rev() {
                out.push((l.id, depth));
                if l.group && !folded.contains(&l.id) {
                    walk(art, l.id, depth + 1, folded, out);
                }
            }
        }
        walk(art, 0, 0, &self.arte.folded, &mut rows);
        let mut places = vec![];
        for (id, depth) in rows {
            if let Some(l) = art.get(id) {
                let r = self.layer_row(ui, art, l, depth);
                places.push((id, r, l.group));
            }
        }
        // Arrastar uma linha muda a camada de lugar.
        let Some(id) = self.arte.drag else {
            return;
        };
        let (pointer, down) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_down()));
        let mut to = None;
        if let Some(p) = pointer {
            for &(other, r, group) in &places {
                if !r.y_range().contains(p.y) {
                    continue;
                }
                let part = (p.y - r.top()) / r.height();
                to = Some(match part {
                    v if group && (0.3..0.75).contains(&v) => (Drop::Into(other), r),
                    v if v < 0.5 => (Drop::Above(other), r),
                    _ => (Drop::Below(other), r),
                });
            }
            // Abaixo da última vai para o fundo.
            if to.is_none()
                && let Some(&(_, r, _)) = places.last()
                && p.y > r.bottom()
                && let Some(low) = art.children(0).next()
            {
                to = Some((Drop::Below(low.id), r));
            }
        }
        if let Some((drop, r)) = to {
            let c = t(ui);
            let line = Stroke::new(2.5_f32, c.primaria);
            match drop {
                Drop::Into(_) => {
                    ui.painter()
                        .rect_stroke(r, theme::RAIO - 3, line, StrokeKind::Inside);
                }
                Drop::Above(_) => _ = ui.painter().hline(r.x_range(), r.top(), line),
                Drop::Below(_) => _ = ui.painter().hline(r.x_range(), r.bottom(), line),
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if !down {
            self.arte.drag = None;
            if let Some((drop, _)) = to {
                // Várias escolhidas vão juntas e guardam a ordem entre elas.
                let mut ids = self.chosen_layers();
                if !ids.contains(&id) {
                    ids = vec![id];
                }
                let order: Vec<u32> = art
                    .layers
                    .iter()
                    .map(|l| l.id)
                    .filter(|i| ids.contains(i))
                    .collect();
                let mut trial = art.clone();
                let mut moved = false;
                let up: Vec<u32> = if matches!(drop, Drop::Above(_)) {
                    order.into_iter().rev().collect()
                } else {
                    order
                };
                for id in up {
                    moved |= trial.relocate(id, drop);
                }
                if moved {
                    self.edit_art(|a| *a = trial);
                }
            }
        }
    }
    fn layer_row(&mut self, ui: &mut Ui, art: &Art, l: &Layer, depth: usize) -> Rect {
        let c = t(ui);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let id = ui.id().with(("camada", l.id));
        let on = l.id == art.active;
        let picked = on || self.arte.picks.contains(&l.id);
        // A linha fica por baixo do olho e da seta, que ganham o clique deles.
        let body = Rect::from_min_max(r.min + vec2(30., 0.), r.max);
        let res = ui.interact(body, id, Sense::click_and_drag());
        crate::help::info(&res, || {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, &l.name)
        });
        let hot = crate::motion::fade(ui.ctx(), id, res.hovered());
        let fill = if on {
            c.tinta_ativa
        } else if picked {
            c.tinta_ativa.gamma_multiply(0.55)
        } else {
            c.elevado.gamma_multiply(hot)
        };
        let p = ui.painter().clone();
        p.rect_filled(r, theme::RAIO - 3, fill);
        let gone = art.is_hidden(l.id);
        let eye = Rect::from_center_size(pos2(r.left() + 15., r.center().y), KEY);
        let look = ui.interact(eye, id.with("olho"), Sense::click());
        let tip = if l.hidden { "Mostrar" } else { "Ocultar" };
        crate::help::info(&look, || {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip)
        });
        let icon = if l.hidden { Icon::EyeOff } else { Icon::Eye };
        let ink = if gone { c.apoio } else { c.tinta };
        icons::paint(&p, eye.center(), 18., icon, ink);
        if look.on_hover_text(tip).clicked() {
            self.look(l.id, |l| l.hidden = !l.hidden);
        }
        let mut x = r.left() + 32. + 12. * depth.min(6) as f32;
        if l.clip {
            icons::paint(&p, pos2(x + 7., r.center().y), 14., Icon::Down, c.apoio);
            x += 16.;
        }
        let pic = Rect::from_min_size(pos2(x, r.top() + 4.), Vec2::splat(ROW - 8.));
        let ink = if gone {
            c.apoio
        } else if on {
            c.ativo
        } else {
            c.tinta
        };
        if l.group {
            let open = !self.arte.folded.contains(&l.id);
            let fold = ui.interact(pic, id.with("seta"), Sense::click());
            let tip = if open {
                "Recolher o grupo"
            } else {
                "Abrir o grupo"
            };
            crate::help::info(&fold, || {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip)
            });
            theme::arrow(
                &p,
                pos2(pic.left() + 5., pic.center().y),
                f32::from(u8::from(open)),
                ink,
            );
            icons::paint(&p, pic.center() + vec2(4., 0.), 18., Icon::Folder, ink);
            if fold.on_hover_text(tip).clicked() && !self.arte.folded.remove(&l.id) {
                self.arte.folded.insert(l.id);
            }
        } else {
            if l.adjust {
                p.rect_filled(pic, 0., c.elevado);
                icons::paint(&p, pic.center(), 18., Icon::Adjust, ink);
            } else {
                self.thumb(ui, l, pic);
            }
            let edge = if on && !self.arte.on_mask {
                c.primaria
            } else {
                c.contorno
            };
            p.rect_stroke(pic, 0., Stroke::new(1_f32, edge), StrokeKind::Outside);
        }
        x = pic.right() + 6.;
        if let Some(m) = &l.mask {
            let spot = Rect::from_min_size(pos2(x, pic.top()), pic.size());
            let hit = ui.interact(spot, id.with("máscara"), Sense::click());
            let tip = "Clique para pintar na máscara • Shift liga e desliga";
            crate::help::info(&hit, || {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Máscara")
            });
            p.rect_filled(spot, 0., Color32::from_gray(if m.on { 40 } else { 120 }));
            icons::paint(&p, spot.center(), 18., Icon::Mask, Color32::WHITE);
            let edge = if on && self.arte.on_mask {
                c.primaria
            } else {
                c.contorno
            };
            p.rect_stroke(spot, 0., Stroke::new(1.5_f32, edge), StrokeKind::Outside);
            if hit.on_hover_text(tip).clicked() {
                if ui.input(|i| i.modifiers.shift) {
                    self.look(l.id, |l| {
                        if let Some(m) = &mut l.mask {
                            m.on = !m.on;
                        }
                    });
                } else {
                    self.use_layer(l.id);
                    self.arte.on_mask = true;
                }
            }
            x = spot.right() + 6.;
        }
        let mut right = r.right() - 6.;
        for (on, icon) in [
            (l.locked, Icon::Lock),
            (
                l.live_effects().next().is_some() && !l.adjust,
                Icon::Effects,
            ),
            (l.object.is_some(), Icon::Nodes),
        ] {
            if on {
                icons::paint(&p, pos2(right - 8., r.center().y), 15., icon, c.apoio);
                right -= 19.;
            }
        }
        if let Some((_, text)) = self.arte.rename.as_mut().filter(|(i, _)| *i == l.id) {
            let place = Rect::from_min_max(pos2(x, r.top() + 6.), pos2(right, r.bottom() - 6.));
            let field = egui::TextEdit::singleline(text).char_limit(80);
            let edit = ui.put(place, field.id(id.with("nome")));
            if !edit.has_focus() && !edit.lost_focus() {
                edit.request_focus();
            }
            if edit.lost_focus() {
                let name = text.trim().to_owned();
                self.arte.rename = None;
                let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if !name.is_empty() && !cancelled && name != l.name {
                    self.look(l.id, |l| l.name = name);
                }
            }
            return r;
        }
        let extra = match (l.blend, l.opacity) {
            (Blend::Normal | Blend::Through, 100) => String::new(),
            (Blend::Normal | Blend::Through, o) => format!("{o}%"),
            (b, 100) => b.name().into(),
            (b, o) => format!("{} {o}%", b.name()),
        };
        let line = |text: String, size: f32, ink: Color32| {
            let font = FontId::proportional(size);
            let mut job = egui::text::LayoutJob::simple_singleline(text, font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width((right - x).max(10.));
            p.layout_job(job)
        };
        let name = line(l.name.clone(), 13., ink);
        let up = if extra.is_empty() { 0. } else { 7. };
        p.galley(pos2(x, r.center().y - name.size().y / 2. - up), name, ink);
        if !extra.is_empty() {
            p.galley(
                pos2(x, r.center().y + 1.),
                line(extra, 11., c.apoio),
                c.apoio,
            );
        }
        if res.drag_started() {
            self.arte.drag = Some(l.id);
        }
        if res.double_clicked() {
            self.arte.rename = Some((l.id, l.name.clone()));
        } else if res.clicked() {
            let m = ui.input(|i| i.modifiers);
            if m.ctrl || m.command || m.shift {
                if !self.arte.picks.contains(&art.active) {
                    self.arte.picks.push(art.active);
                }
                if !self.arte.picks.contains(&l.id) {
                    self.arte.picks.push(l.id);
                } else if l.id != art.active {
                    self.arte.picks.retain(|i| *i != l.id);
                }
            } else {
                self.arte.picks.clear();
                self.use_layer(l.id);
                self.arte.on_mask = false;
            }
        }
        if res.secondary_clicked() && !picked {
            self.arte.picks.clear();
            self.use_layer(l.id);
        }
        res.context_menu(|ui| self.layer_menu(ui, l));
        r
    }
    fn layer_menu(&mut self, ui: &mut Ui, l: &Layer) {
        ui.set_min_width(230.);
        let hit = |ui: &mut Ui, name: &str, keys: &str| {
            let yes = ui
                .add(egui::Button::new(name).shortcut_text(crate::keys::shown(keys)))
                .clicked();
            if yes {
                ui.close_menu();
            }
            yes
        };
        if hit(ui, "Renomear", "Clique duplo") {
            self.arte.rename = Some((l.id, l.name.clone()));
        }
        if hit(ui, "Duplicar", "Ctrl+J") {
            self.edit_art(|a| a.duplicate(l.id));
        }
        if hit(ui, "Agrupar", "Ctrl+G") {
            self.studio_command(8);
        }
        if l.group && hit(ui, "Separar o grupo", "Ctrl+Shift+G") {
            self.studio_command(9);
        }
        if hit(ui, "Subir", "") {
            self.edit_art(|a| a.nudge(l.id, true));
        }
        if hit(ui, "Descer", "") {
            self.edit_art(|a| a.nudge(l.id, false));
        }
        let many = self.arte.picks.len() > 1;
        let name = if many || l.group {
            "Juntar em uma só"
        } else {
            "Juntar com a de baixo"
        };
        if hit(ui, name, "Ctrl+E") {
            self.merge_layers();
        }
        if !l.effects.is_empty() && !l.group && hit(ui, "Fixar os efeitos na pintura", "") {
            self.bake();
        }
        ui.separator();
        self.turn_rows(ui);
        ui.separator();
        if hit(ui, "Excluir", "") {
            self.remove_layers();
        }
    }
    fn layer_actions(&mut self, ui: &mut Ui, l: &Layer) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            let key = vec2(((ui.available_width() - 14.) / 8.).min(30.), 28.);
            if icon_tile(
                ui,
                Icon::Plus,
                "Camada nova • Ctrl+Shift+N",
                true,
                false,
                key,
            ) {
                self.new_layer();
            }
            if icon_tile(ui, Icon::Folder, "Agrupar • Ctrl+G", true, false, key) {
                self.studio_command(8);
            }
            if icon_tile(
                ui,
                Icon::Photo,
                "Abrir imagem como camada…",
                true,
                false,
                key,
            ) && let Some(p) = rfd::FileDialog::new()
                .add_filter(
                    "Imagens",
                    &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"],
                )
                .pick_file()
            {
                self.run(|a| a.picture_file(&p));
            }
            if icon_tile(ui, Icon::Duplicate, "Duplicar • Ctrl+J", true, false, key) {
                self.copy_layer();
            }
            let popup = ui.id().with("efeitos novos");
            let key = Vec2::splat(key.min_elem());
            let (r, res) = ui.allocate_exact_size(key, Sense::click());
            crate::help::info(&res, || {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Acrescentar efeito")
            });
            let c = t(ui);
            let edge = Stroke::new(1_f32, c.borda);
            ui.painter()
                .rect(r, theme::RAIO, c.elevado, edge, StrokeKind::Inside);
            let ink = theme::face(ui, r, false, res.hovered(), true);
            icons::paint(ui.painter(), r.center(), 20., Icon::Effects, ink);
            if res.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup));
            }
            egui::popup_above_or_below_widget(
                ui,
                popup,
                &res,
                egui::AboveOrBelow::Above,
                egui::PopupCloseBehavior::CloseOnClick,
                |ui| {
                    ui.set_min_width(230.);
                    egui::ScrollArea::vertical()
                        .max_height(360.)
                        .show(ui, |ui| {
                            // Primeiro os que enfeitam, depois filtros e cores.
                            for (class, name) in [
                                (Class::Style, "Enfeites"),
                                (Class::Filter, "Filtros"),
                                (Class::Tone, "Cor"),
                            ] {
                                // Camada de ajuste só muda cor.
                                if l.adjust && class != Class::Tone {
                                    continue;
                                }
                                note(ui, name);
                                for s in SPECS.iter().filter(|s| effects::class(s.kind) == class) {
                                    if ui.button(s.name).on_hover_text(s.hint).clicked() {
                                        self.try_art(|a| {
                                            a.painted(l.id)?;
                                            a.look(l.id, |l| l.effects.push(Effect::new(s.kind)));
                                            Ok(())
                                        });
                                    }
                                }
                            }
                        });
                },
            );
            res.on_hover_text("Acrescentar efeito à camada ou ao grupo");
            if icon_tile(ui, Icon::MergeDown, "Juntar • Ctrl+E", true, false, key) {
                self.merge_layers();
            }
            let paper = self.arte.papers;
            if icon_tile(
                ui,
                Icon::Sheet,
                "Mostrar o papel no lugar do xadrez",
                true,
                paper,
                key,
            ) {
                self.arte.papers = !paper;
            }
            if icon_tile(ui, Icon::Delete, "Excluir", true, false, key) {
                self.remove_layers();
            }
        });
    }
    fn effect_list(&mut self, ui: &mut Ui, l: &Layer) {
        ui.add_space(6.);
        let head = if l.adjust {
            l.name.clone()
        } else {
            format!("Efeitos de {}", l.name)
        };
        title(ui, &head);
        let mut list = l.effects.clone();
        let mut gone = None;
        for (i, e) in list.iter_mut().enumerate() {
            let s = spec(e.kind);
            ui.push_id(("efeito", l.id, i), |ui| {
                ui.horizontal(|ui| {
                    let wide = ui.available_width() - 30.;
                    ui.allocate_ui(vec2(wide, 26.), |ui| {
                        ui.set_min_width(wide);
                        ui.check(&mut e.on, s.name).on_hover_text(s.hint);
                    });
                    if icon_tile(
                        ui,
                        Icon::Close,
                        "Tirar o efeito",
                        true,
                        false,
                        vec2(24., 24.),
                    ) {
                        gone = Some(i);
                    }
                });
                if !e.on {
                    return;
                }
                super::trial::effect_fields(ui, e);
            });
        }
        if let Some(i) = gone {
            list.remove(i);
        }
        if list != l.effects {
            self.look(l.id, |l| l.effects = list);
        }
        note(
            ui,
            if l.adjust {
                "Muda a cor do que está embaixo, sem mexer na pintura."
            } else {
                "Os efeitos acompanham a camada e não mudam a pintura."
            },
        );
    }
    /// Miniatura da camada inteira, com a proporção da prancheta.
    fn thumb(&mut self, ui: &Ui, l: &Layer, r: Rect) {
        const SIDE: i32 = 40;
        let canvas = self.canvas_size();
        let mut h = std::hash::DefaultHasher::new();
        l.offset.hash(&mut h);
        canvas.hash(&mut h);
        for (k, t) in l.pixels.tiles() {
            k.hash(&mut h);
            std::sync::Arc::as_ptr(t).hash(&mut h);
        }
        let mark = h.finish();
        if self.arte.thumbs.get(&l.id).is_none_or(|(m, _)| *m != mark) {
            let step = f64::from(canvas[0].max(canvas[1])) / f64::from(SIDE);
            let left = (f64::from(canvas[0]) - step * f64::from(SIDE)) / 2.;
            let top = (f64::from(canvas[1]) - step * f64::from(SIDE)) / 2.;
            let page = Area::new(0, 0, canvas[0], canvas[1]);
            let mut img = egui::ColorImage::new([SIDE as usize; 2], Color32::TRANSPARENT);
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let q = [
                        (left + (f64::from(x) + 0.5) * step) as i32,
                        (top + (f64::from(y) + 0.5) * step) as i32,
                    ];
                    if page.has(q[0], q[1]) {
                        let c = l.pixels.get(q[0] - l.offset[0], q[1] - l.offset[1]);
                        img[(x as usize, y as usize)] = super::color::rgba(c);
                    }
                }
            }
            let look = egui::TextureOptions::LINEAR;
            let tex = ui.ctx().load_texture("miniatura da camada", img, look);
            self.arte.thumbs.insert(l.id, (mark, tex));
        }
        super::color::checks(ui.painter(), r, 7.);
        if let Some((_, tex)) = self.arte.thumbs.get(&l.id) {
            let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
            ui.painter().image(tex.id(), r, uv, Color32::WHITE);
        }
    }
}
