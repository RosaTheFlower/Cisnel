// SPDX-License-Identifier: GPL-3.0-or-later
//! Os controles do estilo da linha: cor, espessura e tracejado, só com desenhos. A barra de
//! cima, a seção Contorno e os trechos de Nós e caminhos usam os mesmos.
use super::*;
use crate::looks::{LineLook, STYLES, Target, style_name};
use crate::shell::edit_sections::{act, share, tile, title};
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, Ui, vec2};

const PT: f32 = 72. / 25.4;
/// Espessuras prontas, em pontos.
const WEIGHTS: [f32; 9] = [0., 0.25, 0.5, 1., 2., 3., 5., 8., 12.];

/// Um pedaço da linha com este tracejado, do tamanho do desenho.
pub(crate) fn sample(p: &egui::Painter, r: Rect, dash: &[f32], width: f32, ink: Color32) {
    let line = Stroke::new(width, ink);
    let y = r.center().y;
    if dash.is_empty() {
        p.hline(r.x_range(), y, line);
        return;
    }
    // Duas repetições cabem, sem que um ponto suma ou o traço vire uma linha inteira.
    let turn: f32 = dash.iter().sum();
    let k = (r.width() / (2.4 * turn)).clamp(1.2, 4.);
    let mut x = r.left();
    for pair in dash.chunks_exact(2).cycle() {
        let end = x + (pair[0] * k).max(width);
        p.hline(x..=end.min(r.right()), y, line);
        x = end + (pair[1] * k).max(1.5);
        if x >= r.right() {
            break;
        }
    }
}
/// Traço e espaço de cada par, em mm.
fn measures(ui: &mut Ui, dash: &mut Vec<f32>) {
    let mut remove = None;
    let count = dash.len() / 2;
    egui::Grid::new("dash-pattern")
        .spacing(vec2(5., 3.))
        .show(ui, |ui| {
            ui.label("Traço (mm)");
            ui.label("Intervalo (mm)");
            ui.end_row();
            for (i, pair) in dash.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                for value in pair {
                    ui.add(
                        egui::DragValue::new(value)
                            .range(0.01..=1000.)
                            .speed(0.05)
                            .max_decimals(3)
                            .custom_formatter(|v, _| {
                                let text = format!("{v:.3}");
                                text.trim_end_matches('0')
                                    .trim_end_matches('.')
                                    .replace('.', ",")
                            })
                            .custom_parser(|text| text.trim().replace(',', ".").parse().ok()),
                    );
                }
                if count > 1 && ui.small_button("−").on_hover_text("Remover par").clicked() {
                    remove = Some(2 * i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        dash.drain(i..i + 2);
    }
    if dash.len() < 64 && act(ui, "+ Adicionar par").clicked() {
        dash.extend_from_within(dash.len() - 2..);
    }
}
/// Todos os estilos em desenho, e as medidas do escolhido.
pub(crate) fn style_grid(ui: &mut Ui, dash: &mut Vec<f32>) {
    for row in STYLES.chunks(3) {
        ui.horizontal(|ui| {
            let cell = share(ui, 3, 30.);
            for (name, pattern) in row {
                if tile(ui, name, true, dash == pattern, cell, |p, r, ink| {
                    sample(p, r.shrink2(vec2(9., 0.)), pattern, 2., ink);
                }) {
                    *dash = pattern.to_vec();
                }
            }
        });
    }
    if !dash.is_empty() {
        measures(ui, dash);
    }
}
/// Uma linha do menu, com o desenho e o nome.
fn row(
    ui: &mut Ui,
    name: &str,
    on: bool,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(214., 26.), Sense::click());
    crate::help::info(&res, || {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name)
    });
    let ink = theme::face(ui, r, on, res.hovered(), true);
    let p = ui.painter();
    paint(
        p,
        Rect::from_center_size(r.left_center() + vec2(44., 0.), vec2(68., 18.)),
        ink,
    );
    let at = r.left_center() + vec2(90., 0.);
    p.text(
        at,
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(12.5),
        ink,
    );
    res.clicked()
}
fn weight_icon(p: &egui::Painter, r: Rect) {
    let ink = theme::of(p.ctx()).tinta;
    for (y, w) in [(3., 1_f32), (8., 2.5), (15., 4.5)] {
        p.hline(r.x_range(), r.top() + y, Stroke::new(w, ink));
    }
}
fn points(pt: f32) -> String {
    if pt == 0. {
        "Fina".into()
    } else {
        format!("{pt} pt").replace('.', ",")
    }
}
/// Cor, espessura e tracejado em três desenhos com escolhas embaixo. `rest` é a cor que volta
/// quando a linha estava sem cor. Devolve se a cor mudou e se o resto mudou.
fn cells(ui: &mut Ui, color: &mut Option<Color>, look: &mut LineLook, rest: Color) -> [bool; 2] {
    use crate::shell::command_bar::{dropdown, ring, thickness};
    let was = look.clone();
    let mut dyed = false;
    let line = color.map(crate::ui::rgb);
    dropdown(
        ui,
        18.,
        "Cor do contorno",
        |p, r| ring(p, r, line),
        |ui| dyed = crate::shell::color_picker::body_or_none(ui, color, rest),
    );
    let mut pt = look.width * PT;
    let mut set = false;
    dropdown(ui, 18., "Espessuras prontas", weight_icon, |ui| {
        ui.spacing_mut().item_spacing.y = 2.;
        for w in WEIGHTS {
            let on = (pt - w).abs() < 0.005;
            if row(ui, &points(w), on, |p, r, ink| {
                p.hline(
                    r.x_range(),
                    r.center().y,
                    Stroke::new((w * 1.2).max(1.), ink),
                );
            }) {
                pt = w;
                set = true;
                ui.memory_mut(egui::Memory::close_popup);
            }
        }
    });
    set |= thickness(ui, &mut pt);
    if set {
        look.width = pt / PT;
    }
    let dash = look.dash.clone();
    let tip = "Estilo do contorno";
    dropdown(
        ui,
        30.,
        tip,
        |p, r| sample(p, r, &dash, 2.5, theme::of(p.ctx()).tinta),
        |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            let tall = (ui.ctx().screen_rect().height() - 130.).max(120.);
            egui::ScrollArea::vertical()
                .max_height(tall)
                .show(ui, |ui| {
                    for (name, pattern) in STYLES {
                        if row(ui, name, dash == pattern, |p, r, ink| {
                            sample(p, r, pattern, 2., ink);
                        }) {
                            look.dash = pattern.to_vec();
                            ui.memory_mut(egui::Memory::close_popup);
                        }
                    }
                    if !look.dash.is_empty() {
                        title(ui, style_name(&look.dash));
                        measures(ui, &mut look.dash);
                    }
                });
        },
    );
    [dyed, *look != was]
}
impl App {
    /// Os três controles para as peças escolhidas, para as linhas ou para um trecho.
    pub(crate) fn look_cells(&mut self, ui: &mut Ui, target: &Target) {
        let Some((mut look, lined)) = self.seen_look(target) else {
            return;
        };
        let was = look.clone();
        let mut color = lined.then_some(look.color);
        let rest = self.desktop.line_color;
        let [dyed, changed] = cells(ui, &mut color, &mut look, rest);
        if dyed {
            self.dye_line(target, color);
        }
        if changed {
            self.set_look(target, &was, &look);
        }
    }
    /// Leva ao alvo só o que mudou entre os dois estilos.
    pub(crate) fn set_look(&mut self, target: &Target, was: &LineLook, now: &LineLook) {
        // Escolher um traço em uma peça sem linha faz a linha aparecer.
        let shows = now.width != was.width || now.dash != was.dash && !now.dash.is_empty();
        self.restyle(target, shows, |l| {
            if now.width != was.width {
                l.width = now.width;
            }
            if now.dash != was.dash {
                l.dash.clone_from(&now.dash);
            }
            if now.cap != was.cap {
                l.cap = now.cap;
            }
            if now.join != was.join {
                l.join = now.join;
            }
            if now.opacity != was.opacity {
                l.opacity = now.opacity;
            }
        });
    }
    pub(crate) fn dye_line(&mut self, target: &Target, color: Option<Color>) {
        match (color, target) {
            (Some(c), _) => self.restyle(target, true, |l| l.color = c),
            (None, Target::Pieces) => self.set_edge(None),
            (None, _) => {
                self.message = "Para tirar a linha, escolha a peça inteira.".into();
            }
        }
    }
    /// Os mesmos três controles, para as próximas formas.
    pub(crate) fn next_look(&mut self, ui: &mut Ui) {
        let mut color = self.new_edge();
        let mut look = self.desktop.look();
        let rest = self.desktop.line_color;
        let [dyed, changed] = cells(ui, &mut color, &mut look, rest);
        if dyed {
            self.set_new_edge(color);
        }
        if changed {
            self.desktop.line_pt = look.width * PT;
            self.desktop.line_dash = look.dash;
        }
    }
}
impl crate::shell::Desktop {
    pub(crate) fn look(&self) -> LineLook {
        LineLook {
            color: self.line_color,
            width: self.line_pt / PT,
            dash: self.line_dash.clone(),
            ..Default::default()
        }
    }
}
