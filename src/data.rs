// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::io::Write;
#[path = "data_fields.rs"]
mod fields;
use fields::MergeCache;

#[derive(Clone, Default)]
pub struct Table {
    headers: Vec<String>,
    records: Arc<Vec<csv::StringRecord>>,
    current: usize,
    first: usize,
    last: usize,
    name_column: usize,
    format: usize,
    image_folder: Option<PathBuf>,
    parameters: [Option<usize>; 5],
}
impl Table {
    fn read(data: &[u8]) -> Result<Self> {
        let data = data.strip_prefix(&[239, 187, 191]).unwrap_or(data);
        let first = data.split(|&b| b == 10).next().unwrap_or_default();
        let mut quoted = false;
        let mut counts = [0; 3];
        let choices = *b",;\t";
        for &b in first {
            if b == b'"' {
                quoted = !quoted;
            }
            if !quoted && let Some(i) = choices.iter().position(|&v| v == b) {
                counts[i] += 1;
            }
        }
        let delimiter = choices[(0..3).max_by_key(|&i| counts[i]).unwrap()];
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .from_reader(data);
        let mut headers = Vec::new();
        for name in reader.headers()? {
            let key = name.trim().to_owned();
            ensure!(
                !key.is_empty() && !key.contains(['{', '}']) && !headers.contains(&key),
                "Cabeçalho vazio, repetido ou com chaves: {key}"
            );
            headers.push(key);
        }
        let mut records = Vec::new();
        for row in reader.records() {
            ensure!(records.len() < 500, "Máximo de 500 registros por lote.");
            records.push(row?);
        }
        ensure!(!records.is_empty(), "O arquivo não tem registros.");
        Ok(Self {
            headers,
            first: 1,
            last: records.len(),
            records: Arc::new(records),
            ..Default::default()
        })
    }
    fn interval(&self) -> Result<std::ops::Range<usize>> {
        ensure!(
            self.first > 0 && self.first <= self.last && self.last <= self.records.len(),
            "Intervalo de registros inválido."
        );
        Ok(self.first - 1..self.last)
    }

    fn job_name(&self, index: usize) -> String {
        let prefix = format!("Registro {:03}", index + 1);
        let field = self.records[index]
            .get(self.name_column)
            .unwrap_or_default();
        let value = field.split_whitespace().collect::<Vec<_>>().join(" ");
        if value.is_empty() {
            prefix
        } else {
            format!("{prefix} · {}", value.chars().take(80).collect::<String>())
        }
    }

    fn missing<'a>(&self, templates: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
        let mut missing = std::collections::BTreeSet::new();
        for mut text in templates {
            while let Some((_, tail)) = text.split_once('{') {
                let Some((field, rest)) = tail.split_once('}') else {
                    break;
                };
                if !field.is_empty() && !self.headers.iter().any(|h| h == field) {
                    missing.insert(field);
                }
                text = rest;
            }
        }
        missing.into_iter().collect()
    }

    fn warn_missing<'a>(&self, ui: &mut egui::Ui, templates: impl IntoIterator<Item = &'a str>) {
        let names = self.missing(templates);
        if !names.is_empty() {
            let summary = names
                .iter()
                .take(6)
                .map(|s| format!("{{{s}}}"))
                .collect::<Vec<_>>()
                .join(", ");
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "Campos sem coluna ({}). Permanecerão como texto no resultado. {summary}",
                    names.len()
                ),
            );
        }
    }

    fn fill(&self, template: &str, index: usize) -> Result<Option<String>> {
        let row = self.records.get(index).context("Registro inexistente")?;
        let mut out = String::new();
        let mut rest = template;
        let mut matched = false;
        while let Some((before, tail)) = rest.split_once('{') {
            let Some((name, after)) = tail.split_once('}') else {
                break;
            };
            out.push_str(before);
            if let Some(col) = self.headers.iter().position(|h| h == name) {
                let value = &row[col];
                ensure!(
                    out.len() + value.len() <= 65536,
                    "Texto expandido muito longo."
                );
                out.push_str(value);
                matched = true;
            } else {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
            rest = after;
        }
        out.push_str(rest);
        Ok(matched.then_some(out))
    }
}

type Placements = std::collections::BTreeMap<usize, Box<dyn Fn(Pt) -> Pt>>;

impl Table {
    fn merge_record(
        &self,
        index: usize,
        template: &Doc,
        cache: &mut MergeCache,
        fonts: &resvg::usvg::Options<'_>,
    ) -> Result<Doc> {
        let mut doc = template.clone();
        let mut matched = self.apply_parameters(index, &mut doc)?;
        let mut result = Vec::new();
        for (slot, mut s) in doc.shapes.into_iter().enumerate() {
            if let Some(field) = s.image_field.take() {
                matched = true;
                let Some(raster) = self.photo(index, &field, cache)? else {
                    continue;
                };
                s.raster = Some(raster);
                s.undyed = None;
            } else if let Some(old) = &s.text
                && let Some(value) = self.fill(&old.content, index)?
            {
                matched = true;
                if value.trim().is_empty() {
                    continue;
                }
                let mut new = old.clone();
                new.content = value;
                let mut rendered = typography::render_with(fonts, &new, s.color)?;
                // All rows use the same immutable template, including its affine transforms.
                if let std::collections::btree_map::Entry::Vacant(entry) =
                    cache.placements.entry(slot)
                {
                    let reference = typography::render_with(fonts, old, s.color)?;
                    let map = typography::placement(&reference, &s).context(
                        "O texto do modelo foi deformado. Recrie o campo antes de gerar o lote.",
                    )?;
                    entry.insert(Box::new(map));
                }
                rendered.transform(&cache.placements[&slot]);
                s.text = rendered.text;
                s.name = rendered.name;
                s.curves = rendered.curves;
                s.paths = rendered.paths;
            }
            result.push(s);
        }
        ensure!(
            matched,
            "Insira um campo como {nome}, vincule uma imagem ou configure parâmetros por registro.",
            nome = "{nome}"
        );
        doc.shapes = result;
        doc.validate()?;
        Ok(doc)
    }
}

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Default)]
struct Progress {
    cancel: AtomicBool,
    done: AtomicUsize,
}
impl Progress {
    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "Geração cancelada.");
        Ok(())
    }
}

enum Request {
    Preview,
    Queue,
    Archive(PathBuf, &'static str),
    Labels,
}
enum Prepared {
    Preview(Box<(Doc, plotter::Setup)>),
    Queue(Vec<plotter::Batch>),
    Archive(tempfile::NamedTempFile, PathBuf),
    Labels(Vec<Shape>, Arc<()>, u32, Pt),
}

pub(crate) struct Task {
    progress: Arc<Progress>,
    total: usize,
    worker: std::thread::JoinHandle<Result<Prepared>>,
}

impl App {
    #[cfg(test)]
    fn merge_record(&self, index: usize) -> Result<Doc> {
        self.table
            .merge_record(index, &self.doc, &mut MergeCache::default(), &self.fonts)
    }

    fn start_data(&mut self, request: Request) -> Result<()> {
        ensure!(self.data_task.is_none(), "Já existe um lote em preparação.");
        if matches!(request, Request::Queue) && self.table.parameters.iter().any(Option::is_some) {
            ensure!(
                !self.fleet.setup.has_cut_overrides()
                    && self.areas.live(self.sheet_id()).is_empty(),
                "Desligue as áreas de corte e remova as etapas e os perfis por suporte antes de gerar a fila com parâmetros variáveis."
            );
        }
        let range = if matches!(request, Request::Preview) {
            self.table.current..self.table.current + 1
        } else {
            self.table.interval()?
        };
        let total = range.len();
        let table = self.table.clone();
        let fonts = self.fonts.clone();
        // A folha é a mesma em cada registro, então as áreas ligadas valem na fila. A prévia
        // abre um projeto novo, e ele começa sem áreas.
        let setup = if matches!(request, Request::Queue) {
            self.send_setup().into_owned()
        } else {
            self.fleet.setup.clone()
        };
        let areas = !self.areas.live(self.sheet_id()).is_empty();
        let size = self.doc.size;
        let template = (!matches!(request, Request::Labels)).then(|| self.doc.clone());
        let token = self.tab_token.clone();
        let (color, layer, gap, dpi) = (self.color, self.layer, self.gap, self.dpi);
        let mut lettering = Lettering {
            font: self.font.clone(),
            height: self.height,
            size: Some(self.pt),
            style: self.text_style.clone(),
            content: self.text.clone(),
        };
        let progress = Arc::new(Progress::default());
        let state = progress.clone();
        let worker = std::thread::Builder::new()
            .name("dados-variaveis".into())
            .spawn(move || {
                let mut cache = if matches!(request, Request::Queue) {
                    MergeCache::for_queue()
                } else {
                    MergeCache::default()
                };
                let mut merge = |index| {
                    table
                        .merge_record(
                            index,
                            template.as_ref().context("Modelo ausente")?,
                            &mut cache,
                            &fonts,
                        )
                        .with_context(|| table.job_name(index))
                };
                match request {
                    Request::Preview => {
                        state.check()?;
                        let page = merge(table.current)?;
                        state.done.store(1, Ordering::Relaxed);
                        Ok(Prepared::Preview(Box::new((page, setup))))
                    }
                    Request::Queue => {
                        let mut pending = Vec::with_capacity(total);
                        for index in range {
                            state.check()?;
                            let name = table.job_name(index);
                            let doc = crate::send_actions::outlined_pieces(
                                std::borrow::Cow::Owned(merge(index)?),
                                areas,
                            )
                            .into_owned();
                            plotter::job(&doc, &setup, setup.link == "Sim")
                                .with_context(|| name.clone())?;
                            pending.push(plotter::Batch {
                                name,
                                doc,
                                setup: setup.clone(),
                            });
                            state.done.fetch_add(1, Ordering::Relaxed);
                        }
                        Ok(Prepared::Queue(pending))
                    }
                    Request::Archive(path, ext) => {
                        let mut tmp = tempfile::NamedTempFile::new_in(
                            path.parent().context("Pasta inválida")?,
                        )?;
                        let mut zip = zip::ZipWriter::new(tmp.as_file_mut());
                        for index in range {
                            state.check()?;
                            let page = merge(index)?;
                            state.check()?;
                            let bytes = output::encode(&page, ext, dpi)
                                .with_context(|| table.job_name(index))?;
                            state.check()?;
                            zip.start_file(
                                format!("registro-{:03}.{ext}", index + 1),
                                zip::write::SimpleFileOptions::default(),
                            )?;
                            zip.write_all(&bytes)?;
                            state.done.fetch_add(1, Ordering::Relaxed);
                        }
                        zip.finish()?;
                        tmp.as_file().sync_all()?;
                        Ok(Prepared::Archive(tmp, path))
                    }
                    Request::Labels => {
                        let text = std::mem::take(&mut lettering.content);
                        let mut items = Vec::with_capacity(total);
                        for index in range {
                            state.check()?;
                            lettering.content = table
                                .fill(&text, index)?
                                .context("Insira um campo do arquivo entre chaves.")?;
                            if !lettering.content.trim().is_empty() {
                                items.push(
                                    typography::render_with(&fonts, &lettering, color)
                                        .with_context(|| table.job_name(index))?,
                                );
                            }
                            state.done.fetch_add(1, Ordering::Relaxed);
                        }
                        state.check()?;
                        ensure!(!items.is_empty(), "Sem etiquetas preenchidas.");
                        nest(&mut items, size, gap)?;
                        Ok(Prepared::Labels(items, token, layer, size))
                    }
                }
            })?;
        self.data_task = Some(Task {
            worker,
            progress,
            total,
        });
        Ok(())
    }

    fn finish_data(&mut self) -> Result<()> {
        let task = self
            .data_task
            .take()
            .context("Nenhum lote em preparação.")?;
        let result = task
            .worker
            .join()
            .map_err(|_| anyhow::anyhow!("Geração interrompida."))?;
        // Cancellation also wins after generation but before committing the output.
        if task.progress.cancel.load(Ordering::Relaxed) {
            self.message = "Geração cancelada. Nenhum resultado aplicado.".into();
            return Ok(());
        }
        match result? {
            Prepared::Preview(result) => {
                let (page, setup) = *result;
                self.open_pages(vec![page]);
                self.fleet.setup = setup;
            }
            Prepared::Queue(batch) => {
                self.fleet.batches.extend(batch);
                self.message = format!(
                    "{} na fila de produção. Nenhum envio iniciado.",
                    crate::ui::count(task.total, "registro", "registros")
                );
            }
            Prepared::Archive(tmp, path) => {
                tmp.persist(&path)?;
                self.message = format!(
                    "{} em {}",
                    crate::ui::count(task.total, "registro exportado", "registros exportados"),
                    path.display()
                );
            }
            Prepared::Labels(items, token, layer, size) => {
                ensure!(
                    Arc::ptr_eq(&token, &self.tab_token)
                        && layer == self.layer
                        && size == self.doc.size,
                    "A aba, a camada ou o tamanho da página mudou. Volte ao modelo e gere as etiquetas novamente."
                );
                self.add(items, false);
            }
        }
        Ok(())
    }

    pub(crate) fn data_progress(&mut self, ctx: &egui::Context) {
        let Some(task) = &self.data_task else { return };
        let done = task.progress.done.load(Ordering::Relaxed);
        let cancelled = task.progress.cancel.load(Ordering::Relaxed);
        egui::Window::new("Dados variáveis • preparação")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0., -44.))
            .show(ctx, |ui| {
                ui.set_width(295.);
                ui.add(
                    egui::ProgressBar::new(done as f32 / task.total as f32)
                        .text(format!("{done} de {} registros", task.total)),
                );
                if cancelled {
                    ui.label("Cancelando após a operação atual…");
                } else if crate::shell::edit_sections::act(ui, "Cancelar geração").clicked() {
                    task.progress.cancel.store(true, Ordering::Relaxed);
                }
            });
        if task.worker.is_finished() {
            self.run(App::finish_data);
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(70));
        }
    }

    #[cfg(test)]
    fn queue_records(&mut self) -> Result<()> {
        self.start_data(Request::Queue)?;
        self.finish_data()
    }
    #[cfg(test)]
    fn table_archive(&mut self, path: &std::path::Path, ext: &'static str) -> Result<()> {
        self.start_data(Request::Archive(path.to_owned(), ext))?;
        self.finish_data()
    }
    pub fn data_panel(&mut self, ui: &mut egui::Ui) {
        if self.data_task.is_some() {
            ui.label("Lote em andamento. Acompanhe o progresso na parte inferior da janela.");
            return;
        }
        ui.label("Coloque campos como {nome} nos textos da página. Cada registro gera uma cópia do projeto.");
        if crate::shell::edit_sections::bar(ui, "Carregar CSV ou TSV…", true).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("Dados", &["csv", "tsv"])
                .pick_file()
        {
            self.run(|a| {
                ensure!(
                    fs::metadata(&path)?.len() <= 16_000_000,
                    "Arquivo maior que 16 MB."
                );
                a.table = Table::read(&fs::read(path)?)?;
                Ok(())
            });
        }
        if self.table.records.is_empty() {
            return;
        }
        let len = self.table.records.len();
        ui.horizontal(|ui| {
            let mut row = self.table.current + 1;
            ui.label("Registro");
            ui.add(egui::DragValue::new(&mut row).range(1..=len));
            self.table.current = row - 1;
            ui.label(format!("de {len}"));
            if crate::shell::edit_sections::act(ui, "Descarregar").clicked() {
                self.table = Table::default();
            }
        });
        if self.table.records.is_empty() {
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("fields")
            .max_height(156.)
            .show(ui, |ui| {
                for (name, value) in self
                    .table
                    .headers
                    .iter()
                    .zip(self.table.records[self.table.current].iter())
                {
                    ui.horizontal(|ui| {
                        if ui
                            .button(name)
                            .on_hover_text("Adicionar campo à etiqueta")
                            .clicked()
                        {
                            self.text.push_str(&format!("{{{name}}}"));
                        }
                        ui.add(egui::Label::new(value).truncate());
                    });
                }
                crate::theme::follow_focus(ui);
            });
        self.table.warn_missing(
            ui,
            self.doc
                .shapes
                .iter()
                .filter_map(|s| s.text.as_ref().map(|t| t.content.as_str())),
        );
        self.fields_ui(ui);
        if crate::shell::edit_sections::act(ui, "Abrir registro em nova aba").clicked() {
            self.run(|a| a.start_data(Request::Preview));
        }
        ui.separator();
        ui.strong("Intervalo para fila, ZIP e etiquetas");
        ui.horizontal_wrapped(|ui| {
            ui.label("De");
            ui.add(egui::DragValue::new(&mut self.table.first).range(1..=len));
            ui.label("até");
            ui.add(egui::DragValue::new(&mut self.table.last).range(1..=len));
            if crate::shell::edit_sections::act(ui, "Todos").clicked() {
                self.table.first = 1;
                self.table.last = len;
            }
            if crate::shell::edit_sections::act(ui, "Só o atual").clicked() {
                self.table.first = self.table.current + 1;
                self.table.last = self.table.first;
            }
        });
        let Ok(interval) = self.table.interval() else {
            ui.label("O primeiro registro deve ser menor ou igual ao último.");
            return;
        };
        let count = interval.len();
        egui::ComboBox::from_label("Nome na fila")
            .selected_text(&self.table.headers[self.table.name_column])
            .show_ui(ui, |ui| {
                for (i, header) in self.table.headers.iter().enumerate() {
                    ui.selectable_value(&mut self.table.name_column, i, header);
                }
            });
        ui.add(egui::Label::new(self.table.job_name(interval.start)).truncate());
        ui.label("Cada registro usa uma cópia do projeto. A máquina não será acionada.");
        if ui
            .button(format!("Adicionar à fila de produção ({count})"))
            .clicked()
        {
            self.run(|a| a.start_data(Request::Queue));
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["PDF", "SVG", "PNG", "CISNEL"].iter().enumerate() {
                ui.selectable_value(&mut self.table.format, i, *name);
            }
        });
        if ui.button(format!("Exportar em ZIP ({count})…")).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_file_name("registros.zip")
                .add_filter("ZIP", &["zip"])
                .save_file()
        {
            self.run(|a| {
                a.start_data(Request::Archive(
                    path,
                    ["pdf", "svg", "png", output::PROJECT_EXT][a.table.format],
                ))
            });
        }
        ui.separator();
        ui.label("Etiquetas de texto na folha atual");
        ui.text_edit_singleline(&mut self.text);
        self.table.warn_missing(ui, [self.text.as_str()]);
        if let Ok(Some(preview)) = self.table.fill(&self.text, self.table.current) {
            ui.label(preview);
        }
        if crate::shell::edit_sections::act(ui, "Gerar etiquetas").clicked() {
            self.run(|a| a.start_data(Request::Labels));
        }
    }
}

#[cfg(test)]
fn batch_example() -> Result<App> {
    let mut app = App {
        table: Table::read("nome;id\nAna;1\nJoão;2\nLia;3".as_bytes())?,
        text: "{nome}".into(),
        ..Default::default()
    };
    let mut label = app.styled_text(&app.text, TEAL)?;
    label.translate([35., 35.]);
    app.doc.shapes.push(label);
    Ok(app)
}

#[test]
fn missing_columns_are_reported_without_expanding_values() -> Result<()> {
    let table = Table::read("nome;valor\nJoão;{cidade}".as_bytes())?;
    assert_eq!(
        table.missing(["{nome} {data} {nome}", "{cidade} {data}"]),
        ["cidade", "data"]
    );
    assert!(table.missing(["{valor}"]).is_empty());
    assert_eq!(
        table.fill("{nome} {valor} {data}", 0)?.unwrap(),
        "João {cidade} {data}"
    );
    Ok(())
}

#[test]
fn progress_cancel_button_operates_at_all_sizes() -> Result<()> {
    use egui::{Event, PointerButton, Pos2, RawInput, Rect, vec2};
    for (w, h) in [(1366., 768.), (1920., 1080.), (3392., 1417.)] {
        let ctx = egui::Context::default();
        ui::style(&ctx);
        let mut app = batch_example()?;
        let progress = Arc::new(Progress::default());
        // Hold the worker until the input sequence finishes, independent of machine speed.
        let (release, wait) = std::sync::mpsc::channel();
        app.data_task = Some(Task {
            total: 3,
            progress: progress.clone(),
            worker: std::thread::spawn(move || {
                wait.recv()?;
                Ok(Prepared::Queue(vec![]))
            }),
        });
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
        let frame = |a: &mut App, events| {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| a.render(ctx),
            )
        };
        let _ = frame(&mut app, vec![]);
        let _ = frame(&mut app, vec![]);
        let out = frame(&mut app, vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| {
                let egui::Shape::Text(t) = &s.shape else {
                    return None;
                };
                let rect = t.visual_bounding_rect();
                (t.galley.text() == "Cancelar geração"
                    && screen
                        .intersect(s.clip_rect)
                        .expand(0.5)
                        .contains_rect(rect))
                .then(|| rect.center())
            })
            .context("Botão de cancelamento ausente ou cortado")?;
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let _ = frame(&mut app, vec![Event::PointerMoved(pos)]);
        let _ = frame(&mut app, vec![button(true)]);
        let _ = frame(&mut app, vec![button(false)]);
        release.send(())?;
        assert!(
            progress.cancel.load(Ordering::Relaxed),
            "Cancelamento não registrado em {w} × {h}"
        );
        app.finish_data()?;
        assert!(app.message.contains("cancelada"));
    }
    Ok(())
}

#[test]
fn cancel_archive_before_commit_keeps_previous_file() -> Result<()> {
    let mut app = batch_example()?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("lote.zip");
    fs::write(&path, b"anterior")?;
    app.start_data(Request::Archive(path.clone(), output::PROJECT_EXT))?;
    let task = app.data_task.as_ref().unwrap();
    let start = std::time::Instant::now();
    while !task.worker.is_finished() {
        assert!(start.elapsed().as_secs() < 30);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(task.progress.done.load(Ordering::Relaxed), 3);
    assert_eq!(fs::read(&path)?, b"anterior");
    task.progress.cancel.store(true, Ordering::Relaxed);
    app.finish_data()?;
    assert_eq!(fs::read(&path)?, b"anterior");
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    assert!(app.data_task.is_none());
    Ok(())
}

#[test]
fn batch_queue_snapshot_and_cancel() -> Result<()> {
    let mut app = batch_example()?;
    let original = app.doc.clone();
    app.start_data(Request::Queue)?;
    assert!(app.start_data(Request::Labels).is_err());
    app.doc.shapes.clear();
    app.table = Table::default();
    app.finish_data()?;
    assert_eq!(app.fleet.batches.len(), 3);
    assert_eq!(
        app.fleet.batches[1].doc.shapes[0]
            .text
            .as_ref()
            .unwrap()
            .content,
        "João"
    );
    app.doc = original;
    app.table = Table::read(b"nome\nAlice\nBia")?;
    app.start_data(Request::Queue)?;
    app.data_task
        .as_ref()
        .unwrap()
        .progress
        .cancel
        .store(true, Ordering::Relaxed);
    app.finish_data()?;
    assert_eq!(app.fleet.batches.len(), 3);
    Ok(())
}

#[test]
fn labels_target_original_tab_and_undo_as_one_edit() -> Result<()> {
    let mut app = batch_example()?;
    let template = app.doc.clone();
    app.start_data(Request::Labels)?;
    app.new_tab(template.clone(), None);
    assert!(app.finish_data().is_err());
    assert_eq!(app.doc, template);
    app.activate(0);
    app.start_data(Request::Labels)?;
    app.finish_data()?;
    assert_eq!(app.doc.shapes.len(), 4);
    app.history(true);
    assert_eq!(app.doc, template);
    Ok(())
}

#[test]
fn template_records_preserve_layout() -> Result<()> {
    let mut app = App {
        table: Table::read("\u{feff}nome;cidade\n\"Olá; {cidade}\";Recife\nJoão;Belém".as_bytes())?,
        ..Default::default()
    };
    assert_eq!(
        app.table.fill("{nome} {cidade}", 0)?.unwrap(),
        "Olá; {cidade} Recife"
    );
    assert!(Table::read(b"nome,nome\na,b").is_err());
    let mut s = app.styled_text("{nome}", TEAL)?;
    s.rotate([0., 0.], 30.);
    s.translate([50., 20.]);
    s.layer = 4;
    app.doc.shapes.push(s);
    let original = app.doc.clone();
    let d = app.merge_record(1)?;
    assert_eq!(d.shapes[0].text.as_ref().unwrap().content, "João");
    assert_eq!(d.shapes[0].layer, 4);
    let dir = tempfile::tempdir()?;
    let p = dir.path().join("test.zip");
    app.table_archive(&p, output::PROJECT_EXT)?;
    let mut archive = zip::ZipArchive::new(fs::File::open(p)?)?;
    assert_eq!(archive.len(), 2);
    assert_eq!(
        serde_json::from_reader::<_, Doc>(archive.by_name("registro-002.cisnel")?)?,
        d
    );
    assert_eq!(original, app.doc);
    Ok(())
}

#[test]
fn data_interval_names_and_archive() -> Result<()> {
    let mut app = App {
        table: Table::read(b"id\tnome\n1\tAna\n2\tBia\n3\tEva\n4\tLia")?,
        ..Default::default()
    };
    app.table.first = 2;
    app.table.last = 3;
    app.table.name_column = 1;
    let mut text = app.styled_text("{nome}", TEAL)?;
    text.translate([50., 50.]);
    app.doc.shapes.push(text);
    let original = app.doc.clone();
    app.queue_records()?;
    assert_eq!(app.fleet.batches.len(), 2);
    assert_eq!(app.fleet.batches[0].name, "Registro 002 · Bia");
    assert_eq!(app.fleet.batches[1].name, "Registro 003 · Eva");
    assert_eq!(app.fleet.batches[1].doc, app.merge_record(2)?);
    assert_eq!(app.doc, original);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("intervalo.zip");
    app.table_archive(&path, output::PROJECT_EXT)?;
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
    assert_eq!(zip.len(), 2);
    assert!(zip.by_name("registro-002.cisnel").is_ok());
    assert!(zip.by_name("registro-003.cisnel").is_ok());
    Ok(())
}

#[test]
fn data_failure_preserves_existing_queue() -> Result<()> {
    let mut app = App {
        table: Table::read(b"nome,id\nAna,1\nBia,2\n,3")?,
        ..Default::default()
    };
    let mut text = app.styled_text("{nome}", TEAL)?;
    text.translate([50., 50.]);
    app.doc.shapes.push(text);
    app.table.last = 1;
    app.queue_records()?;
    app.table.first = 2;
    app.table.last = 3;
    assert!(
        app.queue_records()
            .unwrap_err()
            .to_string()
            .contains("Registro 003")
    );
    assert_eq!(app.fleet.batches.len(), 1);
    assert_eq!(app.fleet.batches[0].name, "Registro 001 · Ana");
    for (first, last) in [(0, 1), (2, 1), (1, 4)] {
        app.table.first = first;
        app.table.last = last;
        assert!(app.queue_records().is_err());
    }
    assert_eq!(app.fleet.batches.len(), 1);
    Ok(())
}
