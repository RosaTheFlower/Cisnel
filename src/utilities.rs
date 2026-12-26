// SPDX-License-Identifier: GPL-3.0-or-later
//! Painel Utilitários: geradores, efeitos e consultas que não cabem nos painéis de edição.
use super::edit_sections::{
    amount, bar, choice, dropdown, entry, line_button, push, share, tile, title,
};
use super::fill_panel::color_button;
use super::*;
use crate::icons::Icon;
use crate::{codes, font_maker, image_effects, shape_lab, spelling, warp};
use egui::{Rect, Sense, pos2};

pub(crate) const SECTIONS: &[(&str, &str, Icon)] = &[
    (
        "Transformação precisa",
        "Inclinar, mover, escala e centro de giro",
        Icon::Measure,
    ),
    (
        "Deformar",
        "Modelos, malha livre, perspectiva e cone",
        Icon::Bend,
    ),
    (
        sections::CARTAO,
        "Figura que fica em pé no cartão",
        Icon::Card,
    ),
    (
        "Quebra-cabeça",
        "Divide imagem ou forma em peças",
        Icon::Puzzle,
    ),
    (
        "Formas prontas",
        "Coração, seta, engrenagem, balão e outras",
        Icon::Star,
    ),
    (
        "Peças ao longo de uma linha",
        "Distribui cópias sobre uma linha",
        Icon::Along,
    ),
    ("Sombra", "Simples, longa ou desfocada", Icon::Shadow),
    (
        "Textura",
        "Preenche a forma com uma imagem repetida",
        Icon::Texture,
    ),
    (
        "Contorno que segue a borda",
        "Clique em volta e o traço segue a figura",
        Icon::Lasso,
    ),
    (
        "Relevo",
        "Linhas para gravar em alto ou baixo relevo",
        Icon::Relief,
    ),
    ("Códigos", "QR Code, Code 128, Code 39 e EAN-13", Icon::Code),
    ("Glifos", "Caracteres e símbolos da fonte", Icon::Glyphs),
    (
        "Criar fonte",
        "Transforma desenhos em arquivo TTF",
        Icon::TypeMaker,
    ),
    (
        "Ortografia",
        "Confere textos em português e inglês",
        Icon::Spelling,
    ),
    (
        "Histórico",
        "Volta para qualquer passo anterior",
        Icon::Undo,
    ),
];

/// Peça, trecho da palavra e sugestões.
type Misspelling = (usize, std::ops::Range<usize>, Vec<String>);
pub(crate) struct State {
    pop_up: shape_lab::PopUp,
    score: bool,
    card: bool,
    card_size: Pt,
    puzzle: (usize, usize, f64, u64),
    flexi: (usize, Pt, usize, f64),
    path: (usize, bool, f64),
    shadow: (Pt, f64, f64, u8, Color, usize),
    shear: Pt,
    shift: Pt,
    scale: Pt,
    pub(crate) pivot: Pt,
    warp_mode: usize,
    template: (usize, f64),
    mesh: (usize, Vec<Pt>),
    quad: [Pt; 4],
    cone: [f64; 3],
    tile: image_effects::Tile,
    inks: (Color, Color),
    swatches: Vec<egui::TextureHandle>,
    last_pattern: Option<image::RgbaImage>,
    retile: bool,
    pub(crate) magnet: Option<image_effects::Magnet>,
    keep: bool,
    code: (codes::Kind, String, f64, f64),
    glyphs: (String, Vec<char>, usize, String),
    maker: font_maker::Font,
    letters: String,
    language: usize,
    ignored: Vec<String>,
    checked: Option<(String, Vec<Misspelling>)>,
    emboss: (bool, usize, f64, f64),
    steps: Vec<(*const Doc, String)>,
    pub(crate) knife: usize,
    pub(crate) square: bool,
}
fn even_mesh(n: usize) -> Vec<Pt> {
    (0..n * n)
        .map(|i| [(i % n) as f64, (i / n) as f64].map(|v| v / (n - 1) as f64))
        .collect()
}
impl Default for State {
    fn default() -> Self {
        Self {
            pop_up: Default::default(),
            score: false,
            card: true,
            card_size: [150., 100.],
            puzzle: (6, 4, 0.2, 1),
            flexi: (0, [50., 50.], 8, 0.5),
            path: (8, true, 0.),
            shadow: ([3., 3.], 0., 2., 40, [0; 3], 0),
            shear: [0.; 2],
            shift: [0.; 2],
            scale: [100.; 2],
            pivot: [0.5; 2],
            warp_mode: 0,
            template: (0, 30.),
            mesh: (4, even_mesh(4)),
            quad: [[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            cone: [90., 70., 120.],
            tile: Default::default(),
            inks: ([122, 46, 93], [255, 255, 255]),
            swatches: vec![],
            last_pattern: None,
            retile: false,
            magnet: None,
            keep: false,
            code: (codes::Kind::Qr, String::new(), 40., 15.),
            glyphs: Default::default(),
            maker: font_maker::Font {
                name: "Minha fonte".into(),
                spacing: 1.,
                ..Default::default()
            },
            letters: String::new(),
            language: 0,
            ignored: vec![],
            checked: None,
            emboss: (false, 0, 1., 45.),
            steps: vec![],
            knife: 0,
            square: false,
        }
    }
}

/// Descreve a mudança entre dois estados, para o histórico.
fn describe(before: &Doc, after: &Doc) -> String {
    let (a, b) = (before.shapes.len(), after.shapes.len());
    if b > a {
        let name = after.shapes.last().map_or("", |s| s.name.as_str());
        let short: String = name.lines().next().unwrap_or("").chars().take(22).collect();
        return format!(
            "Adicionar {} • {short}",
            crate::ui::count(b - a, "peça", "peças")
        );
    }
    if a > b {
        return format!(
            "Remover ou unir {}",
            crate::ui::count(a - b, "peça", "peças")
        );
    }
    let changed: Vec<_> = before
        .shapes
        .iter()
        .zip(&after.shapes)
        .filter(|(x, y)| x != y)
        .collect();
    if changed.is_empty() {
        return if before.size != after.size {
            "Tamanho da página"
        } else if before.marks != after.marks
            || before.registration_settings != after.registration_settings
        {
            "Marcas de registro"
        } else if before.guides != after.guides {
            "Guias"
        } else {
            "Ajuste do projeto"
        }
        .into();
    }
    let all = |f: fn(&Shape, &Shape) -> bool| changed.iter().all(|(x, y)| f(x, y));
    let what = if all(|x, y| x.paths == y.paths) {
        "Aparência ou organização"
    } else if all(|x, y| x.text.is_some() && x.text != y.text) {
        "Editar texto"
    } else if all(|x, y| {
        let (p, q) = (x.bbox().size(), y.bbox().size());
        (0..2).all(|i| (p[i] - q[i]).abs() < 1e-6)
    }) {
        "Mover"
    } else {
        "Transformar"
    };
    format!(
        "{what} • {}",
        crate::ui::count(changed.len(), "peça", "peças")
    )
}
fn row(
    ui: &mut Ui,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    unit: &str,
) -> bool {
    entry(ui, label, v, range, unit.trim(), 2)
}

fn numbered<const N: usize>(names: [&str; N]) -> [(usize, &str); N] {
    std::array::from_fn(|i| (i, names[i]))
}

impl App {
    fn picked(&self) -> bool {
        !self.sel.is_empty()
    }
    fn go(
        &mut self,
        ui: &mut Ui,
        label: &str,
        enabled: bool,
        f: impl FnOnce(&mut App) -> Result<()>,
    ) {
        if bar(ui, label, enabled).clicked() {
            self.run(f);
        }
    }
    /// Acrescenta peças ligadas em um grupo, sem mudar as camadas delas.
    fn insert_group(&mut self, mut items: Vec<Shape>, behind: Option<usize>) {
        if items.len() > 1 {
            let id = self.available_groups().next().unwrap();
            for s in &mut items {
                s.group = id;
                s.subgroups.clear();
            }
        }
        self.checkpoint();
        let at = behind.unwrap_or(self.doc.shapes.len());
        let n = items.len();
        self.doc.shapes.splice(at..at, items);
        self.sel = (at..at + n).collect();
        self.tool = Tool::Select;
    }
    /// Troca o conteúdo de um texto e conserva posição, giro e tamanho.
    pub(crate) fn retext(&self, s: &Shape, content: &str) -> Result<Shape> {
        let old = s.text.as_ref().context("Selecione um texto editável")?;
        let mut settings = old.clone();
        settings.content = content.into();
        let mut next = self.render_lettering(&settings, s.color)?;
        let original = self.render_lettering(old, s.color)?;
        if let Some(map) = crate::typography::placement(&original, s) {
            next.transform(map);
        } else {
            let (p, q) = (s.bbox().min, next.bbox().min);
            next.translate([p[0] - q[0], p[1] - q[1]]);
        }
        let mut out = s.clone();
        out.name = next.name;
        out.text = next.text;
        out.curves = next.curves;
        out.paths = next.paths;
        Ok(out)
    }
    fn change_case(&mut self, mode: usize) -> Result<()> {
        let convert = |t: &str| match mode {
            0 => t.to_uppercase(),
            1 => t.to_lowercase(),
            _ => {
                let mut start = true;
                t.to_lowercase()
                    .chars()
                    .flat_map(|c| {
                        let up = start && c.is_alphabetic();
                        start = c.is_whitespace() || (start && !c.is_alphabetic());
                        if up {
                            c.to_uppercase().collect::<Vec<_>>()
                        } else {
                            vec![c]
                        }
                    })
                    .collect()
            }
        };
        let mut items = self.chosen();
        ensure!(
            items.iter().any(|s| s.text.is_some()),
            "Selecione um texto editável"
        );
        for s in items.iter_mut().filter(|s| s.text.is_some()) {
            *s = self.retext(s, &convert(&s.text.as_ref().unwrap().content))?;
        }
        self.replace(items);
        Ok(())
    }
    pub(crate) fn pivot(&self, b: Bounds) -> Pt {
        std::array::from_fn(|i| b.min[i] + b.size()[i] * self.util.pivot[i])
    }
    pub(crate) fn open_utility(&mut self, section: &'static str) {
        self.panel_to(Panel::Utility);
        self.desktop.section = Some(section);
    }

    pub(super) fn utilities(&mut self, ui: &mut Ui) {
        let Some(section) = self.desktop.section else {
            ui.spacing_mut().item_spacing.y = 2.;
            for &(name, hint, icon) in SECTIONS {
                if line_button(ui, icon, name, hint, true) {
                    self.desktop.section = Some(name);
                }
            }
            return;
        };
        if crate::shell::edit_sections::act(ui, "‹ Todas as ferramentas").clicked() {
            self.desktop.section = None;
            return;
        }
        ui.separator();
        match section {
            "Transformação precisa" => self.precise_ui(ui),
            "Deformar" => self.warp_ui(ui),
            sections::CARTAO => self.pop_up_ui(ui),
            "Quebra-cabeça" => self.puzzle_ui(ui),
            "Formas prontas" => self.flexi_ui(ui),
            "Peças ao longo de uma linha" => self.path_ui(ui),
            "Sombra" => self.shadow_ui(ui),
            "Textura" => self.texture_ui(ui),
            "Contorno que segue a borda" => self.magnet_ui(ui),
            "Relevo" => self.emboss_ui(ui),
            "Códigos" => self.codes_ui(ui),
            "Glifos" => self.glyphs_ui(ui),
            "Criar fonte" => self.maker_ui(ui),
            "Ortografia" => self.spelling_ui(ui),
            "Histórico" => self.history_ui(ui),
            _ => self.desktop.section = None,
        }
    }

    fn precise_ui(&mut self, ui: &mut Ui) {
        let on = self.picked();
        if !self.live_on("mover exato") {
            self.util.shift = [0.; 2];
        }
        if !self.live_on("escala exata") {
            self.util.scale = [100.; 2];
        }
        if !self.live_on("inclinação exata") {
            self.util.shear = [0.; 2];
        }
        let was = (self.util.shift, self.util.scale, self.util.shear);
        ui.strong("Mover por");
        row(
            ui,
            "Horizontal",
            &mut self.util.shift[0],
            -10000. ..=10000.,
            " mm",
        );
        row(
            ui,
            "Vertical",
            &mut self.util.shift[1],
            -10000. ..=10000.,
            " mm",
        );
        self.live("mover exato", on && self.util.shift != was.0, |a| {
            let d = a.util.shift;
            a.change(|s| s.translate(d));
            Ok(())
        });
        ui.separator();
        ui.strong("Escala");
        row(ui, "Largura", &mut self.util.scale[0], 1. ..=10000., "%");
        row(ui, "Altura", &mut self.util.scale[1], 1. ..=10000., "%");
        self.live("escala exata", on && self.util.scale != was.1, |a| {
            let b = a.bbox().context("Selecione uma peça")?;
            let (c, k) = (a.pivot(b), a.util.scale.map(|v| v / 100.));
            a.change(|s| s.transform(|p| std::array::from_fn(|i| c[i] + (p[i] - c[i]) * k[i])));
            Ok(())
        });
        ui.separator();
        ui.strong("Inclinar");
        row(ui, "Horizontal", &mut self.util.shear[0], -80. ..=80., "°");
        row(ui, "Vertical", &mut self.util.shear[1], -80. ..=80., "°");
        self.live("inclinação exata", on && self.util.shear != was.2, |a| {
            let b = a.bbox().context("Selecione uma peça")?;
            let (c, d) = (a.pivot(b), a.util.shear);
            a.change(|s| shape_lab::shear(s, c, d));
            Ok(())
        });
        let last = ["mover exato", "escala exata", "inclinação exata"];
        let last = last.into_iter().find(|k| self.live_on(k));
        self.live_foot(ui, last.unwrap_or("mover exato"));
        ui.separator();
        ui.strong("Centro de giro, escala e inclinação");
        for (y, up) in [(0., "em cima"), (0.5, "no meio"), (1., "embaixo")] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(3., 3.);
                for (x, side) in [(0., "à esquerda"), (0.5, "no centro"), (1., "à direita")] {
                    let on = self.util.pivot == [x, y];
                    let (tip, size) = (format!("{up}, {side}"), vec2(28., 24.));
                    if tile(ui, &tip, true, on, size, |p, r, ink| {
                        p.circle_filled(r.center(), 3.5, ink);
                    }) {
                        self.util.pivot = [x, y];
                    }
                }
            });
        }
        note(
            ui,
            "A alça de giro da seleção gira a peça em volta deste centro.",
        );
    }

    fn warp_ui(&mut self, ui: &mut Ui) {
        let modes = ["Modelo", "Malha", "Perspectiva", "Cone"];
        if !self.live_on("deformar") {
            self.util.template.1 = 0.;
            self.util.mesh.1 = even_mesh(self.util.mesh.0);
            self.util.quad = State::default().quad;
        }
        let was = self.warp_state();
        choice(ui, &mut self.util.warp_mode, &numbered(modes));
        match self.util.warp_mode {
            0 => {
                let now = warp::TEMPLATES[self.util.template.0];
                dropdown(ui, "Forma", now, |ui| {
                    for (i, name) in warp::TEMPLATES.iter().enumerate() {
                        ui.selectable_value(&mut self.util.template.0, i, *name);
                    }
                });
                let curve = &mut self.util.template.1;
                amount(ui, "Curva", curve, -100. ..=100., "%", 0);
            }
            1 => {
                let mut n = self.util.mesh.0;
                title(ui, "Pontos por lado");
                choice(ui, &mut n, &[(3, "3"), (4, "4"), (5, "5")]);
                if bar(ui, "Zerar malha", true).clicked() || n != self.util.mesh.0 {
                    self.util.mesh = (n, even_mesh(n));
                }
            }
            2 => {
                if bar(ui, "Zerar cantos", true).clicked() {
                    self.util.quad = State::default().quad;
                }
            }
            _ => {
                note(
                    ui,
                    "Meça o copo ou pote. As medidas da arte valem no meio da altura.",
                );
                for (v, label) in self.util.cone.iter_mut().zip([
                    "Diâmetro do topo",
                    "Diâmetro da base",
                    "Altura",
                ]) {
                    row(ui, label, v, 1. ..=2000., " mm");
                }
                self.go(ui, "Criar gabarito do objeto", true, |a| {
                    let s = warp::cone_template(a.util.cone)?;
                    a.insert_group(vec![s], None);
                    Ok(())
                });
            }
        }
        let w = match self.util.warp_mode {
            0 => warp::Warp::Template(self.util.template.0, self.util.template.1 / 100.),
            1 => warp::Warp::Mesh(self.util.mesh.0, self.util.mesh.1.clone()),
            2 => warp::Warp::Perspective(self.util.quad),
            _ => warp::Warp::Cone(self.util.cone),
        };
        self.warp_preview(ui, &w);
        let moved = self.picked() && self.warp_state() != was;
        let idle = matches!(w, warp::Warp::Template(_, 0.));
        self.live("deformar", moved, |a| {
            if !idle {
                let items = warp::apply(&a.chosen(), &w)?;
                a.replace(items);
            }
            Ok(())
        });
        self.live_foot(ui, "deformar");
        note(
            ui,
            "Textos viram contornos. Imagens são redesenhadas. Desfazer volta ao original.",
        );
    }
    /// Tudo que muda a deformação, para saber quando refazer.
    fn warp_state(&self) -> String {
        let u = &self.util;
        let cone = (u.warp_mode == 3).then_some(u.cone);
        format!(
            "{} {:?} {:?} {:?} {cone:?}",
            u.warp_mode, u.template, u.mesh, u.quad
        )
    }
    fn warp_preview(&mut self, ui: &mut Ui, w: &warp::Warp) {
        let side = ui.available_width().min(280.);
        let (area, _) = ui.allocate_exact_size(vec2(side, side * 0.8), Sense::hover());
        let p = ui.painter_at(area);
        let c = t(ui);
        p.rect_filled(area, theme::RAIO, c.elevado);
        // A miniatura mostra a peça de antes. A página mostra o resultado.
        let source = self.live_source("deformar");
        let Some(b) = bounds(&source) else {
            p.text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                "Selecione as peças",
                egui::FontId::proportional(12.),
                c.apoio,
            );
            return;
        };
        let [bw, bh] = b.size().map(|v| v.max(0.1) as f32);
        let k = (area.width() * 0.6 / bw).min(area.height() * 0.6 / bh);
        let origin = area.center() - vec2(bw, bh) * k / 2.;
        let screen = |q: Pt| origin + vec2((q[0] - b.min[0]) as f32, (q[1] - b.min[1]) as f32) * k;
        match w.map(b) {
            Ok(map) => {
                for t in 0..=8 {
                    for axis in 0..2 {
                        let line: Vec<_> = (0..=32)
                            .map(|i| {
                                let mut q = [0.; 2];
                                q[axis] = t as f64 / 8.;
                                q[1 - axis] = i as f64 / 32.;
                                screen(map(std::array::from_fn(|i| b.min[i] + q[i] * b.size()[i])))
                            })
                            .collect();
                        p.add(egui::Shape::line(line, Stroke::new(1_f32, c.borda)));
                    }
                }
                let mut budget = 6000usize;
                for s in &source {
                    for path in s.art_paths().iter() {
                        let skip = (path.len() / 400).max(1);
                        budget = budget.saturating_sub(path.len() / skip);
                        if budget == 0 {
                            break;
                        }
                        let mut line = Vec::new();
                        for e in path.windows(2).step_by(skip) {
                            let parts = if path.len() < 60 { 12 } else { 1 };
                            for j in 0..parts {
                                let t = j as f64 / parts as f64;
                                line.push(screen(map(std::array::from_fn(|i| {
                                    e[0][i] + (e[1][i] - e[0][i]) * t
                                }))));
                            }
                        }
                        line.push(screen(map(*path.last().unwrap())));
                        p.add(egui::Shape::line(line, Stroke::new(1.5_f32, c.tinta)));
                    }
                }
            }
            Err(e) => {
                p.text(
                    area.center_bottom() - vec2(0., 14.),
                    egui::Align2::CENTER_CENTER,
                    e.to_string(),
                    egui::FontId::proportional(11.),
                    c.erro,
                );
            }
        }
        let points: &mut [Pt] = match self.util.warp_mode {
            1 => &mut self.util.mesh.1,
            2 => &mut self.util.quad,
            _ => return,
        };
        for (i, q) in points.iter_mut().enumerate() {
            let at = origin + vec2(q[0] as f32 * bw, q[1] as f32 * bh) * k;
            let r = ui.interact(
                Rect::from_center_size(at, Vec2::splat(16.)),
                ui.id().with(("malha", i)),
                Sense::drag(),
            );
            if r.dragged() {
                let d = r.drag_delta() / k;
                q[0] = (q[0] + f64::from(d.x / bw)).clamp(-1., 2.);
                q[1] = (q[1] + f64::from(d.y / bh)).clamp(-1., 2.);
            }
            p.circle(
                at,
                4.5,
                if r.hovered() || r.dragged() {
                    c.primaria
                } else {
                    c.painel
                },
                Stroke::new(1.5_f32, c.primaria),
            );
        }
    }

    fn pop_up_ui(&mut self, ui: &mut Ui) {
        note(
            ui,
            "Selecione a figura, unida em uma só peça. O cartão dobra ao meio e a figura fica em pé.",
        );
        let state = |u: &State| format!("{:?} {} {} {:?}", u.pop_up, u.score, u.card, u.card_size);
        let was = state(&self.util);
        let o = &mut self.util.pop_up;
        row(ui, "Distância do fundo", &mut o.depth, 2. ..=200., " mm");
        entry(ui, "Tiras de apoio", &mut o.strips, 1.0..=20., "", 0);
        row(
            ui,
            "Largura das tiras",
            &mut o.strip_width,
            1. ..=100.,
            " mm",
        );
        row(ui, "Corte da base", &mut o.sink, 0. ..=100., " mm");
        ui.check(&mut self.util.score, "Vincar as dobras em vez de perfurar");
        if !self.util.score {
            o.perforation = o.perforation.max(0.5);
            row(
                ui,
                "Traço da perfuração",
                &mut o.perforation,
                0.5..=20.,
                " mm",
            );
        }
        ui.check(&mut self.util.card, "Criar o cartão");
        if self.util.card {
            row(
                ui,
                "Largura do cartão",
                &mut self.util.card_size[0],
                20. ..=2000.,
                " mm",
            );
            row(
                ui,
                "Altura fechado",
                &mut self.util.card_size[1],
                20. ..=2000.,
                " mm",
            );
        }
        let on = self.picked();
        let moved = was != state(&self.util);
        self.go_live(ui, "cartão", "Criar cartão", on, moved, |a| {
            let mut o = a.util.pop_up.clone();
            if a.util.score {
                o.perforation = 0.;
            }
            o.card = a.util.card.then_some(a.util.card_size);
            let source = a.chosen();
            let mut items = shape_lab::pop_up(&source, &o)?;
            for s in &mut items {
                s.layer = source[0].layer;
            }
            let id = a.available_groups().next().unwrap();
            items.iter_mut().for_each(|s| s.group = id);
            // Guarda a arte só para impressão, sem corte duplo.
            let mut art = source;
            for s in &mut art {
                s.action = Action::Print;
                s.group = id;
                s.subgroups.clear();
            }
            art.extend(items);
            a.checkpoint();
            let at = a.sel.iter().copied().min().unwrap_or(0);
            a.remove_selected();
            a.sel = (at..at + art.len()).collect();
            a.doc.shapes.splice(at..at, art);
            Ok(())
        });
    }
    fn puzzle_ui(&mut self, ui: &mut Ui) {
        note(ui, "Selecione uma imagem ou forma fechada.");
        let frame = self.bbox();
        let was = self.util.puzzle;
        let p = &mut self.util.puzzle;
        entry(ui, "Colunas", &mut p.0, 1.0..=60., "", 0);
        entry(ui, "Linhas", &mut p.1, 1.0..=60., "", 0);
        amount(ui, "Tamanho do encaixe", &mut p.2, 0.08..=0.3, "", 2);
        ui.horizontal(|ui| {
            ui.label("Variação");
            ui.add(egui::DragValue::new(&mut p.3).range(1..=9999));
        });
        if let Some(b) = frame {
            let [w, h] = b.size();
            ui.label(format!(
                "{} peças de cerca de {:.1} × {:.1} mm",
                p.0 * p.1,
                w / p.0 as f64,
                h / p.1 as f64
            ));
        }
        let on = self.sel.len() == 1;
        let moved = was != self.util.puzzle;
        self.go_live(
            ui,
            "quebra-cabeça",
            "Criar quebra-cabeça",
            on,
            moved,
            |a| {
                let (cols, rows, size, seed) = a.util.puzzle;
                let target = a.chosen().remove(0);
                let items = shape_lab::puzzle(&target, cols, rows, size, seed)?;
                a.checkpoint();
                let steps = a.undo.len();
                // A forma original deixa de cortar: a borda nova assume o corte.
                a.doc.shapes[a.sel[0]].action = Action::Print;
                a.insert_group(items, None);
                a.undo.truncate(steps);
                Ok(())
            },
        );
    }
    fn flexi_ui(&mut self, ui: &mut Ui) {
        let was = self.util.flexi;
        let f = &mut self.util.flexi;
        ui.horizontal_wrapped(|ui| {
            for (i, name) in shape_lab::FLEXI.iter().enumerate() {
                let (r, res) = ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
                let on = f.0 == i;
                let ink = theme::face(ui, r, on, res.hovered(), true);
                let frame = Bounds::between([0.; 2], [22.; 2]);
                if let Ok(s) = shape_lab::flexi(i, frame, f.2, f.3, INK) {
                    for path in &s.paths {
                        let line = path
                            .iter()
                            .map(|q| r.min + vec2(6. + q[0] as f32, 6. + q[1] as f32))
                            .collect();
                        ui.painter()
                            .add(egui::Shape::line(line, Stroke::new(1.5_f32, ink)));
                    }
                }
                if res.on_hover_text(*name).clicked() {
                    f.0 = i;
                }
            }
        });
        ui.strong(shape_lab::FLEXI[f.0]);
        row(ui, "Largura", &mut f.1[0], 0.5..=5000., " mm");
        row(ui, "Altura", &mut f.1[1], 0.5..=5000., " mm");
        if matches!(f.0, 3 | 9 | 12 | 13) {
            entry(ui, "Pontas ou voltas", &mut f.2, 3.0..=60., "", 0);
        }
        amount(ui, "Proporção", &mut f.3, 0.02..=0.98, "", 2);
        let (kind, size, points, depth) = *f;
        self.go(ui, "Inserir na página", true, |a| {
            let c = a.doc.size.map(|v| v / 2.);
            let frame = Bounds::between(
                [c[0] - size[0] / 2., c[1] - size[1] / 2.],
                [c[0] + size[0] / 2., c[1] + size[1] / 2.],
            );
            let s = shape_lab::flexi(kind, frame, points, depth, a.color)?;
            a.add(vec![s], false);
            Ok(())
        });
        let editable = self.sel.len() == 1
            && shape_lab::FLEXI.contains(&self.doc.shapes[self.sel[0]].name.as_str());
        // Com uma forma destas selecionada, os controles mudam a própria forma.
        let moved = editable && (was.0, was.2, was.3) != (kind, points, depth);
        self.live("forma pronta", moved, |a| {
            let old = a.chosen().remove(0);
            let new = shape_lab::flexi(kind, old.bbox(), points, depth, old.color)?;
            let mut s = old;
            s.name = new.name;
            s.curves = new.curves;
            s.paths = new.paths;
            a.replace(vec![s]);
            Ok(())
        });
    }
    pub(crate) fn path_ui(&mut self, ui: &mut Ui) {
        note(
            ui,
            "Selecione o objeto e a linha. A linha é a peça de trás.",
        );
        let was = self.util.path;
        entry(ui, "Cópias", &mut self.util.path.0, 1.0..=500., "", 0);
        ui.check(&mut self.util.path.1, "Girar junto com a linha");
        row(
            ui,
            "Afastar da linha",
            &mut self.util.path.2,
            -500. ..=500.,
            " mm",
        );
        let on = self.sel.len() > 1;
        let moved = was != self.util.path;
        self.go_live(ui, "na linha", "Distribuir na linha", on, moved, |a| {
            a.sel.sort_unstable();
            let mut items = a.chosen();
            let guide = items.remove(0).drawn().into_owned();
            ensure!(
                guide.paths.len() == 1,
                "A linha guia precisa ser um só traço. Envie a linha para trás."
            );
            let (n, turn, shift) = a.util.path;
            let sets = shape_lab::on_path(&items, &guide.paths[0], n, turn, shift)?;
            let mut ids = a.available_groups();
            let mut all = Vec::new();
            for mut set in sets {
                let id = if set.len() > 1 {
                    ids.next().unwrap()
                } else {
                    0
                };
                for s in &mut set {
                    s.group = id;
                    s.subgroups.clear();
                }
                all.extend(set);
            }
            // As cópias substituem o objeto. A guia permanece.
            let guide = a.sel[0];
            a.sel.retain(|&i| i != guide);
            a.checkpoint();
            a.remove_selected();
            let start = a.doc.shapes.len();
            a.doc.shapes.extend(all);
            a.sel = (start..a.doc.shapes.len()).collect();
            Ok(())
        });
    }
    fn shadow_ui(&mut self, ui: &mut Ui) {
        let was = format!("{:?}", self.util.shadow);
        let s = &mut self.util.shadow;
        choice(ui, &mut s.5, &numbered(["Simples", "Longa", "Desfocada"]));
        row(ui, "Horizontal", &mut s.0[0], -500. ..=500., " mm");
        row(ui, "Vertical", &mut s.0[1], -500. ..=500., " mm");
        if s.5 == 2 {
            row(ui, "Desfoque", &mut s.2, 0.1..=50., " mm");
        } else {
            row(ui, "Expandir", &mut s.1, -50. ..=50., " mm");
        }
        amount(ui, "Opacidade", &mut s.3, 1. ..=100., "%", 0);
        ui.horizontal(|ui| {
            ui.label("Cor");
            crate::shell::color_picker::button(ui, &mut s.4);
        });
        let on = self.picked();
        let moved = was != format!("{:?}", self.util.shadow);
        self.go_live(ui, "sombra solta", "Criar sombra", on, moved, |a| {
            let (offset, spread, blur, opacity, color, mode) = a.util.shadow;
            a.sel.sort_unstable();
            let items = a
                .chosen()
                .iter()
                .map(|s| {
                    if mode == 2 {
                        image_effects::soft_shadow(s, offset, blur, color, opacity)
                    } else {
                        shape_lab::shadow(s, offset, spread, mode == 1, color, opacity)
                    }
                })
                .collect::<Result<Vec<_>>>()?;
            let at = a.sel[0];
            a.insert_group(items, Some(at));
            Ok(())
        });
        note(ui, "A sombra entra atrás da arte, só para impressão.");
    }

    pub(crate) fn texture_ui(&mut self, ui: &mut Ui) {
        let on = self.picked();
        ui.horizontal(|ui| {
            ui.label("Cores");
            let (front, back) = &mut self.util.inks;
            if color_button(ui, front).changed() | color_button(ui, back).changed() {
                self.util.swatches.clear();
            }
        });
        if self.util.swatches.is_empty() {
            let (front, back) = self.util.inks;
            self.util.swatches = (0..image_effects::PATTERNS.len())
                .map(|kind| {
                    let img = image_effects::pattern(kind, front, back);
                    let picture = egui::ColorImage::from_rgba_unmultiplied(
                        [img.width() as usize, img.height() as usize],
                        img.as_raw(),
                    );
                    ui.ctx().load_texture("padrão", picture, Default::default())
                })
                .collect();
        }
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5., 5.);
            for (kind, name) in image_effects::PATTERNS.iter().enumerate() {
                let image = egui::Image::new((self.util.swatches[kind].id(), vec2(40., 40.)));
                let button = egui::ImageButton::new(image).frame(true);
                if ui.add_enabled(on, button).on_hover_text(*name).clicked() {
                    chosen = Some(kind);
                }
            }
        });
        if let Some(kind) = chosen {
            let (front, back) = self.util.inks;
            self.run(|a| a.apply_texture(&image_effects::pattern(kind, front, back)));
        }
        let before = self.util.tile;
        let t = &mut self.util.tile;
        amount(ui, "Escala", &mut t.width, 2. ..=300., "mm", 1);
        amount(ui, "Ângulo", &mut t.angle, 0. ..=360., "°", 1);
        amount(ui, "Opacidade", &mut t.opacity, 0. ..=100., "%", 0);
        ui.horizontal(|ui| {
            ui.label("Espelhar");
            ui.check(&mut t.mirror[0], "Horizontal");
            ui.check(&mut t.mirror[1], "Vertical");
        });
        ui.collapsing("Posição e proporção", |ui| {
            for (v, label) in t.shift.iter_mut().zip(["Mover em X", "Mover em Y"]) {
                amount(ui, label, v, -200. ..=200., "mm", 1);
            }
            amount(ui, "Altura do padrão", &mut t.stretch, 10. ..=400., "%", 0);
            if crate::shell::edit_sections::act(ui, "Restaurar").clicked() {
                *t = Default::default();
            }
        });
        self.util.retile |= before != self.util.tile;
        // Reaplica quando o controle é solto, em um só passo do histórico.
        if self.util.retile && !ui.input(|i| i.pointer.any_down()) {
            self.util.retile = false;
            let patterned = self
                .sel
                .iter()
                .any(|&i| Self::is_texture(&self.doc.shapes[i]));
            if patterned && let Some(img) = self.util.last_pattern.clone() {
                self.run(|a| a.apply_texture(&img));
            }
        }
        self.go(ui, "Escolher imagem e preencher…", on, |a| {
            let Some(path) = rfd::FileDialog::new()
                .add_filter(
                    "Imagens",
                    &["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"],
                )
                .pick_file()
            else {
                return Ok(());
            };
            ensure!(fs::metadata(&path)?.len() < 100_000_000, "Limite de 100 MB");
            let img = image::load_from_memory(&fs::read(path)?)
                .context("Imagem do padrão inválida")?
                .into_rgba8();
            a.apply_texture(&img)
        });
    }
    /// Imagem de padrão criada antes, que uma nova aplicação substitui.
    fn is_texture(s: &Shape) -> bool {
        s.raster.is_some() && s.name.starts_with("Textura •")
    }
    pub(crate) fn apply_texture(&mut self, data: &image::RgbaImage) -> Result<()> {
        self.sel.sort_unstable();
        let tile = self.util.tile;
        let mut out = Vec::new();
        for s in self.chosen() {
            if Self::is_texture(&s) {
                continue;
            }
            let mut t = image_effects::texture(&s, data, &tile)?;
            let mut line = s.clone();
            line.fill = false;
            line.color = s.appearance.edge.unwrap_or(s.color);
            line.appearance.edge = None;
            t.group = s.group;
            out.extend([t, line]);
        }
        ensure!(!out.is_empty(), "Selecione também o contorno do padrão");
        self.util.last_pattern = Some(data.clone());
        let mut ids = self.available_groups();
        for pair in out.chunks_mut(2).filter(|p| p[0].group == 0) {
            let id = ids.next().unwrap();
            pair.iter_mut().for_each(|s| s.group = id);
        }
        let at = self.sel[0];
        self.checkpoint();
        self.remove_selected();
        self.sel = (at..at + out.len()).collect();
        self.doc.shapes.splice(at..at, out);
        Ok(())
    }
    fn magnet_ui(&mut self, ui: &mut Ui) {
        ui.check(&mut self.util.keep, "Recortar o fundo da imagem");
        if let Some(m) = &self.util.magnet {
            ui.label(crate::ui::count(
                m.anchors.len(),
                "ponto marcado",
                "pontos marcados",
            ));
            note(
                ui,
                "Clique ao longo da borda. Clique no primeiro ponto ou use Enter para fechar. Backspace volta um ponto.",
            );
            let ready = m.anchors.len() > 2;
            self.go(ui, "Concluir contorno", ready, App::finish_magnet);
            if crate::shell::edit_sections::act(ui, "Cancelar").clicked() {
                self.util.magnet = None;
                self.tool = Tool::Select;
            }
        } else {
            note(ui, "Selecione uma imagem e comece.");
            let on = self.sel.len() == 1 && self.doc.shapes[self.sel[0]].raster.is_some();
            self.go(ui, "Começar o contorno", on, |a| {
                let i = a.sel[0];
                a.util.magnet = Some(image_effects::Magnet::new(i, &a.doc.shapes[i])?);
                a.tool = Tool::Magnet;
                Ok(())
            });
        }
    }
    pub(crate) fn finish_magnet(&mut self) -> Result<()> {
        let m = self
            .util
            .magnet
            .as_ref()
            .context("Nenhum contorno em andamento")?;
        let i = m.index;
        let s = self
            .doc
            .shapes
            .get(i)
            .filter(|s| s.raster.is_some())
            .context("A imagem mudou. Comece de novo.")?;
        let cut = m.finish(s, self.desktop.line_color)?;
        let kept = self
            .util
            .keep
            .then(|| image_effects::keep_inside(s, &cut))
            .transpose()?;
        self.checkpoint();
        if let Some(kept) = kept {
            self.doc.shapes[i] = kept;
        }
        self.doc.shapes.insert(i + 1, cut);
        self.sel = vec![i + 1];
        self.util.magnet = None;
        self.tool = Tool::Select;
        Ok(())
    }
    pub(crate) fn magnet_click(&mut self, at: Pt) {
        let shape = self
            .util
            .magnet
            .as_ref()
            .and_then(|m| self.doc.shapes.get(m.index))
            .filter(|s| s.raster.is_some());
        let (Some(s), Some(m)) = (shape, self.util.magnet.as_mut()) else {
            self.util.magnet = None;
            self.tool = Tool::Select;
            return;
        };
        if m.click(s, at) {
            self.run(App::finish_magnet);
        }
    }
    fn emboss_ui(&mut self, ui: &mut Ui) {
        let was = self.util.emboss;
        let e = &mut self.util.emboss;
        choice(
            ui,
            &mut e.0,
            &[(false, "Baixo relevo"), (true, "Alto relevo")],
        );
        choice(ui, &mut e.1, &[(0, "Linhas"), (1, "Contornos")]);
        row(ui, "Espaço", &mut e.2, 0.2..=20., " mm");
        if e.1 == 0 {
            row(ui, "Ângulo", &mut e.3, -180. ..=180., "°");
        }
        note(
            ui,
            "O alto relevo é gravado pelo verso. As linhas saem espelhadas na página.",
        );
        let on = self.picked();
        let moved = was != self.util.emboss;
        self.go_live(ui, "relevo", "Criar relevo", on, moved, |a| {
            let (raised, fill, step, angle) = a.util.emboss;
            let mut items = Vec::new();
            for s in a.chosen() {
                let mut lines = if fill == 0 {
                    crate::editing::hatch(&s, step, angle)?
                } else {
                    let mut paths = Vec::new();
                    for i in 0..500 {
                        match combine(
                            std::slice::from_ref(&s),
                            "Contorno",
                            -step * (i as f64 + 0.01),
                        ) {
                            Ok(c) => paths.extend(c.paths),
                            Err(e) if i == 0 => return Err(e),
                            Err(_) => break,
                        }
                    }
                    let mut c = Shape::new("Relevo", paths, s.color);
                    c.fill = false;
                    c
                };
                lines.name = if raised {
                    "Alto relevo"
                } else {
                    "Baixo relevo"
                }
                .into();
                lines.action = Action::Score;
                lines.no_print = true;
                lines.layer = s.layer;
                if raised {
                    let w = a.doc.size[0];
                    lines.transform(|[x, y]| [w - x, y]);
                }
                items.push(lines);
            }
            a.insert_group(items, None);
            Ok(())
        });
    }
    fn codes_ui(&mut self, ui: &mut Ui) {
        let c = &mut self.util.code;
        let now = codes::Kind::ALL.iter().find(|k| k.0 == c.0).unwrap().1;
        dropdown(ui, "Tipo", now, |ui| {
            for (kind, name) in codes::Kind::ALL {
                ui.selectable_value(&mut c.0, kind, name);
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut c.1)
                .hint_text("Conteúdo do código")
                .min_size(vec2(0., 28.))
                .vertical_align(Align::Center)
                .desired_width(f32::INFINITY),
        );
        row(ui, "Largura", &mut c.2, 5. ..=2000., " mm");
        if c.0 != codes::Kind::Qr {
            row(ui, "Altura das barras", &mut c.3, 3. ..=1000., " mm");
        }
        let ready = !c.1.trim().is_empty();
        self.go(ui, "Inserir código", ready, |a| {
            let (kind, text, size, height) = &a.util.code;
            let s = codes::encode(*kind, text.trim(), *size, *height)?;
            a.insert_group(vec![s], None);
            Ok(())
        });
        note(
            ui,
            "A largura inclui a margem livre. O código entra como impressão. Teste a leitura antes da produção.",
        );
    }

    fn glyphs_ui(&mut self, ui: &mut Ui) {
        if self.util.glyphs.0 != self.font || self.util.glyphs.1.is_empty() {
            self.util.glyphs.0.clone_from(&self.font);
            self.util.glyphs.1 = font_maker::characters(&self.fonts.fontdb, &self.font);
            self.util.glyphs.2 = 0;
        }
        ui.label(format!(
            "{} • {} caracteres",
            self.font,
            self.util.glyphs.1.len()
        ));
        if self.util.glyphs.1.is_empty() {
            note(
                ui,
                "Esta fonte não está instalada. Escolha outra em Estilo de texto.",
            );
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Buscar");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.util.glyphs.3)
                        .hint_text("letra ou código 00E7")
                        .desired_width(140.),
                )
                .changed()
            {
                self.util.glyphs.2 = 0;
            }
        });
        let q = self.util.glyphs.3.trim();
        let code = u32::from_str_radix(q.trim_start_matches("U+"), 16).ok();
        let list: Vec<char> = self
            .util
            .glyphs
            .1
            .iter()
            .copied()
            .filter(|c| {
                q.is_empty()
                    || q.contains(*c) && q.chars().count() == 1
                    || (q.len() > 1 && code == Some(*c as u32))
            })
            .collect();
        const PAGE: usize = 84;
        let pages = list.len().div_ceil(PAGE).max(1);
        self.util.glyphs.2 = self.util.glyphs.2.min(pages - 1);
        ui.horizontal(|ui| {
            if ui.button("‹").clicked() {
                self.util.glyphs.2 = self.util.glyphs.2.saturating_sub(1);
            }
            ui.label(format!("{} de {pages}", self.util.glyphs.2 + 1));
            if ui.button("›").clicked() {
                self.util.glyphs.2 = (self.util.glyphs.2 + 1).min(pages - 1);
            }
        });
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3., 3.);
            for &c in list.iter().skip(self.util.glyphs.2 * PAGE).take(PAGE) {
                let (r, res) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
                let look = t(ui);
                let fill = if res.hovered() {
                    look.tinta_ativa
                } else {
                    look.elevado
                };
                ui.painter().rect_filled(r, theme::RAIO, fill);
                if ui.is_rect_visible(r)
                    && let Some(curves) = font_maker::outline(&self.fonts.fontdb, &self.font, c)
                {
                    let s = Shape::from_curves("", curves, INK);
                    if !s.paths.is_empty() {
                        let b = s.bbox();
                        let k = 22.;
                        let x = r.center().x - (b.min[0] + b.max[0]) as f32 * k / 2.;
                        let at = |p: Pt| pos2(x + p[0] as f32 * k, r.top() + 26. + p[1] as f32 * k);
                        let mut mesh = egui::Mesh::default();
                        for poly in s.polygons() {
                            use geo::TriangulateEarcut;
                            let t = poly.earcut_triangles_raw();
                            let base = mesh.vertices.len() as u32;
                            for v in t.vertices.chunks(2) {
                                mesh.colored_vertex(at([v[0], v[1]]), look.tinta);
                            }
                            mesh.indices
                                .extend(t.triangle_indices.iter().map(|&i| base + i as u32));
                        }
                        ui.painter().with_clip_rect(r).add(egui::Shape::mesh(mesh));
                    }
                }
                if res.on_hover_text(format!("U+{:04X}", c as u32)).clicked() {
                    chosen = Some(c);
                }
            }
        });
        if let Some(c) = chosen {
            self.run(|a| {
                if a.sel.len() == 1 && a.doc.shapes[a.sel[0]].text.is_some() {
                    let s = &a.doc.shapes[a.sel[0]];
                    let text = format!("{}{c}", s.text.as_ref().unwrap().content);
                    let next = a.retext(s, &text)?;
                    a.replace(vec![next]);
                } else {
                    let mut s = a.styled_text(&c.to_string(), a.color)?;
                    let (b, page) = (s.bbox().center(), a.doc.size);
                    s.translate([page[0] / 2. - b[0], page[1] / 2. - b[1]]);
                    a.add(vec![s], false);
                }
                Ok(())
            });
        }
        note(
            ui,
            "O clique acrescenta ao texto selecionado ou cria um texto novo. A fonte vem de Estilo de texto.",
        );
    }
    fn maker_ui(&mut self, ui: &mut Ui) {
        note(
            ui,
            "Desenhe as letras lado a lado sobre a mesma linha. Agrupe as partes de cada letra. Selecione todas e digite o que são.",
        );
        ui.horizontal(|ui| {
            ui.label("Nome");
            ui.text_edit_singleline(&mut self.util.maker.name);
        });
        ui.horizontal(|ui| {
            ui.label("Letras");
            ui.add(egui::TextEdit::singleline(&mut self.util.letters).hint_text("ABC"));
        });
        let on = self.picked();
        self.go(ui, "Associar a seleção", on, |a| {
            let shapes = a.chosen();
            let text = a.util.letters.clone();
            let n = font_maker::assign(&mut a.util.maker, &shapes, &text)?;
            a.message = format!("{} na fonte", crate::ui::count(n, "letra", "letras"));
            a.util.letters.clear();
            Ok(())
        });
        ui.separator();
        ui.label(crate::ui::count(
            self.util.maker.glyphs.len(),
            "letra pronta",
            "letras prontas",
        ));
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for c in self.util.maker.glyphs.keys() {
                if ui
                    .small_button(c.to_string())
                    .on_hover_text("Clique para remover")
                    .clicked()
                {
                    remove = Some(*c);
                }
            }
        });
        if let Some(c) = remove {
            self.util.maker.glyphs.remove(&c);
        }
        row(
            ui,
            "Espaço entre letras",
            &mut self.util.maker.spacing,
            0. ..=100.,
            " mm",
        );
        row(
            ui,
            "Espaço entre palavras",
            &mut self.util.maker.space,
            0. ..=500.,
            " mm",
        );
        row(
            ui,
            "Altura de referência",
            &mut self.util.maker.height,
            0. ..=1000.,
            " mm",
        );
        note(ui, "Zero calcula o valor pela maior letra.");
        let ready = !self.util.maker.glyphs.is_empty();
        self.go(ui, "Usar neste editor", ready, |a| a.use_made_font());
        self.go(ui, "Salvar TTF…", ready, |a| {
            let bytes = font_maker::build(&a.util.maker)?;
            if let Some(mut path) = rfd::FileDialog::new()
                .add_filter("Fonte TrueType", &["ttf"])
                .set_file_name(format!("{}.ttf", a.util.maker.name.trim()))
                .save_file()
            {
                if path.extension().is_none() {
                    path.set_extension("ttf");
                }
                write_atomic(&path, &bytes)?;
                a.message =
                    "Fonte salva. Instale o arquivo no Windows para usar em outros programas."
                        .into();
            }
            Ok(())
        });
        note(ui, "As letras ficam nesta sessão até salvar o TTF.");
    }
    pub(crate) fn use_made_font(&mut self) -> Result<()> {
        ensure!(self.data_task.is_none(), "Aguarde o lote de dados terminar");
        let bytes = font_maker::build(&self.util.maker)?;
        let name = self.util.maker.name.trim().to_owned();
        let mut db = (*self.fonts.fontdb).clone();
        let old: Vec<_> = db
            .faces()
            .filter(|f| f.families.iter().any(|n| n.0 == name))
            .filter(|f| matches!(f.source, resvg::usvg::fontdb::Source::Binary(_)))
            .map(|f| f.id)
            .collect();
        old.into_iter().for_each(|id| db.remove_face(id));
        ensure!(
            !db.faces().any(|f| f.families.iter().any(|n| n.0 == name)),
            "Já existe uma fonte instalada com esse nome. Escolha outro."
        );
        db.load_font_data(bytes);
        let mut options = resvg::usvg::Options {
            font_family: self.fonts.font_family.clone(),
            ..Default::default()
        };
        *options.fontdb_mut() = db;
        self.fonts = Arc::new(options);
        self.font = name;
        self.util.glyphs.1.clear();
        self.message = "Fonte pronta em Estilo de texto".into();
        Ok(())
    }

    pub(crate) fn spelling_ui(&mut self, ui: &mut Ui) {
        let before = self.util.language;
        let names = &spelling::LANGUAGES;
        let options: Vec<_> = names.iter().copied().enumerate().collect();
        choice(ui, &mut self.util.language, &options);
        if before != self.util.language {
            self.util.checked = None;
        }
        // Só recalcula quando algum texto muda.
        let texts: Vec<(usize, &str)> = self
            .doc
            .shapes
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                !s.hidden && !s.locked && (self.sel.is_empty() || self.sel.contains(i))
            })
            .filter_map(|(i, s)| Some((i, s.text.as_ref()?.content.as_str())))
            .collect();
        let key = format!("{texts:?}{:?}", self.util.ignored);
        if self.util.checked.as_ref().is_none_or(|c| c.0 != key) {
            let mut found = Vec::new();
            let mut failure = None;
            for &(i, text) in &texts {
                match spelling::check(text, self.util.language, &self.util.ignored) {
                    Ok(list) => {
                        for r in list {
                            // Sugestões só para as primeiras, por serem mais lentas.
                            let tips = if found.len() < 30 {
                                spelling::suggest(&text[r.clone()], self.util.language)
                                    .unwrap_or_default()
                            } else {
                                vec![]
                            };
                            found.push((i, r, tips));
                        }
                    }
                    Err(e) => failure = Some(e.to_string()),
                }
            }
            self.util.checked = Some((key, found));
            if failure.is_some() {
                self.error = failure;
            }
        }
        if texts.is_empty() {
            note(ui, "Nenhum texto editável na página ou na seleção.");
            return;
        }
        let found = self.util.checked.as_ref().unwrap().1.clone();
        ui.label(if found.is_empty() {
            "Nenhum erro encontrado".to_owned()
        } else {
            format!(
                "{} para conferir",
                crate::ui::count(found.len(), "palavra", "palavras")
            )
        });
        let mut action = None;
        for (n, (i, r, tips)) in found.into_iter().enumerate() {
            let Some(word) = self.doc.shapes[i]
                .text
                .as_ref()
                .and_then(|t| t.content.get(r.clone()))
                .map(str::to_owned)
            else {
                continue;
            };
            ui.push_id(n, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&word);
                    for tip in tips {
                        if ui.small_button(&tip).clicked() {
                            action = Some((i, r.clone(), Some(tip)));
                        }
                    }
                    if crate::shell::edit_sections::act(ui, "Ignorar").clicked() {
                        action = Some((i, r.clone(), None));
                    }
                });
            });
        }
        match action {
            Some((i, r, Some(tip))) => self.run(|a| {
                let s = &a.doc.shapes[i];
                let mut text = s.text.as_ref().unwrap().content.clone();
                text.replace_range(r, &tip);
                let next = a.retext(s, &text)?;
                a.checkpoint();
                a.doc.shapes[i] = next;
                Ok(())
            }),
            Some((i, r, None)) => {
                let word = self.doc.shapes[i].text.as_ref().unwrap().content[r].to_owned();
                self.util.ignored.push(word);
            }
            None => {}
        }
        ui.separator();
        ui.strong("Letras");
        let on = self.sel.iter().any(|&i| self.doc.shapes[i].text.is_some());
        ui.horizontal(|ui| {
            let size = share(ui, 3, 30.);
            for (mode, label) in ["MAIÚSCULAS", "minúsculas", "Primeira Letra"]
                .iter()
                .enumerate()
            {
                if push(ui, label, on, size).clicked() {
                    self.run(|a| a.change_case(mode));
                }
            }
        });
    }
    fn history_ui(&mut self, ui: &mut Ui) {
        let states: Vec<*const Doc> = self
            .undo
            .iter()
            .map(Arc::as_ptr)
            .chain([std::ptr::null()])
            .chain(self.redo.iter().rev().map(Arc::as_ptr))
            .collect();
        // O estado atual muda no lugar, então só ele e o vizinho são recalculados.
        let old = std::mem::take(&mut self.util.steps);
        let now = self.undo.len();
        for (i, &key) in states.iter().enumerate() {
            let at = |i: usize| -> &Doc {
                match i.cmp(&now) {
                    std::cmp::Ordering::Less => &self.undo[i],
                    std::cmp::Ordering::Equal => &self.doc,
                    _ => &self.redo[self.redo.len() - (i - now)],
                }
            };
            let label = if i == 0 {
                "Início do histórico".to_owned()
            } else if i != now
                && i != now + 1
                && let Some(s) = old
                    .get(i)
                    .filter(|s| s.0 == key && old.get(i - 1).is_some_and(|p| p.0 == states[i - 1]))
            {
                s.1.clone()
            } else {
                describe(at(i - 1), at(i))
            };
            self.util.steps.push((key, label));
        }
        let mut target = None;
        for (i, (_, label)) in self.util.steps.iter().enumerate().rev() {
            if ui
                .selectable_label(i == now, format!("{}. {label}", i + 1))
                .clicked()
            {
                target = Some(i);
            }
        }
        if let Some(i) = target {
            let mut guard = 0;
            while self.undo.len() > i && guard < 200 {
                self.history(true);
                guard += 1;
            }
            while self.undo.len() < i && !self.redo.is_empty() && guard < 200 {
                self.history(false);
                guard += 1;
            }
        }
        note(ui, "Guarda os últimos 60 passos de cada aba.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
        Shape::new(
            "R",
            vec![Bounds::between([x, y], [x + w, y + h]).rect()],
            INK,
        )
    }
    fn photo() -> Result<Shape> {
        let img = image::RgbaImage::from_fn(120, 80, |x, y| {
            let on = (30..90).contains(&x) && (20..60).contains(&y);
            image::Rgba(if on {
                [20, 30, 40, 255]
            } else {
                [230, 240, 220, 255]
            })
        });
        let frame = Bounds::between([40., 40.], [160., 120.]);
        crate::images::raster_shape(&rect(0., 0., 1., 1.), &img, frame)
    }
    struct Bench {
        ctx: egui::Context,
        app: App,
        size: Vec2,
    }
    impl Bench {
        fn new(size: Vec2) -> Self {
            let ctx = egui::Context::default();
            crate::ui::style(&ctx);
            let mut app = App::default();
            app.new_design();
            Self { ctx, app, size }
        }
        fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
            let app = &mut self.app;
            self.ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                    events,
                    ..Default::default()
                },
                |ctx| app.render(ctx),
            )
        }
        fn click(&mut self, label: &str) {
            for _ in 0..3 {
                self.frame(vec![]);
            }
            let out = self.frame(vec![]);
            let pos = out
                .shapes
                .iter()
                .rev()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        let r = t.galley.rect.translate(t.pos.to_vec2());
                        s.clip_rect.contains(r.center()).then(|| r.center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{label} fora da tela em {:?}", self.size));
            for pressed in [true, false] {
                self.frame(vec![Event::PointerMoved(pos)]);
                self.frame(vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::default(),
                }]);
            }
            assert!(self.app.error.is_none(), "{label}: {:?}", self.app.error);
        }
    }

    #[test]
    fn extensions_menu_opens_the_background_remover() -> Result<()> {
        for size in [vec2(780., 480.), vec2(1366., 768.), vec2(1920., 1080.)] {
            for sel in [vec![], vec![0]] {
                let mut b = Bench::new(size);
                b.app.doc.shapes = vec![photo()?];
                b.app.sel = sel;
                let doc = b.app.doc.clone();
                b.click("Extensões");
                b.click("Remover fundo…");
                assert!(b.app.background_open());
                assert_eq!(b.app.doc, doc);
            }
        }
        Ok(())
    }
    #[test]
    fn every_utility_opens_without_touching_the_project() -> Result<()> {
        for size in [vec2(1366., 768.), vec2(1920., 1080.), vec2(3392., 1417.)] {
            let mut b = Bench::new(size);
            b.app.doc.shapes = vec![rect(20., 20., 60., 40.), photo()?];
            for sel in [vec![], vec![0], vec![1], vec![0, 1]] {
                b.app.sel = sel;
                b.app.panel_to(Panel::Utility);
                b.frame(vec![]);
                for (name, ..) in SECTIONS {
                    b.app.open_utility(name);
                    let doc = b.app.doc.clone();
                    let camera = (b.app.zoom, b.app.pan);
                    for _ in 0..3 {
                        b.frame(vec![]);
                    }
                    assert_eq!(b.app.desktop.section, Some(*name));
                    assert!(b.app.doc == doc && b.app.undo.is_empty(), "{name}");
                    assert_eq!((b.app.zoom, b.app.pan), camera);
                    assert!(b.app.error.is_none(), "{name}: {:?}", b.app.error);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn buttons_create_and_one_undo_restores() -> Result<()> {
        // Janela mínima do programa, com o painel no tamanho padrão.
        for size in [vec2(1366., 768.), vec2(1920., 1080.)] {
            for (section, label, art, sel) in [
                (
                    sections::CARTAO,
                    "Criar cartão",
                    vec![rect(80., 80., 60., 40.)],
                    1,
                ),
                ("Quebra-cabeça", "Criar quebra-cabeça", vec![photo()?], 1),
                ("Formas prontas", "Inserir na página", vec![], 0),
                (
                    "Peças ao longo de uma linha",
                    "Distribuir na linha",
                    vec![
                        Shape::new("L", vec![vec![[50., 50.], [150., 50.]]], INK),
                        rect(0., 0., 5., 5.),
                    ],
                    2,
                ),
                ("Sombra", "Criar sombra", vec![rect(20., 20., 30., 30.)], 1),
                ("Relevo", "Criar relevo", vec![rect(20., 20., 30., 30.)], 1),
            ] {
                let mut b = Bench::new(size);
                b.app.doc.shapes = art;
                b.app.sel = (0..sel).collect();
                let before = b.app.doc.clone();
                b.app.open_utility(section);
                b.click(label);
                assert!(b.app.doc != before, "{section}");
                assert_eq!(b.app.undo.len(), 1, "{section}");
                b.app.doc.validate()?;
                crate::output::encode(&b.app.doc, "svg", 96)?;
                let after = b.app.doc.clone();
                b.app.history(true);
                assert!(b.app.doc == before, "{section}");
                b.app.history(false);
                assert!(b.app.doc == after, "{section}");
            }
        }
        Ok(())
    }

    /// Mexer no controle muda a peça na hora, e Cancelar volta em um clique.
    #[test]
    fn controls_change_the_piece_without_a_confirm_button() -> Result<()> {
        for (panel, section, control) in [
            (Panel::Utility, Some("Deformar"), "Curva Aumentar"),
            (Panel::Warp, None, "Curvar Aumentar"),
            (
                Panel::Design,
                Some(sections::PARALELA),
                "Distância Aumentar",
            ),
            (Panel::Effects, None, ""),
        ] {
            let mut b = Bench::new(vec2(1366., 900.));
            b.app.doc.shapes = vec![photo()?];
            b.app.sel = vec![0];
            b.app.panel_to(panel);
            b.app.desktop.section = section;
            let before = b.app.doc.clone();
            let press = |b: &mut Bench, name: &str| {
                for _ in 0..3 {
                    b.frame(vec![]);
                }
                let pos = crate::ui::marcado(&b.ctx, name).expect(name).center();
                for pressed in [true, false] {
                    b.frame(vec![Event::PointerMoved(pos)]);
                    b.frame(vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::default(),
                    }]);
                }
                b.frame(vec![]);
            };
            if section == Some(sections::PARALELA) {
                b.click("Por fora");
            }
            if control.is_empty() {
                // O primeiro controle do efeito aberto.
                let kind = crate::image_effects::EFFECTS[0].1[0].0;
                (0..20).for_each(|_| press(&mut b, &format!("{kind} Aumentar")));
            } else {
                press(&mut b, control);
                press(&mut b, control);
            }
            assert!(b.app.doc != before, "{control}");
            assert_eq!(b.app.undo.len(), 1, "{control}");
            b.click("Cancelar");
            assert!(b.app.doc == before && b.app.undo.is_empty(), "{control}");
        }
        Ok(())
    }

    #[test]
    fn pop_up_and_puzzle_do_not_cut_twice() -> Result<()> {
        let mut b = Bench::new(vec2(1366., 768.));
        b.app.doc.shapes = vec![photo()?];
        b.app.sel = vec![0];
        b.app.open_utility("Quebra-cabeça");
        b.click("Criar quebra-cabeça");
        // 5 divisões verticais, 3 horizontais e a borda.
        assert_eq!(crate::output::cut_paths(&b.app.doc).len(), 9);
        let mut b = Bench::new(vec2(1366., 768.));
        b.app.doc.shapes = vec![rect(80., 80., 60., 40.)];
        b.app.sel = vec![0];
        b.app.open_utility(sections::CARTAO);
        b.click("Criar cartão");
        let art = &b.app.doc.shapes[0];
        assert_eq!(art.action, Action::Print);
        let group = art.group;
        assert!(group != 0 && b.app.doc.shapes.iter().all(|s| s.group == group));
        Ok(())
    }

    #[test]
    fn history_jumps_both_ways() {
        let mut b = Bench::new(vec2(1366., 900.));
        for i in 0..4 {
            b.app.add(vec![rect(10. * i as f64, 0., 5., 5.)], false);
        }
        b.app.sel = vec![0];
        b.app.change(|s| s.translate([3., 0.]));
        b.app.open_utility("Histórico");
        b.click("3. Adicionar 1 peça • R");
        assert_eq!(b.app.doc.shapes.len(), 2);
        assert_eq!((b.app.undo.len(), b.app.redo.len()), (2, 3));
        b.click("6. Mover • 1 peça");
        assert_eq!(b.app.doc.shapes.len(), 4);
        assert_eq!(b.app.doc.shapes[0].bbox().min[0], 3.);
        b.click("1. Início do histórico");
        assert!(b.app.doc.shapes.is_empty());
    }

    #[test]
    fn spelling_fix_and_case_keep_the_text_in_place() -> Result<()> {
        let mut b = Bench::new(vec2(1366., 768.));
        let mut s = b.app.styled_text("minha meza", INK)?;
        s.translate([40., 60.]);
        s.rotate([60., 70.], 90.);
        let corner = s.bbox();
        b.app.doc.shapes = vec![s];
        b.app.open_utility("Ortografia");
        b.click("mesa");
        let fixed = &b.app.doc.shapes[0];
        assert_eq!(fixed.text.as_ref().unwrap().content, "minha mesa");
        assert_eq!(fixed.angle, 90.);
        assert!(fixed.bbox().size()[1] > fixed.bbox().size()[0]);
        assert!((fixed.bbox().min[1] - corner.min[1]).abs() < 1.);
        b.app.sel = vec![0];
        b.click("Primeira Letra");
        assert_eq!(
            b.app.doc.shapes[0].text.as_ref().unwrap().content,
            "Minha Mesa"
        );
        assert_eq!(b.app.undo.len(), 2);
        Ok(())
    }

    #[test]
    fn made_font_works_in_the_text_panel() -> Result<()> {
        let mut b = Bench::new(vec2(1366., 900.));
        b.app.doc.shapes = vec![rect(10., 10., 15., 20.), rect(40., 10., 5., 20.)];
        b.app.sel = vec![0, 1];
        b.app.util.letters = "OI".into();
        b.app.open_utility("Criar fonte");
        b.click("Associar a seleção");
        for _ in 0..2 {
            b.click("Usar neste editor");
        }
        assert_eq!(b.app.font, "Minha fonte");
        let s = b.app.styled_text("IO oi", INK)?;
        assert_eq!(s.curves.len(), 4);
        b.app.sel.clear();
        b.app.open_utility("Glifos");
        b.frame(vec![]);
        assert_eq!(b.app.util.glyphs.1, ['I', 'O', 'i', 'o']);
        Ok(())
    }

    #[test]
    fn tools_select_copy_and_cut_on_the_canvas() -> Result<()> {
        use egui::pos2;
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.fleet.setup.mat = "no_mat".into();
        app.doc.size = [300.; 2];
        app.desktop.crosshair = true;
        app.desktop.isometric = true;
        app.desktop.print_border = true;
        app.grid = true;
        app.doc.shapes = vec![
            rect(100., 100., 30., 30.),
            rect(150., 100., 30., 30.),
            rect(240., 240., 30., 30.),
        ];
        app.doc.shapes[1].color = [200, 0, 0];
        app.doc.shapes[1].appearance.width = 2.;
        let frame = |a: &mut App, event| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                    events: vec![event],
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| a.canvas(ui));
                },
            );
        };
        // Escala medida pela posição de dois pontos conhecidos da página.
        let k = (590f32 * 0.908).min(590. - 40.) / 300.;
        let screen = |x: f32, y: f32| pos2(395., 295.) + vec2(x - 150., y - 150.) * k;
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let drag = |a: &mut App, points: &[(f32, f32)]| {
            let at = |i: usize| screen(points[i].0, points[i].1);
            frame(a, Event::PointerMoved(at(0)));
            frame(a, button(at(0), true));
            for i in 1..points.len() {
                frame(a, Event::PointerMoved(at(i)));
            }
            frame(a, button(at(points.len() - 1), false));
        };
        app.select_tool(Tool::Lasso);
        drag(
            &mut app,
            &[
                (90., 90.),
                (190., 85.),
                (195., 145.),
                (120., 150.),
                (88., 140.),
            ],
        );
        assert_eq!(app.sel, [0, 1]);
        assert!(app.undo.is_empty());

        app.sel = vec![0, 2];
        app.select_tool(Tool::Dropper);
        drag(&mut app, &[(165., 115.), (165., 115.)]);
        for i in [0, 2] {
            assert_eq!(app.doc.shapes[i].color, [200, 0, 0]);
            assert_eq!(app.doc.shapes[i].appearance.width, 2.);
        }
        assert_eq!(app.undo.len(), 1);

        app.sel.clear();
        app.select_tool(Tool::Knife);
        app.util.knife = 2;
        drag(&mut app, &[(105., 105.), (115., 115.), (120., 120.)]);
        // O retângulo interno vira uma peça e deixa um furo na original.
        assert_eq!(app.doc.shapes.len(), 4);

        app.select_tool(Tool::Erase);
        app.util.square = true;
        app.eraser = 10.;
        app.sel = app
            .doc
            .shapes
            .iter()
            .position(|s| s.bbox().min[0] > 230.)
            .into_iter()
            .collect();
        drag(&mut app, &[(235., 255.), (250., 255.), (275., 255.)]);
        let parts: Vec<_> = app
            .doc
            .shapes
            .iter()
            .filter(|s| s.bbox().min[0] > 230.)
            .collect();
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().all(|s| (s.bbox().size()[1] - 10.).abs() < 0.5));

        app.sel.clear();
        app.select_tool(Tool::Smooth);
        drag(
            &mut app,
            &[
                (20., 200.),
                (30., 192.),
                (40., 200.),
                (50., 208.),
                (60., 200.),
                (70., 192.),
            ],
        );
        let line = app.doc.shapes.last().unwrap();
        assert!(line.curves[0].nodes.iter().any(|n| n.outgoing.is_some()));
        assert!(!line.curves[0].closed);
        Ok(())
    }

    #[test]
    fn line_caps_and_selection_files_export() -> Result<()> {
        let mut s = Shape::new("L", vec![vec![[20., 20.], [60., 20.]]], [0; 3]);
        s.appearance.width = 10.;
        let mut doc = Doc {
            size: [80., 40.],
            shapes: vec![s],
            ..Default::default()
        };
        let ink = |doc: &Doc| -> Result<usize> {
            let img =
                image::load_from_memory(&crate::output::encode(doc, "png", 96)?)?.into_rgba8();
            Ok(img.pixels().filter(|p| p[3] > 128 && p[0] < 128).count())
        };
        let flat = ink(&doc)?;
        doc.shapes[0].appearance.cap = 1;
        let round = ink(&doc)?;
        doc.shapes[0].appearance.cap = 2;
        let square = ink(&doc)?;
        assert!(flat < round && round < square, "{flat} {round} {square}");
        let json = serde_json::to_string(&doc)?;
        assert!(serde_json::from_str::<Doc>(&json)? == doc);
        doc.shapes.push(rect(5., 5., 10., 10.));
        for ext in ["cisnel", "studio3"] {
            assert!(!crate::output::encode_selection(&doc, &[1], ext, 96)?.is_empty());
        }
        let saved: Doc =
            serde_json::from_slice(&crate::output::encode_selection(&doc, &[1], "cisnel", 96)?)?;
        assert_eq!(saved.shapes.len(), 1);
        Ok(())
    }
}

#[test]
fn a_new_pattern_replaces_the_old_one() -> Result<()> {
    let mut app = App::default();
    app.doc.shapes = vec![Shape::new(
        "R",
        vec![Bounds::between([10.; 2], [40.; 2]).rect()],
        INK,
    )];
    app.sel = vec![0];
    for (kind, steps) in [(0, 1), (3, 2)] {
        let img = image_effects::pattern(kind, [200, 0, 0], [255; 3]);
        app.apply_texture(&img)?;
        assert_eq!((app.doc.shapes.len(), app.sel.len()), (2, 2));
        assert_eq!(app.undo.len(), steps);
    }
    app.sel = vec![0];
    let img = image_effects::pattern(1, [0; 3], [255; 3]);
    assert!(app.apply_texture(&img).is_err());
    Ok(())
}
