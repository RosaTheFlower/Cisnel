// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::icons::Icon;
use crate::shell::edit_sections::{amount, bar, choice, icon_tile, share, tabs, title};
use egui::{Rect, Sense, StrokeKind};

const COLS: usize = 12;
/// Neutros na primeira linha; nas outras, um matiz por coluna, do mais forte ao mais claro.
const SWATCHES: usize = COLS * 6;
const HUES: [Color; COLS] = [
    [200, 30, 60],
    [232, 92, 74],
    [224, 120, 20],
    [242, 183, 5],
    [150, 160, 40],
    [70, 140, 60],
    [0, 128, 112],
    [40, 110, 190],
    [67, 56, 160],
    [122, 72, 180],
    [166, 63, 126],
    [112, 72, 50],
];

fn swatch(index: usize) -> Option<Color> {
    let col = index % COLS;
    match index / COLS {
        0 => (col != 0).then(|| [((COLS - 1 - col) * 255 / (COLS - 2)) as u8; 3]),
        row => {
            let tint = [0u16, 0, 20, 40, 60, 78][row];
            Some(HUES[col].map(|v| (v as u16 + (255 - v as u16) * tint / 100) as u8))
        }
    }
}

fn hex([r, g, b]: Color) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn parse_hex(text: &str) -> Option<Color> {
    let s = text.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

pub(super) fn fillable(shape: &Shape) -> bool {
    !shape.locked && !shape.paths.is_empty() && shape.paths.iter().all(closed)
}

pub(super) fn solid(shape: &mut Shape, color: Option<Color>) {
    if !fillable(shape) {
        return;
    }
    if shape.raster.is_some() && color.is_none() {
        // Sem cor, a imagem volta a mostrar as dela.
        shape.undye();
        return;
    }
    // A stroke-only path stores its stroke in color. A filled one uses edge.
    if let Some(c) = color {
        if !shape.fill && shape.raster.is_none() {
            shape.appearance.edge = Some(shape.color);
        }
        shape.color = c;
    } else if shape.fill {
        shape.color = shape.appearance.edge.take().unwrap_or(shape.color);
    }
    shape.fill = color.is_some();
    let style = &mut shape.appearance;
    style.gradient = None;
    style.gradient_stops.clear();
    style.gradient_alpha.clear();
    style.radial_gradient = None;
    shape.dye();
}

fn remember(colors: &mut Vec<Color>, color: Color) {
    colors.retain(|c| *c != color);
    colors.insert(0, color);
    colors.truncate(10);
}

#[derive(Default, Clone)]
struct FillState {
    tab: usize,
    palette: Option<String>,
    name: String,
    hex: String,
    dragging: bool,
    recent: Option<Color>,
}

/// Amostra clicável. Sem cor, aparece como papel riscado nos dois temas.
fn sample(ui: &mut Ui, r: Rect, color: Option<Color>, on: bool) -> bool {
    let response = ui.allocate_rect(r, Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 4., color.map_or(theme::CLARO.painel, rgb));
    if color.is_none() {
        p.line_segment(
            [
                r.left_bottom() + vec2(2., -2.),
                r.right_top() + vec2(-2., 2.),
            ],
            Stroke::new(1.5_f32, theme::CLARO.erro),
        );
    }
    let c = t(ui);
    let border = match (on, response.hovered()) {
        (true, _) => Stroke::new(2.5_f32, c.primaria),
        (_, true) => Stroke::new(1.5_f32, c.tinta),
        _ => Stroke::new(1_f32, c.contorno),
    };
    p.rect_stroke(r, 4., border, StrokeKind::Inside);
    if on {
        // Um fio claro separa a marca da cor quando as duas se parecem.
        let line = Stroke::new(1_f32, c.painel);
        p.rect_stroke(r.shrink(2.5), 2., line, StrokeKind::Inside);
    }
    response
        .on_hover_text(color.map_or_else(|| "Sem cor".into(), hex))
        .clicked()
}
/// Cores em doze colunas. Devolve a posição escolhida.
fn grid(
    ui: &mut Ui,
    count: usize,
    color: impl Fn(usize) -> Option<Color>,
    current: Option<Option<Color>>,
) -> Option<usize> {
    let side = (ui.available_width() / COLS as f32).floor();
    let rows = count.div_ceil(COLS) as f32;
    let (area, _) = ui.allocate_exact_size(vec2(side * COLS as f32, side * rows), Sense::hover());
    let mut picked = None;
    // A cor atual pode se repetir na grade: só a primeira fica marcada.
    let marked = current.and_then(|now| (0..count).find(|&i| color(i) == now));
    for index in 0..count {
        let at = vec2((index % COLS) as f32, (index / COLS) as f32) * side;
        let r = Rect::from_min_size(area.min + at, Vec2::splat(side)).shrink(1.);
        if sample(ui, r, color(index), marked == Some(index)) {
            picked = Some(index);
        }
        #[cfg(test)]
        crate::ui::marca(ui, &format!("cor {index}"), r);
    }
    picked
}

/// Botão que abre o seletor.
pub(super) fn color_button(ui: &mut Ui, color: &mut Color) -> egui::Response {
    crate::shell::color_picker::button(ui, color)
}
/// A grade sem a opção "sem cor", para os seletores soltos.
pub(crate) fn samples(ui: &mut Ui, now: Color) -> Option<Color> {
    let color = |i| match i {
        0 => Some([255; 3]),
        1 => Some([242; 3]),
        i => swatch(i),
    };
    grid(ui, SWATCHES, color, Some(Some(now))).and_then(color)
}
/// A mesma grade, com o quadrado riscado na frente.
pub(crate) fn samples_or_none(ui: &mut Ui, now: Option<Color>) -> Option<Option<Color>> {
    grid(ui, SWATCHES, swatch, Some(now)).map(swatch)
}
/// Paleta completa em grade. Devolve `Some(None)` ao escolher "sem cor".
pub(super) fn palette_grid(ui: &mut Ui, current: Option<Color>) -> Option<Option<Color>> {
    let mut picked = grid(ui, SWATCHES, swatch, Some(current)).map(swatch);
    ui.horizontal(|ui| {
        let mut c = current.unwrap_or(INK);
        if color_button(ui, &mut c).changed() {
            picked = Some(Some(c));
        }
        ui.label(RichText::new("Escolher outra cor").size(12.5));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            note(ui, &current.map_or_else(|| "Sem cor".into(), hex));
        });
    });
    picked
}

struct Pick(usize, usize);

fn eyedropper(ui: &mut Ui) -> Option<Color> {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.), Sense::drag());
    let response = response
        .on_hover_text("Arraste até uma cor nesta janela e solte para usá-la")
        .on_hover_cursor(egui::CursorIcon::Crosshair);
    let c = t(ui);
    let edge = Stroke::new(1_f32, c.contorno);
    ui.painter()
        .rect(rect, theme::RAIO, c.elevado, edge, StrokeKind::Inside);
    let ink = theme::face(ui, rect, false, response.hovered(), true);
    crate::icons::paint(ui.painter(), rect.center(), 18., Icon::Dropper, ink);
    if response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    if response.drag_stopped()
        && let Some(pos) = ui.ctx().pointer_interact_pos()
        && ui.ctx().screen_rect().contains(pos)
    {
        let px = pos.to_vec2() * ui.ctx().pixels_per_point();
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
                Pick(px.x as usize, px.y as usize),
            )));
    }
    ui.input(|input| {
        input.events.iter().find_map(|event| {
            let egui::Event::Screenshot {
                image, user_data, ..
            } = event
            else {
                return None;
            };
            let &Pick(x, y) = user_data.data.as_ref()?.downcast_ref()?;
            (x < image.width() && y < image.height()).then(|| {
                let c = image[(x, y)];
                [c.r(), c.g(), c.b()]
            })
        })
    })
}

/// Cores intermediárias, opacidade por cor e centro do degradê.
fn gradient_details(ui: &mut Ui, style: &mut Appearance, start: Color, end: Color) {
    let stops = &mut style.gradient_stops;
    let mut alphas = style.gradient_alpha.clone();
    alphas.resize(stops.len() + 2, 100);
    ui.label("Opacidade das cores");
    ui.horizontal(|ui| {
        let last = alphas.len() - 1;
        for (label, i) in [("Início", 0), ("Fim", last)] {
            ui.label(label);
            ui.add(
                egui::DragValue::new(&mut alphas[i])
                    .range(0..=100)
                    .suffix("%"),
            );
        }
    });
    let mut remove = None;
    for (i, (p, color)) in stops.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            color_button(ui, color);
            ui.add(
                egui::DragValue::new(&mut alphas[i + 1])
                    .range(0..=100)
                    .suffix("%"),
            )
            .on_hover_text("Opacidade da cor");
            let mut percent = *p * 100.;
            if ui
                .add(
                    egui::DragValue::new(&mut percent)
                        .range(0.0..=100.)
                        .speed(0.25)
                        .suffix(" %"),
                )
                .changed()
            {
                *p = percent / 100.;
            }
            if ui.small_button("−").on_hover_text("Remover cor").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        stops.remove(i);
        alphas.remove(i + 1);
    }
    for i in 1..stops.len() {
        let mut j = i;
        while j > 0 && stops[j].0 < stops[j - 1].0 {
            stops.swap(j, j - 1);
            alphas.swap(j + 1, j);
            j -= 1;
        }
    }
    if stops.len() < 64 && crate::shell::edit_sections::act(ui, "+ Cor intermediária").clicked() {
        let mut prev = (0., start);
        let mut best = (0., 0, (0., start));
        for (i, next) in stops.iter().copied().chain([(1., end)]).enumerate() {
            let gap = next.0 - prev.0;
            if gap > best.0 {
                let mid = std::array::from_fn(|i| prev.1[i].midpoint(next.1[i]));
                best = (gap, i, (prev.0 + gap * 0.5, mid));
            }
            prev = next;
        }
        stops.insert(best.1, best.2);
        alphas.insert(best.1 + 1, alphas[best.1].midpoint(alphas[best.1 + 1]));
    }
    if alphas.iter().all(|&v| v == 100) {
        alphas.clear();
    }
    style.gradient_alpha = alphas;
    if let Some(params) = &mut style.radial_gradient {
        for (i, label) in ["Centro X", "Centro Y", "Raio X", "Raio Y"]
            .iter()
            .enumerate()
        {
            let mut value = params[i] * 100.;
            ui.horizontal(|ui| {
                ui.label(*label);
                if ui
                    .add(
                        egui::DragValue::new(&mut value)
                            .speed(0.5)
                            .range(if i < 2 { -1000. } else { 0.01 }..=1000.)
                            .suffix("%"),
                    )
                    .changed()
                {
                    params[i] = value / 100.;
                }
            });
        }
        if crate::shell::edit_sections::act(ui, "Centralizar e redefinir raios").clicked() {
            *params = [0.5; 4];
        }
    } else {
        // O ângulo fica no alto da aba; aqui, só os quatro sentidos.
        ui.horizontal(|ui| {
            let size = share(ui, 4, 30.);
            for (icon, tip, angle) in [
                (Icon::ArrowRight, "Para a direita", 0.),
                (Icon::ArrowDown, "Para baixo", 90.),
                (Icon::ArrowLeft, "Para a esquerda", 180.),
                (Icon::ArrowUp, "Para cima", 270.),
            ] {
                let on = style.gradient_angle == angle;
                if icon_tile(ui, icon, tip, true, on, size) {
                    style.gradient_angle = angle;
                }
            }
        });
    }
}

/// Código da cor. Devolve a cor assim que ele fica completo.
fn hex_field(ui: &mut Ui, state: &mut FillState, current: Color) -> Option<Color> {
    let id = ui.make_persistent_id("fill-hex");
    if !ui.memory(|m| m.has_focus(id)) {
        state.hex = hex(current);
    }
    let response = ui.add(
        egui::TextEdit::singleline(&mut state.hex)
            .id(id)
            .desired_width(ui.available_width() - 44.)
            .min_size(vec2(0., 30.))
            .vertical_align(Align::Center)
            .char_limit(7),
    );
    let color = parse_hex(&state.hex);
    if color.is_none() {
        let line = Stroke::new(1.5_f32, t(ui).erro);
        ui.painter()
            .rect_stroke(response.rect, theme::RAIO, line, StrokeKind::Inside);
        response.on_hover_text("Use seis dígitos hexadecimais, por exemplo #23AABB.");
        return None;
    }
    let changed = response.changed();
    response.on_hover_text("Código da cor (HEX)");
    color.filter(|_| changed)
}

impl App {
    pub(super) fn fill_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        let id = ui.make_persistent_id("fill-panel");
        let mut state: FillState = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
        let selected = self
            .sel
            .iter()
            .map(|&i| &self.doc.shapes[i])
            .find(|s| fillable(s));
        let image = selected.is_some_and(|s| s.raster.is_some());
        // Uma imagem só tem cor quando a pessoa pintou por cima dela.
        let filled = selected.map_or(!self.settings.outline_only, |s| {
            if image { s.undyed.is_some() } else { s.fill }
        });
        let current = selected
            .filter(|s| s.fill || image)
            .map_or(self.color, |s| {
                let own = s.raster.as_ref().and_then(|r| r.outline_ready());
                own.map_or(s.color, |o| o.color)
            });
        let initial = selected.map_or(100, |s| {
            if image {
                s.appearance.opacity
            } else {
                s.appearance.fill_opacity
            }
        });
        let mut opacity = initial;
        let mut chosen = None;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(44., 30.), Sense::hover());
            if sample(ui, r, filled.then_some(current), false) && filled {
                chosen = Some(Some(current));
            }
            if let Some(c) = hex_field(ui, &mut state, current) {
                chosen = Some(Some(c));
            }
            if let Some(c) = eyedropper(ui) {
                chosen = Some(Some(c));
            }
        });
        if !self.settings.recent_fills.is_empty() {
            title(ui, "Usadas há pouco");
            let recent = self.settings.recent_fills.clone();
            if let Some(i) = grid(ui, recent.len().min(COLS), |i| Some(recent[i]), None) {
                chosen = Some(Some(recent[i]));
            }
        }
        if chosen.is_some() {
            // Uma cor escolhida aqui em cima é lisa: a seção mostra a aba dela.
            state.tab = 0;
        }
        ui.add_space(2.);
        tabs(
            ui,
            &mut state.tab,
            &[
                (Icon::Solid, "Cor"),
                (Icon::Gradient, "Degradê"),
                (Icon::Texture, "Textura"),
            ],
        );
        match state.tab {
            0 => {
                let now = Some(filled.then_some(current));
                if let Some(i) = grid(ui, SWATCHES, swatch, now) {
                    chosen = Some(swatch(i));
                }
                ui.add_enabled_ui(selected.is_some(), |ui| {
                    amount(ui, "Opacidade", &mut opacity, 0. ..=100., "%", 0);
                });
                if image && filled && bar(ui, "Voltar às cores da imagem", true).clicked() {
                    chosen = Some(None);
                }
                title(ui, "Escolher outra cor");
                let mut color = rgb(current);
                if super::color_strip::spectrum(ui, &mut color) {
                    chosen = Some(Some([color.r(), color.g(), color.b()]));
                }
                if let Some(c) = self.saved_palettes(ui, &mut state, current) {
                    chosen = Some(Some(c));
                }
            }
            1 => self.gradient_panel(ui),
            _ => {
                self.texture_ui(ui);
                if bar(ui, "Traço à mão e pontos…", true).clicked() {
                    self.panel = Panel::Image;
                    self.desktop.section = Some(sections::TRACO);
                }
            }
        }
        let held = ui.input(|i| i.pointer.primary_down());
        if chosen.is_some() || opacity != initial {
            if self.sel.is_empty() || self.sel.iter().any(|&i| fillable(&self.doc.shapes[i])) {
                if let Some(fill) = chosen {
                    state.recent = fill;
                }
                self.apply_fill_edit(
                    chosen,
                    (opacity != initial).then_some(opacity),
                    !state.dragging,
                );
            }
            state.dragging = held;
        }
        if !held {
            if let Some(c) = state.recent.take() {
                remember(&mut self.settings.recent_fills, c);
            }
            state.dragging = false;
        }
        ui.data_mut(|d| d.insert_temp(id, state));
    }
    /// Paletas que a pessoa montou. Fecham a seção para não disputar com a paleta pronta.
    fn saved_palettes(
        &mut self,
        ui: &mut Ui,
        state: &mut FillState,
        current: Color,
    ) -> Option<Color> {
        title(ui, "Minhas paletas");
        let mut chosen = None;
        let saved = &self.settings.fill_palettes;
        if !saved.is_empty() {
            egui::ComboBox::from_id_salt("fill-palettes")
                .selected_text(state.palette.as_deref().unwrap_or("Escolher paleta"))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for name in saved.keys() {
                        ui.selectable_value(&mut state.palette, Some(name.clone()), name);
                    }
                });
            if let Some(colors) = state.palette.as_ref().and_then(|name| saved.get(name))
                && let Some(i) = grid(ui, colors.len().min(84), |i| Some(colors[i]), None)
            {
                chosen = Some(colors[i]);
            }
        }
        ui.horizontal(|ui| {
            let name = ui.add(
                egui::TextEdit::singleline(&mut state.name)
                    .desired_width(ui.available_width() - 50.)
                    .min_size(vec2(0., 28.))
                    .vertical_align(Align::Center)
                    .char_limit(48)
                    .hint_text("Nome da paleta"),
            );
            let tip = "Cria uma paleta com a cor atual e as recentes, ou junta a cor atual à paleta escolhida";
            let add = icon_tile(ui, Icon::Plus, tip, true, false, vec2(34., 28.));
            if !(add || name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                return;
            }
            let title = state.name.trim();
            if let Some(key) = (!title.is_empty())
                .then(|| title.to_owned())
                .or_else(|| state.palette.clone())
            {
                let colors = self
                    .settings
                    .fill_palettes
                    .entry(key.clone())
                    .or_insert_with(|| self.settings.recent_fills.clone());
                colors.retain(|c| *c != current);
                colors.insert(0, current);
                colors.truncate(84);
                state.palette = Some(key);
                state.name.clear();
            } else {
                name.request_focus();
            }
        });
        chosen
    }

    fn gradient_panel(&mut self, ui: &mut Ui) {
        if self.sel.is_empty() {
            ui.label("Selecione uma forma fechada para aplicar um degradê.");
            return;
        }
        if !self.sel.iter().all(|&i| fillable(&self.doc.shapes[i])) {
            ui.label("O degradê precisa de formas fechadas.");
            return;
        }
        let first = &self.doc.shapes[self.sel[0]];
        let mut start = if first.fill { first.color } else { self.color };
        let mut end = first.appearance.gradient.unwrap_or([255; 3]);
        let mut angle = first.appearance.gradient_angle;
        let kind = match &first.appearance {
            a if a.gradient.is_none() => 0,
            a => 1 + usize::from(a.radial_gradient.is_some()),
        };
        let mut wanted = kind;
        let kinds = [(0, "Sem degradê"), (1, "Reto"), (2, "Redondo")];
        choice(ui, &mut wanted, &kinds);
        if kind > 0 && wanted == 0 {
            self.change(|s| {
                if s.raster.is_none() || !s.undye() {
                    solid(s, Some(s.color));
                }
            });
            return;
        }
        let radial = wanted == 2;
        let mut changed = wanted != kind;
        ui.horizontal(|ui| {
            ui.label("Início");
            changed |= color_button(ui, &mut start).changed();
            ui.add_space(12.);
            ui.label("Fim");
            changed |= color_button(ui, &mut end).changed();
        });
        if !radial {
            changed |= amount(ui, "Ângulo", &mut angle, 0. ..=360., "°", 0);
        }
        if changed {
            self.change(|s| {
                if !s.fill {
                    solid(s, Some(start));
                }
                s.color = start;
                s.appearance.gradient = Some(end);
                s.appearance.gradient_angle = angle;
                s.appearance.radial_gradient =
                    radial.then_some(s.appearance.radial_gradient.unwrap_or([0.5; 4]));
                s.dye();
            });
        }
        let first = &self.doc.shapes[self.sel[0]];
        if let Some(end) = first.appearance.gradient {
            let (mut style, start) = (first.appearance.clone(), first.color);
            let old = style.clone();
            ui.collapsing("Cores e opacidade", |ui| {
                gradient_details(ui, &mut style, start, end);
            });
            if style != old {
                self.change(|s| {
                    let a = &mut s.appearance;
                    a.gradient_stops.clone_from(&style.gradient_stops);
                    a.gradient_alpha.clone_from(&style.gradient_alpha);
                    a.radial_gradient = style.radial_gradient;
                    a.gradient_angle = style.gradient_angle;
                    s.dye();
                });
            }
        }
    }

    fn apply_fill_edit(
        &mut self,
        chosen: Option<Option<Color>>,
        opacity: Option<u8>,
        checkpoint: bool,
    ) {
        if self.sel.is_empty() {
            if let Some(fill) = chosen {
                self.set_new_fill(fill);
            }
            return;
        }
        if checkpoint {
            self.checkpoint();
        }
        for &i in &self.sel {
            let shape = &mut self.doc.shapes[i];
            if !fillable(shape) {
                continue;
            }
            if let Some(fill) = chosen {
                solid(shape, fill);
            }
            if let Some(value) = opacity {
                if shape.raster.is_some() {
                    shape.appearance.opacity = value;
                } else {
                    shape.appearance.fill_opacity = value;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_and_hex_round_trip() {
        assert_eq!(swatch(0), None);
        assert_eq!(swatch(1), Some([255; 3]));
        assert_eq!(swatch(COLS - 1), Some([0; 3]));
        assert_eq!(swatch(COLS), Some([200, 30, 60]));
        assert_eq!(parse_hex("#ab09FC"), Some([171, 9, 252]));
        for i in 1..SWATCHES {
            let c = swatch(i).unwrap();
            assert_eq!(parse_hex(&hex(c)), Some(c));
        }
        assert_eq!(parse_hex("ab09fC"), Some([171, 9, 252]));
        assert_eq!(parse_hex("ééé"), None);
        let mut recent = vec![];
        for i in 0..11 {
            remember(&mut recent, [i; 3]);
        }
        remember(&mut recent, [6; 3]);
        assert_eq!(recent.len(), 10);
        assert_eq!(recent[0], [6; 3]);
        assert_eq!(recent.iter().filter(|&&c| c == [6; 3]).count(), 1);
    }

    #[test]
    fn selection_fill_keeps_drawing_defaults_and_independent_opacities() {
        let mut app = App {
            color: INK,
            ..App::default()
        };
        app.settings.outline_only = true;
        let mut s = Shape::new(
            "Teste",
            vec![Bounds::between([0., 0.], [5., 5.]).rect()],
            INK,
        );
        s.appearance.opacity = 61;
        s.appearance.stroke_opacity = 42;
        s.appearance.fill_opacity = 27;
        app.doc.shapes.push(s);
        app.sel.push(0);
        app.apply_fill_edit(Some(Some(TEAL)), None, true);
        assert_eq!(app.doc.shapes[0].color, TEAL);
        assert_eq!(app.doc.shapes[0].appearance.fill_opacity, 27);
        assert_eq!(app.color, INK);
        assert!(app.settings.outline_only);
        app.apply_fill_edit(None, Some(80), true);
        app.apply_fill_edit(None, Some(75), false);
        let style = &app.doc.shapes[0].appearance;
        assert_eq!(
            (style.opacity, style.stroke_opacity, style.fill_opacity),
            (61, 42, 75)
        );
        app.history(true);
        assert_eq!(app.doc.shapes[0].appearance.fill_opacity, 27);
        app.apply_fill_edit(Some(Some(TEAL)), None, true);
        assert_eq!(app.color, TEAL);
        assert!(!app.settings.outline_only);
    }

    #[test]
    fn a_new_shape_always_keeps_contour_or_fill() {
        let mut app = App::default();
        app.set_new_fill(Some(TEAL));
        app.set_new_edge(None);
        assert_eq!((app.new_edge(), app.settings.outline_only), (None, false));
        app.set_new_fill(None);
        assert!(app.new_edge().is_some() && app.settings.outline_only);
        app.set_new_edge(None);
        assert_eq!((app.new_edge(), app.settings.outline_only), (None, false));
        app.set_new_edge(Some(INK));
        assert_eq!(app.new_edge(), Some(INK));
    }

    #[test]
    fn fill_preserves_the_stroke_and_skips_open_paths() {
        let mut s = Shape::new(
            "Teste",
            vec![Bounds::between([0., 0.], [5., 5.]).rect()],
            INK,
        );
        s.fill = false;
        s.appearance.gradient = Some([255; 3]);
        s.appearance.fill_opacity = 60;
        solid(&mut s, Some(TEAL));
        assert!(s.fill);
        assert_eq!(s.appearance.edge, Some(INK));
        assert_eq!(s.appearance.gradient, None);
        assert_eq!(s.appearance.fill_opacity, 60);
        solid(&mut s, None);
        assert!(!s.fill);
        assert_eq!(s.color, INK);
        s.paths[0].pop();
        let before = s.clone();
        solid(&mut s, Some(TEAL));
        assert_eq!(s, before);
    }
}
