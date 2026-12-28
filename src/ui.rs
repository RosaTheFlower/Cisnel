// SPDX-License-Identifier: GPL-3.0-or-later
#[path = "design_tools.rs"]
mod design_tools;
use super::*;
use crate::icons::Icon;
use crate::motion;
use crate::shell::edit_sections::{bar, entry, icon_tile, push, share};
pub use crate::theme::style;
use crate::theme::{t, titulo};
use egui::{Button, Color32, Frame, Key, RichText, Sense, Stroke, Ui, vec2};
pub fn rgb([r, g, b]: Color) -> Color32 {
    Color32::from_rgb(r, g, b)
}
/// "1 peça" ou "3 peças".
pub(crate) fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
/// Botão que mostra se está escolhido, com o texto na cor que contrasta.
pub(crate) fn option(ui: &Ui, text: impl Into<RichText>, on: bool) -> Button<'static> {
    let mut text = text.into();
    if on {
        text = text.color(t(ui).ativo);
    }
    // O egui deixa reto o canto do botão escolhido.
    Button::new(text)
        .selected(on)
        .corner_radius(crate::theme::RAIO)
}
/// Caixa de marcar do programa, no lugar da do egui.
pub(crate) trait Check {
    fn check(&mut self, on: &mut bool, text: impl Into<String>) -> egui::Response;
}
impl Check for Ui {
    fn check(&mut self, on: &mut bool, text: impl Into<String>) -> egui::Response {
        const BOX: f32 = 18.;
        const GAP: f32 = 7.;
        let text = text.into();
        let wide = (self.available_width() - BOX - GAP).max(40.);
        let wrap = match self.wrap_mode() {
            egui::TextWrapMode::Extend => f32::INFINITY,
            _ => wide,
        };
        let font = egui::TextStyle::Button.resolve(self.style());
        let c = t(self);
        let text_ink = c.tinta;
        let galley = self.painter().layout(text.clone(), font, text_ink, wrap);
        let gap = if text.is_empty() { 0. } else { GAP };
        let height = galley.size().y.max(BOX).max(self.spacing().interact_size.y);
        let size = vec2(BOX + gap + galley.size().x, height);
        let (r, mut res) = self.allocate_exact_size(size, Sense::click());
        if res.clicked() {
            *on = !*on;
            res.mark_changed();
        }
        crate::help::info(&res, || {
            let kind = egui::WidgetType::Checkbox;
            egui::WidgetInfo::selected(kind, self.is_enabled(), *on, &text)
        });
        let k = motion::fade(self.ctx(), res.id.with("marca"), *on);
        let hot = motion::fade(self.ctx(), res.id.with("ponteiro"), res.hovered());
        let center = egui::pos2(r.left() + BOX / 2., r.center().y);
        let square = egui::Rect::from_center_size(center, vec2(BOX, BOX));
        let edge = c.borda_forte.lerp_to_gamma(c.primaria, hot.max(k));
        let p = self.painter();
        p.rect(
            square,
            6.,
            c.elevado.lerp_to_gamma(c.tinta_ativa, hot),
            Stroke::new(1.5_f32, edge),
            egui::StrokeKind::Inside,
        );
        if k > 0. {
            p.rect_filled(
                square.shrink((1. - k) * BOX / 2.),
                6. * k,
                c.primaria.gamma_multiply(k),
            );
            let point = |x: f32, y: f32| center + vec2(x, y) * k;
            p.line(
                vec![point(-4.2, 0.2), point(-1.2, 3.2), point(4.4, -3.2)],
                Stroke::new(2_f32, c.sobre_primaria.gamma_multiply(k)),
            );
        }
        let at = egui::pos2(square.right() + gap, r.center().y - galley.size().y / 2.);
        p.galley(at, galley, text_ink);
        res
    }
}
/// Bolinha de cor antes de um texto. É desenho: nem toda letra tem o sinal.
pub(crate) fn dot(ui: &mut Ui, color: Color) {
    let (r, _) = ui.allocate_exact_size(vec2(14., 18.), Sense::hover());
    let line = Stroke::new(1_f32, t(ui).borda_forte);
    ui.painter().circle(r.center(), 5., rgb(color), line);
}
/// Nos testes, grava onde um controle foi desenhado. No programa não faz nada.
#[cfg_attr(not(test), allow(unused_variables))]
pub(crate) fn marca(ui: &Ui, nome: &str, r: egui::Rect) {
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new(("marca", nome)), r));
}
#[cfg(test)]
pub(crate) fn marcado(ctx: &egui::Context, nome: &str) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp(egui::Id::new(("marca", nome))))
}
pub(crate) fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(5.);
    ui.label(RichText::new(title).font(titulo(14.)));
    ui.add_space(2.);
}
pub(crate) fn note(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(12.).color(t(ui).apoio));
}
/// Campo com o nome na frente. Em coluna, ocupa a linha e o que está entre parênteses vira unidade.
pub(crate) fn num(ui: &mut Ui, label: &str, v: &mut f64, min: f64, max: f64) -> bool {
    if !ui.layout().is_horizontal() {
        let (name, unit) = label
            .strip_suffix(')')
            .and_then(|l| l.rsplit_once(" ("))
            .unwrap_or((label, ""));
        return entry(ui, name, v, min..=max, unit, 2);
    }
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::DragValue::new(v)
                .speed(0.2)
                .range(min..=max)
                .max_decimals(2),
        )
    })
    .inner
    .changed()
}
/// Botão da ação principal. Em coluna, ocupa a linha inteira.
pub(crate) fn primary(ui: &mut Ui, s: &str) -> bool {
    let c = t(ui);
    let button = Button::new(RichText::new(s).font(titulo(13.)).color(c.sobre_primaria))
        .fill(c.primaria)
        .stroke(Stroke::NONE);
    if ui.layout().is_horizontal() {
        ui.add(button.min_size(vec2(0., 34.))).clicked()
    } else {
        let size = vec2(ui.available_width(), 34.);
        ui.add_sized(size, button).clicked()
    }
}
/// Botão pequeno das linhas de Camadas.
const KEY: egui::Vec2 = vec2(24., 24.);
/// Nome de camada, grupo ou peça, encostado à esquerda.
pub(crate) fn name_row(ui: &mut Ui, width: f32, button: Button) -> egui::Response {
    let layout = egui::Layout::top_down_justified(egui::Align::LEFT);
    ui.allocate_ui_with_layout(vec2(width, 26.), layout, |ui| {
        ui.add(button.min_size(vec2(width, 26.)))
    })
    .inner
}
fn eye(ui: &mut Ui, hidden: bool, show: &str, hide: &str) -> bool {
    let (icon, tip) = if hidden {
        (Icon::EyeOff, show)
    } else {
        (Icon::Eye, hide)
    };
    icon_tile(ui, icon, tip, true, hidden, KEY)
}
fn padlock(ui: &mut Ui, locked: bool, open: &str, shut: &str) -> bool {
    let (icon, tip) = if locked {
        (Icon::Lock, open)
    } else {
        (Icon::Unlock, shut)
    };
    icon_tile(ui, icon, tip, true, locked, KEY)
}
/// Lugar em que uma peça arrastada pode cair na lista de camadas.
enum Spot {
    Layer(u32),
    Pieces(Vec<usize>),
}
impl App {
    pub(crate) fn select_tool(&mut self, tool: Tool) {
        if matches!(self.tool, Tool::Bezier | Tool::Polyline) && self.tool != tool {
            self.finish_pen(false);
        }
        if self.tool != tool {
            self.pen = Default::default();
            self.gesture = None;
        }
        self.tool = tool;
        if tool != Tool::Magnet {
            self.util.magnet = None;
        }
        if tool == Tool::Edit {
            self.show_panel(Panel::Paths, None);
        } else if shell::nodes_panel::adjustable(tool) {
            self.show_panel(Panel::Paths, Some(sections::FERRAMENTA));
        } else if self.figure_tool().is_some() {
            self.show_panel(Panel::Design, Some(sections::FORMAS));
        } else if self.panel == Panel::Cut
            && !matches!(tool, Tool::Pan | Tool::ZoomDrag | Tool::ZoomBox)
        {
            self.panel = Panel::Design;
        }
    }
    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.inline_keys(ctx) || ctx.wants_keyboard_input() {
            return;
        }
        // A full key chord may arrive between frames. Dispatch in event order
        // using the modifiers at key-down, not the state after key-up.
        let keys = ctx.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        repeat,
                        ..
                    } = event
                    {
                        Some((*key, *modifiers, *repeat))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        });
        for (pressed, modifiers, repeat) in keys {
            // Segurar a tecla repete só movimentos, tamanho e exclusão, nunca cópias.
            if repeat && (modifiers.ctrl || modifiers.command) {
                continue;
            }
            if repeat
                && !matches!(
                    pressed,
                    Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::Backspace
                        | Key::Delete
                        | Key::Period
                        | Key::Comma
                )
            {
                continue;
            }
            self.shortcut(ctx, pressed, modifiers);
        }
    }
    fn shortcut(&mut self, ctx: &egui::Context, pressed: Key, modifiers: egui::Modifiers) {
        let key = |k| pressed == k;
        let ctrl = modifiers.command || modifiers.ctrl;
        let shift = modifiers.shift;
        if key(Key::Escape) && self.dismiss_dialog() {
            return;
        }
        if self.workspace.library || self.desktop.home {
            // Let egui dismiss the active menu before leaving the workspace.
            if key(Key::Escape)
                && !ctx.memory(|m| {
                    m.any_popup_open()
                        || m.layer_ids().any(|id| {
                            id.order == egui::Order::Foreground && m.areas().is_visible(&id)
                        })
                })
            {
                self.desktop.home = false;
                self.workspace.library = false
            }
            return;
        }
        if self.arte.open {
            return self.studio_key(pressed, modifiers);
        }
        if self.areas_key(ctx, pressed, modifiers) {
            return;
        }
        if matches!(self.tool, Tool::Bezier | Tool::Polyline) && !self.pen.draft.nodes.is_empty() {
            if key(Key::Enter) || (ctrl && key(Key::S)) {
                self.finish_pen(false);
            } else if key(Key::Backspace) || key(Key::Delete) || (ctrl && key(Key::Z)) {
                self.pen.draft.nodes.pop();
                self.gesture = None;
                return;
            }
        }
        if self.reshape.is_some() {
            match pressed {
                Key::Enter => return self.finish_reshape(true),
                Key::Escape => return self.finish_reshape(false),
                Key::Z if ctrl => return self.finish_reshape(false),
                _ => {}
            }
        }
        if self.staking() && !self.pen.stakes.is_empty() {
            if key(Key::Backspace) || key(Key::Delete) || (ctrl && key(Key::Z)) {
                self.pen.stakes.pop();
                self.gesture = None;
                return;
            } else if key(Key::Escape) {
                // O primeiro Esc larga só o arco. O segundo volta para a Seleção.
                self.pen = Default::default();
                self.gesture = None;
                return;
            }
        }
        if self.extra_shortcut(pressed, modifiers) {
            return;
        }
        if ctrl {
            if key(Key::P) {
                self.run(App::print_sheet);
            }
            if key(Key::G) {
                self.command(if shift { 9 } else { 8 })
            }
            if key(Key::N) {
                self.new_design()
            }
            if key(Key::W) {
                self.close_tab()
            }
            if key(Key::Z) {
                self.history(!shift)
            }
            if key(Key::Y) {
                self.history(false)
            }
            if key(Key::A) {
                self.all()
            }
            if key(Key::S) {
                self.run(|a| a.save(output::PROJECT_EXT, shift))
            }
            if key(Key::O) {
                self.run(|a| a.pick(shift))
            }
            if key(Key::D) {
                self.duplicate()
            }
            // Ctrl+C, X e V chegam como eventos próprios. Veja clip.rs.
        } else {
            if key(Key::Escape) && self.util.paper {
                self.util.paper = false;
                self.gesture = None;
                return;
            }
            if key(Key::Escape) {
                self.sel.clear();
                self.tool = Tool::Select;
                self.gesture = None;
                self.pen = Default::default();
                self.images.calibration = None;
                self.util.magnet = None;
                self.error = None
            }
            if let Some(m) = &mut self.util.magnet {
                if key(Key::Enter) {
                    self.run(App::finish_magnet);
                } else if key(Key::Backspace) {
                    m.undo();
                }
            } else if key(Key::Delete) || key(Key::Backspace) {
                if self.tool == Tool::Edit && self.selected_node().is_some() {
                    self.change_node(curves::NodeEdit::Delete);
                } else if self.tool == Tool::Edit && !self.picked_lines().is_empty() {
                    self.delete_lines();
                } else {
                    self.delete()
                }
            }
            if key(Key::T) {
                self.select_tool(Tool::Text);
                self.panel = Panel::Text;
                self.desktop.inspector = true;
            }
            if key(Key::Num0) {
                self.fit()
            }
            for (k, t) in [
                (Key::V, Tool::Select),
                (Key::R, Tool::Rect),
                (Key::E, Tool::Ellipse),
                (Key::B, Tool::Bezier),
                (Key::L, Tool::Line),
                (Key::N, Tool::Edit),
            ] {
                if key(k) {
                    self.select_tool(t);
                }
            }
            let d = match (shift, modifiers.alt) {
                (true, _) => 10.,
                (_, true) => 0.1,
                _ => 1.,
            };
            for (k, dir) in [
                (Key::ArrowUp, [0., -d]),
                (Key::ArrowDown, [0., d]),
                (Key::ArrowLeft, [-d, 0.]),
                (Key::ArrowRight, [d, 0.]),
            ] {
                if key(k) {
                    let dir = crate::canvas::unturn(dir, self.desktop.view_turns);
                    if self.tool == Tool::Edit
                        && let Some(point) = self.selected_node()
                    {
                        self.change_node(curves::NodeEdit::Move([
                            point[0] + dir[0],
                            point[1] + dir[1],
                        ]));
                    } else if self.tool == Tool::Edit && !self.picked_lines().is_empty() {
                        let lines = self.picked_lines();
                        self.edit_lines(&lines, |c| c.shift(dir));
                    } else {
                        self.change(|s| s.translate(dir))
                    }
                }
            }
        }
    }
    pub(crate) fn tools(&mut self, ctx: &egui::Context) {
        let grid = design_tools::grid(self, ctx, ctx.available_rect().height());
        egui::SidePanel::left("tools")
            .exact_width(grid.width)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(crate::theme::faixa()).inner_margin(0))
            .show(ctx, |ui| {
                crate::rails::marker(ui, true);
                design_tools::show(self, ui, grid)
            });
    }
    pub(crate) fn layers(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        self.embroidery_panel(ui);
        ui.check(&mut self.settings.layers_pinned, "Sempre à vista")
            .on_hover_text("Deixa as camadas ao lado do desenho, em janela larga.");
        // Onde cada linha ficou, para soltar as peças arrastadas.
        let mut places: Vec<(egui::Rect, Spot)> = Vec::new();
        let mut layers = std::collections::BTreeMap::<u32, Vec<usize>>::new();
        for &id in self.doc.layer_names.keys() {
            layers.entry(id).or_default();
        }
        for (i, s) in self.doc.shapes.iter().enumerate().rev() {
            layers.entry(s.layer).or_default().push(i);
        }
        layers.entry(self.layer).or_default();
        entry(ui, "Camada ativa", &mut self.layer, 1. ..=999., "", 0);
        ui.horizontal(|ui| {
            let size = share(ui, 2, 30.);
            if push(ui, "+ Nova camada", true, size).clicked() {
                if let Some(id) = (1..=999).find(|id| !layers.contains_key(id)) {
                    self.checkpoint();
                    self.doc.layer_names.insert(id, format!("Camada {id}"));
                    self.layer = id;
                    layers.entry(id).or_default();
                } else {
                    self.error = Some("Todas as 999 camadas estão em uso.".into());
                }
            }
            if push(ui, "Selecionar camada", true, size).clicked() {
                self.select_layer(self.layer, false);
            }
        });
        let some = !self.sel.is_empty();
        if bar(ui, "Mover a seleção para a camada ativa", some).clicked() {
            let l = self.layer;
            self.change(|s| s.layer = l)
        }
        note(
            ui,
            "Clique no nome para ativar. Clique com o botão direito para renomear.",
        );
        for (layer, indices) in layers {
            ui.separator();
            ui.push_id(("layer", layer), |ui| {
                ui.horizontal(|ui| {
                    let name = self
                        .doc
                        .layer_names
                        .get(&layer)
                        .cloned()
                        .unwrap_or_else(|| format!("Camada {layer}"));
                    let response = name_row(
                        ui,
                        (ui.available_width() - 90.).max(62.),
                        option(
                            ui,
                            format!("{} ({})", name, indices.len()),
                            self.layer == layer,
                        )
                        .truncate(),
                    )
                    .on_hover_text(format!("{layer} • {name}"));
                    places.push((response.rect, Spot::Layer(layer)));
                    if response.clicked() {
                        self.layer = layer;
                    }
                    if response.double_clicked() {
                        self.select_layer(layer, false);
                    }
                    response.context_menu(|ui| {
                        ui.label(format!("Nome da camada {layer}"));
                        let key = ui.id().with(("rename", layer, self.workspace.current));
                        let mut draft = ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or(name);
                        let input = ui.add(egui::TextEdit::singleline(&mut draft).char_limit(80));
                        if input.changed() {
                            ui.data_mut(|d| d.insert_temp(key, draft.clone()));
                        }
                        if ui.button("Renomear").clicked()
                            || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        {
                            self.checkpoint();
                            if draft.trim().is_empty() {
                                self.doc.layer_names.remove(&layer);
                            } else {
                                self.doc.layer_names.insert(layer, draft.trim().to_owned());
                            }
                            ui.data_mut(|d| d.remove::<String>(key));
                            ui.close_menu();
                        }
                        if indices.is_empty()
                            && self.doc.layer_names.contains_key(&layer)
                            && ui.button("Excluir camada vazia").clicked()
                        {
                            self.checkpoint();
                            self.doc.layer_names.remove(&layer);
                            if self.layer == layer {
                                self.layer = 1;
                            }
                            ui.close_menu();
                        }
                    });
                    ui.add_enabled_ui(!indices.is_empty(), |ui| {
                        let hidden = indices.iter().all(|&i| self.doc.shapes[i].hidden);
                        let locked = indices.iter().all(|&i| self.doc.shapes[i].locked);
                        if eye(ui, hidden, "Mostrar camada", "Ocultar camada") {
                            self.set_layer_flags(layer, Some(!hidden), None);
                        }
                        if padlock(ui, locked, "Destravar camada", "Travar camada") {
                            self.set_layer_flags(layer, None, Some(!locked));
                        }
                        if icon_tile(
                            ui,
                            Icon::SelectAll,
                            "Selecionar peças da camada • Shift para adicionar",
                            true,
                            false,
                            KEY,
                        ) {
                            self.select_layer(
                                layer,
                                self.settings.picks(ui.input(|i| i.modifiers)),
                            );
                        }
                    });
                });
            });
            let mut pending = self.layer_rows(indices, 0);
            pending.reverse();
            while let Some((depth, group, members)) = pending.pop() {
                let i = members[0];
                let indent = 8. * depth.min(6) as f32;
                if group != 0 {
                    let key =
                        ui.id()
                            .with(("group", self.workspace.current, layer, depth, group, i));
                    let mut open = ui.data_mut(|d| d.get_temp::<bool>(key)).unwrap_or(false);
                    ui.push_id(key, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(indent);
                            if icon_tile(
                                ui,
                                if open { Icon::Down } else { Icon::Right },
                                if open {
                                    "Recolher grupo"
                                } else {
                                    "Expandir grupo"
                                },
                                true,
                                false,
                                vec2(24., 24.),
                            ) {
                                open = !open;
                                ui.data_mut(|d| d.insert_temp(key, open));
                            }
                            let selected = members.iter().any(|index| self.sel.contains(index));
                            let label = format!("Grupo {group} ({})", members.len());
                            let row = name_row(
                                ui,
                                (ui.available_width() - 60.).max(48.),
                                option(ui, label, selected)
                                    .truncate()
                                    .sense(Sense::click_and_drag()),
                            )
                            .on_hover_text("Selecionar grupo • Arraste para mudar a ordem");
                            places.push((row.rect, Spot::Pieces(members.clone())));
                            if row.drag_started() {
                                self.pages.held = Some(members.clone());
                            }
                            if row.clicked() {
                                self.choose_members(
                                    &members,
                                    self.settings.picks(ui.input(|i| i.modifiers)),
                                );
                            }
                            let hidden = members.iter().all(|&n| self.doc.shapes[n].hidden);
                            let locked = members.iter().all(|&n| self.doc.shapes[n].locked);
                            if eye(ui, hidden, "Mostrar grupo", "Ocultar grupo") {
                                self.member_flags(&members, Some(!hidden), None);
                            }
                            if padlock(ui, locked, "Destravar grupo", "Travar grupo") {
                                self.member_flags(&members, None, Some(!locked));
                            }
                        })
                    });
                    if open {
                        pending.extend(self.layer_rows(members, depth + 1).into_iter().rev());
                    }
                    continue;
                }
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(indent);
                        let s = &self.doc.shapes[i];
                        let mut hidden = s.hidden;
                        let mut locked = s.locked;
                        let label = RichText::new(s.name.chars().take(18).collect::<String>())
                            .color(if hidden { t(ui).apoio } else { t(ui).tinta });
                        let name = s.name.clone();
                        let (rect, _) = ui.allocate_exact_size(vec2(15., 15.), Sense::hover());
                        ui.painter().rect_filled(rect, 2., rgb(s.color));
                        ui.painter().rect_stroke(
                            rect,
                            2.,
                            Stroke::new(1_f32, t(ui).borda_forte),
                            egui::StrokeKind::Inside,
                        );
                        let response = name_row(
                            ui,
                            (ui.available_width() - 60.).max(54.),
                            option(ui, label, self.sel.contains(&i))
                                .frame(self.sel.contains(&i))
                                .truncate()
                                .sense(Sense::click_and_drag()),
                        )
                        .on_hover_text(&name);
                        places.push((response.rect, Spot::Pieces(vec![i])));
                        if response.drag_started() {
                            // Uma peça escolhida leva as outras escolhidas junto.
                            let all = self.sel.contains(&i);
                            self.pages.held = Some(if all { self.sel.clone() } else { vec![i] });
                        }
                        response.context_menu(|ui| {
                            ui.label("Nome da peça");
                            let key =
                                ui.id()
                                    .with(("piece", i, self.workspace.current, name.as_str()));
                            let mut draft =
                                ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or(name);
                            let edit =
                                ui.add(egui::TextEdit::singleline(&mut draft).char_limit(80));
                            if edit.changed() {
                                ui.data_mut(|d| d.insert_temp(key, draft.clone()));
                            }
                            if (ui.button("Renomear").clicked()
                                || (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
                                && !draft.trim().is_empty()
                            {
                                self.checkpoint();
                                self.doc.shapes[i].name = draft.trim().into();
                                ui.data_mut(|d| d.remove::<String>(key));
                                ui.close_menu();
                            }
                        });
                        if response.clicked() {
                            self.choose_members(
                                &[i],
                                self.settings.picks(ui.input(|i| i.modifiers)),
                            )
                        }
                        if eye(ui, hidden, "Mostrar peça", "Ocultar peça") {
                            hidden = !hidden;
                        }
                        if padlock(ui, locked, "Destravar peça", "Travar peça") {
                            locked = !locked;
                        }
                        if hidden != self.doc.shapes[i].hidden
                            || locked != self.doc.shapes[i].locked
                        {
                            self.checkpoint();
                            self.doc.shapes[i].hidden = hidden;
                            self.doc.shapes[i].locked = locked;
                            self.sel.retain(|&j| i != j);
                        }
                    });
                });
            }
        }
        self.drop_pieces(ui, &places);
    }
    /// Solta as peças arrastadas na lista: em uma camada, acima ou abaixo de outra peça.
    fn drop_pieces(&mut self, ui: &Ui, places: &[(egui::Rect, Spot)]) {
        let Some(held) = self.pages.held.clone() else {
            return;
        };
        if held.iter().any(|&i| i >= self.doc.shapes.len()) {
            self.pages.held = None;
            return;
        }
        let (pointer, down) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_down()));
        let hit = pointer.and_then(|p| {
            let (r, spot) = places.iter().find(|(r, _)| r.y_range().contains(p.y))?;
            Some((*r, spot, p.y < r.center().y))
        });
        if let Some((r, spot, above)) = &hit {
            let line = Stroke::new(2.5_f32, t(ui).primaria);
            match spot {
                Spot::Layer(_) => {
                    let inside = egui::StrokeKind::Outside;
                    ui.painter()
                        .rect_stroke(*r, crate::theme::RAIO, line, inside);
                }
                Spot::Pieces(_) => {
                    let y = if *above {
                        r.top() - 3.
                    } else {
                        r.bottom() + 3.
                    };
                    ui.painter().hline(r.x_range(), y, line);
                }
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if down {
            return;
        }
        self.pages.held = None;
        if let Some((_, spot, above)) = hit {
            self.reorder_pieces(&held, spot, above);
        }
    }
    fn reorder_pieces(&mut self, held: &[usize], to: &Spot, above: bool) {
        match to {
            Spot::Layer(id) => {
                self.checkpoint();
                for &i in held {
                    self.doc.shapes[i].layer = *id;
                }
                self.layer = *id;
            }
            Spot::Pieces(near) => {
                if near.iter().any(|i| held.contains(i)) {
                    return;
                }
                self.checkpoint();
                // Na lista, quem está em cima vem depois no desenho.
                let edge = if above {
                    near.iter().max()
                } else {
                    near.iter().min()
                };
                let Some(&edge) = edge else {
                    return;
                };
                let layer = self.doc.shapes[edge].layer;
                let mut held = held.to_vec();
                held.sort_unstable();
                let before = held.iter().filter(|&&i| i < edge).count();
                let mut moved = Vec::new();
                for &i in held.iter().rev() {
                    let mut s = self.doc.shapes.remove(i);
                    s.layer = layer;
                    moved.push(s);
                }
                moved.reverse();
                let at = edge - before + usize::from(above);
                let count = moved.len();
                self.doc.shapes.splice(at..at, moved);
                self.sel = (at..at + count)
                    .filter(|&i| !self.doc.shapes[i].locked && !self.doc.shapes[i].hidden)
                    .collect();
            }
        }
    }
    // IDs below the root are local to the enclosing group.
    fn layer_rows(&self, indices: Vec<usize>, depth: usize) -> Vec<(usize, u32, Vec<usize>)> {
        let mut rows: Vec<(usize, u32, Vec<usize>)> = Vec::new();
        let mut positions = std::collections::BTreeMap::new();
        for i in indices {
            let s = &self.doc.shapes[i];
            let id = if depth == 0 {
                s.group
            } else {
                s.subgroups.get(depth - 1).copied().unwrap_or(0)
            };
            if id == 0 {
                rows.push((depth, 0, vec![i]));
                continue;
            }
            let row = *positions.entry(id).or_insert_with(|| {
                rows.push((depth, id, Vec::new()));
                rows.len() - 1
            });
            rows[row].2.push(i);
        }
        rows
    }
    fn choose_members(&mut self, indices: &[usize], shift: bool) {
        let active = indices
            .iter()
            .copied()
            .filter(|&i| !self.doc.shapes[i].hidden && !self.doc.shapes[i].locked)
            .collect::<std::collections::BTreeSet<_>>();
        if active.is_empty() {
            return;
        }
        if !shift {
            self.sel.clear();
        }
        if shift && active.iter().all(|i| self.sel.contains(i)) {
            self.sel.retain(|i| !active.contains(i));
        } else {
            self.sel.extend(active);
            self.sel.sort_unstable();
            self.sel.dedup();
        }
    }
    fn member_flags(&mut self, indices: &[usize], hidden: Option<bool>, locked: Option<bool>) {
        self.checkpoint();
        for &i in indices {
            let s = &mut self.doc.shapes[i];
            if let Some(v) = hidden {
                s.hidden = v
            }
            if let Some(v) = locked {
                s.locked = v
            }
        }
        self.sel
            .retain(|&i| !self.doc.shapes[i].hidden && !self.doc.shapes[i].locked);
    }
    fn select_layer(&mut self, layer: u32, append: bool) {
        self.layer = layer;
        if !append {
            self.sel.clear();
        }
        self.sel.extend(
            self.doc
                .shapes
                .iter()
                .enumerate()
                .filter_map(|(i, s)| (s.layer == layer && !s.hidden && !s.locked).then_some(i)),
        );
        self.sel.sort_unstable();
        self.sel.dedup();
    }
    fn set_layer_flags(&mut self, layer: u32, hidden: Option<bool>, locked: Option<bool>) {
        self.checkpoint();
        for s in self.doc.shapes.iter_mut().filter(|s| s.layer == layer) {
            if let Some(value) = hidden {
                s.hidden = value;
            }
            if let Some(value) = locked {
                s.locked = value;
            }
        }
        self.sel
            .retain(|&i| !self.doc.shapes[i].hidden && !self.doc.shapes[i].locked);
    }
}

#[test]
fn pieces_change_order_by_dragging() {
    let mut a = App::default();
    let new = |name: &str, layer| {
        let mut s = Shape::new(name, vec![Bounds::between([0.; 2], [5.; 2]).rect()], INK);
        s.layer = layer;
        s
    };
    a.doc.shapes = vec![new("a", 1), new("b", 1), new("c", 2), new("d", 2)];
    let names = |a: &App| -> String {
        (a.doc.shapes.iter())
            .map(|s| format!("{}{}", s.name, s.layer))
            .collect()
    };
    // Acima de "c" na lista é logo depois dela no desenho.
    a.reorder_pieces(&[0], &Spot::Pieces(vec![2]), true);
    assert_eq!(names(&a), "b1c2a2d2");
    assert_eq!(a.sel, [2]);
    a.reorder_pieces(&[3, 1], &Spot::Pieces(vec![0]), false);
    assert_eq!(names(&a), "c1d1b1a2");
    a.reorder_pieces(&[0], &Spot::Layer(3), true);
    assert_eq!(names(&a), "c3d1b1a2");
    a.reorder_pieces(&[1], &Spot::Pieces(vec![1, 2]), true);
    assert_eq!(names(&a), "c3d1b1a2");
    for _ in 0..3 {
        a.history(true);
    }
    assert_eq!(names(&a), "a1b1c2d2");
}
#[test]
fn named_layer_history() -> Result<()> {
    let mut a = App::default();
    for layer in [1, 2, 2] {
        let mut item = Shape::new("Linha", vec![vec![[0., 0.], [20., 10.]]], INK);
        item.layer = layer;
        a.doc.shapes.push(item);
    }
    a.doc.layer_names.insert(2, "Vinil".into());
    a.select_layer(1, false);
    a.select_layer(2, true);
    a.set_layer_flags(2, None, Some(true));
    assert_eq!(a.sel, vec![0]);
    a.select_layer(2, false);
    assert!(a.sel.is_empty());
    a.history(true);
    a.select_layer(2, false);
    assert_eq!(a.sel, vec![1, 2]);
    a.set_layer_flags(2, Some(true), None);
    assert_eq!(a.doc.visible().count(), 1);
    let restored: Doc = serde_json::from_slice(&serde_json::to_vec(&a.doc)?)?;
    assert_eq!(restored, a.doc);
    Ok(())
}

#[test]
fn layer_tree_scopes_and_member_edits() {
    let mut a = App::default();
    for group in [8, 6, 8, 6, 0] {
        let mut s = Shape::new("Linha", vec![vec![[0., 0.], [12., 14.]]], TEAL);
        s.group = group;
        if group != 0 {
            s.subgroups = vec![3];
        }
        a.doc.shapes.push(s);
    }
    let rows = a.layer_rows((0..5).rev().collect(), 0);
    assert_eq!(
        rows,
        vec![(0, 0, vec![4]), (0, 6, vec![3, 1]), (0, 8, vec![2, 0])]
    );
    let sub = a.layer_rows(rows[1].2.clone(), 1);
    assert_eq!(sub, vec![(1, 3, vec![3, 1])]);
    let members = &sub[0].2;
    a.choose_members(members, false);
    assert_eq!(a.sel, [1, 3]);
    a.choose_members(&[1], true);
    assert_eq!(a.sel, [3]);
    a.choose_members(members, true);
    assert_eq!(a.sel, [1, 3]);
    a.member_flags(members, None, Some(true));
    assert!(a.sel.is_empty());
    a.choose_members(members, false);
    assert!(a.sel.is_empty());
    a.member_flags(&[0, 2], Some(true), None);
    assert!(!a.doc.shapes[1].hidden);
    assert!(!a.doc.shapes[2].locked);
    a.history(true);
    assert!(!a.doc.shapes[2].hidden);
    assert!(a.doc.shapes[1].locked);
    a.history(true);
    assert!(!a.doc.shapes[1].locked);
    a.choose_members(&[1], false);
    assert_eq!(a.sel, [1]);
}
