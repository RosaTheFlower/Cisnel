// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::icons::Icon;
use egui::{Stroke, vec2};
use geo::BooleanOps;
use std::borrow::Cow;

/// Uma imagem com corte vira duas peças: a imagem, que é impressa, e a linha do desenho dela.
pub(crate) fn cut_pictures(mut doc: Cow<'_, Doc>) -> Cow<'_, Doc> {
    let wanted = |s: &Shape| s.raster.is_some() && s.action != Action::Print && !s.hidden;
    if !doc.shapes.iter().any(wanted) {
        return doc;
    }
    let list = &mut doc.to_mut().shapes;
    for mut s in std::mem::take(list) {
        if !wanted(&s) {
            list.push(s);
            continue;
        }
        let mut line = s.drawn().into_owned();
        // A cor da linha é a que os filtros do Enviar mostram.
        line.color = s.appearance.edge.unwrap_or(s.color);
        line.appearance.edge = None;
        line.fill = false;
        line.no_print = true;
        s.action = Action::Print;
        s.send_outline = false;
        list.extend([s, line]);
    }
    doc
}
pub(crate) fn outlined_document(doc: Cow<'_, Doc>) -> Cow<'_, Doc> {
    outlined_pieces(doc, false)
}
/// Com `apart`, cada contorno da borda unida vira uma peça, para as áreas de corte.
pub(crate) fn outlined_pieces(doc: Cow<'_, Doc>, apart: bool) -> Cow<'_, Doc> {
    crate::looks::follow(outlines(doc, apart))
}
fn outlines(doc: Cow<'_, Doc>, apart: bool) -> Cow<'_, Doc> {
    let mut doc = crate::shadow::cut_around(cut_pictures(doc));
    let selected =
        |s: &Shape| s.send_outline && s.action == Action::Cut && !s.hidden && s.raster.is_none();
    if !doc.shapes.iter().any(selected) {
        return doc;
    }
    let output = &mut doc.to_mut().shapes;
    let mut groups = std::collections::HashMap::new();
    let mut areas: Vec<(usize, geo::MultiPolygon<f64>)> = Vec::new();
    for shape in std::mem::take(output) {
        if !selected(&shape) {
            output.push(shape);
            continue;
        }
        let line = if shape.fill {
            shape.appearance.edge.unwrap_or(shape.color)
        } else {
            shape.color
        };
        let key = (shape.send_holder, shape.layer, line, shape.color);
        let index = *groups.entry(key).or_insert(areas.len());
        if let Some((_, area)) = areas.get_mut(index) {
            *area = area.union(&shape.polygons());
        } else {
            // Keep each union at the first contributing shape's position.
            areas.push((output.len(), shape.polygons()));
            output.push(shape);
        }
    }
    let places: std::collections::HashSet<usize> = areas.iter().map(|a| a.0).collect();
    for (index, area) in areas {
        let outline = &mut output[index];
        outline.paths = area
            .0
            .iter()
            .map(|polygon| polygon.exterior().0.iter().map(|p| [p.x, p.y]).collect())
            .collect();
        outline.curves.clear();
        outline.text = None;
        outline.send_outline = false;
    }
    if apart {
        *output = std::mem::take(output)
            .into_iter()
            .enumerate()
            .flat_map(|(i, s)| {
                let united = places.contains(&i) && s.paths.len() > 1;
                let paths = if united { s.paths.clone() } else { vec![] };
                let whole = (!united).then(|| s.clone());
                let parts = paths.into_iter().map(move |p| Shape {
                    paths: vec![p],
                    ..s.clone()
                });
                whole.into_iter().chain(parts)
            })
            .collect();
    }
    doc
}

/// Altura da faixa e medidas dos botões dela.
const BAR: f32 = 40.;
const HIGH: f32 = 28.;

impl App {
    /// O que fazer com as linhas das peças escolhidas, em uma faixa acima da prévia.
    pub(crate) fn send_actions(&mut self, ctx: &egui::Context) {
        let c = theme::of(ctx);
        egui::TopBottomPanel::top("linhas")
            .exact_height(BAR)
            .frame(egui::Frame::new().fill(theme::faixa()))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                let room = ui.available_width();
                // Sem espaço ficam o número e o desenho; o nome vai para a dica.
                let named = room >= 740.;
                ui.horizontal_centered(|ui| {
                    ui.add_space(8.);
                    if room >= 880. {
                        ui.label(egui::RichText::new("Linhas escolhidas:").color(c.apoio));
                        ui.add_space(4.);
                    }
                    for i in 0..5 {
                        if i == 2 || i == 4 {
                            crate::shell::command_bar::divider(ui);
                        }
                        self.line_action(ui, i, named);
                    }
                    crate::shell::command_bar::divider(ui);
                    self.stage_images(ui, named);
                });
            });
    }
    fn line_action(&mut self, ui: &mut egui::Ui, index: usize, named: bool) {
        let c = theme::t(ui);
        let ignore = index == 4;
        let outline = index % 2 == 1;
        let holder = if index < 2 { 1 } else { 2 };
        let (icon, name) = match (ignore, outline) {
            (true, _) => (Icon::NoCut, "Não cortar"),
            (_, true) => (Icon::EdgeOnly, "Só a borda"),
            _ => (Icon::AllLines, "Todas"),
        };
        let tip = if ignore {
            "Não cortar as linhas escolhidas".to_owned()
        } else if outline {
            format!("Suporte {holder}: cortar só a borda das peças escolhidas")
        } else {
            format!("Suporte {holder}: cortar todas as linhas escolhidas")
        };
        let some = !self.sel.is_empty();
        let active = some
            && self.sel.iter().map(|&i| &self.doc.shapes[i]).all(|s| {
                if ignore {
                    s.action == Action::Print
                } else {
                    s.action == Action::Cut && s.send_holder == holder && s.send_outline == outline
                }
            });
        let font = egui::FontId::proportional(12.5);
        let text = ui
            .painter()
            .layout_no_wrap(name.into(), font, egui::Color32::PLACEHOLDER);
        let number = if ignore { 0. } else { 21. };
        let label = if named { text.size().x + 5. } else { 0. };
        let size = vec2(12. + number + 16. + label, HIGH);
        let sense = if some {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (r, res) = ui.allocate_exact_size(size, sense);
        #[cfg(test)]
        crate::ui::marca(ui, &format!("linha {index}"), r);
        crate::help::info(&res, || {
            egui::WidgetInfo::selected(egui::WidgetType::Button, some, active, &tip)
        });
        let ink = theme::face(ui, r, active, res.hovered(), some);
        let p = ui.painter();
        if active {
            let edge = Stroke::new(1_f32, c.primaria);
            p.rect_stroke(r, theme::RAIO, edge, egui::StrokeKind::Inside);
        }
        let mut x = r.left() + 6.;
        if !ignore {
            theme::holder_badge(ui, egui::pos2(x + 8., r.center().y), holder, some);
            x += number;
        }
        crate::icons::paint(p, egui::pos2(x + 8., r.center().y), 16., icon, ink);
        if named {
            let at = egui::pos2(x + 21., r.center().y - text.size().y / 2.);
            p.galley_with_override_text_color(at, text, ink);
        }
        let hint = if some {
            tip
        } else {
            format!("{tip}. Escolha as peças na prévia.")
        };
        if res.on_hover_text(hint).clicked() {
            self.assign_cut(ignore, outline, holder);
        }
    }
    pub(crate) fn assign_cut(&mut self, ignore: bool, outline: bool, holder: u8) {
        if self.sel.is_empty() {
            return;
        }
        if outline
            && self.sel.iter().any(|&i| {
                let s = &self.doc.shapes[i];
                s.paths.is_empty() || !s.paths.iter().all(closed)
            })
        {
            self.error = Some("Selecione apenas formas fechadas".into());
            return;
        }
        if !ignore {
            self.fleet.setup.action = Action::Cut;
        }
        self.change(|s| {
            s.action = if ignore { Action::Print } else { Action::Cut };
            s.send_outline = outline && !ignore;
            s.send_holder = if ignore { 0 } else { holder };
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_actions_fit_one_row() {
        for width in [440., 555., 700., 906., 1460., 2932.] {
            let ctx = egui::Context::default();
            crate::ui::style(&ctx);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 480.));
            let mut app = App::default();
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| app.send_actions(ctx));
            }
            let at =
                [0, 1, 2, 3, 4].map(|i| crate::ui::marcado(&ctx, &format!("linha {i}")).unwrap());
            for r in at {
                assert!(
                    screen.contains_rect(r) && r.bottom() <= BAR,
                    "{width} {r:?}"
                );
            }
            assert!(at.windows(2).all(|r| r[0].right() < r[1].left()));
        }
    }

    fn square(name: &str, x: f64) -> Shape {
        let mut shape = Shape::new(
            name,
            vec![vec![
                [x, 0.],
                [x + 10., 0.],
                [x + 10., 10.],
                [x, 10.],
                [x, 0.],
            ]],
            [1, 2, 3],
        );
        shape.action = Action::Cut;
        shape.send_outline = true;
        shape.send_holder = 1;
        shape
    }

    #[test]
    fn outlines_respect_holder_layer_and_both_colors() {
        let mut doc = Doc::default();
        let mut holder = square("holder", 1.);
        holder.send_holder = 2;
        let mut layer = square("layer", 1.);
        layer.layer += 1;
        let mut line = square("line", 1.);
        line.appearance.edge = Some([4, 5, 6]);
        let mut fill = square("fill", 1.);
        fill.appearance.edge = Some(fill.color);
        fill.color = [7, 8, 9];
        let mut default_tool = square("default", 1.);
        default_tool.send_holder = 0;
        doc.shapes = vec![
            square("first", 0.),
            holder,
            layer,
            line,
            fill,
            default_tool,
            square("last", 5.),
        ];
        let result = outlined_document(Cow::Borrowed(&doc));
        assert_eq!(
            result
                .shapes
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["first", "holder", "layer", "line", "fill", "default"]
        );
        assert_eq!(result.shapes[0].paths.len(), 1);
        assert!(result.shapes[0].paths[0].iter().any(|p| p[0] == 15.));
        assert_eq!(result.shapes[1].send_holder, 2);
        assert_eq!(doc.shapes.len(), 7);
        assert!(doc.shapes.iter().all(|s| s.send_outline));
    }

    #[test]
    fn outlines_keep_interleaved_unmodified_shapes() {
        let mut doc = Doc::default();
        let mut unchanged = square("middle", 2.);
        unchanged.send_outline = false;
        let mut hidden = square("hidden", 3.);
        hidden.hidden = true;
        doc.shapes = vec![
            square("first", 0.),
            unchanged.clone(),
            square("last", 5.),
            hidden.clone(),
        ];
        let result = outlined_document(Cow::Borrowed(&doc));
        assert_eq!(result.shapes.len(), 3);
        assert_eq!(result.shapes[1], unchanged);
        assert_eq!(result.shapes[2], hidden);
    }
}
