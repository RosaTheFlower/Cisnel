// SPDX-License-Identifier: GPL-3.0-or-later
//! Tela de Início: projetos abertos, folhas para começar e arquivos recentes.
use super::*;
use crate::icons::Icon;
use crate::shell::edit_sections::push;
use crate::theme::{self, CLARO, t};
use crate::thumbs::{self, Thumbs};
use egui::{Align, Align2, Color32, FontId, Frame, Layout, Pos2, Rect, RichText, Sense, Stroke};
use egui::{StrokeKind, Ui, Vec2, pos2, vec2};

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
    model("caneta", "Escrita com caneta", SQUARE, Panel::Paths, Some(crate::sections::FERRAMENTA)),
    model("carimbo", "Carimbo", Some([150., 100.]), Panel::Pro, None),
    model("relevo", "Relevo em papel", CARD, Panel::Utility, Some("Relevo")),
    model("foto", "Foto de uma folha", SQUARE, Panel::Image, Some(sections::FOTO)),
    model("strass", "Strass", SQUARE, Panel::Rhinestones, None),
    model("pontos", "Desenho em pontos", CARD, Panel::Image, Some(sections::TRACO)),
];
/// Desenho de cada folha: chave, medidas e o miolo de um SVG.
const DRAWINGS: &str = include_str!("formatos.txt");

#[derive(Clone, Copy, Default, PartialEq)]
enum Filter {
    #[default]
    All,
    Projects,
    Images,
    Vectors,
}
impl Filter {
    fn takes(self, path: &std::path::Path) -> bool {
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let project = output::is_project(&ext) || matches!(ext.as_str(), "studio3" | "psd" | "ora");
        let image = matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff"
        );
        match self {
            Self::All => true,
            Self::Projects => project,
            Self::Images => image,
            Self::Vectors => !project && !image,
        }
    }
}
/// O que a tela de Início lembra enquanto o programa está aberto.
#[derive(Default)]
pub(crate) struct Start {
    filter: Filter,
    text: String,
    /// Outra medida, em mm.
    custom: Option<Pt>,
    pub thumbs: Thumbs,
    /// Número da visita: as miniaturas dos projetos abertos são refeitas a cada uma.
    visit: usize,
    inside: bool,
}
/// Medidas da tela para cada largura de janela.
struct Look {
    narrow: bool,
    side: f32,
    margin: f32,
    top: f32,
    gap: f32,
}
impl Look {
    fn of(width: f32) -> Self {
        let narrow = width < 900.;
        Self {
            narrow,
            side: if narrow {
                0.
            } else if width < 1500. {
                232.
            } else {
                260.
            },
            margin: if narrow {
                20.
            } else if width < 1500. {
                28.
            } else {
                38.
            },
            top: if narrow {
                14.
            } else if width < 1500. {
                22.
            } else {
                30.
            },
            gap: if narrow {
                18.
            } else if width < 1500. {
                26.
            } else {
                38.
            },
        }
    }
}

fn drawing(key: &str) -> Option<(f32, f32, &'static str)> {
    let mut parts = DRAWINGS
        .lines()
        .find(|l| l.split('\t').next() == Some(key))?
        .split('\t')
        .skip(1);
    let mut side = || parts.next()?.parse().ok();
    let (w, h) = (side()?, side()?);
    Some((w, h, parts.next()?))
}
/// O desenho no tamanho certo para a tela. Fica guardado até a escala mudar.
fn picture(ctx: &egui::Context, key: &'static str, width: f32) -> Option<egui::TextureHandle> {
    let wide = (width * ctx.pixels_per_point()).round().max(1.) as u32;
    let id = egui::Id::new(("folha", key));
    let old: Option<(u32, egui::TextureHandle)> = ctx.data(|d| d.get_temp(id));
    if let Some((_, tex)) = old.filter(|o| o.0 == wide) {
        return Some(tex);
    }
    let (w, h, body) = drawing(key)?;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{body}</svg>"#
    );
    let tree = resvg::usvg::Tree::from_str(&svg, &Default::default()).ok()?;
    let k = wide as f32 / w;
    let mut pix = resvg::tiny_skia::Pixmap::new(wide, (h * k).round().max(1.) as u32)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut pix.as_mut(),
    );
    let size = [pix.width() as usize, pix.height() as usize];
    let img = egui::ColorImage::from_rgba_premultiplied(size, pix.data());
    let tex = ctx.load_texture(key, img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, (wide, tex.clone())));
    Some(tex)
}
/// Texto de uma linha, cortado com reticências na largura dada.
fn line_of(ui: &Ui, text: String, font: FontId, ink: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}
/// Miniatura dentro de `area`. O transparente aparece sobre cinza, para o branco não sumir.
fn thumb(ui: &Ui, area: Rect, made: Option<&thumbs::Thumb>, round: f32, kind: &str) {
    let c = t(ui);
    let p = ui.painter();
    let back = match made {
        Some(m) if m.clear => Color32::from_rgb(0x6E, 0x6E, 0x76),
        Some(_) => CLARO.painel,
        None => c.elevado,
    };
    p.rect_filled(area, round, back);
    if let Some(m) = made {
        let size = m.image.size_vec2();
        let room = area.shrink((area.height() * 0.07).max(3.));
        let fit = (room.width() / size.x).min(room.height() / size.y);
        p.image(
            m.image.id(),
            Rect::from_center_size(area.center(), size * fit),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        crate::icons::paint(p, area.center() - vec2(0., 9.), 26., Icon::Open, c.apoio);
        let at = area.center() + vec2(0., 16.);
        p.text(at, Align2::CENTER_CENTER, kind, theme::titulo(12.), c.apoio);
    }
    let edge = Stroke::new(1_f32, c.borda);
    p.rect_stroke(area, round, edge, StrokeKind::Inside);
}
/// Botão da lateral: ícone, nome e atalho.
fn side_button(ui: &mut Ui, icon: Icon, name: &str, keys: &str, main: bool) -> bool {
    let size = vec2(ui.available_width(), if main { 42. } else { 38. });
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    crate::help::info(&res, || {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)
    });
    let c = t(ui);
    let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
    let (fill, ink) = if main {
        (
            c.primaria.lerp_to_gamma(Color32::WHITE, hot * 0.12),
            c.sobre_primaria,
        )
    } else {
        (c.elevado.gamma_multiply(hot), c.tinta)
    };
    let p = ui.painter();
    p.rect_filled(r, if main { 11. } else { 9. }, fill);
    crate::icons::paint(p, r.left_center() + vec2(24., 0.), 20., icon, ink);
    let font = if main {
        theme::titulo(14.)
    } else {
        FontId::proportional(14.)
    };
    let at = r.left_center() + vec2(44., 0.);
    p.text(at, Align2::LEFT_CENTER, name, font, ink);
    let at = r.right_center() - vec2(14., 0.);
    p.text(
        at,
        Align2::RIGHT_CENTER,
        keys,
        FontId::proportional(12.),
        c.apoio,
    );
    res.clicked()
}
/// Botão com ícone da faixa de cima, em janela estreita.
fn top_button(ui: &mut Ui, icon: Icon, name: &str, main: bool) -> bool {
    let c = t(ui);
    let ink = if main { c.sobre_primaria } else { c.tinta };
    let text = ui
        .painter()
        .layout_no_wrap(name.into(), theme::titulo(13.5), ink);
    let size = vec2(text.size().x + 52., 34.);
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    crate::help::info(&res, || {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)
    });
    let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
    let (fill, edge) = if main {
        (
            c.primaria.lerp_to_gamma(Color32::WHITE, hot * 0.12),
            Stroke::NONE,
        )
    } else {
        (
            c.elevado.lerp_to_gamma(c.tinta_ativa, hot),
            Stroke::new(1_f32, c.contorno),
        )
    };
    let p = ui.painter();
    p.rect(r, 9., fill, edge, StrokeKind::Inside);
    crate::icons::paint(p, r.left_center() + vec2(22., 0.), 18., icon, ink);
    p.galley(
        pos2(r.left() + 38., r.center().y - text.size().y / 2.),
        text,
        ink,
    );
    res.clicked()
}
/// Título de uma parte da tela, com os controles dela à direita.
fn part(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 34.),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_height(34.);
            ui.label(RichText::new(name).font(theme::titulo(20.)));
            ui.with_layout(Layout::right_to_left(Align::Center), add);
        },
    );
}

impl App {
    fn open_model(&mut self, doc: Doc) {
        if self.pristine() {
            self.reset(doc, None)
        } else {
            self.new_tab(doc, None)
        }
        self.desktop.home = false;
        self.workspace.library = false;
    }
    fn start_model(&mut self, index: usize) {
        let m = &MODELS[index];
        let mut doc = self.blank_doc();
        if let Some(size) = m.size {
            doc.size = size;
            doc.marks = m.panel == Panel::Marks;
        }
        self.open_model(doc);
        self.show_panel(m.panel, m.section);
        self.message = m.name.into();
    }
    fn start_custom(&mut self, size: Pt) {
        let mut doc = self.blank_doc();
        doc.size = size;
        // Marcas que não cabem em uma folha pequena impediriam a impressão.
        doc.marks &= doc.registration_valid();
        self.open_model(doc);
        self.show_panel(Panel::Page, None);
        self.message = "Folha nova".into();
    }
    fn home_library(&mut self) {
        self.desktop.home = false;
        self.workspace.library = true;
    }
    fn home_side(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(10., 2.);
        ui.horizontal(|ui| {
            ui.add_space(4.);
            let (r, _) = ui.allocate_exact_size(vec2(38., 38.), Sense::hover());
            crate::logo::paint(ui.painter(), r);
            ui.label(RichText::new("Cisnel").font(theme::titulo(24.)));
        });
        ui.add_space(12.);
        if side_button(ui, Icon::New, "Novo projeto", "", true) {
            self.start_model(0);
        }
        ui.add_space(10.);
        if side_button(ui, Icon::Open, "Abrir arquivo…", "Ctrl+O", false) {
            self.run(App::browse);
        }
        if side_button(ui, Icon::Folder, "Biblioteca", "Ctrl+Alt+L", false) {
            self.home_library();
        }
        if side_button(ui, Icon::Undo, "Recuperar projetos…", "", false) {
            self.run(|a| a.find_recovery(true));
        }
        if side_button(ui, Icon::Convert, "Converter arquivos…", "", false) {
            self.converter.open = true;
        }
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(4.);
                let c = t(ui);
                let version = concat!("Versão ", env!("CARGO_PKG_VERSION"));
                ui.label(RichText::new(version).size(13.).color(c.apoio));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(4.);
                    if ui.link(RichText::new("Sobre").size(13.)).clicked() {
                        self.desktop.about = true;
                    }
                });
            });
        });
    }
    fn home_top(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8., 8.);
            if top_button(ui, Icon::New, "Novo projeto", true) {
                self.start_model(0);
            }
            if top_button(ui, Icon::Open, "Abrir arquivo", false) {
                self.run(App::browse);
            }
            if top_button(ui, Icon::Folder, "Biblioteca", false) {
                self.home_library();
            }
            if top_button(ui, Icon::Undo, "Recuperar", false) {
                self.run(|a| a.find_recovery(true));
            }
        });
    }
    /// Projetos que valem um cartão: um "Sem título" vazio não vale.
    fn home_open(&self) -> bool {
        self.tab_count() > 1 || !self.pristine()
    }
    fn open_projects(&mut self, ui: &mut Ui, stacked: bool) {
        const GAP: f32 = 16.;
        part(ui, "Abertos agora", |_| {});
        ui.add_space(12.);
        let count = self.tab_count();
        let room = ui.available_width();
        let cols = if stacked {
            1
        } else {
            (((room + GAP) / (340. + GAP)).floor() as usize).clamp(1, count.clamp(2, 4))
        };
        let width = (room - GAP * (cols - 1) as f32) / cols as f32;
        let tall = if room < 760. { 76. } else { 100. };
        // Lado a lado com as folhas só cabem dois. O resto está nas abas.
        let shown = if stacked {
            count.min(2)
        } else {
            count.min(cols * 2)
        };
        let first = if stacked && count > 2 {
            self.workspace.current.min(count - 2)
        } else {
            0
        };
        let mut go = None;
        ui.spacing_mut().item_spacing = vec2(GAP, 14.);
        let list: Vec<usize> = (first..first + shown).collect();
        for row in list.chunks(cols) {
            ui.horizontal(|ui| {
                for &i in row {
                    if self.open_card(ui, i, vec2(width, tall)) {
                        go = Some(i);
                    }
                }
            });
        }
        if shown < count {
            ui.label(
                RichText::new(format!("Mais {} nas abas de cima", count - shown))
                    .size(12.5)
                    .color(t(ui).apoio),
            );
        }
        if let Some(i) = go {
            self.activate(i);
            self.desktop.home = false;
        }
    }
    fn open_card(&mut self, ui: &mut Ui, index: usize, size: Vec2) -> bool {
        let (r, res) = ui.allocate_exact_size(size, Sense::click());
        let name = self.tab_title(index);
        let name = name.trim_end_matches(" *").to_owned();
        crate::help::info(&res, || {
            let label = format!("Continuar {name}");
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label)
        });
        let c = t(ui);
        let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
        theme::lifted(ui, r, hot);
        let (doc, file, dirty) = self.open_tab(index);
        let note = match (file, dirty) {
            (None, _) => "Ainda não foi salvo".to_owned(),
            (Some(_), true) => "Com mudanças para salvar".to_owned(),
            (Some(f), false) => format!("Salvo em {}", folder(f)),
        };
        let inner = r.shrink(10.);
        let area = Rect::from_min_size(inner.min, vec2(inner.height() * 1.45, inner.height()));
        let key = format!("aba {} {index}", self.start.visit);
        let made = self.start.thumbs.get(ui.ctx(), &key, || {
            let doc = doc.settled().into_owned();
            Box::new(move || thumbs::of_doc(&doc))
        });
        thumb(ui, area, made.as_ref(), 8., "");
        let go = ui
            .painter()
            .layout_no_wrap("Continuar".into(), theme::titulo(13.), c.tinta);
        let button = Rect::from_center_size(
            pos2(inner.right() - go.size().x / 2. - 16., r.center().y),
            go.size() + vec2(28., 16.),
        );
        let edge = Stroke::new(1_f32, c.contorno.lerp_to_gamma(c.primaria, hot));
        let face = c.elevado.lerp_to_gamma(c.tinta_ativa, hot);
        let p = ui.painter();
        p.rect(button, 9., face, edge, StrokeKind::Inside);
        p.galley(button.center() - go.size() / 2., go, c.tinta);
        let left = area.right() + 14.;
        let room = button.left() - 12. - left;
        for (dy, text, font, ink) in [
            (-10., name.clone(), theme::titulo(14.5), c.tinta),
            (11., note, FontId::proportional(12.5), c.apoio),
        ] {
            let text = line_of(ui, text, font, ink, room);
            let at = pos2(left, r.center().y + dy - text.size().y / 2.);
            ui.painter().galley(at, text, ink);
        }
        res.on_hover_text(name).clicked()
    }
    fn new_sheets(&mut self, ui: &mut Ui, narrow: bool) {
        let unit = self.settings.unit;
        let factor = unit.factor();
        let blank = self.blank_doc().size;
        let mut size = self.start.custom.unwrap_or(blank);
        let mut make = false;
        part(ui, "Nova folha", |ui| {
            if narrow {
                return;
            }
            ui.spacing_mut().item_spacing.x = 8.;
            let c = t(ui);
            let word = |ui: &mut Ui, s: &str| ui.label(RichText::new(s).color(c.apoio));
            make = push(ui, "Criar", true, vec2(70., 32.)).clicked();
            word(ui, unit.label());
            // Da direita para a esquerda: a altura vem primeiro.
            for (i, name) in [(1, "Altura"), (0, "Largura")] {
                let mut v = size[i] / factor;
                let field = egui::DragValue::new(&mut v)
                    .range(10. / factor..=5000. / factor)
                    .speed(0.5 / factor)
                    .custom_formatter(|v, _| short(v))
                    .custom_parser(|s| s.trim().replace(',', ".").parse().ok());
                let res = ui.add_sized(vec2(62., 32.), field).on_hover_text(name);
                if res.changed() {
                    size[i] = v * factor;
                    self.start.custom = Some(size);
                }
                if i == 1 {
                    word(ui, "×");
                }
            }
            word(ui, "Outra medida");
        });
        if make {
            return self.start_custom(size);
        }
        ui.add_space(12.);
        let room = ui.available_width();
        let gap = if room > 1300. { 18. } else { 12. };
        // As dez em uma linha, ou duas de cinco: nunca uma linha com sobra.
        let cols = if room >= 940. { 10 } else { 5 };
        let width = ((room - gap * (cols - 1) as f32) / cols as f32).floor();
        let sizes: Vec<Pt> = MODELS.iter().map(|m| m.size.unwrap_or(blank)).collect();
        let most = sizes.iter().flatten().fold(0_f64, |a, &b| a.max(b)) as f32;
        let tall = if narrow { 78. } else { 140. };
        let k = (width / most).min(tall / most);
        let high = most * k;
        ui.spacing_mut().item_spacing = vec2(gap, 14.);
        let mut chosen = None;
        for (row, line) in sizes.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                for (n, &size) in line.iter().enumerate() {
                    let i = row * cols + n;
                    let clicked =
                        motion::rise(ui, i, |ui| self.sheet_card(ui, i, size, [width, high, k]));
                    if clicked {
                        chosen = Some(i);
                    }
                }
            });
        }
        if let Some(i) = chosen {
            self.start_model(i);
        }
    }
    /// Uma folha em pé na linha de apoio, no tamanho certo perto das outras.
    fn sheet_card(&self, ui: &mut Ui, index: usize, size: Pt, [width, high, k]: [f32; 3]) -> bool {
        let m = &MODELS[index];
        let c = t(ui);
        let mut job = egui::text::LayoutJob::single_section(
            m.name.into(),
            egui::TextFormat::simple(theme::titulo(13.), c.tinta),
        );
        job.wrap.max_width = width;
        job.halign = Align::Center;
        let name = ui.painter().layout_job(job);
        let unit = self.settings.unit;
        let [w, h] = size.map(|v| short(v / unit.factor()));
        let measure = line_of(
            ui,
            format!("{w} × {h} {}", unit.label()),
            FontId::proportional(12.),
            c.apoio,
            width,
        );
        let total = high + 12. + 34. + measure.size().y + 2.;
        let (r, res) = ui.allocate_exact_size(vec2(width, total), Sense::click());
        crate::help::info(&res, || {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, m.name)
        });
        let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
        let base = r.top() + high;
        let p = ui.painter();
        let line = Stroke::new(2_f32, c.contorno.lerp_to_gamma(c.primaria, hot));
        p.line_segment(
            [pos2(r.left(), base + 1.), pos2(r.right(), base + 1.)],
            line,
        );
        let sheet = vec2(size[0] as f32 * k, size[1] as f32 * k);
        let min = pos2(r.center().x - sheet.x / 2., base - sheet.y - 4. * hot);
        let page = Rect::from_min_size(min, sheet);
        let round = egui::CornerRadius {
            nw: 3,
            ne: 3,
            ..Default::default()
        };
        p.rect_filled(page, round, CLARO.painel);
        if let Some((w, h, _)) = drawing(m.key) {
            // Uma folha padrão de outra proporção leva o desenho no canto de cima.
            let fit = (sheet.x / w).min(sheet.y / h);
            let art = vec2(w, h) * fit;
            let at = Rect::from_min_size(pos2(page.right() - art.x, page.top()), art);
            if let Some(tex) = picture(ui.ctx(), m.key, art.x) {
                let whole = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
                p.image(tex.id(), at, whole, Color32::WHITE);
            }
        }
        let edge = Stroke::new(1_f32, CLARO.contorno);
        p.rect_stroke(page, round, edge, StrokeKind::Inside);
        let at = pos2(r.center().x, base + 11.);
        let below = name.size().y;
        p.galley(at, name, c.tinta);
        let at = pos2(
            r.center().x - measure.size().x / 2.,
            base + 11. + below + 1.,
        );
        p.galley(at, measure, c.apoio);
        res.on_hover_text(format!("Começar: {}", m.name)).clicked()
    }
    fn recents(&mut self, ui: &mut Ui, narrow: bool) {
        const GAP: f32 = 16.;
        if self.settings.recent.is_empty() {
            part(ui, "Recentes", |_| {});
            ui.add_space(12.);
            return self.drop_zone(ui);
        }
        part(ui, "Recentes", |ui| {
            if narrow {
                return;
            }
            let field = egui::TextEdit::singleline(&mut self.start.text)
                .hint_text("Buscar pelo nome")
                .margin(egui::Margin::symmetric(10, 7));
            ui.add_sized(vec2(220., 32.), field);
            ui.add_space(8.);
            ui.allocate_ui_with_layout(vec2(330., 34.), Layout::top_down(Align::Min), |ui| {
                crate::shell::edit_sections::choice(
                    ui,
                    &mut self.start.filter,
                    &[
                        (Filter::All, "Todos"),
                        (Filter::Projects, "Projetos"),
                        (Filter::Images, "Imagens"),
                        (Filter::Vectors, "Vetores"),
                    ],
                );
            });
        });
        ui.add_space(12.);
        let text = crate::finder::plain(self.start.text.trim());
        let list: Vec<PathBuf> = (self.settings.recent.iter())
            .filter(|p| self.start.filter.takes(p))
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                crate::finder::plain(&name).contains(&text)
            })
            .cloned()
            .collect();
        if list.is_empty() {
            let c = t(ui);
            ui.label(RichText::new("Nenhum arquivo recente com esse nome ou tipo.").color(c.apoio));
            if push(ui, "Mostrar todos", true, vec2(130., 32.)).clicked() {
                self.start.text.clear();
                self.start.filter = Filter::All;
            }
            return;
        }
        let room = ui.available_width();
        let least = if narrow { 160. } else { 200. };
        let cols = (((room + GAP) / (least + GAP)).floor() as usize).clamp(2, 8);
        let width = ((room - GAP * (cols - 1) as f32) / cols as f32).floor();
        ui.spacing_mut().item_spacing = vec2(GAP, 18.);
        let mut open = None;
        for (n, row) in list.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                for (i, path) in row.iter().enumerate() {
                    let clicked = motion::rise(ui, 10 + n * cols + i, |ui| {
                        self.recent_card(ui, path, width)
                    });
                    if clicked {
                        open = Some(path.clone());
                    }
                }
            });
        }
        if let Some(path) = open {
            self.run(|a| {
                if !path.exists() {
                    a.settings.recent.retain(|p| p != &path);
                    anyhow::bail!("O arquivo não está mais em {}", path.display());
                }
                a.load_later(path, false)
            });
        }
    }
    fn recent_card(&mut self, ui: &mut Ui, path: &PathBuf, width: f32) -> bool {
        let high = (width * 0.68).round();
        let (r, res) = ui.allocate_exact_size(vec2(width, high + 46.), Sense::click());
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        crate::help::info(&res, || {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &*name)
        });
        let c = t(ui);
        let area = Rect::from_min_size(r.min, vec2(width, high));
        let kind = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_uppercase();
        if ui.is_rect_visible(r) {
            let made =
                (self.start.thumbs).get(ui.ctx(), &thumbs::key(path), || thumbs::job(path.clone()));
            thumb(ui, area, made.as_ref(), 12., &kind);
        }
        let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
        if hot > 0. {
            let edge = Stroke::new(2_f32, c.primaria.gamma_multiply(hot));
            ui.painter()
                .rect_stroke(area, 12., edge, StrokeKind::Inside);
        }
        let kind = line_of(ui, kind, FontId::proportional(11.5), c.apoio, width * 0.4);
        let room = width - kind.size().x - 14.;
        let name = line_of(ui, name.into_owned(), theme::titulo(13.5), c.tinta, room);
        let y = area.bottom() + 9.;
        let p = ui.painter();
        p.galley(pos2(r.left() + 3., y), name, c.tinta);
        p.galley(pos2(r.right() - 3. - kind.size().x, y + 2.), kind, c.apoio);
        let place = line_of(
            ui,
            folder(path),
            FontId::proportional(12.5),
            c.apoio,
            width - 6.,
        );
        ui.painter()
            .galley(pos2(r.left() + 3., y + 19.), place, c.apoio);
        res.context_menu(|ui| {
            if ui.button("Remover dos recentes").clicked() {
                self.settings.recent.retain(|q| q != path);
                ui.close_menu();
            }
            if ui.button("Limpar a lista").clicked() {
                self.settings.recent.clear();
                ui.close_menu();
            }
        });
        res.on_hover_text(path.display().to_string()).clicked()
    }
    /// Primeira vez: a área em que os recentes vão aparecer já serve para abrir.
    fn drop_zone(&mut self, ui: &mut Ui) {
        let c = t(ui);
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 220.), Sense::click());
        crate::help::info(&res, || {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Escolher arquivo")
        });
        let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
        let p = ui.painter();
        p.rect_filled(r, 14., c.elevado.gamma_multiply(hot * 0.7));
        let q = r.shrink(1.);
        let ring = [
            q.left_top(),
            q.right_top(),
            q.right_bottom(),
            q.left_bottom(),
            q.left_top(),
        ];
        let edge = Stroke::new(1.5_f32, c.contorno.lerp_to_gamma(c.primaria, hot));
        p.extend(egui::Shape::dashed_line(&ring, edge, 6., 5.));
        crate::icons::paint(p, r.center() - vec2(0., 44.), 28., Icon::Open, c.tinta);
        for (dy, text, font, ink) in [
            (
                -8.,
                "Solte um arquivo aqui para abrir",
                theme::titulo(16.),
                c.tinta,
            ),
            (
                18.,
                "Projetos do Cisnel, imagens, SVG, PDF, DXF e PSD",
                FontId::proportional(13.5),
                c.apoio,
            ),
            (
                48.,
                "ou clique para escolher",
                FontId::proportional(13.5),
                c.apoio,
            ),
        ] {
            let at = r.center() + vec2(0., dy);
            p.text(at, Align2::CENTER_CENTER, text, font, ink);
        }
        if res.clicked() {
            self.run(App::browse);
        }
    }
    /// Refaz as miniaturas dos projetos abertos a cada visita.
    pub(crate) fn home_visit(&mut self) {
        let here = self.desktop.home;
        if here && !self.start.inside {
            self.start.visit += 1;
            let now = format!("aba {} ", self.start.visit);
            self.start
                .thumbs
                .keep(|k| k.starts_with(&now) || !k.starts_with("aba "));
        }
        self.start.inside = here;
    }
    pub fn welcome(&mut self, ctx: &egui::Context) {
        let look = Look::of(ctx.screen_rect().width());
        if !look.narrow {
            egui::SidePanel::left("inicio")
                .exact_width(look.side)
                .resizable(false)
                .frame(
                    Frame::new()
                        .fill(theme::faixa())
                        .inner_margin(egui::Margin::symmetric(16, 18)),
                )
                .show(ctx, |ui| self.home_side(ui));
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::area()))
            .show(ctx, |ui| {
                motion::appear(ui);
                egui::ScrollArea::vertical()
                    .id_salt("inicio")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(egui::Margin::symmetric(
                                look.margin as i8,
                                look.top as i8,
                            ))
                            .show(ui, |ui| self.home_body(ui, &look));
                        crate::theme::follow_focus(ui);
                    });
            });
    }
    fn home_body(&mut self, ui: &mut Ui, look: &Look) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if look.narrow {
            self.home_top(ui);
            ui.add_space(look.gap);
        }
        let open = self.home_open();
        let room = ui.available_width();
        if open && room >= 1900. {
            // Em tela larga, os abertos ficam ao lado das folhas.
            ui.horizontal_top(|ui| {
                ui.allocate_ui(vec2(540., 10.), |ui| {
                    ui.set_width(540.);
                    ui.vertical(|ui| self.open_projects(ui, true));
                });
                ui.add_space(40.);
                ui.vertical(|ui| self.new_sheets(ui, false));
            });
        } else {
            if open {
                ui.vertical(|ui| self.open_projects(ui, false));
                ui.add_space(look.gap);
            }
            ui.vertical(|ui| self.new_sheets(ui, look.narrow));
        }
        ui.add_space(look.gap);
        ui.vertical(|ui| self.recents(ui, look.narrow));
        ui.add_space(10.);
    }
}
fn folder(path: &std::path::Path) -> String {
    path.parent()
        .and_then(|d| d.file_name())
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
/// Uma casa decimal, com vírgula e sem zero à toa.
fn short(v: f64) -> String {
    format!("{v:.1}").trim_end_matches(".0").replace('.', ",")
}
#[test]
fn every_sheet_has_its_drawing() {
    let ctx = egui::Context::default();
    for Model { key, size, .. } in &MODELS {
        let (w, h, _) = drawing(key).expect(key);
        let [a, b] = size.unwrap_or([304.8; 2]);
        // O desenho tem a proporção da folha.
        assert!((f64::from(w / h) - a / b).abs() < 0.02, "{key}");
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let tex = picture(ctx, key, 80.).expect(key);
            assert_eq!(tex.size()[0], 80);
        });
    }
    assert_eq!(DRAWINGS.lines().count(), MODELS.len());
}
#[test]
fn tabs_stay_on_the_start_screen_and_lead_back() {
    let mut app = App::default();
    app.doc
        .shapes
        .push(Shape::new("Linha", vec![vec![[0., 0.], [1., 1.]]], INK));
    app.start_custom([120., 80.]);
    assert_eq!((app.tab_count(), app.doc.size), (2, [120., 80.]));
    app.desktop.home = true;
    let ctx = egui::Context::default();
    crate::ui::style(&ctx);
    let mut time = 0.;
    let mut frame = |app: &mut App, events: Vec<egui::Event>| {
        time += 0.5;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366., 768.))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.render(ctx));
    };
    for _ in 0..3 {
        frame(&mut app, vec![]);
    }
    // O botão de aba nova só existe junto das abas.
    let plus = crate::ui::marcado(&ctx, "aba.nova").expect("as abas sumiram no Início");
    let at = pos2(
        crate::ui::marcado(&ctx, "aba 0").unwrap().center().x,
        plus.center().y,
    );
    for pressed in [true, false] {
        frame(
            &mut app,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(!app.desktop.home, "a aba leva de volta ao desenho");
    assert_eq!(app.workspace.current, 0);
}
#[test]
fn recents_are_sorted_by_kind() {
    let takes = |f: Filter, name: &str| f.takes(std::path::Path::new(name));
    assert!(takes(Filter::Projects, "a.cisnel") && takes(Filter::Projects, "a.PSD"));
    assert!(takes(Filter::Images, "a.PNG") && !takes(Filter::Images, "a.svg"));
    assert!(takes(Filter::Vectors, "a.pdf") && !takes(Filter::Vectors, "a.jpg"));
    assert_eq!((short(30.48), short(21.)), ("30,5".into(), "21".into()));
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
