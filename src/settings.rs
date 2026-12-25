// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::shell::edit_sections::{amount, bar, choice, pair, push, share, title};
use crate::theme::Tema;
use crate::ui::primary;
use serde::{Deserialize, Serialize};
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub unit: Unit,
    pub default_size: Option<Pt>,
    pub default_marks: bool,
    pub constrain_media: bool,
    pub outline_only: bool,
    pub wheel_zoom: bool,
    pub default_color: Option<Color>,
    #[serde(skip)]
    pub show: bool,
    #[serde(skip)]
    enabled: bool,
    #[serde(skip)]
    last_saved: Vec<u8>,
    #[serde(skip)]
    last_check: Option<std::time::Instant>,
    pub(super) recent: Vec<PathBuf>,
    #[serde(skip)]
    previews: std::collections::BTreeMap<PathBuf, Option<egui::TextureHandle>>,
    pub profiles: std::collections::BTreeMap<String, crate::camera::Profile>,
    pub active_camera: String,
    pub machines: std::collections::BTreeMap<String, String>,
    pub library_roots: std::collections::BTreeSet<PathBuf>,
    pub favorites: std::collections::BTreeSet<PathBuf>,
    pub tags: std::collections::BTreeMap<PathBuf, String>,
    pub(super) collections: Vec<crate::workspace::LibraryCollection>,
    pub(super) library_filters: Vec<crate::workspace::LibraryFilter>,
    /// Aparência da interface. A chave `tema` das versões anteriores não vale mais:
    /// o visual é outro, e todos começam no tema de fábrica.
    pub(super) aparencia: Option<Tema>,
    /// Painéis e janelas de vidro fosco.
    pub(super) glass: Option<bool>,
    /// As posições 0 e 3 não têm mais uso.
    view: Option<[bool; 6]>,
    smart_snap: Option<bool>,
    smart_tolerance: Option<f64>,
    grid_look: Option<(u8, Color)>,
    /// Continua na mesma ferramenta depois de desenhar.
    pub(super) keep_tool: Option<bool>,
    /// Margem de impressão, grade isométrica, mira e largura da margem.
    view_extras: Option<([bool; 3], f64)>,
    /// Último modelo de máquina escolhido, usado em abas novas.
    pub(super) machine_model: Option<String>,
    /// Última máquina conectada, seguida pela opção Auto.
    pub(super) last_machine: Option<String>,
    /// O modelo foi escolhido à mão em Configuração de página.
    pub(super) fixed_machine: bool,
    pub(super) print_setup: Option<crate::printing::PrintSetup>,
    cameras: Vec<(PathBuf, [f32; 3], u8)>,
    pub(super) fill_palettes: std::collections::BTreeMap<String, Vec<Color>>,
    pub(super) recent_fills: Vec<Color>,
    pub(super) recent_fonts: Vec<String>,
    pub(super) panels: std::collections::BTreeMap<String, [f32; 4]>,
    /// Inspetor em janela solta, e a largura dele quando acoplado.
    pub(super) inspector_loose: bool,
    pub(super) inspector_width: Option<f32>,
    /// Camadas do Avançado em janela solta, e as do Desenhar sempre à vista.
    pub(crate) layers_loose: bool,
    pub(super) layers_pinned: bool,
    /// Aba Avançado ligada. Sem escolha, fica ligada.
    pub(super) studio: Option<bool>,
    /// Movimento na interface. Vazio segue o ajuste do Windows.
    animations: Option<bool>,
    #[serde(skip)]
    system_motion: std::cell::OnceCell<bool>,
    /// Largura das barras esquerda e direita.
    pub(super) rails: Option<[f32; 2]>,
    pub(super) window_size: Option<[f32; 2]>,
    pub(super) window_position: Option<[f32; 2]>,
    inspector: Option<bool>,
    pub(super) maximized: Option<bool>,
    step: Option<f64>,
    dpi: Option<u32>,
    font: Option<String>,
}
impl Settings {
    pub(super) fn animated(&self) -> bool {
        let system = || *self.system_motion.get_or_init(crate::motion::system_allows);
        self.animations.unwrap_or_else(system)
    }
    pub fn outline_defaults() -> Self {
        Self {
            outline_only: true,
            ..Default::default()
        }
    }
}
#[test]
fn camera_survives_tab_switch_and_restart() -> Result<()> {
    let mut app = App::default();
    let path = PathBuf::from("primeiro.srust");
    app.reset(Doc::default(), Some(path.clone()));
    app.zoom = 3.5;
    app.pan = Vec2::new(-401., 213.);
    app.desktop.view_turns = 3;
    app.new_tab(Doc::default(), Some("segundo.srust".into()));
    assert_eq!(app.zoom, 1.);
    assert_eq!(app.desktop.view_turns, 0);
    app.zoom = 0.5;
    app.activate(0);
    assert_eq!(app.zoom, 3.5);
    assert_eq!(app.desktop.view_turns, 3);
    app.capture_preferences();
    let settings = serde_json::from_slice(&serde_json::to_vec(&app.settings)?)?;
    let mut restored = App {
        settings,
        ..Default::default()
    };
    restored.reset(Doc::default(), Some(path));
    assert_eq!(restored.zoom, 3.5);
    assert_eq!(restored.pan, Vec2::new(-401., 213.));
    assert_eq!(restored.desktop.view_turns, 3);
    Ok(())
}
fn location() -> Result<PathBuf> {
    Ok(crate::data_dir::dir()?.join("settings.json"))
}
impl App {
    pub fn restore_preferences(&mut self) {
        if std::env::var_os("CISNEL_PREVIEW").is_some() {
            return;
        }
        let Ok(path) = location() else { return };
        if path.exists() {
            let Some(settings) = fs::read(path)
                .ok()
                .and_then(|v| serde_json::from_slice(&v).ok())
            else {
                self.error = Some("Preferências ilegíveis. Arquivo preservado.".into());
                return;
            };
            self.settings = settings;
        }
        self.settings.enabled = true;
        self.apply_preferences();
    }
    fn apply_preferences(&mut self) {
        self.settings.panels.retain(|key, _| key == "inspetor");
        if let Some(open) = self.settings.inspector {
            self.desktop.inspector = open;
        }
        if let Some(view) = self.settings.view {
            [
                _,
                self.desktop.rulers,
                self.desktop.border,
                _,
                self.grid,
                self.snap,
            ] = view;
        }
        self.desktop.tema = self.settings.aparencia.unwrap_or_default();
        self.desktop.smart = self.settings.smart_snap.unwrap_or(true);
        if let Some((parts, color)) = self.settings.grid_look {
            self.desktop.grid_parts = parts.clamp(1, 10);
            self.desktop.grid_color = color;
        }
        self.desktop.tolerance = self.settings.smart_tolerance.unwrap_or(1.5).clamp(0.1, 10.);
        if let Some(([print, isometric, crosshair], margin)) = self.settings.view_extras {
            self.desktop.print_border = print;
            self.desktop.isometric = isometric;
            self.desktop.crosshair = crosshair;
            self.desktop.print_margin = margin.clamp(0., 50.);
        }
        self.restore_machine();
        self.step = self.settings.step.unwrap_or(self.step).clamp(1., 100.);
        self.dpi = self.settings.dpi.unwrap_or(self.dpi).clamp(72, 600);
        if let Some(f) = &self.settings.font {
            self.font = f.clone()
        }
    }
    pub(super) fn restore_machine(&mut self) {
        if let Some(model) = &self.settings.machine_model
            && crate::plotter::MODELS.contains(&model.as_str())
        {
            self.fleet.setup.model.clone_from(model);
        }
    }
    pub fn save_preferences(&mut self) -> Result<()> {
        if !self.settings.enabled {
            return Ok(());
        }
        let file = location()?;
        fs::create_dir_all(file.parent().unwrap())?;
        self.capture_preferences();
        let bytes = serde_json::to_vec_pretty(&self.settings)?;
        if bytes != self.settings.last_saved {
            write_atomic(&file, &bytes)?;
            self.settings.last_saved = bytes;
        }
        Ok(())
    }
    pub(super) fn autosave_preferences(&mut self, ctx: &egui::Context) {
        if !self.settings.enabled {
            return;
        }
        let interval = std::time::Duration::from_secs(15);
        let last = self
            .settings
            .last_check
            .get_or_insert_with(std::time::Instant::now);
        if last.elapsed() >= interval {
            *last = std::time::Instant::now();
            if let Err(error) = self.save_preferences() {
                self.message = format!("Falha ao salvar preferências • {error}");
            }
        }
        ctx.request_repaint_after(interval);
    }
    pub(super) fn remember_view(&mut self) {
        // A vista da aba Avançado não é a do Desenhar.
        if self.arte.open {
            return;
        }
        let Some(path) = self.file.as_ref() else {
            return;
        };
        let views = &mut self.settings.cameras;
        views.retain(|(file, ..)| file != path);
        views.insert(
            0,
            (
                path.clone(),
                [self.zoom, self.pan.x, self.pan.y],
                self.desktop.view_turns,
            ),
        );
        views.truncate(100);
    }
    pub(super) fn restore_view(&mut self) {
        self.desktop.view_turns = 0;
        if let Some(path) = &self.file
            && let Some((_, [zoom, x, y], rotation)) =
                self.settings.cameras.iter().find(|(file, ..)| file == path)
            && (0.15..=24.).contains(zoom)
            && x.is_finite()
            && y.is_finite()
        {
            self.zoom = *zoom;
            self.pan = Vec2::new(*x, *y);
            self.desktop.view_turns = rotation % 4;
            self.pages.show_all = false;
        }
    }
    fn capture_preferences(&mut self) {
        self.remember_view();
        self.settings.inspector = Some(self.desktop.inspector);
        self.settings.aparencia = Some(self.desktop.tema);
        self.settings.view = Some([
            false,
            self.desktop.rulers,
            self.desktop.border,
            false,
            self.grid,
            self.snap,
        ]);
        self.settings.smart_snap = Some(self.desktop.smart);
        self.settings.smart_tolerance = Some(self.desktop.tolerance);
        self.settings.grid_look = Some((self.desktop.grid_parts, self.desktop.grid_color));
        self.settings.view_extras = Some((
            [
                self.desktop.print_border,
                self.desktop.isometric,
                self.desktop.crosshair,
            ],
            self.desktop.print_margin,
        ));
        self.settings.machine_model = Some(self.fleet.setup.model.clone());
        self.settings.step = Some(self.step);
        self.settings.dpi = Some(self.dpi);
        self.settings.font = Some(self.font.clone());
    }
    pub fn remember_file(&mut self, path: &std::path::Path) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
        self.settings.recent.retain(|p| p != &path);
        self.settings.previews.remove(&path);
        self.settings.recent.insert(0, path);
        self.settings.recent.truncate(12);
    }
    /// Projetos abertos há pouco, em grade. As miniaturas entram uma por quadro.
    pub(crate) fn home_recent(&mut self, ui: &mut egui::Ui) {
        const SIZE: egui::Vec2 = egui::vec2(216., 200.);
        let recent = self.settings.recent.clone();
        if recent.is_empty() {
            // Lugar reservado, para a tela não parecer incompleta na primeira vez.
            let c = theme::t(ui);
            let size = egui::vec2(ui.available_width().min(1498.), SIZE.y);
            let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let line = r.shrink(1.);
            let ring = [
                line.left_top(),
                line.right_top(),
                line.right_bottom(),
                line.left_bottom(),
                line.left_top(),
            ];
            let edge = egui::Stroke::new(1_f32, c.contorno);
            ui.painter()
                .extend(egui::Shape::dashed_line(&ring, edge, 6., 5.));
            let icon = crate::icons::Icon::Open;
            crate::icons::paint(
                ui.painter(),
                r.center() - egui::vec2(0., 22.),
                28.,
                icon,
                c.apoio,
            );
            let text = ui.painter().layout(
                "Seus projetos aparecem aqui depois do primeiro que você abrir ou salvar.".into(),
                egui::FontId::proportional(13.),
                c.apoio,
                r.width() - 24.,
            );
            let at = r.center() + egui::vec2(-text.size().x / 2., 8.);
            ui.painter().galley(at, text, c.apoio);
            return;
        }
        self.settings.previews.retain(|k, _| recent.contains(k));
        ui.spacing_mut().item_spacing = egui::vec2(12., 12.);
        let mut open = None;
        let missing = recent
            .iter()
            .find(|p| !self.settings.previews.contains_key(*p));
        if let Some(p) = missing {
            let tex = workspace::thumbnail(ui.ctx(), p).ok();
            self.settings.previews.insert(p.clone(), tex);
            ui.ctx().request_repaint();
        }
        let cols = ((ui.available_width() + 12.) / (SIZE.x + 12.))
            .floor()
            .max(1.) as usize;
        for row in recent.chunks(cols) {
            ui.horizontal(|ui| {
                for (order, p) in row.iter().enumerate() {
                    crate::motion::rise(ui, 8 + order, |ui| {
                        let (rect, response) = ui.allocate_exact_size(SIZE, egui::Sense::click());
                        let c = theme::t(ui);
                        let hot = crate::motion::fade(
                            ui.ctx(),
                            response.id.with("ponteiro"),
                            response.hovered(),
                        );
                        theme::lifted(ui, rect, hot);
                        let painter = ui.painter_at(rect);
                        let area = egui::Rect::from_min_size(
                            rect.min + egui::vec2(8., 8.),
                            egui::vec2(200., 142.),
                        );
                        if let Some(Some(tex)) = self.settings.previews.get(p) {
                            let size = tex.size_vec2();
                            let room = area.shrink(8.);
                            let fit = (room.width() / size.x).min(room.height() / size.y);
                            // A arte é papel: fundo branco em todos os temas.
                            let place = egui::Rect::from_center_size(area.center(), size * fit);
                            painter.rect_filled(area, 12., theme::CLARO.painel);
                            painter.image(
                                tex.id(),
                                place,
                                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                                egui::Color32::WHITE,
                            );
                        } else {
                            painter.text(
                                area.center(),
                                egui::Align2::CENTER_CENTER,
                                p.extension()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_uppercase(),
                                theme::titulo(16.),
                                c.apoio,
                            );
                        }
                        let name = p.file_stem().unwrap_or_default().to_string_lossy();
                        let folder = p.parent().and_then(|d| d.file_name()).unwrap_or_default();
                        let folder = folder.to_string_lossy();
                        for (up, text, font, ink) in [
                            (32., &name, theme::titulo(13.), c.tinta),
                            (15., &folder, egui::FontId::proportional(12.), c.apoio),
                        ] {
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                text.to_string(),
                                font,
                                ink,
                            );
                            job.wrap =
                                egui::text::TextWrapping::truncate_at_width(area.width() - 8.);
                            let text = painter.layout_job(job);
                            let y = rect.bottom() - up - text.size().y / 2.;
                            painter.galley(egui::pos2(area.left() + 4., y), text, ink);
                        }
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &*name)
                        });
                        response.context_menu(|ui| {
                            if ui.button("Remover dos recentes").clicked() {
                                self.settings.recent.retain(|q| q != p);
                                ui.close_menu();
                            }
                        });
                        if response.on_hover_text(p.display().to_string()).clicked() {
                            open = Some(p.clone());
                        }
                    });
                }
            });
        }
        if let Some(path) = open {
            self.run(|a| a.load_later(path, false));
        }
    }
    pub fn recent_menu(&mut self, ui: &mut egui::Ui) {
        if self.settings.recent.is_empty() {
            ui.weak("Nenhum arquivo recente");
        }
        for p in self.settings.recent.clone() {
            if ui
                .button(p.file_name().unwrap_or_default().to_string_lossy())
                .on_hover_text(p.display().to_string())
                .clicked()
            {
                ui.close_menu();
                self.run(|a| a.load_later(p, false));
                break;
            }
        }
    }
    pub fn preferences_window(&mut self, ctx: &egui::Context) {
        if let Some(maximized) = ctx.input(|i| {
            let viewport = i.viewport();
            viewport
                .maximized
                .filter(|_| viewport.minimized != Some(true))
        }) {
            self.settings.maximized = Some(maximized);
            if !maximized {
                ctx.input(|i| {
                    let viewport = i.viewport();
                    if let Some(rect) = viewport
                        .inner_rect
                        .filter(|r| r.is_finite() && r.is_positive())
                    {
                        self.settings.window_size = Some([rect.width(), rect.height()]);
                    }
                    if let Some(rect) = viewport
                        .outer_rect
                        .filter(|r| r.is_finite() && r.is_positive())
                    {
                        self.settings.window_position = Some([rect.min.x, rect.min.y]);
                    }
                });
            }
        }
        if !self.settings.show {
            return;
        }
        let mut saved = false;
        let open = crate::dialog::show(ctx, "Preferências", 430., |ui| {
            let id = ui.make_persistent_id("aba das preferências");
            let mut tab = ui.data_mut(|d| d.get_temp::<usize>(id)).unwrap_or(0);
            ui.spacing_mut().item_spacing = egui::vec2(6., 8.);
            let names = ["Geral", "Padrões", "Exibição", "Ferramentas", "Avançado"];
            let names: Vec<_> = names.into_iter().enumerate().collect();
            choice(ui, &mut tab, &names);
            ui.data_mut(|d| d.insert_temp(id, tab));
            ui.separator();
            // Mesma altura em todas as abas, para o botão de salvar não pular.
            // Em tela baixa o conteúdo rola.
            let room = (ctx.screen_rect().height() - 190.).min(330.);
            egui::ScrollArea::vertical().max_height(room).auto_shrink([false, false]).show(ui, |ui| {

                match tab {
                    0 => {
                        title(ui, "Unidade das medidas");
                        let units = [Unit::Mm, Unit::Cm, Unit::Inch].map(|u| (u, u.label()));
                        choice(ui, &mut self.settings.unit, &units);
                    }
                    1 => {
                    let mut size = self.settings.default_size.unwrap_or([304.8; 2]);
                    title(ui, "Folha dos projetos novos");
                    ui.horizontal(|ui| {
                        let cell = share(ui, 5, 30.);
                        if push(ui, "A atual", true, cell).clicked() {
                            size = self.doc.size;
                        }
                        for (name, paper) in [
                            ("A4", [210., 297.]),
                            ("Carta", [215.9, 279.4]),
                            ("12 × 12", [304.8; 2]),
                        ] {
                            if push(ui, name, true, cell).clicked() {
                                size = paper;
                            }
                        }
                        if push(ui, "Girar", true, cell).clicked() {
                            size.swap(0, 1);
                        }
                    });
                    let labels = [("L", "Largura da folha padrão"), ("A", "Altura da folha padrão")];
                    pair(ui, self.settings.unit, labels, &mut size, 10. ..=10000.);
                    self.settings.default_size = Some(size);
                    ui.check(
                        &mut self.settings.default_marks,
                        "Começar com marcas de registro",
                    );
                    if self.settings.default_marks && !self.blank_doc().marks {
                        ui.colored_label(theme::t(ui).aviso, "As marcas não cabem nesta folha.");
                    }
                    ui.check(
                        &mut self.settings.outline_only,
                        "Desenhar formas sem preenchimento",
                    );
                    ui.horizontal(|ui| {
                        ui.label("Cor inicial");
                        let mut c = self.settings.default_color.unwrap_or(self.color);
                        if ui.color_edit_button_srgb(&mut c).changed() {
                            self.settings.default_color = Some(c);
                        }
                    });
                    if bar(ui, "Restaurar padrões de desenho", true).clicked() {
                        self.settings.default_size = None;
                        self.settings.default_color = None;
                        self.settings.default_marks = false;
                        self.settings.outline_only = false;
                    }
                                    }
                    2 => {
                        title(ui, "Tema");
                        choice(ui, &mut self.desktop.tema, &theme::TEMAS);
                        let mut glass = self.settings.glass.unwrap_or(true);
                        if ui
                            .check(&mut glass, "Vidro fosco nos painéis")
                            .on_hover_text("Desligue em computadores mais lentos")
                            .changed()
                        {
                            self.settings.glass = Some(glass);
                        }
                        let mut animated = self.settings.animated();
                        if ui
                            .check(&mut animated, "Animar painéis, botões e zoom")
                            .on_hover_text("Sem escolha feita aqui, vale o ajuste de animações do Windows")
                            .changed()
                        {
                            self.settings.animations = Some(animated);
                        }
                        title(ui, "Na área de desenho");
                        egui::Grid::new("exibição").num_columns(2).min_col_width(200.).show(ui, |ui| {
                            for (i, (value, name)) in [
                                (&mut self.desktop.rulers, "Réguas"),
                                (&mut self.grid, "Grade"),
                                (&mut self.desktop.border, "Limite de corte"),
                                (&mut self.desktop.print_border, "Margem da impressora"),
                                (&mut self.desktop.crosshair, "Mira"),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                ui.check(value, name);
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                        title(ui, "Recursos");
                        let mut on = self.studio_on();
                        if ui
                            .check(&mut on, "Aba Avançado")
                            .on_hover_text("Editor de imagem em camadas. Desligado, a aba some e as camadas continuam no projeto como peças.")
                            .changed()
                        {
                            self.switch_studio(on);
                        }
                        title(ui, "Painéis");
                        ui.check(&mut self.settings.inspector_loose, "Inspetor solto");
                        if bar(ui, "Restaurar larguras", true).on_hover_text("Barras laterais e inspetor voltam à medida original").clicked() {
                            self.settings.rails = None;
                            self.reset_inspector(ctx);
                        }
                    }
                    3 => {
                        let mut keep = self.settings.keep_tool.unwrap_or(false);
                        title(ui, "Depois de desenhar");
                        let options = [(false, "Voltar para a Seleção"), (true, "Continuar desenhando")];
                        choice(ui, &mut keep, &options);
                        self.settings.keep_tool = Some(keep);
                        ui.separator();
                        ui.check(&mut self.settings.wheel_zoom, "Usar a roda para zoom")
                            .on_hover_text("Ctrl inverte o modo da roda. Shift desloca na horizontal. Arraste com o botão do meio para mover livremente.");
                        ui.check(&mut self.snap, "Prender à grade");
                        ui.check(&mut self.desktop.smart, "Encaixe entre peças");
                    }
                    _ => {
                        amount(ui, "Resolução ao exportar imagens", &mut self.dpi, 72. ..=600., "dpi", 0);
                        if bar(ui, "Limpar arquivos recentes", !self.settings.recent.is_empty()).clicked() {
                            self.settings.recent.clear()
                        }
                    }
                };
crate::theme::follow_focus(ui);
});
            ui.separator();
            if primary(ui, "Salvar preferências") {
                self.settings.enabled = true;
                self.run(App::save_preferences);
                // A janela fecha e a barra de baixo confirma.
                saved = self.error.is_none();
                if saved {
                    self.message = "Preferências salvas".into();
                }
            }
        });
        self.settings.show = open && !saved;
    }
}

#[derive(Default, Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Unit {
    #[default]
    Mm,
    Cm,
    Inch,
}
impl Unit {
    pub fn factor(self) -> f64 {
        match self {
            Self::Mm => 1.,
            Self::Cm => 10.,
            Self::Inch => 25.4,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::Inch => "pol.",
        }
    }
    pub fn format(self, v: f64) -> String {
        format!("{:.3} {}", v / self.factor(), self.label())
    }
    pub fn field(self, ui: &mut egui::Ui, label: &str, v: &mut f64, min: f64, max: f64) -> bool {
        ui.horizontal(|ui| {
            ui.label(label);
            self.edit(ui, v, min, max)
        })
        .inner
    }
    pub fn edit(self, ui: &mut egui::Ui, v: &mut f64, min: f64, max: f64) -> bool {
        let f = self.factor();
        let mut shown = *v / f;
        let changed = ui
            .add(
                egui::DragValue::new(&mut shown)
                    .range(min / f..=max / f)
                    .clamp_existing_to_range(false)
                    .speed(0.2 / f)
                    .max_decimals(4),
            )
            .changed();
        if changed {
            *v = shown * f;
        }
        changed
    }
}
impl App {
    pub(crate) fn blank_doc(&self) -> Doc {
        let mut d = Doc::default();
        if let Some(size) = self.settings.default_size
            && size.iter().all(|v| (10.0..=10000.).contains(v))
        {
            d.size = size;
        }
        d.registration_settings.four =
            self.settings.default_marks && crate::plotter::four_marks(&self.fleet.setup.model);
        d.marks = self.settings.default_marks && d.registration_valid();
        d
    }
    pub(crate) fn new_design(&mut self) {
        self.new_tab(self.blank_doc(), None);
        self.desktop.home = false;
        self.desktop.inspector = true;
        self.desktop.section = None;
        if let Some(color) = self.settings.default_color {
            self.color = color;
        }
    }
    pub(crate) fn pristine(&self) -> bool {
        self.file.is_none()
            && self.doc.shapes.is_empty()
            && self.doc == self.saved
            && self.undo.is_empty()
    }
}

#[test]
fn page_defaults_do_not_modify_existing_tabs() {
    let mut app = App::default();
    let original = app.doc.clone();
    app.settings.default_size = Some([297., 210.]);
    app.settings.default_marks = true;
    app.settings.default_color = Some([0, 1, 2]);
    app.new_design();
    assert!(app.pristine() && app.doc.marks);
    assert_eq!(app.doc.size, [297., 210.]);
    assert_eq!(app.color, [0, 1, 2]);
    app.activate(0);
    assert_eq!(app.doc, original);
    assert_eq!(Unit::Inch.format(25.4), "1.000 pol.");
    let back: Settings =
        serde_json::from_slice(&serde_json::to_vec(&app.settings).unwrap()).unwrap();
    assert_eq!(back.default_size, Some([297., 210.]));
}

#[test]
fn restore_saved_view_preferences() {
    let mut app = App::default();
    let inspector = app.desktop.inspector;
    app.settings = serde_json::from_str(r#"{"view":[false,true,false,false,true,false]}"#).unwrap();
    app.apply_preferences();
    assert!(app.desktop.rulers && app.grid);
    assert_eq!(app.desktop.inspector, inspector);
    assert_eq!(app.settings.maximized, None);
    app.desktop.inspector = !inspector;
    app.settings.maximized = Some(false);
    app.capture_preferences();
    let mut restored = App {
        settings: serde_json::from_slice(&serde_json::to_vec(&app.settings).unwrap()).unwrap(),
        ..Default::default()
    };
    restored.apply_preferences();
    assert!(restored.desktop.rulers && restored.grid);
    assert_eq!(restored.desktop.inspector, !inspector);
    assert_eq!(restored.settings.maximized, Some(false));
}

/// Preferências como a versão 0.2 gravava, com todos os campos preenchidos.
#[cfg(test)]
const LEGACY: &str = r#"{
 "unit":"Inch","default_size":[210.0,297.0],"default_marks":true,"constrain_media":true,
 "outline_only":true,"wheel_zoom":true,"default_color":[1,2,3],
 "recent":["C:/arte/a.srust","C:/arte/b.svg"],
 "profiles":{"Webcam":{"size":[640,480],"error":0.3,"matrix":[[1.0,0.0,2.0],[0.0,1.0,3.0],[0.0,0.0,1.0]],
   "distortion":[0.1,0.2,0.3,0.4,0.5],"views":7}},
 "active_camera":"Webcam","machines":{"SN1":"Mesa azul"},
 "library_roots":["C:/arte"],"favorites":["C:/arte/a.srust"],"tags":{"C:/arte/a.srust":"natal, vinil"},
 "collections":[{"root":"C:/arte","name":"Festa","files":["C:/arte/a.srust"]}],
 "library_filters":[{"root":"C:/arte","name":"Vinil","query":"v","keywords":"All","collection":"Festa",
   "file_type":"srust","branch":null,"favorites_only":true}],
 "view":[true,true,false,true,true,true],"smart_snap":false,"smart_tolerance":2.5,
 "grid_look":[3,[9,8,7]],"keep_tool":true,"view_extras":[[true,true,true],4.0],
 "machine_model":"Portrait3","last_machine":"Portrait3","fixed_machine":true,
 "print_setup":{"printer":"HP","paper":"A4","source":"Bandeja","landscape":true,"size":[297.0,210.0]},
 "cameras":[["C:/arte/a.srust",[2.0,3.0,4.0],1]],
 "fill_palettes":{"Minha":[[5,6,7]]},"recent_fills":[[8,9,10]],"recent_fonts":["Arial"],
 "panels":{"Page":[1.0,2.0,3.0,4.0]},"rails":[120.0,108.0],
 "window_size":[1200.0,700.0],"window_position":[5.0,6.0],"inspector":true,"maximized":false,
 "step":7.5,"dpi":240,"font":"Arial"}"#;
#[test]
fn old_settings_keep_every_field() -> Result<()> {
    use serde_json::Value;
    let old: Value = serde_json::from_str(LEGACY)?;
    let mut app = App {
        settings: serde_json::from_str(LEGACY)?,
        ..Default::default()
    };
    app.apply_preferences();
    assert_eq!(app.desktop.tema, Tema::Carbono);
    app.capture_preferences();
    let new = serde_json::to_value(&app.settings)?;
    for (key, value) in old.as_object().unwrap() {
        let expected = match key.as_str() {
            "view" => serde_json::json!([false, true, false, false, true, true]),
            // Cada painel antigo tinha a sua posição. O inspetor tem uma só.
            "panels" => serde_json::json!({}),
            _ => value.clone(),
        };
        assert_eq!(new[key], expected, "{key}");
    }
    let known = new.as_object().unwrap().keys();
    let added: Vec<_> = known.filter(|k| old.get(k).is_none()).collect();
    let ours = [
        "animations",
        "aparencia",
        "glass",
        "inspector_loose",
        "inspector_width",
        "layers_loose",
        "layers_pinned",
        "studio",
    ];
    assert_eq!(added, ours);
    app.desktop.tema = Tema::Pluma;
    app.capture_preferences();
    let back: Settings = serde_json::from_value(serde_json::to_value(&app.settings)?)?;
    assert_eq!(back.aparencia, Some(Tema::Pluma));
    Ok(())
}
