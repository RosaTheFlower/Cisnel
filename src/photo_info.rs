// SPDX-License-Identifier: GPL-3.0-or-later
//! Informações da foto escolhida: medidas, qualidade para imprimir, cores e metadados.
use super::*;
use crate::origin::Origin;
use crate::picture::Picture;
use crate::shell::edit_sections::{bar, choice, title};
use crate::theme::{self, t};
use crate::ui::note;
use egui::{Align2, FontId, Rect, RichText, Sense, Stroke, Ui, vec2};

/// Cores da paleta, da mais para a menos presente.
const COLORS: usize = 8;

#[derive(Default)]
pub(crate) struct Info {
    details: bool,
    of: Option<Arc<Picture>>,
    look: Look,
    task: Option<std::thread::JoinHandle<Look>>,
}
/// O que só se sabe olhando os pontos.
#[derive(Clone, Default)]
struct Look {
    size: [u32; 2],
    palette: Vec<(Color, f64)>,
    see_through: bool,
    gray: bool,
}
impl Look {
    fn of(picture: &Picture) -> Self {
        let Ok(img) = picture.image() else {
            return Self::default();
        };
        let size = [img.width(), img.height()];
        // Uma amostra espalhada diz as mesmas cores que a foto inteira.
        let step = (size[0].max(size[1]) / 220).max(1) as usize;
        let points: Vec<[u8; 4]> = (0..size[1])
            .step_by(step)
            .flat_map(|y| (0..size[0]).step_by(step).map(move |x| (x, y)))
            .map(|(x, y)| img.get_pixel(x, y).0)
            .collect();
        let solid: Vec<Color> = (points.iter())
            .filter(|p| p[3] >= 128)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        Self {
            size,
            see_through: img.pixels().any(|p| p[3] < 255),
            gray: !solid.is_empty()
                && (solid.iter()).all(|c| c.iter().max().unwrap() - c.iter().min().unwrap() <= 6),
            palette: palette(&solid),
        }
    }
}
fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    // O olho separa melhor os verdes.
    let k = [0.3, 0.59, 0.11];
    (0..3).map(|i| k[i] * (a[i] - b[i]).powi(2)).sum()
}
/// As cores que mais aparecem, com a parte de cada uma.
fn palette(points: &[Color]) -> Vec<(Color, f64)> {
    let mut bins = std::collections::BTreeMap::<[u8; 3], (f64, [f64; 3])>::new();
    for c in points {
        let (n, sum) = bins.entry(c.map(|v| v >> 4)).or_default();
        *n += 1.;
        for (total, v) in sum.iter_mut().zip(c) {
            *total += f64::from(*v);
        }
    }
    let bins: Vec<(f64, [f64; 3])> = (bins.into_values())
        .map(|(n, sum)| (n, sum.map(|v| v / n)))
        .collect();
    let Some(first) = bins.iter().max_by(|a, b| a.0.total_cmp(&b.0)) else {
        return vec![];
    };
    // Cada começo é a cor mais presente entre as que ainda estão longe das outras.
    let mut means = vec![first.1];
    while means.len() < COLORS {
        let far = |c: [f64; 3]| means.iter().map(|m| apart(*m, c)).fold(f64::MAX, f64::min);
        let next = (bins.iter())
            .map(|(n, c)| (n * far(*c), *c))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match next.filter(|(_, c)| far(*c) > 60.) {
            Some((_, c)) => means.push(c),
            None => break,
        }
    }
    let mut share = vec![0.; means.len()];
    for _ in 0..12 {
        let mut sums = vec![(0., [0.; 3]); means.len()];
        for (n, c) in &bins {
            let near = (0..means.len())
                .min_by(|&a, &b| apart(means[a], *c).total_cmp(&apart(means[b], *c)))
                .unwrap();
            sums[near].0 += n;
            for (total, v) in sums[near].1.iter_mut().zip(c) {
                *total += v * n;
            }
        }
        for (i, (n, sum)) in sums.into_iter().enumerate() {
            share[i] = n;
            if n > 0. {
                means[i] = sum.map(|v| v / n);
            }
        }
    }
    let total = points.len() as f64;
    let mut out: Vec<_> = (means.into_iter().zip(share))
        .filter(|(_, n)| *n > 0.)
        .map(|(c, n)| (c.map(|v| v.round() as u8), n / total))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}
fn hex([r, g, b]: Color) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}
fn weight(bytes: u64) -> String {
    let v = bytes as f64;
    let text = match bytes {
        0..1_000 => return format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{:.0} KB", v / 1e3),
        _ => format!("{:.1} MB", v / 1e6),
    };
    text.replace('.', ",")
}
fn pixels([w, h]: [u32; 2]) -> String {
    let mega = f64::from(w) * f64::from(h) / 1e6;
    if mega < 0.1 {
        return format!("{w} × {h} px");
    }
    format!("{w} × {h} px • {mega:.1} MP").replace('.', ",")
}
/// 4000 por 3000 vira 4:3.
fn ratio([w, h]: [u32; 2]) -> String {
    let (mut a, mut b) = (w.max(1), h.max(1));
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let (x, y) = (w / a, h / a);
    if x.max(y) <= 30 {
        format!("{x}:{y}")
    } else {
        format!("{:.2}:1", f64::from(w) / f64::from(h.max(1))).replace('.', ",")
    }
}
/// O que a pessoa espera da impressão com tantos pontos por polegada.
fn quality(dpi: f64) -> (&'static str, bool) {
    match dpi {
        ..100. => ("Baixa: os pontos vão aparecer na impressão", false),
        ..200. => ("Razoável: boa para ver de longe", false),
        ..300. => ("Boa para imprimir", true),
        _ => ("Ótima para imprimir", true),
    }
}
/// Uma imagem da folha: a própria peça ou o que está dentro de uma forma.
struct Subject {
    index: usize,
    picture: Arc<Picture>,
    origin: Option<Arc<Origin>>,
    /// Largura e altura em mm.
    size: Pt,
    at: Pt,
    angle: f64,
    opacity: u8,
    linked: bool,
}
fn long(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn subject(doc: &Doc, sel: &[usize]) -> Option<Subject> {
    sel.iter().find_map(|&index| {
        let s = doc.shapes.get(index)?;
        if let Some(picture) = &s.raster {
            let q = s.paths.first().filter(|q| q.len() > 3)?;
            return Some(Subject {
                index,
                picture: picture.clone(),
                origin: s.photo.clone(),
                size: [long(q[0], q[1]), long(q[0], q[3])],
                at: s.frame().min,
                angle: s.angle,
                opacity: s.appearance.opacity,
                linked: false,
            });
        }
        let p = s.paper.as_ref().filter(|p| s.fill && p.ready.is_none())?;
        let corners = p.corners();
        let low = |i: usize| corners.iter().map(|c| c[i]).fold(f64::INFINITY, f64::min);
        Some(Subject {
            index,
            picture: p.art.clone(),
            origin: p.photo.clone(),
            size: p.size(),
            at: [low(0), low(1)],
            angle: p.angle(),
            opacity: p.opacity,
            linked: true,
        })
    })
}
type Row = (&'static str, String);
fn rows(
    doc: &Doc,
    s: &Subject,
    look: &Look,
    unit: settings::Unit,
) -> Vec<(&'static str, Vec<Row>)> {
    let shape = &doc.shapes[s.index];
    let mm = |v: f64| unit.format(v).replace('.', ",");
    let now = if look.size[0] > 0 {
        look.size
    } else {
        s.picture.size().unwrap_or_default()
    };
    let dpi = [0, 1].map(|i| f64::from(now[i]) * 25.4 / s.size[i].max(1e-6));
    let both = |[x, y]: [f64; 2]| {
        if (x - y).abs() < 1. {
            format!("{x:.0} dpi")
        } else {
            format!("{x:.0} × {y:.0} dpi")
        }
    };
    let origin = s.origin.as_deref();
    let mut file = vec![];
    let name = origin.map(|o| o.file.as_str()).filter(|n| !n.is_empty());
    file.push(("Nome", name.unwrap_or(&shape.name).to_owned()));
    if let Some(o) = origin {
        if !o.format.is_empty() {
            file.push(("Formato", o.format.clone()));
        }
        file.push(("Tamanho do arquivo", weight(o.bytes)));
    }
    let mut size = vec![];
    if let Some(o) = origin.filter(|o| o.size[0] > 0) {
        size.push(("Resolução original", pixels(o.size)));
    }
    size.push(("Resolução atual", pixels(now)));
    size.push(("Proporção", ratio(now)));
    if let Some(dpi) = origin.and_then(|o| o.dpi) {
        size.push(("DPI do arquivo", both(dpi)));
    }
    let low = dpi[0].min(dpi[1]);
    let best = [0, 1].map(|i| mm(f64::from(now[i]) * 25.4 / 300.));
    let print = vec![
        ("DPI na folha", both(dpi)),
        ("Qualidade", quality(low).0.to_owned()),
        (
            "Maior tamanho a 300 dpi",
            format!("{} × {}", best[0], best[1]),
        ),
    ];
    let mut place = vec![
        ("Tamanho", format!("{} × {}", mm(s.size[0]), mm(s.size[1]))),
        ("X", mm(s.at[0])),
        ("Y", mm(s.at[1])),
        ("Giro", format!("{:.1}°", s.angle).replace('.', ",")),
        ("Opacidade", format!("{} %", s.opacity)),
        (
            "Camada",
            match doc.layer_names.get(&shape.layer) {
                Some(n) if !n.trim().is_empty() => format!("{} • {n}", shape.layer),
                _ => shape.layer.to_string(),
            },
        ),
        (
            "Na máquina",
            if shape.action == Action::Print {
                "Só impressa"
            } else {
                "Impressa e com linha de corte"
            }
            .into(),
        ),
    ];
    if s.linked {
        place.push(("Vínculo", format!("Dentro de “{}”", shape.name)));
    }
    if shape.locked {
        place.push(("Trava", "Travada".into()));
    }
    let mut color = vec![];
    if let Some(o) = origin.filter(|o| !o.depth.is_empty()) {
        color.push(("Cor no arquivo", o.depth.clone()));
    }
    if look.size[0] > 0 {
        let kind = if look.gray {
            "Tons de cinza"
        } else {
            "Colorida"
        };
        color.push(("Aparência", kind.into()));
        let clear = if look.see_through { "Sim" } else { "Não" };
        color.push(("Transparência", clear.into()));
    }
    vec![
        ("Arquivo", file),
        ("Resolução", size),
        ("Impressão", print),
        ("Na folha", place),
        ("Cor", color),
    ]
}
/// Nome à esquerda e valor à direita. Um clique copia o valor.
fn line(ui: &mut Ui, name: &str, value: &str) -> bool {
    let wide = ui.available_width();
    let c = t(ui);
    let label = ui.painter().layout(
        name.into(),
        FontId::proportional(12.5),
        c.apoio,
        wide * 0.44,
    );
    let text = ui.painter().layout(
        value.into(),
        FontId::proportional(12.5),
        c.tinta,
        wide * 0.54 - 6.,
    );
    let high = label.size().y.max(text.size().y) + 8.;
    let (r, res) = ui.allocate_exact_size(vec2(wide, high), Sense::click());
    crate::help::info(&res, || {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{name}: {value}"))
    });
    if res.hovered() || res.has_focus() {
        ui.painter().rect_filled(r, 6., c.elevado);
    }
    let top = r.top() + 4.;
    ui.painter()
        .galley(egui::pos2(r.left() + 4., top), label, c.apoio);
    ui.painter()
        .galley(egui::pos2(r.left() + wide * 0.46, top), text, c.tinta);
    res.on_hover_text("Clique para copiar").clicked()
}

impl App {
    /// Há uma foto na seleção?
    pub(crate) fn has_photo(&self) -> bool {
        subject(&self.doc, &self.sel).is_some()
    }
    pub(crate) fn open_photo_info(&mut self) {
        self.show_panel(Panel::Image, Some(sections::INFO));
    }
    fn copied(&mut self, ui: &Ui, text: String) {
        self.message = if text.contains('\n') {
            "Copiado".into()
        } else {
            format!("Copiado: {text}")
        };
        ui.ctx().copy_text(text);
    }
    pub(crate) fn photo_info(&mut self, ui: &mut Ui) {
        let Some(s) = subject(&self.doc, &self.sel) else {
            note(
                ui,
                "Selecione uma foto na folha para ver a resolução, o tamanho, as cores e os metadados dela.",
            );
            return;
        };
        self.read_photo(ui.ctx(), &s.picture);
        choice(
            ui,
            &mut self.photo.details,
            &[(false, "Resumo"), (true, "Metadados")],
        );
        if self.photo.details {
            self.photo_tags(ui, &s);
            return;
        }
        let look = self.photo.look.clone();
        let all = rows(&self.doc, &s, &look, self.settings.unit);
        let now = s.picture.size().unwrap_or_default();
        let dpi = (0..2)
            .map(|i| f64::from(now[i]) * 25.4 / s.size[i].max(1e-6))
            .fold(f64::INFINITY, f64::min);
        for (name, list) in all.iter().filter(|(_, l)| !l.is_empty()) {
            title(ui, name);
            for (label, value) in list {
                if line(ui, label, value) {
                    self.copied(ui, value.clone());
                }
            }
            if *name == "Impressão" && !quality(dpi).1 {
                ui.colored_label(
                    t(ui).aviso,
                    "Diminua a foto na folha ou use um arquivo com mais resolução.",
                );
            }
        }
        title(ui, "Paleta de cores");
        if self.photo.task.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Vendo as cores…");
            });
            return;
        }
        self.photo_colors(ui, &look.palette);
        ui.add_space(4.);
        if bar(ui, "Copiar tudo", true)
            .on_hover_text("Copia as informações em texto")
            .clicked()
        {
            let mut out = String::new();
            for (name, list) in &all {
                out.push_str(&format!("{name}\n"));
                for (label, value) in list {
                    out.push_str(&format!("{label}: {value}\n"));
                }
                out.push('\n');
            }
            let colors: Vec<_> = look.palette.iter().map(|(c, _)| hex(*c)).collect();
            out.push_str(&format!("Paleta: {}", colors.join(", ")));
            self.copied(ui, out);
        }
    }
    /// Lê os pontos fora da tela, uma vez por imagem.
    fn read_photo(&mut self, ctx: &egui::Context, picture: &Arc<Picture>) {
        let info = &mut self.photo;
        if !info.of.as_ref().is_some_and(|p| Arc::ptr_eq(p, picture)) {
            info.of = Some(picture.clone());
            info.look = Look::default();
            let picture = picture.clone();
            info.task = Some(std::thread::spawn(move || Look::of(&picture)));
        }
        if info.task.as_ref().is_some_and(|t| t.is_finished())
            && let Some(task) = info.task.take()
        {
            info.look = task.join().unwrap_or_default();
        }
        if info.task.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }
    fn photo_colors(&mut self, ui: &mut Ui, list: &[(Color, f64)]) {
        if list.is_empty() {
            note(ui, "Esta imagem é toda transparente.");
            return;
        }
        let gap = 6.;
        let wide = (ui.available_width() - 3. * gap) / 4.;
        let mut picked = None;
        for row in list.chunks(4) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &(color, share) in row {
                    let (r, res) = ui.allocate_exact_size(vec2(wide, 58.), Sense::click());
                    let code = hex(color);
                    crate::help::info(&res, || {
                        let text = format!("Copiar a cor {code}");
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text)
                    });
                    let c = t(ui);
                    let hot = res.hovered() || res.has_focus();
                    let edge = Stroke::new(
                        if hot { 2_f32 } else { 1_f32 },
                        if hot { c.primaria } else { c.borda },
                    );
                    let patch = Rect::from_min_size(r.min, vec2(wide, 36.));
                    let [red, green, blue] = color;
                    ui.painter().rect(
                        patch,
                        theme::RAIO,
                        egui::Color32::from_rgb(red, green, blue),
                        edge,
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        egui::pos2(r.center().x, r.bottom() - 9.),
                        Align2::CENTER_CENTER,
                        &code,
                        FontId::proportional(11.5),
                        c.tinta,
                    );
                    let part = if share < 0.01 {
                        "menos de 1".to_owned()
                    } else {
                        format!("{:.0}", share * 100.)
                    };
                    let tip = format!("{part} % da foto. Clique para copiar {code}");
                    if res.on_hover_text(tip).clicked() {
                        picked = Some(code);
                    }
                }
            });
        }
        if let Some(code) = picked {
            self.copied(ui, code);
        }
        if bar(ui, "Copiar a paleta", true).clicked() {
            let all: Vec<_> = list.iter().map(|(c, _)| hex(*c)).collect();
            self.copied(ui, all.join(", "));
        }
    }
    fn photo_tags(&mut self, ui: &mut Ui, s: &Subject) {
        let Some(origin) = s.origin.clone() else {
            note(
                ui,
                "Esta imagem não guardou metadados. Eles são lidos ao importar um arquivo de foto. Coladas, digitalizadas e de projetos antigos não têm.",
            );
            return;
        };
        if origin.tags.is_empty() && origin.place.is_none() {
            note(ui, "O arquivo desta foto veio sem metadados.");
            return;
        }
        for (name, value) in &origin.tags {
            if line(ui, name, value) {
                self.copied(ui, value.clone());
            }
        }
        if let Some(place) = &origin.place {
            title(ui, "Onde foi tirada");
            if line(ui, "Coordenadas", place) {
                self.copied(ui, place.clone());
            }
            note(
                ui,
                "O lugar aparece só agora. Ele não é gravado no projeto nem nos arquivos exportados.",
            );
        }
        ui.add_space(4.);
        if bar(ui, "Copiar os metadados", true).clicked() {
            let all: Vec<_> = (origin.tags.iter())
                .map(|(n, v)| format!("{n}: {v}"))
                .collect();
            self.copied(ui, all.join("\n"));
        }
        ui.label(
            RichText::new("Clique em uma linha para copiar.")
                .size(12.)
                .color(t(ui).apoio),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flag() -> image::RgbaImage {
        image::RgbaImage::from_fn(600, 300, |x, y| {
            image::Rgba(match (x, y) {
                (..300, _) => [200, 20, 30, 255],
                (_, ..150) => [20, 60, 200, 255],
                (..580, _) => [250, 250, 250, 255],
                _ => [0, 0, 0, 0],
            })
        })
    }
    fn page() -> App {
        let mut app = App::default();
        app.new_design();
        app.settings.unit = settings::Unit::Mm;
        let mut s = images::raster_shape(
            &Shape::new("Bandeira", vec![], INK),
            &flag(),
            Bounds::between([10., 20.], [60.8, 45.4]),
        )
        .unwrap();
        s.photo = Some(Arc::new(Origin {
            file: "bandeira.jpg".into(),
            format: "JPEG".into(),
            bytes: 2_345_678,
            size: [4000, 2000],
            dpi: Some([72.; 2]),
            tags: vec![("ISO".into(), "400".into())],
            ..Default::default()
        }));
        app.doc.shapes = vec![s];
        app.sel = vec![0];
        app
    }
    #[test]
    fn palette_has_the_main_colors_in_order() {
        let look = Look::of(&Picture::from_pixels(flag()));
        let near = |a: Color, b: Color| (0..3).all(|i| a[i].abs_diff(b[i]) <= 3);
        assert_eq!(look.palette.len(), 3);
        assert!(near(look.palette[0].0, [200, 20, 30]) && look.palette[0].1 > 0.5);
        assert!(near(look.palette[1].0, [20, 60, 200]));
        assert!(near(look.palette[2].0, [250; 3]));
        assert!(look.see_through && !look.gray);
        let empty = Look::of(&Picture::from_pixels(image::RgbaImage::new(5, 5)));
        assert!(empty.palette.is_empty() && !empty.gray);
        // Uma foto cheia de cores não passa do limite, e as partes somam o todo.
        let busy = image::RgbaImage::from_fn(300, 300, |x, y| {
            image::Rgba([(x * 5) as u8, (y * 3) as u8, (x * y) as u8, 255])
        });
        let busy = Look::of(&Picture::from_pixels(busy));
        assert_eq!(busy.palette.len(), COLORS);
        let sum: f64 = busy.palette.iter().map(|p| p.1).sum();
        assert!((sum - 1.).abs() < 1e-9);
    }
    #[test]
    fn numbers_match_the_page() {
        let mut app = page();
        let show = |app: &App| {
            let s = subject(&app.doc, &app.sel).unwrap();
            let look = Look::of(&s.picture);
            let all = rows(&app.doc, &s, &look, settings::Unit::Mm);
            move |name: &str| {
                let found = all.iter().flat_map(|g| &g.1).find(|r| r.0 == name);
                found.map(|r| r.1.clone()).unwrap_or_default()
            }
        };
        let get = show(&app);
        assert_eq!(get("Nome"), "bandeira.jpg");
        assert_eq!(get("Tamanho do arquivo"), "2,3 MB");
        assert_eq!(get("Resolução original"), "4000 × 2000 px • 8,0 MP");
        assert_eq!(get("Resolução atual"), "600 × 300 px • 0,2 MP");
        assert_eq!(get("Proporção"), "2:1");
        // 600 pontos em 50,8 mm, que são duas polegadas.
        assert_eq!(get("DPI na folha"), "300 dpi");
        assert_eq!(get("DPI do arquivo"), "72 dpi");
        assert_eq!(get("Tamanho"), "50,800 mm × 25,400 mm");
        assert_eq!(
            (get("X"), get("Y")),
            ("10,000 mm".into(), "20,000 mm".into())
        );
        assert_eq!(get("Transparência"), "Sim");
        // Vinculada a uma forma, a foto leva as mesmas informações.
        let frame = Bounds::between([15., 22.], [40., 40.]).rect();
        let mut host = Shape::new("Moldura", vec![frame], TEAL);
        host.fill = true;
        app.doc.shapes.insert(0, host);
        app.link(0, &[1]).unwrap();
        assert!(app.doc.shapes.len() == 1 && app.has_photo());
        let get = show(&app);
        assert_eq!(get("Nome"), "bandeira.jpg");
        assert_eq!(get("DPI na folha"), "300 dpi");
        assert_eq!(get("Vínculo"), "Dentro de “Moldura”");
        // A origem continua no projeto salvo, e uma forma comum não tem o que mostrar.
        let text = serde_json::to_string(&app.doc).unwrap();
        let back: Doc = serde_json::from_str(&text).unwrap();
        assert!(back == app.doc && text.contains("bandeira.jpg"));
        app.doc.shapes[0].paper = None;
        assert!(!app.has_photo());
    }
    #[test]
    fn the_side_panel_shows_both_tabs() {
        let mut app = page();
        app.open_photo_info();
        assert!(app.desktop.inspector);
        assert_eq!(app.section().unwrap().id, "info_foto");
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let words = |app: &mut App| {
            let mut out = String::new();
            for _ in 0..200 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1366., 2400.))),
                    ..Default::default()
                };
                let full = ctx.run(input, |ctx| app.render(ctx));
                fn read(s: &egui::Shape, out: &mut String) {
                    match s {
                        egui::Shape::Text(t) => out.push_str(&t.galley.job.text),
                        egui::Shape::Vec(v) => v.iter().for_each(|s| read(s, out)),
                        _ => {}
                    }
                    out.push('\n');
                }
                out.clear();
                full.shapes.iter().for_each(|s| read(&s.shape, &mut out));
                if app.photo.task.is_none() && app.photo.of.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            out
        };
        words(&mut app);
        let text = words(&mut app);
        for want in [
            "Resumo",
            "300 dpi",
            "bandeira.jpg",
            "#C8141E",
            "Copiar a paleta",
        ] {
            assert!(text.contains(want), "{want}");
        }
        app.photo.details = true;
        let text = words(&mut app);
        assert!(text.contains("ISO") && text.contains("Copiar os metadados"));
        app.sel.clear();
        assert!(words(&mut app).contains("Selecione uma foto"));
    }
}
