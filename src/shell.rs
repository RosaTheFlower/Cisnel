// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
#[path = "color_picker.rs"]
pub(crate) mod color_picker;
#[path = "color_strip.rs"]
mod color_strip;
#[path = "command_bar.rs"]
pub(crate) mod command_bar;
#[path = "edit_sections.rs"]
pub(crate) mod edit_sections;
#[path = "effects_panel.rs"]
pub(crate) mod effects_panel;
#[path = "figures_panel.rs"]
pub(crate) mod figures_panel;
#[path = "fill_panel.rs"]
mod fill_panel;
#[path = "inspector.rs"]
pub(crate) mod inspector;
#[path = "nodes_panel.rs"]
pub(crate) mod nodes_panel;
#[path = "page_controls.rs"]
mod page_controls;
#[path = "paper_panel.rs"]
mod paper_panel;
#[path = "section_index.rs"]
mod section_index;
#[path = "utilities.rs"]
pub(crate) mod utilities;
use crate::icons::Icon;
use crate::sections::{GROUPS, SECTIONS};
use crate::theme::{self, t};
use crate::ui::{heading, note, rgb};
use egui::{Align, Button, Color32, Frame, Layout, Margin, RichText, Stroke, Ui, vec2};
pub struct Desktop {
    /// Chave da seção dentro do painel. Nunca o rótulo.
    pub section: Option<&'static str>,
    pub expanded_send: bool,
    pub inspector: bool,
    pub home: bool,
    pub send_standard: bool,
    pub tema: theme::Tema,
    pub rulers: bool,
    pub border: bool,
    pub reveal: u8,
    pub view_turns: u8,
    pub line_color: Color,
    /// Novas formas cheias nascem sem contorno.
    pub line_off: bool,
    pub line_pt: f32,
    /// Tracejado das próximas formas, em mm. Vazio é a linha contínua.
    pub line_dash: Vec<f32>,
    pub paper: Color,
    /// Janelas Primeiros passos e Sobre.
    pub help: bool,
    pub about: bool,
    /// Janela com a lista de atalhos.
    pub keys: bool,
    /// Lista de passos aberta embaixo do botão dela.
    pub history: bool,
    /// Encaixe em bordas e centros das outras peças e da página.
    pub smart: bool,
    /// Distância em mm em que o encaixe inteligente age.
    pub tolerance: f64,
    pub print_border: bool,
    pub print_margin: f64,
    pub isometric: bool,
    /// Divisões dentro de cada quadro da grade e sua cor.
    pub grid_parts: u8,
    pub grid_color: Color,
    pub crosshair: bool,
}
impl Default for Desktop {
    fn default() -> Self {
        Self {
            section: None,
            expanded_send: false,
            inspector: false,
            home: false,
            send_standard: false,
            tema: theme::Tema::default(),
            rulers: false,
            border: true,
            reveal: 0,
            view_turns: 0,
            line_color: [200, 30, 60],
            line_off: false,
            line_pt: 0.,
            line_dash: vec![],
            paper: [255; 3],
            help: false,
            about: false,
            keys: false,
            history: false,
            smart: true,
            tolerance: 1.5,
            print_border: false,
            print_margin: 6.35,
            isometric: false,
            grid_parts: 4,
            grid_color: [90, 96, 102],
            crosshair: false,
        }
    }
}
/// Espaçamento dos painéis. As cores vêm do tema.
pub fn chrome(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = vec2(5., 5.);
    ui.spacing_mut().button_padding = vec2(6., 3.);
    ui.spacing_mut().interact_size.y = 23.;
}
/// Menu com a medida de linha comum a todos os níveis.
pub(crate) fn submenu(ui: &mut Ui, name: &str, build: impl FnOnce(&mut Ui)) {
    let menu = ui.menu_button(name, |ui| {
        ui.set_min_width(200.);
        ui.spacing_mut().item_spacing.y = 2.;
        ui.spacing_mut().interact_size.y = 24.;
        build(ui)
    });
    crate::help::spot(ui, menu.response.rect, name);
}
/// Linha de menu com o atalho à direita. Fecha o menu ao ser escolhida.
fn item(ui: &mut Ui, label: &str, keys: &str, enabled: bool) -> bool {
    let chosen = ui
        .add_enabled(
            enabled,
            Button::new(label).shortcut_text(crate::keys::shown(keys)),
        )
        .clicked();
    if chosen {
        ui.close_menu();
    }
    chosen
}
impl App {
    pub(crate) fn show_panel(&mut self, panel: Panel, section: Option<&'static str>) {
        self.panel_to(panel);
        self.desktop.section = section;
    }
    pub(crate) fn panel_to(&mut self, p: Panel) {
        // Ao montar folhas, a prancheta já foi escolhida lá.
        let mounting = self.panel == Panel::Media && self.media.split;
        if p == Panel::Cut
            && (self.panel != Panel::Cut || self.arte.open)
            && !mounting
            && self.ask_board(board_map::Ask::Send)
        {
            return;
        }
        self.close_studio();
        let entering = self.panel != p;
        if p == Panel::Cut
            && self.panel == Panel::Media
            && self.media.split
            && self.desktop.inspector
            && let Err(e) = self.prepare_media_cut()
        {
            self.error = Some(e.to_string());
            return;
        }
        self.media.split = p == Panel::Media;
        self.desktop.home = false;
        self.workspace.library = false;
        self.gesture = None;
        self.pen = Default::default();
        self.desktop.section = None;
        self.panel = p;
        if p == Panel::Cut {
            self.tool = Tool::Select;
            // No envio só há uma prancheta, então a vista é a dela.
            if entering && self.doc.board_count() > 1 {
                self.fit();
            }
        }
        self.desktop.inspector = true;
    }
    fn menu(&mut self, ui: &mut Ui) {
        egui::menu::bar(ui, |ui| {
            let mut open = |name, build: fn(&mut Self, &mut Ui)| {
                submenu(ui, name, |ui| build(self, ui));
            };
            open("Arquivo", Self::file_menu);
            open("Editar", Self::edit_menu);
            open("Exibir", Self::view_menu);
            open("Objeto", Self::objects_menu);
            open("Painéis", Self::panels_menu);
            open("Extensões", Self::extensions_menu);
            open("Ajuda", Self::help_menu);
        });
    }
    fn file_menu(&mut self, ui: &mut Ui) {
        let shelf = self
            .workspace
            .branch
            .clone()
            .or_else(|| self.workspace.folder.clone());
        let no_shelf = "Escolha antes a pasta da biblioteca";
        if item(ui, "Novo", "Ctrl+N", true) {
            self.new_design();
            self.desktop.home = false
        }
        if item(ui, "Tela inicial", "", true) {
            self.workspace.library = false;
            self.desktop.home = true;
        }
        if item(ui, "Abrir…", "Ctrl+O", true) {
            self.run(App::browse)
        }
        submenu(ui, "Abrir recente", |ui| self.recent_menu(ui));
        if item(ui, "Recuperar projetos…", "", true) {
            self.run(|a| a.find_recovery(true));
        }
        if item(ui, "Inserir arquivo na página…", "Ctrl+Shift+O", true) {
            self.run(|a| a.pick(true))
        }
        ui.separator();
        if item(ui, "Salvar", "Ctrl+S", true) {
            self.run(|a| a.save(output::PROJECT_EXT, false))
        }
        if item(ui, "Salvar como…", "Ctrl+Shift+S", true) {
            self.run(|a| a.save(output::PROJECT_EXT, true))
        }
        if ui
            .add_enabled(shelf.is_some(), Button::new("Salvar na biblioteca…"))
            .on_disabled_hover_text(no_shelf)
            .clicked()
        {
            ui.close_menu();
            self.save_dir.clone_from(&shelf);
            self.run(|a| a.save(output::PROJECT_EXT, true))
        }
        submenu(ui, "Exportar", |ui| {
            for (ext, name) in [
                ("svg", "SVG vetorial"),
                ("studio3", "STUDIO3 • vetores experimentais"),
                ("eps", "PostScript encapsulado"),
                ("webp", "WebP"),
                ("bmp", "Bitmap"),
                ("tiff", "TIFF"),
                ("pdf", "PDF para impressão"),
                ("png", "PNG transparente"),
                ("jpg", "JPEG"),
                ("dxf", "DXF em milímetros"),
                ("plt", "HPGL genérico"),
                ("zip", "Folhas em SVG, em um ZIP"),
            ] {
                if item(ui, name, "", true) {
                    self.run(|a| a.save(ext, true))
                }
            }
            ui.add(
                egui::DragValue::new(&mut self.dpi)
                    .range(72..=600)
                    .suffix(" dpi"),
            );
        });
        ui.add_enabled_ui(!self.sel.is_empty(), |ui| {
            submenu(ui, "Exportar seleção", |ui| {
                for ext in ["studio3", output::PROJECT_EXT, "svg", "pdf", "png", "jpg"] {
                    if item(ui, &ext.to_uppercase(), "", true) {
                        self.run(|a| a.export_file(ext, true, true));
                    }
                }
                ui.separator();
                if ui
                    .add_enabled(shelf.is_some(), Button::new("Na biblioteca…"))
                    .on_disabled_hover_text(no_shelf)
                    .clicked()
                {
                    ui.close_menu();
                    self.save_dir.clone_from(&shelf);
                    self.run(|a| a.export_file(output::PROJECT_EXT, true, true));
                }
            });
        });
        ui.separator();
        submenu(ui, "Biblioteca", |ui| {
            if item(ui, "Biblioteca…", "Ctrl+Alt+L", true) {
                self.desktop.home = false;
                self.workspace.library = true;
            }
            if item(ui, "Adicionar pasta…", "", true)
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                self.run(|a| a.workspace.list(dir));
                self.desktop.home = false;
                self.workspace.library = true;
            }
            let folder = self.workspace.folder.clone();
            if ui
                .add_enabled(folder.is_some(), Button::new("Copiar arquivos para cá…"))
                .on_disabled_hover_text(no_shelf)
                .clicked()
            {
                ui.close_menu();
                self.pick_library_files();
            }
            if item(ui, "Atualizar", "", folder.is_some())
                && let Some(dir) = folder
            {
                self.run(|a| a.workspace.list(dir));
            }
        });
        if item(ui, "Digitalizar…", "", true) {
            self.run(App::import_scan);
        }
        ui.separator();
        if item(ui, "Imprimir…", "Ctrl+P", true) {
            self.run(App::print_sheet);
        }
        if item(ui, "Configurar impressora…", "", true) {
            self.run(App::print_setup);
        }
        ui.separator();
        if item(ui, "Fechar aba", "Ctrl+W", true) {
            self.close_tab()
        }
        if item(ui, "Sair", "", true) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close)
        }
    }
    fn edit_menu(&mut self, ui: &mut Ui) {
        let some = !self.sel.is_empty() || self.arte.open;
        let any = !self.doc.shapes.is_empty() || self.arte.open;
        let paste = !self.clipboard.is_empty() || self.arte.open;
        for (cmd, label, keys, enabled) in [
            (0, "Desfazer", "Ctrl+Z", !self.undo.is_empty()),
            (1, "Refazer", "Ctrl+Y", !self.redo.is_empty()),
            (2, "Recortar", "Ctrl+X", some),
            (3, "Copiar", "Ctrl+C", some),
            (4, "Colar", "Ctrl+V", true),
            (15, "Colar no mesmo lugar", "Ctrl+F", paste),
            (6, "Excluir", "Del", some),
            (7, "Duplicar", "Ctrl+D", some),
            (5, "Selecionar tudo", "Ctrl+A", any),
            (16, "Limpar seleção", "Ctrl+Shift+A", some),
            (17, "Selecionar com laço", "", any),
            (18, "Conta-gotas", "I", any),
        ] {
            if matches!(cmd, 2 | 5) {
                ui.separator();
            }
            if item(ui, label, keys, enabled) {
                self.command(cmd)
            }
        }
        if item(ui, "Histórico…", "", true) {
            self.open_history();
        }
        if item(ui, "Selecionar pela cor…", "", any) {
            self.open_by_color();
        }
        ui.separator();
        if item(ui, "Preferências…", "Ctrl+K", true) {
            self.settings.show = true;
        }
    }
    fn view_menu(&mut self, ui: &mut Ui) {
        if item(ui, "Desenhar", "", true) {
            self.workspace.library = false;
            self.panel_to(Panel::Page);
            self.desktop.inspector = false;
        }
        if self.studio_on() && item(ui, "Avançado", "", true) {
            self.open_studio();
        }
        if item(ui, "Biblioteca", "Ctrl+Alt+L", true) {
            self.desktop.home = false;
            self.workspace.library = true;
        }
        if item(ui, "Enviar", "Ctrl+I", true) {
            self.panel_to(Panel::Cut);
        }
        ui.separator();
        submenu(ui, "Zoom", |ui| self.zoom_menu(ui));
        submenu(ui, "Girar a vista", |ui| {
            for (turns, label) in (0..).zip(["0°", "90°", "180°", "270°"]) {
                if ui
                    .selectable_label(self.desktop.view_turns == turns, label)
                    .clicked()
                {
                    self.desktop.view_turns = turns;
                    ui.close_menu();
                }
            }
        });
        for (label, tool) in [
            ("Ampliar uma área", Tool::ZoomBox),
            ("Zoom por arrasto", Tool::ZoomDrag),
            ("Mover a vista", Tool::Pan),
        ] {
            if ui.selectable_label(self.tool == tool, label).clicked() {
                self.select_tool(tool);
                ui.close_menu();
            }
        }
        ui.separator();
        ui.scope(|ui| {
            // Sem o contorno, a caixa vazia sumiria no fundo do menu.
            let line = Stroke::new(1_f32, t(ui).borda_forte);
            let looks = &mut ui.visuals_mut().widgets;
            for state in [&mut looks.inactive, &mut looks.hovered, &mut looks.active] {
                state.bg_stroke = line;
            }
            ui.check(&mut self.grid, "Grade");
            ui.check(&mut self.desktop.isometric, "Grade isométrica");
            ui.check(&mut self.snap, "Prender à grade");
            ui.check(&mut self.desktop.smart, "Alinhar às outras peças")
                .on_hover_text("Segure Alt ao mover para ignorar o encaixe.");
            ui.check(&mut self.desktop.rulers, "Réguas");
            ui.check(&mut self.desktop.crosshair, "Linhas do cursor");
            ui.check(&mut self.desktop.border, "Limite de corte");
            ui.check(&mut self.desktop.print_border, "Limite da impressora");
            ui.check(&mut self.settings.layers_pinned, "Camadas sempre à vista");
        });
        ui.separator();
        for (label, keys, panel) in [
            ("Folha e base…", "Ctrl+F1", Panel::Page),
            ("Grade e guias…", "Ctrl+F4", Panel::Grid),
            ("Marcas e impressão…", "Ctrl+F3", Panel::Marks),
        ] {
            if item(ui, label, keys, true) {
                self.panel_to(panel);
            }
        }
        ui.separator();
        submenu(ui, "Tema", |ui| {
            for (tema, label) in theme::TEMAS {
                if ui
                    .selectable_label(self.desktop.tema == tema, label)
                    .clicked()
                {
                    self.desktop.tema = tema;
                    ui.close_menu();
                }
            }
        });
    }
    /// Níveis de zoom, no menu e na faixa de estado.
    pub(crate) fn zoom_menu(&mut self, ui: &mut Ui) {
        // 100% é a página enquadrada na janela.
        for percent in [25, 33, 50, 75, 100, 150, 200, 400] {
            let on = (self.zoom * 100.).round() as i32 == percent;
            if ui.selectable_label(on, format!("{percent}%")).clicked() {
                self.zoom_center(percent as f32 / 100. / self.zoom);
                ui.close_menu();
            }
        }
        if item(ui, "Enquadrar a página", "0", true) {
            self.fit();
        }
    }
    fn objects_menu(&mut self, ui: &mut Ui) {
        use crate::object_ops::*;
        let grouped = self.sel.iter().any(|&i| self.doc.shapes[i].group != 0);
        for (cmd, label, keys, enabled) in [
            (8, "Agrupar", "Ctrl+G", self.sel.len() > 1),
            (9, "Separar grupo", "Ctrl+Shift+G", grouped),
        ] {
            if item(ui, label, keys, enabled) {
                self.command(cmd)
            }
        }
        if item(ui, "Transformar…", "Ctrl+T", !self.sel.is_empty()) {
            self.start_reshape();
        }
        for (i, (label, items)) in OBJECT.iter().enumerate() {
            if matches!(i, 0 | 2) {
                ui.separator();
            }
            submenu(ui, label, |ui| self.op_rows(ui, items));
        }
    }
    fn panels_menu(&mut self, ui: &mut Ui) {
        for group in GROUPS {
            submenu(ui, group, |ui| {
                for s in SECTIONS.iter().filter(|s| s.group == group) {
                    let on = self.desktop.inspector
                        && self.section().is_some_and(|open| open.id == s.id);
                    if ui.selectable_label(on, s.name).clicked() {
                        ui.close_menu();
                        self.open_section(s);
                    }
                }
            });
        }
        ui.separator();
        submenu(ui, "Mais ferramentas", |ui| {
            for &(name, hint, _) in utilities::SECTIONS {
                if ui.button(name).on_hover_text(hint).clicked() {
                    ui.close_menu();
                    self.open_utility(name);
                }
            }
        });
    }
    fn extensions_menu(&mut self, ui: &mut Ui) {
        if ui
            .button("Remover fundo…")
            .on_hover_text("Recorta a figura de uma foto. Tudo roda no computador.")
            .clicked()
        {
            ui.close_menu();
            self.select_tool(Tool::Select);
            self.open_background_remover();
        }
        if ui
            .button("Mapa de Pranchetas…")
            .on_hover_text("Cria, move e arruma as páginas deste projeto.")
            .clicked()
        {
            ui.close_menu();
            self.open_board_map();
        }
        if ui
            .button("Conversor de Arquivos…")
            .on_hover_text("Troca o formato de um ou vários arquivos, como PDF para PNG.")
            .clicked()
        {
            ui.close_menu();
            self.converter.open = true;
        }
        if ui
            .button("Encaixe de Peças…")
            .on_hover_text("Arruma as peças na folha para gastar menos material.")
            .clicked()
        {
            ui.close_menu();
            self.open_nesting();
        }
        if ui
            .button("Verificador de Corte…")
            .on_hover_text(
                "Acha contornos abertos, partes finas e cortes repetidos antes do envio.",
            )
            .clicked()
        {
            ui.close_menu();
            self.open_checker();
        }
        ui.separator();
        let on = self.studio_on();
        let name = if on {
            "Desligar o Avançado"
        } else {
            "Ligar o Avançado"
        };
        if ui
            .button(name)
            .on_hover_text("Editor de imagem em camadas, na faixa de cima.")
            .clicked()
        {
            ui.close_menu();
            self.switch_studio(!on);
        }
    }
    pub(crate) fn open_board_map(&mut self) {
        self.desktop.home = false;
        self.workspace.library = false;
        self.pages.map = true;
    }
    fn help_menu(&mut self, ui: &mut Ui) {
        if item(ui, "Manual", "F1", true) {
            self.open_manual();
        }
        if item(ui, "O que é isto?", "Shift+F1", true) {
            let ctx = ui.ctx().clone();
            self.ask_for_help(&ctx, true);
        }
        ui.separator();
        if item(ui, "Primeiros passos", "", true) {
            self.desktop.help = true;
        }
        if item(ui, "Atalhos de teclado…", "", true) {
            self.desktop.keys = true;
        }
        if item(ui, "Procurar atualizações…", "", true) {
            let ctx = ui.ctx().clone();
            self.look_for_update(&ctx, true);
        }
        if item(ui, "Sobre o Cisnel", "", true) {
            self.desktop.about = true;
        }
    }
    pub fn command(&mut self, cmd: usize) {
        if self.arte.open && self.studio_command(cmd) {
            return;
        }
        match cmd {
            0 => self.history(true),
            1 => self.history(false),
            2 | 3 => self.copy(cmd == 2),
            4 => self.paste_any(),
            5 => self.all(),
            6 => self.delete(),
            7 => self.duplicate(),
            8 | 9 => self.regroup(cmd == 8),
            10..=14 => {
                use crate::object_ops::ObjectOp::*;
                let op = [Extreme(true), Extreme(false), Weld, Flip(0), Flip(1)][cmd - 10];
                self.run(|a| a.object(op));
            }
            15 => self.paste_in_front(),
            16 => self.sel.clear(),
            17 => self.select_tool(Tool::Lasso),
            18 => self.select_tool(Tool::Dropper),
            _ => {}
        }
    }
    pub fn top(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menus")
            .exact_height(command_bar::heights(ctx)[0])
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(theme::faixa())
                    .inner_margin(Margin::symmetric(6, 0)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 20.;
                ui.spacing_mut().button_padding = vec2(8., 1.);
                ui.spacing_mut().item_spacing.x = 4.;
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.menu(ui));
            });
        self.navigation(ctx);
        self.state_bar(ctx);
        if !self.workspace.library && !self.desktop.home && !self.arte.open {
            self.commands(ctx);
        }
    }

    pub fn editor(&mut self, ctx: &egui::Context) {
        if self
            .desktop
            .section
            .is_some_and(|key| sections::find(self.panel, Some(key)).is_none())
        {
            self.desktop.section = None;
        }
        if self.panel == Panel::Cut {
            self.send_side(ctx);
            self.send_actions(ctx);
        } else {
            self.tools(ctx);
            self.section_index(ctx);
        }
        if self.panel == Panel::Media && self.desktop.inspector && self.media.split {
            self.media_workspace(ctx);
            return;
        }
        self.pinned_layers(ctx);
        let shown = self.inspector_open(ctx);
        let open = shown > 0. && self.panel != Panel::Cut;
        let beside = open && self.inspector_beside(ctx, shown);
        let mut panel_bounds = ctx.available_rect();
        if self.settings.inspector_loose {
            panel_bounds.max -= Vec2::splat(crate::canvas::SCROLL_WIDTH);
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::area()))
            .show(ctx, |ui| self.canvas(ui));
        if open && !beside {
            self.inspector(ctx, panel_bounds, shown);
        }
    }
    /// Camadas sempre à vista, ao lado do desenho.
    fn pinned_layers(&mut self, ctx: &egui::Context) {
        let wide = ctx.screen_rect().width() >= 1000.;
        let twice = self.desktop.inspector && self.panel == Panel::Layers;
        if !self.settings.layers_pinned || !wide || twice || self.panel == Panel::Cut {
            return;
        }
        egui::SidePanel::right("camadas fixas")
            .default_width(260.)
            .width_range(220. ..=420.)
            .resizable(true)
            .frame(Frame::new().fill(theme::faixa()).inner_margin(10))
            .show(ctx, |ui| {
                chrome(ui);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Camadas").font(theme::titulo(14.)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let tip = "Guardar o painel";
                        let size = vec2(26., 26.);
                        if edit_sections::icon_tile(ui, Icon::Close, tip, true, false, size) {
                            self.settings.layers_pinned = false;
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .id_salt("camadas fixas")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.push_id("fixas", |ui| self.layers(ui));
                        theme::follow_focus(ui);
                    });
            });
    }
    fn page_setup(&mut self, ui: &mut Ui) {
        if self.panel == Panel::Grid {
            ui.check(&mut self.desktop.print_border, "Margem da impressora");
            edit_sections::entry(
                ui,
                "Largura da margem",
                &mut self.desktop.print_margin,
                0. ..=50.,
                "mm",
                2,
            );
            ui.check(&mut self.desktop.border, "Limite de corte");
            ui.horizontal(|ui| {
                ui.check(&mut self.grid, "Grade");
                ui.check(&mut self.snap, "Prender à grade");
            });
            ui.check(&mut self.desktop.smart, "Encaixe entre peças");
            ui.add_enabled_ui(self.desktop.smart, |ui| {
                edit_sections::amount(
                    ui,
                    "Tolerância",
                    &mut self.desktop.tolerance,
                    0.1..=10.,
                    "mm",
                    2,
                );
            });
            ui.check(&mut self.desktop.rulers, "Mostrar réguas");
            ui.check(&mut self.desktop.crosshair, "Mostrar mira");
            ui.collapsing("Ajustes da grade", |ui| {
                edit_sections::choice(
                    ui,
                    &mut self.desktop.isometric,
                    &[(false, "Quadrada"), (true, "Isométrica")],
                );
                edit_sections::amount(ui, "Espaçamento", &mut self.step, 1. ..=100., "mm", 2);
                ui.add_enabled_ui(!self.desktop.isometric, |ui| {
                    let parts = &mut self.desktop.grid_parts;
                    edit_sections::amount(ui, "Divisões", parts, 1. ..=10., "", 0);
                });
                ui.horizontal(|ui| {
                    ui.label("Cor");
                    crate::shell::color_picker::button(ui, &mut self.desktop.grid_color);
                    if ui.button("Restaurar").clicked() {
                        (self.desktop.grid_parts, self.desktop.grid_color) = (4, [90, 96, 102]);
                        (self.step, self.desktop.isometric) = (5., false);
                    }
                });
            });
            ui.separator();
            heading(ui, "Guias");
            let mut guides = self.doc.guides.clone();
            let mut visible = !guides.hidden;
            let mut snap = !guides.ignore;
            ui.check(&mut visible, "Mostrar guias");
            ui.check(&mut snap, "Prender às guias");
            guides.hidden = !visible;
            guides.ignore = !snap;
            ui.check(&mut guides.locked, "Bloquear guias");
            note(
                ui,
                "Arraste da régua superior ou direita. Devolva à régua para excluir. Alt ignora o ajuste.",
            );
            ui.add_enabled_ui(!guides.locked, |ui| {
                ui.horizontal(|ui| {
                    let size = edit_sections::share(ui, 2, 30.);
                    for (axis, label) in ["+ Guia vertical", "+ Guia horizontal"]
                        .into_iter()
                        .enumerate()
                    {
                        if edit_sections::push(ui, label, true, size).clicked() {
                            guides.lines[axis].push(self.doc.size[axis] * 0.5);
                            guides.hidden = false;
                        }
                    }
                });
                for (axis, name) in ["Vertical", "Horizontal"].into_iter().enumerate() {
                    let mut remove = None;
                    for (i, pos) in guides.lines[axis].iter_mut().enumerate() {
                        ui.push_id((axis, i), |ui| {
                            ui.horizontal(|ui| {
                                let wide = vec2(ui.available_width() - 36., 28.);
                                ui.allocate_ui(wide, |ui| {
                                    let label = format!("{name} {}", i + 1);
                                    let range = -10000. ..=10000.;
                                    edit_sections::entry(ui, &label, pos, range, "mm", 2);
                                });
                                let (tip, size) = ("Remover guia", vec2(28., 24.));
                                let icon = Icon::Close;
                                if edit_sections::icon_tile(ui, icon, tip, true, false, size) {
                                    remove = Some(i);
                                }
                            });
                        });
                    }
                    if let Some(i) = remove {
                        guides.lines[axis].remove(i);
                    }
                }
                let some = guides.lines.iter().any(|l| !l.is_empty());
                if edit_sections::bar(ui, "Limpar guias", some).clicked() {
                    guides.lines = Default::default();
                }
            });
            if guides != self.doc.guides {
                self.checkpoint();
                self.doc.guides = guides;
            }
            return;
        }
        if self.panel == Panel::Marks {
            let mut marks = self.doc.marks;
            if ui.check(&mut marks, "Marcas de registro").changed() {
                self.checkpoint();
                if marks {
                    self.doc.registration_settings.four =
                        crate::plotter::four_marks(&self.fleet.setup.model);
                }
                self.doc.marks = marks
            }
            let mut r = self.doc.registration_settings;
            ui.add_enabled_ui(self.doc.marks, |ui| {
                edit_sections::choice(ui, &mut r.four, &[(false, "3 marcas"), (true, "4 marcas")]);
                note(
                    ui,
                    if r.four {
                        "Cameo 5 Alpha, 5 Alpha Plus e Pro MK-II"
                    } else {
                        "A maioria dos modelos"
                    },
                );
                edit_sections::amount(ui, "Comprimento", &mut r.length, 5. ..=100., "mm", 1);
                edit_sections::amount(ui, "Espessura", &mut r.width, 0.1..=2., "mm", 2);
                let mut inset = r.inset[0];
                if edit_sections::entry(ui, "Distância da borda", &mut inset, 1. ..=1000., "mm", 2)
                {
                    r.inset = [inset; 4];
                }
                ui.collapsing("Uma distância por lado", |ui| {
                    for (v, label) in r
                        .inset
                        .iter_mut()
                        .zip(["Esquerda", "Superior", "Direita", "Inferior"])
                    {
                        edit_sections::entry(ui, label, v, 1. ..=1000., "mm", 2);
                    }
                });
                if edit_sections::bar(ui, "Restaurar", true).clicked() {
                    r = Registration {
                        four: crate::plotter::four_marks(&self.fleet.setup.model),
                        ..Default::default()
                    };
                }
            });
            if r != self.doc.registration_settings {
                self.checkpoint();
                self.doc.registration_settings = r;
            }
            self.marks_notice(ui);
            if self.doc.marks {
                if !self.doc.registration_valid() {
                    ui.colored_label(
                        t(ui).erro,
                        "As marcas não cabem na folha. Reduza as margens ou o comprimento.",
                    );
                } else {
                    let zones = self.doc.registration_zones();
                    let conflicts = self
                        .doc
                        .visible()
                        .filter(|s| !s.no_print)
                        .filter(|s| {
                            let b = s.bbox();
                            zones.iter().any(|z| {
                                (0..2).all(|i| b.min[i] <= z.max[i] && b.max[i] >= z.min[i])
                            })
                        })
                        .count();
                    if conflicts > 0 {
                        ui.colored_label(
                            t(ui).aviso,
                            if conflicts == 1 {
                                "Confira uma peça que pode cobrir as marcas.".to_owned()
                            } else {
                                format!("Confira {conflicts} peças que podem cobrir as marcas.")
                            },
                        );
                    }
                    note(
                        ui,
                        "Mantenha livres as áreas sombreadas. As sombras são apenas de referência.",
                    );
                }
            }
            if edit_sections::bar(ui, "Imprimir…", true).clicked() {
                self.run(App::print_sheet);
            }
            ui.separator();
            let mut bleed = self.doc.bleed;
            let mut keep = self.doc.bleed_keep.safe();
            // Projetos antigos só guardavam a largura da sangria ligada.
            keep.width = bleed.unwrap_or(keep.width);
            let mut on = bleed.is_some();
            if ui
                .check(&mut on, "Sangria na impressão")
                .on_hover_text("Alarga a cor de cada peça só na impressão. O corte não muda.")
                .changed()
            {
                bleed = on.then_some(keep.width);
            }
            let mut radius = bleed.unwrap_or(keep.width);
            ui.add_enabled_ui(on, |ui| {
                if edit_sections::amount(ui, "Largura da sangria", &mut radius, 0.1..=20., "mm", 2)
                {
                    bleed = Some(radius);
                    keep.width = radius;
                }
                ui.check(&mut keep.shapes, "Sangria em formas")
                    .on_hover_text(
                        "Vale para formas e textos. Desligada, só as imagens são alargadas.",
                    );
            });
            if on {
                note(
                    ui,
                    "A sangria aparece na folha como sai na impressão. Em peças com contorno, ela usa a cor dele.",
                );
            }
            if (bleed, keep) != (self.doc.bleed, self.doc.bleed_keep.safe()) {
                // Um arraste do controle vale um só passo no histórico.
                if self.doc.bleed.is_some() != bleed.is_some()
                    || self.doc.bleed_keep.shapes != keep.shapes
                    || ui.input(|i| i.pointer.any_pressed() || !i.pointer.any_down())
                {
                    self.checkpoint();
                }
                self.doc.bleed = bleed;
                self.doc.bleed_keep = keep;
                self.settings.bleed_keep = keep;
            }
            return;
        }
        self.media_settings(ui);
    }
    pub fn guide_window(&mut self, ctx: &egui::Context) {
        self.preferences_window(ctx);
        self.shortcuts_window(ctx);
        self.about_windows(ctx);
        self.update_window(ctx);
    }
}

#[test]
fn send_from_media_opens_preview_copy() {
    let mut app = App::default();
    app.doc.shapes.push(Shape::new(
        "Peça",
        vec![Bounds::between([45., 45.], [60., 60.]).rect()],
        INK,
    ));
    let source = app.doc.clone();
    app.panel_to(Panel::Media);
    let preview = app.media_result().unwrap().clone();
    assert_ne!(preview, source);
    app.panel_to(Panel::Cut);
    assert!(app.panel == Panel::Cut);
    assert_eq!(app.doc, preview);
    assert_eq!(app.workspace.current, 1);
    app.activate(0);
    assert_eq!(app.doc, source);
}

fn limit_media(size: Pt, limit: Pt) -> Pt {
    [size[0].min(limit[0]), size[1].min(limit[1])]
}
#[test]
fn media_respects_each_mat_axis() {
    let size = [420., 297.];
    assert_eq!(
        limit_media(size, crate::canvas::mat_size("portrait_8x12", size)),
        [203.2, 297.]
    );
    assert_eq!(
        limit_media(size, crate::canvas::mat_size("no_mat", size)),
        size
    );
    assert_eq!(
        limit_media([210., 800.], crate::canvas::mat_size("cameo_12x24", size)),
        [210., 609.6]
    );
}
