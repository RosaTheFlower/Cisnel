// SPDX-License-Identifier: GPL-3.0-or-later
//! Tela inicial: ações à esquerda, formatos para começar e projetos recentes à direita.
use super::*;
use crate::shell::edit_sections::push;
use crate::theme::{self, CLARO, t};
use crate::ui::{note, primary};
use egui::{Color32, FontId, Frame, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use std::f32::consts::TAU;

struct Model {
    key: &'static str,
    name: &'static str,
    /// Sem medida, vale a folha padrão da pessoa.
    size: Option<Pt>,
    panel: Panel,
    section: Option<&'static str>,
}
const fn model(
    key: &'static str,
    name: &'static str,
    size: Option<Pt>,
    panel: Panel,
    section: Option<&'static str>,
) -> Model {
    Model {
        key,
        name,
        size,
        panel,
        section,
    }
}
const SQUARE: Option<Pt> = Some([304.8; 2]);
const CARD: Option<Pt> = Some([210., 148.]);
#[rustfmt::skip]
static MODELS: [Model; 10] = [
    model("folha", "Folha em branco", None, Panel::Page, None),
    model("adesivos", "Adesivos impressos", Some([210., 297.]), Panel::Marks, None),
    model("cartao", "Cartão dobrado", SQUARE, Panel::Page, None),
    model("etiquetas", "Etiquetas com furo", SQUARE, Panel::Page, None),
    model("caneta", "Escrita com caneta", SQUARE, Panel::Paths, None),
    model("carimbo", "Carimbo", Some([150., 100.]), Panel::Pro, None),
    model("relevo", "Relevo em papel", CARD, Panel::Utility, Some("Relevo")),
    model("foto", "Foto de uma folha", SQUARE, Panel::Image, Some(sections::FOTO)),
    model("strass", "Strass", SQUARE, Panel::Rhinestones, None),
    model("pontos", "Desenho em pontos", CARD, Panel::Image, Some(sections::TRACO)),
];

/// Miniatura de 48 de cada formato. As folhas são brancas nos dois temas.
fn model_icon(p: &egui::Painter, center: Pos2, key: &str) {
    let at = |x: f32, y: f32| center + vec2(x, y);
    let c = theme::of(p.ctx());
    let (plum, blue, yellow, ink) = (theme::SELECAO, c.suporte2, theme::TRENA, c.tinta);
    let fill = |points: &[(f32, f32)], color: Color32| {
        let points = points.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    };
    let line = |points: Vec<Pos2>, width: f32, color: Color32| {
        p.add(egui::Shape::line(points, Stroke::new(width, color)));
    };
    let sheet = |w: f32, h: f32| {
        let r = Rect::from_center_size(center, vec2(w, h));
        let edge = Stroke::new(1_f32, c.borda_forte);
        p.rect(r, 0., CLARO.painel, edge, StrokeKind::Inside);
    };
    match key {
        "adesivos" => {
            sheet(36., 46.);
            p.circle_filled(at(-7., -12.), 7.5, plum);
            fill(&[(8., -20.), (15., -6.), (1., -6.)], yellow);
            let r = Rect::from_center_size(at(0., 10.), vec2(24., 14.));
            p.rect_filled(r, 5., CLARO.suporte2);
        }
        "cartao" => {
            fill(
                &[(-19., 18.), (-6., -20.), (3., -20.), (-10., 18.)],
                c.borda_forte,
            );
            fill(&[(-6., -20.), (3., -20.), (21., 18.), (12., 18.)], plum);
            line(vec![at(-23., 19.), at(23., 19.)], 2., ink);
        }
        "etiquetas" => {
            for (y, color) in [(-11., blue), (11., plum)] {
                let tag = [
                    (-21., 0.),
                    (-13., -8.5),
                    (21., -8.5),
                    (21., 8.5),
                    (-13., 8.5),
                ];
                fill(&tag.map(|(x, dy)| (x, y + dy)), color);
                p.circle_filled(at(-12., y), 2.8, c.painel);
            }
        }
        "caneta" => {
            let wave = (0..=48)
                .map(|i| {
                    let k = i as f32 / 48.;
                    at(
                        -22. + 34. * k,
                        15. - 7. * (k * TAU * 2.5).sin() * (1. - 0.4 * k),
                    )
                })
                .collect();
            line(wave, 2.5, blue);
            fill(&[(11., 15.), (12.5, 7.), (17., 11.5)], ink);
            fill(&[(12.5, 7.), (17., 11.5), (23.5, -16.), (17.5, -22.)], plum);
        }
        "carimbo" => {
            p.circle_filled(at(0., -14.), 7.5, plum);
            fill(&[(-4., -9.), (4., -9.), (6., 4.), (-6., 4.)], plum);
            fill(&[(-18., 4.), (18., 4.), (18., 12.), (-18., 12.)], ink);
            line(vec![at(-20., 18.), at(20., 18.)], 3., yellow);
        }
        "relevo" => {
            sheet(46., 34.);
            for k in 0..5 {
                let y = -10. + 5. * k as f32;
                let hill = (0..=24)
                    .map(|i| {
                        let x = i as f32 / 12. - 1.;
                        at(17. * x, y + 3. - 7. * (-6. * x * x).exp())
                    })
                    .collect();
                line(hill, 1.5, plum);
            }
        }
        "foto" => {
            fill(&[(-9., -12.), (-6., -18.), (6., -18.), (9., -12.)], ink);
            let body = Rect::from_center_size(at(0., 3.), vec2(44., 30.));
            p.rect_filled(body, 3., ink);
            fill(&[(-8., -5.), (8., -5.), (12., 12.), (-12., 12.)], c.painel);
            p.circle_filled(at(17., -7.), 2., yellow);
        }
        "strass" => {
            for i in 0..12 {
                let (s, k) = (i as f32 / 12. * TAU).sin_cos();
                let color = [plum, blue, yellow][i % 3];
                p.circle_filled(at(18. * k, 18. * s), 3.8, color);
            }
        }
        "pontos" => {
            for x in -4_i32..=4 {
                for y in -2_i32..=2 {
                    let (x, y) = (x as f32, y as f32);
                    let lift = 5. * (x * 0.8).sin();
                    let size = 2.6 - 0.75 * y.abs();
                    p.circle_filled(at(5.2 * x, 7. * y + lift), size, blue);
                }
            }
        }
        _ => {
            sheet(34., 46.);
            fill(&[(5., -23.), (17., -11.), (5., -11.)], CLARO.borda);
        }
    }
}

/// Fundo de um cartão com o canto de cima cortado.
fn card(ui: &mut Ui, size: egui::Vec2, name: &str) -> egui::Response {
    const CUT: f32 = 12.;
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    let c = t(ui);
    let (width, edge, fill) = if res.hovered() || res.has_focus() {
        (2_f32, c.primaria, c.tinta_ativa)
    } else {
        (1., c.borda, c.elevado)
    };
    let r = r.shrink(width / 2.);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            r.left_top(),
            r.right_top() - vec2(CUT, 0.),
            r.right_top() + vec2(0., CUT),
            r.right_bottom(),
            r.left_bottom(),
        ],
        fill,
        Stroke::new(width, edge),
    ));
    res
}
/// Texto de uma linha, cortado com reticências na largura dada.
fn line_of(ui: &Ui, text: String, size: f32, ink: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(size), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

impl App {
    fn start_model(&mut self, index: usize) {
        let m = &MODELS[index];
        let mut doc = self.blank_doc();
        if let Some(size) = m.size {
            doc.size = size;
            doc.marks = m.panel == Panel::Marks;
        }
        if self.pristine() {
            self.reset(doc, None)
        } else {
            self.new_tab(doc, None)
        }
        self.desktop.home = false;
        self.workspace.library = false;
        self.show_panel(m.panel, m.section);
        self.message = m.name.into();
    }
    /// Ações da tela inicial. Em janela estreita ficam em uma faixa no alto.
    fn home_actions(&mut self, ui: &mut Ui, narrow: bool) {
        let size = |ui: &Ui, wide: f32| {
            let width = if narrow { wide } else { ui.available_width() };
            vec2(width, 32.)
        };
        if primary(ui, "Novo projeto") {
            self.start_model(0);
        }
        let wide = size(ui, 106.);
        if push(ui, "Abrir arquivo…", true, wide).clicked() {
            self.run(App::browse);
        }
        let wide = size(ui, 128.);
        if push(ui, "Continuar editando", true, wide)
            .on_hover_text("Volta ao projeto que está aberto")
            .clicked()
        {
            self.desktop.home = false;
        }
        let wide = size(ui, 116.);
        if push(ui, "Abrir biblioteca", true, wide).clicked() {
            self.desktop.home = false;
            self.workspace.library = true;
        }
        let wide = size(ui, 136.);
        if push(ui, "Recuperar projetos…", true, wide)
            .on_hover_text("Procura abas que não foram salvas na última vez")
            .clicked()
        {
            self.run(|a| a.find_recovery(true));
        }
    }
    fn home_brand(&mut self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
        crate::logo::paint(ui.painter(), r);
        ui.label(RichText::new("RustCut").font(theme::titulo(24.)));
    }
    fn home_about(&mut self, ui: &mut Ui) {
        if ui.link("Sobre").clicked() {
            self.desktop.about = true;
        }
        note(ui, concat!("Versão ", env!("CARGO_PKG_VERSION")));
    }
    fn models(&mut self, ui: &mut Ui) {
        const GAP: f32 = 12.;
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        let room = ui.available_width();
        // Cinco por linha no máximo: os dez formatos fecham em duas linhas iguais.
        let cols = (((room + GAP) / (232. + GAP)).floor() as usize).clamp(1, 5);
        let width = ((room - GAP * (cols - 1) as f32) / cols as f32).min(290.);
        let c = t(ui);
        for first in (0..MODELS.len()).step_by(cols) {
            ui.horizontal(|ui| {
                for (i, m) in MODELS.iter().enumerate().skip(first).take(cols) {
                    let size = m.size.unwrap_or_else(|| self.blank_doc().size);
                    let res = card(ui, vec2(width, 72.), m.name);
                    let r = res.rect;
                    model_icon(ui.painter(), r.left_center() + vec2(38., 0.), m.key);
                    let factor = self.settings.unit.factor();
                    let [w, h] = size.map(|v| {
                        let v = format!("{:.1}", v / factor);
                        v.trim_end_matches(".0").replace('.', ",")
                    });
                    let unit = self.settings.unit.label();
                    let label = r.width() - 84.;
                    for (dy, text, size, ink) in [
                        (-9., m.name.to_owned(), 14., c.tinta),
                        (11., format!("{w} × {h} {unit}"), 12., c.apoio),
                    ] {
                        let text = line_of(ui, text, size, ink, label);
                        let at = r.left_center() + vec2(74., dy - text.size().y / 2.);
                        ui.painter().galley(at, text, ink);
                    }
                    if res.clicked() {
                        self.start_model(i);
                    }
                }
            });
        }
    }
    pub fn welcome(&mut self, ctx: &egui::Context) {
        let c = theme::of(ctx);
        if ctx.screen_rect().width() < 900. {
            egui::TopBottomPanel::top("inicio")
                .frame(Frame::new().fill(c.janela).inner_margin(10))
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8., 8.);
                    ui.horizontal(|ui| {
                        self.home_brand(ui);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.home_about(ui);
                        });
                    });
                    ui.horizontal_wrapped(|ui| self.home_actions(ui, true));
                });
        } else {
            egui::SidePanel::left("inicio")
                .exact_width(260.)
                .resizable(false)
                .frame(Frame::new().fill(c.janela).inner_margin(20))
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing = vec2(12., 10.);
                    ui.horizontal(|ui| self.home_brand(ui));
                    ui.add_space(14.);
                    self.home_actions(ui, false);
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                        self.home_about(ui);
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(c.painel))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("inicio")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let side = if ui.available_width() < 900. { 20 } else { 32 };
                        Frame::new()
                            .inner_margin(egui::Margin::symmetric(side, 22))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Começar por um formato")
                                        .font(theme::titulo(19.)),
                                );
                                ui.add_space(4.);
                                self.models(ui);
                                ui.add_space(20.);
                                ui.label(
                                    RichText::new("Abertos há pouco").font(theme::titulo(19.)),
                                );
                                ui.add_space(4.);
                                self.home_recent(ui);
                            });
                    });
            });
    }
}
#[test]
fn model_icons_are_drawn() {
    let ctx = egui::Context::default();
    let center = egui::pos2(40., 40.);
    let card = egui::Rect::from_center_size(center, vec2(48., 48.));
    for Model { key, .. } in &MODELS {
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            model_icon(&ctx.layer_painter(egui::LayerId::background()), center, key);
        });
        assert!(!output.shapes.is_empty());
        for shape in &output.shapes {
            assert!(
                card.contains_rect(shape.shape.visual_bounding_rect()),
                "{key}"
            );
        }
        assert!(
            !ctx.tessellate(output.shapes, output.pixels_per_point)
                .is_empty()
        );
    }
}

#[test]
fn models_open_their_page() {
    for (i, m) in MODELS.iter().enumerate() {
        let mut app = App::default();
        app.start_model(i);
        assert_eq!(app.doc.size, m.size.unwrap_or(app.blank_doc().size));
        assert!(app.panel == m.panel && app.desktop.section == m.section);
        assert!(app.desktop.inspector && app.section().is_some());
        assert_eq!(app.doc.marks, m.key == "adesivos");
        assert!(!app.doc.marks || app.doc.registration_valid());
        assert!(app.doc.shapes.is_empty());
        assert!(app.doc.validate().is_ok());
    }
}

#[test]
fn model_keeps_the_open_project() {
    let mut app = App::default();
    app.doc
        .shapes
        .push(Shape::new("Linha", vec![vec![[0., 0.], [1., 1.]]], INK));
    let original = app.doc.clone();
    app.start_model(1);
    assert!(app.doc.marks && app.panel == Panel::Marks);
    app.activate(0);
    assert_eq!(app.doc, original);
}
