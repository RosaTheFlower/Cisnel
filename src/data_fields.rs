// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::{
    io::{Cursor, Read},
    path::{Component, Path},
    sync::Weak,
};

#[derive(Default)]
pub(super) struct MergeCache {
    pub(super) placements: Placements,
    // Queue documents own their rasters. Keep only the most recent one alive during ZIP export.
    loaded: std::collections::HashMap<PathBuf, Weak<crate::picture::Picture>>,
    recent: Option<Arc<crate::picture::Picture>>,
    queue_bytes: Option<usize>,
}

impl MergeCache {
    pub(super) fn for_queue() -> Self {
        Self {
            queue_bytes: Some(0),
            ..Default::default()
        }
    }

    fn load(&mut self, folder: &Path, file: &str) -> Result<Arc<crate::picture::Picture>> {
        let relative = Path::new(file);
        ensure!(
            !file.contains(':')
                && relative
                    .components()
                    .all(|c| matches!(c, Component::Normal(_) | Component::CurDir)),
            "Use um caminho relativo dentro da pasta de imagens."
        );
        let ext = relative
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        ensure!(
            matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp"),
            "Use PNG, JPEG, WebP ou BMP."
        );
        let root = folder
            .canonicalize()
            .context("Pasta de imagens indisponível.")?;
        let path = root
            .join(relative)
            .canonicalize()
            .context("Imagem não encontrada.")?;
        ensure!(
            path.starts_with(&root) && path.is_file(),
            "Imagem fora da pasta selecionada."
        );
        if let Some(data) = self.loaded.get(&path).and_then(Weak::upgrade) {
            return Ok(data);
        }
        let mut bytes = Vec::new();
        fs::File::open(&path)?
            .take(32_000_001)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 32_000_000, "Imagem maior que 32 MB.");
        let reader = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?;
        ensure!(
            matches!(
                reader.format(),
                Some(
                    image::ImageFormat::Png
                        | image::ImageFormat::Jpeg
                        | image::ImageFormat::WebP
                        | image::ImageFormat::Bmp
                )
            ),
            "Formato de imagem inválido."
        );
        let (w, h) = reader.into_dimensions()?;
        ensure!(
            u64::from(w) * u64::from(h) <= 24_000_000 && w.max(h) <= 16384,
            "Imagem acima de 24 megapixels ou 16.384 pixels por lado."
        );
        let data = images::bitmap(&bytes, 1., file)?
            .raster
            .context("Falha ao converter imagem.")?;
        if let Some(total) = &mut self.queue_bytes {
            *total += data.len();
            ensure!(
                *total <= 256_000_000,
                "O lote supera 256 MB de imagens incorporadas. Divida o intervalo da fila."
            );
        }
        self.loaded.insert(path, Arc::downgrade(&data));
        self.recent = Some(data.clone());
        Ok(data)
    }
}

const LABELS: [&str; 5] = ["Material", "Lâmina", "Força", "Velocidade", "Passadas"];

impl Table {
    pub(super) fn photo(
        &self,
        index: usize,
        field: &str,
        cache: &mut MergeCache,
    ) -> Result<Option<Arc<crate::picture::Picture>>> {
        let column = self
            .headers
            .iter()
            .position(|h| h == field)
            .with_context(|| format!("Falta a coluna de imagem “{field}”."))?;
        let file = self.records.get(index).context("Registro inexistente.")?[column].trim();
        if file.is_empty() {
            return Ok(None);
        }
        let folder = self
            .image_folder
            .as_deref()
            .context("Escolha a pasta de imagens do lote.")?;
        cache
            .load(folder, file)
            .map(Some)
            .with_context(|| format!("Coluna “{field}”, imagem “{file}”"))
    }

    pub(super) fn apply_parameters(&self, index: usize, doc: &mut Doc) -> Result<bool> {
        let row = self.records.get(index).context("Registro inexistente.")?;
        let mut mapped = false;
        for (i, col) in self.parameters.iter().enumerate() {
            let Some(column) = *col else { continue };
            mapped = true;
            let value = row[column].trim();
            if value.is_empty() {
                continue;
            }
            let (target, range) = match i {
                0 => {
                    ensure!(
                        value.len() <= 256 && !value.contains(char::is_control),
                        "Material inválido na coluna “{}”.",
                        self.headers[column]
                    );
                    doc.material = value.into();
                    continue;
                }
                1 => (&mut doc.blade, 0..=10),
                2 => (&mut doc.pressure, 1..=40),
                3 => {
                    doc.speed = crate::speed::read(value).with_context(|| {
                        format!(
                            "Velocidade na coluna “{}” deve ser um número de 0,1 a 30.",
                            self.headers[column]
                        )
                    })?;
                    continue;
                }
                _ => (&mut doc.passes, 1..=10),
            };
            *target = value
                .parse::<u8>()
                .ok()
                .filter(|v| range.contains(v))
                .with_context(|| {
                    format!(
                        "{} na coluna “{}” deve ser um inteiro de {} a {}.",
                        LABELS[i],
                        self.headers[column],
                        range.start(),
                        range.end()
                    )
                })?;
        }
        Ok(mapped)
    }

    fn parameters_ui(&mut self, ui: &mut egui::Ui, doc: &Doc, overrides: bool) {
        ui.collapsing("Parâmetros por registro", |ui| {
            ui.label("Células vazias mantêm o valor do projeto. Material altera apenas o nome.");
            for (i, label) in LABELS.iter().enumerate() {
                let binding = &mut self.parameters[i];
                ui.horizontal_wrapped(|ui| {
                    ui.label(*label);
                    egui::ComboBox::from_id_salt(("parametro", i))
                        .selected_text(binding.map_or("Do projeto", |c| self.headers[c].as_str()))
                        .width(120.)
                        .truncate()
                        .show_ui(ui, |ui| {
                            ui.selectable_value(binding, None, "Do projeto");
                            for (c, h) in self.headers.iter().enumerate() {
                                ui.selectable_value(binding, Some(c), h);
                            }
                        });
                });
            }
            if self.parameters.iter().any(Option::is_some) {
                let mut sample = Doc {
                    material: doc.material.clone(),
                    blade: doc.blade,
                    pressure: doc.pressure,
                    speed: doc.speed,
                    passes: doc.passes,
                    ..Default::default()
                };
                match self.apply_parameters(self.current, &mut sample) {
                    Ok(_) => {
                        ui.label(format!(
                            "{} · Lâmina {} · Força {} · Velocidade {} · Passadas {}",
                            sample.material,
                            sample.blade,
                            sample.pressure,
                            crate::speed::show(sample.speed),
                            sample.passes
                        ));
                    }
                    Err(e) => {
                        ui.colored_label(ui.visuals().error_fg_color, e.to_string());
                    }
                }
                if crate::shell::edit_sections::act(ui, "Usar valores do projeto").clicked() {
                    self.parameters = [None; 5];
                }
            }
        });
        if self.parameters.iter().any(Option::is_some) {
            ui.label("Parâmetros variáveis ativos para a nova aba, a fila e os projetos CISNEL.");
            if overrides {
                ui.colored_label(ui.visuals().warn_fg_color,"Antes de gerar a fila, remova as etapas e perfis por suporte ou use os valores do projeto.");
            }
        }
    }
}

impl App {
    pub(super) fn fields_ui(&mut self, ui: &mut egui::Ui) {
        let selected = match self.sel.as_slice() {
            [i] => self
                .doc
                .shapes
                .get(*i)
                .filter(|s| s.raster.is_some() && !s.locked && !s.hidden),
            _ => None,
        };
        if let Some(shape) = selected {
            let mut binding = shape.image_field.clone();
            ui.label("Imagem selecionada");
            egui::ComboBox::from_id_salt("imagem_variavel")
                .selected_text(binding.as_deref().unwrap_or("Imagem fixa"))
                .width(165.)
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut binding, None, "Imagem fixa");
                    for h in &self.table.headers {
                        ui.selectable_value(&mut binding, Some(h.clone()), h);
                    }
                });
            if binding != shape.image_field {
                self.change(|s| s.image_field = binding.clone());
            }
        } else if self.doc.shapes.iter().any(|s| s.raster.is_some()) {
            ui.label("Selecione uma imagem desbloqueada para vinculá-la a uma coluna.");
        }
        if self.doc.shapes.iter().any(|s| s.image_field.is_some()) {
            ui.label("A foto ocupa toda a moldura. Célula vazia omite a imagem.");
            if crate::shell::edit_sections::act(ui, "Pasta de imagens…").clicked()
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                self.table.image_folder = Some(folder);
            }
            if let Some(folder) = &self.table.image_folder {
                ui.add(egui::Label::new(folder.display().to_string()).truncate())
                    .on_hover_text(folder.display().to_string());
            } else {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Selecione a pasta dos arquivos PNG, JPEG, WebP ou BMP.",
                );
            }
            if let Some(field) = self
                .doc
                .shapes
                .iter()
                .filter_map(|s| s.image_field.as_ref())
                .find(|h| !self.table.headers.contains(h))
            {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!("Falta a coluna de imagem “{field}”."),
                );
            }
        }
        self.table
            .parameters_ui(ui, &self.doc, self.fleet.setup.has_cut_overrides());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    fn with_photo(dir: &Path, csv: &str) -> Result<App> {
        let path = dir.join("foto.png");
        image::RgbaImage::from_pixel(4, 3, image::Rgba([222u8, 91, 84, 97])).save(&path)?;
        let mut frame = images::bitmap(&fs::read(&path)?, 25., "Foto")?;
        frame.image_field = Some("foto".into());
        frame.rotate([10., 10.], 30.);
        frame.translate([35., 35.]);
        frame.appearance.opacity = 73;
        frame.layer = 3;
        let mut app = App {
            table: Table::read(csv.as_bytes())?,
            ..Default::default()
        };
        app.table.image_folder = Some(dir.to_owned());
        app.doc.shapes.push(frame);
        Ok(app)
    }

    #[test]
    fn images_in_transformed_frames_preview_zip_and_queue() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = with_photo(
            dir.path(),
            "id;foto\n1;foto.png\n2;outra.png\n3;foto.png\n4;",
        )?;
        image::RgbaImage::from_pixel(3, 6, image::Rgba([1u8, 2, 3, 15]))
            .save(dir.path().join("outra.png"))?;
        let model: Doc = serde_json::from_slice(&serde_json::to_vec(&app.doc)?)?;
        assert_eq!(model.shapes[0].image_field.as_deref(), Some("foto"));
        let photo = app.merge_record(1)?;
        let s = &photo.shapes[0];
        assert_eq!(s.paths, model.shapes[0].paths);
        assert_eq!(s.appearance.opacity, 73);
        assert_eq!(s.layer, 3);
        assert!(s.image_field.is_none());
        let png = STANDARD.decode(s.raster.as_ref().unwrap().code())?;
        let pixels = image::load_from_memory(&png)?.into_rgba8();
        assert_eq!(pixels.dimensions(), (3, 6));
        assert_eq!(pixels.get_pixel(1, 2).0, [1, 2, 3, 15]);
        assert!(app.merge_record(3)?.shapes.is_empty());
        let path = dir.path().join("saida.zip");
        app.table_archive(&path, output::PROJECT_EXT)?;
        let mut archive = zip::ZipArchive::new(fs::File::open(path)?)?;
        assert_eq!(
            serde_json::from_reader::<_, Doc>(archive.by_name("registro-002.cisnel")?)?,
            photo
        );
        app.table.current = 1;
        app.start_data(Request::Preview)?;
        app.table.current = 2;
        app.finish_data()?;
        assert_eq!(app.doc, photo);
        app.activate(0);
        assert_eq!(app.doc, model);
        let mut cut = Shape::new("Corte", vec![vec![[30., 30.], [60., 30.]]], TEAL);
        cut.action = Action::Cut;
        app.doc.shapes.push(cut);
        app.queue_records()?;
        let jobs = &app.fleet.batches;
        assert_eq!(jobs.len(), 4);
        assert!(Arc::ptr_eq(
            jobs[0].doc.shapes[0].raster.as_ref().unwrap(),
            jobs[2].doc.shapes[0].raster.as_ref().unwrap()
        ));
        assert_eq!(jobs[3].doc.shapes.len(), 1);
        Ok(())
    }

    #[test]
    fn failed_photo_keeps_existing_outputs_and_rejects_external_paths() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = with_photo(dir.path(), "id;foto\n1;foto.png\n2;ausente.png")?;
        let path = dir.path().join("saida.zip");
        fs::write(&path, b"anterior")?;
        let err = app.table_archive(&path, output::PROJECT_EXT).unwrap_err();
        let detail = format!("{err:#}");
        assert!(detail.contains("Registro 002") && detail.contains("ausente.png"));
        assert_eq!(fs::read(path)?, b"anterior");
        app.table.image_folder = None;
        assert!(app.merge_record(0).is_err());
        app.doc.shapes[0].image_field = Some("desconhecido".into());
        assert!(
            app.merge_record(0)
                .unwrap_err()
                .to_string()
                .contains("desconhecido")
        );
        for name in [
            "../foto.png",
            "C:/foto.png",
            r"\\host\foto.png",
            "/foto.png",
            "foto.png:foto.png",
            "foto.exe",
        ] {
            assert!(MergeCache::default().load(dir.path(), name).is_err());
        }
        let mut cache = MergeCache {
            queue_bytes: Some(256_000_000),
            ..Default::default()
        };
        assert!(
            cache
                .load(dir.path(), "foto.png")
                .unwrap_err()
                .to_string()
                .contains("256 MB")
        );
        Ok(())
    }

    #[test]
    fn mapped_cut_parameters_are_optional_and_atomic() -> Result<()> {
        let mut app = batch_example()?;
        app.table=Table::read(b"material;lamina;forca;velocidade;passadas\nVinil;0;33;0,5;2\nPapel;;9;10;\nErro;8;41;1;2")?;
        assert!(app.merge_record(0).is_err());
        app.table.parameters = [Some(0), Some(1), Some(2), Some(3), Some(4)];
        app.table.last = 2;
        let model = app.doc.clone();
        app.queue_records()?;
        let a = &app.fleet.batches[0].doc;
        assert_eq!(
            (a.material.as_str(), a.blade, a.pressure, a.speed, a.passes),
            ("Vinil", 0, 33, 0.5, 2)
        );
        let b = &app.fleet.batches[1].doc;
        assert_eq!(
            (b.material.as_str(), b.blade, b.pressure, b.speed, b.passes),
            ("Papel", model.blade, 9, 10., model.passes)
        );
        app.table.last = 3;
        let err = app.queue_records().unwrap_err();
        let message = format!("{err:#}");
        assert!(message.contains("Registro 003") && message.contains("Força"));
        assert_eq!(app.fleet.batches.len(), 2);
        assert_eq!(app.doc, model);
        Ok(())
    }

    #[test]
    fn cancel_large_image_archive_during_generation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = with_photo(
            dir.path(),
            &format!("id;foto\n{}", "1;foto.png\n".repeat(500)),
        )?;
        let path = dir.path().join("lote.zip");
        fs::write(&path, b"anterior")?;
        app.start_data(Request::Archive(path.clone(), output::PROJECT_EXT))?;
        let task = app.data_task.as_ref().unwrap();
        let start = std::time::Instant::now();
        while task.progress.done.load(Ordering::Relaxed) == 0 && !task.worker.is_finished() {
            assert!(start.elapsed().as_secs() < 30);
            std::thread::yield_now();
        }
        task.progress.cancel.store(true, Ordering::Relaxed);
        let progress = task.progress.clone();
        app.finish_data()?;
        assert!((1..500).contains(&progress.done.load(Ordering::Relaxed)));
        assert_eq!(fs::read(path)?, b"anterior");
        assert_eq!(fs::read_dir(dir.path())?.count(), 2);
        assert!(app.message.contains("cancelada"));
        Ok(())
    }
}
