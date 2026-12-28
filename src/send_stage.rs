// SPDX-License-Identifier: GPL-3.0-or-later
//! A prévia do Enviar: tocar o corte, ver as imagens por baixo, mover as peças e a peça de teste.
use super::plotter::Batch;
use super::*;
use crate::icons::Icon;
use crate::shell::edit_sections::{amount, bar, icon_tile, push, share};
use crate::theme::{self, t};
use crate::ui::{Check, note, primary};
use egui::{Align2, FontId, Rect, Stroke, Ui, vec2};
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Form {
    Square,
    Circle,
    Triangle,
    Star,
    Both,
}
const FORMS: [(Form, &str); 5] = [
    (Form::Square, "Quadrado"),
    (Form::Circle, "Círculo"),
    (Form::Triangle, "Triângulo"),
    (Form::Star, "Estrela"),
    (Form::Both, "Triângulo dentro do quadrado"),
];
/// A forma que sai no lugar do trabalho, para experimentar o material.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Sample {
    pub form: Form,
    /// Canto de cima, à esquerda, em mm da folha.
    pub at: Pt,
    pub size: f64,
}
pub(crate) struct Stage {
    pub sample: Option<Sample>,
    pub images: bool,
    /// Força das imagens na prévia, em %.
    pub opacity: f64,
    clock: Clock,
}
impl Default for Stage {
    fn default() -> Self {
        Self {
            sample: None,
            images: true,
            opacity: 35.,
            clock: Clock::default(),
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Clock {
    last: Option<(u64, f64)>,
}
impl Clock {
    fn advance(&mut self, progress: &mut f32, duration: f64, pass: u64, now: f64) {
        let Some((previous, time)) = self.last else {
            return;
        };
        // Sem o quadro anterior, a prévia esteve fora da tela. Pausa sem correr atrás.
        if previous.checked_add(1) != Some(pass) || !duration.is_finite() || duration <= 0. {
            self.last = None;
            return;
        }
        *progress = (*progress + ((now - time).max(0.) / duration) as f32).min(1.);
        self.last = (*progress < 1.).then_some((pass, now));
    }
}
impl Sample {
    pub fn shape(&self) -> Shape {
        let [x, y] = self.at;
        let s = self.size;
        let all = Bounds::between([x, y], [x + s, y + s]);
        let triangle = |b: Bounds| {
            let [a, c] = [b.min, b.max];
            vec![
                [(a[0] + c[0]) / 2., a[1]],
                c,
                [a[0], c[1]],
                [(a[0] + c[0]) / 2., a[1]],
            ]
        };
        let paths = match self.form {
            Form::Square => vec![all.rect()],
            Form::Circle => vec![radial(all, 72, false)],
            Form::Triangle => vec![triangle(all)],
            Form::Star => vec![radial(all, 5, true)],
            Form::Both => vec![triangle(all.pad(-0.25 * s)), all.rect()],
        };
        Shape::new("Teste de corte", paths, TEAL)
    }
}
impl App {
    /// O que a prévia mostra e a máquina recebe: a folha ou a forma de teste.
    pub(crate) fn stage_batch(&self) -> Batch {
        let mut batch = self.batch();
        let Some(sample) = self.stage.sample else {
            return batch;
        };
        batch.name = "Teste de corte".into();
        batch.setup.plain();
        batch.doc.marks = false;
        batch.doc.shapes = vec![sample.shape()];
        batch
    }
    pub(crate) fn stage_view(&self) -> (Cow<'_, Doc>, Cow<'_, plotter::Setup>) {
        if self.stage.sample.is_some() {
            let batch = self.stage_batch();
            (Cow::Owned(batch.doc), Cow::Owned(batch.setup))
        } else {
            (self.cut_document(), self.send_setup())
        }
    }
    /// Um ponto da prévia na folha, com o espelhamento desfeito.
    pub(crate) fn stage_point(&self, at: Pt) -> Pt {
        self.fleet.setup.output_point(at, self.doc.size[0])
    }
    /// A peça que a pessoa pode pegar na prévia.
    pub(crate) fn stage_hit(&self, at: Pt, tol: f64) -> Option<usize> {
        self.doc.shapes.iter().rposition(|s| {
            let seen = s.action != Action::Print || self.stage.images;
            seen && !s.hidden && !s.locked && s.hit(at, tol)
        })
    }
    /// Leva a forma de teste junto com o cursor, sem sair da folha.
    pub(crate) fn drag_sample(&mut self, by: Pt) {
        let size = self.doc.size;
        if let Some(s) = &mut self.stage.sample {
            s.at = std::array::from_fn(|i| (s.at[i] + by[i]).clamp(0., (size[i] - s.size).max(0.)));
        }
    }
    /// Botões de tocar, pausar e repetir no canto da prévia.
    pub(crate) fn stage_controls(&mut self, ui: &mut Ui, area: Rect) {
        let (doc, setup) = self.stage_view();
        let duration = plotter::preview_seconds(&doc, &setup);
        drop((doc, setup));
        let able = duration.is_finite() && duration > 0.;
        let pass = ui.ctx().cumulative_pass_nr();
        let now = ui.input(|i| i.time);
        self.stage
            .clock
            .advance(&mut self.preview, duration, pass, now);
        let playing = self.stage.clock.last.is_some();
        let text = if able {
            let at = f64::from(self.preview) * duration;
            format!("{} / {} s", tenths(at), tenths(duration))
        } else {
            "Nada para cortar".to_owned()
        };
        let c = t(ui);
        let font = FontId::proportional(12.);
        let label = ui.painter().layout_no_wrap(text, font, c.apoio);
        let size = vec2(label.size().x + 12. + 2. * 32. + 8., 36.);
        let at = area.right_top() + vec2(-size.x - 12., 10.);
        let r = Rect::from_min_size(at, size);
        if !area.contains_rect(r) {
            return;
        }
        ui.interact(
            r,
            ui.id().with("tocar o corte"),
            egui::Sense::click_and_drag(),
        );
        let edge = Stroke::new(1_f32, c.borda);
        ui.painter().rect(
            r,
            theme::RAIO,
            theme::solta(),
            edge,
            egui::StrokeKind::Inside,
        );
        ui.painter().galley(
            r.left_center() + vec2(10., -label.size().y / 2.),
            label,
            c.apoio,
        );
        let inside = Rect::from_min_max(egui::pos2(r.right() - 70., r.top() + 3.), r.max);
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inside)
                .layout(egui::Layout::left_to_right(egui::Align::Min)),
        );
        row.spacing_mut().item_spacing.x = 4.;
        let (icon, tip) = if playing {
            (Icon::Pause, "Pausar")
        } else {
            (Icon::Play, "Mostrar o caminho do corte")
        };
        let key = vec2(31., 30.);
        let toggle = icon_tile(&mut row, icon, tip, able, playing, key);
        let again = icon_tile(&mut row, Icon::Loop, "Repetir do começo", able, false, key);
        if again || toggle && !playing && self.preview >= 1. {
            self.preview = 0.;
        }
        if toggle || again {
            self.stage.clock.last = (again || !playing).then_some((pass, now));
        }
        if again || toggle && !playing {
            // Junto com o desenho, o programa confere o trabalho com o driver, sem máquina.
            self.stage_check(ui.ctx());
        }
        if self.stage.clock.last.is_some() {
            ui.ctx().request_repaint();
        }
        self.areas_button(ui, area, r);
    }
    /// A conferência que não manda nada para a máquina. O resultado aparece embaixo.
    fn stage_check(&mut self, ctx: &egui::Context) {
        if self.fleet.busy() || self.on_cricut() || !plotter::driver_ready() {
            return;
        }
        let batch = self.stage_batch();
        if let Err(e) = self.fleet.launch(ctx, batch, true) {
            self.message = crate::plain::explain(&e);
        }
    }
    /// O avanço da prévia, na lista de todos os ajustes.
    pub(crate) fn stage_slider(&mut self, ui: &mut Ui) {
        let mut percent = self.preview * 100.;
        if amount(ui, "Progresso da prévia", &mut percent, 0. ..=100., "%", 0) {
            self.preview = percent / 100.;
            self.stage.clock.last = None;
        }
    }
    /// Escolha da forma, dentro do menu do botão Teste.
    pub(crate) fn sample_menu(&mut self, ui: &mut Ui) {
        crate::shell::chrome(ui);
        ui.set_width(250.);
        let ink = theme::titulo(13.5);
        ui.label(egui::RichText::new("Teste de corte").font(ink));
        note(
            ui,
            "Escolha uma forma. Ela aparece na folha e pode ser arrastada.",
        );
        let now = self.stage.sample;
        let mut chosen = None;
        ui.horizontal(|ui| {
            let size = share(ui, FORMS.len(), 42.);
            for (form, name) in FORMS {
                let on = now.is_some_and(|s| s.form == form);
                let hit = crate::shell::edit_sections::tile(ui, name, true, on, size, |p, r, c| {
                    let sample = Sample {
                        form,
                        at: [0.; 2],
                        size: 20.,
                    };
                    let corner = r.center() - vec2(10., 10.);
                    for path in sample.shape().paths {
                        let line = path.iter().map(|q| corner + vec2(q[0] as f32, q[1] as f32));
                        p.add(egui::Shape::line(line.collect(), Stroke::new(1.6_f32, c)));
                    }
                });
                if hit {
                    chosen = Some(form);
                }
            }
        });
        let mut size = now.map_or(10., |s| s.size);
        let most = self.doc.size[0].min(self.doc.size[1]).clamp(5., 100.);
        let resized = amount(ui, "Tamanho", &mut size, 5. ..=most, "mm", 0);
        if chosen.is_some() || resized {
            let old = now.unwrap_or(Sample {
                form: Form::Square,
                at: [10.; 2],
                size,
            });
            self.stage.sample = Some(Sample {
                form: chosen.unwrap_or(old.form),
                size,
                ..old
            });
            self.drag_sample([0.; 2]);
            self.preview = 1.;
        }
        note(
            ui,
            "Usa o material, a lâmina e a força escolhidos, sem marcas de registro.",
        );
        if self.stage.sample.is_some() && bar(ui, "Voltar ao trabalho", true).clicked() {
            self.stage.sample = None;
            self.preview = 1.;
            ui.memory_mut(|m| m.close_popup());
        }
    }
    pub(crate) fn send_buttons(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let testing = self.stage.sample.is_some();
            let label = if testing { "Teste ligado" } else { "Teste" };
            let res = push(ui, label, true, vec2(92., 34.))
                .on_hover_text("Corta uma forma simples para experimentar o material");
            #[cfg(test)]
            crate::ui::marca(ui, "envio.teste", res.rect);
            if testing {
                let edge = Stroke::new(1.5_f32, t(ui).primaria);
                ui.painter()
                    .rect_stroke(res.rect, theme::RAIO, edge, egui::StrokeKind::Inside);
            }
            let id = res.id.with("formas de teste");
            if res.clicked() {
                ui.memory_mut(|m| m.toggle_popup(id));
            }
            egui::popup::popup_above_or_below_widget(
                ui,
                id,
                &res,
                egui::AboveOrBelow::Above,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| ui.vertical(|ui| self.sample_menu(ui)),
            );
            let file = self.on_cricut();
            let live = self.fleet.setup.link != "Sim" || file;
            let size = vec2(ui.available_width(), 34.);
            let name = if file {
                "Salvar para o Design Space…"
            } else if testing {
                "Enviar o teste"
            } else {
                "Enviar para a máquina"
            };
            let send = ui
                .allocate_ui(size, |ui| {
                    ui.add_enabled_ui(live, |ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                            primary(ui, name)
                        })
                        .inner
                    })
                })
                .inner;
            send.response
                .on_disabled_hover_text("Escolha uma conexão para enviar à máquina");
            if send.inner {
                let batch = self.stage_batch();
                if file {
                    self.run(|a| a.save_cricut(&batch.doc));
                } else {
                    self.launch_batch(ui.ctx(), batch);
                }
            }
        });
    }
    /// Imagens na prévia: ligar, desligar e a força delas.
    pub(crate) fn stage_images(&mut self, ui: &mut Ui, named: bool) {
        let s = &mut self.stage;
        if named {
            ui.check(&mut s.images, "Mostrar imagens")
                .on_hover_text("Mostra o que vai ser impresso, por baixo das linhas");
        } else if icon_tile(
            ui,
            Icon::Photo,
            "Mostrar imagens",
            true,
            s.images,
            vec2(30., 28.),
        ) {
            s.images = !s.images;
        }
        ui.add_enabled_ui(s.images, |ui| {
            let field = egui::DragValue::new(&mut s.opacity)
                .range(5. ..=100.)
                .speed(0.5)
                .max_decimals(0)
                .suffix("%");
            ui.add_sized(vec2(52., 26.), field)
                .on_hover_text("Força das imagens na prévia");
        });
    }
}
fn tenths(v: f64) -> String {
    format!("{v:.1}").replace('.', ",")
}
/// Rótulo da forma de teste na folha.
pub(crate) fn sample_label(p: &egui::Painter, r: Rect) {
    let c = theme::of(p.ctx());
    let text = "Teste • arraste para mover";
    let font = FontId::proportional(11.5);
    let galley = p.layout_no_wrap(text.into(), font, c.tinta);
    let at = Align2::CENTER_TOP.anchor_size(r.center_bottom() + vec2(0., 8.), galley.size());
    p.rect_filled(at.expand2(vec2(7., 3.)), theme::RAIO, theme::solta());
    p.galley(at.min, galley, c.tinta);
}

#[test]
fn preview_duration_pause_and_return() {
    let mut clock = Clock {
        last: Some((1, 10.)),
    };
    let mut progress = 0.;
    clock.advance(&mut progress, 8., 2, 12.);
    assert_eq!(progress, 0.25);
    clock.advance(&mut progress, 4., 3, 13.);
    assert_eq!(progress, 0.5);
    clock.advance(&mut progress, 4., 8, 90.);
    assert_eq!(progress, 0.5);
    assert!(clock.last.is_none());
    clock.last = Some((8, 90.));
    clock.advance(&mut progress, 4., 9, 93.);
    assert_eq!(progress, 1.);
    assert!(clock.last.is_none());
    clock.last = Some((9, 93.));
    clock.advance(&mut progress, 0., 10, 94.);
    assert!(clock.last.is_none());
}
#[test]
fn the_sample_replaces_the_work_and_stays_on_the_sheet() {
    let mut app = App::default();
    let art = Bounds::between([50.; 2], [90.; 2]).rect();
    app.doc.shapes.push(Shape::new("Peça", vec![art], INK));
    app.doc.marks = true;
    app.fleet.setup.mirror_x = true;
    assert_eq!(app.stage_batch().doc.shapes[0].name, "Peça");
    for (form, _) in FORMS {
        app.stage.sample = Some(Sample {
            form,
            at: [10.; 2],
            size: 20.,
        });
        let batch = app.stage_batch();
        assert_eq!(batch.doc.shapes.len(), 1);
        assert!(!batch.doc.marks && !batch.setup.mirror_x);
        let b = batch.doc.shapes[0].bbox();
        assert!(
            (b.max[0] - b.min[0]) <= 20.01 && b.min[0] >= 9.99,
            "{form:?}"
        );
        assert!(!plotter::selected_paths(&batch.doc, &batch.setup).is_empty());
    }
    app.drag_sample([5., -500.]);
    assert_eq!(app.stage.sample.unwrap().at, [15., 0.]);
    app.drag_sample([9999.; 2]);
    assert_eq!(app.stage.sample.unwrap().at, app.doc.size.map(|v| v - 20.));
    // A folha não muda com o teste.
    assert_eq!(app.doc.shapes.len(), 1);
    app.stage.sample = None;
    assert!(app.stage_batch().doc.marks && app.stage_batch().setup.mirror_x);
}
#[test]
fn pieces_and_the_sample_are_dragged_in_the_preview() -> Result<()> {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    let ctx = egui::Context::default();
    crate::ui::style(&ctx);
    let mut app = App::default();
    app.new_design();
    app.doc.size = [200.; 2];
    app.fleet.setup.mat = "no_mat".into();
    let art = Bounds::between([80.; 2], [120.; 2]).rect();
    app.doc.shapes.push(Shape::new("Peça", vec![art], INK));
    app.panel = Panel::Cut;
    app.desktop.send_standard = true;
    let frame = |app: &mut App, events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366., 768.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.pressing = ctx.input(|i| i.pointer.primary_down());
            app.held &= app.pressing;
            app.render(ctx);
        });
    };
    for _ in 0..3 {
        frame(&mut app, vec![]);
    }
    let paper = crate::ui::marcado(&ctx, "papel").context("papel")?;
    let k = paper.width() / 200.;
    let drag = |app: &mut App, from: Pt, by: Pt| {
        let at = |p: Pt| paper.min + vec2(p[0] as f32, p[1] as f32) * k;
        let to = [from[0] + by[0], from[1] + by[1]];
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(app, vec![Event::PointerMoved(at(from))]);
        frame(app, vec![button(at(from), true)]);
        let half = [from[0] + by[0] / 2., from[1] + by[1] / 2.];
        frame(app, vec![Event::PointerMoved(at(half))]);
        frame(app, vec![Event::PointerMoved(at(to))]);
        frame(app, vec![button(at(to), false)]);
        frame(app, vec![]);
    };
    let before = app.doc.clone();
    drag(&mut app, [100., 100.], [23., -30.]);
    let min = app.doc.shapes[0].bbox().min;
    assert!(distance(min, [103., 50.]) < 1.6, "{min:?}");
    assert!(app.panel == Panel::Cut && app.undo.len() == 1);
    app.history(true);
    assert!(app.doc == before);
    // Espelhada, a peça segue o cursor na tela.
    app.fleet.setup.mirror_x = true;
    drag(&mut app, [100., 100.], [20., 0.]);
    let min = app.doc.shapes[0].bbox().min;
    assert!(distance(min, [60., 80.]) < 1.6, "{min:?}");
    app.fleet.setup.mirror_x = false;
    // Com o teste ligado, só a forma dele se move.
    app.stage.sample = Some(Sample {
        form: Form::Circle,
        at: [10.; 2],
        size: 20.,
    });
    let before = app.doc.clone();
    drag(&mut app, [20., 20.], [50., 40.]);
    assert!(distance(app.stage.sample.unwrap().at, [60., 50.]) < 1.6);
    drag(&mut app, [70., 100.], [10., 10.]);
    assert!(app.doc == before);
    Ok(())
}
