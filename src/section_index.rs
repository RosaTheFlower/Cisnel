// SPDX-License-Identifier: GPL-3.0-or-later
//! Índice das seções, na borda direita.
use super::*;
use crate::icons::{self, Icon};
use crate::rails::{self, Grid};
use crate::sections::Section;
use egui::{Align2, FontId, Rect, Sense};

const GAP: f32 = 7.;
fn rail(all: bool) -> impl Iterator<Item = &'static Section> {
    SECTIONS.iter().filter(move |s| all || s.on_rail)
}

impl App {
    pub(super) fn section_index(&mut self, ctx: &egui::Context) {
        let base = rails::DEFAULT[1];
        let asked = self.settings.rails.map(|r| r[1]);
        let height = ctx.available_rect().height() - 4.;
        let lay = |count| {
            let fit = |room| Grid::fit(count, asked, room, rails::limit(ctx), true);
            let grid = fit(height - GAP * GROUPS.len() as f32);
            if grid.cols > 1 {
                // Sem as divisórias, sobra altura para mais uma linha.
                (fit(height), 0.)
            } else {
                (grid, GAP)
            }
        };
        let few = rail(false).count() + 1;
        let (mut grid, mut gap) = lay(few);
        // Com lugar para todas as seções na mesma largura, o Mais não precisa existir.
        let full = lay(SECTIONS.len());
        let all = full.0.width <= grid.width + 0.5 && full.0.labels == grid.labels;
        if all {
            (grid, gap) = full;
        }
        egui::SidePanel::right("panels")
            .exact_width(grid.width)
            .resizable(false)
            .frame(Frame::new().fill(theme::faixa()).inner_margin(0))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let bar = ui.max_rect();
                rails::marker(ui, false);
                let mut start = bar.min + vec2(0., 4.);
                let mut group = SECTIONS[0].group;
                let split = |ui: &Ui, start: &mut egui::Pos2, i| {
                    // Em várias colunas os grupos seguem corridos.
                    if grid.cols == 1 && gap > 0. {
                        let y = grid.rect(*start, i).top() + gap / 2.;
                        let line = Stroke::new(1_f32, t(ui).borda);
                        ui.painter()
                            .hline(bar.left() + 9.0..=bar.right() - 9., y, line);
                        start.y += gap;
                    }
                };
                for (i, s) in rail(all).enumerate() {
                    if s.group != group {
                        split(ui, &mut start, i);
                        group = s.group;
                    }
                    self.rail_item(ui, grid.rect(start, i), grid.labels, s);
                }
                if !all {
                    split(ui, &mut start, few - 1);
                    self.rail_more(ui, grid.rect(start, few - 1), grid.labels);
                }
                if let Some(width) = rails::handle(ui, bar, false, grid.width, base) {
                    self.settings.rails.get_or_insert(rails::DEFAULT)[1] = width.unwrap_or(base);
                }
            });
    }
    fn rail_item(&mut self, ui: &mut Ui, cell: Rect, labels: bool, s: &'static Section) {
        crate::ui::marca(ui, s.id, cell);
        let active = self.desktop.inspector && self.section().is_some_and(|o| o.id == s.id);
        let res = ui.interact(cell, ui.id().with(s.id), Sense::click());
        crate::help::info(&res, || {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, s.name)
        });
        rail_face(ui, cell, labels, active, res.hovered(), s.icon, s.short);
        if res.on_hover_text(s.name).clicked() {
            if active {
                self.desktop.inspector = false;
            } else {
                self.open_section(s);
            }
        }
    }
    /// Seções que não têm lugar no índice.
    fn rail_more(&mut self, ui: &mut Ui, cell: Rect, labels: bool) {
        crate::ui::marca(ui, "mais painéis", cell);
        let more = ui.interact(cell, ui.id().with("mais painéis"), Sense::click());
        crate::help::info(&more, || {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Mais painéis")
        });
        let inside = self.desktop.inspector && self.section().is_some_and(|s| !s.on_rail);
        rail_face(ui, cell, labels, inside, more.hovered(), Icon::More, "Mais");
        let popup = more.id.with("lista");
        let more = more.on_hover_text("Mais painéis");
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        egui::popup_above_or_below_widget(
            ui,
            popup,
            &more,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_min_width(210.);
                for s in SECTIONS.iter().filter(|s| !s.on_rail) {
                    let on = self.desktop.inspector && self.section().is_some_and(|o| o.id == s.id);
                    if section_row(ui, s, on).clicked() {
                        self.open_section(s);
                        ui.memory_mut(|m| m.close_popup());
                    }
                }
            },
        );
    }
}
fn rail_face(
    ui: &Ui,
    cell: Rect,
    labels: bool,
    active: bool,
    hovered: bool,
    icon: Icon,
    name: &str,
) {
    let ink = rails::face(ui, cell, false, active, hovered);
    if !labels {
        let size = 23_f32.min(cell.height() - 14.);
        return icons::paint(ui.painter(), cell.center(), size, icon, ink);
    }
    let top = cell.center_top() + vec2(0., 25.);
    icons::paint(ui.painter(), top, 24., icon, ink);
    // A letra diminui só o necessário para o nome caber na célula.
    let mut size = 11.;
    while size > 8. {
        let wide = ui
            .painter()
            .layout_no_wrap(name.into(), FontId::proportional(size), ink)
            .size()
            .x;
        if wide <= cell.width() - 3. {
            break;
        }
        size -= 0.5;
    }
    ui.painter().text(
        cell.center_bottom() - vec2(0., 12.),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(size),
        ink,
    );
}
/// Linha de lista com o desenho e o nome da seção.
pub(super) fn section_row(ui: &mut Ui, s: &Section, on: bool) -> egui::Response {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
    crate::help::info(&res, || {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, s.name)
    });
    let ink = theme::face(ui, r, on, res.hovered(), true);
    let p = ui.painter();
    icons::paint(p, r.left_center() + vec2(17., 0.), 18., s.icon, ink);
    p.text(
        r.left_center() + vec2(35., 0.),
        Align2::LEFT_CENTER,
        s.name,
        FontId::proportional(13.),
        ink,
    );
    res
}
