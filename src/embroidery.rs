// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

pub fn supported(extension: &str) -> bool {
    matches!(extension, "pes" | "dst" | "exp" | "jef" | "xxx")
}
fn libs() -> Result<PathBuf> {
    let target = crate::components::root("embroidery-libs/pyembroidery")
        .context("Componente opcional de bordado indisponível")?;
    Ok(target.join("embroidery-libs"))
}
fn python(script: &str, path: &std::path::Path) -> Result<Vec<u8>> {
    let folder = libs()?;
    ensure!(
        folder.join("pyembroidery").is_dir(),
        "O leitor de bordados vem no Cisnel.exe completo"
    );
    let mut command = crate::components::python()?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let result = command
        .args([script])
        .arg(folder)
        .arg(path)
        .output()
        .context("Python 3.13 indisponível")?;
    ensure!(
        result.status.success(),
        "Bordado inválido. {}",
        String::from_utf8_lossy(&result.stderr)
            .lines()
            .last()
            .unwrap_or_default()
    );
    Ok(result.stdout)
}
pub fn load(file: &std::path::Path) -> Result<Vec<Shape>> {
    ensure!(
        fs::metadata(file)?.len() < 64_000_000,
        "Bordado acima de 64 MB"
    );
    let data = python(include_str!("embroidery.py"), file)?;
    let records: Vec<(u32, Option<Color>, Vec<Path>)> = serde_json::from_slice(&data)?;
    let mut shapes = vec![];
    for (index, color, paths) in records {
        let mut shape = Shape::new(
            &format!("Bordado • fio {}", index + 1),
            paths,
            color.unwrap_or(COLORS[index as usize % COLORS.len()]),
        );
        shape.layer = index + 1;
        shape.embroidery_thread = Some(index + 1);
        shape.fill = false;
        shape.action = Action::Draw;
        shapes.push(shape);
    }
    let b = bounds(&shapes).context("Sem segmentos de bordado")?;
    ensure!(
        b.size().iter().all(|x| *x < 10000.),
        "Dimensões do bordado inválidas"
    );
    for s in &mut shapes {
        s.translate([10. - b.min[0], 10. - b.min[1]])
    }
    Ok(shapes)
}
fn applique(thread: &Shape) -> Result<Shape> {
    use geo::{LineString, Polygon, Validation};
    let mut contours = Vec::new();
    for line in &thread.paths {
        if !closed(line) {
            continue;
        }
        let polygon = Polygon::new(LineString::from(line.clone()), vec![]);
        if polygon.is_valid() {
            contours.push(line.clone());
        }
    }
    ensure!(
        !contours.is_empty(),
        "O fio não contém contornos fechados válidos. Escolha o fio de posicionamento."
    );
    let mut cut = Shape::new(
        &format!("Aplique • {}", thread.name),
        contours,
        thread.color,
    );
    cut.fill = false;
    cut.action = Action::Cut;
    Ok(cut)
}

impl App {
    pub fn embroidery_panel(&mut self, ui: &mut egui::Ui) {
        let threads: Vec<_> = self
            .doc
            .shapes
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.hidden && s.embroidery_thread.is_some())
            .map(|(index, _)| index)
            .collect();
        if threads.is_empty() {
            return;
        }
        ui.collapsing("Aplique de bordado", |ui| {
            ui.label("Escolha o fio de posicionamento. Apenas contornos fechados válidos serão copiados para corte. Os pontos originais permanecem na folha.");
            for index in threads {
                let thread = &self.doc.shapes[index];
                let clicked = ui.push_id(("applique", index), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        crate::ui::dot(ui, thread.color);
                        ui.label(format!("{} · camada {}", thread.name, thread.layer));
                        crate::shell::edit_sections::act(ui, "Copiar para corte").clicked()
                    }).inner
                }).inner;
                if clicked {
                    self.run(|app| {
                        let source = &app.doc.shapes[index];
                        let cut = applique(source)?;
                        let count = cut.paths.len();
                        let skipped = source.paths.len() - count;
                        app.add(vec![cut], false);
                        app.message = format!(
                            "Aplique • {} para corte • {}",
                            crate::ui::count(count, "contorno", "contornos"),
                            crate::ui::count(skipped, "percurso ignorado", "percursos ignorados")
                        );
                        Ok(())
                    });
                    break;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_thread_survives_rename() -> Result<()> {
        let path = Bounds::between([10., 10.], [25., 25.]).rect();
        let mut old = Shape::new("Bordado • fio 3", vec![path], TEAL);
        old.action = Action::Draw;
        old.layer = 8;
        let legacy = Doc {
            shapes: vec![old],
            ..Default::default()
        };
        let bytes = serde_json::to_vec(&legacy)?;
        let mut doc: Doc = serde_json::from_slice(&bytes)?;
        assert_eq!(doc.shapes[0].embroidery_thread, Some(3));
        doc.shapes[0].name = "Pétala".into();
        let saved: Doc = serde_json::from_slice(&serde_json::to_vec(&doc)?)?;
        assert_eq!(saved.shapes[0].embroidery_thread, Some(3));
        assert_eq!(applique(&saved.shapes[0])?.embroidery_thread, None);
        Ok(())
    }
    #[test]
    fn applique_only_copies_closed_simple_paths() -> Result<()> {
        let outer = Bounds::between([5., 5.], [30., 30.]).rect();
        let hole = Bounds::between([12., 12.], [18., 18.]).rect();
        let open = vec![[0., 0.], [2., 0.], [2., 2.], [0., 0.1]];
        let crossed = vec![[0., 0.], [2., 2.], [0., 2.], [2., 0.], [0., 0.]];
        let mut thread = Shape::new("Bordado • fio 1", vec![open, crossed], TEAL);
        thread.action = Action::Draw;
        assert!(applique(&thread).is_err());
        thread.paths.extend([outer.clone(), hole.clone()]);
        let cut = applique(&thread)?;
        assert_eq!(cut.paths, vec![outer, hole]);
        assert!(cut.action == Action::Cut && !cut.fill);
        assert!(thread.action == Action::Draw && thread.paths.len() == 4);
        Ok(())
    }
    #[test]
    fn thread_jump_is_not_a_drawn_line() -> Result<()> {
        if libs().is_err() {
            println!("Pulado: sem o componente de bordado");
            return Ok(());
        }
        let temp = tempfile::tempdir()?;
        for ext in ["pes", "dst", "exp", "jef", "xxx"] {
            let path = temp.path().join(format!("fio.{ext}"));
            python(
                r#"import sys
sys.path.insert(0,sys.argv[1])
import pyembroidery as e
p=e.EmbPattern()
p.add_thread("red")
p.add_thread("blue")
p.stitch(0,0)
p.stitch(40,0)
p.move(0,80)
p.stitch(0,0)
p.stitch(40,0)
p.color_change()
p.stitch(0,0)
p.stitch(0,30)
p.end()
p.write(sys.argv[2])"#,
                &path,
            )?;
            let art = load(&path)?;
            assert!(art.iter().all(|s| s.action == Action::Draw
                && !s.fill
                && s.embroidery_thread == Some(s.layer)));
            assert!(
                art.iter()
                    .flat_map(|s| &s.paths)
                    .all(|p| p.windows(2).all(|v| distance(v[0], v[1]) <= 4.01)),
                "{ext}"
            );
            assert!((bounds(&art).unwrap().size()[0] - 8.).abs() < 0.11, "{ext}");
        }
        Ok(())
    }
}
