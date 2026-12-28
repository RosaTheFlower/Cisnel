// SPDX-License-Identifier: GPL-3.0-or-later
//! Atalhos e menu do botão direito.
use super::*;
use crate::icons::Icon;
use crate::object_ops::{OBJECT, ObjectOp};
use egui::{Button, Key, Modifiers, Ui};

#[derive(Clone, Copy)]
pub(crate) enum Act {
    Op(ObjectOp),
    Tool(crate::Tool),
    Panel(crate::Panel, Option<&'static str>),
    /// Número usado por `App::command`.
    Command(usize),
    Run(fn(&mut App)),
}
use Act::*;

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::CTRL;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const CTRL_SHIFT: Modifiers = Modifiers {
    ctrl: true,
    shift: true,
    ..Modifiers::NONE
};
const CTRL_ALT: Modifiers = Modifiers {
    ctrl: true,
    alt: true,
    ..Modifiers::NONE
};
const ALT_SHIFT: Modifiers = Modifiers {
    alt: true,
    shift: true,
    ..Modifiers::NONE
};

/// Uma linha da busca.
pub(crate) struct Entry {
    pub name: &'static str,
    pub group: &'static str,
    pub keys: String,
    pub icon: Option<Icon>,
    pub enabled: bool,
    pub act: Act,
}
type General = (&'static str, &'static str, Icon, Act);
/// Comandos sem linha na tabela de atalhos, só para a busca.
const GENERAL: &[General] = &[
    ("Novo", "Ctrl+N", Icon::New, Run(App::new_design)),
    ("Abrir", "Ctrl+O", Icon::Open, Run(|a| a.run(App::browse))),
    (
        "Salvar",
        "Ctrl+S",
        Icon::Save,
        Run(|a| a.run(|a| a.save(output::PROJECT_EXT, false))),
    ),
    (
        "Salvar como",
        "Ctrl+Shift+S",
        Icon::Save,
        Run(|a| a.run(|a| a.save(output::PROJECT_EXT, true))),
    ),
    (
        "Imprimir",
        "Ctrl+P",
        Icon::Print,
        Run(|a| a.run(App::print_sheet)),
    ),
    (
        "Selecionar tudo",
        "Ctrl+A",
        Icon::SelectAll,
        Run(|a| a.command(5)),
    ),
    ("Agrupar", "Ctrl+G", Icon::Group, Run(|a| a.command(8))),
    (
        "Separar grupo",
        "Ctrl+Shift+G",
        Icon::Ungroup,
        Run(|a| a.command(9)),
    ),
    ("Enquadrar a página", "0", Icon::Fit, Run(App::fit)),
    (
        "Remover fundo",
        "",
        Icon::Photo,
        Run(App::open_background_remover),
    ),
    (
        "Mapa de Pranchetas",
        "",
        Icon::Board,
        Run(App::open_board_map),
    ),
    (
        "Conversor de Arquivos",
        "",
        Icon::Convert,
        Run(|a| a.converter.open = true),
    ),
    ("Encaixe de Peças", "", Icon::Nest, Run(App::open_nesting)),
    (
        "Verificador de Corte",
        "",
        Icon::Cut,
        Run(App::open_checker),
    ),
    ("Manual", "F1", Icon::Help, Run(App::open_manual)),
    ("Avançado", "", Icon::Brush, Run(App::open_studio)),
    ("Histórico", "", Icon::History, Run(App::open_history)),
    (
        "Trocar tema",
        "",
        Icon::Theme,
        Run(|a| a.desktop.tema = a.desktop.tema.next()),
    ),
    (
        "Enviar para a máquina",
        "Ctrl+I",
        Icon::Cut,
        Panel(crate::Panel::Cut, None),
    ),
    (
        "Atalhos de teclado",
        "",
        Icon::Toolbox,
        Run(|a| a.desktop.keys = true),
    ),
];
pub(crate) type Row = (&'static str, Modifiers, Key, Act);
/// Atalhos que não estão no tratamento geral de `ui.rs`.
pub(crate) const SHORTCUTS: &[(&str, &[Row])] = &[
    (
        "Ferramentas",
        &[
            ("Editar pontos", NONE, Key::A, Tool(crate::Tool::Edit)),
            ("Linha", NONE, Key::Backslash, Tool(crate::Tool::Line)),
            ("Polilinha", NONE, Key::P, Tool(crate::Tool::Polyline)),
            ("Curva", NONE, Key::C, Tool(crate::Tool::Bezier)),
            ("Arco", SHIFT, Key::A, Tool(crate::Tool::Arc)),
            ("Retângulo", NONE, Key::R, Tool(crate::Tool::Rect)),
            (
                "Retângulo arredondado",
                SHIFT,
                Key::R,
                Tool(crate::Tool::Rounded),
            ),
            ("Elipse", NONE, Key::E, Tool(crate::Tool::Ellipse)),
            (
                "Polígono regular",
                SHIFT,
                Key::P,
                Tool(crate::Tool::Polygon),
            ),
            ("Lápis", NONE, Key::F, Tool(crate::Tool::Pencil)),
            ("Lápis suave", SHIFT, Key::F, Tool(crate::Tool::Smooth)),
            ("Borracha", SHIFT, Key::E, Tool(crate::Tool::Erase)),
            ("Faca", NONE, Key::K, Tool(crate::Tool::Knife)),
            ("Conta-gotas", NONE, Key::I, Tool(crate::Tool::Dropper)),
            (
                "Zoom por arrasto",
                NONE,
                Key::Z,
                Tool(crate::Tool::ZoomDrag),
            ),
        ],
    ),
    (
        "Tamanho",
        &[
            (
                "Aumentar 1 mm",
                NONE,
                Key::Period,
                Run(|a| a.grow(1., false)),
            ),
            (
                "Diminuir 1 mm",
                NONE,
                Key::Comma,
                Run(|a| a.grow(-1., false)),
            ),
            (
                "Aumentar 10 mm",
                SHIFT,
                Key::Period,
                Run(|a| a.grow(10., false)),
            ),
            (
                "Diminuir 10 mm",
                SHIFT,
                Key::Comma,
                Run(|a| a.grow(-10., false)),
            ),
            (
                "Aumentar 0,1 mm",
                ALT,
                Key::Period,
                Run(|a| a.grow(0.1, false)),
            ),
            (
                "Diminuir 0,1 mm",
                ALT,
                Key::Comma,
                Run(|a| a.grow(-0.1, false)),
            ),
            (
                "Aumentar 10%",
                CTRL,
                Key::Period,
                Run(|a| a.grow(10., true)),
            ),
            (
                "Diminuir 10%",
                CTRL,
                Key::Comma,
                Run(|a| a.grow(-10., true)),
            ),
        ],
    ),
    (
        "Editar",
        &[
            ("Transformar", CTRL, Key::T, Run(App::start_reshape)),
            ("Limpar seleção", CTRL_SHIFT, Key::A, Command(16)),
            ("Colar no mesmo lugar", CTRL, Key::F, Command(15)),
            ("Juntar forma vazada", CTRL, Key::E, Op(ObjectOp::Compound)),
            (
                "Soltar forma vazada",
                CTRL_SHIFT,
                Key::E,
                Op(ObjectOp::Release),
            ),
            ("Unir", CTRL_SHIFT, Key::W, Op(ObjectOp::Weld)),
            (
                "Vincular ao soltar ou vincular a seleção",
                NONE,
                Key::U,
                Op(ObjectOp::Link),
            ),
            ("Desvincular", SHIFT, Key::U, Op(ObjectOp::Unlink)),
            ("Buscar função", CTRL_SHIFT, Key::K, Run(App::open_finder)),
            (
                "Preferências",
                CTRL,
                Key::K,
                Run(|a| a.settings.show = true),
            ),
            (
                "Ortografia",
                NONE,
                Key::F7,
                Panel(crate::Panel::Utility, Some("Ortografia")),
            ),
        ],
    ),
    (
        "Ordem",
        &[
            (
                "Trazer para a frente",
                CTRL_SHIFT,
                Key::CloseBracket,
                Op(ObjectOp::Extreme(true)),
            ),
            ("Avançar", CTRL, Key::CloseBracket, Op(ObjectOp::Step(true))),
            (
                "Enviar para trás",
                CTRL_SHIFT,
                Key::OpenBracket,
                Op(ObjectOp::Extreme(false)),
            ),
            ("Recuar", CTRL, Key::OpenBracket, Op(ObjectOp::Step(false))),
        ],
    ),
    (
        "Repetir",
        &[
            (
                "Copiar à esquerda",
                CTRL,
                Key::ArrowLeft,
                Op(ObjectOp::Duplicate([-1, 0])),
            ),
            (
                "Copiar à direita",
                CTRL,
                Key::ArrowRight,
                Op(ObjectOp::Duplicate([1, 0])),
            ),
            (
                "Copiar acima",
                CTRL,
                Key::ArrowUp,
                Op(ObjectOp::Duplicate([0, -1])),
            ),
            (
                "Copiar abaixo",
                CTRL,
                Key::ArrowDown,
                Op(ObjectOp::Duplicate([0, 1])),
            ),
            (
                "Espelhar à esquerda",
                ALT_SHIFT,
                Key::ArrowLeft,
                Op(ObjectOp::Reflect([-1, 0])),
            ),
            (
                "Espelhar à direita",
                ALT_SHIFT,
                Key::ArrowRight,
                Op(ObjectOp::Reflect([1, 0])),
            ),
            (
                "Espelhar acima",
                ALT_SHIFT,
                Key::ArrowUp,
                Op(ObjectOp::Reflect([0, -1])),
            ),
            (
                "Espelhar abaixo",
                ALT_SHIFT,
                Key::ArrowDown,
                Op(ObjectOp::Reflect([0, 1])),
            ),
            (
                "Linha de três",
                CTRL_SHIFT,
                Key::ArrowRight,
                Op(ObjectOp::Grid(3, 1)),
            ),
            (
                "Linha de quatro",
                CTRL_ALT,
                Key::ArrowRight,
                Op(ObjectOp::Grid(4, 1)),
            ),
            (
                "Coluna de três",
                CTRL_SHIFT,
                Key::ArrowDown,
                Op(ObjectOp::Grid(1, 3)),
            ),
            (
                "Coluna de quatro",
                CTRL_ALT,
                Key::ArrowDown,
                Op(ObjectOp::Grid(1, 4)),
            ),
            (
                "Girar uma cópia",
                CTRL_SHIFT,
                Key::F1,
                Op(ObjectOp::Spin(1)),
            ),
            (
                "Girar duas cópias",
                CTRL_SHIFT,
                Key::F2,
                Op(ObjectOp::Spin(2)),
            ),
            (
                "Girar três cópias",
                CTRL_SHIFT,
                Key::F3,
                Op(ObjectOp::Spin(3)),
            ),
            (
                "Girar cinco cópias",
                CTRL_SHIFT,
                Key::F5,
                Op(ObjectOp::Spin(5)),
            ),
            ("Encher a folha", CTRL_SHIFT, Key::F, Op(ObjectOp::FillPage)),
        ],
    ),
    (
        "Exibir",
        &[
            ("Enquadrar a página", CTRL, Key::Num1, Run(App::fit)),
            ("Grade", NONE, Key::G, Run(|a| a.grid = !a.grid)),
            (
                "Marcas de registro",
                NONE,
                Key::M,
                Run(|a| {
                    a.checkpoint();
                    a.doc.marks = !a.doc.marks;
                    if a.doc.marks {
                        a.doc.registration_settings.four =
                            crate::plotter::four_marks(&a.fleet.setup.model);
                    }
                }),
            ),
            (
                "Limite da impressora",
                CTRL_SHIFT,
                Key::P,
                Run(|a| a.desktop.print_border = !a.desktop.print_border),
            ),
            (
                "Limite de corte",
                CTRL_SHIFT,
                Key::I,
                Run(|a| a.desktop.border = !a.desktop.border),
            ),
            (
                "Réguas",
                CTRL,
                Key::R,
                Run(|a| a.desktop.rulers = !a.desktop.rulers),
            ),
            (
                "Linhas do cursor",
                CTRL,
                Key::Equals,
                Run(|a| a.desktop.crosshair = !a.desktop.crosshair),
            ),
            (
                "Folha e base",
                CTRL,
                Key::F1,
                Panel(crate::Panel::Page, None),
            ),
            (
                "Ajustes de envio",
                CTRL,
                Key::F2,
                Panel(crate::Panel::Cut, None),
            ),
            (
                "Marcas e impressão",
                CTRL,
                Key::F3,
                Panel(crate::Panel::Marks, None),
            ),
            (
                "Grade e guias",
                CTRL,
                Key::F4,
                Panel(crate::Panel::Grid, None),
            ),
            ("Enviar", CTRL, Key::I, Panel(crate::Panel::Cut, None)),
            (
                "Biblioteca",
                CTRL_ALT,
                Key::L,
                Run(|a| a.workspace.library = true),
            ),
        ],
    ),
];
/// Os que o editor já tratava, só para a lista da Ajuda.
pub(crate) const COMMON: &[(&str, &str)] = &[
    ("Novo", "Ctrl+N"),
    ("Abrir", "Ctrl+O"),
    ("Inserir arquivo na página", "Ctrl+Shift+O"),
    ("Salvar", "Ctrl+S"),
    ("Salvar como", "Ctrl+Shift+S"),
    ("Imprimir", "Ctrl+P"),
    ("Fechar aba", "Ctrl+W"),
    ("Desfazer", "Ctrl+Z"),
    ("Refazer", "Ctrl+Y"),
    ("Refazer, outra tecla", "Ctrl+Shift+Z"),
    ("Recortar, copiar e colar", "Ctrl+X, Ctrl+C, Ctrl+V"),
    ("Excluir", "Del"),
    ("Duplicar", "Ctrl+D"),
    ("Selecionar tudo", "Ctrl+A"),
    ("Agrupar", "Ctrl+G"),
    ("Separar grupo", "Ctrl+Shift+G"),
    ("Manual", "F1"),
    ("O que é isto?", "Shift+F1"),
    ("Seleção", "V"),
    ("Texto", "T"),
    ("Mover a vista", "Espaço e arraste"),
    (
        "Mover 1 mm, 10 mm ou 0,1 mm",
        "Setas, Shift+setas ou Alt+setas",
    ),
    ("Redimensionar pelos cantos", "Shift solta a proporção"),
    ("Redimensionar pelo centro", "Alt e arraste"),
    (
        "Inclinar pelos lados, distorcer pelos cantos",
        "Ctrl e arraste",
    ),
    ("Mover em linha reta", "Arraste e segure Shift"),
    ("Somar à seleção", "Shift ou Ctrl e clique"),
    ("Arrastar uma cópia", "Alt e arraste a peça"),
    ("Mover sem o ímã", "Arraste e segure Ctrl"),
];

fn chord(m: Modifiers, key: Key) -> String {
    crate::keys::Chord::new(m, key).name()
}
fn shortcut_of(op: ObjectOp) -> String {
    SHORTCUTS
        .iter()
        .flat_map(|(_, rows)| *rows)
        .find(|(_, _, _, act)| matches!(act, Op(o) if *o == op))
        .map_or_else(String::new, |(_, m, k, _)| chord(*m, *k))
}

impl App {
    /// Muda o tamanho pelo centro, sem perder a proporção. `amount` vale para o maior lado.
    pub(crate) fn grow(&mut self, amount: f64, percent: bool) {
        let Some(b) = self.bbox() else { return };
        let side = b.size()[0].max(b.size()[1]);
        if side < 1e-6 {
            return;
        }
        let k = if percent {
            1. + amount / 100.
        } else {
            (side + amount).max(0.5) / side
        };
        let c = b.center();
        self.change(|s| {
            if !s.locked {
                s.transform(|p| std::array::from_fn(|i| c[i] + (p[i] - c[i]) * k));
            }
        });
    }
    /// Executa o atalho e diz se ele existe.
    pub(crate) fn extra_shortcut(&mut self, key: Key, m: Modifiers) -> bool {
        let ctrl = m.ctrl || m.command;
        let Some((.., act)) =
            SHORTCUTS
                .iter()
                .flat_map(|(_, rows)| *rows)
                .find(|(_, want, k, _)| {
                    *k == key && want.ctrl == ctrl && want.alt == m.alt && want.shift == m.shift
                })
        else {
            return false;
        };
        self.perform(*act);
        true
    }
    pub(crate) fn perform(&mut self, act: Act) {
        match act {
            Op(op) => {
                if self.object_enabled(op) {
                    self.run(|a| a.object(op));
                }
            }
            Tool(tool) => self.select_tool(tool),
            Panel(panel, section) => self.show_panel(panel, section),
            Command(n) => self.command(n),
            Run(run) => run(self),
        }
    }
    /// Tudo o que a busca encontra.
    pub(crate) fn catalog(&self) -> Vec<Entry> {
        let mut out: Vec<Entry> = GENERAL
            .iter()
            .map(|&(name, keys, icon, act)| Entry {
                name,
                group: "Geral",
                keys: keys.into(),
                icon: Some(icon),
                enabled: true,
                act,
            })
            .collect();
        out.extend(sections::SECTIONS.iter().map(|s| Entry {
            name: s.name,
            group: s.group,
            keys: String::new(),
            icon: Some(s.icon),
            enabled: true,
            act: Panel(s.panel, s.key),
        }));
        let tools = crate::shell::utilities::SECTIONS;
        let own = |key| sections::SECTIONS.iter().any(|s| s.key == Some(key));
        out.extend(tools.iter().filter(|t| !own(t.0)).map(|t| Entry {
            name: t.0,
            group: "Mais ferramentas",
            keys: String::new(),
            icon: Some(Icon::Toolbox),
            enabled: true,
            act: Panel(crate::Panel::Utility, Some(t.0)),
        }));
        for (group, items) in OBJECT {
            out.extend(items.iter().map(|&(name, op)| Entry {
                name,
                group,
                keys: shortcut_of(op),
                icon: None,
                enabled: self.object_enabled(op),
                act: Op(op),
            }));
        }
        for (group, rows) in SHORTCUTS {
            for &(name, m, k, act) in *rows {
                // As ações sobre peças e os painéis já entraram com o nome do menu.
                if !matches!(act, Op(_) | Panel(..)) {
                    out.push(Entry {
                        name,
                        group,
                        keys: chord(m, k),
                        icon: None,
                        enabled: true,
                        act,
                    });
                }
            }
        }
        out
    }

    /// Escolhe a peça sob o cursor antes de abrir o menu.
    pub(crate) fn aim(&mut self, at: Pt, tol: f64) {
        let hit = self
            .doc
            .shapes
            .iter()
            .rposition(|s| !s.hidden && !s.locked && s.hit(at, tol));
        match hit {
            Some(i) if !self.sel.contains(&i) => self.choose(i, false),
            Some(_) => {}
            None => {
                if !self.bbox().is_some_and(|b| b.contains(at)) {
                    self.sel.clear();
                }
            }
        }
    }

    pub(crate) fn canvas_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.);
        // Em janela baixa o menu rola, para o último item não ficar fora da tela.
        egui::ScrollArea::vertical()
            .max_height(ui.ctx().screen_rect().height() - 40.)
            .show(ui, |ui| self.canvas_rows(ui));
    }
    fn canvas_rows(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.);
        ui.spacing_mut().interact_size.y = 21.;
        ui.spacing_mut().button_padding.y = 1.;
        ui.spacing_mut().item_spacing.y = 1.;
        let some = !self.sel.is_empty();
        let line = |app: &mut Self, ui: &mut Ui, rows: &[(usize, &str, &str, bool)]| {
            for &(n, label, keys, on) in rows {
                if ui
                    .add_enabled(
                        on,
                        Button::new(label).shortcut_text(crate::keys::shown(keys)),
                    )
                    .clicked()
                {
                    ui.close_menu();
                    app.command(n);
                }
            }
        };
        let paste = !self.clipboard.is_empty();
        line(
            self,
            ui,
            &[
                (2, "Recortar", "Ctrl+X", some),
                (3, "Copiar", "Ctrl+C", some),
                (4, "Colar", "Ctrl+V", true),
                (15, "Colar no mesmo lugar", "Ctrl+F", paste),
                (7, "Duplicar", "Ctrl+D", some),
                (6, "Excluir", "Del", some),
            ],
        );
        if !some {
            ui.separator();
            let any = !self.doc.shapes.is_empty();
            line(self, ui, &[(5, "Selecionar tudo", "Ctrl+A", any)]);
            if ui.button("Enquadrar a página").clicked() {
                ui.close_menu();
                self.fit();
            }
            if ui.selectable_label(self.grid, "Grade").clicked() {
                self.grid = !self.grid;
                ui.close_menu();
            }
            if ui.button("Folha e base…").clicked() {
                ui.close_menu();
                self.show_panel(crate::Panel::Page, None);
            }
            return;
        }
        ui.separator();
        let grouped = self.sel.iter().any(|&i| self.doc.shapes[i].group != 0);
        let many = self.sel.len() > 1;
        line(
            self,
            ui,
            &[
                (8, "Agrupar", "Ctrl+G", many),
                (9, "Separar grupo", "Ctrl+Shift+G", grouped),
            ],
        );
        ui.separator();
        let turn = Button::new("Transformar…").shortcut_text(crate::keys::shown("Ctrl+T"));
        if ui.add(turn).clicked() {
            ui.close_menu();
            self.start_reshape();
        }
        for (name, items) in OBJECT {
            crate::shell::submenu(ui, name, |ui| self.op_rows(ui, items));
        }
        if let [i] = self.sel[..] {
            let s = &self.doc.shapes[i];
            let (text, image) = (s.text.is_some(), s.raster.is_some());
            if text || image {
                ui.separator();
            }
            if text && ui.button("Editar texto").clicked() {
                ui.close_menu();
                let at = self.doc.shapes[i].bbox().min;
                self.begin_inline(at, Some(i));
            }
            if image {
                if ui.button("Criar contorno da imagem").clicked() {
                    ui.close_menu();
                    self.outline_images();
                }
                if ui.button("Remover fundo…").clicked() {
                    ui.close_menu();
                    self.open_background_remover();
                }
                for (label, panel) in [
                    ("Vetorizar imagem…", crate::Panel::Image),
                    ("Ajustes e sombra…", crate::Panel::Effects),
                ] {
                    if ui.button(label).clicked() {
                        ui.close_menu();
                        self.show_panel(panel, None);
                    }
                }
            }
        }
        ui.separator();
        for (label, panel, section) in [
            (
                "Borda paralela…",
                crate::Panel::Design,
                Some(sections::PARALELA),
            ),
            ("Posição e tamanho…", crate::Panel::Design, None),
            (
                "Traço à mão e pontos…",
                crate::Panel::Image,
                Some(sections::TRACO),
            ),
        ] {
            if ui.button(label).clicked() {
                ui.close_menu();
                self.show_panel(panel, section);
            }
        }
        if self.has_photo() {
            ui.separator();
            if ui.button("Informações da foto").clicked() {
                ui.close_menu();
                self.open_photo_info();
            }
        }
    }
    pub(crate) fn op_rows(&mut self, ui: &mut Ui, items: &[crate::object_ops::Item]) {
        for &(label, op) in items {
            let button = Button::new(label).shortcut_text(crate::keys::shown(&shortcut_of(op)));
            if ui.add_enabled(self.object_enabled(op), button).clicked() {
                ui.close_menu();
                self.run(|a| a.object(op));
            }
        }
    }

    pub(crate) fn shortcuts_window(&mut self, ctx: &egui::Context) {
        if !self.desktop.keys {
            return;
        }
        let open = crate::dialog::show(ctx, "Atalhos de teclado", 460., |ui| {
            egui::ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 150.).clamp(200., 520.))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let table = |ui: &mut Ui, title: &str, rows: Vec<(&str, String)>| {
                        ui.strong(title);
                        egui::Grid::new(title)
                            .striped(true)
                            .num_columns(2)
                            .min_col_width(180.)
                            .show(ui, |ui| {
                                for (name, keys) in rows {
                                    ui.label(name);
                                    ui.monospace(keys);
                                    ui.end_row();
                                }
                            });
                        ui.add_space(8.);
                    };
                    let chosen = &self.settings.keys;
                    let mut rows = crate::keys::rows().into_iter().peekable();
                    while let Some(first) = rows.next() {
                        let group = first.group;
                        let mut list = vec![(first.name, first.shown(chosen))];
                        while let Some(r) = rows.next_if(|r| r.group == group) {
                            list.push((r.name, r.shown(chosen)));
                        }
                        table(ui, group, list);
                    }
                    crate::theme::follow_focus(ui);
                });
            if crate::shell::edit_sections::bar(ui, "Mudar os atalhos…", true).clicked() {
                self.settings.show = true;
                self.settings.tab = crate::settings::ATALHOS;
                self.desktop.keys = false;
            }
        });
        self.desktop.keys &= open;
    }
}

#[test]
fn shortcuts_are_unique_and_run_their_commands() {
    let rows: Vec<_> = SHORTCUTS.iter().flat_map(|(_, r)| *r).collect();
    let mut seen = std::collections::HashSet::new();
    for (name, m, k, _) in &rows {
        assert!(seen.insert(chord(*m, *k)), "{name}");
        // Não pode tomar o lugar de um atalho geral.
        assert!(
            COMMON.iter().all(|(_, keys)| *keys != chord(*m, *k)),
            "{name}"
        );
    }
    let mut app = App::default();
    app.doc.shapes = vec![Shape::new(
        "R",
        vec![Bounds::between([20.; 2], [40.; 2]).rect()],
        INK,
    )];
    app.sel = vec![0];
    assert!(app.extra_shortcut(Key::ArrowRight, CTRL));
    assert_eq!(app.doc.shapes.len(), 2);
    assert!(app.doc.shapes[1].bbox().min[0] >= 40.);
    app.history(true);
    app.sel = vec![0];
    // Sem duas peças, fundir não faz nada, mas o atalho é consumido.
    assert!(app.extra_shortcut(Key::W, CTRL_SHIFT));
    assert_eq!(app.doc.shapes.len(), 1);
    assert!(app.extra_shortcut(Key::K, NONE) && app.tool == crate::Tool::Knife);
    assert!(!app.extra_shortcut(Key::J, NONE));
    app.tool = crate::Tool::Select;
    app.sel.clear();
    app.aim([20., 30.], 1.);
    assert_eq!(app.sel, [0]);
    app.aim([200., 200.], 1.);
    assert!(app.sel.is_empty());
}
