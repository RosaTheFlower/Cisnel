// SPDX-License-Identifier: GPL-3.0-or-later
//! Janela do Conversor de Arquivos, em Extensões.
use super::*;
use crate::convert::{Plan, Progress, TO, page_list, run};
use crate::icons::Icon;
use crate::shell::edit_sections::{amount, icon_tile, push, share, title};
use crate::theme::{self, t};
use crate::ui::{Check, note, primary};
use egui::{Align2, FontId, Sense, Stroke, Ui, vec2};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(crate) struct Converter {
    pub open: bool,
    files: Vec<PathBuf>,
    plan: Plan,
    /// Vazia grava ao lado de cada arquivo.
    folder: Option<PathBuf>,
    job: Option<Job>,
    last: Option<Progress>,
}
struct Job {
    state: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
}
impl Converter {
    fn add(&mut self, files: impl IntoIterator<Item = PathBuf>) -> usize {
        let mut refused = 0;
        for f in files {
            let known = f
                .extension()
                .is_some_and(|e| import::supported(&e.to_string_lossy()));
            if !known {
                refused += 1;
            } else if !self.files.contains(&f) {
                self.files.push(f);
            }
        }
        self.last = None;
        refused
    }
    fn start(&mut self, ctx: &egui::Context, fonts: Arc<resvg::usvg::Options<'static>>) {
        let state = Arc::new(Mutex::new(Progress::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (files, plan, dir) = (self.files.clone(), self.plan.clone(), self.folder.clone());
        let (shared, halt, ctx) = (state.clone(), stop.clone(), ctx.clone());
        std::thread::spawn(move || {
            let mut tell = |p: &Progress| {
                if let Ok(mut s) = shared.lock() {
                    s.clone_from(p);
                }
                ctx.request_repaint();
                !halt.load(Ordering::Relaxed)
            };
            let work = std::panic::AssertUnwindSafe(|| {
                run(&files, dir.as_deref(), &plan, &fonts, &mut tell);
            });
            // Um arquivo estragado não pode deixar a janela esperando para sempre.
            if std::panic::catch_unwind(work).is_err()
                && let Ok(mut s) = shared.lock()
            {
                s.failed
                    .push((PathBuf::new(), "O arquivo parou a conversão".into()));
                s.finished = true;
                ctx.request_repaint();
            }
        });
        self.job = Some(Job { state, stop });
        self.last = None;
    }
}
impl App {
    /// Recebe arquivos soltos na janela. Devolve se ficou com eles.
    pub(crate) fn converter_drop(&mut self, files: &[egui::DroppedFile]) -> bool {
        if !self.converter.open || self.converter.job.is_some() {
            return false;
        }
        self.converter
            .add(files.iter().filter_map(|f| f.path.clone()));
        true
    }
    pub(crate) fn converter_window(&mut self, ctx: &egui::Context) {
        let ended = self.converter.job.as_ref().and_then(|j| {
            let s = j.state.lock().ok()?;
            s.finished.then(|| s.clone())
        });
        if let Some(p) = ended {
            self.message = format!(
                "Conversor: {}",
                crate::ui::count(p.saved.len(), "arquivo pronto", "arquivos prontos")
            );
            self.converter.last = Some(p);
            self.converter.job = None;
        }
        if !self.converter.open {
            return;
        }
        let screen = ctx.screen_rect().size();
        let open = dialog::show(
            ctx,
            "Conversor de Arquivos",
            (screen.x - 80.).min(520.),
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height((screen.y - 120.).clamp(150., 640.))
                    .min_scrolled_height((screen.y - 120.).clamp(150., 640.))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width() - 6.);
                        crate::shell::chrome(ui);
                        self.converter_body(ui);
                        theme::follow_focus(ui);
                    });
            },
        );
        // Fechar a janela não interrompe o trabalho.
        self.converter.open = open;
    }
    fn converter_body(&mut self, ui: &mut Ui) {
        let c = t(ui);
        let busy = self.converter.job.is_some();
        ui.add_enabled_ui(!busy, |ui| {
            let size = vec2(ui.available_width(), 58.);
            let (r, res) = ui.allocate_exact_size(size, Sense::click());
            res.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, !busy, "Escolher arquivos")
            });
            let hot = motion::fade(ui.ctx(), res.id, res.hovered() || res.has_focus());
            let fill = c.elevado.lerp_to_gamma(c.tinta_ativa, hot);
            ui.painter().rect_filled(r, theme::RAIO, fill);
            let q = r.shrink(1.);
            let ring = [
                q.left_top(),
                q.right_top(),
                q.right_bottom(),
                q.left_bottom(),
                q.left_top(),
            ];
            let edge = Stroke::new(1_f32, c.contorno);
            ui.painter()
                .extend(egui::Shape::dashed_line(&ring, edge, 6., 5.));
            let at = r.center();
            for (dy, text, font, ink) in [
                (-9., "Escolher arquivos…", theme::titulo(13.5), c.tinta),
                (
                    11.,
                    "ou solte aqui PDF, imagens, SVG, DXF, projetos…",
                    FontId::proportional(12.),
                    c.apoio,
                ),
            ] {
                ui.painter()
                    .text(at + vec2(0., dy), Align2::CENTER_CENTER, text, font, ink);
            }
            if res.clicked()
                && let Some(files) = rfd::FileDialog::new()
                    .add_filter("Arquivos", import::ART)
                    .pick_files()
            {
                self.converter.add(files);
            }
        });
        let mut gone = None;
        egui::ScrollArea::vertical()
            .id_salt("arquivos")
            .max_height(130.)
            .show(ui, |ui| {
                for (i, f) in self.converter.files.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(!busy, |ui| {
                                let key = vec2(22., 22.);
                                if icon_tile(ui, Icon::Close, "Tirar da lista", true, false, key) {
                                    gone = Some(i);
                                }
                            });
                            let name = f.file_name().unwrap_or_default().to_string_lossy();
                            ui.add(egui::Label::new(name).truncate())
                                .on_hover_text(f.display().to_string());
                        });
                    });
                }
            });
        if let Some(i) = gone {
            self.converter.files.remove(i);
        }
        ui.add_enabled_ui(!busy, |ui| self.converter_options(ui));
        ui.add_space(4.);
        let state = self
            .converter
            .job
            .as_ref()
            .and_then(|j| j.state.lock().ok().map(|s| s.clone()));
        if let Some(p) = state {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), Sense::hover());
            ui.painter().rect_filled(r, 4., c.elevado);
            let mut full = r;
            full.set_width((r.width() * p.done).max(8.));
            ui.painter().rect_filled(full, 4., c.primaria);
            note(
                ui,
                &format!(
                    "{:.0}% • {}",
                    p.done * 100.,
                    crate::ui::count(p.saved.len(), "arquivo pronto", "arquivos prontos")
                ),
            );
            let size = vec2(ui.available_width(), 32.);
            if push(ui, "Cancelar", true, size).clicked()
                && let Some(j) = &self.converter.job
            {
                j.stop.store(true, Ordering::Relaxed);
            }
            return;
        }
        let ready = !self.converter.files.is_empty()
            && page_list(&self.converter.plan.pages, usize::MAX >> 40).is_ok();
        ui.add_enabled_ui(ready, |ui| {
            if primary(
                ui,
                &format!("Converter para {}", self.converter.plan.ext.to_uppercase()),
            ) {
                self.converter.start(ui.ctx(), self.fonts.clone());
            }
        });
        let Some(p) = &self.converter.last else {
            return;
        };
        if !p.saved.is_empty() {
            let dir = p.saved[0].parent().unwrap_or(std::path::Path::new(""));
            ui.colored_label(
                c.ok,
                format!(
                    "{} em {}",
                    crate::ui::count(p.saved.len(), "arquivo", "arquivos"),
                    dir.display()
                ),
            );
        }
        for (f, e) in &p.failed {
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            ui.colored_label(c.erro, format!("{name}: {e}"));
        }
        let first = p.saved.first().cloned();
        if let Some(file) = first {
            let size = vec2(ui.available_width(), 30.);
            if push(ui, "Abrir o primeiro no Cisnel", true, size).clicked() {
                self.converter.open = false;
                self.run(|a| a.load_later(file, false));
            }
        }
    }
    fn converter_options(&mut self, ui: &mut Ui) {
        let plan = &mut self.converter.plan;
        title(ui, "Converter para");
        let cols = ((ui.available_width() + 5.) / 68.).floor() as usize;
        let cell = share(ui, cols, 30.);
        for row in TO.chunks(cols) {
            ui.horizontal(|ui| {
                for &(ext, name, _) in row {
                    let on = plan.ext == ext;
                    let (r, res) = ui.allocate_exact_size(cell, Sense::click());
                    res.widget_info(|| {
                        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name)
                    });
                    let c = t(ui);
                    let hot = motion::fade(ui.ctx(), res.id, res.hovered());
                    let fill = if on {
                        c.primaria
                    } else {
                        c.elevado.lerp_to_gamma(c.tinta_ativa, hot)
                    };
                    let edge = Stroke::new(1_f32, if on { c.primaria } else { c.contorno });
                    let inside = egui::StrokeKind::Inside;
                    ui.painter().rect(r, theme::RAIO, fill, edge, inside);
                    let ink = if on { c.sobre_primaria } else { c.tinta };
                    let font = FontId::proportional(12.);
                    let label = ext.to_uppercase();
                    ui.painter()
                        .text(r.center(), Align2::CENTER_CENTER, label, font, ink);
                    if res.on_hover_text(name).clicked() {
                        plan.ext = ext;
                    }
                }
            });
        }
        let lines = matches!(
            plan.ext,
            "svg" | "dxf" | "plt" | "eps" | "studio3" | "cisnel"
        );
        if !lines {
            amount(ui, "Resolução", &mut plan.dpi, 36. ..=1200., "dpi", 0);
        }
        if plan.ext == "jpg" {
            amount(ui, "Qualidade", &mut plan.quality, 30. ..=100., "%", 0);
        }
        if !matches!(plan.ext, "jpg" | "bmp") && !lines {
            ui.check(&mut plan.white, "Fundo branco no lugar da transparência");
        }
        if plan.ext == "pdf" {
            ui.check(&mut plan.join, "Juntar tudo em um PDF");
        }
        ui.horizontal(|ui| {
            ui.label("Páginas");
            let field = egui::TextEdit::singleline(&mut plan.pages)
                .hint_text("todas, ou 1-3, 5")
                .desired_width(150.);
            ui.add(field)
                .on_hover_text("Vale para PDF e para projetos com várias pranchetas.");
        });
        if let Err(e) = page_list(&plan.pages, usize::MAX >> 40) {
            ui.colored_label(t(ui).erro, e.to_string());
        }
        let need = self.converter.files.iter().any(|f| {
            f.extension().is_some_and(|e| {
                let e = e.to_string_lossy().to_lowercase();
                e == "cdr" || e == "eps" || (matches!(e.as_str(), "pdf" | "ai") && lines)
            })
        });
        if need {
            note(
                ui,
                "Para tirar contornos de PDF, AI, EPS ou CDR, o Inkscape precisa estar instalado. Para imagem, só EPS e CDR precisam de programas de fora.",
            );
        }
        ui.horizontal(|ui| {
            let place = match &self.converter.folder {
                Some(d) => d.display().to_string(),
                None => "Na mesma pasta de cada arquivo".into(),
            };
            if push(ui, "Pasta…", true, vec2(80., 28.)).clicked()
                && let Some(d) = rfd::FileDialog::new().pick_folder()
            {
                self.converter.folder = Some(d);
            }
            if self.converter.folder.is_some() {
                let tip = "Voltar para a pasta de cada arquivo";
                if icon_tile(ui, Icon::Close, tip, true, false, vec2(26., 26.)) {
                    self.converter.folder = None;
                }
            }
            ui.add(egui::Label::new(place).truncate());
        });
    }
}

#[test]
fn the_window_converts_in_the_background() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("foto.png");
    image::RgbaImage::from_pixel(20, 10, image::Rgba([9, 80, 200, 255])).save(&file)?;
    let mut app = App::default();
    app.converter.open = true;
    let drop = |p: &str| egui::DroppedFile {
        path: Some(dir.path().join(p)),
        ..Default::default()
    };
    assert!(app.converter_drop(&[drop("foto.png"), drop("foto.png"), drop("nota.txt")]));
    assert_eq!(app.converter.files, [file]);
    app.converter.plan.ext = "jpg";
    let ctx = egui::Context::default();
    crate::ui::style(&ctx);
    let fonts = app.fonts.clone();
    app.converter.start(&ctx, fonts);
    for _ in 0..500 {
        let _ = ctx.run(Default::default(), |ctx| app.render(ctx));
        if app.converter.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let done = app.converter.last.as_ref().context("não terminou")?;
    assert!(done.failed.is_empty() && dir.path().join("foto.jpg").is_file());
    Ok(())
}
