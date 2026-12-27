// SPDX-License-Identifier: GPL-3.0-or-later
//! Filtros e ajustes com prévia: a conta roda fora da tela e a camada mostra o resultado
//! enquanto a janela está aberta. Cancelar devolve a pintura como era.
use super::effects::{self, Class, Effect, Kind, SPECS};
use super::pixels::{Area, Pixels};
use super::select::Selection;
use super::whole::{self, Family, OPS, Op};
use super::{Art, Layer, compose};
use crate::App;
use crate::shell::edit_sections::{amount, push, share};
use crate::theme::{self, t};
use crate::ui::{Check, note};
use anyhow::{Context, ensure};
use eframe::egui::{self, Color32, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use std::{sync::Arc, thread::JoinHandle};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum What {
    Effect(Kind),
    Op(Op),
}
impl What {
    fn name(self) -> &'static str {
        match self {
            Self::Effect(k) => effects::spec(k).name,
            Self::Op(o) => whole::spec(o).name,
        }
    }
    fn plain(self) -> bool {
        match self {
            Self::Effect(k) => effects::spec(k).params.is_empty() && k != Kind::Curves,
            Self::Op(o) => whole::spec(o).params.is_empty(),
        }
    }
}
/// Um filtro em prova.
pub(crate) struct Trial {
    what: What,
    id: u32,
    on_mask: bool,
    before: Arc<Art>,
    src: Pixels,
    offset: [i32; 2],
    page: Area,
    effect: Effect,
    v: Vec<f32>,
    colors: [[u8; 4]; 2],
    job: Option<JoinHandle<Pixels>>,
    /// Os valores mudaram depois que a conta começou.
    dirty: bool,
    show: bool,
}
/// Seleção por faixa de cor.
pub(crate) struct Range {
    pub color: [u8; 4],
    pub reach: f32,
}
struct Order {
    what: What,
    src: Pixels,
    offset: [i32; 2],
    page: Area,
    effect: Effect,
    v: Vec<f32>,
    colors: [[u8; 4]; 2],
    sel: Option<Arc<Selection>>,
}
impl Order {
    fn run(self) -> Pixels {
        let new = match self.what {
            What::Op(op) => whole::run(
                op,
                &self.v,
                &self.src,
                self.page,
                self.colors[0],
                self.colors[1],
            ),
            What::Effect(_) => {
                let mut l = Layer::new(1, "");
                l.pixels = self.src.clone();
                l.effects = vec![self.effect];
                let art = Art {
                    dpi: 100,
                    layers: vec![l],
                    active: 1,
                };
                match art.reach(1) {
                    Some(a) => Pixels::from_rgba(&compose::render(&art, a), a),
                    None => Pixels::default(),
                }
            }
        };
        match self.sel {
            Some(sel) => blend_in(&self.src, &new, self.offset, &sel),
            None => new,
        }
    }
}
/// O resultado só dentro da seleção, com a borda dela.
fn blend_in(old: &Pixels, new: &Pixels, offset: [i32; 2], sel: &Selection) -> Pixels {
    let mut out = old.clone();
    let Some(area) = sel.extent().map(|a| a.shift(offset.map(|v| -v))) else {
        return out;
    };
    out.edit(area, |x, y, row| {
        for (i, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = x + i as i32;
            let k = f32::from(sel.at(x + offset[0], y + offset[1])) / 255.;
            if k > 0. {
                *p = super::fill::between(*p, new.get(x, y), k);
            }
        }
    });
    out.trim();
    out
}
impl Trial {
    fn order(&self, sel: Option<Arc<Selection>>) -> Order {
        Order {
            what: self.what,
            src: self.src.clone(),
            offset: self.offset,
            page: self.page,
            effect: self.effect.clone(),
            v: self.v.clone(),
            colors: self.colors,
            sel,
        }
    }
}
/// Controles de um efeito: cores, curvas e números.
pub(super) fn effect_fields(ui: &mut Ui, e: &mut Effect) {
    let s = effects::spec(e.kind);
    if !s.colors.is_empty() {
        ui.horizontal(|ui| {
            for (name, c) in s.colors.iter().zip(&mut e.colors) {
                ui.label(*name);
                crate::shell::color_picker::button_rgba(ui, c, true);
            }
        });
    }
    if e.kind == Kind::Curves {
        curve_editor(ui, &mut e.curves);
    }
    param_fields(ui, s.params, &mut e.v);
}
fn param_fields(ui: &mut Ui, params: &[effects::Param], values: &mut [f32]) {
    for (p, v) in params.iter().zip(values) {
        if !p.list.is_empty() {
            let mut at = (v.round().max(0.) as usize).min(p.list.len() - 1);
            egui::ComboBox::from_id_salt(p.name)
                .selected_text(p.list[at])
                .width(ui.available_width() - 12.)
                .show_ui(ui, |ui| {
                    for (i, name) in p.list.iter().enumerate() {
                        ui.selectable_value(&mut at, i, *name);
                    }
                });
            *v = at as f32;
            continue;
        }
        let range = f64::from(p.min)..=f64::from(p.max);
        amount(ui, p.name, v, range, p.unit, usize::from(p.max <= 5.));
    }
}
/// Quadro das curvas: clique cria um ponto, arrastar move, botão direito tira.
fn curve_editor(ui: &mut Ui, curves: &mut Vec<Vec<[f32; 2]>>) {
    if curves.len() != 4 {
        *curves = vec![vec![[0., 0.], [1., 1.]]; 4];
    }
    let id = ui.id().with("canal da curva");
    let mut channel: usize = ui.data(|d| d.get_temp(id)).unwrap_or(0);
    ui.horizontal(|ui| {
        for (i, name) in ["Todas", "Vermelho", "Verde", "Azul"]
            .into_iter()
            .enumerate()
        {
            ui.selectable_value(&mut channel, i, name);
        }
    });
    ui.data_mut(|d| d.insert_temp(id, channel));
    let side = ui.available_width().min(260.);
    let (r, res) = ui.allocate_exact_size(vec2(side, side * 0.8), Sense::click_and_drag());
    crate::help::info(&res, || {
        egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, "Curva")
    });
    let c = t(ui);
    let p = ui.painter_at(r.expand(5.));
    p.rect(
        r,
        0.,
        c.elevado,
        Stroke::new(1_f32, c.borda),
        StrokeKind::Inside,
    );
    let thin = Stroke::new(1_f32, c.borda);
    for k in [0.25, 0.5, 0.75] {
        p.vline(r.left() + r.width() * k, r.y_range(), thin);
        p.hline(r.x_range(), r.top() + r.height() * k, thin);
    }
    let to = |q: [f32; 2]| pos2(r.left() + q[0] * r.width(), r.bottom() - q[1] * r.height());
    let from = |p: egui::Pos2| {
        [
            ((p.x - r.left()) / r.width()).clamp(0., 1.),
            ((r.bottom() - p.y) / r.height()).clamp(0., 1.),
        ]
    };
    let held = id.with("ponto");
    let list = &mut curves[channel];
    let near = |list: &[[f32; 2]], at: egui::Pos2| {
        (0..list.len())
            .min_by(|&a, &b| {
                to(list[a])
                    .distance(at)
                    .total_cmp(&to(list[b]).distance(at))
            })
            .filter(|&i| to(list[i]).distance(at) < 12.)
    };
    if let Some(at) = res.interact_pointer_pos() {
        if ui.input(|i| i.pointer.primary_pressed()) {
            let i = near(list, at).unwrap_or_else(|| {
                let q = from(at);
                let i = list.partition_point(|p| p[0] < q[0]);
                if list.len() < 16 {
                    list.insert(i, q);
                }
                i.min(list.len() - 1)
            });
            ui.data_mut(|d| d.insert_temp(held, i));
        }
        if ui.input(|i| i.pointer.primary_down())
            && let Some(i) = ui
                .data(|d| d.get_temp::<usize>(held))
                .filter(|&i| i < list.len())
        {
            let q = from(at);
            // Um ponto nunca passa por cima do vizinho.
            let low = i.checked_sub(1).map_or(0., |j| list[j][0] + 0.004);
            let high = list.get(i + 1).map_or(1., |n| n[0] - 0.004);
            list[i] = [q[0].clamp(low.min(high), high.max(low)), q[1]];
        }
    }
    if res.secondary_clicked()
        && let Some(at) = ui.input(|i| i.pointer.latest_pos())
        && let Some(i) = near(list, at)
        && list.len() > 2
    {
        list.remove(i);
    }
    let ink = [
        c.tinta,
        Color32::from_rgb(220, 50, 50),
        Color32::from_rgb(40, 160, 70),
        Color32::from_rgb(60, 110, 230),
    ];
    let line: Vec<_> = (effects::curve(list).iter().enumerate())
        .map(|(i, v)| to([i as f32 / 255., *v]))
        .collect();
    p.add(Shape::line(line, Stroke::new(2_f32, ink[channel])));
    for q in list.iter() {
        p.circle(to(*q), 4.5, c.painel, Stroke::new(2_f32, ink[channel]));
    }
    note(ui, "Clique cria um ponto. O botão direito tira.");
    if ui.button("Curva reta").clicked() {
        *list = vec![[0., 0.], [1., 1.]];
    }
}
impl App {
    pub(super) fn start_trial(&mut self, what: What) {
        self.finish_turn(true);
        self.cancel_trial();
        if what != What::Op(Op::Clouds) {
            self.find_paint();
        }
        self.try_art(|a| {
            let id = a.paintable()?;
            let on_mask = a.arte.on_mask;
            let before = a.art_now();
            let l = before.get(id).context("Escolha uma camada")?;
            let src = match &l.mask {
                Some(m) if on_mask => m.pixels.clone(),
                _ => l.pixels.clone(),
            };
            ensure!(
                !src.is_empty() || what == What::Op(Op::Clouds),
                "A camada “{}” está vazia",
                l.name
            );
            let offset = l.offset;
            let [w, h] = before.canvas(a.doc.size);
            let kind = match what {
                What::Effect(k) => k,
                What::Op(_) => Kind::Blur,
            };
            let v = match what {
                What::Op(o) => whole::spec(o).params.iter().map(|p| p.start).collect(),
                What::Effect(_) => vec![],
            };
            a.arte.last_filter = Some(what);
            a.arte.trial = Some(Trial {
                what,
                id,
                on_mask,
                before,
                src,
                offset,
                page: Area::new(0, 0, w, h).shift(offset.map(|v| -v)),
                effect: Effect::new(kind),
                v,
                colors: [a.arte.ink, a.arte.back],
                job: None,
                dirty: true,
                show: true,
            });
            // Sem nada para regular, a conta já vale.
            if what.plain() {
                a.finish_trial();
            }
            Ok(())
        });
    }
    fn put_trial(&mut self, px: Pixels, id: u32, on_mask: bool) {
        let was = std::mem::replace(&mut self.arte.on_mask, on_mask);
        if let Some(p) = self.target(id) {
            *p = px;
        }
        self.arte.on_mask = was;
    }
    pub(super) fn cancel_trial(&mut self) {
        if let Some(t) = self.arte.trial.take() {
            let active = self.art_now().active;
            let mut art = (*t.before).clone();
            art.active = active;
            self.doc.art = Some(Arc::new(art));
        }
    }
    pub(super) fn finish_trial(&mut self) {
        let Some(mut t) = self.arte.trial.take() else {
            return;
        };
        let done = match t.job.take() {
            Some(j) if !t.dirty => j.join().ok(),
            _ if t.dirty || !t.show => None,
            // A camada já mostra o resultado.
            _ => self.target(t.id).cloned(),
        };
        let done = done.unwrap_or_else(|| t.order(self.arte.sel.clone()).run());
        self.doc.art = Some(t.before.clone());
        self.checkpoint();
        self.put_trial(done, t.id, t.on_mask);
        self.message = format!("{} aplicado", t.what.name());
    }
    /// Troca o filtro por um efeito preso à camada, que pode ser mudado depois.
    fn keep_trial(&mut self) {
        let Some(t) = &self.arte.trial else {
            return;
        };
        let (id, e) = (t.id, t.effect.clone());
        self.cancel_trial();
        self.look(id, |l| l.effects.push(e));
    }
    pub(super) fn trial_window(&mut self, ctx: &egui::Context) {
        self.range_window(ctx);
        let sel = self.arte.sel.clone();
        let Some(mut t) = self.arte.trial.take() else {
            return;
        };
        // A camada pode ter sumido por um desfazer vindo de fora.
        if self.art_now().get(t.id).is_none() {
            return;
        }
        if t.job.as_ref().is_some_and(|j| j.is_finished())
            && let Some(done) = t.job.take().and_then(|j| j.join().ok())
            && t.show
        {
            self.put_trial(done, t.id, t.on_mask);
        }
        let mut end = None;
        // Fechar no X mantém o resultado. Cancelar volta atrás.
        let mut stay = true;
        let screen = ctx.screen_rect();
        egui::Window::new(t.what.name())
            .id(egui::Id::new("filtro em prova"))
            .collapsible(false)
            .resizable(false)
            .default_pos(pos2(screen.right() - 620., 150.))
            .default_width(280.)
            .open(&mut stay)
            .show(ctx, |ui| {
                crate::shell::chrome(ui);
                ui.set_width(280.);
                let tall = (screen.height() - 330.).max(120.);
                egui::ScrollArea::vertical()
                    .max_height(tall)
                    .show(ui, |ui| {
                        let was = (t.effect.clone(), t.v.clone());
                        match t.what {
                            What::Effect(_) => effect_fields(ui, &mut t.effect),
                            What::Op(o) => param_fields(ui, whole::spec(o).params, &mut t.v),
                        }
                        t.dirty |= was != (t.effect.clone(), t.v.clone());
                        theme::follow_focus(ui);
                    });
                ui.horizontal(|ui| {
                    if ui.check(&mut t.show, "Prévia").changed() {
                        t.dirty = true;
                    }
                    if t.job.is_some() {
                        ui.add(egui::Spinner::new().size(14.));
                    }
                });
                ui.horizontal(|ui| {
                    let live = matches!(t.what, What::Effect(_)) && !t.on_mask;
                    let size = share(ui, if live { 2 } else { 1 }, 30.);
                    if push(ui, "Cancelar", true, size).clicked() {
                        end = Some(1);
                    }
                    if live
                        && push(ui, "Deixar como efeito", true, size)
                            .on_hover_text("Fica preso à camada e pode ser mudado depois")
                            .clicked()
                    {
                        end = Some(2);
                    }
                });
            });
        if !stay {
            end = end.or(Some(0));
        }
        if t.dirty && t.job.is_none() {
            t.dirty = false;
            if t.show {
                let order = t.order(sel);
                let ctx = ctx.clone();
                t.job = Some(std::thread::spawn(move || {
                    let out = order.run();
                    ctx.request_repaint();
                    out
                }));
            } else {
                self.put_trial(t.src.clone(), t.id, t.on_mask);
            }
        }
        self.arte.trial = Some(t);
        match end {
            Some(0) => self.finish_trial(),
            Some(1) => self.cancel_trial(),
            Some(_) => self.keep_trial(),
            None => {}
        }
    }
    // ---- Menus ----
    pub(super) fn filter_menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        ui.menu_button("Filtros", |ui| {
            ui.set_min_width(220.);
            if let Some(w) = self.arte.last_filter {
                let again = egui::Button::new(format!("Repetir {}", w.name()));
                if ui
                    .add(again.shortcut_text(crate::keys::shown("Ctrl+F")))
                    .clicked()
                {
                    chosen = Some(w);
                }
                ui.separator();
            }
            let soft = [Kind::Blur, Kind::MotionBlur];
            let detail = [Kind::Sharpen, Kind::Median, Kind::HighPass, Kind::Noise];
            let art = [
                Kind::Oil,
                Kind::Sketch,
                Kind::Halftone,
                Kind::Dither,
                Kind::Mosaic,
                Kind::Edges,
                Kind::Emboss,
                Kind::Bloom,
                Kind::Vignette,
                Kind::Split,
            ];
            for (name, kinds, family) in [
                ("Desfoque", &soft[..], Some(Family::Blur)),
                ("Detalhe", &detail[..], None),
                ("Distorção", &[Kind::Wave][..], Some(Family::Distort)),
                ("Artístico", &art[..], Some(Family::Art)),
                ("Cor automática", &[][..], Some(Family::Color)),
            ] {
                super::tools::menu(ui, name, |ui| {
                    ui.set_min_width(200.);
                    for &k in kinds {
                        let s = effects::spec(k);
                        if ui.button(s.name).on_hover_text(s.hint).clicked() {
                            chosen = Some(What::Effect(k));
                        }
                    }
                    for s in OPS.iter().filter(|s| Some(s.family) == family) {
                        if ui.button(s.name).on_hover_text(s.hint).clicked() {
                            chosen = Some(What::Op(s.op));
                        }
                    }
                });
            }
            if chosen.is_some() {
                ui.close_menu();
            }
        });
        if let Some(w) = chosen {
            self.start_trial(w);
        }
    }
    /// Ajustes de cor: em uma camada própria, que muda o que está embaixo, ou na pintura.
    pub(super) fn adjust_menu(&mut self, ui: &mut Ui) {
        let mut layer = None;
        let mut paint = None;
        super::tools::menu(ui, "Ajustes", |ui| {
            ui.set_min_width(240.);
            note(ui, "Em uma camada nova, sem mexer na pintura");
            let tones = || {
                SPECS
                    .iter()
                    .filter(|s| effects::class(s.kind) == Class::Tone)
            };
            egui::ScrollArea::vertical()
                .max_height(430.)
                .show(ui, |ui| {
                    for s in tones() {
                        if ui.button(s.name).on_hover_text(s.hint).clicked() {
                            layer = Some(s.kind);
                        }
                    }
                });
            ui.separator();
            super::tools::menu(ui, "Direto na pintura", |ui| {
                ui.set_min_width(200.);
                for s in tones() {
                    if ui.button(s.name).on_hover_text(s.hint).clicked() {
                        paint = Some(s.kind);
                    }
                }
            });
            if layer.is_some() || paint.is_some() {
                ui.close_menu();
            }
        });
        if let Some(k) = layer {
            self.adjust_layer(k);
        }
        if let Some(k) = paint {
            self.start_trial(What::Effect(k));
        }
    }
    /// Todas as janelas soltas da aba, para a prova do Tab.
    #[cfg(test)]
    pub(crate) fn studio_windows(&mut self) {
        let mut l = Layer::new(0, "Pintura");
        l.pixels.fill(Area::new(10, 10, 90, 90), [200, 30, 40, 255]);
        self.add_layer(l);
        self.start_trial(What::Effect(Kind::Curves));
        self.arte.history = true;
        self.arte.histogram.open = true;
    }
    pub(super) fn adjust_layer(&mut self, kind: Kind) {
        let mut l = Layer::new(0, effects::spec(kind).name);
        l.adjust = true;
        l.effects.push(Effect::new(kind));
        // Com seleção, o ajuste vale só dentro dela.
        if let Some(sel) = self.arte.sel.clone() {
            let canvas = self.canvas_size();
            let mut pixels = Pixels::default();
            super::fill::cover(&mut pixels, [0; 2], canvas, Some(&sel), false, |_, _| {
                [0, 0, 0, 255]
            });
            l.mask = Some(super::Mask { pixels, on: true });
            self.arte.set_selection(None);
        }
        self.add_layer(l);
        self.arte.shown = 1;
        self.message = "O ajuste vale para tudo o que está embaixo. Prenda-o à camada de baixo para valer só nela".into();
    }
    /// Seleção por cor, com a amostra da cor da frente.
    fn range_window(&mut self, ctx: &egui::Context) {
        let Some(mut r) = self.arte.range.take() else {
            return;
        };
        let mut open = true;
        let mut again = false;
        egui::Window::new("Selecionar por cor")
            .collapsible(false)
            .resizable(false)
            .default_width(250.)
            .open(&mut open)
            .show(ctx, |ui| {
                crate::shell::chrome(ui);
                ui.set_width(250.);
                ui.horizontal(|ui| {
                    ui.label("Cor");
                    again |=
                        crate::shell::color_picker::button_rgba(ui, &mut r.color, true).changed();
                    if ui.button("Usar a cor da frente").clicked() {
                        r.color = self.arte.ink;
                        again = true;
                    }
                });
                again |= amount(ui, "Alcance", &mut r.reach, 1. ..=250., "", 0);
                note(ui, "O Conta-gotas troca a cor da frente.");
            });
        if again {
            self.color_range(&r);
        }
        if open {
            self.arte.range = Some(r);
        }
    }
    pub(super) fn color_range(&mut self, r: &Range) {
        let canvas = self.canvas_size();
        let img = self.seen(canvas);
        let sel = Selection::color_range(canvas, &img, r.color, r.reach);
        self.arte.set_selection(Some(sel));
    }
}
/// Fundo de uma linha escolhida, para as janelas pequenas desta aba.
pub(super) fn row_back(ui: &Ui, r: Rect, on: bool, hot: bool) {
    let c = t(ui);
    let fill = if on {
        c.tinta_ativa
    } else if hot {
        c.elevado
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, theme::RAIO - 3, fill);
}
