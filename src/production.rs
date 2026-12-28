// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::icons::Icon;
use crate::shell::edit_sections::{
    amount, bar, choice, dropdown, entry, icon_tile, push, share, title,
};
use crate::ui::*;
use egui::{Ui, Vec2};

#[derive(Clone, Copy)]
enum Replication {
    Side {
        axis: usize,
        sign: f64,
        mirror: bool,
    },
    Rotate(f64),
}

impl App {
    fn replicate_selection(&mut self, mode: Replication, count: usize) -> Result<()> {
        let frame = self.bbox().context("Selecione as peças para replicar")?;
        ensure!(
            (1..=100).contains(&count) && self.sel.len() * count <= 5000,
            "Limite de 5.000 peças"
        );
        let center = frame.center();
        let mut next = self.doc.shapes.iter().map(|s| s.group).max().unwrap_or(0);
        let mut copies = Vec::new();
        for index in 1..=count {
            let mut groups = std::collections::BTreeMap::new();
            for mut item in self.chosen() {
                if item.group != 0 {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        groups.entry(item.group)
                    {
                        next = next.checked_add(1).context("Limite de grupos atingido")?;
                        entry.insert(next);
                    }
                    item.group = groups[&item.group];
                }
                match mode {
                    Replication::Side { axis, sign, mirror } => {
                        let delta = sign * (frame.size()[axis] + self.gap) * index as f64;
                        item.transform(|mut p| {
                            if mirror {
                                p[axis] = 2. * center[axis] - p[axis];
                            }
                            p[axis] += delta;
                            p
                        });
                    }
                    Replication::Rotate(step) => {
                        ensure!(step.is_finite(), "Ângulo inválido");
                        item.rotate(center, step * index as f64);
                    }
                }
                copies.push(item);
            }
        }
        self.add(copies, false);
        Ok(())
    }

    /// Espaço entre as cópias e quantidade, em qualquer dos quatro lados.
    pub(crate) fn copies_beside(&mut self, ui: &mut Ui) {
        entry(ui, "Espaço", &mut self.gap, 0. ..=100., "mm", 2);
        let id = ui.make_persistent_id("copias");
        let (mut total, mut mirror) = ui.data_mut(|d| d.get_temp(id)).unwrap_or((1_usize, false));
        entry(ui, "Cópias", &mut total, 1.0..=100., "", 0);
        ui.check(&mut mirror, "Espelhar cada cópia");
        ui.horizontal(|ui| {
            let size = share(ui, 4, 34.);
            for (axis, sign, icon, side) in [
                (0, -1., Icon::ArrowLeft, "à esquerda"),
                (0, 1., Icon::ArrowRight, "à direita"),
                (1, -1., Icon::ArrowUp, "acima"),
                (1, 1., Icon::ArrowDown, "abaixo"),
            ] {
                let on = ui.is_enabled();
                if icon_tile(ui, icon, &format!("Repetir {side}"), on, false, size) {
                    self.run(|a| {
                        a.replicate_selection(Replication::Side { axis, sign, mirror }, total)
                    });
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, (total, mirror)));
    }
    pub(crate) fn copies_grid(&mut self, ui: &mut Ui) {
        let was = (self.cols, self.rows, self.gap);
        entry(ui, "Colunas", &mut self.cols, 1.0..=100., "", 0);
        entry(ui, "Linhas", &mut self.rows, 1.0..=100., "", 0);
        entry(ui, "Espaço", &mut self.gap, 0. ..=100., "mm", 2);
        let moved = was != (self.cols, self.rows, self.gap);
        let on = ui.is_enabled();
        self.go_live(ui, "cópias em grade", "Repetir em grade", on, moved, |a| {
            let b = a.bbox().context("Selecione as peças para repetir")?;
            a.repeat(b)
        });
    }
    /// Cópias giradas no centro da seleção, com passo livre.
    pub(crate) fn copies_around(&mut self, ui: &mut Ui) {
        let id = ui.make_persistent_id("custom_rotation");
        let (mut step, mut count) = ui.data_mut(|d| d.get_temp(id)).unwrap_or((30_f64, 3_usize));
        let was = (step, count);
        entry(
            ui,
            "Ângulo entre as cópias",
            &mut step,
            -360. ..=360.,
            "°",
            1,
        );
        entry(ui, "Cópias", &mut count, 1.0..=100., "", 0);
        let (on, moved) = (ui.is_enabled(), was != (step, count));
        let label = "Repetir em círculo";
        self.go_live(ui, "cópias em círculo", label, on, moved, |a| {
            a.replicate_selection(Replication::Rotate(step), count)
        });
        ui.data_mut(|d| d.insert_temp(id, (step, count)));
    }

    pub fn pro(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
        // Curvar não usa espaço entre peças.
        let spaced = self.panel != Panel::Warp;
        let gap_moved = spaced
            && entry(
                ui,
                "Espaço entre as peças",
                &mut self.gap,
                0.1..=100.,
                "mm",
                2,
            );
        if self.sel.is_empty() {
            note(ui, "Selecione as peças para organizar.");
            if bar(ui, "Selecionar tudo", true).clicked() {
                self.all()
            }
        }
        let enabled = !self.sel.is_empty();
        ui.add_enabled_ui(enabled, |ui| self.vector_operations(ui, gap_moved));
        if self.panel == Panel::Pro {
            ui.add_enabled_ui(!self.sel.is_empty(), |ui| {
                for (name, build) in [
                    (
                        "Repetir ao lado",
                        App::copies_beside as fn(&mut App, &mut Ui),
                    ),
                    ("Repetir em grade", App::copies_grid),
                    ("Repetir em círculo", App::copies_around),
                ] {
                    egui::CollapsingHeader::new(name)
                        .id_salt(("repetir", name))
                        .default_open(true)
                        .show_unindented(ui, |ui| build(self, ui));
                }
            });
            self.panel_exports(ui);
        }
    }
    fn vector_operations(&mut self, ui: &mut Ui, gap_moved: bool) {
        let ui_on = ui.is_enabled();
        if self.panel == Panel::Pro {
            heading(ui, "Aproveitar o material");
            if primary(ui, "Encaixar peças…") {
                self.open_nesting();
            }
            let rectangles = bar(ui, "Encaixe simples, por caixas", true)
                .on_hover_text("Na hora, sem procurar: cada peça ocupa um retângulo.")
                .clicked();
            if rectangles {
                self.run(|a| {
                    let mut items = a.chosen();
                    arrange(&mut items, a.doc.size, a.gap, false)?;
                    let indices: std::collections::HashSet<_> = a.sel.iter().copied().collect();
                    for (i, s) in a.doc.shapes.iter().enumerate() {
                        if indices.contains(&i) || s.hidden {
                            continue;
                        }
                        let b = s.bbox();
                        ensure!(
                            !items.iter().any(|item| {
                                let r = item.bbox();
                                (0..2).all(|j| r.max[j] > b.min[j] && r.min[j] < b.max[j])
                            }),
                            "Inclua as peças que ocupam a área de encaixe"
                        );
                    }
                    a.replace(items);
                    Ok(())
                })
            }
            let label = "Gerar linhas de depilação";
            self.go_live(ui, "depilação", label, ui_on, gap_moved, |a| {
                let s = weed(&a.chosen(), a.gap)?;
                a.add(vec![s], false);
                Ok(())
            });
        }
        if self.panel == Panel::Pro {
            heading(ui, "Preencher com linhas");
            let moved = gap_moved | entry(ui, "Ângulo", &mut self.angle, -360. ..=360., "°", 2);
            self.go_live(ui, "hachura", "Hachurar", ui_on, moved, |a| {
                let lines = a
                    .chosen()
                    .iter()
                    .map(|s| editing::hatch(s, a.gap, a.angle))
                    .collect::<Result<Vec<_>>>()?;
                a.add(lines, false);
                Ok(())
            });
        }
        if matches!(self.panel, Panel::Pro | Panel::Rhinestones) {
            heading(ui, "Strass");
            let moved = gap_moved
                | entry(
                    ui,
                    "Diâmetro da pedra",
                    &mut self.diameter,
                    0.5..=50.,
                    "mm",
                    2,
                );
            let label = "Strass no contorno";
            self.go_live(ui, "strass no contorno", label, ui_on, moved, |a| {
                let s = stones(&a.chosen(), a.diameter, a.gap)?;
                a.add(vec![s], false);
                Ok(())
            });
            for (key, label, hex) in [
                ("strass em grade", "Grade de strass", false),
                ("strass hexagonal", "Grade hexagonal", true),
            ] {
                self.go_live(ui, key, label, ui_on, moved, |a| {
                    let s = stone_grid(&a.chosen(), a.diameter, a.gap, hex)?;
                    a.add(vec![s], false);
                    Ok(())
                });
            }
        }
        if self.panel == Panel::Rhinestones {
            self.gem_controls(ui);
        }
        if !matches!(self.panel, Panel::Pro | Panel::Warp) {
            return;
        }
        heading(ui, "Curvar");
        if !self.live_on("curvar") {
            self.warp = 0.;
        }
        let moved = amount(ui, "Curvar", &mut self.warp, -200. ..=200., "mm", 1);
        let height = self.warp;
        self.live("curvar", moved && ui_on, |a| {
            if height != 0. {
                let b = a.bbox().context("Selecione uma peça")?;
                let wave = |[x, y]: Pt| {
                    let t = (x - b.min[0]) / b.size()[0].max(0.01);
                    // O meio sobe e as pontas descem: a peça fica onde está.
                    [x, y - height * ((t * std::f64::consts::PI).sin() - 0.5)]
                };
                a.change(|s| {
                    if s.raster.is_some() {
                        if let Ok(bent) = crate::warp::warp_image(s, &wave) {
                            *s = bent;
                        }
                        return;
                    }
                    for path in &mut s.paths {
                        let mut dense = vec![path[0]];
                        for edge in path.windows(2) {
                            let parts =
                                (distance(edge[0], edge[1]) / 2.).ceil().clamp(1., 300.) as usize;
                            for j in 1..parts {
                                dense.push(std::array::from_fn(|i| {
                                    edge[0][i] + (edge[1][i] - edge[0][i]) * j as f64 / parts as f64
                                }))
                            }
                            dense.push(edge[1]);
                        }
                        *path = dense;
                    }
                    s.transform(wave);
                });
            }
            Ok(())
        });
        self.live_foot(ui, "curvar");
    }
    pub fn panel_exports(&mut self, ui: &mut Ui) {
        ui.separator();
        if self.panel != Panel::Data {
            self.tile_panel(ui);
        }
        if self.panel == Panel::Tiles {
            return;
        }
        heading(ui, "Dados variáveis");
        self.data_panel(ui);
    }
    pub fn cut(&mut self, ui: &mut Ui) {
        heading(ui, "O que cortar");
        self.marks_notice(ui);
        self.fleet.setup.filters(ui, &self.doc);
        let cut_doc = self.cut_document();
        let paths = plotter::selected_paths(&cut_doc, &self.send_setup());
        note(
            ui,
            &format!(
                "{} • {:.2} m com as passadas",
                crate::ui::count(paths.len(), "caminho", "caminhos"),
                plotter::travel_mm(&cut_doc, &self.send_setup()) / 1000.
            )
            .replace('.', ","),
        );
        self.stage_slider(ui);

        if !self.sel.is_empty() {
            heading(ui, "Ação da seleção");
            let mut action = self.doc.shapes[self.sel[0]].action;
            let options =
                [Action::Cut, Action::Score, Action::Draw, Action::Print].map(|a| (a, a.name()));
            // O filtro logo acima usa as mesmas opções: o nome separa os dois controles.
            if ui
                .push_id("seleção", |ui| choice(ui, &mut action, &options))
                .inner
            {
                self.change(|s| s.action = action)
            }
            title(ui, "Suporte da seleção");
            let first = self.doc.shapes[self.sel[0]].send_holder;
            let same = |&i: &usize| self.doc.shapes[i].send_holder == first;
            // Com suportes diferentes na seleção, nenhum fica marcado.
            let mut holder = if self.sel.iter().all(same) {
                first
            } else {
                u8::MAX
            };
            let options = [(0, "Da etapa"), (1, "Suporte 1"), (2, "Suporte 2")];
            if choice(ui, &mut holder, &options) {
                self.change(|s| s.send_holder = holder);
            }
            title(ui, "Escolher também");
            ui.horizontal(|ui| {
                let size = share(ui, 2, 30.);
                for (label, by_color) in [("Mesma cor", true), ("Mesma camada", false)] {
                    if push(ui, label, true, size).clicked() {
                        let first = &self.doc.shapes[self.sel[0]];
                        self.sel = self
                            .doc
                            .shapes
                            .iter()
                            .enumerate()
                            .filter(|(_, s)| {
                                !s.locked
                                    && !s.hidden
                                    && (if by_color {
                                        s.color == first.color
                                    } else {
                                        s.layer == first.layer
                                    })
                            })
                            .map(|(i, _)| i)
                            .collect();
                    }
                }
            });
        } else {
            note(
                ui,
                "Clique na prévia para selecionar peças. Use Shift para selecionar várias.",
            )
        }
        ui.separator();
        heading(ui, "Ficha de produção");
        let mut material = self.doc.material.clone();
        ui.add(
            egui::TextEdit::singleline(&mut material)
                .desired_width(f32::INFINITY)
                .min_size(egui::vec2(0., 28.))
                .vertical_align(egui::Align::Center)
                .hint_text("Nome do material"),
        );
        let (mut blade, mut pressure, mut speed, mut passes) = (
            self.doc.blade,
            self.doc.pressure,
            self.doc.speed,
            self.doc.passes,
        );
        let machines: std::collections::BTreeSet<_> = self
            .materials
            .iter()
            .map(|m| &m.machine)
            .filter(|m| !m.is_empty())
            .cloned()
            .collect();
        if machines.is_empty() {
            note(
                ui,
                "Perfis genéricos. Confira os ajustes e faça um corte de teste.",
            );
        } else {
            let current = "Máquina atual";
            let shown = if self.machine.is_empty() {
                current.to_owned()
            } else {
                plotter::model_name(&self.machine)
            };
            dropdown(ui, "Perfis de", &shown, |ui| {
                ui.selectable_value(&mut self.machine, String::new(), current);
                for name in machines {
                    let label = plotter::model_name(&name);
                    ui.selectable_value(&mut self.machine, name, label);
                }
            });
        }
        let (mut keep, mut import, mut erase) = (false, false, None);
        let undo = ui.make_persistent_id("material-apagado");
        dropdown(ui, "Perfil", "Carregar perfil de material", |ui| {
            for (i, m) in self.materials.iter().enumerate() {
                if !m.applies_to(self.material_machine()) {
                    continue;
                }
                ui.push_id(i, |ui| {
                    if ui.selectable_label(material == m.name, &m.name).clicked() {
                        material = m.name.clone();
                        blade = m.blade;
                        pressure = m.pressure;
                        speed = m.speed;
                        passes = m.passes;
                    }
                });
            }
        });
        ui.horizontal(|ui| {
            let size = share(ui, 2, 30.);
            keep = push(ui, "Guardar este material", true, size)
                .on_hover_text(
                    "Guarda nome, lâmina, força, velocidade e passadas para esta máquina",
                )
                .clicked();
            import = push(ui, "Importar tabela (CSV)…", true, size)
                .on_hover_text("Colunas: nome;maquina;lamina;forca;velocidade;passadas")
                .clicked();
        });
        if let Some(own) = self.own_material()
            && bar(ui, "Apagar este material", true)
                .on_hover_text("Tira da lista o material que você guardou. Dá para desfazer.")
                .clicked()
        {
            erase = Some(own.clone());
        }
        if let Some(gone) = ui.data(|d| d.get_temp::<crate::import::Material>(undo))
            && bar(ui, &format!("Desfazer: “{}”", gone.name), true).clicked()
        {
            ui.data_mut(|d| d.remove::<crate::import::Material>(undo));
            self.run(|a| a.return_material(gone));
        }
        amount(ui, "Lâmina", &mut blade, 0. ..=10., "", 0);
        let model = &self.fleet.setup.model;
        let most = [
            f64::from(plotter::force_max(model)),
            plotter::speed_max(model),
        ];
        amount(ui, "Força", &mut pressure, 1. ..=most[0], "", 0);
        amount(
            ui,
            "Velocidade",
            &mut speed,
            crate::speed::MIN..=most[1],
            "",
            1,
        );
        amount(ui, "Passadas", &mut passes, 1. ..=10., "", 0);
        if (blade, pressure, speed, passes)
            != (
                self.doc.blade,
                self.doc.pressure,
                self.doc.speed,
                self.doc.passes,
            )
            || material != self.doc.material
        {
            self.checkpoint();
            self.doc.material = material;
            self.doc.blade = blade;
            self.doc.pressure = pressure;
            self.doc.speed = speed;
            self.doc.passes = passes
        }
        if keep {
            self.run(App::keep_material);
        }
        if let Some(item) = erase {
            self.run(|a| a.drop_material(&item));
            if self.error.is_none() {
                ui.data_mut(|d| d.insert_temp(undo, item));
            }
        }
        if import {
            self.run(App::import_materials);
        }
        note(
            ui,
            "Os filtros controlam a prévia e o envio. O HPGL exporta todas as operações visíveis.",
        );
        if bar(ui, "Exportar HPGL (.plt)…", true).clicked() {
            self.run(|a| a.save("plt", true))
        }
        ui.separator();
        self.plotter_panel(ui);
    }
}
impl eframe::App for App {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.end_recovery();
        let _ = self.save_preferences();
        self.leave_update();
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.filter_input(ctx, input);
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.pressing = ctx.input(|i| i.pointer.primary_down());
        self.held &= self.pressing;
        self.follow_mat();
        if ctx.cumulative_pass_nr() == 1 && self.settings.maximized.unwrap_or(true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.confirm_exit {
            self.finish_inline(false);
            if self.data_task.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.message = "Aguarde a geração do lote ou cancele antes de fechar.".into();
            } else if self.work.busy() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.message = "Aguarde o trabalho em andamento antes de fechar.".into();
            } else if self.fleet.busy() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.error = Some(
                    "A máquina ainda está trabalhando. Espere ela terminar antes de fechar.".into(),
                );
            } else if !self.allow_exit() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose)
            } else {
                self.confirm_exit = true
            }
            // Quem desistiu de fechar não quer o programa abrindo sozinho depois.
            self.restart &= self.confirm_exit;
        }
        motion::apply(ctx, self.settings.animated());
        self.tick_work(ctx);
        self.render(ctx);
        self.autosave_preferences(ctx);
        self.tick_recovery(ctx);
        #[cfg(feature = "ui-preview")]
        if std::env::var_os("CISNEL_PREVIEW").is_some() {
            self.preview_screen(ctx);
        }
    }
}
impl App {
    /// A base automática acompanha o tamanho da folha.
    pub(crate) fn follow_mat(&mut self) {
        let setup = &self.fleet.setup;
        if setup.auto_mat || !plotter::mat_serves(&setup.model, &setup.mat) {
            let mat = plotter::auto_mat(&self.fleet.setup.model, self.doc.size);
            if self.fleet.setup.mat != mat {
                self.fleet.setup.mat = mat.into();
            }
        }
    }
    /// Teclas trocadas pela pessoa e letras fora dos campos de número.
    pub(crate) fn filter_input(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.settings.catch_key(&mut input.events) {
            return;
        }
        let typing = ctx.wants_keyboard_input();
        keys::translate(
            &mut input.events,
            &self.settings.keys,
            self.arte.open,
            typing,
        );
        keys::numbers_only(ctx, &mut input.events);
    }
    pub fn render(&mut self, ctx: &egui::Context) {
        keys::sync(&self.settings.keys, self.arte.open);
        self.help_keys(ctx);
        theme::apply(
            ctx,
            self.desktop.tema,
            self.settings.glass.unwrap_or(true) && crate::glass::works(),
        );
        theme::backdrop(ctx);
        for done in self.fleet.poll(ctx) {
            self.message = done.text.clone();
            // Fora do Enviar o aviso de falha passaria despercebido.
            if done.failed && self.panel != Panel::Cut {
                self.error = Some(format!("{}\n\n{}", done.text, done.job));
            }
            self.jobs_log.push(format!("{} • {}", done.job, done.text));
        }
        self.clip_requests(ctx);
        self.sync_studio();
        self.areas.prune(&self.doc);
        if !self.background_open() && !self.finder.open && !self.help.asking && !self.help.book {
            self.shortcuts(ctx);
        }
        let dropped = self.background_drop(ctx);
        let taken = !dropped.is_empty() && self.converter_drop(&dropped);
        for f in dropped.into_iter().filter(|_| !taken) {
            if let Some(path) = f.path {
                if self.studio_drop(&path) {
                    continue;
                }
                // Projeto e STUDIO3 abrem à parte. O resto entra no desenho em curso.
                let apart = path.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("studio3") || output::is_project(&e.to_string_lossy())
                });
                let merge = !apart && !self.pristine();
                self.run(|a| a.load_later(path, merge))
            }
        }
        motion::screen(ctx, (self.desktop.home, self.workspace.library));
        self.home_visit();
        self.top(ctx);
        if self.desktop.home {
            self.welcome(ctx)
        } else if self.workspace.library {
            self.library(ctx)
        } else if self.arte.open {
            self.studio(ctx)
        } else {
            self.editor(ctx)
        }
        self.guide_window(ctx);
        self.board_windows(ctx);
        self.marks_window(ctx);
        self.converter_window(ctx);
        self.nesting_window(ctx);
        self.checker_window(ctx);
        self.background_window(ctx);
        self.data_progress(ctx);
        self.display_error(ctx);
        self.finder_window(ctx);
        self.help_layer(ctx);
        drop_hint(ctx);
        theme::focus_ring(ctx);
        self.publish_copy(ctx);
        crate::glass::behind_windows(ctx);
    }
    fn display_error(&mut self, ctx: &egui::Context) {
        if let Some(message) = self.error.clone() {
            egui::Window::new("Não foi possível concluir")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(420.);
                    ui.label(message);
                    if primary(ui, "Fechar") {
                        self.error = None
                    }
                });
        }
    }
}
/// Aviso enquanto um arquivo está sobre a janela.
fn drop_hint(ctx: &egui::Context) {
    let over = ctx.input(|i| i.raw.hovered_files.len());
    let k = motion::fade(ctx, egui::Id::new("soltar arquivo"), over > 0);
    if k <= 0. {
        return;
    }
    let c = theme::of(ctx);
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("soltar arquivo"));
    let mut p = ctx.layer_painter(layer);
    p.set_opacity(k);
    let r = ctx.screen_rect().shrink(14.);
    let edge = egui::Stroke::new(3_f32, c.primaria);
    let fill = c.tinta_ativa.gamma_multiply(0.55);
    p.rect(r, 18, fill, edge, egui::StrokeKind::Inside);
    let text = p.layout_no_wrap("Solte para abrir".into(), theme::titulo(20.), c.ativo);
    let tag = egui::Rect::from_center_size(r.center(), text.size() + egui::vec2(44., 24.));
    p.rect_filled(tag, 14, c.painel);
    p.galley(tag.center() - text.size() / 2., text, c.ativo);
}
#[cfg(feature = "ui-preview")]
impl App {
    // Render actual windows after egui has measured and positioned floating panels.
    fn preview_screen(&mut self, ctx: &egui::Context) {
        let frame = ctx.cumulative_pass_nr();
        if frame > 120 {
            self.confirm_exit = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let capture = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = capture {
            let name = if self.panel == Panel::Layers {
                "camadas"
            } else if self.panel == Panel::Media && self.media.tiled {
                "midia-paineis"
            } else if self.panel == Panel::Media {
                "midia"
            } else if self.panel == Panel::Tiles {
                "paineis"
            } else if self.panel == Panel::Cut {
                if self.desktop.send_standard {
                    "enviar-padrao"
                } else {
                    "enviar"
                }
            } else if self.desktop.home {
                "inicio"
            } else if self.workspace.library {
                "biblioteca"
            } else if self.desktop.inspector && self.panel == Panel::Page {
                "pagina"
            } else if self.desktop.inspector && self.panel == Panel::Paint {
                "preencher"
            } else if self.desktop.tema != theme::Tema::Pluma {
                "desenho"
            } else {
                "desenho-claro"
            };
            let mut dir = PathBuf::from("target/validation-art");
            if let Ok(size) = std::env::var("CISNEL_PREVIEW")
                && matches!(size.as_str(), "1366x768" | "1920x1080")
            {
                dir.push(size);
            }
            fs::create_dir_all(&dir).unwrap();
            let pixels: Vec<_> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            image::save_buffer(
                dir.join(format!("{name}.png")),
                &pixels,
                img.width() as u32,
                img.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            match name {
                "desenho" => {
                    self.desktop.inspector = true;
                    self.panel = Panel::Page;
                }
                "pagina" => {
                    self.panel = Panel::Paint;
                }
                "preencher" => {
                    self.desktop.inspector = false;
                    self.panel = Panel::Page;
                    self.desktop.tema = theme::Tema::Pluma;
                    self.doc.size = [210., 297.];
                    for s in &mut self.doc.shapes {
                        s.translate([-47., 0.]);
                    }
                    self.sel.clear();
                }
                "desenho-claro" => {
                    self.desktop.tema = theme::Tema::Carbono;
                    self.doc.size = [304.8; 2];
                    for s in &mut self.doc.shapes {
                        s.translate([47., 0.]);
                    }
                    self.workspace.library = true;
                    let examples = dir.join("exemplos");
                    fs::create_dir_all(&examples).unwrap();
                    fs::write(examples.join("Flor.svg"), output::svg(&self.doc)).unwrap();
                    self.remember_file(&examples.join("Flor.svg"));
                    self.workspace.list(examples).unwrap();
                    self.desktop.home = true;
                    self.workspace.library = false;
                }
                "inicio" => {
                    self.desktop.home = false;
                    self.workspace.library = true;
                }
                "biblioteca" => {
                    self.workspace.library = false;
                    self.panel = Panel::Layers;
                    self.desktop.inspector = true;
                    self.doc.layer_names.insert(1, "Ilustração".into());
                }
                "camadas" => {
                    self.panel = Panel::Media;
                    self.media.split = true;
                }
                "midia" => {
                    self.tile = [155., 155.];
                    self.overlap = 4.;
                    self.media.tiled = true;
                }
                "midia-paineis" => {
                    self.media.tiled = false;
                    self.panel = Panel::Tiles;
                }
                "enviar" => self.desktop.send_standard = true,
                "paineis" => {
                    self.panel = Panel::Cut;
                }
                _ => {
                    self.confirm_exit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if frame % 8 == 6 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()))
        }
        ctx.request_repaint();
    }
}

/// A área menos uma margem em volta. Primeiro sai o detalhe menor que um centésimo de
/// milímetro, que em um recorte de imagem são milhares de pontos.
pub(crate) fn shrink(area: &geo::MultiPolygon<f64>, by: f64) -> geo::MultiPolygon<f64> {
    use geo::{Buffer, Simplify};
    area.simplify(0.01).buffer(-by)
}
/// Onde a linha horizontal `y` cruza as bordas da área, da esquerda para a direita.
fn crossings(area: &geo::MultiPolygon<f64>, y: f64) -> Vec<f64> {
    let mut out: Vec<f64> = (area.iter())
        .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
        .flat_map(|l| l.lines())
        .filter(|l| (l.start.y > y) != (l.end.y > y))
        .map(|l| l.start.x + (y - l.start.y) * l.dx() / l.dy())
        .collect();
    out.sort_by(f64::total_cmp);
    out
}

pub(crate) fn stone_grid(shapes: &[Shape], diameter: f64, gap: f64, hex: bool) -> Result<Shape> {
    let b = bounds(shapes).ok_or_else(|| anyhow::anyhow!("Selecione uma peça"))?;
    let r = diameter / 2.;
    let step = diameter + gap;
    let dy = if hex { step * 3f64.sqrt() / 2. } else { step };
    let cols = ((b.max[0] - b.min[0]) / step).ceil() as usize;
    let rows = ((b.max[1] - b.min[1]) / dy).ceil() as usize;
    ensure!(
        cols.saturating_mul(rows).saturating_mul(shapes.len()) <= 500000,
        "Reduza a seleção ou aumente o espaçamento"
    );
    let regions: Vec<_> = shapes.iter().map(|s| shrink(&s.polygons(), r)).collect();
    let mut paths = vec![];
    for row in 0..rows {
        let y = b.min[1] + r + 0.00001 + dy * row as f64;
        let inside: Vec<Vec<f64>> = regions.iter().map(|m| crossings(m, y)).collect();
        for col in 0..cols {
            let x = b.min[0]
                + r
                + 0.00001
                + step * (col as f64 + if hex && row % 2 == 1 { 0.5 } else { 0. });
            // Com um número ímpar de bordas à esquerda, o ponto está dentro.
            if inside
                .iter()
                .any(|xs| xs.partition_point(|&edge| edge < x) % 2 == 1)
            {
                ensure!(paths.len() < 10000, "Limite de 10.000 pedras");
                paths.push(radial(
                    Bounds {
                        min: [x, y],
                        max: [x, y],
                    }
                    .pad(r),
                    24,
                    false,
                ));
            }
        }
    }
    ensure!(
        !paths.is_empty(),
        "Selecione contornos fechados maiores que a pedra"
    );
    Ok(Shape::new("Grade de strass", paths, TEAL))
}

#[test]
fn replicate_common_center_and_groups() -> Result<()> {
    let mut app = App::default();
    let mut left = Shape::new("A", vec![Bounds::between([0.; 2], [2.; 2]).rect()], INK);
    left.group = 4;
    let mut right = left.clone();
    right.translate([8., 0.]);
    app.doc.shapes = vec![left, right];
    app.sel = vec![0, 1];
    app.gap = 1.;
    app.replicate_selection(
        Replication::Side {
            axis: 0,
            sign: -1.,
            mirror: true,
        },
        1,
    )?;
    assert_eq!(app.doc.shapes[2].bbox().min, [-3., 0.]);
    assert_eq!(app.doc.shapes[3].bbox().min, [-11., 0.]);
    assert_eq!(app.doc.shapes[2].group, app.doc.shapes[3].group);
    assert_ne!(app.doc.shapes[2].group, 4);
    app.sel = vec![0, 1];
    app.replicate_selection(Replication::Rotate(45.), 3)?;
    assert_eq!(app.sel.len(), 6);
    assert!(distance(app.doc.shapes[6].bbox().center(), [5., -3.]) < 1e-6);
    assert_ne!(app.doc.shapes[6].group, app.doc.shapes[4].group);
    app.history(true);
    assert_eq!(app.doc.shapes.len(), 4);
    app.sel = vec![0, 1];
    app.replicate_selection(Replication::Rotate(-30.), 4)?;
    assert_eq!(app.sel.len(), 8);
    assert!(distance(app.doc.shapes[8].bbox().center(), [5., 5.]) < 1e-6);
    assert_eq!(app.doc.shapes[8].group, app.doc.shapes[9].group);
    assert_ne!(app.doc.shapes[8].group, app.doc.shapes[10].group);
    Ok(())
}
