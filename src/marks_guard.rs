// SPDX-License-Identifier: GPL-3.0-or-later
//! O que a máquina escolhida consegue ler nas marcas de registro, conferido antes de imprimir,
//! de abrir o Enviar e de mandar cortar. Uma folha impressa com a marca errada é papel perdido.
use super::*;
use crate::plotter::{Batch, cricut, force_max, four_marks, model_name, reach, speed_max};
use crate::shell::edit_sections::{amount, bar, choice, entry, push, share};
use crate::theme::t;
use crate::ui::note;
use egui::{RichText, Ui};

/// Medidas que o programa informa à máquina antes da busca. Outras não são reconhecidas.
const LENGTH: f64 = 20.;
const WIDTH: f32 = 0.5;
/// A busca começa 10 mm antes da marca, então ela não pode ficar mais perto da borda.
const INSET: f64 = 10.;
/// Menor distância entre as marcas, nos dois sentidos.
const SPAN: f64 = 45.;

/// O que está esperando a resposta da pessoa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Next {
    Print,
    /// Gravar o PDF, que costuma ir para a impressora.
    Pdf,
    /// Abrir a tela Enviar.
    Open,
    /// Mandar para a máquina.
    Cut,
}
#[derive(Default)]
pub(crate) struct Guard {
    pub asking: Option<Next>,
    settled: bool,
}
/// O que impede a leitura.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Reading {
    pub wrong: Vec<String>,
    /// Falta algo que ajustar as marcas não resolve, como uma folha menor.
    pub stuck: bool,
}
fn mm(v: f64) -> String {
    let v = format!("{v:.2}");
    v.trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}
pub(crate) fn reading(doc: &Doc, model: &str) -> Reading {
    let mut out = Reading::default();
    // A Cricut usa as marcas do programa dela, então estas não impedem nada.
    if !doc.marks || cricut(model) {
        return out;
    }
    let r = doc.registration_settings;
    let name = model_name(model);
    let four = four_marks(model);
    if r.four != four {
        let (reads, has) = if four { (4, 3) } else { (3, 4) };
        out.wrong.push(format!(
            "A {name} lê {reads} marcas, e esta página tem {has}."
        ));
    }
    if (r.length - LENGTH).abs() > 0.01 {
        out.wrong.push(format!(
            "As marcas têm {} mm de comprimento. A máquina procura marcas de {} mm.",
            mm(r.length),
            mm(LENGTH)
        ));
    }
    if (r.width - WIDTH).abs() > 0.001 {
        out.wrong.push(format!(
            "As marcas têm {} mm de espessura. A máquina procura marcas de {} mm.",
            mm(r.width.into()),
            mm(WIDTH.into())
        ));
    }
    let near = r.inset.iter().copied().fold(f64::INFINITY, f64::min);
    if near < INSET - 0.001 {
        out.wrong.push(format!(
            "Uma marca fica a {} mm da borda. O mínimo é {} mm.",
            mm(near),
            mm(INSET)
        ));
    }
    if doc.size[0] > reach(model) + 0.001 {
        out.stuck = true;
        out.wrong.push(format!(
            "A folha tem {} mm de largura, e a {name} alcança {} mm. Escolha uma folha menor em Folha e base.",
            mm(doc.size[0]),
            mm(reach(model))
        ));
    }
    if doc.size.iter().any(|v| *v < SPAN + 2. * INSET) {
        out.stuck = true;
        out.wrong
            .push("As marcas não cabem nesta folha. Use uma folha maior.".into());
    } else if doc.registration_bounds().size().iter().any(|v| *v < SPAN) {
        out.wrong
            .push("As marcas estão perto demais umas das outras.".into());
    }
    out
}
/// As marcas mais parecidas com as atuais que a máquina lê.
pub(crate) fn fitted(mut r: Registration, size: Pt, model: &str) -> Registration {
    if cricut(model) {
        return r;
    }
    r.four = four_marks(model);
    r.length = LENGTH;
    r.width = WIDTH;
    for (axis, width) in size.into_iter().enumerate() {
        let sides = [axis, axis + 2];
        for i in sides {
            r.inset[i] = r.inset[i].max(INSET);
        }
        // Sem espaço entre as marcas, as duas margens cedem a mesma parte.
        let room = (width - SPAN).max(2. * INSET);
        let extra = sides.map(|i| r.inset[i] - INSET);
        let k = ((room - 2. * INSET) / (extra[0] + extra[1]).max(1e-9)).min(1.);
        for (i, extra) in sides.into_iter().zip(extra) {
            r.inset[i] = INSET + extra * k;
        }
    }
    r
}
/// Peças impressas em cima das marcas ou da área livre em volta delas.
pub(crate) fn covering(doc: &Doc) -> usize {
    if !doc.marks || !doc.registration_valid() {
        return 0;
    }
    let zones = doc.registration_zones();
    let meets = |b: Bounds| {
        (zones.iter()).any(|z| (0..2).all(|i| b.min[i] <= z.max[i] && b.max[i] >= z.min[i]))
    };
    doc.visible()
        .filter(|s| !s.no_print)
        .filter(|s| {
            if s.fill || s.raster.is_some() {
                return meets(s.bbox());
            }
            // De uma moldura vazia só a linha é impressa.
            (s.paths.iter().flat_map(|p| p.windows(2))).any(|w| meets(Bounds::between(w[0], w[1])))
        })
        .count()
}
fn covered(n: usize) -> String {
    if n == 1 {
        "Uma peça pode cobrir as marcas de registro.".into()
    } else {
        format!("{n} peças podem cobrir as marcas de registro.")
    }
}

impl App {
    fn locked_marks(&self) -> bool {
        !self.settings.free_marks
    }
    /// Marcas para a máquina de agora, quando a trava está ligada.
    pub(crate) fn fit_marks(&mut self) {
        let model = &self.fleet.setup.model;
        self.doc.registration_settings =
            fitted(self.doc.registration_settings, self.doc.size, model);
    }
    /// Roda uma parte da tela em que a máquina pode ser trocada.
    pub(crate) fn with_machine(&mut self, ui: &mut Ui, show: fn(&mut Self, &mut Ui)) {
        let was = self.fleet.setup.model.clone();
        show(self, ui);
        if self.fleet.setup.model != was {
            self.machine_changed();
        }
    }
    /// Leva força, velocidade e marcas para dentro do que a máquina nova aceita.
    pub(crate) fn machine_changed(&mut self) {
        let model = self.fleet.setup.model.clone();
        let (force, speed) = (force_max(&model), speed_max(&model));
        self.fleet.setup.fit_model();
        if cricut(&model) {
            // Estes ajustes ficam em Todos os ajustes, que a Cricut não tem.
            self.fleet.setup.mirror_x = false;
            self.fleet.selection_only = false;
            self.areas.close();
        }
        self.areas.fit(&model);
        let strong = self.doc.pressure > force || self.doc.speed > speed;
        let marks = self.locked_marks()
            && self.doc.marks
            && fitted(self.doc.registration_settings, self.doc.size, &model)
                != self.doc.registration_settings;
        if !strong && !marks {
            return;
        }
        self.checkpoint();
        self.doc.pressure = self.doc.pressure.min(force);
        self.doc.speed = self.doc.speed.min(speed);
        let name = model_name(&model);
        if marks {
            self.fit_marks();
            self.message = format!(
                "Marcas ajustadas para a {name}. Se a folha já foi impressa, imprima de novo"
            );
        } else {
            self.message = format!("Força e velocidade ajustadas para a {name}");
        }
    }
    /// Confere as marcas antes de uma ação. Devolve se ela deve esperar.
    pub(crate) fn marks_stop(&mut self, next: Next) -> bool {
        if std::mem::take(&mut self.guard.settled) || !self.doc.marks {
            return false;
        }
        let wrong = !reading(&self.doc, &self.fleet.setup.model).wrong.is_empty();
        // Com a folha já impressa, cobrir a marca não tem mais conserto aqui.
        let over = matches!(next, Next::Print | Next::Pdf) && covering(&self.doc.for_print()) > 0;
        if wrong || over {
            self.guard.asking = Some(next);
        }
        wrong || over
    }
    /// Manda para a máquina, ou explica por que ela não leria as marcas.
    pub(crate) fn launch_batch(&mut self, ctx: &egui::Context, batch: Batch) {
        if batch.doc.marks && self.marks_stop(Next::Cut) {
            return;
        }
        let name = if self.stage.sample.is_some() {
            batch.name.clone()
        } else {
            self.title()
        };
        self.run(|a| {
            a.fleet.launch(ctx, batch, false)?;
            if a.fleet.busy() {
                a.message = format!("Enviando “{name}”. Não desligue a máquina nem tire a folha");
            }
            Ok(())
        });
    }
    pub(crate) fn marks_window(&mut self, ctx: &egui::Context) {
        let Some(next) = self.guard.asking else {
            return;
        };
        let state = reading(&self.doc, &self.fleet.setup.model);
        let over = if matches!(next, Next::Print | Next::Pdf) {
            covering(&self.doc.for_print())
        } else {
            0
        };
        let name = model_name(&self.fleet.setup.model);
        let title = if state.wrong.is_empty() {
            "Marcas cobertas"
        } else {
            "A máquina não vai ler estas marcas"
        };
        let fixable = !state.stuck && !state.wrong.is_empty();
        let force = match next {
            Next::Print => state.wrong.is_empty() || self.settings.free_marks,
            Next::Open | Next::Pdf => true,
            Next::Cut => false,
        };
        let (mut fix, mut go, mut back) = (false, false, false);
        let width = (ctx.screen_rect().width() - 60.).min(470.);
        let open = crate::dialog::show(ctx, title, width, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
            for line in &state.wrong {
                ui.label(RichText::new(format!("•  {line}")));
            }
            if over > 0 {
                ui.label(covered(over));
                note(
                    ui,
                    "Afaste as peças das áreas sombreadas nos cantos da folha.",
                );
            }
            if !state.wrong.is_empty() {
                note(
                    ui,
                    if matches!(next, Next::Print | Next::Pdf) {
                        "Impressa assim, a folha não poderia ser cortada."
                    } else {
                        "Se a folha já foi impressa, imprima de novo depois do ajuste."
                    },
                );
            }
            if fixable {
                let label = match next {
                    Next::Print => format!("Ajustar para a {name} e imprimir"),
                    Next::Pdf => format!("Ajustar para a {name} e salvar"),
                    _ => format!("Ajustar para a {name}"),
                };
                fix = crate::ui::primary(ui, &label);
            }
            ui.horizontal(|ui| {
                let size = share(ui, if force { 2 } else { 1 }, 32.);
                back = push(ui, "Voltar", true, size).clicked();
                if force {
                    let label = match next {
                        Next::Print => "Imprimir assim mesmo",
                        Next::Pdf => "Salvar assim mesmo",
                        _ => "Abrir assim mesmo",
                    };
                    go = push(ui, label, true, size).clicked();
                }
            });
        });
        if fix {
            self.checkpoint();
            self.fit_marks();
            self.message = format!("Marcas ajustadas para a {name}");
            // O ajuste muda a posição das marcas, e uma peça pode ter ficado em cima delas.
            if matches!(next, Next::Print | Next::Pdf) && covering(&self.doc.for_print()) > 0 {
                return;
            }
        }
        if fix || go || back || !open {
            self.guard.asking = None;
        }
        if fix && next != Next::Cut || go {
            // A prancheta e as marcas já foram decididas.
            self.guard.settled = true;
            self.pages.settled = self.doc.board_count() > 1;
            match next {
                Next::Print => self.run(App::print_sheet),
                Next::Pdf => self.run(|a| a.save("pdf", true)),
                _ => self.panel_to(Panel::Cut),
            }
            self.guard.settled = false;
            self.pages.settled = false;
        }
    }
    /// Aviso com o botão de ajuste, no painel das marcas e no Enviar.
    pub(crate) fn marks_notice(&mut self, ui: &mut Ui) {
        let state = reading(&self.doc, &self.fleet.setup.model);
        if state.wrong.is_empty() {
            return;
        }
        for line in &state.wrong {
            ui.colored_label(t(ui).aviso, line);
        }
        let name = model_name(&self.fleet.setup.model);
        if !state.stuck {
            note(ui, "Depois do ajuste, imprima a folha de novo.");
            if bar(ui, &format!("Ajustar para a {name}"), true).clicked() {
                self.checkpoint();
                self.fit_marks();
            }
        }
    }
    /// Tipo, medidas e lugar das marcas.
    pub(crate) fn marks_settings(&mut self, ui: &mut Ui) {
        let mut marks = self.doc.marks;
        if ui.check(&mut marks, "Marcas de registro").changed() {
            self.checkpoint();
            if marks && self.locked_marks() {
                self.fit_marks();
            } else if marks {
                self.doc.registration_settings.four = four_marks(&self.fleet.setup.model);
            }
            self.doc.marks = marks;
        }
        let locked = self.locked_marks();
        let model = self.fleet.setup.model.clone();
        let size = self.doc.size;
        let mut r = self.doc.registration_settings;
        let on = self.doc.marks;
        ui.add_enabled_ui(on, |ui| {
            ui.add_enabled_ui(!locked, |ui| {
                choice(ui, &mut r.four, &[(false, "3 marcas"), (true, "4 marcas")]);
                amount(ui, "Comprimento", &mut r.length, 5. ..=100., "mm", 1);
                amount(ui, "Espessura", &mut r.width, 0.1..=2., "mm", 2);
            });
            // Cada lado vai até onde ainda sobra espaço entre as marcas.
            let range = |r: &Registration, side: usize| {
                if !locked {
                    return 1. ..=1000.;
                }
                let most = size[side % 2] - SPAN - r.inset[(side + 2) % 4];
                INSET..=most.max(INSET)
            };
            let mut inset = r.inset[0];
            let whole = if locked {
                let most = (size[0].min(size[1]) - SPAN) / 2.;
                INSET..=most.max(INSET)
            } else {
                1. ..=1000.
            };
            if entry(ui, "Distância da borda", &mut inset, whole, "mm", 2) {
                r.inset = [inset; 4];
            }
            ui.collapsing("Uma distância por lado", |ui| {
                for (side, label) in ["Esquerda", "Superior", "Direita", "Inferior"]
                    .into_iter()
                    .enumerate()
                {
                    let range = range(&r, side);
                    entry(ui, label, &mut r.inset[side], range, "mm", 2);
                }
            });
            if bar(ui, "Restaurar", true).clicked() {
                r = fitted(Registration::default(), size, &model);
            }
        });
        let mut only = locked;
        if ui
            .check(&mut only, "Só medidas que a máquina lê")
            .on_hover_text("Prende o tipo, o comprimento, a espessura e a distância da borda ao que a máquina escolhida lê")
            .changed()
        {
            self.settings.free_marks = !only;
        }
        if r != self.doc.registration_settings {
            self.checkpoint();
            self.doc.registration_settings = r;
        }
        self.marks_notice(ui);
        if !self.doc.marks {
            return;
        }
        if !self.doc.registration_valid() {
            ui.colored_label(
                t(ui).erro,
                "As marcas não cabem na folha. Reduza as margens ou o comprimento.",
            );
            return;
        }
        let over = covering(&self.doc);
        if over > 0 {
            ui.colored_label(t(ui).aviso, covered(over));
        }
        note(
            ui,
            "Mantenha livres as áreas sombreadas. As sombras são apenas de referência.",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(model: &str) -> App {
        let mut app = App::default();
        app.fleet.setup.model = model.into();
        app.doc.size = [210., 297.];
        app.doc.marks = true;
        app.fit_marks();
        app.desktop.home = false;
        app
    }
    #[test]
    fn marks_fit_every_machine() {
        for model in plotter::MODELS.iter().filter(|m| !cricut(m)) {
            for size in [[200., 200.], [150., 100.], [65., 65.], [200., 297.]] {
                for inset in [[10.; 4], [1.; 4], [90., 40., 60., 200.], [1000.; 4]] {
                    let wild = Registration {
                        inset,
                        length: 60.,
                        width: 2.,
                        four: !four_marks(model),
                    };
                    let mut doc = Doc {
                        size,
                        marks: true,
                        registration_settings: wild,
                        ..Default::default()
                    };
                    assert!(!reading(&doc, model).wrong.is_empty());
                    doc.registration_settings = fitted(wild, size, model);
                    assert_eq!(reading(&doc, model), Reading::default(), "{model} {size:?}");
                    assert!(doc.registration_valid(), "{model} {size:?} {inset:?}");
                    let again = fitted(doc.registration_settings, size, model);
                    assert!(
                        (again.inset.iter().zip(doc.registration_settings.inset))
                            .all(|(a, b)| (a - b).abs() < 1e-9)
                    );
                }
            }
        }
        // Uma folha maior que a máquina e a pequena demais não têm ajuste nas marcas.
        let mut doc = app("Cameo5_Alpha").doc;
        assert!(reading(&doc, "Portrait3").stuck);
        doc.size = [60., 60.];
        assert!(reading(&doc, "Cameo5_Alpha").stuck);
        doc.marks = false;
        assert_eq!(reading(&doc, "Cameo4"), Reading::default());
    }
    #[test]
    fn printing_opening_and_cutting_wait_for_readable_marks() {
        let mut a = app("Cameo5_Alpha");
        for next in [Next::Print, Next::Pdf, Next::Open, Next::Cut] {
            assert!(!a.marks_stop(next));
        }
        // Três marcas na Alpha: nada segue, e o Enviar não abre sozinho.
        a.doc.registration_settings.four = false;
        a.run(App::print_sheet);
        assert_eq!(a.guard.asking.take(), Some(Next::Print));
        assert!(!a.work.doing("Imprimindo"));
        a.panel_to(Panel::Cut);
        assert!(a.panel != Panel::Cut);
        assert_eq!(a.guard.asking.take(), Some(Next::Open));
        a.guard.settled = true;
        a.panel_to(Panel::Cut);
        assert!(a.panel == Panel::Cut && a.guard.asking.is_none());
        let batch = a.stage_batch();
        a.launch_batch(&egui::Context::default(), batch);
        assert_eq!(a.guard.asking.take(), Some(Next::Cut));
        assert!(!a.fleet.busy());
        a.fit_marks();
        assert!(!a.marks_stop(Next::Cut));
        // Uma peça em cima da marca avisa só antes de imprimir.
        let mut s = Shape::new("R", vec![Bounds::between([5.; 2], [30.; 2]).rect()], INK);
        s.fill = true;
        a.doc.shapes = vec![s];
        assert!(a.marks_stop(Next::Print) && !a.marks_stop(Next::Open));
        // Uma moldura vazia em volta da folha não encosta nas marcas.
        a.doc.shapes[0].paths = vec![Bounds::between([5.; 2], [205., 292.]).rect()];
        assert_eq!(covering(&a.doc), 1);
        a.doc.shapes[0].fill = false;
        assert_eq!(covering(&a.doc), 0);
    }
    #[test]
    fn a_new_machine_keeps_the_page_inside_its_limits() {
        let mut a = app("Cameo5_Alpha");
        (a.doc.pressure, a.doc.speed) = (38, 25.);
        a.fleet.setup.model = "Cameo3".into();
        a.machine_changed();
        assert_eq!((a.doc.pressure, a.doc.speed), (33, 10.));
        assert!(!a.doc.registration_settings.four && a.undo.len() == 1);
        assert!(a.message.contains("imprima de novo"));
        // Sem a trava, as marcas ficam como a pessoa pôs.
        a.settings.free_marks = true;
        a.fleet.setup.model = "Cameo5_Alpha".into();
        a.machine_changed();
        assert!(!a.doc.registration_settings.four);
        assert!(a.marks_stop(Next::Print));
    }
}
