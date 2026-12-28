// SPDX-License-Identifier: GPL-3.0-or-later
//! Áreas de corte na tela Enviar: o botão embaixo de tocar, o mini painel, os retângulos na
//! folha e os ajustes da área escolhida no painel da esquerda.
use super::cut_areas::{self, CutArea, Drag, Grab, LEAST};
use super::send_panel::{
    FINE, blades, by_hand, holder_cards, number_row, plain, row, smart_settings, tool_in,
};
use super::*;
use crate::canvas::View;
use crate::icons::Icon;
use crate::shell::edit_sections::{act, bar, choice, icon_tile, push, tile};
use crate::theme::{self, t};
use crate::ui::{count, note};
use egui::{
    Align2, Color32, CursorIcon, FontId, Frame, Key, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

/// Cores sobre a folha branca, longe das dos suportes e dos laços.
const INKS: [Color32; 8] = [
    Color32::from_rgb(0x19, 0x76, 0xD2),
    Color32::from_rgb(0xD9, 0x7A, 0x00),
    Color32::from_rgb(0x00, 0x89, 0x7B),
    Color32::from_rgb(0xD8, 0x1B, 0x8C),
    Color32::from_rgb(0x76, 0x76, 0x00),
    Color32::from_rgb(0x79, 0x55, 0x48),
    Color32::from_rgb(0x00, 0x9F, 0xB8),
    Color32::from_rgb(0x54, 0x6E, 0x7A),
];
fn ink(number: u32) -> Color32 {
    INKS[(number.max(1) as usize - 1) % INKS.len()]
}
pub(super) fn lit(n: usize) -> String {
    count(n, "área ligada", "áreas ligadas")
}
/// Os oito pontos de puxar, a começar pelo canto de cima e dando a volta.
fn handles(b: Bounds) -> [Pt; 8] {
    let ([x, y], [u, v], [cx, cy]) = (b.min, b.max, b.center());
    [
        [x, y],
        [cx, y],
        [u, y],
        [u, cy],
        [u, v],
        [cx, v],
        [x, v],
        [x, cy],
    ]
}
/// Leva uma alça até `at`, sem virar a área do avesso nem sair da folha.
fn stretch(was: Bounds, side: usize, at: Pt, sheet: Pt) -> Bounds {
    let mut b = was;
    let at: Pt = std::array::from_fn(|i| at[i].clamp(0., sheet[i]));
    let [low, high] = match side {
        0 => [Some([true, true]), None],
        1 => [Some([false, true]), None],
        2 => [Some([false, true]), Some([true, false])],
        3 => [None, Some([true, false])],
        4 => [None, Some([true, true])],
        5 => [None, Some([false, true])],
        6 => [Some([true, false]), Some([false, true])],
        _ => [Some([true, false]), None],
    };
    for i in 0..2 {
        if low.is_some_and(|s| s[i]) {
            b.min[i] = at[i].min(was.max[i] - LEAST);
        }
        if high.is_some_and(|s| s[i]) {
            b.max[i] = at[i].max(was.min[i] + LEAST);
        }
    }
    b
}
fn shift(was: Bounds, by: Pt, sheet: Pt) -> Bounds {
    let by: Pt =
        std::array::from_fn(|i| by[i].clamp(-was.min[i].max(0.), (sheet[i] - was.max[i]).max(0.)));
    Bounds {
        min: std::array::from_fn(|i| was.min[i] + by[i]),
        max: std::array::from_fn(|i| was.max[i] + by[i]),
    }
}
fn within(b: Bounds, sheet: Pt) -> Option<Bounds> {
    let b = Bounds {
        min: std::array::from_fn(|i| b.min[i].clamp(0., sheet[i])),
        max: std::array::from_fn(|i| b.max[i].clamp(0., sheet[i])),
    };
    b.size().iter().all(|v| *v >= LEAST).then_some(b)
}

impl App {
    /// O retângulo como aparece na prévia, que pode estar espelhada. Serve para ir e voltar.
    fn seen_rect(&self, b: Bounds) -> Bounds {
        let to = |p| self.stage_point(p);
        Bounds::between(to(b.min), to(b.max))
    }
    /// Um passo de desfazer das áreas. Um arraste inteiro vale um passo só.
    pub(super) fn keep_areas(&mut self) {
        if std::mem::replace(&mut self.held, self.pressing) && self.pressing {
            return;
        }
        self.areas.keep(self.undo.len());
    }
    /// Se Desfazer ou Refazer tem o que fazer agora.
    pub(crate) fn can_step(&self, back: bool) -> bool {
        let own = if back { &self.undo } else { &self.redo };
        !own.is_empty() || self.areas_turn(back)
    }
    fn areas_turn(&self, back: bool) -> bool {
        self.panel == Panel::Cut && self.areas.turnable(back, self.undo.len())
    }
    pub(crate) fn areas_history(&mut self, back: bool) -> bool {
        let own = self.areas_turn(back);
        if own {
            self.areas.step(back);
            self.held = false;
        }
        own
    }
    /// Teclas do modo de áreas. Devolve se a tecla já foi usada.
    pub(crate) fn areas_key(&mut self, ctx: &egui::Context, key: Key, m: egui::Modifiers) -> bool {
        if !self.areas_mode() || self.panel != Panel::Cut || m.ctrl || m.command {
            return false;
        }
        let board = self.sheet_id();
        let far = if m.shift { 10. } else { 1. };
        let by = match key {
            Key::Escape => {
                if let Some(d) = self.areas.drag.take() {
                    // Larga o arraste e volta a área para onde estava.
                    let was = self.seen_rect(d.was);
                    if !matches!(d.grab, Grab::New)
                        && let Some(area) = self.areas.picked_mut(board)
                    {
                        (area.min, area.max) = (was.min, was.max);
                    }
                } else if !ctx.memory(|m| m.any_popup_open()) {
                    self.areas.close();
                }
                return true;
            }
            Key::Delete | Key::Backspace => {
                self.remove_area();
                return true;
            }
            Key::ArrowUp => [0., -far],
            Key::ArrowDown => [0., far],
            Key::ArrowLeft => [-far, 0.],
            Key::ArrowRight => [far, 0.],
            _ => return false,
        };
        let by = crate::canvas::unturn(by, self.desktop.view_turns);
        if let Some(b) = self.areas.picked(board).map(CutArea::rect) {
            self.keep_areas();
            let b = shift(self.seen_rect(b), by, self.doc.size);
            self.place_area(self.seen_rect(b));
        }
        true
    }
    fn place_area(&mut self, b: Bounds) {
        let board = self.sheet_id();
        if let Some(area) = self.areas.picked_mut(board) {
            (area.min, area.max) = (b.min, b.max);
        }
    }
    pub(super) fn remove_area(&mut self) {
        let board = self.sheet_id();
        if self.areas.picked(board).is_some() {
            self.keep_areas();
            self.areas.remove_picked(board);
        }
    }
    /// Põe uma área na folha e abre os ajustes dela.
    pub(super) fn add_area(&mut self, b: Bounds) {
        let board = self.sheet_id();
        let number = self.areas.next(board);
        let area = {
            let doc = self.cut_pieces(true);
            cut_areas::born(&doc, &self.fleet.setup, number, b)
        };
        self.keep_areas();
        self.areas.push(board, area);
        self.desktop.send_standard = true;
    }
    /// Em volta das peças escolhidas ou, sem nenhuma, no meio da folha.
    pub(crate) fn add_area_here(&mut self) {
        let sheet = self.doc.size;
        let around = self.bbox().and_then(|b| within(b.pad(2.), sheet));
        let b = around.unwrap_or_else(|| {
            let half = sheet.map(|v| (0.2 * v).clamp(LEAST / 2., 50.).min(v / 2.));
            let step = 8. * (self.areas.list(self.sheet_id()).len() % 6) as f64;
            let b = Bounds {
                min: [0, 1].map(|i| sheet[i] / 2. - half[i]),
                max: [0, 1].map(|i| sheet[i] / 2. + half[i]),
            };
            shift(b, [step; 2], sheet)
        });
        self.add_area(b);
    }
    /// Uma prancheta nova ou outra aba pode chegar no meio de um arraste.
    pub(crate) fn areas_mode(&self) -> bool {
        self.areas.open && self.tool == Tool::Select && !self.on_cricut()
    }
    /// Alça sob o ponto da tela.
    fn area_handle(&self, view: &View, at: egui::Pos2) -> Option<usize> {
        let b = self.seen_rect(self.areas.picked(self.sheet_id())?.rect());
        let gap = |p: Pt| view.screen(p).distance(at);
        handles(b)
            .into_iter()
            .map(gap)
            .enumerate()
            .filter(|(_, d)| *d <= 9.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    /// Criar, mover, puxar e escolher áreas com o mouse.
    pub(crate) fn drag_areas(&mut self, ui: &Ui, res: &Response, view: &View, adding: bool) {
        let board = self.sheet_id();
        let sheet = self.doc.size;
        let (pointer, origin, down) = ui.input(|i| {
            let p = &i.pointer;
            (p.interact_pos(), p.press_origin(), p.primary_down())
        });
        let Some(pointer) = pointer else {
            return;
        };
        let at = view.world(pointer);
        if res.drag_started_by(egui::PointerButton::Primary)
            && let Some(origin) = origin
        {
            let from = view.world(origin);
            let point = self.stage_point(from);
            let held = (self.areas.picked(board)).filter(|a| a.rect().contains(point));
            let held = held.map(|a| a.number).or(self.areas.at(board, point));
            let grab = match (self.area_handle(view, origin), held) {
                (Some(side), _) => Grab::Side(side),
                (None, Some(number)) => {
                    self.areas.pick(board, Some(number));
                    self.desktop.send_standard = true;
                    Grab::Move
                }
                _ => Grab::New,
            };
            let was = match (grab, self.areas.picked(board)) {
                (Grab::New, _) | (_, None) => Bounds::between(from, from),
                (_, Some(area)) => self.seen_rect(area.rect()),
            };
            self.areas.drag = Some(Drag {
                grab,
                from,
                was,
                kept: false,
            });
        }
        if let Some(mut d) = self.areas.drag {
            let by = [at[0] - d.from[0], at[1] - d.from[1]];
            let next = match d.grab {
                Grab::New => None,
                Grab::Move => Some(shift(d.was, by, sheet)),
                Grab::Side(side) => {
                    let start = handles(d.was)[side];
                    let to = [start[0] + by[0], start[1] + by[1]];
                    Some(stretch(d.was, side, to, sheet))
                }
            };
            if let Some(b) = next.filter(|_| d.kept || by != [0.; 2]) {
                if !std::mem::replace(&mut d.kept, true) {
                    self.areas.keep(self.undo.len());
                }
                self.areas.drag = Some(d);
                self.place_area(self.seen_rect(b));
            }
            if !down {
                self.areas.drag = None;
                if matches!(d.grab, Grab::New)
                    && let Some(b) = within(Bounds::between(d.from, at), sheet)
                {
                    self.add_area(self.seen_rect(b));
                }
            }
        } else if res.clicked() {
            let point = self.stage_point(at);
            let area = self.areas.at(board, point);
            if self.area_handle(view, pointer).is_none() {
                self.areas.pick(board, area);
            }
            if area.is_some() {
                self.desktop.send_standard = true;
            } else if let Some(i) = self.stage_hit(point, 5. / f64::from(view.k)) {
                // Fora das áreas dá para escolher peças e criar uma em volta delas.
                self.choose(i, adding);
            } else if !adding {
                self.sel.clear();
            }
        }
        if res.hovered() || self.areas.drag.is_some() {
            let point = self.stage_point(at);
            let side = match self.areas.drag.map(|d| d.grab) {
                Some(Grab::Side(side)) => Some(side),
                Some(_) => None,
                None => self.area_handle(view, pointer),
            };
            let icon = match side {
                Some(side) => turned(side, self.desktop.view_turns),
                None if self.areas.at(board, point).is_some() => CursorIcon::Move,
                None => CursorIcon::Crosshair,
            };
            ui.ctx().set_cursor_icon(icon);
        }
    }
    /// Fundo das áreas e as peças que cada uma pegou, por baixo das linhas de corte.
    pub(crate) fn paint_areas(&self, p: &egui::Painter, view: &View) -> cut_areas::Seen {
        let board = self.sheet_id();
        let on = self.areas.is_on(board);
        let list = self.areas.list(board).to_vec();
        if list.is_empty() || self.on_cricut() || !(on || self.areas.open) {
            return Default::default();
        }
        let strong = if on { 1. } else { 0.45 };
        if self.areas.open {
            for area in &list {
                let r = view.rect(self.seen_rect(area.rect()));
                let fill = ink(area.number).gamma_multiply(0.1 * strong);
                p.rect_filled(r, 0., fill);
            }
        }
        let setup = Setup {
            areas: list,
            ..self.fleet.setup.clone()
        };
        let doc = self.cut_pieces(true);
        let (paths, seen) = cut_areas::owned(&doc, &setup);
        // Com o Teste ligado as peças não vão para a máquina.
        for (number, path) in paths.iter().filter(|_| self.stage.sample.is_none()) {
            let to = |q: &Pt| view.screen(self.stage_point(*q));
            let glow = Stroke::new(7_f32, ink(*number).gamma_multiply(0.42 * strong));
            p.add(egui::Shape::line(path.iter().map(to).collect(), glow));
        }
        seen
    }
    /// Contorno, nome e alças, por cima de tudo na folha.
    pub(crate) fn paint_area_marks(&self, p: &egui::Painter, view: &View, pointer: egui::Pos2) {
        let board = self.sheet_id();
        let (on, open) = (self.areas.is_on(board), self.areas.open);
        if self.on_cricut() || !(on || open) {
            return;
        }
        let picked = self.areas.picked(board).map(|a| a.number);
        for area in self.areas.list(board) {
            let r = view.rect(self.seen_rect(area.rect()));
            let color = ink(area.number);
            let now = picked == Some(area.number);
            let shade = if on { color } else { color.gamma_multiply(0.6) };
            let edge = Stroke::new(if now { 2_f32 } else { 1.2 }, shade);
            p.rect_stroke(r, 0., edge, StrokeKind::Middle);
            let font = FontId::proportional(11.5);
            let text = format!("Área {}", area.number);
            let label = p.layout_no_wrap(text, font, Color32::WHITE);
            let size = label.size() + vec2(12., 4.);
            // Em área pequena o nome fica em cima dela, para não tapar a peça.
            let roomy = r.width() > size.x + 40. && r.height() > 60.;
            let at = if roomy {
                r.min + vec2(8., 8.)
            } else {
                r.min - vec2(0., size.y + 8.)
            };
            let tag = Rect::from_min_size(at, size);
            p.rect_filled(
                tag,
                5.,
                shade
                    .to_opaque()
                    .lerp_to_gamma(Color32::GRAY, if on { 0. } else { 0.35 }),
            );
            p.galley(tag.min + vec2(6., 2.), label, Color32::WHITE);
            if now && open {
                for h in handles(self.seen_rect(area.rect())) {
                    let h = Rect::from_center_size(view.screen(h), vec2(9., 9.));
                    let edge = Stroke::new(1.6_f32, color);
                    p.rect(h, 2., Color32::WHITE, edge, StrokeKind::Inside);
                }
            }
        }
        if let Some(d) = self.areas.drag.filter(|d| matches!(d.grab, Grab::New)) {
            let r = Rect::from_two_pos(view.screen(d.from), pointer);
            let color = ink(self.areas.next(board));
            p.rect(
                r,
                0.,
                color.gamma_multiply(0.12),
                Stroke::new(1.5_f32, color),
                StrokeKind::Middle,
            );
        }
    }
    /// O botão embaixo dos de tocar e, aberto, o mini painel embaixo dele.
    pub(crate) fn areas_button(&mut self, ui: &mut Ui, area: Rect, play: Rect) {
        if self.on_cricut() {
            return;
        }
        let board = self.sheet_id();
        let live = self.areas.live(board).len();
        let size = vec2(38., 36.);
        let at = play.right_bottom() + vec2(-size.x, 6.);
        let r = Rect::from_min_size(at, size);
        if !area.contains_rect(r) {
            return;
        }
        let c = t(ui);
        let id = ui.id().with("áreas de corte");
        ui.interact(r, id, Sense::click_and_drag());
        let edge = Stroke::new(1_f32, if live > 0 { c.aviso } else { c.borda });
        let p = ui.painter();
        p.rect(r, theme::RAIO, theme::solta(), edge, StrokeKind::Inside);
        let inside = Rect::from_center_size(r.center(), vec2(30., 30.));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(inside));
        let open = self.areas.open;
        let tip = "Áreas de corte";
        let hit = icon_tile(&mut inner, Icon::Layers, tip, true, open, inside.size());
        #[cfg(test)]
        crate::ui::marca(ui, "áreas.botão", r);
        if live > 0 {
            // O sinal fica à vista também com o modo fechado.
            let at = r.left_bottom() + vec2(3., -3.);
            let p = ui.painter();
            p.circle(at, 8., c.aviso, Stroke::new(1.5_f32, c.painel));
            let font = FontId::proportional(11.);
            p.text(at, Align2::CENTER_CENTER, live, font, c.painel);
        }
        if hit {
            self.toggle_areas();
        }
        if self.areas.open {
            self.areas_panel(ui, area, r);
        }
    }
    pub(crate) fn toggle_areas(&mut self) {
        if self.areas.open {
            self.areas.close();
        } else {
            self.areas.open = true;
            self.tool = Tool::Select;
            self.gesture = None;
        }
    }
    fn areas_panel(&mut self, ui: &mut Ui, area: Rect, button: Rect) {
        // Encostado à direita, para sobrar folha mesmo em janela pequena.
        let width = 204_f32;
        let max = Rect::from_min_max(
            pos2(button.right() - width, button.bottom() + 6.),
            pos2(button.right(), area.bottom() - 6.),
        );
        if !area.contains(max.min) || max.height() < 60. {
            return;
        }
        // O fundo segura o clique. O tamanho é o do quadro anterior.
        if let Some(r) = self.areas.panel {
            let id = ui.id().with("painel das áreas");
            ui.interact(r, id, Sense::click_and_drag());
        }
        let c = t(ui);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(max));
        let shown = Frame::new()
            .fill(theme::solta())
            .stroke(Stroke::new(1_f32, c.borda))
            .corner_radius(theme::RAIO)
            .inner_margin(10)
            .show(&mut inner, |ui| {
                ui.set_width(width - 22.);
                ui.spacing_mut().item_spacing = vec2(6., 7.);
                self.areas_menu(ui);
            });
        let r = shown.response.rect;
        #[cfg(test)]
        crate::ui::marca(ui, "áreas.painel", r);
        self.areas.panel = Some(r);
    }
    fn areas_menu(&mut self, ui: &mut Ui) {
        let board = self.sheet_id();
        let mut on = self.areas.is_on(board);
        ui.label(RichText::new("Áreas de corte").font(theme::titulo(13.5)));
        #[cfg(test)]
        {
            let row = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 30.));
            crate::ui::marca(ui, "áreas.ligar", row);
        }
        if choice(ui, &mut on, &[(false, "Desligadas"), (true, "Ligadas")]) {
            self.areas.turn(board, on);
        }
        let list: Vec<_> = self.areas.list(board).iter().map(|a| a.number).collect();
        let picked = self.areas.picked(board).map(|a| a.number);
        if !list.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("lista das áreas")
                .max_height(66.)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(5., 5.);
                        for number in list {
                            let tip = format!("Área {number}");
                            let now = picked == Some(number);
                            let size = vec2(38., 28.);
                            let hit = tile(ui, &tip, true, now, size, |p, r, text| {
                                let dot = pos2(r.left() + 12., r.center().y);
                                p.circle_filled(dot, 5., ink(number));
                                let at = pos2(r.left() + 26., r.center().y);
                                let font = FontId::proportional(12.5);
                                p.text(at, Align2::CENTER_CENTER, number, font, text);
                            });
                            if hit {
                                self.areas.pick(board, (!now).then_some(number));
                                self.desktop.send_standard = true;
                            }
                        }
                    });
                });
        }
        ui.horizontal(|ui| {
            let small = 30.;
            let name = if self.sel.is_empty() {
                "Nova área"
            } else {
                "Em volta das peças"
            };
            let size = vec2(ui.available_width() - small - 6., 30.);
            let new = push(ui, name, true, size);
            #[cfg(test)]
            crate::ui::marca(ui, "áreas.nova", new.rect);
            let tip = "Cria uma área em volta das peças escolhidas. Sem escolha, no meio da folha.";
            if new.on_hover_text(tip).clicked() {
                self.add_area_here();
            }
            let some = picked.is_some();
            let tip = "Apagar a área escolhida";
            if icon_tile(ui, Icon::Delete, tip, some, false, vec2(small, 30.)) {
                self.remove_area();
            }
        });
        let empty = self.areas.list(board).is_empty();
        note(
            ui,
            if empty {
                "Arraste na folha para criar uma área."
            } else if self.stage.sample.is_some() {
                "O Teste não usa as áreas."
            } else if on {
                "As peças de cada área usam os valores dela."
            } else {
                "Desligadas, o corte usa só os ajustes gerais."
            },
        );
    }
    /// Aviso no rodapé, sempre à vista, de que nem todas as peças usam os ajustes gerais.
    pub(super) fn areas_notice(&mut self, ui: &mut Ui) {
        let live = self.live_areas().len();
        if live == 0 {
            return;
        }
        let pieces: usize = self.areas.seen.pieces.values().sum();
        let text = if self.stage.sample.is_some() {
            format!("{}. O Teste não usa as áreas.", lit(live))
        } else if pieces == 0 {
            format!("{}, sem nenhuma peça", lit(live))
        } else {
            let pieces = count(pieces, "peça", "peças");
            format!("{} • {pieces} com valores próprios", lit(live))
        };
        let text = RichText::new(text).size(12.5).color(t(ui).aviso).strong();
        let button = egui::Button::new(text)
            .frame(false)
            .truncate()
            .min_size(vec2(0., 20.));
        let res = ui.add(button).on_hover_text("Abrir as áreas de corte");
        #[cfg(test)]
        crate::ui::marca(ui, "áreas.aviso", res.rect);
        if res.clicked() && !self.areas.open {
            self.toggle_areas();
        }
    }
    /// Os ajustes da área escolhida, no lugar dos gerais. Devolve se havia uma.
    pub(super) fn area_settings(&mut self, ui: &mut Ui) -> bool {
        if !self.areas.open {
            return false;
        }
        let board = self.sheet_id();
        let Some(mut area) = self.areas.picked(board).cloned() else {
            if !self.areas.list(board).is_empty() {
                ui.label(RichText::new("Ajustes gerais").font(theme::titulo(15.)));
            }
            return false;
        };
        let was = area.clone();
        let c = t(ui);
        let mut back = false;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18., 30.), Sense::hover());
            ui.painter().circle_filled(r.center(), 7., ink(area.number));
            let name = format!("Área {}", area.number);
            #[cfg(test)]
            crate::ui::marca(ui, &format!("áreas.título {}", area.number), r);
            ui.label(RichText::new(name).font(theme::titulo(16.)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let res = act(ui, "Ajustes gerais");
                #[cfg(test)]
                crate::ui::marca(ui, "áreas.voltar", res.rect);
                back = (res.on_hover_text("Volta para os valores do resto da folha")).clicked();
            });
        });
        if !self.areas.is_on(board) {
            ui.colored_label(
                c.aviso,
                "As áreas estão desligadas. Estes valores não valem.",
            );
        }
        let number = area.number;
        let seen = &self.areas.seen;
        let has = seen.pieces.get(&number).copied().unwrap_or(0);
        let moved = seen.moved.get(&number).copied().unwrap_or(0);
        let stops = seen.stops;
        if has == 0 {
            let action = area.action.name().to_lowercase();
            note(
                ui,
                &format!("Nenhuma peça de {action} tem o centro dentro desta área."),
            );
        } else {
            note(ui, &format!("{} nesta área.", count(has, "peça", "peças")));
        }
        if moved > 0 {
            ui.colored_label(
                c.aviso,
                format!(
                    "{} para o outro suporte. Aqui vale o suporte {}.",
                    count(moved, "peça estava marcada", "peças estavam marcadas"),
                    area.holder
                ),
            );
        }
        let model = self.fleet.setup.model.clone();
        // Os valores vêm primeiro, para ficarem à vista em janela baixa.
        let mut now = (area.blade, area.pressure, area.speed, area.passes);
        number_row(ui, &model, &mut now);
        (area.blade, area.pressure, area.speed, area.passes) = now;
        if crate::speed::fine(area.speed) {
            note(ui, FINE);
        }
        let tool = tool_in(&model, area.action, area.holder, area.auto, area.knife);
        if let Some(n) = holder_cards(ui, area.holder, (tool, plain(area.action))) {
            area.holder = n;
            area.plain_tool();
        }
        row(ui, "Ação", |ui| {
            let options = [Action::Cut, Action::Draw, Action::Score].map(|a| (a, a.name()));
            if choice(ui, &mut area.action, &options) {
                area.plain_tool();
            }
        });
        if area.action == Action::Cut {
            let mut chosen = (area.auto, area.knife);
            blades(ui, &model, area.holder, tool, &mut chosen);
            (area.auto, area.knife) = chosen;
        } else {
            row(ui, "Uso", |ui| ui.label(RichText::new(tool).size(12.5)));
        }
        if area.knife.special() {
            let tight = self.smart_view().1;
            smart_settings(ui, area.knife, &mut area.smart, tight);
        }
        let manual = !area.auto || !autoblade(&model);
        if area.action == Action::Cut && manual && !area.knife.special() {
            note(ui, &by_hand(area.blade));
        }
        if stops > 0 {
            ui.colored_label(
                c.aviso,
                format!(
                    "{} no corte para trocar ou regular a lâmina.",
                    count(stops, "pausa", "pausas")
                ),
            );
        }
        if area != was {
            self.keep_areas();
            if let Some(now) = self.areas.picked_mut(board) {
                *now = area;
            }
        }
        ui.add_space(4.);
        if bar(ui, "Apagar a área", true).clicked() {
            self.remove_area();
        }
        if back {
            self.areas.pick(board, None);
        }
        true
    }
}
/// A seta de puxar, com a vista girada de 90 em 90 graus.
fn turned(side: usize, turns: u8) -> CursorIcon {
    match (side + 2 * usize::from(turns % 4)) % 8 {
        0 | 4 => CursorIcon::ResizeNwSe,
        1 | 5 => CursorIcon::ResizeVertical,
        2 | 6 => CursorIcon::ResizeNeSw,
        _ => CursorIcon::ResizeHorizontal,
    }
}

#[test]
fn handles_pull_without_turning_the_area_inside_out() {
    let b = Bounds::between([20.; 2], [60., 50.]);
    let sheet = [100.; 2];
    for (side, at) in handles(b).into_iter().enumerate() {
        let same = stretch(b, side, at, sheet);
        assert_eq!((same.min, same.max), (b.min, b.max), "{side}");
        for to in [[-50.; 2], [500.; 2], [40., 35.]] {
            let r = stretch(b, side, to, sheet);
            assert!(r.size().iter().all(|v| *v >= LEAST), "{side} {r:?}");
            assert!((0..2).all(|i| r.min[i] >= 0. && r.max[i] <= sheet[i]));
        }
    }
    assert_eq!(stretch(b, 3, [80., 0.], sheet).max, [80., 50.]);
    assert_eq!(stretch(b, 0, [5., 9.], sheet).min, [5., 9.]);
    assert_eq!(shift(b, [90., -90.], sheet).max, [100., 30.]);
}
#[test]
fn areas_are_made_moved_and_edited_with_the_mouse() -> Result<()> {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    for size in [[1366., 768.], [780., 480.]] {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let mut app = App::default();
        app.new_design();
        app.doc.size = [200.; 2];
        app.fleet.setup.mat = "no_mat".into();
        for x in [30., 80.] {
            let art = Bounds::between([x, 30.], [x + 20., 50.]).rect();
            app.doc.shapes.push(Shape::new("Peça", vec![art], INK));
        }
        app.saved = app.doc.clone();
        app.panel = Panel::Cut;
        // Começa em Conexão: clicar em uma área leva para Corte.
        app.desktop.send_standard = false;
        let screen = Rect::from_min_size(Pos2::ZERO, size.into());
        let frame = |app: &mut App, events| {
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                app.pressing = ctx.input(|i| i.pointer.primary_down());
                app.held &= app.pressing;
                app.render(ctx);
            });
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let click = |app: &mut App, at: Pos2| {
            frame(app, vec![Event::PointerMoved(at)]);
            frame(app, vec![button(at, true)]);
            frame(app, vec![button(at, false)]);
            frame(app, vec![]);
        };
        let key = |app: &mut App, key| {
            let event = Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            frame(app, vec![event]);
            frame(app, vec![]);
        };
        let spot = |name: &str| crate::ui::marcado(&ctx, name).context(name.to_owned());
        for _ in 0..3 {
            frame(&mut app, vec![]);
        }
        let before = app.doc.clone();
        let board = app.sheet_id();
        let icon = spot("áreas.botão")?;
        click(&mut app, icon.center());
        assert!(app.areas.open && spot("áreas.painel").is_ok());
        let panel = spot("áreas.painel")?;
        let canvas = spot("área")?;
        assert!(canvas.contains_rect(panel) && canvas.contains_rect(icon));
        assert!(!panel.intersects(icon), "{size:?}");
        let paper = spot("papel")?;
        let at = |p: Pt| paper.min + vec2(p[0] as f32, p[1] as f32) * paper.width() / 200.;
        let drag = |app: &mut App, from: Pt, to: Pt| {
            let half = [(from[0] + to[0]) / 2., (from[1] + to[1]) / 2.];
            frame(app, vec![Event::PointerMoved(at(from))]);
            frame(app, vec![button(at(from), true)]);
            frame(app, vec![Event::PointerMoved(at(half))]);
            frame(app, vec![Event::PointerMoved(at(to))]);
            frame(app, vec![button(at(to), false)]);
            frame(app, vec![]);
        };
        // Desenha em volta da primeira peça, sem arrastar a peça.
        drag(&mut app, [20., 20.], [60., 70.]);
        assert!(app.doc == before && app.areas.list(board).len() == 1);
        assert!(app.desktop.send_standard && spot("áreas.título 1").is_ok());
        let b = app.areas.list(board)[0].rect();
        assert!(distance(b.min, [20., 20.]) < 1.5 && distance(b.max, [60., 70.]) < 1.5);
        assert_eq!(app.areas.seen.pieces.get(&1), Some(&1));
        // Puxar uma alça e mover pelo meio.
        drag(&mut app, [60., 70.], [70., 90.]);
        let b = app.areas.list(board)[0].rect();
        assert!(distance(b.max, [70., 90.]) < 1.5, "{b:?}");
        drag(&mut app, [30., 80.], [80., 80.]);
        let b = app.areas.list(board)[0].rect();
        assert!(distance(b.min, [70., 20.]) < 2., "{b:?}");
        app.history(true);
        assert!(distance(app.areas.list(board)[0].rect().min, [20., 20.]) < 1.5);
        // Outra área, e o clique troca os ajustes do painel.
        drag(&mut app, [76., 120.], [120., 160.]);
        assert_eq!(app.areas.picked(board).map(|a| a.number), Some(2));
        click(&mut app, at([25., 80.]));
        assert_eq!(app.areas.picked(board).map(|a| a.number), Some(1));
        let force = spot("número Força")?.center();
        frame(&mut app, vec![Event::PointerMoved(force)]);
        frame(&mut app, vec![button(force, true)]);
        for step in [20., 40., 60.] {
            frame(&mut app, vec![Event::PointerMoved(force + vec2(step, 0.))]);
        }
        frame(&mut app, vec![button(force + vec2(60., 0.), false)]);
        frame(&mut app, vec![]);
        let mine = app.areas.list(board)[0].pressure;
        assert!(mine > app.doc.pressure, "{mine} {force:?} {screen:?}");
        assert_eq!(
            app.areas.list(board)[1].pressure,
            app.doc.pressure,
            "{size:?}"
        );
        // Clicar fora volta para os ajustes gerais.
        click(&mut app, at([150., 190.]));
        assert!(app.areas.picked(board).is_none() && app.doc == before);
        // Ligar vale na hora, e o aviso fica à vista com o modo fechado.
        assert!(app.areas.live(board).is_empty() && app.send_setup().areas.is_empty());
        let on = spot("áreas.ligar")?;
        click(&mut app, on.lerp_inside(vec2(0.75, 0.5)));
        assert_eq!(app.send_setup().areas.len(), 2);
        click(&mut app, icon.center());
        assert!(!app.areas.open && app.areas.live(board).len() == 2);
        assert!(canvas.left() > spot("áreas.aviso")?.right());
        // Com o modo fechado, a peça volta a ser arrastada.
        drag(&mut app, [35., 45.], [45., 55.]);
        assert!(app.doc != before);
        app.history(true);
        // Delete apaga só a área, e Esc sai.
        click(&mut app, icon.center());
        click(&mut app, at([25., 80.]));
        key(&mut app, Key::Delete);
        assert!(app.doc == before && app.areas.list(board).len() == 1);
        key(&mut app, Key::Escape);
        assert!(!app.areas.open);
        // Em volta da peça escolhida.
        app.sel = vec![1];
        click(&mut app, icon.center());
        let new = spot("áreas.nova")?.center();
        click(&mut app, new);
        let made = app.areas.picked(board).context("área")?.rect();
        assert_eq!((made.min, made.max), ([78., 28.], [102., 52.]));
        // Com a saída espelhada, a área segue o cursor na tela.
        app.fleet.setup.mirror_x = true;
        frame(&mut app, vec![]);
        drag(&mut app, [30., 140.], [70., 180.]);
        let b = app.areas.picked(board).context("área")?.rect();
        assert!(distance(b.min, [130., 140.]) < 1.5, "{b:?}");
        assert!(app.doc == before);
    }
    Ok(())
}
