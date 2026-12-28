// SPDX-License-Identifier: GPL-3.0-or-later
//! Painel do Envio, à esquerda da prévia: máquina, conexão e ajustes do corte.
use super::*;
use crate::icons::Icon;
use crate::shell::edit_sections::{choice, dropdown, entry, push, share};
use crate::theme::{self, RAIO, t};
use egui::{Align2, FontId, Frame, Rect, RichText, Sense, Stroke, Ui, vec2};

const AUTO: &str = "Lâmina automática (AutoBlade)";
pub(super) const FINE: &str = "Velocidade com vírgula ainda não foi confirmada em máquina. Se ela não aceitar, corta no número inteiro mais perto, para baixo, e nunca abaixo de 1. Compare com o Teste.";
pub(super) fn by_hand(blade: u8) -> String {
    format!("Em lâmina manual, gire a tampa até {blade}. A máquina não faz esse ajuste.")
}

impl App {
    pub(crate) fn send_side(&mut self, ctx: &egui::Context) {
        let width = (ctx.screen_rect().width() * 0.36).clamp(340., 460.);
        egui::SidePanel::left("envio")
            .exact_width(width)
            .resizable(false)
            .frame(Frame::new().fill(theme::faixa()).inner_margin(12))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 8.);
                self.with_machine(ui, Self::machine_card);
                choice(
                    ui,
                    &mut self.desktop.send_standard,
                    &[(false, "Conexão"), (true, "Corte")],
                );
                if self.desktop.send_standard {
                    self.cut_panel(ui);
                } else {
                    self.with_machine(ui, Self::machine_guide);
                }
            });
    }
    /// Máquina em uso e o estado dela, sempre à vista.
    fn machine_card(&mut self, ui: &mut Ui) {
        let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), Sense::hover());
        let c = t(ui);
        let edge = Stroke::new(1_f32, c.borda);
        ui.painter()
            .rect(card, RAIO, c.elevado, edge, egui::StrokeKind::Inside);
        let cfg = &self.fleet.setup;
        let (icon, ink, state) = if cricut(&cfg.model) {
            (Icon::Plugged, c.ok, "Corte pelo Design Space".to_owned())
        } else if cfg.link == "Sim" {
            (
                Icon::Simulated,
                c.apoio,
                "Simulação, sem máquina ligada".to_owned(),
            )
        } else if cfg.address.is_empty() {
            (
                Icon::Unplugged,
                c.aviso,
                format!("{} • Aguardando conexão…", cfg.link),
            )
        } else {
            let known = self.fleet.status_key == format!("{}:{}", cfg.machine_key(), cfg.model)
                && !self.fleet.status_text.is_empty();
            let state = if known {
                self.fleet.status_text.as_str()
            } else {
                "Estado não consultado"
            };
            (Icon::Plugged, c.ok, format!("{} • {state}", cfg.link))
        };
        crate::icons::paint(
            ui.painter(),
            card.left_center() + vec2(28., 0.),
            28.,
            icon,
            ink,
        );
        let swap = Rect::from_center_size(card.right_center() - vec2(46., 0.), vec2(72., 30.));
        let text = ui.painter_at(Rect::from_min_max(
            card.min,
            egui::pos2(swap.left() - 6., card.bottom()),
        ));
        let left = card.left() + 56.;
        for (y, label, font, ink) in [
            (-10., model_name(&cfg.model), theme::titulo(16.), c.tinta),
            (12., state, FontId::proportional(12.), c.apoio),
        ] {
            let at = egui::pos2(left, card.center().y + y);
            let mut job = egui::text::LayoutJob::simple_singleline(label, font, ink);
            let room = swap.left() - 6. - left;
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            let label = text.layout_job(job);
            text.galley(at - vec2(0., label.size().y / 2.), label, ink);
        }
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(swap));
        let response =
            push(&mut inner, "Trocar", true, swap.size()).on_hover_text("Escolher outro modelo");
        let id = response.id.with("máquina");
        if response.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        egui::popup_below_widget(
            ui,
            id,
            &response,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(190.);
                if ui.button("Procurar máquinas…").clicked() {
                    self.desktop.send_standard = false;
                }
                ui.separator();
                let setup = &mut self.fleet.setup;
                // Em janela baixa a lista rola em vez de sair da tela.
                let high = ui.ctx().screen_rect().height() - 210.;
                egui::ScrollArea::vertical()
                    .max_height(high)
                    .show(ui, |ui| {
                        for &model in MODELS {
                            brand_line(ui, model);
                            if ui
                                .selectable_label(setup.model == model, model_name(model))
                                .clicked()
                                && setup.model != model
                            {
                                setup.model = model.into();
                                setup.address.clear();
                                setup.link = "Sim".into();
                                self.message = if cricut(model) {
                                    "Modelo alterado. O corte sai pelo Design Space.".into()
                                } else {
                                    "Modelo alterado. Selecione a conexão antes de enviar.".into()
                                };
                            }
                        }
                        crate::theme::follow_focus(ui);
                    });
            },
        );
    }
    /// Ajustes com rolagem e o rodapé de envio sempre no mesmo lugar.
    fn cut_panel(&mut self, ui: &mut Ui) {
        egui::TopBottomPanel::bottom("rodape do envio")
            .frame(Frame::new().inner_margin(egui::Margin {
                top: 8,
                ..Default::default()
            }))
            .show_inside(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 4.);
                self.check_notice(ui);
                self.fleet.progress(ui);
                self.areas_notice(ui);
                let cfg = &self.fleet.setup;
                let file = cricut(&cfg.model);
                let status = if file {
                    "O Cisnel salva o arquivo na medida desta máquina".to_owned()
                } else if cfg.link == "Sim" {
                    "Nenhuma máquina conectada".to_owned()
                } else if cfg.address.is_empty() {
                    format!("Escolha uma máquina por {}", cfg.link)
                } else {
                    format!(
                        "{} • {} • {}",
                        model_name(&cfg.model),
                        cfg.link,
                        cfg.address
                    )
                };
                ui.add(egui::Label::new(RichText::new(status).size(12.)).truncate());
                let message = if self.message == "Pronto" && file {
                    "Salve o arquivo e abra no Design Space. O passo a passo está em Conexão."
                } else if self.message == "Pronto" && cfg.link == "Sim" {
                    "Use Conexão para ligar a máquina. O botão de tocar mostra o caminho do corte."
                } else {
                    &self.message
                };
                let text = RichText::new(message).size(12.).color(t(ui).apoio);
                ui.add(egui::Label::new(text).truncate())
                    .on_hover_text(message);
                ui.add_space(2.);
                self.send_buttons(ui);
            });
        egui::ScrollArea::vertical()
            .id_salt("configurar_envio")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 8.);
                // Folga para a barra de rolagem não cobrir os botões.
                ui.set_max_width(ui.available_width() - 6.);
                self.brief_settings(ui);
                ui.add_space(8.);
                crate::theme::follow_focus(ui);
            });
    }
    fn brief_settings(&mut self, ui: &mut Ui) {
        if self.on_cricut() {
            self.cricut_cut(ui);
            return;
        }
        self.marks_notice(ui);
        if self.area_settings(ui) {
            return;
        }
        let setup = &mut self.fleet.setup;
        // No outro suporte vale a ferramenta comum, a não ser que uma etapa diga outra.
        let tools = (tool_name(setup), plain(setup.action));
        if let Some(n) = holder_cards(ui, setup.finishing.holder, tools) {
            setup.finishing.holder = n;
            setup.knife = Knife::Standard;
            // No suporte 1 volta a AutoBlade, para a profundidade não ficar de fora.
            setup.auto = n == 1;
        }
        let current = self.doc.material.clone();
        let mut selected = None;
        dropdown(ui, "Material", &current, |ui| {
            if ui.button("Editar material e ajustes…").clicked() {
                self.desktop.expanded_send = true;
                ui.close_menu();
            }
            for m in self
                .materials
                .iter()
                .filter(|m| m.applies_to(self.material_machine()))
            {
                if ui.selectable_label(m.name == current, &m.name).clicked() {
                    selected = Some((m.name.clone(), m.blade, m.pressure, m.speed, m.passes));
                }
            }
        });
        if let Some((name, blade, pressure, speed, passes)) = selected {
            self.checkpoint();
            self.doc.material = name;
            self.doc.blade = blade;
            self.doc.pressure = pressure;
            self.doc.speed = speed;
            self.doc.passes = passes;
        }
        let setup = &mut self.fleet.setup;
        row(ui, "Ação", |ui| {
            let options = [Action::Cut, Action::Draw, Action::Score].map(|a| (a, a.name()));
            if choice(ui, &mut setup.action, &options) {
                setup.auto = setup.action == Action::Cut && setup.finishing.holder == 1;
                setup.knife = Knife::Standard;
            }
        });
        let tool = tool_name(setup);
        if setup.action == Action::Cut {
            let mut chosen = (setup.auto, setup.knife);
            blades(ui, &setup.model, setup.finishing.holder, tool, &mut chosen);
            (setup.auto, setup.knife) = chosen;
        } else {
            row(ui, "Uso", |ui| ui.label(RichText::new(tool).size(12.5)));
        }
        if self.fleet.setup.knife.special() {
            let tight = self.smart_view().1;
            let setup = &mut self.fleet.setup;
            smart_settings(ui, setup.knife, &mut setup.smart, tight);
        }
        self.numbers(ui);
        if crate::speed::fine(self.doc.speed) {
            note(ui, FINE);
        }
        let setup = &self.fleet.setup;
        if setup.action == Action::Cut && tool_name(setup) == Knife::Standard.name(1) {
            note(ui, &by_hand(self.doc.blade));
        }
        if crate::looks::any_dashed(&self.doc) {
            let mut on = self.doc.follow_dash;
            if ui
                .check(&mut on, "Seguir o tracejado das linhas")
                .on_hover_text("A lâmina, o vinco e a caneta param nos espaços. Desligado, a máquina faz a linha inteira.")
                .changed()
            {
                self.checkpoint();
                self.doc.follow_dash = on;
                self.fleet.preview_step = 0;
            }
        }
        let warn = t(ui).aviso;
        let setup = &self.fleet.setup;
        if !self.desktop.expanded_send {
            if setup.has_cut_overrides() {
                ui.colored_label(warn, "Etapas ou perfis por suporte podem alterar esses valores. Confira em Todos os ajustes.");
            }
            if self.fleet.selection_only
                || setup.layer.is_some()
                || setup.color.is_some()
                || setup.mirror_x
                || setup.deduplicate_cuts
            {
                ui.colored_label(warn, "Há ajustes de trajetória ativos. Confira os filtros e o espelhamento em Todos os ajustes.");
            }
            if !self.fleet.batches.is_empty() {
                let count = self.fleet.batches.len();
                ui.label(format!("Fila de produção • {count} trabalhos"));
            }
        }
        if fold(ui, "Todos os ajustes", self.desktop.expanded_send) {
            self.desktop.expanded_send = !self.desktop.expanded_send;
        }
        if self.desktop.expanded_send {
            self.send_options(ui);
            self.with_machine(ui, Self::cut);
        }
    }
    /// Os quatro valores do material, editáveis ali mesmo.
    fn numbers(&mut self, ui: &mut Ui) {
        let d = &self.doc;
        let mut now = (d.blade, d.pressure, d.speed, d.passes);
        if number_row(ui, &self.fleet.setup.model, &mut now) {
            self.checkpoint();
            let d = &mut self.doc;
            (d.blade, d.pressure, d.speed, d.passes) = now;
        }
    }
}
impl Fleet {
    /// O trabalho em andamento ou, depois, como ele terminou.
    fn progress(&mut self, ui: &mut Ui) {
        let c = t(ui);
        if let Some(run) = self.runs.first() {
            let simulated = run.device.starts_with("Sim ");
            ui.horizontal(|ui| {
                ui.spinner();
                let what = if simulated {
                    "Simulando"
                } else {
                    "Na máquina"
                };
                ui.add(egui::Label::new(format!("{what}: {}", run.label)).truncate());
            });
            if !simulated {
                note(ui, "Não desligue a máquina nem tire a folha.");
            }
            return;
        }
        let Some(done) = self.outcome.clone() else {
            return;
        };
        // A primeira parte diz como terminou. O resto são os detalhes.
        let (head, rest) = done.text.split_once(" • ").unwrap_or((&done.text, ""));
        let ink = if done.failed { c.erro } else { c.ok };
        let mut close = false;
        Frame::new()
            .fill(c.elevado)
            .stroke(Stroke::new(1.5_f32, ink))
            .corner_radius(RAIO)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(head).font(theme::titulo(13.)).color(ink));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = crate::shell::edit_sections::act(ui, "Fechar").clicked();
                    });
                });
                egui::ScrollArea::vertical()
                    .id_salt("resultado do envio")
                    .max_height(96.)
                    .show(ui, |ui| {
                        for part in rest.split(" • ").filter(|p| !p.is_empty()) {
                            ui.add(egui::Label::new(RichText::new(part).size(12.5)).wrap());
                        }
                        note(ui, &done.job);
                    });
            });
        if close {
            self.outcome = None;
        }
    }
}
/// Os dois suportes, com a ferramenta do que está em uso e a do outro. Devolve o clicado.
pub(super) fn holder_cards(ui: &mut Ui, holder: u8, tools: (&str, &str)) -> Option<u8> {
    let mut chosen = None;
    ui.horizontal(|ui| {
        let size = share(ui, 2, 52.);
        for n in [1, 2] {
            let on = holder == n;
            let tool = if on { tools.0 } else { tools.1 };
            let (r, res) = ui.allocate_exact_size(size, Sense::click());
            let name = format!("Suporte {n}");
            crate::help::info(&res, || {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &name)
            });
            let c = t(ui);
            let (fill, width, edge) = match (on, res.hovered()) {
                (true, _) => (c.tinta_ativa, 2_f32, c.primaria),
                (_, true) => (c.elevado, 1., c.primaria),
                _ => (c.elevado, 1., c.borda),
            };
            ui.painter().rect(
                r,
                RAIO,
                fill,
                Stroke::new(width, edge),
                egui::StrokeKind::Inside,
            );
            theme::holder_badge(ui, r.left_center() + vec2(18., -10.), n, true);
            let p = ui.painter_at(r.shrink(4.));
            for (at, text, size, ink) in [
                (vec2(32., -10.), name.as_str(), 13., c.tinta),
                (vec2(10., 12.), tool, 11.5, c.apoio),
            ] {
                let at = r.left_center() + at;
                p.text(
                    at,
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(size),
                    ink,
                );
            }
            if res.on_hover_text(tool).clicked() {
                chosen = Some(n);
            }
        }
    });
    chosen
}
/// Lâminas que servem no suporte e no modelo. `chosen` é a AutoBlade ligada e a lâmina.
pub(super) fn blades(ui: &mut Ui, model: &str, holder: u8, tool: &str, chosen: &mut (bool, Knife)) {
    dropdown(ui, "Lâmina", tool, |ui| {
        let (auto, now) = *chosen;
        for knife in [Knife::Standard, Knife::Rotary, Knife::Kraft] {
            if knife.fits(model, holder)
                && ui
                    .selectable_label(!auto && now == knife, knife.name(holder))
                    .clicked()
            {
                *chosen = (false, knife);
            }
        }
        if holder == 1 && autoblade(model) && ui.selectable_label(auto, AUTO).clicked() {
            *chosen = (true, Knife::Standard);
        }
    });
}
/// Lâmina, força, velocidade e passadas, editáveis ali mesmo.
pub(super) fn number_row(ui: &mut Ui, model: &str, values: &mut (u8, u8, f64, u8)) -> bool {
    let (force, speed) = (force_max(model), speed_max(model));
    let whole = [values.0, values.1, values.3].map(f64::from);
    let mut now = [whole[0], whole[1], values.2, whole[2]];
    let was = now;
    ui.horizontal(|ui| {
        let size = share(ui, 4, 52.);
        for ((name, range), value) in [
            ("Lâmina", 0. ..=10.),
            ("Força", 1. ..=f64::from(force)),
            ("Velocidade", crate::speed::MIN..=speed),
            ("Passadas", 1. ..=10.),
        ]
        .into_iter()
        .zip(&mut now)
        {
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            crate::help::spot(ui, r, name);
            let c = t(ui);
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r));
            let style = inner.style_mut();
            style
                .text_styles
                .insert(egui::TextStyle::Button, theme::titulo(17.));
            style.override_text_style = Some(egui::TextStyle::Button);
            for w in [
                &mut style.visuals.widgets.inactive,
                &mut style.visuals.widgets.hovered,
                &mut style.visuals.widgets.active,
            ] {
                w.expansion = 0.;
            }
            let [low, high] = [range.start(), range.end()].map(|v| crate::speed::show(*v));
            let tip = format!("{name}, de {low} a {high}");
            let tenths = *range.start() == crate::speed::MIN;
            // Abaixo de 1 o arraste anda mais devagar, para dar para parar em cada décimo.
            let pace = if tenths && *value < 1. { 0.01 } else { 0.08 };
            let field = egui::DragValue::new(value)
                .range(range)
                .speed(pace)
                .max_decimals(tenths.into())
                .custom_formatter(|v, _| crate::speed::show(v))
                .custom_parser(|t| t.trim().replace(',', ".").parse().ok());
            let res = inner.put(r, field).on_hover_text(tip);
            #[cfg(test)]
            crate::ui::marca(ui, &format!("número {name}"), res.rect);
            // O número sobe um pouco para o nome caber embaixo.
            let p = ui.painter();
            let edge = if res.hovered() || res.has_focus() {
                c.primaria
            } else {
                c.borda
            };
            let line = Stroke::new(1_f32, edge);
            p.rect(r, RAIO, c.elevado, line, egui::StrokeKind::Inside);
            for (dy, text, font, ink) in [
                (-8., crate::speed::show(*value), theme::titulo(17.), c.tinta),
                (14., name.to_owned(), FontId::proportional(11.5), c.apoio),
            ] {
                if dy < 0. && res.has_focus() {
                    continue;
                }
                let at = r.center() + vec2(0., dy);
                p.text(at, Align2::CENTER_CENTER, text, font, ink);
            }
        }
    });
    if now != was {
        let [blade, force, passes] = [now[0], now[1], now[3]].map(|v| v.round() as u8);
        *values = (blade, force, (now[2] * 10.).round() / 10., passes);
    }
    now != was
}
pub(super) fn smart_settings(ui: &mut Ui, knife: Knife, smart: &mut Smart, tight: usize) {
    ui.check(&mut smart.on, "Laços nos cantos")
            .on_hover_text("Acrescenta laços e ganchos na sobra do material. A lâmina usa esses traços para virar nos cantos.");
    if smart.on {
        entry(ui, "Tamanho do laço", &mut smart.size, 1. ..=15., "mm", 2);
        entry(ui, "Passar do ponto", &mut smart.overcut, 0. ..=5., "mm", 2);
    }
    if tight > 0 {
        ui.colored_label(
            t(ui).aviso,
            format!(
                "{} sem espaço para virar a lâmina. Afaste as peças ou diminua o laço.",
                crate::ui::count(tight, "canto", "cantos")
            ),
        );
    }
    note(
        ui,
        if knife == Knife::Rotary {
            "Exponha a lâmina girando a tampa e use formas simples. O fabricante sugere começar com força 10. Ainda não ensaiamos esta lâmina em máquina: faça um teste de corte."
        } else {
            "Ajuste a profundidade na própria lâmina e use formas simples e grandes. Ainda não ensaiamos esta lâmina em máquina: faça um teste de corte com força baixa."
        },
    );
}
/// Ferramenta comum de cada ação.
pub(super) fn plain(action: Action) -> &'static str {
    match action {
        Action::Cut => Knife::Standard.name(1),
        Action::Draw => "Caneta",
        Action::Score => "Ferramenta de vinco",
        Action::Print => "Imprimir",
    }
}
fn tool_name(setup: &Setup) -> &'static str {
    tool_in(
        &setup.model,
        setup.action,
        setup.finishing.holder,
        setup.auto,
        setup.knife,
    )
}
pub(super) fn tool_in(
    model: &str,
    action: Action,
    holder: u8,
    auto: bool,
    knife: Knife,
) -> &'static str {
    match action {
        Action::Cut if auto && holder == 1 && autoblade(model) => AUTO,
        Action::Cut => knife.name(holder),
        action => plain(action),
    }
}
/// Nome na frente e o controle no resto da linha, no mesmo recuo das listas.
pub(super) fn row<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(62., 32.), Sense::hover());
        let font = FontId::proportional(12.5);
        let ink = t(ui).tinta;
        ui.painter()
            .text(area.left_center(), Align2::LEFT_CENTER, name, font, ink);
        add(ui)
    })
    .inner
}
/// Cabeçalho que abre e fecha o que vem embaixo.
fn fold(ui: &mut Ui, name: &str, open: bool) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
    crate::help::info(&res, || {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, open, name)
    });
    let c = t(ui);
    let edge = Stroke::new(1_f32, if res.hovered() { c.primaria } else { c.borda });
    ui.painter()
        .rect(r, RAIO, c.elevado, edge, egui::StrokeKind::Inside);
    let icon = if open { Icon::Down } else { Icon::Right };
    let ink = if open { c.ativo } else { c.tinta };
    let at = r.left_center() + vec2(16., 0.);
    crate::icons::paint(ui.painter(), at, 13., icon, ink);
    let at = r.left_center() + vec2(30., 0.);
    let font = FontId::proportional(13.);
    ui.painter().text(at, Align2::LEFT_CENTER, name, font, ink);
    res.clicked()
}
