// SPDX-License-Identifier: GPL-3.0-or-later
//! Barra de ferramentas da esquerda. Cada célula guarda as variações da ferramenta.
use super::*;
use crate::icons::{self, Icon};
use crate::rails::{self, Grid};
use egui::{Rect, Response};

/// Largura de uma coluna.
pub(super) const SIDE: f32 = rails::DEFAULT[0];
/// Variações, na ordem do menu. O grupo vazio é a nota.
const GROUPS: &[&[(Tool, &str)]] = &[
    &[
        (Tool::Select, "Seleção • V"),
        (Tool::Lasso, "Seleção com laço"),
    ],
    &[(Tool::Edit, "Editar pontos • A")],
    &[
        (Tool::Rect, "Retângulo • R"),
        (Tool::Rounded, "Retângulo arredondado • Shift+R"),
        (Tool::Ellipse, "Elipse • E"),
        (Tool::Star, "Estrela"),
        (Tool::Polygon, "Polígono • Shift+P"),
        (Tool::Figure, "Formas prontas"),
    ],
    &[
        (Tool::Line, "Linha • \\"),
        (Tool::Polyline, "Polilinha • P"),
        (Tool::Bezier, "Curva • C"),
        (Tool::Arc, "Arco • Shift+A"),
        (Tool::ArcBend, "Arco por três pontos"),
        (Tool::Wave, "Onda"),
        (Tool::Zigzag, "Ziguezague"),
    ],
    &[
        (Tool::Pencil, "Lápis • F"),
        (Tool::Smooth, "Lápis suave • Shift+F"),
    ],
    &[(Tool::Text, "Texto • T")],
    &[(Tool::Dropper, "Conta-gotas • I")],
    &[(Tool::Knife, "Faca • K")],
    &[(Tool::Erase, "Borracha • Shift+E")],
    &[],
];
/// Células que começam um bloco: desenhar, cortar e anotar.
const BLOCKS: [usize; 3] = [2, 7, 9];
const GAP: f32 = 11.;

pub(super) fn grid(app: &App, ctx: &egui::Context, height: f32) -> Grid {
    let asked = app.settings.rails.map(|r| r[0]);
    let fit = |room| Grid::fit(GROUPS.len(), asked, room, rails::limit(ctx), false);
    let grid = fit(height - 4. - GAP * BLOCKS.len() as f32);
    if grid.cols > 1 {
        fit(height - 4.)
    } else {
        grid
    }
}

pub(super) fn show(app: &mut App, ui: &mut Ui, grid: Grid) {
    crate::shell::chrome(ui);
    ui.spacing_mut().item_spacing = vec2(0., 0.);
    let bar = ui.max_rect();
    let mut start = bar.min + vec2(0., 4.);
    for (i, group) in GROUPS.iter().enumerate() {
        // Em várias colunas os blocos seguem corridos.
        if grid.cols == 1 && BLOCKS.contains(&i) {
            let y = grid.rect(start, i).top() + GAP / 2.;
            let line = Stroke::new(1_f32, t(ui).borda);
            ui.painter()
                .hline(bar.left() + 10.0..=bar.right() - 10., y, line);
            start.y += GAP;
        }
        let rect = grid.rect(start, i);
        if group.is_empty() {
            annotation(app, ui, rect);
        } else {
            tool(app, ui, rect, group);
        }
    }
    if let Some(width) = rails::handle(ui, bar, true, grid.width, SIDE) {
        app.settings.rails.get_or_insert(rails::DEFAULT)[0] = width.unwrap_or(SIDE);
    }
}

/// O desenho de uma célula: um ícone ou a própria forma pronta.
enum Face {
    Icon(Icon),
    Figure(u8),
}
fn icon(tool: Tool) -> Icon {
    match tool {
        Tool::Lasso => Icon::Lasso,
        Tool::Dropper => Icon::Dropper,
        Tool::Edit => Icon::Edit,
        Tool::Rect => Icon::Rect,
        Tool::Rounded => Icon::Rounded,
        Tool::Ellipse => Icon::Ellipse,
        Tool::Star => Icon::Star,
        Tool::Polygon => Icon::Polygon,
        Tool::Figure => Icon::Star,
        Tool::Line => Icon::Line,
        Tool::Polyline => Icon::Polyline,
        Tool::Bezier => Icon::Curve,
        Tool::Arc => Icon::Arc,
        Tool::ArcBend => Icon::ArcBend,
        Tool::Wave => Icon::Wave,
        Tool::Zigzag => Icon::Zigzag,
        Tool::Pencil => Icon::Pencil,
        Tool::Smooth => Icon::Smooth,
        Tool::Text => Icon::Text,
        Tool::Knife => Icon::Knife,
        Tool::Erase => Icon::Eraser,
        _ => Icon::Select,
    }
}

fn tool(app: &mut App, ui: &mut Ui, rect: Rect, group: &[(Tool, &'static str)]) {
    let &(selected, label) = group
        .iter()
        .find(|(t, _)| *t == app.tool)
        .unwrap_or(&group[0]);
    let face = match app.figure_tool() {
        Some(kind) if selected == Tool::Figure => Face::Figure(kind),
        _ => Face::Icon(icon(selected)),
    };
    let mut response = button(ui, rect, face, label, app.tool == selected, group.len() > 1);
    crate::ui::marca(ui, group[0].1, rect);
    let shapes = group[0].0 == Tool::Rect;
    if group.len() == 1 {
        if response.clicked() {
            app.select_tool(selected);
            if selected == Tool::Text {
                app.panel = Panel::Text;
                app.desktop.inspector = true;
            }
        }
        return;
    }
    let id = response.id.with("tools");
    // Seleção e lápis agem no primeiro clique. O segundo, ou o direito, abre as variações.
    let direct = matches!(group[0].0, Tool::Select | Tool::Pencil);
    if response.secondary_clicked() || (response.clicked() && (!direct || app.tool == selected)) {
        ui.memory_mut(|m| m.toggle_popup(id));
    } else if response.clicked() {
        app.select_tool(selected);
    }
    response.rect = Rect::from_min_size(response.rect.right_top(), vec2(250., 0.));
    egui::popup_below_widget(
        ui,
        id,
        &response,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(240.);
            if shapes {
                // São formas demais para uma lista: um quadro mostra todas de uma vez.
                ui.set_max_width(290.);
                app.figure_grid(ui);
                return;
            }
            for &(candidate, name) in group {
                let on = candidate == app.tool;
                let (r, res) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
                crate::help::info(&res, || {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name)
                });
                let ink = crate::theme::face(ui, r, on, res.hovered(), true);
                let p = ui.painter();
                icons::paint(
                    p,
                    r.left_center() + vec2(18., 0.),
                    20.,
                    icon(candidate),
                    ink,
                );
                let (name, keys) = name.split_once(" • ").unwrap_or((name, ""));
                let font = egui::FontId::proportional(13.);
                let left = r.left_center() + vec2(38., 0.);
                p.text(left, egui::Align2::LEFT_CENTER, name, font.clone(), ink);
                let right = r.right_center() - vec2(8., 0.);
                let keys = crate::keys::shown(keys);
                p.text(right, egui::Align2::RIGHT_CENTER, keys, font, t(ui).apoio);
                if res.clicked() {
                    app.select_tool(candidate);
                }
            }
        },
    );
}

fn annotation(app: &mut App, ui: &mut Ui, rect: Rect) {
    let id = ui.make_persistent_id("design_note");
    let open = ui.memory(|m| m.is_popup_open(id));
    let mut response = button(
        ui,
        rect,
        Face::Icon(Icon::Note),
        "Adicionar nota sem impressão ou corte",
        open,
        false,
    );
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    response.rect = Rect::from_min_size(response.rect.right_top(), vec2(250., 0.));
    egui::popup_below_widget(
        ui,
        id,
        &response,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.spacing_mut().item_spacing = vec2(6., 6.);
            ui.strong("Nova nota");
            let mut text = ui
                .data_mut(|data| data.remove_temp::<String>(id))
                .unwrap_or_default();
            let field = ui.add(
                egui::TextEdit::multiline(&mut text)
                    .desired_rows(3)
                    .hint_text("Escreva uma anotação"),
            );
            if response.clicked() {
                field.request_focus();
            }
            note(
                ui,
                "Visível no projeto e no SVG. Fica fora da impressão e do corte.",
            );
            if crate::shell::edit_sections::act_on(ui, !text.trim().is_empty(), "Inserir nota")
                .clicked()
            {
                app.run(|app| {
                    insert_annotation(app, text.trim())?;
                    ui.memory_mut(|m| m.close_popup());
                    Ok(())
                });
            }
            if ui.memory(|m| m.is_popup_open(id)) {
                ui.data_mut(|data| data.insert_temp(id, text));
            }
        },
    );
}

fn insert_annotation(app: &mut App, text: &str) -> Result<()> {
    let mut shape = app.render_lettering(
        &Lettering {
            size: None,
            content: text.into(),
            font: "Arial".into(),
            height: 5. * text.lines().count() as f64,
            style: Default::default(),
        },
        [137, 86, 10],
    )?;
    shape.action = Action::Print;
    shape.no_print = true;
    let [x, y] = shape.bbox().center();
    shape.translate([app.doc.size[0] * 0.5 - x, app.doc.size[1] * 0.5 - y]);
    app.select_tool(Tool::Select);
    app.add(vec![shape], false);
    app.message = "Nota inserida. Clique duas vezes para editar.".into();
    Ok(())
}

fn button(
    ui: &mut Ui,
    cell: Rect,
    face: Face,
    label: &str,
    active: bool,
    grouped: bool,
) -> Response {
    let response = ui.interact(
        cell,
        ui.id()
            .with(("ferramenta", cell.min.x as i32, cell.min.y as i32)),
        Sense::click(),
    );
    crate::help::info(&response, || {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, label)
    });
    let ink = rails::face(ui, cell, true, active, response.hovered());
    let size = 24_f32.min(cell.height() - 14.);
    match face {
        Face::Icon(icon) => icons::paint(ui.painter(), cell.center(), size, icon, ink),
        Face::Figure(kind) => {
            let r = Rect::from_center_size(cell.center(), egui::Vec2::splat(size * 0.82));
            crate::shell::figures_panel::draw(ui.painter(), r, kind, ink);
        }
    }
    if grouped {
        // A seta avisa que há variações.
        let at = cell.right_center() - vec2(7., 0.);
        let line = Stroke::new(1.25_f32, ink);
        for y in [-3., 3.] {
            ui.painter()
                .line_segment([at + vec2(-1.5, y), at + vec2(1.5, 0.)], line);
        }
        response.on_hover_text(format!(
            "{} • segundo clique mostra as variações",
            crate::keys::tip(label)
        ))
    } else {
        response.on_hover_text(crate::keys::tip(label))
    }
}

#[test]
fn annotation_keeps_text_editable_and_out_of_production() -> Result<()> {
    let mut app = App::default();
    insert_annotation(&mut app, "Revisar a margem")?;
    let mut note = app.doc.shapes[0].clone();
    assert_eq!(note.text.as_ref().unwrap().content, "Revisar a margem");
    assert!(note.no_print && output::cut_paths(&app.doc).is_empty());
    app.text = "Margem aprovada".into();
    app.update_text(&mut note)?;
    assert_eq!(note.text.as_ref().unwrap().content, app.text);
    assert!(note.no_print && note.action == Action::Print);
    Ok(())
}
