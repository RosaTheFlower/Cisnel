// SPDX-License-Identifier: GPL-3.0-or-later
//! Janela do Verificador de Corte, em Extensões, e o aviso dele no Enviar.
use super::*;
use crate::cut_check::{self, Issue, Limits, Weight};
use crate::icons::Icon;
use crate::shell::edit_sections::{amount, bar, push};
use crate::theme::{self, t};
use crate::ui::note;
use egui::{Color32, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};

const LABEL: &str = "Conferindo o corte";

#[derive(Default)]
pub(crate) struct Checker {
    pub open: bool,
    /// O que já foi conferido, para não repetir a conta.
    seen: Option<Seen>,
    pub issues: Vec<Issue>,
}
#[derive(Clone, PartialEq)]
struct Seen {
    shapes: Vec<Shape>,
    size: Pt,
    marks: Option<Registration>,
    limits: Limits,
}
use crate::model::Registration;

fn ink_of(c: &theme::Cores, weight: Weight) -> Color32 {
    match weight {
        Weight::Bad => c.erro,
        Weight::Watch => c.aviso,
        Weight::Hint => c.apoio,
    }
}
impl App {
    pub(crate) fn open_checker(&mut self) {
        self.close_studio();
        self.desktop.home = false;
        self.workspace.library = false;
        self.checker.open = true;
    }
    fn check_state(&self) -> Seen {
        Seen {
            shapes: self.doc.shapes.clone(),
            size: self.doc.size,
            marks: self.doc.marks.then_some(self.doc.registration_settings),
            limits: self.settings.cut_limits,
        }
    }
    /// Confere de novo quando o desenho muda. A conta roda fora da janela.
    pub(crate) fn sync_checker(&mut self) {
        let wanted = self.checker.open
            || (self.panel == Panel::Cut
                && !self.doc.unchecked
                && !self.desktop.home
                && !self.workspace.library);
        if !wanted || self.gesture.is_some() || self.work.doing(LABEL) {
            return;
        }
        let same = self.checker.seen.as_ref().is_some_and(|s| {
            s.size == self.doc.size
                && s.limits == self.settings.cut_limits
                && s.marks == self.doc.marks.then_some(self.doc.registration_settings)
                && s.shapes == self.doc.shapes
        });
        if same {
            return;
        }
        let now = self.check_state();
        let doc = Doc {
            shapes: now.shapes.clone(),
            size: now.size,
            marks: self.doc.marks,
            registration_settings: self.doc.registration_settings,
            ..Doc::default()
        };
        self.checker.seen = Some(now.clone());
        self.run(|a| {
            a.work(LABEL, move || {
                let issues = cut_check::check(&doc, now.limits);
                Ok(Box::new(move |a: &mut App| {
                    // Um resultado velho espera o próximo.
                    if a.checker.seen.as_ref() == Some(&now) {
                        a.checker.issues = issues;
                    }
                    Ok(())
                }))
            })
        });
    }
    fn check_fix(&mut self, only: Option<usize>) {
        let list: Vec<Issue> = match only {
            Some(i) => self.checker.issues.get(i).cloned().into_iter().collect(),
            None => self.checker.issues.clone(),
        };
        self.checkpoint();
        self.sel.clear();
        let n = cut_check::fix(&mut self.doc.shapes, &list);
        self.message = match n {
            1 => "Um problema corrigido • Ctrl+Z desfaz".into(),
            n => format!("{n} problemas corrigidos • Ctrl+Z desfaz"),
        };
    }
    /// Problemas que merecem atenção. As dicas não contam.
    fn check_count(&self) -> usize {
        (self.checker.issues.iter())
            .filter(|i| i.kind.weight() != Weight::Hint)
            .count()
    }
    /// Linha no rodapé do Enviar. Só aparece quando há o que olhar.
    pub(crate) fn check_notice(&mut self, ui: &mut Ui) {
        if self.doc.unchecked {
            if bar(ui, "Voltar a verificar o corte", true)
                .on_hover_text("Neste projeto, o Verificador de Corte está sendo ignorado")
                .clicked()
            {
                self.ignore_checker(false);
            }
            return;
        }
        let count = self.check_count();
        if count == 0 {
            return;
        }
        let c = t(ui);
        let bad = (self.checker.issues.iter()).any(|i| i.kind.weight() == Weight::Bad);
        let ink = if bad { c.erro } else { c.aviso };
        // Em janela baixa os dois dividem a linha, para não tomar o lugar dos ajustes.
        let low = ui.ctx().screen_rect().height() < 600.;
        let text = match count {
            1 if low => "Verificador: 1 ponto".to_owned(),
            n if low => format!("Verificador: {n} pontos"),
            1 => "Verificador: 1 ponto para olhar".to_owned(),
            n => format!("Verificador: {n} pontos para olhar"),
        };
        const TIP: &str = "Tira os avisos e os círculos deste projeto. Serve para peças que se cortam de propósito.";
        let mut skip = false;
        let res = if low {
            ui.horizontal(|ui| {
                let size = vec2(ui.available_width() - 84., 30.);
                let made = ui.allocate_exact_size(size, Sense::click());
                skip = push(ui, "Ignorar", true, vec2(78., 30.))
                    .on_hover_text(TIP)
                    .clicked();
                made.1
            })
            .inner
        } else {
            let size = vec2(ui.available_width(), 30.);
            ui.allocate_exact_size(size, Sense::click()).1
        };
        let r = res.rect;
        crate::help::info(&res, || {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &text)
        });
        let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
        let p = ui.painter();
        let edge = Stroke::new(1_f32, ink.gamma_multiply(0.7));
        let fill = c.elevado.lerp_to_gamma(c.tinta_ativa, hot);
        p.rect(r, theme::RAIO, fill, edge, egui::StrokeKind::Inside);
        p.circle_filled(r.left_center() + vec2(15., 0.), 4., ink);
        let font = FontId::proportional(12.5);
        let at = r.left_center() + vec2(27., 0.);
        p.text(at, egui::Align2::LEFT_CENTER, text, font, c.tinta);
        crate::icons::paint(
            p,
            r.right_center() - vec2(14., 0.),
            14.,
            Icon::ArrowRight,
            ink,
        );
        if res
            .on_hover_text("Ver o que pode dar errado no corte")
            .clicked()
        {
            self.checker.open = true;
        }
        if !low {
            skip = bar(ui, "Ignorar verificador de corte", true)
                .on_hover_text(TIP)
                .clicked();
        }
        if skip {
            self.ignore_checker(true);
        }
    }
    /// Vale para o projeto e fica salvo com ele.
    fn ignore_checker(&mut self, on: bool) {
        self.checkpoint();
        self.doc.unchecked = on;
        self.checker.seen = None;
        self.checker.issues.clear();
    }
    pub(crate) fn checker_window(&mut self, ctx: &egui::Context) {
        self.sync_checker();
        if !self.checker.open {
            return;
        }
        let screen = ctx.screen_rect().size();
        let width = (screen.x - 80.).min(440.);
        let open = dialog::show_at(ctx, "Verificador de Corte", width, true, |ui| {
            crate::shell::chrome(ui);
            ui.spacing_mut().item_spacing = vec2(6., 6.);
            self.checker_body(ui, (screen.y - 430.).clamp(90., 420.));
        });
        self.checker.open = open;
    }
    fn checker_body(&mut self, ui: &mut Ui, high: f32) {
        let c = t(ui);
        let cuts = (self.doc.shapes.iter())
            .filter(|s| !s.hidden && s.action != Action::Print)
            .count();
        let busy = self.work.doing(LABEL);
        let issues = self.checker.issues.clone();
        if cuts == 0 {
            note(ui, "Esta prancheta não tem nada para cortar.");
        } else if issues.is_empty() && !busy {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(26., 26.), Sense::hover());
                let p = ui.painter();
                p.circle_filled(r.center(), 11., c.ok);
                let at = |x: f32, y: f32| r.center() + vec2(x, y);
                p.line(
                    vec![at(-4.5, 0.3), at(-1.3, 3.6), at(4.8, -3.4)],
                    Stroke::new(2_f32, c.painel),
                );
                ui.label("Nada para corrigir. O desenho está pronto para um corte de teste.");
            });
        } else {
            let text = match (busy, issues.len()) {
                (true, 0) => "Conferindo…".to_owned(),
                (_, 1) => "Um ponto para olhar. Clique para ir até ele.".to_owned(),
                (_, n) => format!("{n} pontos para olhar. Clique em um para ir até ele."),
            };
            note(ui, &text);
        }
        let mut go = None;
        let mut fix = None;
        egui::ScrollArea::vertical()
            .id_salt("achados")
            .max_height(high)
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.);
                for (n, issue) in issues.iter().enumerate() {
                    let (clicked, mend) = self.issue_row(ui, n, issue);
                    if clicked {
                        go = Some(issue.clone());
                    }
                    if mend {
                        fix = Some(n);
                    }
                }
                theme::follow_focus(ui);
            });
        let can = issues.iter().filter(|i| i.fixable).count();
        if can > 1 {
            let text = format!("Corrigir {can} de uma vez");
            ui.vertical(|ui| {
                if crate::ui::primary(ui, &text) {
                    self.check_fix(None);
                }
            });
        }
        ui.add_space(2.);
        ui.separator();
        let limits = &mut self.settings.cut_limits;
        amount(
            ui,
            "Avisar partes mais finas que",
            &mut limits.thin,
            0.2..=5.,
            "mm",
            1,
        );
        amount(
            ui,
            "Avisar cortes menores que",
            &mut limits.small,
            0.5..=15.,
            "mm",
            1,
        );
        note(
            ui,
            "O verificador ajuda, mas não substitui um corte de teste no mesmo material.",
        );
        if let Some(i) = fix {
            self.check_fix(Some(i));
        } else if let Some(issue) = go {
            self.sel = vec![issue.shape];
            self.look_at(issue.at, 40.);
        }
    }
    fn issue_row(&self, ui: &mut Ui, n: usize, issue: &Issue) -> (bool, bool) {
        let c = t(ui);
        let ink = ink_of(c, issue.kind.weight());
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.), Sense::hover());
        let side = if issue.fixable { 84. } else { 0. };
        let body = Rect::from_min_max(r.min, pos2(r.right() - side, r.bottom()));
        let res = ui.interact(body, ui.id().with(("achado", n)), Sense::click());
        let kind = issue.kind;
        crate::help::info(&res, || {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, kind.name())
        });
        let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
        let p = ui.painter_at(r);
        p.rect_filled(r, theme::RAIO, c.elevado.lerp_to_gamma(c.tinta_ativa, hot));
        p.circle_filled(pos2(r.left() + 15., r.top() + 17.), 4., ink);
        let name = (self.doc.shapes.get(issue.shape)).map_or("", |s| s.name.as_str());
        let v = format!("{:.1}", issue.size).replace('.', ",");
        let head = match kind {
            cut_check::Kind::Thin => format!("Parte mais fina que {v} mm • {name}"),
            cut_check::Kind::Small | cut_check::Kind::AlmostClosed => {
                format!("{} • {v} mm • {name}", kind.name())
            }
            _ => format!("{} • {name}", kind.name()),
        };
        for (y, text, font, ink) in [
            (17., head.as_str(), theme::titulo(12.5), c.tinta),
            (34., kind.why(), FontId::proportional(12.), c.apoio),
        ] {
            let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(body.width() - 34.);
            let text = p.layout_job(job);
            p.galley(
                pos2(r.left() + 27., r.top() + y - text.size().y / 2.),
                text,
                ink,
            );
        }
        let mut mend = false;
        if issue.fixable {
            let spot = Rect::from_center_size(
                pos2(r.right() - side / 2. - 1., r.center().y),
                vec2(side - 10., 28.),
            );
            let mut inner = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("consertar", n))
                    .max_rect(spot),
            );
            mend = push(&mut inner, "Corrigir", true, spot.size()).clicked();
        }
        (res.on_hover_text(kind.why()).clicked(), mend)
    }
}

#[test]
fn the_checker_follows_the_drawing_and_fixes_in_one_step() {
    let mut app = App::default();
    app.desktop.home = false;
    let open = vec![[10., 10.], [60., 10.], [60., 60.], [10., 60.], [10., 10.3]];
    app.doc.shapes = vec![Shape::new("Aberta", vec![open], INK)];
    app.sync_checker();
    assert!(
        app.checker.issues.is_empty(),
        "sem a janela aberta não há conta"
    );
    app.panel = Panel::Cut;
    app.sync_checker();
    assert_eq!(app.check_count(), 1);
    let old = app.doc.clone();
    app.check_fix(None);
    app.sync_checker();
    assert!(app.checker.issues.is_empty());
    assert!(closed(&app.doc.shapes[0].paths[0]));
    app.command(0);
    assert_eq!(app.doc, old);
    // Ignorar vale para o projeto, entra no arquivo e dá para voltar atrás.
    app.sync_checker();
    assert_eq!(app.check_count(), 1);
    app.ignore_checker(true);
    app.sync_checker();
    assert_eq!(app.check_count(), 0);
    let text = serde_json::to_string(&app.doc).unwrap();
    assert!(serde_json::from_str::<Doc>(&text).unwrap().unchecked);
    app.ignore_checker(false);
    app.sync_checker();
    assert_eq!(app.check_count(), 1);
}
