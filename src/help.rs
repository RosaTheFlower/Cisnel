// SPDX-License-Identifier: GPL-3.0-or-later
//! Ajuda: o manual dentro do programa e o modo de perguntar o que um botão faz.
//! Todo controle passa o nome dele por [`info`]. Só enquanto a pergunta está aberta esses
//! nomes são guardados, com o lugar de cada um na tela.
use super::*;
use crate::finder::plain;
use crate::icons::{self, Icon};
use crate::shell::edit_sections::push;
use crate::theme::{self, t};
use crate::ui::note;
use egui::{
    Align, Align2, Color32, CursorIcon, FontId, Frame, Key, LayerId, Layout, Modifiers, Order,
    Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use std::cell::{Cell, RefCell};
use std::sync::OnceLock;

/// Um controle na tela, com o nome que ele dá aos leitores de tela.
#[derive(Clone, Debug)]
pub(crate) struct Spot {
    pub rect: Rect,
    pub layer: LayerId,
    pub label: String,
}
thread_local! {
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    static SPOTS: RefCell<Vec<Spot>> = const { RefCell::new(Vec::new()) };
}
/// Dá nome a um controle, para leitores de tela e para a ajuda.
pub(crate) fn info(res: &Response, make: impl Fn() -> WidgetInfo) {
    if WATCHING.get()
        && let Some(label) = make().label
    {
        mark(res.layer_id, res.interact_rect.intersect(res.rect), &label);
    }
    res.widget_info(make);
}
/// Um pedaço da tela com nome que não é um botão só, como a linha de um valor.
pub(crate) fn spot(ui: &Ui, rect: Rect, label: &str) {
    if WATCHING.get() {
        mark(ui.layer_id(), rect.intersect(ui.clip_rect()), label);
    }
}
fn mark(layer: LayerId, rect: Rect, label: &str) {
    // Os botões de mais e menos falam do valor, e a linha inteira dele já tem nome.
    let small = label.starts_with("Aumentar ") || label.starts_with("Diminuir ");
    if small || label.is_empty() || !rect.is_positive() {
        return;
    }
    SPOTS.with_borrow_mut(|s| {
        s.push(Spot {
            rect,
            layer,
            label: label.to_owned(),
        })
    });
}

/// Um texto do manual.
#[derive(Debug, Default)]
pub(crate) struct Page {
    pub name: String,
    pub group: String,
    pub icon: Option<Icon>,
    /// Outros nomes que levam até aqui.
    pub also: Vec<String>,
    pub about: Vec<String>,
    pub steps: Vec<String>,
    pub examples: Vec<String>,
    /// Nomes de um controle da tela e o que ele faz.
    pub controls: Vec<(Vec<String>, String)>,
    pub see: Vec<String>,
}
/// O nome sem a tecla, sem as reticências e sem acento.
fn clean(label: &str) -> String {
    let mut name = label.split(" • ").next().unwrap_or(label);
    // Área 1, Área 2: a explicação é a mesma para todas.
    if let Some(n) = name.strip_prefix("Área ")
        && n.chars().all(|c| c.is_ascii_digit())
    {
        name = "Área";
    }
    plain(name.trim().trim_end_matches(['…', '*', ':']).trim())
}
fn names(text: &str) -> Vec<String> {
    text.split(';').map(|t| t.trim().to_owned()).collect()
}
/// Cada linha do arquivo começa com o sinal do que ela é.
fn read(text: &str) -> Vec<Page> {
    let mut out: Vec<Page> = vec![];
    let mut group = String::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(name) = line.strip_prefix("# ") {
            group = name.to_owned();
            continue;
        }
        if let Some(name) = line.strip_prefix("== ") {
            out.push(Page {
                name: name.to_owned(),
                group: group.clone(),
                ..Page::default()
            });
            continue;
        }
        let Some(page) = out.last_mut() else {
            continue;
        };
        let (sign, rest) = line.split_once(' ').unwrap_or((line, ""));
        match sign {
            "!" => page.icon = Icon::named(rest),
            "~" => page.also = names(rest),
            "-" => page.steps.push(rest.to_owned()),
            ">" => page.examples.push(rest.to_owned()),
            "+" => page.see = names(rest),
            "*" => {
                // Um nome que já tem dois pontos usa quatro para se separar do texto.
                let cut = rest.split_once(" :: ").or_else(|| rest.split_once(": "));
                let (name, what) = cut.unwrap_or((rest, ""));
                page.controls.push((names(name), what.to_owned()));
            }
            _ => page.about.push(line.to_owned()),
        }
    }
    out
}
pub(crate) fn pages() -> &'static [Page] {
    static PAGES: OnceLock<Vec<Page>> = OnceLock::new();
    PAGES.get_or_init(|| read(include_str!("ajuda.txt")))
}
fn page(name: &str) -> Option<usize> {
    let name = clean(name);
    pages().iter().position(|p| clean(&p.name) == name)
}
/// A página de um nome da tela e, quando é um controle dela, qual. `at` é onde a pessoa está.
fn answer(label: &str, at: usize) -> Option<(usize, Option<usize>)> {
    let want = clean(label);
    let all = pages();
    let title = |p: &Page| clean(&p.name) == want || p.also.iter().any(|n| clean(n) == want);
    let control = |p: &Page| {
        (p.controls.iter()).position(|(names, _)| names.iter().any(|n| clean(n) == want))
    };
    let here = &all[at];
    // Um nome que existe no Desenhar e no Avançado vale para a aba aberta.
    let near = |p: &&Page| p.group == here.group;
    let find = |f: &dyn Fn(&Page) -> bool| {
        (all.iter().position(|p| near(&p) && f(p))).or_else(|| all.iter().position(f))
    };
    if let Some(i) = find(&title) {
        return Some((i, None));
    }
    if let Some(k) = control(here) {
        return Some((at, Some(k)));
    }
    let i = find(&|p| control(p).is_some())?;
    Some((i, control(&all[i])))
}

#[derive(Default)]
pub(crate) struct Help {
    /// Os botões estão em destaque, à espera da pergunta.
    pub asking: bool,
    pub book: bool,
    page: usize,
    /// Controle sobre o qual a pessoa perguntou.
    control: Option<usize>,
    asked: Option<String>,
    search: String,
    back: Vec<usize>,
    /// F1 foi apertado: abre a página do que está sob o ponteiro.
    quick: bool,
    /// Levar a lista até a página aberta.
    reveal: bool,
}

impl App {
    /// Começo do quadro: teclas da ajuda e o pedido para guardar os nomes da tela.
    pub(crate) fn help_keys(&mut self, ctx: &egui::Context) {
        let (ask, open) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::SHIFT, Key::F1),
                i.consume_key(Modifiers::NONE, Key::F1),
            )
        });
        if ask {
            self.ask_for_help(ctx, !self.help.asking);
        } else if open {
            self.help.quick = true;
        }
        if (self.help.asking || self.help.book)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.help.asking = false;
            self.help.book = false;
        }
        WATCHING.set(self.help.asking || self.help.quick);
        SPOTS.with_borrow_mut(Vec::clear);
    }
    pub(crate) fn ask_for_help(&mut self, ctx: &egui::Context, on: bool) {
        self.help.asking = on;
        if on {
            self.help.book = false;
            self.finder.open = false;
            self.desktop.history = false;
            ctx.memory_mut(|m| {
                m.close_popup();
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
    }
    pub(crate) fn open_manual(&mut self) {
        let at = self.help_place();
        self.show_page(at, None, None);
    }
    /// A página da tela em que a pessoa está.
    fn help_place(&self) -> usize {
        let name = if self.settings.show {
            "Preferências"
        } else if self.background_open() {
            "Remover fundo"
        } else if self.pages.map {
            "Mapa de Pranchetas"
        } else if self.converter.open {
            "Conversor de Arquivos"
        } else if self.nesting.open {
            "Encaixe de Peças"
        } else if self.checker.open {
            "Verificador de Corte"
        } else if self.desktop.home {
            "Início"
        } else if self.workspace.library {
            "Biblioteca"
        } else if self.arte.open {
            "Avançado"
        } else if self.panel == Panel::Cut {
            "Enviar"
        } else if !self.desktop.inspector {
            "Desenhar"
        } else {
            let tool = self.panel == Panel::Utility;
            let own = (self.desktop.section).filter(|k| tool && page(k).is_some());
            own.or(self.section().map(|s| s.name)).unwrap_or("Desenhar")
        };
        page(name).unwrap_or(0)
    }
    fn show_page(&mut self, at: usize, control: Option<usize>, asked: Option<String>) {
        if self.help.book && self.help.page != at {
            self.help.back.push(self.help.page);
        } else if !self.help.book {
            self.help.back.clear();
            self.help.search.clear();
        }
        self.help.asking = false;
        self.help.book = true;
        self.help.page = at;
        self.help.control = control;
        self.help.asked = asked;
        self.help.reveal = true;
    }
    fn show_answer(&mut self, label: &str) {
        let at = self.help_place();
        let name = label.split(" • ").next().unwrap_or(label).to_owned();
        let (at, control) = answer(label, at).unwrap_or((at, None));
        self.show_page(at, control, Some(name));
    }
    /// Fim do quadro: o destaque dos botões e a janela do manual.
    pub(crate) fn help_layer(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.help.quick) {
            let at = ctx.pointer_latest_pos();
            match at.and_then(|p| under(&visible_spots(ctx), p).cloned()) {
                Some(s) if !self.help.asking && answer(&s.label, self.help_place()).is_some() => {
                    self.show_answer(&s.label);
                }
                _ => self.open_manual(),
            }
            WATCHING.set(false);
        }
        if self.help.asking {
            self.help_question(ctx);
        }
        self.manual_window(ctx);
    }
    fn help_question(&mut self, ctx: &egui::Context) {
        let spots = visible_spots(ctx);
        // Os botões da própria pergunta não entram no destaque.
        WATCHING.set(false);
        let screen = ctx.screen_rect();
        let place = self.help_place();
        let mut picked = None;
        let mut book = false;
        egui::Area::new(egui::Id::new("perguntar"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                let (all, res) = ui.allocate_exact_size(screen.size(), Sense::click());
                let c = t(ui);
                let p = ui.painter().clone();
                p.rect_filled(all, 0., Color32::from_black_alpha(70));
                let at = ctx.pointer_latest_pos();
                let hit = at.and_then(|p| under(&spots, p));
                for s in &spots {
                    let on = hit.is_some_and(|h| h.rect == s.rect && h.label == s.label);
                    let r = s.rect.expand(1.);
                    let fill = c.primaria.gamma_multiply(if on { 0.40 } else { 0.12 });
                    let line = if on { 2.5_f32 } else { 1.25 };
                    let edge = Stroke::new(line, if on { Color32::WHITE } else { c.primaria });
                    p.rect(r, theme::RAIO, fill, edge, StrokeKind::Outside);
                }
                if let (Some(s), Some(at)) = (hit, at) {
                    let name = s.label.split(" • ").next().unwrap_or(&s.label);
                    let line = answer(&s.label, place).map(|(i, k)| brief(&pages()[i], k));
                    hint(ui, at, name, line.as_deref().unwrap_or("Abrir o manual"));
                }
                if res.on_hover_cursor(CursorIcon::Help).clicked() {
                    picked = hit.map(|s| s.label.clone());
                }
            });
        // A faixa de baixo fica por cima do destaque e continua clicável.
        let bar = egui::Area::new(egui::Id::new("perguntar rodapé"))
            .order(Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(screen.center_bottom() - vec2(0., 44.))
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.;
                        ui.label("Clique em um botão para saber o que ele faz");
                        if push(ui, "Manual inteiro", true, vec2(118., 28.)).clicked() {
                            book = true;
                        }
                        if push(ui, "Sair • Esc", true, vec2(86., 28.)).clicked() {
                            self.help.asking = false;
                        }
                    });
                });
            });
        ctx.move_to_top(bar.response.layer_id);
        if book {
            self.open_manual();
        } else if let Some(label) = picked {
            self.show_answer(&label);
        }
        ctx.request_repaint();
    }
    fn manual_window(&mut self, ctx: &egui::Context) {
        if !self.help.book {
            return;
        }
        let screen = ctx.screen_rect().size();
        let size = vec2(
            (screen.x - 60.).clamp(320., 860.),
            (screen.y - 130.).clamp(240., 560.),
        );
        let open = dialog::show(ctx, "Manual", size.x, |ui| {
            let (all, _) = ui.allocate_exact_size(size, Sense::hover());
            let side = if size.x < 700. { 176. } else { 224. };
            let menu = Rect::from_min_size(all.min, vec2(side, size.y));
            let body = Rect::from_min_max(all.min + vec2(side + 22., 0.), all.max);
            let mut left = ui.new_child(egui::UiBuilder::new().max_rect(menu).id_salt("índice"));
            self.manual_index(&mut left);
            ui.painter().vline(
                menu.right() + 10.,
                all.y_range(),
                Stroke::new(1_f32, t(ui).borda),
            );
            let mut right = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt("texto"));
            right.set_clip_rect(body.expand(2.).intersect(ui.clip_rect()));
            self.manual_page(&mut right);
        });
        self.help.book &= open;
    }
    fn manual_index(&mut self, ui: &mut Ui) {
        crate::shell::chrome(ui);
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.help.search)
                .hint_text("Buscar no manual")
                .margin(egui::Margin::symmetric(8, 6))
                .char_limit(60)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.);
        let found = matching(&self.help.search);
        if field.changed()
            && !self.help.search.trim().is_empty()
            && let Some(&first) = found.first()
        {
            self.help.page = first;
            self.help.control = None;
            self.help.asked = None;
        }
        let reveal = std::mem::take(&mut self.help.reveal);
        let mut go = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                if found.is_empty() {
                    note(ui, "Nada com essa palavra.");
                }
                let mut group = "";
                let ranked = !self.help.search.trim().is_empty();
                for &i in &found {
                    let page = &pages()[i];
                    if !ranked && page.group != group {
                        group = &page.group;
                        ui.add_space(8.);
                        ui.label(RichText::new(group).size(11.5).color(t(ui).apoio));
                    }
                    let on = i == self.help.page;
                    let size = vec2(ui.available_width() - 8., 28.);
                    let (r, res) = ui.allocate_exact_size(size, Sense::click());
                    info(&res, || {
                        WidgetInfo::selected(egui::WidgetType::Button, true, on, &page.name)
                    });
                    let hot = res.hovered() || res.has_focus();
                    let ink = theme::face(ui, r, on, hot, true);
                    let p = ui.painter();
                    let icon = page.icon.unwrap_or(Icon::Help);
                    icons::paint(p, r.left_center() + vec2(15., 0.), 16., icon, ink);
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        page.name.clone(),
                        FontId::proportional(12.5),
                        ink,
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 38.);
                    let text = p.layout_job(job);
                    let at = pos2(r.left() + 30., r.center().y - text.size().y / 2.);
                    p.galley(at, text, ink);
                    if on && reveal {
                        ui.scroll_to_rect(r, Some(Align::Center));
                    }
                    if res.clicked() {
                        go = Some(i);
                    }
                }
                theme::follow_focus(ui);
            });
        if let Some(i) = go {
            self.show_page(i, None, None);
            self.help.reveal = false;
        }
    }
    fn manual_page(&mut self, ui: &mut Ui) {
        let all = pages();
        let at = self.help.page.min(all.len() - 1);
        let page = &all[at];
        let act = self.catalog().into_iter().find(|e| e.name == page.name);
        let (mut go, mut back, mut run) = (None, false, None);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(34., 34.), Sense::hover());
            ui.painter()
                .rect_filled(r, theme::RAIO, t(ui).primaria.gamma_multiply(0.14));
            let icon = page.icon.unwrap_or(Icon::Help);
            icons::paint(ui.painter(), r.center(), 21., icon, t(ui).primaria);
            ui.add_space(4.);
            ui.label(RichText::new(&page.name).font(theme::titulo(19.)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if act.is_some() && push(ui, "Abrir", true, vec2(70., 28.)).clicked() {
                    run = act.as_ref().map(|e| (e.enabled, e.act));
                }
                if !self.help.back.is_empty() && push(ui, "Voltar", true, vec2(70., 28.)).clicked()
                {
                    back = true;
                }
            });
        });
        ui.add_space(4.);
        let asked = self.help.asked.clone();
        let control = self.help.control;
        egui::ScrollArea::vertical()
            .id_salt(at)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 14.);
                ui.spacing_mut().item_spacing.y = 6.;
                if let Some((names, what)) = control.and_then(|k| page.controls.get(k)) {
                    card(ui, asked.as_deref().unwrap_or(&names[0]), what);
                } else if let Some(name) =
                    asked.filter(|n| clean(n) != clean(&page.name) && answer(n, at).is_none())
                {
                    note(ui, &format!("“{name}” faz parte desta tela."));
                }
                for text in &page.about {
                    ui.label(RichText::new(text).size(13.5));
                }
                if let Some(keys) = act.as_ref().map(|e| &e.keys).filter(|k| !k.is_empty()) {
                    note(ui, &format!("Atalho: {}", crate::keys::shown(keys)));
                }
                if !page.steps.is_empty() {
                    head(ui, "Como usar");
                    for (n, step) in page.steps.iter().enumerate() {
                        numbered(ui, n + 1, step);
                    }
                }
                if !page.examples.is_empty() {
                    head(ui, "Exemplo");
                    for text in &page.examples {
                        example(ui, text);
                    }
                }
                if !page.controls.is_empty() {
                    head(ui, "O que tem aqui");
                    for (names, what) in &page.controls {
                        let mut job = egui::text::LayoutJob::default();
                        let c = t(ui);
                        let bold = egui::TextFormat::simple(theme::titulo(13.), c.tinta);
                        let usual = egui::TextFormat::simple(FontId::proportional(13.), c.tinta);
                        // Vários nomes com a mesma resposta aparecem juntos, até uma linha.
                        let mut title = names[0].clone();
                        for n in &names[1..] {
                            if title.chars().count() + n.chars().count() < 60 {
                                title = format!("{title}, {n}");
                            }
                        }
                        job.append(&title, 0., bold);
                        job.append(&format!("  {what}"), 0., usual);
                        ui.label(job);
                    }
                }
                let see: Vec<_> = page.see.iter().filter_map(|n| self::page(n)).collect();
                if !see.is_empty() {
                    head(ui, "Veja também");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6., 6.);
                        for i in see {
                            let name = &all[i].name;
                            let font = FontId::proportional(12.5);
                            let ink = t(ui).tinta;
                            let text = ui.painter().layout_no_wrap(name.clone(), font, ink);
                            let size = vec2(text.size().x + 24., 28.);
                            if push(ui, name, true, size).clicked() {
                                go = Some(i);
                            }
                        }
                    });
                }
                ui.add_space(10.);
                theme::follow_focus(ui);
            });
        if let Some((enabled, act)) = run {
            if enabled {
                self.help.book = false;
                self.settings.show = false;
                self.perform(act);
            } else {
                self.message = format!("{} • selecione as peças antes", page.name);
            }
        } else if back && let Some(i) = self.help.back.pop() {
            self.help.page = i;
            self.help.control = None;
            self.help.asked = None;
            self.help.reveal = true;
        } else if let Some(i) = go {
            self.show_page(i, None, None);
        }
    }
}
/// Páginas que têm todas as palavras, as do nome primeiro.
fn matching(text: &str) -> Vec<usize> {
    let words: Vec<_> = text.split_whitespace().map(plain).collect();
    let all = pages();
    if words.is_empty() {
        return (0..all.len()).collect();
    }
    let mut found: Vec<_> = (all.iter().enumerate())
        .filter_map(|(i, p)| {
            let name = plain(&p.name);
            let other = plain(&p.also.join(" "));
            let rest = [&p.about[..], &p.steps, &p.examples].concat().join(" ");
            let controls: Vec<_> = (p.controls.iter())
                .map(|(n, what)| format!("{} {what}", n.join(" ")))
                .collect();
            let rest = plain(&(rest + " " + &controls.join(" ")));
            let score = |w: &String| {
                [&name, &other, &rest]
                    .iter()
                    .position(|t| t.contains(w.as_str()))
            };
            Some((words.iter().map(score).sum::<Option<usize>>()?, i))
        })
        .collect();
    found.sort();
    found.into_iter().map(|f| f.1).collect()
}
/// Uma frase sobre a página ou o controle.
fn brief(page: &Page, control: Option<usize>) -> String {
    if let Some((_, what)) = control.and_then(|k| page.controls.get(k)) {
        return what.clone();
    }
    let text = page.about.first().map_or("", String::as_str);
    let end = text.find(". ").map_or(text.len(), |i| i + 1);
    text[..end].to_owned()
}
/// O que está à vista: uma janela esconde o que ficou embaixo dela.
fn visible_spots(ctx: &egui::Context) -> Vec<Spot> {
    let spots = SPOTS.with_borrow(Clone::clone);
    let windows: Vec<_> = ctx.memory(|m| {
        (m.layer_ids())
            .filter(|l| l.order == Order::Middle && m.areas().is_visible(l))
            .filter_map(|l| Some((l, m.area_rect(l.id)?)))
            .collect()
    });
    let above = |s: &Spot| {
        let own = windows.iter().position(|w| w.0 == s.layer);
        let from = own.map_or(0, |i| i + 1);
        s.layer.order == Order::Foreground
            || !windows[from..]
                .iter()
                .any(|w| w.1.contains(s.rect.center()))
    };
    spots.into_iter().filter(above).collect()
}
/// O menor controle sob o ponteiro: um botão ganha da linha em que ele está.
fn under(spots: &[Spot], at: egui::Pos2) -> Option<&Spot> {
    (spots.iter().filter(|s| s.rect.expand(2.).contains(at)))
        .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()))
}
fn hint(ui: &Ui, at: egui::Pos2, name: &str, line: &str) {
    let c = t(ui);
    let screen = ui.ctx().screen_rect();
    let p = ui.painter();
    let wide = 300.;
    let title = p.layout(name.into(), theme::titulo(13.5), c.tinta, wide);
    let text = p.layout(line.into(), FontId::proportional(12.5), c.apoio, wide);
    let size = vec2(
        title.size().x.max(text.size().x),
        title.size().y + text.size().y + 4.,
    ) + vec2(24., 18.);
    let mut min = at + vec2(16., 20.);
    if min.x + size.x > screen.right() - 6. {
        min.x = at.x - size.x - 12.;
    }
    if min.y + size.y > screen.bottom() - 6. {
        min.y = at.y - size.y - 12.;
    }
    let r = Rect::from_min_size(min.max(screen.min + vec2(6., 6.)), size);
    p.add(ui.visuals().popup_shadow.as_shape(r, theme::RAIO));
    let edge = Stroke::new(1_f32, c.contorno);
    p.rect(r, theme::RAIO, c.painel, edge, StrokeKind::Inside);
    let below = title.size().y + 4.;
    p.galley(r.min + vec2(12., 9.), title, c.tinta);
    p.galley(r.min + vec2(12., 9. + below), text, c.apoio);
}
fn head(ui: &mut Ui, text: &str) {
    ui.add_space(8.);
    ui.label(RichText::new(text).font(theme::titulo(14.)));
}
/// A resposta sobre um controle, em destaque no topo.
fn card(ui: &mut Ui, name: &str, what: &str) {
    let c = t(ui);
    Frame::new()
        .fill(c.tinta_ativa)
        .stroke(Stroke::new(1_f32, c.primaria))
        .corner_radius(theme::RAIO)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(name).font(theme::titulo(14.)));
            ui.label(RichText::new(what).size(13.5));
        });
}
fn numbered(ui: &mut Ui, n: usize, text: &str) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(22., 20.), Sense::hover());
        let c = t(ui);
        let at = r.min + vec2(10., 9.);
        ui.painter().circle_filled(at, 9., c.primaria);
        let font = theme::titulo(11.);
        ui.painter()
            .text(at, Align2::CENTER_CENTER, n, font, c.sobre_primaria);
        ui.add(egui::Label::new(RichText::new(text).size(13.5)).wrap());
    });
}
fn example(ui: &mut Ui, text: &str) {
    let c = t(ui);
    Frame::new()
        .fill(c.elevado)
        .stroke(Stroke::new(1_f32, c.borda))
        .corner_radius(theme::RAIO)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).size(13.));
        });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Tudo o que tem nome em uma tela.
    fn spots_of(app: &mut App, size: egui::Vec2) -> Vec<Spot> {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Default::default(), size)),
            ..Default::default()
        };
        app.help.asking = true;
        for _ in 0..3 {
            let _ = ctx.run(input(), |ctx| app.render(ctx));
        }
        app.help.asking = false;
        SPOTS.with_borrow(Clone::clone)
    }
    /// Nomes que mudam com o projeto, a fonte ou a cor não têm explicação própria.
    fn varies(label: &str, fonts: &[String]) -> bool {
        label.starts_with('#') || label == "Peça" || fonts.iter().any(|f| f == label)
    }
    #[test]
    fn every_name_on_the_screen_has_an_answer() {
        let mut missing = std::collections::BTreeSet::new();
        let mut look = |setup: &dyn Fn(&mut App)| {
            let mut app = App::default();
            app.desktop.home = false;
            app.doc.shapes = vec![Shape::new(
                "Peça",
                vec![Bounds::between([20., 20.], [60., 50.]).rect()],
                INK,
            )];
            app.sel = vec![0];
            setup(&mut app);
            // Alta, para nada ficar escondido na rolagem.
            let spots = spots_of(&mut app, vec2(1366., 2600.));
            assert!(spots.len() > 20);
            let fonts: Vec<String> = (app.fonts.fontdb.faces())
                .flat_map(|f| f.families.iter().map(|n| n.0.clone()))
                .collect();
            let at = app.help_place();
            for s in spots {
                if answer(&s.label, at).is_none() && !varies(&s.label, &fonts) {
                    missing.insert(format!("{} › {}", pages()[at].name, s.label));
                }
            }
        };
        look(&|a| a.desktop.inspector = false);
        for s in &crate::sections::SECTIONS {
            look(&|a| a.open_section(s));
        }
        for s in crate::shell::utilities::SECTIONS {
            look(&|a| a.open_utility(s.0));
        }
        for tool in [Tool::Edit, Tool::Arc, Tool::Wave, Tool::Knife, Tool::Erase] {
            look(&|a| a.select_tool(tool));
        }
        look(&|a| a.start_reshape());
        look(&|a| a.panel_to(Panel::Cut));
        look(&|a| {
            a.panel_to(Panel::Cut);
            a.toggle_areas();
            a.add_area_here();
        });
        look(&|a| a.open_studio());
        look(&|a| a.workspace.library = true);
        look(&|a| a.desktop.home = true);
        look(&|a| a.open_board_map());
        look(&|a| a.converter.open = true);
        look(&|a| a.open_nesting());
        look(&|a| a.open_checker());
        for tab in 0..8 {
            look(&|a| {
                a.settings.show = true;
                a.settings.tab = tab;
            });
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }
    #[test]
    fn the_manual_is_whole_and_easy_to_search() {
        let all = pages();
        let mut names = std::collections::BTreeSet::new();
        for p in all {
            assert!(names.insert(clean(&p.name)), "{} repetida", p.name);
            assert!(!p.about.is_empty() && !p.group.is_empty(), "{}", p.name);
            assert!(p.icon.is_some(), "{} sem desenho", p.name);
            for n in &p.see {
                assert!(page(n).is_some(), "{} aponta para {n}", p.name);
            }
            assert!(p.controls.iter().all(|c| !c.1.is_empty()), "{}", p.name);
        }
        // Cada seção e cada ferramenta das listas tem a própria página.
        for s in &crate::sections::SECTIONS {
            assert!(page(s.name).is_some(), "{}", s.name);
        }
        let first = |t: &str| all[matching(t)[0]].name.as_str();
        assert_eq!(first("arco"), "Arco");
        assert_eq!(first("nos caminhos"), "Nós e caminhos");
        assert!(matching("xyzw").is_empty());
        assert_eq!(matching("").len(), all.len());
    }
    #[test]
    fn asking_and_pressing_f1_open_the_right_page() {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let mut app = App::default();
        app.desktop.home = false;
        let frame = |app: &mut App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Default::default(), vec2(1366., 768.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.render(ctx));
        };
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![key(Key::F1, Modifiers::SHIFT)]);
        assert!(app.help.asking);
        frame(&mut app, vec![]);
        // Um clique sobre a Faca abre a página dela, e a ferramenta continua a mesma.
        let spots = SPOTS.with_borrow(Clone::clone);
        let knife = spots.iter().find(|s| s.label.starts_with("Faca")).unwrap();
        let pos = knife.rect.center();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&mut app, vec![egui::Event::PointerMoved(pos)]);
        frame(&mut app, vec![press(true)]);
        frame(&mut app, vec![press(false)]);
        frame(&mut app, vec![]);
        assert!(app.help.book && !app.help.asking);
        assert_eq!(pages()[app.help.page].name, "Faca");
        assert!(app.tool == Tool::Select);
        // F1 em cima de outro botão vai direto para ele.
        app.help.book = false;
        let rail = spots.iter().find(|s| s.label == "Repetir").unwrap();
        frame(
            &mut app,
            vec![egui::Event::PointerMoved(rail.rect.center())],
        );
        frame(&mut app, vec![key(Key::F1, Modifiers::NONE)]);
        assert_eq!(pages()[app.help.page].name, "Repetir");
        // Esc fecha.
        frame(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(!app.help.book);
        app.settings.show = true;
        app.open_manual();
        assert_eq!(pages()[app.help.page].name, "Preferências");
    }
}
