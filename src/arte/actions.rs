// SPDX-License-Identifier: GPL-3.0-or-later
//! O que os menus e as ferramentas do Avançado fazem com a prancheta: recorte, texto, formas,
//! consertos, alinhamento, degradê, pincéis e simetria.
use super::blend::Blend;
use super::brush::{Mirror, Stroke as Trace, TIPS, presets};
use super::effects::{Effect, Kind};
use super::pixels::{Area, Pixels};
use super::select::{Mode, Selection};
use super::tools::{Studio, Tool, field};
use super::{Art, Layer, compose, fill, heal};
use crate::App;
use crate::model::{Action, Bounds, Pt, Shape, bounds};
use crate::theme::t;
use crate::ui::{Check, note};
use anyhow::{Context, Result, ensure};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::sync::Arc;

/// Aparência copiada de uma camada.
#[derive(Clone)]
pub(super) struct Style {
    effects: Vec<Effect>,
    blend: Blend,
    opacity: u8,
    fill: u8,
}
pub(super) const FORMS: [&str; 6] = [
    "Retângulo",
    "Oval",
    "Linha",
    "Retângulo redondo",
    "Polígono",
    "Estrela",
];

impl Studio {
    /// Simetria do pincel, contada na camada.
    pub(super) fn mirror(&self, canvas: [i32; 2], offset: [i32; 2]) -> Mirror {
        let c = [0, 1].map(|k| canvas[k] as f32 / 2. - offset[k] as f32);
        let paints = matches!(
            self.tool,
            Tool::Brush | Tool::Eraser | Tool::Past | Tool::Dodge | Tool::Burn | Tool::Sponge
        );
        match self.mirrored {
            _ if !paints => Mirror::None,
            1 => Mirror::Sides(c),
            2 => Mirror::UpDown(c),
            3 => Mirror::Four(c),
            4 => Mirror::Around(c, self.slices),
            _ => Mirror::None,
        }
    }
    /// Cores do degradê, em ordem.
    pub(super) fn stops(&self) -> Vec<(f32, [u8; 4])> {
        let [r, g, b, _] = self.ink;
        let mut list = match self.paint {
            0 => vec![(0., self.ink), (1., self.back)],
            1 => vec![(0., self.ink), (1., [r, g, b, 0])],
            _ => self.ramp.clone(),
        };
        if self.reverse {
            list.reverse();
            list.iter_mut().for_each(|s| s.0 = 1. - s.0);
        }
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        list
    }
    pub(super) fn ramp_options(&mut self, ui: &mut Ui) {
        let names = ["Frente e trás", "Até sumir", "Várias cores"];
        egui::ComboBox::from_id_salt("cores do degradê")
            .selected_text(names[self.paint.min(2)])
            .width(120.)
            .show_ui(ui, |ui| {
                for (i, name) in names.into_iter().enumerate() {
                    ui.selectable_value(&mut self.paint, i, name);
                }
            });
        let (r, res) = ui.allocate_exact_size(vec2(120., 22.), Sense::click());
        crate::help::info(&res, || {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Cores do degradê")
        });
        self.paint_ramp(ui, r);
        let popup = ui.id().with("editar degradê");
        if res.clicked() {
            self.paint = 2;
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        egui::popup_below_widget(
            ui,
            popup,
            &res.on_hover_text("Clique para editar as cores"),
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_width(252.);
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
                self.paint_ramp(ui, r);
                let mut gone = None;
                let many = self.ramp.len() > 2;
                for (i, (at, color)) in self.ramp.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        // Um menu fecha o outro, então a paleta abre aqui dentro.
                        let open = self.ramp_open == Some(i);
                        if crate::shell::color_picker::sample(ui, *color).clicked() {
                            self.ramp_open = (!open).then_some(i);
                        }
                        let mut v = *at * 100.;
                        let slide = egui::Slider::new(&mut v, 0. ..=100.)
                            .fixed_decimals(0)
                            .suffix("%");
                        if ui.add(slide).changed() {
                            *at = v / 100.;
                        }
                        let x = egui::Button::new("×").min_size(vec2(24., 24.));
                        if ui.add_enabled(many, x).on_hover_text("Tirar").clicked() {
                            gone = Some(i);
                        }
                    });
                    if self.ramp_open == Some(i) {
                        crate::shell::color_picker::body(ui, color, true);
                    }
                }
                if let Some(i) = gone {
                    self.ramp_open = None;
                    self.ramp.remove(i);
                }
                if self.ramp.len() < 12 && ui.button("+ Outra cor").clicked() {
                    let ink = self.ink;
                    self.ramp.push((0.5, ink));
                }
            },
        );
        ui.check(&mut self.reverse, "Ao contrário");
    }
    fn paint_ramp(&self, ui: &Ui, r: Rect) {
        super::color::checks(ui.painter(), r, 6.);
        let stops = self.stops();
        let mut m = egui::Mesh::default();
        const N: u32 = 48;
        for i in 0..=N {
            let k = i as f32 / N as f32;
            let c = super::color::rgba(fill::ramp(&stops, k));
            let x = r.left() + r.width() * k;
            m.colored_vertex(pos2(x, r.top()), c);
            m.colored_vertex(pos2(x, r.bottom()), c);
            if i > 0 {
                let j = i * 2;
                m.add_triangle(j - 2, j - 1, j);
                m.add_triangle(j - 1, j, j + 1);
            }
        }
        ui.painter().add(m);
        let edge = Stroke::new(1_f32, t(ui).borda_forte);
        ui.painter().rect_stroke(r, 0., edge, StrokeKind::Outside);
    }
}
impl App {
    // ---- Pincéis ----
    pub(super) fn brush_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Ponta", |ui| {
            ui.set_min_width(270.);
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().screen_rect().height() - 170.).clamp(160., 420.))
                .show(ui, |ui| {
                    let Some(b) = self.arte.tip() else {
                        return;
                    };
                    let size = b.size;
                    ui.menu_button("Pincéis prontos", |ui| {
                        for (name, new) in presets() {
                            if ui.button(name).clicked() {
                                *b = new;
                                ui.close_menu();
                            }
                        }
                    });
                    if ui.button("Voltar à ponta comum").clicked() {
                        *b = super::brush::Brush {
                            size,
                            ..Default::default()
                        };
                    }
                    ui.separator();
                    egui::ComboBox::from_label("Forma")
                        .selected_text(TIPS[b.tip.min(TIPS.len() - 1)])
                        .show_ui(ui, |ui| {
                            for (i, name) in TIPS.into_iter().enumerate() {
                                ui.selectable_value(&mut b.tip, i, name);
                            }
                        });
                    let row =
                        |ui: &mut Ui, name: &str, v: &mut f32, k: f32, high: f32, unit: &str| {
                            let mut now = *v * k;
                            let slide = egui::Slider::new(&mut now, 0. ..=high)
                                .text(name)
                                .suffix(unit)
                                .max_decimals(0);
                            let changed = ui.scope(|ui| {
                                ui.spacing_mut().interact_size.y = 20.;
                                ui.add(slide).changed()
                            });
                            if changed.inner {
                                *v = now / k;
                            }
                        };
                    row(ui, "Espaço", &mut b.spacing, 100., 200., " %");
                    row(ui, "Giro", &mut b.angle, 1., 180., "°");
                    row(ui, "Largura da ponta", &mut b.round, 100., 100., " %");
                    ui.check(&mut b.follow, "Girar com o traço");
                    note(ui, "Variação de um toque para outro");
                    row(ui, "Tamanho", &mut b.vary_size, 100., 100., " %");
                    row(ui, "Ângulo", &mut b.vary_angle, 100., 100., " %");
                    row(ui, "Cor", &mut b.vary_color, 100., 100., " %");
                    row(ui, "Espalhar", &mut b.scatter, 100., 300., " %");
                    row(ui, "Papel áspero", &mut b.grain, 100., 100., " %");
                    ui.check(&mut b.pressure, "A caneta muda o tamanho");
                    b.spacing = b.spacing.max(0.02);
                    b.round = b.round.max(0.05);
                });
        })
        .response
        .on_hover_text("Forma, variações e pincéis prontos");
        ui.menu_button("Simetria", |ui| {
            for (i, name) in [
                "Nenhuma",
                "Esquerda e direita",
                "Cima e baixo",
                "Quatro partes",
                "Mandala",
            ]
            .into_iter()
            .enumerate()
            {
                if ui.selectable_label(self.arte.mirrored == i, name).clicked() {
                    self.arte.mirrored = i;
                }
            }
            ui.spacing_mut().interact_size.y = 20.;
            ui.add_enabled(
                self.arte.mirrored == 4,
                egui::Slider::new(&mut self.arte.slices, 3..=32).text("Fatias"),
            );
        });
    }
    /// Linhas de simetria e guias do Desenhar.
    pub(super) fn studio_marks(&mut self, p: &egui::Painter, origin: Pos2, k: f32) {
        let canvas = self.canvas_size();
        let at = |x: f32, y: f32| origin + vec2(x, y) * k;
        let size = [canvas[0] as f32, canvas[1] as f32];
        if self.arte.guides && !self.doc.guides.hidden {
            let line = Stroke::new(1_f32, Color32::from_rgb(120, 100, 230));
            let unit = size[0] / self.doc.size[0] as f32;
            for x in &self.doc.guides.lines[0] {
                let x = at(*x as f32 * unit, 0.).x;
                p.vline(x, p.clip_rect().y_range(), line);
            }
            for y in &self.doc.guides.lines[1] {
                let y = at(0., *y as f32 * unit).y;
                p.hline(p.clip_rect().x_range(), y, line);
            }
        }
        if self.arte.tip().is_none() || self.arte.mirrored == 0 {
            return;
        }
        let line = Stroke::new(1_f32, Color32::from_rgba_unmultiplied(230, 60, 160, 170));
        let c = at(size[0] / 2., size[1] / 2.);
        let far = size[0].hypot(size[1]) / 2. * k;
        let turns: Vec<f32> = match self.arte.mirrored {
            1 => vec![90.],
            2 => vec![0.],
            3 => vec![0., 90.],
            _ => (0..self.arte.slices)
                .map(|i| i as f32 / self.arte.slices as f32 * 360.)
                .collect(),
        };
        let whole = self.arte.mirrored != 4;
        for t in turns {
            let (s, co) = t.to_radians().sin_cos();
            let d = vec2(co, s) * far;
            p.line_segment([if whole { c - d } else { c }, c + d], line);
        }
    }
    /// A camada como ela era no momento escolhido, na posição de agora.
    pub(super) fn past_pixels(
        &mut self,
        id: u32,
        on_mask: bool,
        offset: [i32; 2],
    ) -> Result<Pixels> {
        let board = self.doc.board_id(self.doc.board());
        let has = |d: &crate::model::Doc| {
            d.board_id(d.board()) == board && d.art.as_ref().is_some_and(|a| a.get(id).is_some())
        };
        let old = (self.arte.past.clone().filter(|d| has(d)))
            .or_else(|| self.undo.iter().find(|d| has(d)).cloned())
            .context("Esta camada ainda não tem histórico")?;
        let l = old.art.as_ref().and_then(|a| a.get(id));
        let l = l.context("Esta camada ainda não tem histórico")?;
        let px = match &l.mask {
            Some(m) if on_mask => &m.pixels,
            _ => &l.pixels,
        };
        let by = [l.offset[0] - offset[0], l.offset[1] - offset[1]];
        if by == [0; 2] {
            return Ok(px.clone());
        }
        let Some(e) = px.extent() else {
            return Ok(Pixels::default());
        };
        Ok(Pixels::from_rgba(&px.to_rgba(e), e.shift(by)))
    }
    // ---- Consertos ----
    /// O traço do corretor sai e o lugar é preenchido com o que há em volta.
    pub(super) fn mend(&mut self, trace: &Trace, id: u32) {
        let base = trace.base().clone();
        let spot = trace.covered();
        if let Some(px) = self.target(id) {
            *px = base;
        }
        if self.undo.last().is_some_and(|u| **u == self.doc) {
            self.undo.pop();
        }
        if let Some((area, cover)) = spot {
            self.patch(id, area, |i| if cover[i] > 0.05 { 255 } else { 0 });
        }
    }
    /// Preenche a seleção com o que há em volta dela.
    pub(super) fn fill_context(&mut self) {
        self.find_paint();
        self.try_art(|a| {
            let id = a.paintable()?;
            let sel = (a.arte.sel.clone()).context("Selecione o que deve sumir da imagem")?;
            let l = a.art_now().get(id).context("Escolha uma camada")?.clone();
            let area = sel
                .extent()
                .context("Seleção vazia")?
                .shift(l.offset.map(|v| -v));
            let at = |i: usize| {
                let (x, y) = (i as i32 % area.w() + area.x0, i as i32 / area.w() + area.y0);
                sel.at(x + l.offset[0], y + l.offset[1])
            };
            a.patch(id, area, at);
            Ok(())
        });
    }
    /// `hole` diz quanto cada ponto de `area`, contada na camada, deve ser refeito.
    fn patch(&mut self, id: u32, area: Area, hole: impl Fn(usize) -> u8) {
        let Some(px) = self.target(id).cloned() else {
            return;
        };
        let room = px.extent().map_or(area, |e| e.union(area));
        let mut whole = vec![0; room.len()];
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                whole[room.index(x, y)] = hole(area.index(x, y));
            }
        }
        let on_mask = self.arte.on_mask;
        let tab = self.tab_token.clone();
        self.run(|a| {
            a.work("Consertando", move || {
                let done = heal::fill(&px, &whole, room);
                Ok(Box::new(move |a: &mut App| {
                    let new = done.context("Não há de onde copiar em volta deste ponto")?;
                    // A camada pode ter mudado enquanto a conta corria.
                    let same = Arc::ptr_eq(&tab, &a.tab_token)
                        && a.arte.on_mask == on_mask
                        && a.doc.art.as_ref().is_some_and(|x| x.get(id).is_some())
                        && a.target(id).is_some_and(|now| *now == px);
                    if !same {
                        a.message = "A camada mudou antes do conserto ficar pronto".into();
                        return Ok(());
                    }
                    a.checkpoint();
                    if let Some(p) = a.target(id) {
                        *p = new;
                    }
                    a.message = "Consertado".into();
                    Ok(())
                }))
            })
        });
    }
    // ---- Formas e texto ----
    /// Contorno da forma escolhida, em pontos da prancheta.
    fn outline(&self, a: [f32; 2], b: [f32; 2]) -> Vec<[f32; 2]> {
        let (cx, cy) = ((a[0] + b[0]) / 2., (a[1] + b[1]) / 2.);
        let (rx, ry) = ((a[0] - b[0]).abs() / 2., (a[1] - b[1]).abs() / 2.);
        let star = self.arte.form == 5;
        let n = self.arte.sides.max(3) * if star { 2 } else { 1 };
        (0..n)
            .map(|i| {
                let turn =
                    i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let k = if star && i % 2 == 1 { 0.45 } else { 1. };
                [cx + rx * turn.cos() * k, cy + ry * turn.sin() * k]
            })
            .collect()
    }
    pub(super) fn drop_shape(&mut self, a: [f32; 2], b: [f32; 2], canvas: [i32; 2]) -> Result<()> {
        if (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) < 2. {
            return Ok(());
        }
        self.arte.keep_color();
        let form = self.arte.form;
        if self.arte.as_object {
            let mm = 25.4 / f64::from(self.art_now().dpi);
            let to = |p: [f32; 2]| p.map(|v| f64::from(v) * mm);
            let (p, q) = (to(a), to(b));
            let area = Bounds {
                min: [p[0].min(q[0]), p[1].min(q[1])],
                max: [p[0].max(q[0]), p[1].max(q[1])],
            };
            let ink = self.arte.ink;
            let color = [ink[0], ink[1], ink[2]];
            let mut s = match form {
                0 => Shape::new(FORMS[0], vec![area.rect()], color),
                1 => {
                    Shape::from_curves(FORMS[1], vec![crate::canvas::arc(area, -90., 360.)], color)
                }
                2 => Shape::new(FORMS[2], vec![vec![p, q]], color),
                3 => {
                    let r = f64::from(self.arte.line) * mm;
                    let c = crate::canvas::rounded(area, r);
                    Shape::from_curves(FORMS[3], vec![c], color)
                }
                _ => {
                    let mut ring: Vec<Pt> = self.outline(a, b).into_iter().map(to).collect();
                    ring.push(ring[0]);
                    Shape::new(FORMS[form], vec![ring], color)
                }
            };
            s.fill = form != 2;
            if form == 2 {
                s.appearance.width = self.arte.line * mm as f32;
            }
            s.appearance.opacity = (u16::from(ink[3]) * 100 / 255) as u8;
            self.add_object(s);
            return Ok(());
        }
        let new = match form {
            0 => Selection::rect(canvas, a, b),
            1 => Selection::ellipse(canvas, a, b),
            2 => Selection::line(canvas, a, b, self.arte.line),
            3 => {
                let r = self.arte.line;
                let area = Bounds {
                    min: [0, 1].map(|k| f64::from(a[k].min(b[k]))),
                    max: [0, 1].map(|k| f64::from(a[k].max(b[k]))),
                };
                let s = Shape::from_curves(
                    "",
                    vec![crate::canvas::rounded(area, f64::from(r))],
                    [0; 3],
                );
                let ring: Vec<_> = (s.paths.iter().flatten())
                    .map(|p| p.map(|v| v as f32))
                    .collect();
                Selection::lasso(canvas, &ring)
            }
            _ => Selection::lasso(canvas, &self.outline(a, b)),
        };
        let sel = match self.arte.sel.as_deref() {
            Some(old) => Selection::combine(Some(old), new, Mode::Cross),
            None => new,
        };
        if !sel.is_empty() {
            let ink = self.arte.ink;
            self.cover_with(Some(&sel), |_, _| ink);
        }
        Ok(())
    }
    /// Uma peça do Desenhar entra como camada, com os traços dela.
    pub(super) fn add_object(&mut self, mut s: Shape) -> u32 {
        let mut l = Layer::new(0, &s.name);
        l.opacity = std::mem::replace(&mut s.appearance.opacity, 100);
        s.layer = self.layer;
        l.object = Some(Arc::new(vec![s]));
        let id = self.add_layer(l);
        self.art_mut().redraw_objects();
        id
    }
    /// Texto da camada em uso, quando ela é um.
    fn active_text(&mut self) -> Option<(u32, Shape)> {
        let art = self.art_now();
        let l = art.get(art.active)?;
        match &l.object.as_deref()?[..] {
            [one] if one.text.is_some() => Some((l.id, one.clone())),
            _ => None,
        }
    }
    pub(super) fn click_text(&mut self, at: [f32; 2]) -> Result<()> {
        // Clicar em um texto pronto passa a editar ele.
        let art = self.art_now();
        let hit = art.layers.iter().rev().find(|l| {
            let text = l
                .object
                .as_ref()
                .is_some_and(|o| o.len() == 1 && o[0].text.is_some());
            text && !art.is_hidden(l.id)
                && (art.extent(l.id)).is_some_and(|e| e.grow(4).has(at[0] as i32, at[1] as i32))
        });
        if let Some(id) = hit.map(|l| l.id) {
            self.use_layer(id);
            return Ok(());
        }
        let ink = self.arte.ink;
        if self.text.trim().is_empty() {
            self.text = "Texto".into();
        }
        let mut s = self.styled_text(&self.text, [ink[0], ink[1], ink[2]])?;
        let mm = 25.4 / f64::from(art.dpi);
        let b = s.bbox();
        s.translate([
            f64::from(at[0]) * mm - b.min[0],
            f64::from(at[1]) * mm - b.min[1],
        ]);
        s.fill = true;
        s.action = Action::Print;
        self.add_object(s);
        self.message = "Escreva o texto na faixa de cima".into();
        Ok(())
    }
    pub(super) fn text_options(&mut self, ui: &mut Ui) {
        let now = self.active_text();
        let key = now.as_ref().map(|(id, s)| (*id, s.text.clone()));
        let seen = ui.id().with("texto em edição");
        let was: Option<u32> = ui.data(|d| d.get_temp(seen));
        if let Some((id, Some(text))) = &key
            && was != Some(*id)
        {
            self.load_lettering(text);
        }
        match &key {
            Some((id, _)) => ui.data_mut(|d| d.insert_temp(seen, *id)),
            None => ui.data_mut(|d| d.remove::<u32>(seen)),
        }
        let before = (
            self.text.clone(),
            self.font.clone(),
            self.pt,
            self.text_style.clone(),
        );
        let field = egui::TextEdit::singleline(&mut self.text)
            .desired_width(200.)
            .hint_text("Escreva aqui");
        ui.add(field);
        ui.menu_button("Linhas", |ui| {
            let field = egui::TextEdit::multiline(&mut self.text)
                .desired_rows(5)
                .desired_width(280.)
                .hint_text("Escreva aqui");
            ui.add(field);
        })
        .response
        .on_hover_text("Escrever em mais de uma linha");
        let mut names: Vec<String> = (self.fonts.fontdb.faces())
            .filter_map(|f| f.families.first())
            .map(|f| f.0.clone())
            .collect();
        names.sort();
        names.dedup();
        egui::ComboBox::from_id_salt("letra")
            .selected_text(self.font.clone())
            .width(150.)
            .height(320.)
            .show_ui(ui, |ui| {
                let filter = ui.id().with("filtro");
                let mut text: String = ui.data(|d| d.get_temp(filter)).unwrap_or_default();
                ui.add(egui::TextEdit::singleline(&mut text).hint_text("Pesquisar"));
                let low = text.to_lowercase();
                ui.data_mut(|d| d.insert_temp(filter, text));
                for name in names.iter().filter(|n| n.to_lowercase().contains(&low)) {
                    if ui.selectable_label(self.font == *name, name).clicked() {
                        self.font.clone_from(name);
                        ui.close_menu();
                    }
                }
            });
        let mut pt = self.pt as f32;
        if super::tools::field(ui, "Corpo", &mut pt, 4. ..=2000., "pt", 0.5) {
            self.pt = f64::from(pt);
        }
        let s = &mut self.text_style;
        for (v, mark, tip) in [
            (&mut s.bold, "N", "Negrito"),
            (&mut s.italic, "I", "Itálico"),
            (&mut s.underline, "S", "Sublinhado"),
        ] {
            let b = egui::Button::new(mark)
                .selected(*v)
                .min_size(vec2(26., 24.));
            if ui.add(b).on_hover_text(tip).clicked() {
                *v = !*v;
            }
        }
        let sides = ["À esquerda", "No centro", "À direita", "Justificado"];
        egui::ComboBox::from_id_salt("alinhamento do texto")
            .selected_text(sides[s.alignment.min(3)])
            .width(110.)
            .show_ui(ui, |ui| {
                for (i, name) in sides.into_iter().enumerate() {
                    ui.selectable_value(&mut s.alignment, i, name);
                }
            });
        let Some((id, old)) = now else {
            ui.label("Clique na prancheta para escrever");
            return;
        };
        let ink = self.arte.ink;
        let color = [ink[0], ink[1], ink[2]];
        let after = (
            self.text.clone(),
            self.font.clone(),
            self.pt,
            self.text_style.clone(),
        );
        let paint = ui
            .button("Usar a cor da frente")
            .on_hover_text("Pinta este texto com a cor escolhida")
            .clicked();
        if (before != after || paint) && was == Some(id) && !self.text.trim().is_empty() {
            self.try_art(|a| {
                let mut s = old.clone();
                if paint {
                    s.color = color;
                }
                a.update_text(&mut s)?;
                a.look(id, |l| {
                    l.name = s.name.clone();
                    l.object = Some(Arc::new(vec![s]));
                    l.pixels = Pixels::default();
                });
                a.art_mut().redraw_objects();
                Ok(())
            });
        }
    }
    // ---- Prancheta ----
    pub(super) fn crop_options(&mut self, ui: &mut Ui) {
        let Some(c) = &mut self.arte.crop else {
            ui.label("Arraste sobre o que deve ficar");
            if self.arte.sel.is_some() && ui.button("Pela seleção").clicked() {
                self.crop_to_selection();
            }
            return;
        };
        let (mut w, mut h) = (c[2] - c[0], c[3] - c[1]);
        if field(ui, "Largura", &mut w, 1. ..=20_000., "px", 1.) {
            c[2] = c[0] + w.round();
        }
        if field(ui, "Altura", &mut h, 1. ..=20_000., "px", 1.) {
            c[3] = c[1] + h.round();
        }
        ui.menu_button("Proporção", |ui| {
            for (name, k) in [
                ("Quadrado", 1.),
                ("4 por 3", 4. / 3.),
                ("3 por 2", 1.5),
                ("16 por 9", 16. / 9.),
                ("10 por 15 cm", 10. / 15.),
                ("A4 em pé", 210. / 297.),
            ] {
                if ui.button(name).clicked() {
                    c[3] = c[1] + (w / k).round();
                    ui.close_menu();
                }
            }
        });
        if ui.button("Recortar").on_hover_text("Enter").clicked() {
            self.apply_crop();
        }
        if ui.button("Cancelar").on_hover_text("Esc").clicked() {
            self.arte.crop = None;
        }
    }
    fn crop_to_selection(&mut self) {
        if let Some(e) = self.arte.sel.as_ref().and_then(|s| s.extent()) {
            self.arte.crop = Some([e.x0, e.y0, e.x1, e.y1].map(|v| v as f32));
            self.use_tool(Tool::Crop);
        }
    }
    /// A prancheta passa a ter só o quadro. As camadas continuam inteiras fora dele.
    pub(super) fn apply_crop(&mut self) {
        let Some(c) = self.arte.crop.take() else {
            return;
        };
        let [x0, y0, x1, y1] = c.map(|v| v.round() as i32);
        self.try_art(|a| {
            let art = a.art_now();
            let mm = 25.4 / f64::from(art.dpi);
            let size = [x1 - x0, y1 - y0].map(|v| f64::from(v) * mm);
            ensure!(
                size.iter().all(|v| (1. ..=10_000.).contains(v)),
                "Recorte pequeno ou grande demais"
            );
            a.checkpoint();
            let tops: Vec<u32> = art.children(0).map(|l| l.id).collect();
            let x = a.art_mut();
            for id in tops {
                x.shift(id, [-x0, -y0]);
            }
            for (axis, list) in a.doc.guides.lines.iter_mut().enumerate() {
                let by = f64::from([x0, y0][axis]) * mm;
                list.iter_mut().for_each(|v| *v -= by);
                list.retain(|v| (0. ..=size[axis]).contains(v));
            }
            a.doc.size = size;
            a.arte.set_selection(None);
            a.fit();
            Ok(())
        });
    }
    /// Gira ou vira a folha inteira.
    fn turn_page(&mut self, scale: Pt, angle: f64) {
        self.finish_turn(true);
        let art = self.art_now();
        let [w, h] = art.canvas(self.doc.size);
        let ids: Vec<u32> = (art.layers.iter())
            .filter(|l| !l.group && !l.pixels.is_empty())
            .map(|l| l.id)
            .collect();
        self.checkpoint();
        let mut t = super::turn::Turn::new(art, ids, Area::new(0, 0, w, h));
        (t.scale, t.angle) = (scale, angle);
        if angle.abs() == 90. {
            t.center = [f64::from(h) / 2., f64::from(w) / 2.];
            self.doc.size.reverse();
        }
        self.doc.art = Some(Arc::new(t.draw()));
        self.arte.set_selection(None);
        self.fit();
    }
    pub(super) fn image_menu(&mut self, ui: &mut Ui) {
        super::tools::menu(ui, "Imagem", |ui| {
            ui.set_min_width(240.);
            let hit = |ui: &mut Ui, name: &str, on: bool| {
                let yes = ui.add_enabled(on, egui::Button::new(name)).clicked();
                if yes {
                    ui.close_menu();
                }
                yes
            };
            let some = self.arte.sel.is_some();
            if hit(ui, "Recortar pela seleção", some) {
                self.crop_to_selection();
                self.apply_crop();
            }
            if hit(ui, "Aparar o que está vazio", true) {
                let art = self.art_now();
                let all = (art.children(0).filter(|l| !l.hidden))
                    .filter_map(|l| art.reach(l.id))
                    .reduce(Area::union);
                match all {
                    Some(e) => {
                        self.arte.crop = Some([e.x0, e.y0, e.x1, e.y1].map(|v| v as f32));
                        self.apply_crop();
                    }
                    None => self.message = "Não há pintura para aparar em volta".into(),
                }
            }
            ui.separator();
            for (name, scale, angle) in [
                ("Girar a folha 90° à direita", [1., 1.], 90.),
                ("Girar a folha 90° à esquerda", [1., 1.], -90.),
                ("Girar a folha 180°", [1., 1.], 180.),
                ("Virar a folha na horizontal", [-1., 1.], 0.),
                ("Virar a folha na vertical", [1., -1.], 0.),
            ] {
                if hit(ui, name, true) {
                    self.turn_page(scale, angle);
                }
            }
            ui.separator();
            if hit(ui, "Preencher pelo contexto", some) {
                self.fill_context();
            }
            if hit(ui, "Juntar tudo em uma cópia", true) {
                self.stamp_all();
            }
            if hit(ui, "Juntar todas as camadas", true) {
                self.merge_all();
            }
            ui.separator();
            if hit(ui, "Exportar em camadas (PSD)…", true) {
                self.run(|a| a.save_layered("psd"));
            }
            if hit(ui, "Exportar em camadas (ORA)…", true) {
                self.run(|a| a.save_layered("ora"));
            }
        });
    }
    /// Uma camada nova em cima com tudo o que aparece.
    fn stamp_all(&mut self) {
        let art = self.art_now();
        let [w, h] = art.canvas(self.doc.size);
        let all = Area::new(0, 0, w, h);
        let mut l = Layer::new(0, "Tudo junto");
        l.pixels = Pixels::from_rgba(&compose::render(&art, all), all);
        if l.pixels.is_empty() {
            self.message = "Não há nada à vista para juntar".into();
            return;
        }
        self.edit_art(|a| {
            l.id = a.next_id();
            a.active = l.id;
            a.layers.push(l);
        });
        self.arte.picks.clear();
    }
    fn merge_all(&mut self) {
        let canvas = self.canvas_size();
        self.edit_art(|a| {
            let gone: Vec<u32> = (a.children(0).filter(|l| l.hidden)).map(|l| l.id).collect();
            gone.into_iter().for_each(|id| a.remove(id));
            let ids: Vec<u32> = a.children(0).map(|l| l.id).collect();
            a.flatten(&ids, canvas);
            if a.layers.is_empty() {
                *a = Art::new(a.dpi);
            }
        });
        self.arte.picks.clear();
        self.arte.on_mask = false;
    }
    // ---- Camadas ----
    pub(super) fn layer_menu_button(&mut self, ui: &mut Ui) {
        super::tools::menu(ui, "Camada", |ui| {
            ui.set_min_width(240.);
            let hit = |ui: &mut Ui, name: &str, on: bool| {
                let yes = ui.add_enabled(on, egui::Button::new(name)).clicked();
                if yes {
                    ui.close_menu();
                }
                yes
            };
            ui.menu_button("Nova", |ui| {
                if hit(ui, "Camada vazia", true) {
                    self.new_layer();
                }
                if hit(ui, "De cor", true) {
                    self.fill_layer("Cor", None);
                }
                if hit(ui, "De degradê", true) {
                    let mut e = Effect::new(Kind::Gradient);
                    e.colors = [self.arte.ink, self.arte.back];
                    self.fill_layer("Degradê", Some(e));
                }
                if hit(ui, "De estampa", true) {
                    let mut e = Effect::new(Kind::Pattern);
                    e.colors = [self.arte.ink, self.arte.back];
                    self.fill_layer("Estampa", Some(e));
                }
            });
            ui.menu_button("Alinhar à folha", |ui| {
                for (name, x, y) in [
                    ("À esquerda", Some(0.), None),
                    ("No centro", Some(0.5), None),
                    ("À direita", Some(1.), None),
                    ("Em cima", None, Some(0.)),
                    ("No meio", None, Some(0.5)),
                    ("Embaixo", None, Some(1.)),
                    ("Bem no centro", Some(0.5), Some(0.5)),
                ] {
                    if hit(ui, name, true) {
                        self.align_layers(x, y);
                    }
                }
            });
            ui.separator();
            if hit(ui, "Copiar a aparência", true) {
                let art = self.art_now();
                if let Some(l) = art.get(art.active) {
                    self.arte.style = Some(Style {
                        effects: l.effects.clone(),
                        blend: l.blend,
                        opacity: l.opacity,
                        fill: l.fill,
                    });
                }
            }
            if hit(ui, "Colar a aparência", self.arte.style.is_some()) {
                self.paste_style();
            }
            ui.separator();
            self.turn_rows(ui);
        });
    }
    /// Camada que cobre a folha, ou só a seleção.
    fn fill_layer(&mut self, name: &str, effect: Option<Effect>) {
        let canvas = self.canvas_size();
        let sel = self.arte.sel.clone();
        let ink = self.arte.ink;
        let mut l = Layer::new(0, name);
        fill::cover(
            &mut l.pixels,
            [0; 2],
            canvas,
            sel.as_deref(),
            false,
            |_, _| if effect.is_some() { [255; 4] } else { ink },
        );
        l.effects.extend(effect);
        self.add_layer(l);
    }
    fn paste_style(&mut self) {
        let Some(style) = self.arte.style.clone() else {
            return;
        };
        let ids = self.chosen_layers();
        self.try_art(|a| {
            for &id in &ids {
                a.painted(id)?;
            }
            a.edit_art(|x| {
                for id in ids {
                    if let Some(l) = x.get_mut(id) {
                        l.effects.clone_from(&style.effects);
                        (l.opacity, l.fill) = (style.opacity, style.fill);
                        if l.group == (style.blend == Blend::Through) || !l.group {
                            l.blend = match style.blend {
                                Blend::Through if !l.group => Blend::Normal,
                                b => b,
                            };
                        }
                    }
                }
            });
            Ok(())
        });
    }
    fn align_layers(&mut self, x: Option<f64>, y: Option<f64>) {
        let ids = self.chosen_layers();
        let [w, h] = self.canvas_size();
        self.try_art(|a| {
            let art = a.art_now();
            ensure!(
                !ids.iter().any(|&i| art.is_locked(i)),
                "A camada está travada"
            );
            let e = (ids.iter().filter_map(|&i| art.extent(i)))
                .reduce(Area::union)
                .context("A camada está vazia")?;
            let to = |k: Option<f64>, all: i32, low: i32, size: i32| {
                k.map_or(0, |k| (f64::from(all - size) * k).round() as i32 - low)
            };
            let by = [to(x, w, e.x0, e.w()), to(y, h, e.y0, e.h())];
            a.edit_art(|z| {
                for &i in &ids {
                    if !ids.iter().any(|&o| o != i && art.inside(i, o)) {
                        z.shift(i, by);
                    }
                }
            });
            Ok(())
        });
    }
    pub(super) fn view_options(&mut self, ui: &mut Ui) {
        ui.menu_button("Ver", |ui| {
            ui.set_min_width(220.);
            ui.check(&mut self.arte.history, "Histórico");
            ui.check(&mut self.arte.histogram.open, "Histograma");
            ui.check(&mut self.arte.papers, "Papel no lugar do xadrez");
            ui.check(&mut self.arte.guides, "Guias do Desenhar");
            ui.check(&mut self.settings.layers_loose, "Camadas em janela solta");
            ui.separator();
            if ui.button("Enquadrar a folha").clicked() {
                self.fit();
                ui.close_menu();
            }
            if ui.button("Um ponto da imagem por ponto da tela").clicked() {
                self.one_to_one(ui.ctx());
                ui.close_menu();
            }
        });
    }
    fn one_to_one(&mut self, ctx: &egui::Context) {
        let [w, h] = self.canvas_size();
        let r = self.arte.room;
        let fit = ((r.x - 48.) / w as f32).min((r.y - 48.) / h as f32);
        self.zoom = (1. / ctx.pixels_per_point() / fit.max(0.001)).clamp(0.05, 64.);
    }
    // ---- Seleção ----
    /// Procura a figura principal com a rede do Remover fundo.
    pub(super) fn select_subject(&mut self) {
        let canvas = self.canvas_size();
        let mut img = self.seen(canvas);
        // A rede espera uma foto sobre papel branco.
        for p in img.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]);
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * a + 255 * (255 - a)) / 255) as u8;
            }
            p[3] = 255;
        }
        let tab = self.tab_token.clone();
        self.run(|a| {
            a.work("Procurando a figura", move || {
                let size = canvas.map(|v| v as u32);
                let img =
                    image::RgbaImage::from_raw(size[0], size[1], img).context("Imagem vazia")?;
                let map = crate::background::subject(&img);
                Ok(Box::new(move |a: &mut App| {
                    let map = map.context("Não achei uma figura clara nesta imagem")?;
                    if Arc::ptr_eq(&tab, &a.tab_token) && a.arte.open && a.canvas_size() == canvas {
                        let px = (map.into_iter())
                            .map(|v| (((v - 0.5) * 3. + 0.5).clamp(0., 1.) * 255.) as u8)
                            .collect();
                        a.arte.set_selection(Some(Selection { size: canvas, px }));
                        a.message = "Figura selecionada. Ajuste com o Pincel de seleção".into();
                    }
                    Ok(())
                }))
            })
        });
    }
    /// Pinta uma linha em volta da seleção.
    pub(super) fn stroke_selection(&mut self, wide: f32) {
        if let Some(s) = &self.arte.sel {
            let mut s = (**s).clone();
            s.frame(wide);
            let ink = self.arte.ink;
            self.cover_with(Some(&s), |_, _| ink);
        }
    }
    /// Contorno da seleção como peça de corte no Desenhar.
    pub(super) fn selection_to_cut(&mut self) {
        self.try_art(|a| {
            let sel = a.arte.sel.clone().context("Selecione uma área")?;
            let mm = 25.4 / f64::from(a.art_now().dpi);
            let img = image::RgbaImage::from_raw(
                sel.size[0] as u32,
                sel.size[1] as u32,
                sel.px.iter().flat_map(|v| [0, 0, 0, *v]).collect(),
            )
            .context("Seleção vazia")?;
            let mut s = crate::images::selection_outline(&img, mm)?;
            s.name = "Contorno da seleção".into();
            s.action = Action::Cut;
            ensure!(bounds([&s]).is_some(), "Seleção vazia");
            a.add_object(s);
            a.message = "O contorno está nas camadas e vai para a máquina como corte".into();
            Ok(())
        });
    }
}
