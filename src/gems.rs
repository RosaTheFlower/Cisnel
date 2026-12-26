// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Pattern {
    orientation: usize,
    angle: f64,
    sequence: Vec<Shape>,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct GemFile {
    version: u8,
    diameter: f64,
    gap: f64,
    pattern: Pattern,
}

impl GemFile {
    const LIMIT: u64 = 8 * 1024 * 1024;
    fn validate(&self) -> Result<()> {
        ensure!(self.version == 1, "Versão de padrão de strass incompatível");
        ensure!(
            (0.5..=50.).contains(&self.diameter) && (0.1..=100.).contains(&self.gap),
            "Diâmetro ou espaço inválido"
        );
        let p = &self.pattern;
        ensure!(
            p.orientation < 3 && (-180.0..=180.).contains(&p.angle),
            "Orientação inválida"
        );
        ensure!(p.sequence.len() <= 32, "Máximo de 32 pedras por padrão");
        ensure!(
            p.sequence.iter().all(|s| s.raster.is_none()
                && !s.paths.is_empty()
                && s.paths.iter().all(|path| path.len() >= 4 && closed(path))
                && s.curves.iter().all(|c| c.closed)),
            "O padrão exige vetores fechados"
        );
        Doc {
            shapes: p.sequence.clone(),
            ..Default::default()
        }
        .validate()?;
        ensure!(
            p.sequence
                .iter()
                .all(|s| s.bbox().size().iter().all(|v| *v > 0.001)),
            "Pedra sem dimensão válida"
        );
        Ok(())
    }
    fn load(path: &std::path::Path) -> Result<Self> {
        use std::io::Read;
        let mut bytes = vec![];
        std::fs::File::open(path)?
            .take(Self::LIMIT + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= Self::LIMIT, "Padrão maior que 8 MiB");
        let data: Self = serde_json::from_slice(&bytes).context("Arquivo de strass inválido")?;
        data.validate()?;
        Ok(data)
    }
    fn save(&self, path: &std::path::Path) -> Result<()> {
        use std::io::Write;
        self.validate()?;
        let bytes = serde_json::to_vec(self)?;
        ensure!(bytes.len() as u64 <= Self::LIMIT, "Padrão maior que 8 MiB");
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("Pasta inválida")?)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}

impl App {
    pub fn gem_controls(&mut self, ui: &mut egui::Ui) {
        let list: Vec<_> = if self.sel.is_empty() {
            self.doc.visible().collect()
        } else {
            self.sel.iter().map(|&i| &self.doc.shapes[i]).collect()
        };
        let totals = count_stones(&list);
        if !totals.is_empty() {
            ui.strong(format!(
                "Total de pedras • {}",
                totals.values().sum::<usize>()
            ));
            for (size, count) in &totals {
                ui.label(format!("{:.2} mm • {count}", *size as f64 / 100.));
            }
        }
        ui.separator();
        ui.strong("Strass avançados");
        ui.horizontal_wrapped(|ui| {
            let dialog = || rfd::FileDialog::new().add_filter("Padrão de strass", &["srgems"]);
            if crate::shell::edit_sections::act(ui, "Salvar padrão").clicked()
                && let Some(path) = dialog().set_file_name("Strass.srgems").save_file()
            {
                self.run(|a| {
                    GemFile {
                        version: 1,
                        diameter: a.diameter,
                        gap: a.gap,
                        pattern: a.gems.clone(),
                    }
                    .save(&path)
                });
            }
            if crate::shell::edit_sections::act(ui, "Abrir padrão")
                .on_hover_text("Restaura pedras, orientação, diâmetro e espaço compartilhado.")
                .clicked()
                && let Some(path) = dialog().pick_file()
            {
                self.run(|a| {
                    let file = GemFile::load(&path)?;
                    a.gems = file.pattern;
                    a.diameter = file.diameter;
                    a.gap = file.gap;
                    Ok(())
                });
            }
        });
        egui::ComboBox::from_id_salt("gem_angle")
            .selected_text(["Padrão", "Centro", "Perpendicular"][self.gems.orientation])
            .show_ui(ui, |ui| {
                for (i, label) in ["Padrão", "Centro", "Perpendicular"]
                    .into_iter()
                    .enumerate()
                {
                    ui.selectable_value(&mut self.gems.orientation, i, label);
                }
            });
        crate::shell::edit_sections::amount(
            ui,
            "Ângulo",
            &mut self.gems.angle,
            -180. ..=180.,
            "°",
            1,
        );
        ui.label("Selecione uma pedra e adicione ao padrão. Depois selecione a arte de destino.");
        if crate::shell::edit_sections::act(ui, "Adicionar seleção ao padrão").clicked() {
            self.run(|a| {
                let items = a.chosen_drawn();
                ensure!(
                    !items.is_empty() && items.len() + a.gems.sequence.len() <= 32,
                    "Escolha até 32 formas."
                );
                ensure!(
                    items.iter().all(|s| s.paths.iter().all(closed)
                        && s.bbox().size().iter().all(|v| *v > 0.001)),
                    "Use formas fechadas."
                );
                a.gems.sequence.extend(items);
                Ok(())
            })
        }
        let mut remove = None;
        let mut up = None;
        for (i, s) in self.gems.sequence.iter().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if ui.small_button("×").clicked() {
                        remove = Some(i);
                    }
                    if i > 0
                        && crate::shell::edit_sections::icon_tile(
                            ui,
                            crate::icons::Icon::ArrowUp,
                            "Subir",
                            true,
                            false,
                            egui::vec2(24., 24.),
                        )
                    {
                        up = Some(i);
                    }
                    crate::ui::dot(ui, s.color);
                    ui.label(format!("{} · {}", i + 1, s.name));
                });
            });
        }
        if let Some(i) = up {
            self.gems.sequence.swap(i, i - 1);
        }
        if let Some(i) = remove {
            self.gems.sequence.remove(i);
        }
        if self.gems.sequence.is_empty() {
            ui.label("Padrão atual • círculo");
        } else if crate::shell::edit_sections::act(ui, "Limpar padrão").clicked() {
            self.gems.sequence.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                "Na borda",
                "Interior radial",
                "Interior linear",
                "Interior hexagonal",
            ]
            .into_iter()
            .enumerate()
            {
                if ui.button(label).clicked() {
                    self.run(|a| {
                        let result = a.gems.generate(&a.chosen(), a.diameter, a.gap, mode)?;
                        a.add(result, false);
                        Ok(())
                    })
                }
            }
        });
    }
}

impl Pattern {
    fn generate(&self, source: &[Shape], size: f64, gap: f64, mode: usize) -> Result<Vec<Shape>> {
        let center = bounds(source)
            .context("Selecione a arte de destino")?
            .center();
        let mut templates = self.sequence.clone();
        if templates.is_empty() {
            templates.push(Shape::new(
                "Strass",
                vec![radial(Bounds::between([-1.; 2], [1.; 2]), 24, false)],
                TEAL,
            ));
        }
        for item in &mut templates {
            let origin = item.bbox().center();
            let radius = item
                .paths
                .iter()
                .flatten()
                .map(|&p| distance(p, origin))
                .fold(0., f64::max);
            ensure!(radius > 0.0001, "Pedra inválida");
            item.transform(|[x, y]| {
                [
                    (x - origin[0]) * size / (2. * radius),
                    (y - origin[1]) * size / (2. * radius),
                ]
            });
            item.text = None;
            item.action = Action::Cut;
            item.group = 0;
            item.subgroups.clear();
        }
        let pitch = size + gap;
        let mut placements = Vec::new();
        if mode >= 2 {
            for path in crate::production::stone_grid(source, size, gap, mode == 3)?.paths {
                placements.push((Bounds::between(path[0], path[12]).center(), 0.));
            }
        } else {
            for s in source {
                let mut paths = s.paths.clone();
                let mut poly = if mode == 1 {
                    ensure!(
                        paths.iter().all(closed),
                        "Feche os caminhos para preencher o interior."
                    );
                    Some(s.polygons())
                } else {
                    None
                };
                for _ in 0..=10000 {
                    if paths.is_empty() {
                        break;
                    }
                    for path in &paths {
                        let length: f64 = path.windows(2).map(|w| distance(w[0], w[1])).sum();
                        if length < size {
                            continue;
                        }
                        let count = (length / pitch).floor().max(1.);
                        let step = length / count;
                        let mut offset = 0.;
                        for edge in path.windows(2) {
                            let len = distance(edge[0], edge[1]);
                            if len < 1e-8 {
                                continue;
                            }
                            let [dx, dy] = [edge[1][0] - edge[0][0], edge[1][1] - edge[0][1]];
                            while offset < len - 1e-7 {
                                ensure!(placements.len() < 50000, "Aumente o espaçamento.");
                                placements.push((
                                    [
                                        edge[0][0] + dx * offset / len,
                                        edge[0][1] + dy * offset / len,
                                    ],
                                    dy.atan2(dx).to_degrees(),
                                ));
                                offset += step;
                            }
                            offset -= len;
                        }
                    }
                    // Cada volta parte da anterior: encolher duas vezes dá o mesmo que uma só.
                    let Some(region) = &mut poly else { break };
                    *region = crate::production::shrink(region, pitch);
                    paths = rings(region);
                }
            }
        }
        let mut result = Vec::new();
        let mut occupied = std::collections::HashMap::<(i32, i32), Vec<Pt>>::new();
        let mut points = 0;
        for (pos, tangent) in placements {
            let [x, y] = pos.map(|v| (v / pitch).floor() as i32);
            if (x - 1..=x + 1).any(|i| {
                (y - 1..=y + 1).any(|j| {
                    occupied
                        .get(&(i, j))
                        .is_some_and(|v| v.iter().any(|&p| distance(p, pos) < size - 1e-6))
                })
            }) {
                continue;
            }
            occupied.entry((x, y)).or_default().push(pos);
            let template = &templates[result.len() % templates.len()];
            points += template.paths.iter().map(Vec::len).sum::<usize>();
            ensure!(
                result.len() < 10000 && points <= 2_000_000,
                "Reduza o número de pedras ou simplifique o padrão."
            );
            let mut item = template.clone();
            let angle = self.angle
                + match self.orientation {
                    1 => (center[1] - pos[1]).atan2(center[0] - pos[0]).to_degrees() + 90.,
                    2 => tangent,
                    _ => 0.,
                };
            item.rotate([0.; 2], angle);
            item.translate(pos);
            result.push(item);
        }
        ensure!(!result.is_empty(), "Aumente a peça ou reduza o diâmetro.");
        Ok(result)
    }
}
#[test]
fn mixed_radial_pattern() -> Result<()> {
    let outer = Shape::new("Base", vec![Bounds::between([0.; 2], [30.; 2]).rect()], INK);
    let mut p = Pattern {
        orientation: 2,
        angle: 0.,
        sequence: vec![
            Shape::new("A", vec![Bounds::between([0.; 2], [2., 4.]).rect()], INK),
            Shape::new("B", vec![Bounds::between([0.; 2], [2., 4.]).rect()], TEAL),
        ],
    };
    let result = p.generate(std::slice::from_ref(&outer), 3., 2., 1)?;
    assert_eq!(result[0].color, INK);
    assert_eq!(result[1].color, TEAL);
    assert!(result.iter().any(|s| s.bbox().min.iter().all(|v| *v > 3.)));
    assert!(result[0].bbox().size()[0] < result[0].bbox().size()[1]);
    assert!(result[6].bbox().size()[0] > result[6].bbox().size()[1]);
    p.angle = 90.;
    for mode in [0, 2, 3] {
        let items = p.generate(std::slice::from_ref(&outer), 3., 2., mode)?;
        assert!(items[0].bbox().size()[0] > items[0].bbox().size()[1]);
    }
    Ok(())
}

#[test]
fn gem_file_roundtrip() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("Padrão.srgems");
    let mut data = GemFile {
        version: 1,
        diameter: 3.5,
        gap: 0.8,
        pattern: Pattern {
            orientation: 2,
            angle: -45.,
            sequence: [TEAL, INK]
                .into_iter()
                .map(|color| {
                    Shape::new("A", vec![Bounds::between([0.; 2], [2., 4.]).rect()], color)
                })
                .collect(),
        },
    };
    data.save(&path)?;
    let read = GemFile::load(&path)?;
    assert_eq!(read.pattern.sequence, data.pattern.sequence);
    assert_eq!(
        (
            read.pattern.orientation,
            read.pattern.angle,
            read.diameter,
            read.gap
        ),
        (2, -45., 3.5, 0.8)
    );
    data.pattern.orientation = 3;
    assert!(data.save(&path).is_err());
    assert_eq!(GemFile::load(&path)?.pattern.orientation, 2);
    std::fs::write(&path, serde_json::to_vec(&data)?)?;
    assert!(GemFile::load(&path).is_err());
    data.pattern.orientation = 0;
    data.version = 2;
    assert!(data.validate().is_err());
    data.version = 1;
    std::fs::File::create(&path)?.set_len(GemFile::LIMIT + 1)?;
    assert!(GemFile::load(&path).is_err());
    data.pattern.sequence[0].paths[0].pop();
    assert!(data.validate().is_err());
    Ok(())
}

/// Pedras por diâmetro, em centésimos de milímetro.
fn count_stones(shapes: &[&Shape]) -> std::collections::BTreeMap<i64, usize> {
    let mut out = std::collections::BTreeMap::new();
    for s in shapes
        .iter()
        .filter(|s| s.name.to_lowercase().contains("strass"))
    {
        for path in s.paths.iter().filter(|p| closed(p)) {
            let mut piece = Shape::new("", vec![path.clone()], INK);
            piece.curves.clear();
            let [w, h] = piece.bbox().size();
            *out.entry((w.max(h) * 100.).round() as i64).or_insert(0) += 1;
        }
    }
    out
}

#[test]
fn stones_are_counted_by_size() -> Result<()> {
    let square = Shape::new("Q", vec![Bounds::between([0.; 2], [40.; 2]).rect()], INK);
    let small = stones(std::slice::from_ref(&square), 3., 1.)?;
    let big = stones(std::slice::from_ref(&square), 5., 1.)?;
    let totals = count_stones(&[&small, &big, &square]);
    assert_eq!(totals.values().copied().collect::<Vec<_>>(), [40, 26]);
    assert_eq!(totals.keys().copied().collect::<Vec<_>>(), [300, 500]);
    Ok(())
}
#[test]
fn a_full_sheet_of_stones_is_measured_piece_by_piece() -> Result<()> {
    use geo::Area;
    let base = Shape::new("Q", vec![Bounds::between([0.; 2], [100.; 2]).rect()], INK);
    let grid = crate::production::stone_grid(std::slice::from_ref(&base), 3., 1., false)?;
    assert_eq!(grid.paths.len(), 25 * 25);
    // Cada pedra é um polígono de 24 lados, e nenhuma toca a outra.
    let one = 24. * 0.5 * 1.5 * 1.5 * (std::f64::consts::TAU / 24.).sin();
    let area = grid.polygons();
    assert_eq!(area.0.len(), 625);
    assert!((area.unsigned_area() / (625. * one) - 1.).abs() < 1e-9);
    // Sobrepostas, a área em comum some no preenchimento e soma na união.
    let mut two = grid.clone();
    two.paths.truncate(2);
    let step = two.paths[0][0][0] - two.paths[1][0][0];
    for p in &mut two.paths[1] {
        p[0] += step + 1.5;
    }
    let (odd, all) = (
        two.polygons().unsigned_area(),
        combine::solid(&two).unsigned_area(),
    );
    assert!(odd < all && all < 2. * one && (all - odd - (2. * one - all)).abs() < 1e-6);
    // Um vazado dentro da forma também fica sem pedras.
    let mut ring = base;
    ring.paths.push(Bounds::between([30.; 2], [70.; 2]).rect());
    let ring = crate::production::stone_grid(&[ring], 3., 1., false)?;
    let hole = Bounds::between([30.; 2], [70.; 2]);
    assert!(ring.paths.iter().flatten().all(|p| !hole.contains(*p)));
    Ok(())
}
