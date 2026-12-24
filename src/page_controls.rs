// SPDX-License-Identifier: GPL-3.0-or-later
use super::edit_sections::{amount, choice, dropdown, entry, pair, push, share};
use super::*;
use egui::{Sense, StrokeKind};

const SIZES: &[(&str, Pt)] = &[
    ("Carta", [215.9, 279.4]),
    ("A4", [210., 297.]),
    ("A3", [297., 420.]),
    ("A5", [148., 210.]),
    ("12 × 12 pol.", [304.8; 2]),
    ("12 × 24 pol.", [304.8, 609.6]),
    ("15 × 15 pol.", [381.; 2]),
    ("24 × 24 pol.", [609.6; 2]),
];

const PAPERS: [(Color, &str); 6] = [
    ([255; 3], "Branco"),
    ([246, 239, 222], "Creme"),
    ([196, 160, 120], "Kraft"),
    ([154, 154, 160], "Cinza"),
    ([40, 40, 44], "Preto"),
    ([243, 201, 216], "Rosa"),
];

fn orientation(size: &mut Pt, landscape: bool) {
    if (size[0] > size[1]) != landscape {
        size.swap(0, 1);
    }
}

fn constrained_size(size: Pt, mat: &str, constrain: bool, edited: bool) -> Pt {
    // Opening this panel must never silently resize an existing page.
    if edited && constrain && mat != "no_mat" {
        limit_media(size, crate::canvas::mat_size(mat, size))
    } else {
        size
    }
}

impl App {
    /// Medidas da ferramenta em uso, quando ela tem alguma.
    fn tool_settings(&mut self, ui: &mut Ui) {
        if !matches!(self.tool, Tool::Rounded | Tool::Arc | Tool::Polygon) {
            return;
        }
        heading(ui, "Ferramenta");
        match self.tool {
            Tool::Rounded => {
                entry(
                    ui,
                    "Raio dos cantos",
                    &mut self.corner_radius,
                    0.01..=5000.,
                    "mm",
                    2,
                );
            }
            Tool::Arc => {
                entry(ui, "Início", &mut self.arc_start, -360. ..=360., "°", 2);
                entry(ui, "Abertura", &mut self.arc_sweep, 1. ..=359.99, "°", 2);
            }
            _ => {
                amount(ui, "Lados", &mut self.sides, 3. ..=32., "", 0);
            }
        }
        ui.separator();
    }

    fn update_media_size(&mut self, ui: &Ui, size: Pt, drag: Option<usize>) {
        // Keep the initial checkpoint through clamped frames and the release event.
        let key = ui.make_persistent_id(("media-drag", Arc::as_ptr(&self.tab_token)));
        let last = ui.data_mut(|d| d.remove_temp::<(usize, Pt)>(key));
        let (pressed, down) = ui.input(|i| (i.pointer.any_pressed(), i.pointer.any_down()));
        let ongoing = !pressed && drag.is_some_and(|axis| last == Some((axis, self.doc.size)));
        let changed = size != self.doc.size;
        if changed {
            if !ongoing {
                self.checkpoint();
            }
            self.doc.size = size;
        }
        if let Some(axis) = drag
            && down
            && (changed || ongoing)
        {
            ui.data_mut(|d| d.insert_temp(key, (axis, size)));
        }
    }

    pub(super) fn media_settings(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        self.tool_settings(ui);
        heading(ui, "Folha");
        let (mut size, mut edited, mut fit) = (self.doc.size, false, false);
        let selected = SIZES
            .iter()
            .find(|(_, s)| *s == size || [s[1], s[0]] == size)
            .map_or("Outra medida", |x| x.0);
        dropdown(ui, "Tamanho", selected, |ui| {
            for &(name, paper) in SIZES {
                if ui.selectable_label(name == selected, name).clicked() {
                    size = paper;
                    edited = true;
                }
            }
        });
        let unit = self.settings.unit;
        let labels = [("L", "Largura da folha"), ("A", "Altura da folha")];
        let drag = pair(ui, unit, labels, &mut size, 10. ..=10000.);
        ui.horizontal(|ui| {
            let base = self.fleet.setup.mat != "no_mat";
            let cell = share(ui, if base { 2 } else { 1 }, 30.);
            if push(ui, "Girar folha", size[0] != size[1], cell).clicked() {
                let landscape = size[0] < size[1];
                orientation(&mut size, landscape);
            }
            if base {
                fit = push(ui, "Ajustar à base", true, cell)
                    .on_hover_text("Reduz a folha até caber na base de corte")
                    .clicked();
            }
        });
        edited |= fit;
        heading(ui, "Máquina e base");
        let cfg = &mut self.fleet.setup;
        let model = plotter::model_name(&cfg.model);
        let prefs = &mut self.settings;
        let shown = |auto: bool, name: &str| {
            if auto {
                format!("Automática · {name}")
            } else {
                name.to_owned()
            }
        };
        let label_now = shown(!prefs.fixed_machine, &model);
        dropdown(ui, "Máquina", &label_now, |ui| {
            let last = prefs.last_machine.as_ref();
            let last = last.filter(|m| plotter::MODELS.contains(&m.as_str()));
            let target = last.unwrap_or(&cfg.model).clone();
            let auto = shown(true, &plotter::model_name(&target));
            if ui.selectable_label(!prefs.fixed_machine, auto).clicked() {
                prefs.fixed_machine = false;
                cfg.model = target;
            }
            for &name in plotter::MODELS {
                let on = prefs.fixed_machine && cfg.model == name;
                if ui.selectable_label(on, plotter::model_name(name)).clicked() {
                    prefs.fixed_machine = true;
                    cfg.model = name.into();
                }
            }
        });
        if !cfg.knife.fits(&cfg.model, cfg.finishing.holder) {
            cfg.knife = Default::default();
        }
        if cfg.auto_mat {
            cfg.mat = plotter::auto_mat(&cfg.model, size).into();
        }
        let mat = plotter::MATS
            .iter()
            .find(|m| m.0 == cfg.mat)
            .map_or("Sem base", |m| m.1);
        let mat = shown(cfg.auto_mat, mat);
        dropdown(ui, "Base", &mat, |ui| {
            let auto = plotter::auto_mat(&cfg.model, size);
            let name = plotter::MATS.iter().find(|m| m.0 == auto);
            let name = shown(true, name.map_or("", |m| m.1));
            if ui.selectable_label(cfg.auto_mat, name).clicked() {
                cfg.auto_mat = true;
                cfg.mat = auto.into();
                edited = true;
            }
            for &(id, name) in plotter::MATS {
                let on = !cfg.auto_mat && cfg.mat == id;
                if ui.selectable_label(on, name).clicked() {
                    cfg.auto_mat = false;
                    cfg.mat = id.into();
                    edited = true;
                }
            }
        });
        edited |= ui
            .add_enabled(
                cfg.mat != "no_mat",
                egui::Checkbox::new(
                    &mut self.settings.constrain_media,
                    "Manter a folha dentro da base",
                ),
            )
            .changed();
        size = constrained_size(
            size,
            &cfg.mat,
            self.settings.constrain_media || fit,
            edited || size != self.doc.size,
        );
        self.update_media_size(ui, size, drag);

        heading(ui, "Vista");
        choice(
            ui,
            &mut self.desktop.view_turns,
            &[(0, "0°"), (1, "90°"), (2, "180°"), (3, "270°")],
        );
        amount(
            ui,
            "Ver a base através da folha",
            &mut self.desktop.reveal,
            0. ..=100.,
            "%",
            0,
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.label(RichText::new("Cor da folha").size(12.5));
            ui.add_space(4.);
            for (color, name) in PAPERS {
                let on = self.desktop.paper == color;
                let (r, res) = ui.allocate_exact_size(vec2(22., 22.), Sense::click());
                let c = t(ui);
                let (width, edge) = if on || res.hovered() {
                    (2_f32, c.primaria)
                } else {
                    (1., c.borda_forte)
                };
                ui.painter().rect(
                    r,
                    theme::RAIO,
                    rgb(color),
                    Stroke::new(width, edge),
                    StrokeKind::Inside,
                );
                res.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name)
                });
                if res.on_hover_text(name).clicked() {
                    self.desktop.paper = color;
                }
            }
            fill_panel::color_button(ui, &mut self.desktop.paper).on_hover_text("Outra cor");
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.desktop.border, "Limite de corte");
            ui.checkbox(&mut self.grid, "Grade");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Rect;

    #[test]
    fn each_dimension_drag_has_one_undo_step() {
        use egui::{Event, PointerButton, Pos2, RawInput};
        let mut app = App::default();
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let frame = |app: &mut App, events| {
            let _ = ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(278., 700.))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(Frame::new())
                        .show(ctx, |ui| app.media_settings(ui));
                },
            );
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Default::default(),
        };
        frame(&mut app, vec![]);
        let start = app.doc.size;
        let mut after_width = start;
        for (axis, name) in ["Largura da folha campo", "Altura da folha campo"]
            .into_iter()
            .enumerate()
        {
            let a = crate::ui::marcado(&ctx, name).unwrap().center();
            let b = a + vec2(70., 0.);
            frame(&mut app, vec![Event::PointerMoved(a)]);
            frame(&mut app, vec![press(a, true)]);
            frame(&mut app, vec![Event::PointerMoved(a + vec2(33., 0.))]);
            frame(&mut app, vec![Event::PointerMoved(b)]);
            frame(&mut app, vec![press(b, false)]);
            assert_ne!(app.doc.size[axis], start[axis]);
            assert_eq!(app.undo.len(), axis + 1);
            if axis == 0 {
                after_width = app.doc.size;
            }
        }
        app.history(true);
        assert_eq!(app.doc.size, after_width);
        app.history(true);
        assert_eq!(app.doc.size, start);
        app.history(false);
        assert_eq!(app.doc.size, after_width);
    }

    #[test]
    fn media_presets_rotate_without_rescaling() {
        for &(_, original) in SIZES {
            let mut size = original;
            orientation(&mut size, true);
            assert_eq!(size, [original[1], original[0]]);
            orientation(&mut size, true);
            assert_eq!(size, [original[1], original[0]]);
            orientation(&mut size, false);
            assert_eq!(size, original);
        }
    }

    #[test]
    fn page_setup_does_not_shrink_existing_artwork() {
        let original = [320., 640.];
        let mat = "cameo_12x24";
        assert_eq!(constrained_size(original, mat, true, false), original);
        assert_eq!(constrained_size(original, mat, false, true), original);
        assert_eq!(constrained_size(original, "no_mat", true, true), original);
        assert_eq!(constrained_size(original, mat, true, true), [304.8, 609.6]);
        assert_eq!(
            constrained_size([120., 700.], mat, true, true),
            [120., 609.6]
        );
    }
}
