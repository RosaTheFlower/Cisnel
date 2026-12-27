// SPDX-License-Identifier: GPL-3.0-or-later
//! Janela do Remover fundo: barra de comandos, atalhos e controles.
use super::flat::Gaps;
use super::*;
use crate::icons::Icon;
use crate::shell::{
    command_bar::{command_icon, divider},
    edit_sections::{amount, tabs, tile, title, wide},
    inspector::{HEADER, panel_face},
};
use crate::theme::{self, t};
use crate::ui::{note, rgb};
use egui::{Align2, Color32, FontId, Key, Sense, Ui};

/// Largura do painel e folga dele até a borda.
const SIDE: f32 = 290.;
const GAP: f32 = 8.;
const BAR: f32 = 32.;

pub(super) enum Command {
    Close,
    Pick,
    Finish(Finish),
}

/// Opções lado a lado, uma ligada por vez.
fn choice<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, options: &[(T, &str, &str)]) {
    let width = (ui.available_width() - 4. * (options.len() - 1) as f32) / options.len() as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for &(v, label, tip) in options {
            let size = vec2(width, 31.);
            if tile(ui, tip, true, *value == v, size, |p, r, ink| {
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(12.5),
                    ink,
                );
            }) {
                *value = v;
            }
        }
    });
}
/// Controle deslizante padrão dos painéis, com explicação ao passar o mouse.
fn slider(
    ui: &mut Ui,
    (label, tip): (&str, &str),
    v: &mut f32,
    (range, unit, decimals): (std::ops::RangeInclusive<f32>, &str, usize),
) {
    let range = f64::from(*range.start())..=f64::from(*range.end());
    let row = ui.scope(|ui| amount(ui, label, v, range, unit, decimals));
    row.response.on_hover_text(tip);
}
fn button(ui: &mut Ui, label: &str, width: f32, on: bool, tip: &str) -> bool {
    ui.add_enabled_ui(on, |ui| ui.add_sized([width, 31.], wide(label, on)))
        .inner
        .on_hover_text(tip)
        .clicked()
}
/// Desenho de cada método, na ordem de `Tab::ALL`.
const ICONS: [Icon; 6] = [
    Icon::Person,
    Icon::Dropper,
    Icon::Wand,
    Icon::Brush,
    Icon::Adjust,
    Icon::CutLine,
];

impl Session {
    pub(super) fn show(&mut self, ctx: &egui::Context) -> Option<Command> {
        let mut command = None;
        let before = self.recipe.clone();
        // O Esc que fecha a paleta não pode fechar a ferramenta junto.
        let popup = ctx.memory(|m| m.any_popup_open());
        let screen = ctx.screen_rect().size();
        let margin = if screen.x < 1100. || screen.y < 660. {
            12.
        } else {
            28.
        };
        let size = (screen - Vec2::splat(margin)).max(vec2(600., 380.));
        let frame = egui::Frame::new()
            .fill(theme::of(ctx).area)
            .corner_radius(theme::RAIO_JANELA);
        egui::Modal::new(egui::Id::new("background_remover"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_min_size(size);
                ui.set_max_size(size);
                let all = Rect::from_min_size(ui.min_rect().min, size);
                let (top, body) = all.split_top_bottom_at_y(all.min.y + BAR);
                let round = egui::CornerRadius {
                    nw: theme::RAIO_JANELA,
                    ne: theme::RAIO_JANELA,
                    ..Default::default()
                };
                ui.painter().rect_filled(top, round, t(ui).janela);
                let full = Rect::from_min_max(
                    pos2(body.max.x - SIDE - GAP, body.min.y + GAP),
                    body.max - Vec2::splat(GAP),
                );
                let mut photo = body;
                if !self.folded {
                    photo.max.x = full.min.x - 2.;
                }
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(photo), |ui| {
                    crate::shell::chrome(ui);
                    self.preview(ui, &mut command);
                });
                ui.allocate_new_ui(
                    egui::UiBuilder::new().max_rect(top.shrink2(vec2(6., 0.))),
                    |ui| {
                        crate::shell::chrome(ui);
                        self.bar(ui, photo, &mut command);
                    },
                );
                self.panel(ui, full, &mut command);
            });
        self.record(before, ctx.input(|i| i.pointer.any_down()));
        // Depois do registro, senão a volta entraria no próprio histórico.
        if let Some(back) = self.step.take() {
            self.history(back);
        }
        if !ctx.wants_keyboard_input() {
            self.keys(ctx, popup, &mut command);
        }
        command
    }
    pub(super) fn close(&mut self, command: &mut Option<Command>) {
        // Ligar ou desligar o automático não é trabalho que se perde.
        let same = Recipe {
            automatic: self.first.automatic,
            ..self.recipe.clone()
        };
        if same == self.first || self.leaving {
            *command = Some(Command::Close);
        } else {
            self.leaving = true;
        }
    }
    fn keys(&mut self, ctx: &egui::Context, popup: bool, command: &mut Option<Command>) {
        let (undo, redo, escape, less, more, swap) = ctx.input(|i| {
            let ctrl = i.modifiers.command || i.modifiers.ctrl;
            // Vale o Ctrl do instante da tecla: um toque rápido cabe inteiro em um quadro.
            let chord = |want: Key, held: bool| {
                i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { key, pressed: true, modifiers: m, .. }
                        if *key == want && (m.command || m.ctrl) && m.shift == held)
                })
            };
            (
                chord(Key::Z, false),
                chord(Key::Z, true) || chord(Key::Y, false),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::OpenBracket),
                i.key_pressed(Key::CloseBracket),
                !ctrl && i.key_pressed(Key::X),
            )
        });
        if self.finish.is_some() {
            return;
        }
        if undo {
            self.history(true);
        }
        if redo {
            self.history(false);
        }
        if less || more {
            self.brush.size = (self.brush.size * if more { 1.2 } else { 1. / 1.2 }).clamp(1., 400.);
        }
        if swap {
            self.brush.mark = if self.brush.mark == Mark::Keep {
                Mark::Erase
            } else {
                Mark::Keep
            };
            self.wand.keep = !self.wand.keep;
        }
        if escape && !popup {
            if self.stroke.is_some() || self.area.is_some() {
                self.stroke = None;
                self.area = None;
            } else {
                self.close(command);
            }
        }
    }
    /// Barra de cima: histórico, inverter, zoom, fundo da prévia e comparação.
    fn bar(&mut self, ui: &mut Ui, photo: Rect, command: &mut Option<Command>) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.spacing_mut().interact_size.y = BAR;
        let ready = self.photo.is_some() && self.finish.is_none();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(30., BAR), Sense::hover());
            crate::icons::paint(ui.painter(), r.center(), 20., Icon::Person, t(ui).ativo);
            text(ui, "Remover fundo", 100.);
            divider(ui);
            for (key, tip, back) in [
                (Icon::Undo, "Desfazer • Ctrl+Z", true),
                (Icon::Redo, "Refazer • Ctrl+Y", false),
            ] {
                let list = if back { &self.undo } else { &self.redo };
                if command_icon(ui, key, tip, false, ready && !list.is_empty()).clicked() {
                    self.step = Some(back);
                }
            }
            divider(ui);
            let on = self.recipe.inverted();
            let tip = "Inverter: troca o que fica pelo que sai";
            if command_icon(ui, Icon::Invert, tip, on, ready).clicked() {
                if self.recipe.edits.last() == Some(&Edit::Invert) {
                    self.recipe.edits.pop();
                } else {
                    self.recipe.edits.push(Edit::Invert);
                }
            }
            let tip = "Recomeçar: volta ao recorte automático inicial";
            let changed = ready && self.recipe != self.first;
            if command_icon(ui, Icon::Rotate, tip, false, changed).clicked() {
                self.recipe = self.first.clone();
            }
            divider(ui);
            self.view_bar(ui, photo);
            let shut = Rect::from_min_size(
                pos2(ui.max_rect().right() - BAR, ui.max_rect().top()),
                Vec2::splat(BAR),
            );
            let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(shut));
            let tip = "Fechar e manter o resultado";
            if command_icon(&mut corner, Icon::Close, tip, false, self.finish.is_none()).clicked() {
                *command = Some(self.keep());
            }
            if self.photo.is_some() && ui.available_width() > 90. + BAR {
                let [w, h] = self.size();
                let room = ui.available_width() - BAR;
                text(ui, &format!("{}  ·  {w} × {h} px", self.name), room);
            }
        });
    }

    /// Painel branco à direita, igual aos outros do aplicativo.
    fn panel(&mut self, ui: &mut Ui, full: Rect, command: &mut Option<Command>) {
        let id = egui::Id::new("painel remover fundo");
        let measure = id.with((self.tab as u8, "altura"));
        let foot = 76.;
        // A altura segue o conteúdo medido no quadro anterior.
        let content = ui.data(|d| d.get_temp::<f32>(measure)).unwrap_or(400.);
        let mut face = full;
        face.set_height(if self.folded {
            HEADER
        } else {
            (content + HEADER + foot + 114.).min(full.height())
        });
        let [_, fold, close] = panel_face(ui, id, face, self.tab.name(), self.folded);
        if fold.clicked() {
            self.folded = !self.folded;
        }
        if close.on_hover_text("Fecha e mantém o resultado").clicked() {
            *command = Some(self.keep());
        }
        if self.folded {
            return;
        }
        let body = Rect::from_min_max(face.min + vec2(6., HEADER + 5.), face.max - vec2(6., 5.));
        let builder = egui::UiBuilder::new().max_rect(body).id_salt("controles");
        let mut inner = ui.new_child(builder);
        inner.set_clip_rect(body.intersect(ui.clip_rect()));
        crate::shell::chrome(&mut inner);
        let ui = &mut inner;
        ui.spacing_mut().item_spacing = vec2(4., 4.);
        let on = self.photo.is_some() && self.finish.is_none();
        let mut tab = self.tab as usize;
        let items: Vec<_> = ICONS.into_iter().zip(Tab::ALL.map(Tab::name)).collect();
        if tabs(ui, &mut tab, &items) {
            self.tab = Tab::ALL[tab];
            self.stroke = None;
        }
        let room = body.max.y - foot - ui.cursor().min.y - 4.;
        let height = egui::ScrollArea::vertical()
            .id_salt(self.tab as u8)
            .auto_shrink([false, false])
            .max_height(room)
            .show(ui, |ui| {
                ui.add_enabled_ui(on, |ui| match self.tab {
                    Tab::Automatic => self.automatic_tab(ui),
                    Tab::Color => self.color_tab(ui),
                    Tab::Wand => self.wand_tab(ui),
                    Tab::Brush => self.brush_tab(ui),
                    Tab::Finish => self.finishing(ui),
                    Tab::Outline => self.outline_tab(ui, command),
                });
                crate::theme::follow_focus(ui);
            })
            .content_size
            .y
            .round();
        if height != content {
            ui.data_mut(|d| d.insert_temp(measure, height));
            ui.ctx().request_repaint();
        }
        let low = Rect::from_min_max(pos2(body.min.x, body.max.y - foot), body.max);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(low), |ui| {
            self.footer(ui, command);
        });
    }
    fn switch(&mut self, ui: &mut Ui) {
        let on = self.recipe.automatic;
        let (name, tip) = if on {
            (
                "Desfazer o automático",
                "Volta para a imagem inteira. O que você fez à mão continua • Ctrl+Z também desfaz",
            )
        } else {
            (
                "Recortar sozinho",
                "Encontra a figura e tira o fundo sem precisar riscar",
            )
        };
        let width = ui.available_width();
        if button(ui, name, width, true, tip) {
            self.recipe.automatic = !on;
        }
    }
    fn size_row(&mut self, ui: &mut Ui) {
        let tip = "Diâmetro do pincel. As teclas [ e ] diminuem e aumentam.";
        let size = &mut self.brush.size;
        slider(ui, ("Tamanho", tip), size, (1. ..=400., "", 0));
    }
    fn automatic_tab(&mut self, ui: &mut Ui) {
        self.switch(ui);
        ui.add_enabled_ui(self.recipe.automatic, |ui| {
            let art = self.recipe.hints.art;
            let hints = &mut self.recipe.hints;
            if net::READY {
                title(ui, "Tipo de imagem");
                choice(
                    ui,
                    &mut hints.art,
                    &[
                        (false, "Foto", "Reconhece a figura principal da foto"),
                        (
                            true,
                            "Arte ou cor lisa",
                            "Separa pela cor do fundo. Melhor para desenhos e logotipos",
                        ),
                    ],
                );
            }
            if hints.art || !net::READY {
                title(ui, "Fundo que aparece dentro da figura");
                choice(
                    ui,
                    &mut hints.gaps,
                    &[
                        (
                            Gaps::Auto,
                            "Automático",
                            "Tira o miolo das letras e mantém os detalhes desenhados por cima",
                        ),
                        (
                            Gaps::Remove,
                            "Tirar",
                            "Tira todos, como o branco de dentro do O",
                        ),
                        (Gaps::Keep, "Manter", "Só o fundo de fora sai"),
                    ],
                );
            }
            if art != self.recipe.hints.art {
                self.recipe.islands = if art { Recipe::default().islands } else { 0. };
            }
            title(ui, "Errou em algum lugar? Risque na foto");
            choice(
                ui,
                &mut self.brush.mark,
                &[
                    (Mark::Keep, "Manter", "Risque o que deve ficar • X troca"),
                    (Mark::Erase, "Apagar", "Risque o que deve sair • X troca"),
                    (Mark::Area, "Área", "Arraste um quadro em volta da figura"),
                ],
            );
            self.size_row(ui);
            let mut percent = (self.recipe.hints.strength * 100.).round();
            let tip = "Para a direita tira mais, para a esquerda preserva mais.";
            slider(ui, ("Força", tip), &mut percent, (-100. ..=100., "", 0));
            self.recipe.hints.strength = percent / 100.;
            ui.check(&mut self.recipe.hints.fine, "Cabelo e pelo")
                .on_hover_text("Procura fios finos em uma faixa mais larga da beirada.");
            let marked = !self.recipe.hints.strokes.is_empty() || self.recipe.hints.area.is_some();
            let width = ui.available_width();
            let tip = "Tira os riscos e a área marcada";
            if button(ui, "Limpar marcas", width, marked, tip) {
                self.recipe.hints.strokes.clear();
                self.recipe.hints.area = None;
            }
        });
    }
    fn color_tab(&mut self, ui: &mut Ui) {
        title(ui, "Clique na foto na cor que deve sair");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4., 4.);
            let mut remove = None;
            for (i, c) in self.recipe.colors.iter().enumerate() {
                let (r, res) = ui.allocate_exact_size(vec2(26., 26.), Sense::click());
                ui.painter().rect_filled(r, 4., rgb(c.color));
                ui.painter().rect_stroke(
                    r,
                    4.,
                    egui::Stroke::new(1_f32, t(ui).borda_forte),
                    egui::StrokeKind::Inside,
                );
                if res.hovered() {
                    // Véu escuro com × branco, legível sobre qualquer cor da pessoa.
                    ui.painter()
                        .rect_filled(r, 4., Color32::from_black_alpha(130));
                    for s in [-1., 1.] {
                        ui.painter().line_segment(
                            [
                                r.center() + vec2(-5., -5. * s),
                                r.center() + vec2(5., 5. * s),
                            ],
                            egui::Stroke::new(2_f32, Color32::WHITE),
                        );
                    }
                }
                crate::help::info(&res, || {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Remover cor")
                });
                if res
                    .on_hover_text("Clique para tirar esta cor da lista")
                    .clicked()
                {
                    remove = Some(i);
                }
            }
            if let Some(i) = remove {
                self.recipe.colors.remove(i);
            }
            crate::shell::color_picker::button(ui, &mut self.manual)
                .on_hover_text("Escolher uma cor na paleta");
            let tip = "Põe na lista a cor ao lado. Ela sai a partir das bordas da foto.";
            if button(ui, "Adicionar", 90., true, tip) {
                self.recipe.colors.push(Picked {
                    color: self.manual,
                    at: None,
                    flip: self.recipe.inverted(),
                });
            }
        });
        let tip = "Quanto uma cor pode ser diferente da escolhida e ainda sair.";
        let value = &mut self.recipe.tolerance;
        slider(ui, ("Tolerância", tip), value, (0. ..=60., "", 1));
        let tip = "Transição entre o que sai e o que fica.";
        let value = &mut self.recipe.softness;
        slider(ui, ("Suavidade", tip), value, (0. ..=30., "", 1));
        ui.check(&mut self.recipe.linked, "Só áreas ligadas")
            .on_hover_text("Tira só a região ligada ao ponto clicado. Desligue para tirar a cor da imagem inteira.");
        self.switch(ui);
    }
    fn wand_tab(&mut self, ui: &mut Ui) {
        title(ui, "Clique em uma região da foto");
        choice(
            ui,
            &mut self.wand.keep,
            &[
                (false, "Apagar", "A região clicada sai • X troca"),
                (true, "Manter", "A região clicada volta • X troca"),
            ],
        );
        let tip = "Quanto a cor pode variar dentro da região. Vale para o próximo clique.";
        let value = &mut self.wand.tolerance;
        slider(ui, ("Tolerância", tip), value, (0. ..=60., "", 1));
        ui.check(&mut self.wand.linked, "Só áreas ligadas")
            .on_hover_text("Desligue para pegar a mesma cor na imagem inteira.");
        self.switch(ui);
        note(ui, "Cada clique soma ao recorte.");
    }
    fn brush_tab(&mut self, ui: &mut Ui) {
        title(ui, "Pinte o que fica e o que sai");
        if self.brush.mark == Mark::Area {
            self.brush.mark = Mark::Keep;
        }
        choice(
            ui,
            &mut self.brush.mark,
            &[
                (Mark::Keep, "Manter", "Devolve a foto original • X troca"),
                (Mark::Erase, "Apagar", "Tira da imagem • X troca"),
            ],
        );
        self.size_row(ui);
        let tip = "Pincel duro corta seco. Pincel macio mistura aos poucos.";
        let value = &mut self.brush.hardness;
        slider(ui, ("Dureza", tip), value, (0. ..=100., "%", 0));
        self.switch(ui);
        note(ui, "O pincel vale por cima de todo o resto.");
    }
    fn finishing(&mut self, ui: &mut Ui) {
        // Medidas relativas ao tamanho: o mesmo valor serve para foto pequena ou grande.
        let unit = self.unit();
        let r = &mut self.recipe;
        for (v, label, tip, range) in [
            (
                &mut r.smooth,
                "Alisar borda",
                "Tira o serrilhado e as pontinhas do contorno.",
                0. ..=15.,
            ),
            (
                &mut r.grow,
                "Folga da borda",
                "Para a esquerda encolhe o recorte, para a direita deixa uma folga em volta.",
                -15. ..=15.,
            ),
            (
                &mut r.feather,
                "Desfocar borda",
                "Deixa a beirada transparente aos poucos.",
                0. ..=30.,
            ),
        ] {
            let mut value = *v / unit;
            let old = value;
            slider(ui, (label, tip), &mut value, (range, "", 1));
            if value != old {
                *v = value * unit;
            }
        }
        for (v, label, tip) in [
            (
                &mut r.islands,
                "Tirar sobras",
                "Apaga manchas soltas menores que esta parte da imagem.",
            ),
            (
                &mut r.holes,
                "Fechar furos",
                "Preenche buracos menores que esta parte da imagem.",
            ),
        ] {
            slider(ui, (label, tip), v, (0. ..=10., "%", 2));
        }
        let tip = "Tira da beirada a cor do fundo antigo.";
        slider(ui, ("Limpar halo", tip), &mut r.clean, (0. ..=100., "%", 0));
        ui.horizontal(|ui| {
            let mut on = r.fill.is_some();
            if ui
                .check(&mut on, "Pôr uma cor no fundo")
                .on_hover_text("Troca o fundo por uma cor lisa em vez de deixar transparente.")
                .changed()
            {
                r.fill = on.then_some([255; 3]);
            }
            if let Some(c) = &mut r.fill {
                crate::shell::color_picker::button(ui, c);
            }
        });
    }
    fn outline_tab(&mut self, ui: &mut Ui, command: &mut Option<Command>) {
        title(ui, "Linha de corte em volta da figura");
        let tip = "Distância entre a figura e o corte. Negativo corta por dentro.";
        let row = ui.scope(|ui| amount(ui, "Distância", &mut self.offset, -20.0..=50., "mm", 2));
        row.response.on_hover_text(tip);
        ui.check(&mut self.outer, "Sem furos")
            .on_hover_text("Corta só por fora e ignora os vãos internos.");
        if self.target.is_some() {
            ui.check(&mut self.with_cut, "Tirar o fundo junto")
                .on_hover_text("Também troca a imagem pela versão sem fundo.");
        }
        let (width, ready) = (ui.available_width(), self.ready());
        let tip = "Põe a linha na página, já alinhada com a imagem";
        if button(ui, "Criar contorno de corte", width, ready, tip) {
            *command = Some(Command::Finish(Finish::Outline));
        }
    }
    /// O resultado na tela está pronto para ir à página.
    fn ready(&self) -> bool {
        self.photo.is_some() && self.current() && self.render.is_none() && self.finish.is_none()
    }
    /// Fechar mantém o que está na tela. Sem resultado pronto, só fecha.
    fn keep(&self) -> Command {
        if self.ready() {
            Command::Finish(Finish::Replace)
        } else {
            Command::Close
        }
    }
    fn footer(&mut self, ui: &mut Ui, command: &mut Option<Command>) {
        ui.spacing_mut().item_spacing = vec2(6., 5.);
        let (ready, page) = (self.ready(), self.target.is_some());
        let half = (ui.available_width() - 6.) / 2.;
        ui.horizontal(|ui| {
            let tip = "Mantém a original e põe a versão sem fundo por cima";
            if button(ui, "Inserir como cópia", half, ready && page, tip) {
                *command = Some(Command::Finish(Finish::Copy));
            }
            let tip = "Grava um arquivo com fundo transparente";
            if button(ui, "Salvar PNG…", half, ready, tip)
                && let Some(mut path) = rfd::FileDialog::new()
                    .add_filter("PNG", &["png"])
                    .set_file_name(format!("{} sem fundo.png", self.name))
                    .save_file()
            {
                path.set_extension("png");
                *command = Some(Command::Finish(Finish::Save(path)));
            }
        });
        let tip = "Volta à foto como estava • Esc";
        if button(ui, "Cancelar", 2. * half + 6., true, tip) {
            self.close(command);
        }
    }
}
/// Texto centrado na altura da barra, cortado se não couber.
fn text(ui: &mut Ui, label: &str, width: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(width, BAR), Sense::hover());
    let ink = ui.visuals().text_color();
    let galley = egui::WidgetText::from(label).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        width - 10.,
        FontId::proportional(12.5),
    );
    let at = pos2(r.min.x + 6., r.center().y - galley.size().y / 2.);
    ui.painter().with_clip_rect(r).galley(at, galley, ink);
}
