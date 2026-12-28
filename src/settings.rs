// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::icons::Icon;
use crate::shell::edit_sections::{amount, bar, choice, pair, push, share, title};
use crate::theme::{Tema, t};
use egui::{Rect, Sense, Ui, vec2};
use serde::{Deserialize, Serialize};
/// Tecla que soma peças à seleção.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) enum PickWith {
    #[default]
    Both,
    Shift,
    Ctrl,
}
/// Tecla que deixa uma cópia no lugar ao arrastar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) enum CopyWith {
    #[default]
    Alt,
    Ctrl,
    Nothing,
}
impl Settings {
    /// Com estas teclas, clicar soma à seleção em vez de trocar.
    pub(crate) fn picks(&self, m: egui::Modifiers) -> bool {
        let ctrl = m.ctrl || m.command;
        match self.pick_with {
            PickWith::Both => m.shift || ctrl,
            PickWith::Shift => m.shift,
            PickWith::Ctrl => ctrl,
        }
    }
    pub(crate) fn copies(&self, m: egui::Modifiers) -> bool {
        match self.copy_with {
            CopyWith::Alt => m.alt,
            CopyWith::Ctrl => m.ctrl || m.command,
            CopyWith::Nothing => false,
        }
    }
    /// A tecla que sobra solta a peça do ímã durante o arraste.
    pub(crate) fn loose(&self, m: egui::Modifiers) -> bool {
        match self.copy_with {
            CopyWith::Alt => m.ctrl || m.command,
            _ => m.alt,
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub unit: Unit,
    pub default_size: Option<Pt>,
    pub default_marks: bool,
    pub constrain_media: bool,
    pub outline_only: bool,
    pub wheel_zoom: bool,
    /// Medidas do Verificador de Corte.
    pub cut_limits: crate::cut_check::Limits,
    pub default_color: Option<Color>,
    #[serde(skip)]
    pub show: bool,
    #[serde(skip)]
    enabled: bool,
    #[serde(skip)]
    last_saved: Vec<u8>,
    #[serde(skip)]
    last_check: Option<std::time::Instant>,
    /// Teclas trocadas pela pessoa.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) keys: crate::keys::Chosen,
    /// Comando que espera a nova tecla.
    #[serde(skip)]
    waiting: Option<String>,
    #[serde(skip)]
    key_note: String,
    #[serde(skip)]
    key_search: String,
    #[serde(skip)]
    pub(crate) tab: usize,
    /// Imagens na prévia do Enviar e a força delas.
    send_images: Option<(bool, f64)>,
    pub(super) recent: Vec<PathBuf>,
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
    /// Teclas do mouse sobre as peças.
    pub(crate) pick_with: PickWith,
    pub(crate) copy_with: CopyWith,
    /// Alvo do ponto central à vista na seleção e no Transformar.
    pub(crate) show_pivot: bool,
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
    /// Procurar versão nova ao abrir o programa.
    pub(crate) updates: Option<bool>,
    /// Projetos com o ícone do Cisnel e abertos por ele com dois cliques. Sem escolha, sim.
    pub(crate) open_projects: Option<bool>,
    /// Marcas de registro com qualquer medida, mesmo que a máquina não leia.
    pub(crate) free_marks: bool,
    /// Última sangria usada, para os projetos novos.
    pub(crate) bleed_keep: crate::model::Bleed,
    pub(super) panels: std::collections::BTreeMap<String, [f32; 4]>,
    /// Inspetor em janela solta, e a largura dele quando acoplado.
    pub(super) inspector_loose: bool,
    /// A janela solta gruda de leve nas bordas. Sem escolha, gruda.
    pub(crate) panel_magnet: Option<bool>,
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
/// Posição da página de atalhos nas Preferências.
pub(crate) const ATALHOS: usize = 6;
const PAGES: [(Icon, &str); 8] = [
    (Icon::Settings, "Geral"),
    (Icon::New, "Folha nova"),
    (Icon::Theme, "Aparência"),
    (Icon::Guides, "Área de desenho"),
    (Icon::Select, "Mouse e ferramentas"),
    (Icon::Cut, "Enviar"),
    (Icon::Keyboard, "Atalhos"),
    (Icon::Brush, "Avançado"),
];
impl Settings {
    /// Recebe a tecla que a pessoa apertou na página de atalhos.
    pub(crate) fn catch_key(&mut self, events: &mut Vec<egui::Event>) -> bool {
        use crate::keys::{Chord, assign};
        if !self.show {
            self.waiting = None;
        }
        let Some(id) = self.waiting.clone() else {
            return false;
        };
        let pressed = events.iter().find_map(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                repeat: false,
                ..
            } => Some(Chord::new(*modifiers, *key)),
            // O sistema troca estes atalhos por eventos próprios.
            egui::Event::Copy => Some(Chord::new(egui::Modifiers::CTRL, egui::Key::C)),
            egui::Event::Cut => Some(Chord::new(egui::Modifiers::CTRL, egui::Key::X)),
            egui::Event::Paste(_) => Some(Chord::new(egui::Modifiers::CTRL, egui::Key::V)),
            _ => None,
        });
        events.retain(|e| {
            !matches!(
                e,
                egui::Event::Key { .. }
                    | egui::Event::Text(_)
                    | egui::Event::Copy
                    | egui::Event::Cut
                    | egui::Event::Paste(_)
            )
        });
        let Some(chord) = pressed else {
            return true;
        };
        self.key_note.clear();
        if chord.key == egui::Key::Escape {
            self.waiting = None;
        } else if chord.key == egui::Key::Backspace {
            assign(&mut self.keys, &id, None);
            self.waiting = None;
        } else if !chord.free() {
            self.key_note = format!("{} já tem uso fixo. Escolha outra.", chord.name());
        } else {
            if let Some(lost) = assign(&mut self.keys, &id, Some(chord)) {
                self.key_note = format!("{} saiu de “{lost}”, que ficou sem tecla.", chord.name());
            }
            self.waiting = None;
        }
        true
    }
    pub(super) fn animated(&self) -> bool {
        let system = || *self.system_motion.get_or_init(crate::motion::system_allows);
        self.animations.unwrap_or_else(system)
    }
    /// Sem escolha feita, o programa procura versões novas.
    pub(crate) fn seeks(&self) -> bool {
        self.updates.unwrap_or(true)
    }
    pub(crate) fn opens_projects(&self) -> bool {
        self.open_projects.unwrap_or(true)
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
        if let Some((on, force)) = self.settings.send_images {
            self.stage.images = on;
            self.stage.opacity = force.clamp(5., 100.);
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
        self.settings.send_images = Some((self.stage.images, self.stage.opacity));
        self.settings.machine_model = Some(self.fleet.setup.model.clone());
        self.settings.step = Some(self.step);
        self.settings.dpi = Some(self.dpi);
        self.settings.font = Some(self.font.clone());
    }
    pub fn remember_file(&mut self, path: &std::path::Path) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
        self.settings.recent.retain(|p| p != &path);
        self.settings.recent.insert(0, path);
        self.settings.recent.truncate(24);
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
        let screen = ctx.screen_rect().size();
        let size = vec2(
            (screen.x - 60.).min(860.),
            (screen.y - 130.).clamp(240., 600.),
        );
        let open = crate::dialog::show(ctx, "Preferências", size.x, |ui| {
            let (all, _) = ui.allocate_exact_size(size, Sense::hover());
            // Em janela estreita, o menu fica só com os desenhos.
            let narrow = size.x < 640.;
            let side = if narrow { 48. } else { 204. };
            let menu = Rect::from_min_size(all.min, vec2(side, size.y));
            let page = Rect::from_min_max(all.min + vec2(side + 18., 0.), all.max);
            let mut left = ui.new_child(egui::UiBuilder::new().max_rect(menu).id_salt("menu"));
            self.preference_menu(&mut left, narrow);
            ui.painter().vline(
                menu.right() + 8.,
                all.y_range(),
                egui::Stroke::new(1_f32, t(ui).borda),
            );
            let mut right = ui.new_child(egui::UiBuilder::new().max_rect(page).id_salt("página"));
            right.set_clip_rect(page.expand(2.).intersect(ui.clip_rect()));
            right.spacing_mut().item_spacing = vec2(6., 8.);
            let tab = self.settings.tab.min(PAGES.len() - 1);
            if tab == ATALHOS {
                return self.shortcut_page(&mut right);
            }
            egui::ScrollArea::vertical()
                .id_salt(tab)
                .auto_shrink([false, false])
                .show(&mut right, |ui| {
                    ui.set_width(ui.available_width() - 10.);
                    self.preference_page(ui, ctx, tab);
                    crate::theme::follow_focus(ui);
                });
        });
        if self.settings.show && !open {
            // Nada para confirmar: o que mudou já vale, e aqui vai para o disco.
            self.run(App::save_preferences);
        }
        self.settings.show = open;
    }
    fn preference_menu(&mut self, ui: &mut Ui, narrow: bool) {
        ui.spacing_mut().item_spacing.y = 3.;
        for (i, (icon, name)) in PAGES.into_iter().enumerate() {
            let on = self.settings.tab == i;
            let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
            #[cfg(test)]
            crate::ui::marca(ui, &format!("preferências {name}"), r);
            crate::help::info(&res, || {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name)
            });
            let ink = theme::face(ui, r, on, res.hovered() || res.has_focus(), true);
            let p = ui.painter();
            let at = if narrow {
                r.center()
            } else {
                r.left_center() + vec2(20., 0.)
            };
            crate::icons::paint(p, at, 19., icon, ink);
            if !narrow {
                let font = if on {
                    theme::titulo(13.5)
                } else {
                    egui::FontId::proportional(13.5)
                };
                let at = r.left_center() + vec2(40., 0.);
                p.text(at, egui::Align2::LEFT_CENTER, name, font, ink);
            }
            let res = if narrow { res.on_hover_text(name) } else { res };
            if res.clicked() {
                self.settings.tab = i;
                self.settings.waiting = None;
                self.settings.key_note.clear();
            }
        }
    }
    fn preference_page(&mut self, ui: &mut Ui, ctx: &egui::Context, tab: usize) {
        ui.label(egui::RichText::new(PAGES[tab].1).font(theme::titulo(18.)));
        ui.add_space(2.);
        match tab {
            0 => {
                title(ui, "Unidade das medidas");
                let units = [Unit::Mm, Unit::Cm, Unit::Inch].map(|u| (u, u.label()));
                choice(ui, &mut self.settings.unit, &units);
                title(ui, "Exportar");
                amount(
                    ui,
                    "Resolução das imagens",
                    &mut self.dpi,
                    72. ..=600.,
                    "dpi",
                    0,
                );
                self.project_settings(ui);
                self.update_settings(ui);
                title(ui, "Arquivos recentes");
                let some = !self.settings.recent.is_empty();
                if bar(ui, "Limpar arquivos recentes", some).clicked() {
                    self.settings.recent.clear()
                }
            }
            1 => self.sheet_page(ui),
            2 => {
                title(ui, "Tema");
                choice(ui, &mut self.desktop.tema, &theme::TEMAS);
                title(ui, "Efeitos");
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
                title(ui, "Painéis");
                ui.check(&mut self.settings.inspector_loose, "Inspetor solto");
                let mut magnet = self.settings.panel_magnet.unwrap_or(true);
                if ui
                    .check(&mut magnet, "Janelas soltas grudam na borda")
                    .on_hover_text("Perto de um lado ou de um canto, a janela encaixa sozinha")
                    .changed()
                {
                    self.settings.panel_magnet = Some(magnet);
                }
                ui.check(&mut self.settings.layers_pinned, "Camadas sempre à vista");
                if bar(ui, "Restaurar larguras", true)
                    .on_hover_text("Barras laterais e inspetor voltam à medida original")
                    .clicked()
                {
                    self.settings.rails = None;
                    self.reset_inspector(ctx);
                }
            }
            3 => {
                title(ui, "O que aparece");
                for (value, name) in [
                    (&mut self.desktop.rulers, "Réguas"),
                    (&mut self.grid, "Grade"),
                    (&mut self.desktop.isometric, "Grade isométrica"),
                    (&mut self.desktop.border, "Limite de corte"),
                    (&mut self.desktop.print_border, "Margem da impressora"),
                    (&mut self.desktop.crosshair, "Mira"),
                ] {
                    ui.check(value, name);
                }
                title(ui, "Grade");
                amount(
                    ui,
                    "Distância entre as linhas",
                    &mut self.step,
                    1. ..=100.,
                    "mm",
                    1,
                );
                ui.horizontal(|ui| {
                    ui.label("Cor da grade");
                    crate::shell::color_picker::button(ui, &mut self.desktop.grid_color);
                });
            }
            4 => {
                let mut keep = self.settings.keep_tool.unwrap_or(false);
                title(ui, "Depois de desenhar");
                let options = [
                    (false, "Voltar para a Seleção"),
                    (true, "Continuar desenhando"),
                ];
                if choice(ui, &mut keep, &options) {
                    self.settings.keep_tool = Some(keep);
                }
                title(ui, "Somar peças à seleção com");
                choice(
                    ui,
                    &mut self.settings.pick_with,
                    &[
                        (PickWith::Both, "Shift ou Ctrl"),
                        (PickWith::Shift, "Só Shift"),
                        (PickWith::Ctrl, "Só Ctrl"),
                    ],
                );
                title(ui, "Duplicar ao arrastar com");
                choice(
                    ui,
                    &mut self.settings.copy_with,
                    &[
                        (CopyWith::Alt, "Alt"),
                        (CopyWith::Ctrl, "Ctrl"),
                        (CopyWith::Nothing, "Nenhuma"),
                    ],
                );
                let free = if self.settings.copy_with == CopyWith::Alt {
                    "Ctrl"
                } else {
                    "Alt"
                };
                crate::ui::note(
                    ui,
                    &format!(
                        "Durante o arraste, {free} solta a peça do ímã e Shift prende em uma direção."
                    ),
                );
                title(ui, "Roda do mouse");
                ui.check(&mut self.settings.wheel_zoom, "Usar a roda para zoom")
                    .on_hover_text("Ctrl inverte o modo da roda. Shift desloca na horizontal. Arraste com o botão do meio para mover livremente.");
                title(ui, "Ímã");
                ui.check(&mut self.snap, "Prender à grade");
                ui.check(&mut self.desktop.smart, "Encaixe entre peças");
                ui.add_enabled_ui(self.desktop.smart, |ui| {
                    let near = &mut self.desktop.tolerance;
                    amount(ui, "Distância do encaixe", near, 0.1..=10., "mm", 1);
                });
            }
            5 => {
                title(ui, "Prévia do corte");
                ui.check(&mut self.stage.images, "Mostrar imagens");
                let force = &mut self.stage.opacity;
                amount(ui, "Força das imagens", force, 5. ..=100., "%", 0);
                title(ui, "Verificador de Corte");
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
            }
            _ => {
                let mut on = self.studio_on();
                if ui.check(&mut on, "Aba Avançado").changed() {
                    self.switch_studio(on);
                }
                crate::ui::note(
                    ui,
                    "Editor de imagem em camadas. Desligado, a aba some e as camadas continuam no projeto como peças.",
                );
                title(ui, "Janelas");
                ui.check(&mut self.settings.layers_loose, "Camadas em janela solta");
            }
        }
    }
    fn sheet_page(&mut self, ui: &mut Ui) {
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
        let labels = [
            ("L", "Largura da folha padrão"),
            ("A", "Altura da folha padrão"),
        ];
        pair(ui, self.settings.unit, labels, &mut size, 10. ..=10000.);
        self.settings.default_size = Some(size);
        ui.check(
            &mut self.settings.default_marks,
            "Começar com marcas de registro",
        );
        if self.settings.default_marks && !self.blank_doc().marks {
            ui.colored_label(t(ui).aviso, "As marcas não cabem nesta folha.");
        }
        title(ui, "Formas novas");
        ui.check(
            &mut self.settings.outline_only,
            "Desenhar formas sem preenchimento",
        );
        ui.horizontal(|ui| {
            ui.label("Cor inicial");
            let mut c = self.settings.default_color.unwrap_or(self.color);
            if crate::shell::color_picker::button(ui, &mut c).changed() {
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
    fn shortcut_page(&mut self, ui: &mut Ui) {
        let set = &mut self.settings;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Atalhos").font(theme::titulo(18.)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let some = !set.keys.is_empty();
                if push(ui, "Restaurar todos", some, vec2(120., 28.)).clicked() {
                    set.keys.clear();
                    set.waiting = None;
                    set.key_note.clear();
                }
                let room = (ui.available_width() - 12.).clamp(90., 230.);
                ui.add_sized(
                    vec2(room, 28.),
                    egui::TextEdit::singleline(&mut set.key_search)
                        .hint_text("Buscar comando ou tecla")
                        .vertical_align(egui::Align::Center),
                );
            });
        });
        let c = t(ui);
        let hint = if set.waiting.is_some() {
            "Aperte a nova combinação. Esc cancela e Backspace deixa sem tecla."
        } else if set.key_note.is_empty() {
            "Clique em uma tecla para trocar."
        } else {
            &set.key_note
        };
        ui.label(egui::RichText::new(hint).size(12.).color(c.apoio));
        let wanted = crate::finder::plain(set.key_search.trim());
        let chosen = set.keys.clone();
        let mut group = "";
        egui::ScrollArea::vertical()
            .id_salt("atalhos")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 10.);
                ui.spacing_mut().item_spacing.y = 2.;
                for row in crate::keys::rows() {
                    let shown = row.shown(&chosen);
                    let hay = crate::finder::plain(&format!("{} {} {shown}", row.group, row.name));
                    if !hay.contains(&wanted) {
                        continue;
                    }
                    if group != row.group {
                        group = row.group;
                        ui.add_space(8.);
                        title(ui, group);
                    }
                    let id = row.id();
                    let mine = chosen.contains_key(&id);
                    ui.push_id(&id, |ui| {
                        ui.horizontal(|ui| {
                            ui.set_height(30.);
                            let wide = ui.available_width();
                            let key = 190_f32.min(wide * 0.45);
                            let (r, _) =
                                ui.allocate_exact_size(vec2(wide - key - 42., 30.), Sense::hover());
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                row.name.into(),
                                egui::FontId::proportional(13.),
                                c.tinta,
                            );
                            job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
                            let galley = ui.painter().layout_job(job);
                            let at = r.left_center() - vec2(0., galley.size().y / 2.);
                            ui.painter().galley(at, galley, c.tinta);
                            if row.chord.is_none() {
                                let text = egui::RichText::new(shown).size(12.).color(c.apoio);
                                ui.add(egui::Label::new(text).truncate());
                                return;
                            }
                            let wait = set.waiting.as_ref() == Some(&id);
                            let label = match &shown {
                                _ if wait => "Aperte a tecla…",
                                s if s.is_empty() => "Sem tecla",
                                s => s,
                            };
                            let button = crate::ui::option(ui, label, wait || mine);
                            let res = ui.add_sized(vec2(key, 28.), button);
                            #[cfg(test)]
                            crate::ui::marca(ui, &format!("tecla {id}"), res.rect);
                            if res.clicked() {
                                set.waiting = (!wait).then(|| id.clone());
                                set.key_note.clear();
                            }
                            if mine {
                                let size = vec2(28., 28.);
                                let tip = format!("Voltar para {}", row.usual);
                                let icon = Icon::Undo;
                                if crate::shell::edit_sections::icon_tile(
                                    ui, icon, &tip, true, false, size,
                                ) {
                                    let lost = crate::keys::assign(&mut set.keys, &id, row.chord);
                                    set.key_note = lost.map_or_else(String::new, |l| {
                                        format!("“{l}” ficou sem tecla.")
                                    });
                                }
                            }
                        });
                    });
                }
                crate::theme::follow_focus(ui);
            });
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
        let row = ui.horizontal(|ui| {
            ui.label(label);
            self.edit(ui, v, min, max)
        });
        crate::help::spot(ui, row.response.rect, label);
        row.inner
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
        d.bleed_keep = self.settings.bleed_keep.safe();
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

#[test]
fn a_key_is_changed_by_pressing_it() -> Result<()> {
    use egui::{Event, Key, Modifiers, PointerButton, RawInput};
    for size in [vec2(780., 480.), vec2(1366., 768.)] {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let mut app = App::default();
        app.new_design();
        app.settings.show = true;
        app.settings.tab = ATALHOS;
        app.settings.key_search = "retangulo".into();
        let frame = |app: &mut App, events: Vec<Event>| {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Default::default(), size)),
                events,
                ..Default::default()
            };
            app.filter_input(&ctx, &mut input);
            let _ = ctx.run(input, |ctx| app.render(ctx));
        };
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        for _ in 0..4 {
            frame(&mut app, vec![]);
        }
        let place = |name: &str| crate::ui::marcado(&ctx, name).with_context(|| name.to_owned());
        let pos = place("tecla desenhar/Retângulo")?.center();
        for pressed in [true, false] {
            frame(&mut app, vec![Event::PointerMoved(pos)]);
            frame(
                &mut app,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        assert!(app.settings.waiting.is_some());
        frame(&mut app, vec![key(Key::Q, Modifiers::NONE)]);
        assert!(app.settings.waiting.is_none());
        assert_eq!(app.settings.keys["desenhar/Retângulo"], "Q");
        app.settings.show = false;
        frame(&mut app, vec![]);
        frame(&mut app, vec![key(Key::R, Modifiers::NONE)]);
        assert!(app.tool == Tool::Select);
        frame(&mut app, vec![key(Key::Q, Modifiers::NONE)]);
        assert!(app.tool == Tool::Rect);
        let saved = serde_json::to_vec(&app.settings)?;
        let back: Settings = serde_json::from_slice(&saved)?;
        assert_eq!(back.keys, app.settings.keys);
    }
    Ok(())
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
        "bleed_keep",
        "copy_with",
        "cut_limits",
        "free_marks",
        "glass",
        "inspector_loose",
        "inspector_width",
        "layers_loose",
        "layers_pinned",
        "open_projects",
        "panel_magnet",
        "pick_with",
        "send_images",
        "show_pivot",
        "studio",
        "updates",
    ];
    assert_eq!(added, ours);
    app.desktop.tema = Tema::Pluma;
    app.capture_preferences();
    let back: Settings = serde_json::from_value(serde_json::to_value(&app.settings)?)?;
    assert_eq!(back.aparencia, Some(Tema::Pluma));
    Ok(())
}
