// SPDX-License-Identifier: GPL-3.0-or-later
//! Moldura da janela: navegação, comandos, contexto e estado.
use super::*;
use crate::icons::{self, Icon};
use crate::motion;
use crate::ui::marca;
use egui::{Align2, FontId, Rect, Sense, pos2};

/// Alturas de menu, navegação, comandos, contexto e estado.
pub(crate) fn heights(ctx: &egui::Context) -> [f32; 5] {
    if ctx.screen_rect().height() < 560. {
        [22., 30., 34., 34., 22.]
    } else {
        [28., 40., 42., 36., 28.]
    }
}
pub(crate) const BUTTON: f32 = 28.;

pub(crate) fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9., 20.), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1_f32, t(ui).borda),
    );
}
pub(crate) fn command_icon(
    ui: &mut Ui,
    icon: Icon,
    tip: &str,
    active: bool,
    enabled: bool,
) -> egui::Response {
    command_button(ui, tip, active, enabled, |p, center, ink| {
        icons::paint(p, center, 20., icon, ink);
    })
}
/// Botão de barra com desenho próprio.
pub(crate) fn command_button(
    ui: &mut Ui,
    tip: &str,
    active: bool,
    enabled: bool,
    paint: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> egui::Response {
    let tip = &crate::keys::tip(tip);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (r, response) = ui.allocate_exact_size(Vec2::splat(BUTTON), sense);
    crate::help::info(&response, || {
        egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, active, tip)
    });
    let ink = theme::face(ui, r, active, response.hovered(), enabled);
    paint(ui.painter(), r.center(), ink);
    response.on_hover_text(tip)
}
pub(crate) fn strip(id: &'static str, height: f32) -> egui::TopBottomPanel {
    egui::TopBottomPanel::top(id).exact_height(height).frame(
        Frame::new()
            .fill(theme::faixa())
            .inner_margin(Margin::symmetric(6, 0)),
    )
}
/// Uma linha centralizada na altura da faixa.
pub(crate) fn row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.spacing_mut().item_spacing = vec2(2., 0.);
    ui.spacing_mut().interact_size.y = 24.;
    ui.spacing_mut().button_padding = vec2(6., 2.);
    ui.with_layout(Layout::left_to_right(Align::Center), add);
}

impl App {
    pub(super) fn open_by_color(&mut self) {
        self.show_panel(Panel::Paint, Some(sections::POR_COR));
    }
    /// 0 desenhar, 1 avançado, 2 biblioteca, 3 enviar.
    fn navigate(&mut self, n: usize) {
        if n == 1 {
            return self.open_studio();
        }
        if n == 0 {
            self.close_studio();
        }
        self.desktop.home = false;
        self.workspace.library = n == 2;
        self.gesture = None;
        self.pen = Default::default();
        if n == 3 {
            self.panel_to(Panel::Cut)
        } else if n == 0 && matches!(self.panel, Panel::Cut | Panel::Media) {
            self.panel_to(Panel::Page);
            self.pages.show_all = self.doc.board_count() > 1;
            self.desktop.inspector = false;
        }
    }
    pub(super) fn navigation(&mut self, ctx: &egui::Context) {
        let width = ctx.screen_rect().width();
        strip("navegação", heights(ctx)[1]).show(ctx, |ui| {
            row(ui, |ui| {
                let home = command_button(
                    ui,
                    "Tela de Início",
                    self.desktop.home,
                    true,
                    |p, at, _| {
                        crate::logo::paint(p, Rect::from_center_size(at, Vec2::splat(22.)));
                    },
                );
                if home.clicked() {
                    self.desktop.home = true;
                    self.workspace.library = false;
                }
                ui.add_space(6.);
                self.places(ui, if width < 900. { 70. } else { 82. });
                ui.add_space(8.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if command_icon(ui, Icon::Settings, "Preferências • Ctrl+K", false, true)
                        .clicked()
                    {
                        self.settings.show = true;
                    }
                    let help = "O que é isto? • Shift+F1";
                    if command_icon(ui, Icon::Help, help, self.help.asking, true).clicked() {
                        let ctx = ui.ctx().clone();
                        self.ask_for_help(&ctx, true);
                    }
                    let next = self.desktop.tema.next();
                    let name = theme::TEMAS
                        .iter()
                        .find(|t| t.0 == next)
                        .map_or("", |t| t.1);
                    let tip = format!("Trocar para o tema {}", name.to_lowercase());
                    if command_icon(ui, Icon::Theme, &tip, false, true).clicked() {
                        self.desktop.tema = next;
                    }
                    let find = command_icon(
                        ui,
                        Icon::Search,
                        "Buscar função • Ctrl+Shift+K",
                        self.finder.open,
                        true,
                    );
                    if find.clicked() {
                        self.open_finder();
                    }
                    self.history_button(ui);
                    ui.add_space(6.);
                    if self.tab_count() > 1 || !self.desktop.home || !self.pristine() {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.tabs(ui));
                    }
                });
            });
        });
    }
    pub(crate) fn open_history(&mut self) {
        self.desktop.home = false;
        self.workspace.library = false;
        if self.arte.open {
            self.arte.history = true;
        } else {
            self.desktop.history = true;
        }
    }
    /// Os passos do projeto, em uma lista embaixo do botão. O Avançado tem a janela dele.
    fn history_button(&mut self, ui: &mut Ui) {
        let studio = self.arte.open;
        let open = if studio {
            self.arte.history
        } else {
            self.desktop.history
        };
        let button = command_icon(ui, Icon::History, "Histórico", open, true);
        let used = button.clicked();
        if studio || self.desktop.home || self.workspace.library {
            self.desktop.history = false;
            if used && open {
                self.arte.history = false;
            } else if used {
                self.open_history();
            }
            return;
        }
        if used {
            self.desktop.history = !open;
        }
        if !self.desktop.history {
            return;
        }
        let corner = button.rect.right_bottom() + vec2(0., 8.);
        let tall = (ui.ctx().screen_rect().bottom() - corner.y - 90.).clamp(80., 460.);
        let shown = egui::Area::new(egui::Id::new("lista do histórico"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(corner)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(270.);
                    heading(ui, "Histórico");
                    egui::ScrollArea::vertical()
                        .max_height(tall)
                        .auto_shrink([false, true])
                        .show(ui, |ui| self.history_ui(ui));
                    note(
                        ui,
                        "Clique em um passo para voltar a ele. Ficam os últimos 60.",
                    );
                });
            });
        let escape = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if !used && (escape || shown.response.clicked_elsewhere()) {
            self.desktop.history = false;
        }
    }
    fn places(&mut self, ui: &mut Ui, width: f32) {
        let c = t(ui);
        let open = if self.desktop.home {
            None
        } else if self.workspace.library {
            Some(2)
        } else if self.arte.open {
            Some(1)
        } else if self.panel == Panel::Cut {
            Some(3)
        } else {
            Some(0)
        };
        // Sem o Avançado, a faixa fica com três lugares.
        let list: Vec<_> = [
            ("Desenhar", "nav.desenhar"),
            ("Avançado", "nav.avancado"),
            ("Biblioteca", "nav.biblioteca"),
            ("Enviar", "nav.enviar"),
        ]
        .into_iter()
        .enumerate()
        .filter(|(n, _)| *n != 1 || self.studio_on())
        .collect();
        let count = list.len() as f32;
        let (all, _) = ui.allocate_exact_size(vec2(width * count, 28.), Sense::hover());
        let edge = Stroke::new(1_f32, c.borda);
        ui.painter()
            .rect(all, theme::RAIO, c.elevado, edge, egui::StrokeKind::Inside);
        let inside = all.shrink(2.);
        let size = vec2(inside.width() / count, inside.height());
        let cell = |n: usize| {
            let at = list.iter().position(|(i, _)| *i == n).unwrap_or(0);
            Rect::from_min_size(inside.min + vec2(size.x * at as f32, 0.), size)
        };
        let thumb = open.map(|n| theme::thumb(ui, ui.id().with("lugar"), all, cell(n)));
        for &(n, (name, mark)) in &list {
            let r = cell(n);
            marca(ui, mark, r);
            let on = open == Some(n);
            let res = ui.interact(r, ui.id().with(mark), Sense::click());
            crate::help::info(&res, || {
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name)
            });
            let hot = motion::fade(ui.ctx(), res.id.with("ponteiro"), res.hovered() && !on);
            if hot > 0. {
                let fill = c.tinta_ativa.gamma_multiply(hot);
                ui.painter().rect_filled(r, theme::RAIO - 2, fill);
            }
            let ink = theme::covered(ui, thumb, r);
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(13.),
                ink,
            );
            if res.clicked() {
                self.navigate(n);
            }
        }
    }
    /// Abas dos documentos.
    fn tabs(&mut self, ui: &mut Ui) {
        let c = t(ui);
        let height = ui.max_rect().height();
        let active = self.workspace.current;
        let (mut chosen, mut close) = (None, false);
        // No Início e na Biblioteca nenhuma aba está à vista.
        let elsewhere = self.desktop.home || self.workspace.library;
        ui.style_mut().always_scroll_the_only_direction = true;
        let shown = ui.id().with("aba à vista");
        let moved = ui.data(|d| d.get_temp(shown)) != Some(active);
        ui.data_mut(|d| d.insert_temp(shown, active));
        egui::ScrollArea::horizontal()
            .max_width((ui.available_width() - 32.).max(40.))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.set_height(height);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    // A mesma caixa dos lugares: uma pílula só, com uma célula por projeto.
                    let texts: Vec<_> = (0..self.tab_count())
                        .map(|index| {
                            let on = active == index && !elsewhere;
                            let ink = if on { c.tinta } else { c.apoio };
                            let font = if on {
                                theme::titulo(13.)
                            } else {
                                FontId::proportional(13.)
                            };
                            let title = self.tab_title(index);
                            let mut job =
                                egui::text::LayoutJob::simple_singleline(title.clone(), font, ink);
                            job.wrap = egui::text::TextWrapping::truncate_at_width(180.);
                            (title, on, ink, ui.painter().layout_job(job))
                        })
                        .collect();
                    let widths: Vec<_> = (texts.iter())
                        .map(|(_, on, _, text)| {
                            (text.size().x + if *on { 42. } else { 24. }).max(82.)
                        })
                        .collect();
                    let size = vec2(widths.iter().sum::<f32>() + 4., 28.);
                    let (all, _) = ui.allocate_exact_size(size, Sense::hover());
                    let inside = egui::StrokeKind::Inside;
                    let edge = Stroke::new(1_f32, c.borda);
                    ui.painter().rect(all, theme::RAIO, c.elevado, edge, inside);
                    let mut left = all.left() + 2.;
                    for (index, (title, on, ink, text)) in texts.into_iter().enumerate() {
                        let r = Rect::from_min_size(
                            pos2(left, all.top() + 2.),
                            vec2(widths[index], all.height() - 4.),
                        );
                        left = r.right();
                        let id = ui.id().with(("aba", index));
                        let res = ui.interact(r, id, Sense::click());
                        crate::help::info(&res, || {
                            let kind = egui::WidgetType::RadioButton;
                            egui::WidgetInfo::selected(kind, true, on, title.as_str())
                        });
                        marca(ui, &format!("aba {index}"), r);
                        let lit = motion::fade(ui.ctx(), id.with("acesa"), on);
                        let hot = motion::fade(ui.ctx(), id.with("ponteiro"), res.hovered() && !on);
                        if hot > 0. {
                            let fill = c.tinta_ativa.gamma_multiply(hot);
                            ui.painter().rect_filled(r, theme::RAIO - 2, fill);
                        }
                        if lit > 0. {
                            let edge = Stroke::new(1_f32, c.contorno.gamma_multiply(lit));
                            let fill = c.painel.gamma_multiply(lit);
                            ui.painter().rect(r, theme::RAIO - 2, fill, edge, inside);
                        }
                        if on && moved {
                            ui.scroll_to_rect(r, None);
                        }
                        let room = if on { r.width() - 18. } else { r.width() };
                        let at = pos2(
                            r.left() + (room - text.size().x) / 2.,
                            r.center().y - text.size().y / 2.,
                        );
                        ui.painter().galley(at, text, ink);
                        if on {
                            let x = Rect::from_center_size(
                                pos2(r.right() - 14., r.center().y),
                                Vec2::splat(18.),
                            );
                            let shut = ui.interact(x, ui.id().with("fechar aba"), Sense::click());
                            let ink = theme::face(ui, x, false, shut.hovered(), true);
                            icons::paint(ui.painter(), x.center(), 12., Icon::Close, ink);
                            close |= shut
                                .on_hover_text(crate::keys::tip("Fechar • Ctrl+W"))
                                .clicked();
                        }
                        if res.on_hover_text(title).clicked() {
                            chosen = Some(index);
                        }
                    }
                });
            });
        let add = command_icon(ui, Icon::Plus, "Novo • Ctrl+N", false, true);
        marca(ui, "aba.nova", add.rect);
        if close {
            self.close_tab()
        } else if let Some(i) = chosen {
            self.desktop.home = false;
            self.workspace.library = false;
            self.activate(i)
        } else if add.clicked() {
            self.new_design()
        }
    }
    /// Comandos e, à direita ou embaixo, o que depende da seleção.
    pub(super) fn commands(&mut self, ctx: &egui::Context) {
        let [_, _, first, second, _] = heights(ctx);
        let drawing = self.panel != Panel::Cut;
        let together = ctx.screen_rect().width() >= 1240.;
        strip("comandos", first).show(ctx, |ui| {
            row(ui, |ui| {
                self.command_row(ui);
                if drawing && together {
                    divider(ui);
                    self.context(ui);
                }
            })
        });
        if drawing && !together {
            strip("contexto", second).show(ctx, |ui| row(ui, |ui| self.context(ui)));
        }
    }
    fn command_row(&mut self, ui: &mut Ui) {
        let some = !self.sel.is_empty();
        for (cmd, icon, label, enabled) in [
            (0, Icon::Undo, "Desfazer • Ctrl+Z", !self.undo.is_empty()),
            (1, Icon::Redo, "Refazer • Ctrl+Y", !self.redo.is_empty()),
        ] {
            if command_icon(ui, icon, label, false, enabled).clicked() {
                self.command(cmd);
            }
        }
        divider(ui);
        if command_icon(ui, Icon::New, "Novo • Ctrl+N", false, true).clicked() {
            self.new_design();
        }
        if command_icon(ui, Icon::Open, "Abrir • Ctrl+O", false, true).clicked() {
            self.run(App::browse)
        }
        if command_icon(ui, Icon::Save, "Salvar • Ctrl+S", false, true).clicked() {
            self.run(|a| a.save(output::PROJECT_EXT, false))
        }
        if command_icon(ui, Icon::Print, "Imprimir • Ctrl+P", false, true).clicked() {
            self.run(App::print_sheet)
        }
        divider(ui);
        for (cmd, icon, label, enabled) in [
            (2, Icon::Cut, "Recortar • Ctrl+X", some),
            (3, Icon::Copy, "Copiar • Ctrl+C", some),
            (4, Icon::Paste, "Colar • Ctrl+V", true),
            (
                5,
                Icon::SelectAll,
                "Selecionar tudo • Ctrl+A",
                !self.doc.shapes.is_empty(),
            ),
            (16, Icon::Deselect, "Limpar seleção • Ctrl+Shift+A", some),
        ] {
            if cmd == 5 {
                divider(ui);
            }
            if command_icon(ui, icon, label, false, enabled).clicked() {
                self.command(cmd);
            }
        }
        if self.panel != Panel::Cut {
            let on = self.desktop.inspector && self.desktop.section == Some(sections::POR_COR);
            if command_icon(ui, Icon::ByColor, "Selecionar pela cor", on, true).clicked() {
                if on {
                    self.desktop.inspector = false;
                } else {
                    self.open_by_color();
                }
            }
        }
    }
    fn context(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 4.;
        let Some(b) = self.bbox().filter(|_| !self.sel.is_empty()) else {
            return self.drawing_defaults(ui);
        };
        self.position_fields(ui, b);
        divider(ui);
        let mut size = b.size();
        for (i, label) in ["L", "A"].iter().enumerate() {
            if self
                .settings
                .unit
                .field(ui, label, &mut size[i], 0., 10000.)
                && self.ratio
                && b.size()[i] > 0.
            {
                size[1 - i] = b.size()[1 - i] * size[i] / b.size()[i]
            }
        }
        let (icon, tip) = if self.ratio {
            (Icon::Lock, "Largura e altura mudam juntas")
        } else {
            (Icon::Unlock, "Largura e altura mudam separadas")
        };
        if command_icon(ui, icon, tip, false, true).clicked() {
            self.ratio = !self.ratio
        }
        if size != b.size() {
            self.resize(b, size)
        }
        divider(ui);
        // O rótulo das amostras sai quando a linha não comporta tudo.
        let text = self.sel.iter().any(|&i| self.doc.shapes[i].text.is_some());
        let narrow = ui.ctx().screen_rect().width() < 900.;
        let rest = if narrow { 170. } else { 330. } + if text { 170. } else { 0. };
        self.selected_look(ui, ui.available_width() > rest + 190.);
        divider(ui);
        if narrow {
            submenu(ui, "Ações", |ui| {
                for &(cmd, icon, label, keys) in PIECE {
                    let button = Button::new(format!("        {label}"))
                        .shortcut_text(crate::keys::shown(keys));
                    let res = ui.add(button);
                    let at = res.rect.left_center() + vec2(17., 0.);
                    icons::paint(ui.painter(), at, 18., icon, t(ui).tinta);
                    if res.clicked() {
                        ui.close_menu();
                        self.command(cmd)
                    }
                }
            });
        } else {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 1.;
                for &(cmd, icon, label, keys) in PIECE {
                    let tip = if keys.is_empty() {
                        label.to_owned()
                    } else {
                        crate::keys::tip(&format!("{label} • {keys}"))
                    };
                    if command_icon(ui, icon, &tip, false, true).clicked() {
                        self.command(cmd)
                    }
                }
            });
        }
        if text {
            divider(ui);
            self.selected_text(ui);
        }
    }
    /// Contorno, espessura e preenchimento da seleção.
    fn selected_look(&mut self, ui: &mut Ui, labels: bool) {
        let Some(&i) = self.sel.first() else { return };
        let shape = &self.doc.shapes[i];
        let picture = shape.raster.is_some();
        let mut edge = if shape.fill || picture {
            shape.appearance.edge
        } else {
            Some(shape.color)
        };
        let mut weight = shape.appearance.width * 72. / 25.4;
        let mut color = if picture {
            shape.undyed.is_some().then_some(shape.color)
        } else {
            shape.fill.then_some(shape.color)
        };
        let label = |name| if labels { name } else { "" };
        let mut changed = false;
        let line = edge.map(rgb);
        let rest = self.desktop.line_color;
        dropdown(
            ui,
            label("Contorno"),
            "Cor do contorno",
            |p, r| ring(p, r, line),
            |ui| changed = crate::shell::color_picker::body_or_none(ui, &mut edge, rest),
        );
        if changed {
            self.set_edge(edge);
        }
        if thickness(ui, &mut weight) {
            self.change(|s| s.appearance.width = weight * 25.4 / 72.)
        }
        let mut changed = false;
        let fill = color.map(rgb);
        let rest = self.color;
        dropdown(
            ui,
            label("Cor"),
            "Cor de preenchimento",
            |p, r| swatch(p, r, fill),
            |ui| changed = crate::shell::color_picker::body_or_none(ui, &mut color, rest),
        );
        if changed {
            if let Some(c) = color {
                self.color = c;
            }
            self.set_fill(color);
        }
    }
    /// Cor do contorno da seleção, ou nenhuma.
    pub(super) fn set_edge(&mut self, color: Option<Color>) {
        let bare = |s: &Shape| !s.fill && s.raster.is_none();
        if color.is_none() && self.sel.iter().all(|&i| bare(&self.doc.shapes[i])) {
            self.message = "Esta peça é só o contorno. Dê uma cor a ela antes de tirar.".into();
            return;
        }
        self.change(|s| {
            if !bare(s) {
                s.appearance.edge = color;
            } else if let Some(c) = color {
                s.color = c;
            }
        });
    }
    /// Contorno das próximas formas.
    pub(super) fn new_edge(&self) -> Option<Color> {
        let off = self.desktop.line_off && !self.settings.outline_only;
        (!off).then_some(self.desktop.line_color)
    }
    /// Uma forma nova tem contorno ou cor: tirar um dos dois traz o outro.
    pub(super) fn set_new_edge(&mut self, color: Option<Color>) {
        self.desktop.line_off = color.is_none();
        match color {
            Some(c) => self.desktop.line_color = c,
            None => self.settings.outline_only = false,
        }
    }
    pub(super) fn set_new_fill(&mut self, color: Option<Color>) {
        self.settings.outline_only = color.is_none();
        match color {
            Some(c) => self.color = c,
            None => self.desktop.line_off = false,
        }
    }
    /// Cor de dentro da seleção, ou nenhuma. Uma imagem volta às cores dela.
    pub(super) fn set_fill(&mut self, color: Option<Color>) {
        if !self.sel.is_empty()
            && !(self.sel.iter()).any(|&i| super::fill_panel::fillable(&self.doc.shapes[i]))
        {
            self.message = "Só formas fechadas e destravadas recebem cor por dentro.".into();
            return;
        }
        self.change(|s| super::fill_panel::solid(s, color));
    }
    /// Fonte e corpo do texto escolhido.
    fn selected_text(&mut self, ui: &mut Ui) {
        let one = match self.sel[..] {
            [i] if self.inline.is_none() => self.doc.shapes[i].text.clone().map(|t| (i, t)),
            _ => None,
        };
        let font = one.as_ref().map_or(&self.font, |(_, t)| &t.font).clone();
        let name = Button::new(RichText::new(&font).size(12.5)).truncate();
        let font = ui
            .add_sized([(ui.available_width() - 70.).clamp(36., 92.), 24.], name)
            .on_hover_text(format!("{font} • abrir Texto"));
        crate::help::spot(ui, font.rect, "Letra do texto");
        if font.clicked() {
            self.panel_to(Panel::Text)
        }
        let mut pt = one.as_ref().and_then(|(_, t)| t.size).unwrap_or(self.pt);
        let field = ui
            .add(
                egui::DragValue::new(&mut pt)
                    .range(4.0..=2000.0)
                    .max_decimals(1)
                    .suffix(" pt"),
            )
            .on_hover_text("Tamanho da letra");
        crate::help::spot(ui, field.rect, "Tamanho da letra");
        if field.changed() {
            if let Some((i, text)) = one {
                self.load_lettering(&text);
                self.pt = pt;
                self.run(|a| {
                    let mut s = a.doc.shapes[i].clone();
                    a.update_text(&mut s)?;
                    a.checkpoint();
                    a.doc.shapes[i] = s;
                    Ok(())
                });
            }
            self.pt = pt;
        }
    }
    /// Aparência das próximas formas.
    fn drawing_defaults(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Novas formas:").size(12.5).color(t(ui).apoio));
        let mut edge = self.new_edge();
        let line = edge.map(rgb);
        let rest = self.desktop.line_color;
        dropdown(
            ui,
            "Contorno",
            "Cor do contorno",
            |p, r| ring(p, r, line),
            |ui| {
                if crate::shell::color_picker::body_or_none(ui, &mut edge, rest) {
                    self.set_new_edge(edge);
                }
            },
        );
        let dash = self.desktop.line_dashed;
        dropdown(
            ui,
            if dash { "Tracejado" } else { "Contínuo" },
            "Estilo do contorno",
            |p, r| {
                let ink = Stroke::new(2_f32, theme::of(p.ctx()).tinta);
                let y = r.center().y;
                if dash {
                    for x in [0., 7., 14.] {
                        p.hline(r.left() + x..=r.left() + x + 4., y, ink);
                    }
                } else {
                    p.hline(r.x_range(), y, ink);
                }
            },
            |ui| {
                for (value, name) in [(false, "Contínuo"), (true, "Tracejado")] {
                    if ui
                        .selectable_value(&mut self.desktop.line_dashed, value, name)
                        .clicked()
                    {
                        ui.memory_mut(|m| m.close_popup());
                    }
                }
            },
        );
        thickness(ui, &mut self.desktop.line_pt);
        let mut color = (!self.settings.outline_only).then_some(self.color);
        let fill = color.map(rgb);
        let rest = self.color;
        dropdown(
            ui,
            "Cor",
            "Cor de preenchimento",
            |p, r| swatch(p, r, fill),
            |ui| {
                if crate::shell::color_picker::body_or_none(ui, &mut color, rest) {
                    self.set_new_fill(color);
                }
            },
        );
    }
    /// Faixa de baixo: mensagem, contagem e zoom.
    pub(super) fn state_bar(&mut self, ctx: &egui::Context) {
        let drawing = !self.desktop.home && !self.workspace.library;
        egui::TopBottomPanel::bottom("estado")
            .exact_height(heights(ctx)[4])
            .frame(
                Frame::new()
                    .fill(theme::faixa())
                    .inner_margin(Margin::symmetric(10, 0)),
            )
            .show(ctx, |ui| {
                row(ui, |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if drawing {
                            self.zoom_tools(ui);
                            ui.add_space(8.);
                            let count = if self.arte.open {
                                let n =
                                    self.doc.art.as_ref().map_or(1, |a| {
                                        a.layers.iter().filter(|l| !l.group).count()
                                    });
                                format!("{n} camada{}", if n == 1 { "" } else { "s" })
                            } else {
                                let all = self.doc.shapes.len();
                                let all = crate::ui::count(all, "peça", "peças");
                                let unit = self.settings.unit.label();
                                match self.sel.len() {
                                    0 => format!("{all}  •  {unit}"),
                                    n => format!("{n} de {all}  •  {unit}"),
                                }
                            };
                            ui.label(RichText::new(count).size(12.).color(t(ui).apoio));
                            divider(ui);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            if let Some(doing) = self.work.notice() {
                                ui.add(egui::Spinner::new().size(14.).color(t(ui).primaria));
                                ui.label(RichText::new(doing).size(12.).color(t(ui).ativo));
                                divider(ui);
                            }
                            let text = RichText::new(&self.message).size(12.);
                            let back = ui.painter().add(egui::Shape::Noop);
                            let res = ui
                                .add(egui::Label::new(text).truncate())
                                .on_hover_text(&self.message);
                            // Uma mensagem nova acende e apaga devagar.
                            let glow = motion::flash(ui.ctx(), res.id, &self.message);
                            if glow > 0. {
                                let fill = t(ui).tinta_ativa.gamma_multiply(glow);
                                let r = res.rect.expand2(vec2(7., 2.));
                                ui.painter()
                                    .set(back, egui::Shape::rect_filled(r, theme::RAIO, fill));
                            }
                        });
                    });
                });
            });
    }
    /// Da direita para a esquerda, porque a faixa é montada a partir da borda.
    fn zoom_tools(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 1.;
        let small = |ui: &mut Ui, icon, tip: &str, on| {
            let (r, res) = ui.allocate_exact_size(Vec2::splat(22.), Sense::click());
            crate::help::info(&res, || {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, tip)
            });
            let ink = theme::face(ui, r, on, res.hovered(), true);
            icons::paint(ui.painter(), r.center(), 16., icon, ink);
            res.on_hover_text(tip)
        };
        for (icon, tip, tool) in [
            (Icon::Pan, "Mover a vista • Espaço e arraste", Tool::Pan),
            (Icon::ZoomDrag, "Zoom por arrasto • Z", Tool::ZoomDrag),
            (Icon::ZoomArea, "Ampliar uma área", Tool::ZoomBox),
        ] {
            if small(ui, icon, tip, self.tool == tool).clicked() {
                self.select_tool(tool);
            }
        }
        let fit = small(ui, Icon::Fit, "Enquadrar a página • 0", false);
        marca(ui, "estado.enquadrar", fit.rect);
        if fit.clicked() {
            self.fit()
        }
        divider(ui);
        if small(ui, Icon::Plus, "Ampliar", false).clicked() {
            self.zoom_center(1.25)
        }
        let percent = RichText::new(format!("{:.0}%", self.zoom * 100.)).size(12.);
        let level = ui
            .add_sized([46., 20.], Button::new(percent).frame(false))
            .on_hover_text("Escolher o zoom");
        crate::help::spot(ui, level.rect, "Escolher o zoom");
        let id = level.id.with("lista");
        if level.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        egui::popup_above_or_below_widget(
            ui,
            id,
            &level,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(170.);
                self.zoom_menu(ui)
            },
        );
        if small(ui, Icon::Minus, "Reduzir", false).clicked() {
            self.zoom_center(0.8)
        }
    }
}

/// Ações sobre as peças: número de `App::command`, desenho, nome e tecla.
const PIECE: &[(usize, Icon, &str, &str)] = &[
    (8, Icon::Group, "Agrupar", "Ctrl+G"),
    (9, Icon::Ungroup, "Separar grupo", "Ctrl+Shift+G"),
    (10, Icon::Front, "Trazer para a frente", "Ctrl+Shift+]"),
    (11, Icon::Back, "Enviar para trás", "Ctrl+Shift+["),
    (7, Icon::Duplicate, "Duplicar", "Ctrl+D"),
    (12, Icon::Union, "Unir", "Ctrl+Shift+W"),
    (13, Icon::Flip, "Virar horizontalmente", ""),
    (6, Icon::Delete, "Excluir", "Del"),
];
/// Amostra cheia, ou papel riscado quando não há cor.
fn swatch(p: &egui::Painter, r: Rect, color: Option<Color32>) {
    p.rect_filled(r, 4., color.unwrap_or(theme::CLARO.painel));
    if color.is_none() {
        p.line_segment(
            [r.left_bottom(), r.right_top()],
            Stroke::new(1.5_f32, theme::CLARO.erro),
        );
    }
    p.rect_stroke(
        r,
        4.,
        Stroke::new(1_f32, theme::of(p.ctx()).borda_forte),
        egui::StrokeKind::Inside,
    );
}
/// Amostra do contorno: só a moldura tem a cor, sobre papel.
fn ring(p: &egui::Painter, r: Rect, color: Option<Color32>) {
    let Some(color) = color else {
        return swatch(p, r, None);
    };
    swatch(p, r, Some(theme::CLARO.painel));
    p.rect_stroke(
        r.shrink(3.),
        2.,
        Stroke::new(3_f32, color),
        egui::StrokeKind::Inside,
    );
}
fn thickness(ui: &mut Ui, pt: &mut f32) -> bool {
    // Quem digita vê só o número, sem a palavra nem a unidade.
    let typing = ui.memory(|m| m.has_focus(ui.next_auto_id()));
    let field = ui.add(
        egui::DragValue::new(pt)
            .range(0.0..=280.)
            .clamp_existing_to_range(false)
            .speed(0.05)
            .custom_formatter(move |v, _| match v {
                v if typing => format!("{v:.2}").replace('.', ","),
                // Zero é a linha mais fina que a tela ou o papel mostram.
                0. => "Fina".into(),
                v => format!("{v:.2} pt").replace('.', ","),
            })
            .custom_parser(|text| {
                let text = text.trim().trim_end_matches("pt").trim();
                text.replace(',', ".").parse().ok()
            }),
    );
    crate::help::spot(ui, field.rect, "Espessura do contorno");
    field.on_hover_text("Espessura do contorno").changed()
}
/// Amostra de 18 com rótulo curto que abre uma escolha embaixo.
fn dropdown(
    ui: &mut Ui,
    label: &str,
    tip: &str,
    paint: impl FnOnce(&egui::Painter, Rect),
    menu: impl FnOnce(&mut Ui),
) {
    let c = t(ui);
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), FontId::proportional(12.5), c.tinta);
    let gap = if label.is_empty() { 0. } else { 5. };
    let (r, res) = ui.allocate_exact_size(vec2(26. + gap + text.size().x, 24.), Sense::click());
    crate::help::info(&res, || {
        egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, tip)
    });
    let id = res.id.with("opções");
    let open = ui.memory(|m| m.is_popup_open(id));
    theme::face(ui, r, open, res.hovered(), true);
    let sample = Rect::from_center_size(r.left_center() + vec2(13., 0.), Vec2::splat(18.));
    paint(ui.painter(), sample);
    ui.painter().galley(
        pos2(sample.right() + gap, r.center().y - text.size().y / 2.),
        text,
        c.tinta,
    );
    if res.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let res = res.on_hover_text(tip);
    egui::popup_below_widget(
        ui,
        id,
        &res,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            chrome(ui);
            menu(ui)
        },
    );
}
