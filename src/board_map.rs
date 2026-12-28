// SPDX-License-Identifier: GPL-3.0-or-later
//! Mapa de Pranchetas e a pergunta de qual prancheta usar.
use super::*;
use crate::boards::{GAP, Sheet, Side};
use crate::icons::Icon;
use crate::shell::edit_sections::{amount, bar, icon_tile, pair, push, share, title};
use crate::theme::{self, t};
use crate::ui::note;
use egui::{Align2, FontId, Rect, Sense, Stroke, Ui, vec2};

/// O que fazer depois que a pessoa escolhe a prancheta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask {
    Send,
    Print,
    /// Abrir na aba Avançado.
    Paint,
}
pub(crate) struct Pages {
    pub map: bool,
    pub asking: Option<Ask>,
    /// A escolha já foi feita, então a próxima ação não pergunta de novo.
    pub settled: bool,
    /// Tamanho da área de desenho no último quadro.
    pub area: Vec2,
    /// Enquadrar todas assim que a tela tiver tamanho.
    pub show_all: bool,
    /// Peças arrastadas na lista de camadas do Desenhar.
    pub held: Option<Vec<usize>>,
    gap: f64,
    /// A vista do último quadro, para ela não pular quando a folha muda de tamanho.
    seen: Option<Seen>,
    cols: usize,
    format: usize,
}
impl Default for Pages {
    fn default() -> Self {
        Self {
            map: false,
            asking: None,
            settled: false,
            area: Vec2::ZERO,
            show_all: false,
            held: None,
            gap: GAP,
            seen: None,
            cols: 3,
            format: 0,
        }
    }
}
/// O que decide a escala da folha na tela.
struct Seen {
    tab: Arc<()>,
    board: u32,
    area: Vec2,
    size: Pt,
    fit: f32,
}
const FORMATS: [&str; 6] = ["png", "pdf", "svg", "jpg", "webp", "studio3"];

impl App {
    /// Pergunta a prancheta quando há mais de uma. Devolve se a ação deve esperar.
    pub(crate) fn ask_board(&mut self, ask: Ask) -> bool {
        if self.doc.board_count() < 2 || std::mem::take(&mut self.pages.settled) {
            return false;
        }
        self.pages.asking = Some(ask);
        true
    }
    pub(crate) fn board_windows(&mut self, ctx: &egui::Context) {
        if let Some(ask) = self.pages.asking {
            self.board_question(ctx, ask);
        }
        if self.pages.map {
            self.board_map(ctx);
        }
    }
    fn board_question(&mut self, ctx: &egui::Context, ask: Ask) {
        let name = match ask {
            Ask::Send => "Qual prancheta enviar?",
            Ask::Print => "Qual prancheta imprimir?",
            Ask::Paint => "Em qual prancheta trabalhar?",
        };
        let width = (ctx.screen_rect().width() - 80.).min(620.);
        let mut picked = None;
        let open = dialog::show(ctx, name, width, |ui| {
            let height = (ctx.screen_rect().height() - 190.).clamp(120., 460.);
            egui::ScrollArea::vertical()
                .max_height(height)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(10., 10.);
                    let cols = ((ui.available_width() + 10.) / 190.).floor().max(1.) as usize;
                    let cell = share(ui, cols, 172.);
                    for row in (0..self.doc.board_count()).collect::<Vec<_>>().chunks(cols) {
                        ui.horizontal(|ui| {
                            for &i in row {
                                if self.board_card(ui, i, cell).clicked() {
                                    picked = Some(i);
                                }
                            }
                        });
                    }
                    theme::follow_focus(ui);
                });
        });
        if let Some(i) = picked {
            self.pages.asking = None;
            self.go_board(i);
            self.pages.settled = true;
            match ask {
                Ask::Send => self.panel_to(Panel::Cut),
                Ask::Print => self.run(App::print_sheet),
                Ask::Paint => self.open_studio(),
            }
            self.pages.settled = false;
        } else if !open {
            self.pages.asking = None;
        }
    }
    /// Miniatura com nome e medida.
    fn board_card(&mut self, ui: &mut Ui, i: usize, size: Vec2) -> egui::Response {
        let (r, res) = ui.allocate_exact_size(size, Sense::click());
        let label = self.doc.board_name(i);
        let on = i == self.doc.board();
        crate::help::info(&res, || {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, label.as_str())
        });
        if !ui.is_rect_visible(r) {
            return res;
        }
        let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
        theme::lifted(ui, r, hot);
        let c = t(ui);
        if on {
            let edge = Stroke::new(2_f32, c.primaria);
            let inside = egui::StrokeKind::Inside;
            ui.painter()
                .rect_stroke(r, theme::RAIO_JANELA, edge, inside);
        }
        let pic = Rect::from_min_max(r.min + vec2(14., 14.), r.max - vec2(14., 50.));
        let p = ui.painter().clone();
        self.board_picture(&p, pic, i);
        let [w, h] = self.doc.board_size(i);
        let unit = self.settings.unit;
        // Nos cartões bastam poucas casas.
        let short = |mm: f64| {
            let v = format!("{:.2}", mm / unit.factor());
            v.trim_end_matches('0')
                .trim_end_matches('.')
                .replace('.', ",")
        };
        let measure = format!("{} × {} {}", short(w), short(h), unit.label());
        for (dy, text, font, ink) in [
            (34., label, theme::titulo(13.), c.tinta),
            (16., measure, FontId::proportional(11.5), c.apoio),
        ] {
            let mut job = egui::text::LayoutJob::simple_singleline(text, font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(size.x - 24.);
            let g = p.layout_job(job);
            let at = egui::pos2(
                r.center().x - g.size().x / 2.,
                r.bottom() - dy - g.size().y / 2.,
            );
            p.galley(at, g, ink);
        }
        res
    }
    fn board_map(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let mut open = true;
        let width = (screen.width() * 0.34).clamp(330., 440.);
        // Janela solta: dá para mexer no desenho com o mapa aberto.
        egui::Window::new("Mapa de Pranchetas")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .default_pos(egui::pos2(screen.right() - width - 90., 120.))
            .show(ctx, |ui| {
                ui.set_width(width);
                open = !dialog::header(ui, "Mapa de Pranchetas");
                crate::shell::chrome(ui);
                egui::ScrollArea::vertical()
                    .max_height((screen.height() - 210.).clamp(160., 640.))
                    .min_scrolled_height((screen.height() - 210.).clamp(160., 640.))
                    .show(ui, |ui| {
                        ui.set_width(width - 14.);
                        self.map_body(ui);
                        theme::follow_focus(ui);
                    });
            });
        self.pages.map = open;
    }
    fn map_body(&mut self, ui: &mut Ui) {
        self.map_view(ui);
        let count = self.doc.board_count();
        title(ui, "Pranchetas");
        for i in 0..count {
            self.board_row(ui, i);
        }
        title(ui, "Prancheta escolhida");
        let active = self.doc.board();
        let mut name = self.doc.board_name(active);
        let field = egui::TextEdit::singleline(&mut name)
            .char_limit(60)
            .desired_width(f32::INFINITY)
            .hint_text("Nome");
        let res = ui.add(field.id_salt(("nome", self.doc.board_id(active))));
        if res.gained_focus() {
            self.checkpoint();
        }
        if res.changed() {
            self.doc.rename_board(active, &name);
        }
        let unit = self.settings.unit;
        let mut size = self.doc.board_size(active);
        if pair(
            ui,
            unit,
            [("L", "Largura"), ("A", "Altura")],
            &mut size,
            10. ..=10_000.,
        )
        .is_some()
            && size != self.doc.board_size(active)
        {
            self.checkpoint();
            self.doc.resize_board(active, size);
        }
        self.same_size_button(ui);
        if count < 2 {
            note(ui, "Crie outra prancheta para arrumar todas aqui.");
            return;
        }
        let mut at = self.doc.board_at(active);
        let place = [("X", "Posição horizontal"), ("Y", "Posição vertical")];
        if pair(ui, unit, place, &mut at, -100_000. ..=100_000.).is_some()
            && at != self.doc.board_at(active)
        {
            self.checkpoint();
            self.doc.place_board(active, at);
        }
        title(ui, "Arrumar todas");
        if amount(
            ui,
            "Espaço entre elas",
            &mut self.pages.gap,
            0. ..=400.,
            "mm",
            0,
        ) {
            self.checkpoint();
            self.doc.space_boards(self.pages.gap);
        }
        amount(ui, "Por fileira", &mut self.pages.cols, 1. ..=12., "", 0);
        ui.horizontal(|ui| {
            let size = share(ui, 2, 32.);
            if push(ui, "Alinhar em fileiras", true, size).clicked() {
                self.checkpoint();
                self.doc.grid_boards(self.pages.cols, self.pages.gap);
                self.fit_boards();
            }
            if push(ui, "Ver todas", true, size).clicked() {
                self.fit_boards();
            }
        });
        title(ui, "Exportar todas");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("formato das pranchetas")
                .width(90.)
                .selected_text(FORMATS[self.pages.format].to_uppercase())
                .show_ui(ui, |ui| {
                    for (i, f) in FORMATS.iter().enumerate() {
                        ui.selectable_value(&mut self.pages.format, i, f.to_uppercase());
                    }
                });
            let size = vec2(ui.available_width(), 30.);
            if push(ui, "Escolher a pasta…", true, size).clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                self.run(|a| a.export_boards(&dir, FORMATS[a.pages.format]));
            }
        });
    }
    /// Leva a medida da prancheta em uso para as outras.
    pub(crate) fn same_size_button(&mut self, ui: &mut Ui) {
        let size = self.doc.size;
        let count = self.doc.board_count();
        if count < 2 {
            return;
        }
        let differ = (0..count).any(|i| self.doc.board_size(i) != size);
        if bar(ui, "Usar esta medida em todas", differ)
            .on_hover_text("As outras pranchetas ficam do tamanho desta. As peças não mudam.")
            .clicked()
        {
            self.checkpoint();
            self.doc.resize_all_boards(size);
        }
    }
    /// Com várias pranchetas, a escala da tela vem da folha em uso. Quando a medida dela
    /// muda, esta conta segura a escala e o canto, para só ela mudar na tela.
    pub(crate) fn steady_view(&mut self, area: Vec2) {
        if self.panel == Panel::Cut {
            self.pages.seen = None;
            return;
        }
        let (size, fit) = self.page_fit(area);
        let now = Seen {
            tab: self.tab_token.clone(),
            board: self.doc.board_id(self.doc.board()),
            area,
            size,
            fit,
        };
        let Some(old) = self.pages.seen.replace(now) else {
            return;
        };
        if self.doc.board_count() < 2
            || !Arc::ptr_eq(&old.tab, &self.tab_token)
            || old.board != self.doc.board_id(self.doc.board())
            || old.area != area
            || (old.size == size && old.fit == fit)
        {
            return;
        }
        let k = old.fit * self.zoom;
        self.zoom = (k / fit).clamp(0.15, 24.);
        let grown = vec2(
            (size[0] - old.size[0]) as f32,
            (size[1] - old.size[1]) as f32,
        );
        self.pan += canvas::turn(grown, self.desktop.view_turns) * k / 2.;
        self.glide.jump(self.pan, self.zoom);
    }
    fn new_board(&mut self, side: Side) -> Result<()> {
        self.checkpoint();
        let sheet = Sheet::blank(self.doc.size);
        let i = (self.doc).add_board_to(sheet, String::new(), side, self.pages.gap)?;
        self.go_board(i);
        self.fit_boards();
        Ok(())
    }
    /// Um arquivo por prancheta. Nenhum que já exista é trocado.
    fn export_boards(&mut self, dir: &std::path::Path, ext: &str) -> Result<()> {
        let count = self.doc.board_count();
        let base = self.title();
        for i in 0..count {
            let name: String = format!("{base} - {:02} {}", i + 1, self.doc.board_name(i))
                .chars()
                .map(|c| {
                    if "\\/:*?\"<>|".contains(c) || c.is_control() {
                        '-'
                    } else {
                        c
                    }
                })
                .collect();
            let bytes = output::encode(&self.doc.board_doc(i), ext, self.dpi)
                .with_context(|| format!("Na prancheta “{}”", self.doc.board_name(i)))?;
            write_atomic(&convert::free_name(dir, &name, ext), &bytes)?;
        }
        self.message = format!(
            "{} em {}",
            crate::ui::count(count, "prancheta salva", "pranchetas salvas"),
            dir.display()
        );
        Ok(())
    }
    /// Todas as pranchetas no lugar delas. Arrastar move, clicar escolhe.
    fn map_view(&mut self, ui: &mut Ui) {
        let c = t(ui);
        let height = (ui.ctx().screen_rect().height() * 0.36).clamp(190., 340.);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let edge = Stroke::new(1_f32, c.borda);
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect(area, theme::RAIO, c.area, edge, inside);
        let count = self.doc.board_count();
        // Durante o arraste a escala fica parada, para a mão não perder a peça.
        let slot = ui.id().with("escala do mapa");
        let held = ui.input(|i| i.pointer.any_down());
        let origin = self.doc.board_at(self.doc.board());
        let whole = self.doc.all_boards();
        let fresh = (
            [whole.min[0] + origin[0], whole.min[1] + origin[1]],
            [whole.max[0] + origin[0], whole.max[1] + origin[1]],
        );
        let (min, max): (Pt, Pt) = match ui.data(|d| d.get_temp(slot)) {
            Some(old) if held => old,
            _ => fresh,
        };
        ui.data_mut(|d| d.insert_temp(slot, (min, max)));
        // Sobra para os botões dos quatro lados.
        let inner = area.shrink(44.);
        let k = (f64::from(inner.width()) / (max[0] - min[0]).max(1.))
            .min(f64::from(inner.height()) / (max[1] - min[1]).max(1.));
        let start = inner.center()
            - vec2(
                ((max[0] - min[0]) * k / 2.) as f32,
                ((max[1] - min[1]) * k / 2.) as f32,
            );
        let p = ui.painter_at(area.shrink(1.));
        let (mut go, mut drag, mut chosen) = (None, None, None);
        for i in 0..count {
            let a = self.doc.board_area(i);
            let to =
                |q: Pt| start + vec2(((q[0] - min[0]) * k) as f32, ((q[1] - min[1]) * k) as f32);
            let r = Rect::from_min_max(to(a.min), to(a.max));
            let id = ui.id().with(("no mapa", self.doc.board_id(i)));
            let res = ui.interact(r.intersect(area), id, Sense::click_and_drag());
            crate::help::info(&res, || {
                let on = i == self.doc.board();
                let name = self.doc.board_name(i);
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name)
            });
            self.board_picture(&p, r, i);
            let on = i == self.doc.board();
            if on {
                chosen = Some(r);
            }
            let line = if on {
                Stroke::new(2.5_f32, c.primaria)
            } else {
                Stroke::new(1. + f32::from(u8::from(res.hovered())), c.borda_forte)
            };
            p.rect_stroke(r, 0., line, egui::StrokeKind::Outside);
            let n = Rect::from_min_size(r.min + vec2(3., 3.), vec2(18., 16.));
            let fill = if on { c.primaria } else { c.painel };
            p.rect_filled(n, 5., fill);
            let ink = if on { c.sobre_primaria } else { c.tinta };
            let font = FontId::proportional(11.);
            p.text(n.center(), Align2::CENTER_CENTER, i + 1, font, ink);
            if res.dragged() {
                drag = Some((i, res.drag_delta(), res.drag_started()));
            }
            if res.clicked() {
                go = Some(i);
            }
            res.on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text(self.doc.board_name(i));
        }
        if count > 1
            && let Some((i, by, start)) = drag
        {
            if start {
                self.checkpoint();
            }
            let at = self.doc.board_at(i);
            let to = [at[0] + f64::from(by.x) / k, at[1] + f64::from(by.y) / k];
            self.doc.place_board(i, to);
        }
        if let Some(i) = go {
            self.go_board(i);
        }
        if let Some(r) = chosen.filter(|_| drag.is_none()) {
            self.side_buttons(ui, &p, r, area);
        }
    }
    /// Um + em cada lado da prancheta escolhida. A nova entra ali, do mesmo tamanho.
    fn side_buttons(&mut self, ui: &mut Ui, p: &egui::Painter, board: Rect, area: Rect) {
        let c = t(ui);
        let mut add = None;
        for (side, at, tip) in [
            (
                Side::Left,
                board.left_center() - vec2(23., 0.),
                "à esquerda",
            ),
            (
                Side::Right,
                board.right_center() + vec2(23., 0.),
                "à direita",
            ),
            (Side::Above, board.center_top() - vec2(0., 23.), "acima"),
            (Side::Below, board.center_bottom() + vec2(0., 23.), "abaixo"),
        ] {
            let r = Rect::from_center_size(at, vec2(26., 26.));
            if !area.contains_rect(r) {
                continue;
            }
            let res = ui.interact(r, ui.id().with(("nova prancheta", tip)), Sense::click());
            let tip = format!("Nova prancheta {tip}");
            crate::help::info(&res, || {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &tip)
            });
            #[cfg(test)]
            crate::ui::marca(ui, &tip, r);
            let near = res.hovered() || res.has_focus();
            let hot = motion::fade(ui.ctx(), res.id, near);
            let fill = c.elevado.lerp_to_gamma(c.primaria, hot);
            let ink = c.tinta.lerp_to_gamma(c.sobre_primaria, hot);
            p.circle(at, 12., fill, Stroke::new(1.5_f32, c.primaria));
            crate::icons::paint(p, at, 14., Icon::Plus, ink);
            if res.on_hover_text(tip).clicked() {
                add = Some(side);
            }
        }
        if let Some(side) = add {
            self.run(|a| a.new_board(side));
        }
    }
    fn board_row(&mut self, ui: &mut Ui, i: usize) {
        let count = self.doc.board_count();
        ui.push_id(self.doc.board_id(i), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                let on = i == self.doc.board();
                let label = format!("{}. {}", i + 1, self.doc.board_name(i));
                let width = ui.available_width() - 4. * 29.;
                let button = crate::ui::option(ui, label, on).truncate();
                if crate::ui::name_row(ui, width, button).clicked() {
                    self.go_board(i);
                }
                let key = vec2(26., 26.);
                if icon_tile(ui, Icon::Copy, "Duplicar", true, false, key) {
                    self.run(|a| {
                        a.checkpoint();
                        a.go_board(i);
                        let made = a.doc.copy_board(i, Side::Right, a.pages.gap)?;
                        a.go_board(made);
                        a.fit_boards();
                        Ok(())
                    });
                }
                if icon_tile(ui, Icon::ArrowUp, "Subir na lista", i > 0, false, key) {
                    self.checkpoint();
                    self.doc.shift_board(i, false);
                }
                if icon_tile(
                    ui,
                    Icon::ArrowDown,
                    "Descer na lista",
                    i + 1 < count,
                    false,
                    key,
                ) {
                    self.checkpoint();
                    self.doc.shift_board(i, true);
                }
                if icon_tile(
                    ui,
                    Icon::Delete,
                    "Excluir a prancheta e manter as peças",
                    count > 1,
                    false,
                    key,
                ) {
                    self.checkpoint();
                    let name = self.doc.board_name(i);
                    let mut left = 0;
                    self.keep_view(|a| left = a.doc.remove_board(i));
                    let kept = match left {
                        0 => String::new(),
                        1 => " e a peça ficou no lugar".into(),
                        _ => format!(" e as {left} peças ficaram no lugar"),
                    };
                    self.message = format!("{name} excluída{kept} • Ctrl+Z traz de volta");
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = App::default();
        a.desktop.home = false;
        a.doc.size = [100., 100.];
        a.pages.area = vec2(1000., 700.);
        a.doc
            .add_board(Sheet::blank([60., 140.]), "Verso".into())
            .unwrap();
        a
    }
    #[test]
    fn sending_asks_only_when_there_is_more_than_one() {
        let mut a = App::default();
        a.panel_to(Panel::Cut);
        assert!(a.panel == Panel::Cut && a.pages.asking.is_none());
        let mut a = app();
        a.panel_to(Panel::Cut);
        assert!(a.panel != Panel::Cut);
        assert_eq!(a.pages.asking, Some(Ask::Send));
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let _ = ctx.run(Default::default(), |ctx| a.render(ctx));
        a.pages.settled = true;
        a.go_board(1);
        a.panel_to(Panel::Cut);
        assert!(a.panel == Panel::Cut && a.doc.board() == 1);
        // Já no envio, ajustar a máquina não pergunta de novo.
        a.pages.asking = None;
        a.panel_to(Panel::Cut);
        assert_eq!(a.pages.asking, None);
    }
    #[test]
    fn each_side_of_the_chosen_board_adds_one() {
        use egui::{Event, Modifiers, PointerButton, RawInput};
        for size in [[780., 480.], [1366., 768.]] {
            for (tip, axis, sign) in [
                ("à esquerda", 0, -1.),
                ("à direita", 0, 1.),
                ("acima", 1, -1.),
                ("abaixo", 1, 1.),
            ] {
                let ctx = egui::Context::default();
                crate::ui::style(&ctx);
                let mut a = app();
                a.pages.map = true;
                let frame = |a: &mut App, events: Vec<Event>| {
                    let screen_rect = Some(Rect::from_min_size(Default::default(), size.into()));
                    let input = RawInput {
                        screen_rect,
                        events,
                        ..Default::default()
                    };
                    let _ = ctx.run(input, |ctx| a.render(ctx));
                };
                (0..3).for_each(|_| frame(&mut a, vec![]));
                let name = format!("Nova prancheta {tip}");
                let pos = crate::ui::marcado(&ctx, &name).expect(&name).center();
                let button = |pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                frame(&mut a, vec![Event::PointerMoved(pos)]);
                // A dica nasce em cima do ponteiro e só no quadro seguinte sai de lado.
                frame(&mut a, vec![]);
                frame(&mut a, vec![button(true)]);
                frame(&mut a, vec![button(false)]);
                assert_eq!(
                    (a.doc.board_count(), a.doc.board()),
                    (3, 2),
                    "{size:?} {tip}"
                );
                assert_eq!(a.doc.board_size(2), [100.; 2]);
                let gone = a.doc.board_at(2)[axis] - a.doc.board_at(0)[axis];
                assert!(gone * sign > 99., "{tip} {gone}");
                a.history(true);
                assert_eq!(a.doc.board_count(), 2);
            }
        }
    }
    #[test]
    fn the_view_stays_still_when_the_board_changes() {
        let mut a = app();
        a.zoom = 1.7;
        a.pan = vec2(33., -12.);
        let where_is = |a: &App, q: Pt| {
            // Ponto do mapa levado à tela pela vista atual.
            let ([w, h], fit) = a.page_fit_for_tests();
            let at = a.doc.board_at(a.doc.board());
            let k = f64::from(fit * a.zoom);
            [
                f64::from(a.pan.x) + (q[0] - at[0] - w / 2.) * k,
                f64::from(a.pan.y) + (q[1] - at[1] - h / 2.) * k,
            ]
        };
        let before = where_is(&a, [80., 50.]);
        for i in [1, 0, 1] {
            a.go_board(i);
            let now = where_is(&a, [80., 50.]);
            assert!(distance(before, now) < 0.05, "{before:?} {now:?}");
        }
        // Desfazer uma mudança da outra prancheta volta para ela.
        a.add(
            vec![Shape::new(
                "Peça",
                vec![Bounds::between([5.; 2], [9.; 2]).rect()],
                INK,
            )],
            false,
        );
        a.go_board(0);
        a.history(true);
        assert_eq!(a.doc.board(), 1);
        assert!(a.doc.shapes.is_empty());
        assert!(distance(before, where_is(&a, [80., 50.])) < 0.05);
    }
    #[test]
    fn a_new_size_keeps_the_scale_and_the_corner() {
        let mut a = app();
        let area = a.pages.area;
        a.zoom = 1.3;
        let look = |a: &App| {
            let ([w, h], fit) = a.page_fit_for_tests();
            let k = fit * a.zoom;
            [k, a.pan.x - w as f32 * k / 2., a.pan.y - h as f32 * k / 2.]
        };
        a.steady_view(area);
        let before = look(&a);
        a.checkpoint();
        a.doc.resize_board(0, [420., 300.]);
        a.steady_view(area);
        let same = |a: &App| {
            let now = look(a);
            assert!(
                before.iter().zip(now).all(|(p, q)| (p - q).abs() < 0.05),
                "{before:?} {now:?}"
            );
        };
        same(&a);
        assert_eq!(a.doc.board_at(1)[0], 480.);
        a.history(true);
        a.steady_view(area);
        same(&a);
        assert_eq!(a.doc.board_at(1)[0], 160.);
    }
    #[test]
    fn every_board_gets_its_own_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut a = app();
        a.dpi = 72;
        a.doc.rename_board(0, "Frente/costas");
        a.export_boards(dir.path(), "png")?;
        a.export_boards(dir.path(), "png")?;
        let mut names: Vec<_> = fs::read_dir(dir.path())?
            .flatten()
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), 4, "{names:?}");
        assert!(names[0].starts_with("Sem título - 01 Frente-costas"));
        let img = image::open(dir.path().join("Sem título - 02 Verso.png"))?;
        assert_eq!([img.width(), img.height()], [170, 397]);
        Ok(())
    }
}
