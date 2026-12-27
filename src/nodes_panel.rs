// SPDX-License-Identifier: GPL-3.0-or-later
//! “Nós e caminhos”: as linhas da peça, uma por uma, e os pontos de cada uma. E as
//! “Configurações de ferramenta”, com os ajustes da ferramenta que está na mão.
use super::*;
use crate::curves::NodeEdit;
use crate::line_tools::{Ending, WAVE, ZIGZAG};
use crate::lines::{LineId, UNSEEN};
use crate::shell::edit_sections::{
    act_on, amount, bar, choice, icon_tile, pair, pictured, push, share, title,
};
use crate::ui::{count, heading, note};
use egui::{Align2, FontId, Rect, Sense, Stroke, Ui, vec2};

const ROW: f32 = 38.;

/// Ferramentas com ajustes próprios. A caneta também entra, com os botões do traço em curso.
pub(crate) fn adjustable(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Line
            | Tool::Bezier
            | Tool::Polyline
            | Tool::Knife
            | Tool::Erase
            | Tool::Arc
            | Tool::ArcBend
            | Tool::Wave
            | Tool::Zigzag
    )
}
#[derive(Clone, Copy)]
enum Do {
    Detach,
    Copy,
    Close,
    Open,
    Round,
    Reverse,
    Delete,
}
impl App {
    pub(super) fn nodes_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        let editing = self.tool == Tool::Edit;
        let image = |&i: &usize| self.doc.shapes[i].raster.is_some();
        if self.sel.iter().any(image) {
            note(
                ui,
                "Uma imagem é feita de pontos, não de linhas. Crie o contorno dela para mexer nas linhas. A imagem fica como está.",
            );
            if bar(ui, "Criar contorno da imagem", true).clicked() {
                self.outline_images();
            }
        }
        let all = self.all_lines();
        if all.is_empty() {
            note(
                ui,
                if editing {
                    "Clique em uma peça para ver as linhas e os pontos dela."
                } else {
                    "Selecione uma peça para ver as linhas dela."
                },
            );
            return;
        }
        if !editing {
            if pictured(
                ui,
                Icon::Edit,
                "Mexer nos pontos",
                "Mostra os pontos no desenho (N)",
                true,
            ) {
                self.select_tool(Tool::Edit);
            }
        } else if bar(ui, "Pronto", true)
            .on_hover_text("Volta a selecionar peças inteiras (V)")
            .clicked()
        {
            self.select_tool(Tool::Select);
            self.show_panel(Panel::Paths, None);
        }

        let points: usize = all.iter().map(|&l| self.line_points(l)).sum();
        heading(ui, "Linhas");
        note(
            ui,
            &format!(
                "{} • {}",
                count(all.len(), "linha", "linhas"),
                count(points, "ponto", "pontos")
            ),
        );
        self.line_list(ui, &all);
        ui.horizontal(|ui| {
            let cell = share(ui, 2, 32.);
            for (label, tip, segments, on) in [
                (
                    "Separar linhas",
                    "Cada linha vira uma peça, para mover, pintar ou apagar sozinha",
                    false,
                    all.len() > 1 || self.doc.shapes[all[0].0].group != 0,
                ),
                (
                    "Separar trechos",
                    "Cada pedaço entre dois pontos vira uma peça",
                    true,
                    points > 1,
                ),
            ] {
                if push(ui, label, on, cell).on_hover_text(tip).clicked() {
                    self.run(|a| a.split_lines(segments));
                }
            }
        });
        let open = self.open_lines().len();
        if bar(ui, "Juntar linhas", open > 1)
            .on_hover_text("Emenda as linhas abertas em uma só, pelas pontas que se encostam. Vale para várias peças.")
            .clicked()
        {
            self.run(App::join_lines);
        }
        self.line_actions(ui);
        if editing {
            self.point_actions(ui);
        }
        self.simplify_panel(ui);
    }
    /// Todas as linhas, com miniatura. Clicar escolhe, Shift ou Ctrl soma.
    fn line_list(&mut self, ui: &mut Ui, all: &[LineId]) {
        let picked = self.picked_lines();
        let mut hit = None;
        let height = (all.len() as f32 * (ROW + 2.)).min(4.5 * (ROW + 2.));
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            egui::ScrollArea::vertical()
                .id_salt("lista de linhas")
                .max_height(height)
                .show_rows(ui, ROW, all.len(), |ui, rows| {
                    for k in rows {
                        let on = picked.contains(&all[k]);
                        if self.line_row(ui, k, all[k], on).clicked() {
                            hit = Some(all[k]);
                        }
                    }
                });
        });
        if let Some(line) = hit {
            let add = self.settings.picks(ui.input(|i| i.modifiers));
            if self.tool != Tool::Edit {
                self.select_tool(Tool::Edit);
            }
            self.pick_line(line, add);
        }
    }
    fn line_row(&self, ui: &mut Ui, k: usize, line: LineId, on: bool) -> egui::Response {
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width() - 2., ROW), Sense::click());
        let name = format!("Linha {}", k + 1);
        crate::help::info(&res, || {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name.as_str())
        });
        let ink = theme::face(ui, r, on, res.hovered(), true);
        let c = t(ui);
        let p = ui.painter();
        let pic = Rect::from_min_size(r.min + vec2(6., 5.), vec2(38., ROW - 10.));
        let path = &self.doc.shapes[line.0].paths[line.1];
        if let Some(b) = crate::model::path_bounds(path) {
            let [w, h] = b.size().map(|v| v.max(1e-6) as f32);
            let scale = (pic.width() / w).min(pic.height() / h);
            let mid = b.center();
            let skip = (path.len() / 80).max(1);
            let to = |q: &Pt| {
                pic.center() + vec2((q[0] - mid[0]) as f32, (q[1] - mid[1]) as f32) * scale
            };
            let dots = (path.iter().step_by(skip)).chain(path.last()).map(to);
            p.add(egui::Shape::line(dots.collect(), Stroke::new(1.4_f32, ink)));
        }
        let left = pic.right() + 10.;
        let at = |y: f32| egui::pos2(left, r.top() + y);
        p.text(
            at(12.),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.5),
            ink,
        );
        let kind = if self.line_closed(line) {
            "fechada"
        } else {
            "aberta"
        };
        let about = format!(
            "{} • {kind}",
            count(self.line_points(line), "ponto", "pontos")
        );
        let faint = if on { ink } else { c.apoio };
        p.text(
            at(27.),
            Align2::LEFT_CENTER,
            about,
            FontId::proportional(11.),
            faint,
        );
        res
    }
    fn line_actions(&mut self, ui: &mut Ui) {
        let picked = self.picked_lines();
        title(
            ui,
            &match picked.len() {
                0 => "Linha escolhida".to_owned(),
                1 => "Esta linha".to_owned(),
                n => format!("{n} linhas escolhidas"),
            },
        );
        if picked.is_empty() {
            note(
                ui,
                "Clique em uma linha no desenho ou na lista. Depois arraste para mover só ela.",
            );
            return;
        }
        ui.horizontal(|ui| {
            self.look_cells(ui, &crate::looks::Target::Lines(picked.clone()));
        });
        let open = picked.iter().filter(|&&l| !self.line_closed(l)).count();
        #[rustfmt::skip]
        let actions = [
            (Do::Detach, "Tirar da peça", "Vira uma peça própria, no mesmo lugar", true),
            (Do::Copy, "Duplicar", "Outra linha igual na mesma peça", true),
            if open > 0 {
                (Do::Close, "Fechar", "Liga o fim ao começo", true)
            } else {
                (Do::Open, "Abrir", "Solta a linha no primeiro ponto", true)
            },
            (Do::Round, "Arredondar", "Todos os pontos da linha ficam suaves", true),
            (Do::Reverse, "Inverter sentido", "A lâmina percorre a linha ao contrário", true),
            (Do::Delete, "Apagar", "Apaga só o que está escolhido na lista (Delete)", true),
        ];
        let mut act = None;
        for row in actions.chunks(2) {
            ui.horizontal(|ui| {
                let cell = share(ui, 2, 30.);
                for &(what, name, tip, on) in row {
                    if push(ui, name, on, cell).on_hover_text(tip).clicked() {
                        act = Some(what);
                    }
                }
            });
        }
        match act {
            Some(Do::Detach) => self.detach_lines(),
            Some(Do::Copy) => self.copy_lines([5., 5.]),
            Some(Do::Close) => self.close_lines(true),
            Some(Do::Open) => self.close_lines(false),
            Some(Do::Round) => self.edit_lines(&picked, |c| {
                for i in 0..c.nodes.len() {
                    c.smooth(i);
                }
            }),
            Some(Do::Reverse) => self.edit_lines(&picked, crate::curves::Contour::reverse),
            Some(Do::Delete) => self.delete_lines(),
            None => {}
        }
    }
    fn point_actions(&mut self, ui: &mut Ui) {
        heading(ui, "Ponto");
        let (Some(mut at), Some((i, j, k))) = (self.selected_node(), self.pen.selected) else {
            note(
                ui,
                "Clique em um ponto para ajustar. Duplo clique na linha cria um, e o botão direito apaga.",
            );
            return;
        };
        let unit = self.settings.unit;
        let labels = [("X", "Posição horizontal"), ("Y", "Posição vertical")];
        if pair(ui, unit, labels, &mut at, -10_000. ..=10_000.).is_some() {
            self.change_node(NodeEdit::Move(at));
        }
        let (kind, curved, tail, end, first) = {
            let c = self.contour((i, j));
            let Some(n) = c.nodes.get(k) else {
                return;
            };
            let next = c.nodes[(k + 1) % c.nodes.len()];
            let last = !c.closed && k + 1 == c.nodes.len();
            (
                usize::from(n.incoming.is_some() || n.outgoing.is_some()),
                usize::from(n.outgoing.is_some() || next.incoming.is_some()),
                last,
                !c.closed && (k == 0 || last),
                !c.closed || k == 0,
            )
        };
        let mut pick = kind;
        if choice(ui, &mut pick, &[(0, "Canto"), (1, "Suave")]) {
            self.change_node([NodeEdit::Corner, NodeEdit::Smooth][pick]);
        }
        ui.horizontal(|ui| {
            let cell = share(ui, 2, 30.);
            if push(ui, "Cortar aqui", !end, cell)
                .on_hover_text("Abre a linha neste ponto")
                .clicked()
            {
                self.change_node(NodeEdit::Break);
            }
            if push(ui, "Apagar ponto", true, cell).clicked() {
                self.change_node(NodeEdit::Delete);
            }
        });
        if act_on(ui, !first, "Começar o corte aqui")
            .on_hover_text("A lâmina entra na linha por este ponto")
            .clicked()
        {
            self.refine_node(true);
        }
        title(ui, "Trecho depois do ponto");
        ui.add_enabled_ui(!tail, |ui| {
            ui.horizontal(|ui| {
                self.look_cells(ui, &crate::looks::Target::Edge((i, j), k));
            });
            let mut pick = curved;
            if choice(ui, &mut pick, &[(0, "Reta"), (1, "Curva")]) {
                self.change_node([NodeEdit::Line, NodeEdit::Curve][pick]);
            }
            if bar(ui, "Novo ponto no meio", !tail).clicked() {
                self.refine_node(false);
            }
        });
    }
    /// Tira os pontos que não mudam nada. O controle aceita um desvio maior, na hora.
    fn simplify_panel(&mut self, ui: &mut Ui) {
        heading(ui, "Simplificar pontos");
        let was = self.edit.slack;
        amount(
            ui,
            "Desvio aceito",
            &mut self.edit.slack,
            UNSEEN..=1.,
            "mm",
            2,
        );
        let slack = self.edit.slack;
        self.go_live(
            ui,
            "simplificar",
            "Tirar pontos que sobram",
            true,
            slack != was,
            |a| {
                a.edit.trimmed = a.simplify_lines(slack);
                Ok(())
            },
        );
        if self.live_on("simplificar") {
            note(ui, &spared(self.edit.trimmed));
        }
    }
    /// O mesmo, pelo menu Objeto.
    pub(crate) fn trim_points(&mut self) {
        let done = self.simplify_lines(UNSEEN);
        self.message = spared(done);
    }

    /// Altura e comprimento. Mudam também a onda escolhida.
    fn wave_fields(&mut self, ui: &mut Ui) {
        let was = self.util.wave;
        amount(ui, "Altura", &mut self.util.wave[0], 0.5..=100., "mm", 1);
        amount(
            ui,
            "Comprimento de cada volta",
            &mut self.util.wave[1],
            1. ..=200.,
            "mm",
            1,
        );
        if self.util.wave != was {
            self.reshape_wave();
        }
    }
    pub(super) fn tool_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        const TOOLS: [(Icon, &str, Tool); 9] = [
            (Icon::Line, "Linha", Tool::Line),
            (Icon::Polyline, "Polilinha", Tool::Polyline),
            (Icon::Curve, "Curva", Tool::Bezier),
            (Icon::Arc, "Arco", Tool::Arc),
            (Icon::ArcBend, "Arco por três pontos", Tool::ArcBend),
            (Icon::Wave, "Onda", Tool::Wave),
            (Icon::Zigzag, "Ziguezague", Tool::Zigzag),
            (Icon::Knife, "Faca", Tool::Knife),
            (Icon::Eraser, "Borracha", Tool::Erase),
        ];
        for row in TOOLS.chunks(5) {
            ui.horizontal(|ui| {
                let cell = share(ui, 5, 40.);
                for &(icon, name, tool) in row {
                    if icon_tile(ui, icon, name, true, self.tool == tool, cell) {
                        self.select_tool(tool);
                    }
                }
            });
        }
        self.arc_fields(ui);
        let Some((_, name, _)) = TOOLS.iter().find(|x| x.2 == self.tool) else {
            if self.chosen_arc().is_some() {
                return;
            }
            if let [i] = self.sel[..]
                && [WAVE, ZIGZAG].contains(&self.doc.shapes[i].name.as_str())
            {
                heading(ui, "Onda escolhida");
                self.wave_fields(ui);
                return;
            }
            note(
                ui,
                "Escolha uma ferramenta para ver os ajustes dela. As formas prontas têm os ajustes na seção Formas prontas.",
            );
            return;
        };
        heading(ui, name);
        match self.tool {
            Tool::Bezier | Tool::Polyline => {
                note(
                    ui,
                    if self.tool == Tool::Polyline {
                        "Clique em cada canto. Shift prende em ângulos de 45°. Duplo clique ou Enter conclui, e clicar no primeiro ponto fecha."
                    } else {
                        "Clique para um canto ou arraste para uma curva. Clicar no primeiro ponto fecha, Enter conclui, Backspace tira o último e Esc cancela."
                    },
                );
                let drawn = self.pen.draft.nodes.len();
                ui.horizontal(|ui| {
                    let cell = share(ui, 2, 30.);
                    if push(ui, "Concluir", drawn > 1, cell).clicked() {
                        self.finish_pen(false);
                    }
                    if push(ui, "Fechar", self.pen.draft.can_close(), cell).clicked() {
                        self.finish_pen(true);
                    }
                });
                if bar(ui, "Voltar um ponto", drawn > 0).clicked() {
                    self.pen.draft.nodes.pop();
                }
            }
            Tool::Erase => {
                amount(ui, "Tamanho", &mut self.eraser, 0.2..=100., "mm", 1);
                choice(
                    ui,
                    &mut self.util.square,
                    &[(false, "Redonda"), (true, "Quadrada")],
                );
                note(ui, "Apaga o pedaço da peça por onde passa.");
            }
            Tool::Knife => {
                choice(
                    ui,
                    &mut self.util.knife,
                    &[(0, "Reta"), (1, "Livre"), (2, "Retângulo"), (3, "Elipse")],
                );
                note(
                    ui,
                    "Arraste de um lado ao outro da peça. Com algo selecionado, só a seleção é cortada.",
                );
            }
            Tool::Wave | Tool::Zigzag => {
                note(
                    ui,
                    "Arraste do começo ao fim. Shift prende em ângulos de 45°.",
                );
                self.wave_fields(ui);
            }
            Tool::Line => note(
                ui,
                "Arraste do começo ao fim. A medida e o ângulo aparecem ao lado do ponteiro, e Shift prende em ângulos de 45°.",
            ),
            _ => {
                note(
                    ui,
                    if self.tool == Tool::Arc {
                        "Arraste do centro até o começo do arco. Depois mova a mão para abrir e clique para terminar. Shift prende de 15 em 15 graus."
                    } else {
                        "Arraste de uma ponta à outra. Depois mova a mão para curvar e clique para terminar."
                    },
                );
                title(ui, "Terminar");
                choice(
                    ui,
                    &mut self.util.arc_end,
                    &[
                        (Ending::Open, "Aberto"),
                        (Ending::Chord, "Fechado"),
                        (Ending::Slice, "Fatia"),
                    ],
                );
            }
        }
    }
}
fn spared([was, now]: [usize; 2]) -> String {
    if was == now {
        "Nenhum ponto sobrando".into()
    } else {
        format!("De {} para {now}", count(was, "ponto", "pontos"))
    }
}
