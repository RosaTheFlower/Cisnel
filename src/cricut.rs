// SPDX-License-Identifier: GPL-3.0-or-later
//! Arquivo para as máquinas Cricut. Elas só recebem trabalhos do programa do fabricante, por uma
//! conexão cifrada, então o Cisnel não corta direto nelas: prepara o SVG na medida certa.
use super::*;
use crate::curves::Contour;
use crate::theme::t;
use crate::ui::{heading, note};
use egui::Ui;
use std::fmt::Write;

const INCH: f64 = 25.4;
/// Escala dos SVG sem unidade no programa da Cricut, a mesma que o Illustrator grava.
const PER_INCH: f64 = 72.;

/// Maior corte publicado para a máquina com a base escolhida, em mm. Sem base, vale o material próprio
/// da marca, que entra direto na máquina.
fn area(model: &str, mat: &str) -> Pt {
    let border = if model.starts_with("Cricut_Joy") {
        0.25
    } else {
        0.5
    };
    match (model, mat) {
        ("Cricut_Joy", "no_mat") => [4.5 * INCH, 48. * INCH],
        ("Cricut_Joy_Xtra", "no_mat") => [8.5 * INCH, 48. * INCH],
        (_, "no_mat") => [11.7 * INCH, 144. * INCH],
        _ => crate::canvas::mat_size(mat, [0.; 2]).map(|v| v - border * INCH),
    }
}

/// Se cabe na área, em pé ou deitado.
fn fits(size: Pt, area: Pt) -> bool {
    let within = |a: f64, b: f64| a <= area[0] + 0.01 && b <= area[1] + 0.01;
    within(size[0], size[1]) || within(size[1], size[0])
}
/// Peças com linha de máquina que tocam a folha.
fn pieces(doc: &Doc) -> Vec<&Shape> {
    doc.visible()
        .filter(|s| s.action != Action::Print && !s.paths.is_empty())
        .filter(|s| plotter::on_sheet(s, doc.size))
        .collect()
}
fn whole(pieces: &[&Shape]) -> Option<Bounds> {
    bounds(pieces.iter().copied())
}
fn closed(path: &Path) -> bool {
    path.len() > 3 && path.first() == path.last()
}
fn contours(s: &Shape) -> Vec<Contour> {
    if s.curves.len() == s.paths.len() {
        return s.curves.clone();
    }
    let contour = |p: &Path| {
        let shut = closed(p);
        let points = &p[..p.len() - usize::from(shut)];
        Contour {
            nodes: points
                .iter()
                .map(|&q| crate::curves::Node::corner(q))
                .collect(),
            closed: shut,
        }
    };
    s.paths.iter().map(contour).collect()
}
/// Vira os furos para o lado contrário da borda. Sem isso, o programa da Cricut pode enchê-los.
fn wind(list: &mut [Contour], paths: &[Path]) {
    use geo::{Area, Contains, LineString, Point, Polygon};
    let polygons: Vec<_> = paths
        .iter()
        .map(|p| Polygon::new(LineString::from(p.clone()), vec![]))
        .collect();
    for (i, contour) in list.iter_mut().enumerate() {
        if !contour.closed {
            continue;
        }
        let start = Point::from(paths[i][0]);
        let depth = (polygons.iter().enumerate())
            .filter(|(k, p)| *k != i && closed(&paths[*k]) && p.contains(&start))
            .count();
        if (polygons[i].signed_area() > 0.) != depth.is_multiple_of(2) {
            contour.reverse();
        }
    }
}
/// SVG só com traços e cores lisas: sem texto, imagem, máscara nem unidade, que são recusados.
pub(crate) fn svg(doc: &Doc) -> Result<String> {
    let list = pieces(doc);
    let area = whole(&list).context("Não há linhas de corte nesta folha")?;
    let scale = PER_INCH / INCH;
    let place = |p: Pt| -> Pt {
        std::array::from_fn(|i| ((p[i] - area.min[i]) * scale * 1e4).round() / 1e4)
    };
    let [w, h] = place(area.max).map(|v| v.max(0.01));
    let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}">"#);
    for s in list {
        let mut all = contours(s);
        wind(&mut all, &s.paths);
        // O que não é corte fechado sai só com a linha, para virar vinco ou caneta no outro programa.
        let solid = s.action == Action::Cut && all.iter().all(|c| c.closed);
        let [r, g, b] = if s.fill {
            s.color
        } else {
            s.appearance.edge.unwrap_or(s.color)
        };
        let ink = format!("#{r:02x}{g:02x}{b:02x}");
        let look = if solid {
            format!(r#"fill="{ink}""#)
        } else {
            format!(r#"fill="none" stroke="{ink}" stroke-width="0.5""#)
        };
        let mut d = String::new();
        for mut contour in all {
            contour.nodes.iter_mut().for_each(|n| n.transform(place));
            d.push_str(&contour.svg());
        }
        write!(out, r#"<path {look} d="{d}"/>"#)?;
    }
    out.push_str("</svg>");
    Ok(out)
}

fn measure([w, h]: Pt) -> String {
    format!("{w:.1} × {h:.1} mm").replace('.', ",")
}
fn inches([w, h]: Pt) -> String {
    format!("{:.2} × {:.2}", w / INCH, h / INCH).replace('.', ",")
}

impl App {
    pub(crate) fn on_cricut(&self) -> bool {
        plotter::cricut(&self.fleet.setup.model)
    }
    /// O que vai no arquivo e se cabe na máquina, no lugar dos ajustes de força e lâmina.
    pub(crate) fn cricut_cut(&mut self, ui: &mut Ui) {
        let doc = self.stage_batch().doc;
        let list = pieces(&doc);
        let setup = &self.fleet.setup;
        let area = area(&setup.model, &setup.mat);
        note(
            ui,
            &format!("Corta até {}, com a base de Folha e base.", measure(area)),
        );
        let Some(size) = whole(&list).map(|b| b.size()) else {
            ui.colored_label(t(ui).aviso, "Não há linhas de corte nesta folha.");
            return;
        };
        heading(ui, "O que vai no arquivo");
        for (action, one, many) in [
            (Action::Cut, "peça para cortar", "peças para cortar"),
            (Action::Score, "peça para vincar", "peças para vincar"),
            (Action::Draw, "peça para desenhar", "peças para desenhar"),
        ] {
            let n = list.iter().filter(|s| s.action == action).count();
            if n > 0 {
                ui.label(crate::ui::count(n, one, many));
            }
        }
        ui.label(format!("Medida: {}", measure(size)));
        let big = list.iter().filter(|s| !fits(s.bbox().size(), area)).count();
        if big > 0 {
            let text = crate::ui::count(big, "peça não cabe", "peças não cabem");
            let text = format!("{text} nesta máquina. Diminua ou divida antes de salvar.");
            ui.colored_label(t(ui).aviso, text);
        } else if !fits(size, area) {
            note(
                ui,
                "O conjunto é maior que a área de corte. O Design Space pode dividir em mais de uma base.",
            );
        }
        let printed = doc.visible().filter(|s| s.action == Action::Print).count();
        if printed > 0 {
            let text = crate::ui::count(
                printed,
                "item só de impressão fica",
                "itens só de impressão ficam",
            );
            note(ui, &format!("{text} fora do arquivo."));
        }
        if doc.marks {
            note(
                ui,
                "A Cricut não lê as marcas de registro desta folha. Ela usa as que o Design Space imprime.",
            );
        }
        note(
            ui,
            "Material, força, velocidade e passadas são escolhidos no Design Space.",
        );
    }
    /// O passo a passo, no lugar da busca por cabo e Bluetooth.
    pub(crate) fn cricut_steps(&mut self, ui: &mut Ui) {
        heading(ui, "Como cortar nesta máquina");
        note(
            ui,
            "A Cricut só aceita trabalhos do programa dela, o Design Space. O Cisnel salva o arquivo na medida certa, e o corte sai por lá.",
        );
        let doc = self.stage_batch().doc;
        let size = whole(&pieces(&doc)).map(|b| b.size());
        let check = size.map_or_else(
            || "Confira a medida das peças.".to_owned(),
            |s| {
                format!(
                    "Confira a medida: {}, ou {} em polegadas. Se mudar, corrija em Size.",
                    measure(s),
                    inches(s)
                )
            },
        );
        for (n, step) in [
            "Em Corte, clique em Salvar para o Design Space.",
            "No Design Space, use Upload e escolha o arquivo.",
            &check,
            "Selecione tudo e use Attach, para as peças não saírem do lugar.",
            "Troque para Score o que for vinco e para Pen o que for caneta.",
            "Clique em Make It, escolha o material e corte.",
        ]
        .into_iter()
        .enumerate()
        {
            ui.label(format!("{}. {step}", n + 1));
        }
    }
    pub(crate) fn save_cricut(&mut self, doc: &Doc) -> Result<()> {
        let bytes = svg(doc)?;
        let size = whole(&pieces(doc)).map(|b| measure(b.size()));
        let dialog = rfd::FileDialog::new()
            .add_filter("SVG para Cricut", &["svg"])
            .set_file_name(format!("{} Cricut.svg", self.title()));
        let Some(path) = dialog.save_file() else {
            return Ok(());
        };
        let path = self.export_path(path, "svg")?;
        write_atomic(&path, bytes.as_bytes())?;
        self.message = format!(
            "Salvo em {}. No Design Space, a medida deve ser {}",
            path.display(),
            size.unwrap_or_default()
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use resvg::usvg;

    fn frame(x: f64, y: f64, side: f64) -> Path {
        Bounds::between([x, y], [x + side, y + side]).rect()
    }
    fn sheet(shapes: Vec<Shape>) -> Doc {
        Doc {
            size: [200.; 2],
            shapes,
            ..Default::default()
        }
    }

    #[test]
    fn size_and_holes_survive_in_the_other_scale() -> Result<()> {
        // Um quadrado de 1 polegada com um furo, os dois desenhados no mesmo sentido.
        let ring = Shape::new(
            "Anel",
            vec![frame(30., 40., 25.4), frame(35., 45., 10.)],
            TEAL,
        );
        let xml = svg(&sheet(vec![ring]))?;
        assert!(xml.contains(r#"viewBox="0 0 72 72""#), "{xml}");
        assert!(!xml.contains("mm") && !xml.contains("width=\""), "{xml}");
        // Sem unidade, o leitor padrão usa 96 por polegada. O desenho continua com 72 unidades.
        let tree = usvg::Tree::from_str(&xml, &Default::default())?;
        assert_eq!(tree.size().width(), 72.);
        // Com a regra comum de preenchimento, o furo continua vazio.
        let mut map = resvg::tiny_skia::Pixmap::new(72, 72).unwrap();
        resvg::render(&tree, Default::default(), &mut map.as_mut());
        let alpha = |x, y| map.pixel(x, y).unwrap().alpha();
        assert_eq!((alpha(4, 4), alpha(28, 28), alpha(60, 60)), (255, 0, 255));
        Ok(())
    }
    #[test]
    fn only_plain_machine_lines_go() -> Result<()> {
        let mut photo = Shape::new("Foto", vec![frame(0., 0., 90.)], TEAL);
        photo.action = Action::Print;
        let mut fold = Shape::new("Vinco", vec![vec![[10., 10.], [60., 10.]]], TEAL);
        fold.action = Action::Score;
        let mut hidden = Shape::new("Oculta", vec![frame(0., 0., 150.)], TEAL);
        hidden.hidden = true;
        let away = Shape::new("Fora", vec![frame(500., 0., 20.)], TEAL);
        let cut = Shape::new("Corte", vec![frame(10., 10., 50.)], TEAL);
        let doc = sheet(vec![photo, fold, hidden, away, cut]);
        let xml = svg(&doc)?;
        let tree = usvg::roxmltree::Document::parse(&xml)?;
        let kinds: Vec<_> = tree
            .root_element()
            .children()
            .map(|n| n.tag_name().name())
            .collect();
        assert_eq!(kinds, ["path", "path"]);
        let looks: Vec<_> = (tree.root_element().children())
            .map(|n| n.attribute("fill"))
            .collect();
        assert_eq!(looks[0], Some("none"));
        assert_ne!(looks[1], Some("none"));
        assert_eq!(whole(&pieces(&doc)).unwrap().size(), [50.; 2]);
        assert!(svg(&sheet(vec![])).is_err());
        Ok(())
    }
    #[test]
    fn pieces_may_turn_to_fit() {
        let joy = area("Cricut_Joy", "joy_4_5x6_5");
        assert!((joy[0] - 107.95).abs() < 1e-9 && (joy[1] - 158.75).abs() < 1e-9);
        assert!(fits([150., 100.], joy) && fits(joy, joy));
        assert!(!fits([110., 110.], joy) && !fits([20., 160.], joy));
        assert!(fits([20., 160.], area("Cricut_Joy", "joy_4_5x12")));
        assert!((area("Cricut_Maker", "cricut_12x12")[0] - 292.1).abs() < 1e-9);
    }
    #[test]
    fn every_machine_shares_the_list_and_keeps_its_own_mats() {
        let mut brands: Vec<_> = plotter::MODELS.iter().map(|m| plotter::cricut(m)).collect();
        brands.dedup();
        assert_eq!(brands, [false, true]);
        for model in plotter::MODELS {
            for size in [[100., 100.], [200., 297.], [900., 900.]] {
                let mat = plotter::auto_mat(model, size);
                assert!(plotter::mat_serves(model, mat), "{model} {mat}");
                assert!(plotter::MATS.iter().any(|m| m.0 == mat), "{mat}");
                assert_ne!(crate::canvas::mat_size(mat, [1.; 2]), [1.; 2], "{mat}");
            }
        }
        assert!(!plotter::mat_serves("Cameo4", "joy_4_5x12"));
        assert!(!plotter::mat_serves("Cricut_Joy", "cameo_12x12"));
    }
    #[test]
    fn choosing_a_cricut_keeps_the_project_and_the_preview_matches_the_file() -> Result<()> {
        let mut fold = Shape::new("Vinco", vec![vec![[10., 10.], [60., 10.]]], TEAL);
        fold.action = Action::Score;
        let cut = Shape::new("Corte", vec![frame(10., 10., 50.)], TEAL);
        let mut app = App {
            doc: sheet(vec![fold, cut]),
            ..App::default()
        };
        (app.doc.marks, app.doc.pressure, app.doc.speed) = (true, 38, 25.);
        app.fleet.setup.mat = "cameo_12x12".into();
        app.fleet.setup.auto_mat = false;
        app.fleet.setup.mirror_x = true;
        let before = app.doc.clone();
        app.fleet.setup.model = "Cricut_Joy".into();
        app.machine_changed();
        app.follow_mat();
        assert!(app.doc == before);
        assert_eq!(app.fleet.setup.mat, "joy_4_5x12");
        assert!(!app.marks_stop(crate::marks_guard::Next::Open));
        let batch = app.batch();
        assert!(!batch.setup.mirror_x);
        // As duas linhas aparecem na prévia e no arquivo, uma vez cada.
        assert_eq!(plotter::preview_passes(&batch.doc, &batch.setup).len(), 2);
        assert_eq!(svg(&batch.doc)?.matches("<path").count(), 2);
        let err = plotter::job(&batch.doc, &batch.setup, true).err().unwrap();
        assert!(err.to_string().contains("Design Space"));
        // De volta à outra marca, a base volta junto.
        app.fleet.setup.model = "Cameo4".into();
        app.follow_mat();
        assert!(app.fleet.setup.mat.starts_with("cameo"));
        Ok(())
    }
}
