// SPDX-License-Identifier: GPL-3.0-or-later
//! Seção Formas prontas: escolhe a forma e muda pontas, lados e cantos, antes ou depois de
//! desenhar.
use super::edit_sections::{amount, tile, title};
use super::*;
use crate::figures::{self, Figure, KINDS};
use egui::Rect;

/// Desenho de uma forma dentro de `r`, com os valores de fábrica e a linha dos ícones.
pub(crate) fn draw(p: &egui::Painter, r: Rect, kind: u8, ink: Color32) {
    const SIDE: f64 = 100.;
    let mut values = figures::usual(kind);
    if kind == figures::ROUNDED {
        // O raio é em milímetros, e o quadro da miniatura tem 100.
        values[0] = 28.;
    }
    // Um quadrado deixaria irreconhecíveis as formas que costumam ser largas ou estreitas.
    let size = match figures::KINDS[usize::from(kind)].name {
        "Nuvem" => [SIDE, SIDE * 0.62],
        "Semicírculo" => [SIDE, SIDE * 0.52],
        "Meia-lua" => [SIDE * 0.62, SIDE],
        "Seta" | "Seta dupla" => [SIDE, SIDE * 0.8],
        "Faixa" => [SIDE, SIDE * 0.55],
        _ => [SIDE; 2],
    };
    let from = size.map(|v| (SIDE - v) / 2.);
    let b = Bounds::between(from, [from[0] + size[0], from[1] + size[1]]);
    let place = |[x, y]: Pt| r.min + vec2((x / SIDE) as f32, (y / SIDE) as f32) * r.size();
    for c in Figure::new(kind, values, b).contours() {
        let line: Vec<_> = c.flatten().into_iter().map(place).collect();
        p.add(egui::Shape::line(line, Stroke::new(1.6_f32, ink)));
    }
}
fn tool_of(kind: u8) -> Tool {
    match kind {
        figures::STAR => Tool::Star,
        figures::POLYGON => Tool::Polygon,
        figures::ROUNDED => Tool::Rounded,
        _ => Tool::Figure,
    }
}

impl App {
    /// A forma pronta que a ferramenta ativa desenha.
    pub(crate) fn figure_tool(&self) -> Option<u8> {
        match self.tool {
            Tool::Star => Some(figures::STAR),
            Tool::Polygon => Some(figures::POLYGON),
            Tool::Rounded => Some(figures::ROUNDED),
            Tool::Figure => Some(self.figure),
            _ => None,
        }
    }
    pub(crate) fn pick_figure(&mut self, kind: u8) {
        self.figure = kind;
        self.select_tool(tool_of(kind));
    }
    /// Todas as formas em quadrados. Devolve se uma foi escolhida.
    pub(crate) fn figure_grid(&mut self, ui: &mut Ui) -> bool {
        let now = self
            .figure_tool()
            .or_else(|| self.figure_chosen().map(|f| f.kind));
        let mut picked = None;
        let gap = 5.;
        let cols = ((ui.available_width() + gap) / (42. + gap)).floor().max(4.);
        let side = ((ui.available_width() + gap) / cols - gap).floor();
        let size = egui::Vec2::splat(side);
        let basic = [
            (Tool::Rect, crate::icons::Icon::Rect, "Retângulo"),
            (Tool::Ellipse, crate::icons::Icon::Ellipse, "Elipse"),
        ];
        egui::Grid::new("formas prontas")
            .spacing(egui::Vec2::splat(gap))
            .min_col_width(0.)
            .show(ui, |ui| {
                for i in 0..KINDS.len() + basic.len() {
                    if let Some(&(tool, icon, name)) = basic.get(i) {
                        let on = self.tool == tool;
                        if tile(ui, name, true, on, size, |p, r, ink| {
                            crate::icons::paint(p, r.center(), side * 0.55, icon, ink);
                        }) {
                            self.select_tool(tool);
                            picked = Some(None);
                        }
                    } else {
                        let kind = (i - basic.len()) as u8;
                        let on = now == Some(kind);
                        let name = KINDS[usize::from(kind)].name;
                        if tile(ui, name, true, on, size, |p, r, ink| {
                            draw(p, r.shrink(side * 0.24), kind, ink);
                        }) {
                            picked = Some(Some(kind));
                        }
                    }
                    if (i + 1) % cols as usize == 0 {
                        ui.end_row();
                    }
                }
            });
        if let Some(Some(kind)) = picked {
            self.pick_figure(kind);
        }
        picked.is_some()
    }
    /// A forma pronta da seleção, quando todas as peças são do mesmo tipo.
    fn figure_chosen(&self) -> Option<Figure> {
        let mut list = self.sel.iter().map(|&i| figures::of(&self.doc.shapes[i]));
        let first = list.next()??;
        list.all(|f| f.is_some_and(|f| f.kind == first.kind))
            .then(|| first.clone())
    }
    pub(super) fn figures_panel(&mut self, ui: &mut Ui) {
        const KEY: &str = "forma pronta";
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        self.figure_grid(ui);
        let chosen = self
            .figure_chosen()
            .filter(|f| self.figure_tool().is_none_or(|k| k == f.kind));
        let kind = chosen.as_ref().map(|f| f.kind).or(self.figure_tool());
        let Some(kind) = kind else {
            note(
                ui,
                "Escolha uma forma e arraste na folha. Com ela selecionada, as medidas aparecem aqui.",
            );
            self.live_foot(ui, KEY);
            return;
        };
        let slot = usize::from(kind);
        let mut values = chosen.as_ref().map_or(self.figures[slot], |f| f.values);
        let was = values;
        title(ui, KINDS[slot].name);
        for (knob, value) in KINDS[slot].knobs.iter().zip(&mut values) {
            amount(
                ui,
                knob.name,
                value,
                knob.low..=knob.high,
                knob.unit,
                knob.decimals,
            );
        }
        let moved = values != was;
        if moved {
            // A próxima forma nasce com os mesmos valores.
            self.figures[slot] = values;
        }
        if chosen.is_none() {
            note(
                ui,
                "Arraste na folha. Shift mantém a proporção e Alt desenha pelo centro.",
            );
        }
        self.live(KEY, moved && chosen.is_some(), |a| {
            for &i in &a.sel {
                let s = &mut a.doc.shapes[i];
                let Some(mut f) = figures::of(s).cloned() else {
                    continue;
                };
                f.values = values;
                s.curves = f.contours();
                s.rebuild_paths();
                s.figure = Some(f);
            }
            Ok(())
        });
        self.live_foot(ui, KEY);
    }
}
