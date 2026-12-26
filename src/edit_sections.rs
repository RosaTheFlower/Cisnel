// SPDX-License-Identifier: GPL-3.0-or-later
//! Seções do inspetor: aparência, forma e repetição, com prévia antes de aplicar.
use super::*;
use crate::editing::{self, SketchFill};
use crate::icons::Icon;
use crate::motion;
use crate::object_ops::ObjectOp;
use crate::sketch_fx::{self, Edge};
use egui::emath::Numeric;
use egui::{Align2, FontId, Rect, Sense, StrokeKind, pos2};

const LINE: f32 = 46.;
const PT: f64 = 72. / 25.4;

/// Resultado ainda não aplicado, desenhado sobre a página.
#[derive(Default)]
pub(crate) struct Ghost {
    key: String,
    place: Option<(Panel, Option<&'static str>)>,
    source: Vec<Shape>,
    pub shapes: Vec<Shape>,
    error: Option<String>,
    yellow: bool,
}

pub(crate) struct State {
    transform: usize,
    replicate: usize,
    sketch: usize,
    /// `Some(true)` durante um deslocamento interno.
    offset: Option<bool>,
    round: bool,
    limit: f64,
    scale: Pt,
    shift: Pt,
    turn: f64,
    nudge: f64,
    lean: Pt,
    /// Replicar avançado: cópias, distância e direção em graus.
    copies: (f64, f64, f64),
    fill: SketchFill,
    step: f64,
    angle: f64,
    edge: Edge,
    look: sketch_fx::Look,
    dots: editing::Dots,
    text: usize,
    text_target: Option<(usize, Lettering)>,
    text_edited: bool,
    typing: bool,
    fonts: Vec<String>,
    samples: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    pick_line: bool,
    pick_groups: bool,
    pick_media: bool,
    ghost: Ghost,
    /// Raio, peças de origem e sangria já calculada.
    bleed: (Option<f64>, Vec<Shape>, Vec<Shape>),
}
impl Default for State {
    fn default() -> Self {
        Self {
            transform: 0,
            replicate: 0,
            sketch: 0,
            offset: None,
            round: true,
            limit: 1.,
            scale: [100.; 2],
            shift: [0.; 2],
            turn: 0.,
            nudge: 10.,
            lean: [0.; 2],
            copies: (3., 2., 0.),
            fill: SketchFill::None,
            step: 2.,
            angle: 0.,
            edge: Edge::None,
            look: Default::default(),
            dots: Default::default(),
            text: 0,
            text_target: None,
            text_edited: false,
            typing: false,
            fonts: vec![],
            samples: Default::default(),
            pick_line: true,
            pick_groups: true,
            pick_media: true,
            ghost: Default::default(),
            bleed: Default::default(),
        }
    }
}

fn number(v: f64, decimals: usize) -> String {
    let v = if v.abs() < 0.5 * 10f64.powi(-(decimals as i32)) {
        0.
    } else {
        v
    };
    let mut text = format!("{v:.decimals$}");
    // As casas além da segunda só aparecem quando dizem algo.
    while decimals > 2 && text.ends_with('0') && text.len() > text.find('.').unwrap_or(0) + 3 {
        text.pop();
    }
    text.replace('.', ",")
}

/// Campo com unidade entre os botões de menos e mais, encostado à direita de `row`.
pub(crate) struct Step<'a> {
    pub label: &'a str,
    pub range: std::ops::RangeInclusive<f64>,
    pub unit: &'a str,
    pub decimals: usize,
    /// Quanto cada clique em − ou + muda.
    pub step: f64,
    pub speed: f64,
    /// Muda enquanto a pessoa digita, e não só ao terminar.
    pub live: bool,
}
const FIELD: f32 = 24.;

/// Identidade pelo nome. Dois campos com o mesmo nome no painel não se confundem.
fn own_id(ui: &Ui, salt: impl std::hash::Hash) -> egui::Id {
    let id = ui.id().with(salt);
    let pass = ui.ctx().cumulative_pass_nr();
    let nth = ui.data_mut(|d| {
        let (last, count) = d.get_temp_mut_or(id.with("vez"), (pass, 0_u32));
        if *last != pass {
            (*last, *count) = (pass, 0);
        }
        *count += 1;
        *count
    });
    if nth == 1 { id } else { id.with(nth) }
}
impl Step<'_> {
    fn suffix(&self) -> String {
        match self.unit {
            "" | "°" => self.unit.into(),
            unit => format!(" {unit}"),
        }
    }
    /// Cabe o maior valor do intervalo, com a unidade.
    fn width(&self, ui: &Ui) -> f32 {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let wide = [self.range.start(), self.range.end()].map(|v| {
            let text = number(*v, self.decimals.min(2)) + &self.suffix();
            let galley = ui
                .painter()
                .layout_no_wrap(text, font.clone(), Color32::PLACEHOLDER);
            galley.size().x
        });
        2. * (FIELD + 2.) + (wide[0].max(wide[1]) + 12.).max(56.).ceil()
    }
    /// Devolve o campo, para quem precisa saber se ele está sendo arrastado.
    pub fn show(&self, ui: &mut Ui, area: Rect, value: &mut f64) -> egui::Response {
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let decimals = self.decimals;
        let y = area.center().y;
        let middle = Rect::from_min_max(
            pos2(area.left() + FIELD + 2., y - FIELD / 2.),
            pos2(area.right() - FIELD - 2., y + FIELD / 2.),
        );
        // Fora do fluxo da linha, para não empurrar o que vem depois.
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(middle));
        inner.spacing_mut().button_padding.x = 4.;
        let field = inner
            .put(
                middle,
                egui::DragValue::new(value)
                    .speed(self.speed)
                    .range(lo..=hi)
                    .clamp_existing_to_range(false)
                    .update_while_editing(self.live)
                    .suffix(self.suffix())
                    .custom_formatter(move |v, _| number(v, decimals))
                    .custom_parser(|t| t.trim().replace(',', ".").parse().ok()),
            )
            .on_hover_text(self.label);
        for (sign, icon, side, tip) in [
            (-1., Icon::Minus, area.left(), "Diminuir"),
            (1., Icon::Plus, area.right() - FIELD, "Aumentar"),
        ] {
            let r = Rect::from_min_size(pos2(side, y - FIELD / 2.), Vec2::splat(FIELD));
            let id = own_id(ui, (self.label, tip));
            let res = ui.interact(r, id, Sense::click());
            res.widget_info(|| {
                let name = format!("{tip} {}", self.label);
                egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name)
            });
            let c = t(ui);
            let ink = press_face(ui, &res, r, c.elevado, c.contorno);
            crate::icons::paint(ui.painter(), r.center(), 12., icon, ink);
            #[cfg(test)]
            crate::ui::marca(ui, &format!("{} {tip}", self.label), r);
            if res.clicked() {
                *value = (*value + sign * self.step).clamp(lo, hi);
                ui.ctx().request_repaint();
            }
        }
        #[cfg(test)]
        crate::ui::marca(ui, &format!("{} campo", self.label), middle);
        field
    }
}
/// Fundo de botão que reage ao ponteiro e ao clique. Devolve a cor do desenho.
fn press_face(ui: &Ui, res: &egui::Response, r: Rect, fill: Color32, edge: Color32) -> Color32 {
    let c = t(ui);
    let hot = motion::fade(ui.ctx(), res.id.with("ponteiro"), res.hovered());
    let down = motion::fade(
        ui.ctx(),
        res.id.with("aperto"),
        res.is_pointer_button_down_on(),
    );
    ui.painter().rect(
        r.shrink(down),
        theme::RAIO,
        fill.lerp_to_gamma(c.tinta_ativa, hot),
        Stroke::new(1_f32, edge.lerp_to_gamma(c.primaria, hot)),
        StrokeKind::Inside,
    );
    c.tinta
}
/// Nome de um controle, cortado com reticências quando falta espaço.
fn caption(ui: &Ui, area: Rect, text: &str) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.into(),
        FontId::proportional(12.5),
        t(ui).tinta,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(area.width());
    let galley = ui.painter().layout_job(job);
    let at = pos2(area.left(), area.center().y - galley.size().y / 2.);
    if galley.elided {
        ui.interact(area, own_id(ui, (text, "nome")), Sense::hover())
            .on_hover_text(text);
    }
    ui.painter().galley(at, galley, t(ui).tinta);
}
/// Nome à esquerda e campo à direita, em uma linha.
pub(crate) fn entry<T: Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    range: std::ops::RangeInclusive<f64>,
    unit: &str,
    decimals: usize,
) -> bool {
    let step = Step {
        label,
        unit,
        decimals,
        step: if decimals > 1 { 0.1 } else { 1. },
        speed: ((range.end() - range.start()) / 400.).min(0.2),
        range,
        live: true,
    };
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
    let field = Rect::from_min_max(pos2(row.right() - step.width(ui), row.top()), row.max);
    caption(
        ui,
        Rect::from_min_max(row.min, pos2(field.left() - 6., row.bottom())),
        label,
    );
    let mut now = value.to_f64();
    step.show(ui, field, &mut now);
    store(value, now, decimals)
}
/// Guarda o valor da tela. Devolve se ele mudou de verdade.
fn store<T: Numeric>(value: &mut T, now: f64, decimals: usize) -> bool {
    if now == value.to_f64() {
        return false;
    }
    let old = value.to_f64();
    *value = T::from_f64(if decimals == 0 { now.round() } else { now });
    value.to_f64() != old
}
/// Duas medidas na mesma linha, na unidade da pessoa. Devolve a que está sendo arrastada.
pub(crate) fn pair(
    ui: &mut Ui,
    unit: settings::Unit,
    labels: [(&str, &str); 2],
    value: &mut Pt,
    range: std::ops::RangeInclusive<f64>,
) -> Option<usize> {
    let mut drag = None;
    let factor = unit.factor();
    ui.horizontal(|ui| {
        let cell = share(ui, 2, 28.);
        for (axis, (name, label)) in labels.into_iter().enumerate() {
            let (area, _) = ui.allocate_exact_size(cell, Sense::hover());
            caption(ui, area, name);
            let step = Step {
                label,
                range: range.start() / factor..=range.end() / factor,
                unit: unit.label(),
                decimals: if unit == settings::Unit::Mm { 2 } else { 4 },
                step: 1.,
                speed: 0.2 / factor,
                live: false,
            };
            let mut shown = value[axis] / factor;
            let before = shown;
            let field = Rect::from_min_max(area.min + vec2(14., 0.), area.max);
            let res = step.show(ui, field, &mut shown);
            if shown != before {
                value[axis] = shown * factor;
            }
            if res.dragged() || res.drag_stopped() {
                drag = Some(axis);
            }
        }
    });
    drag
}
/// Nome e campo em uma linha, trilho embaixo na largura toda.
pub(crate) fn amount<T: Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    range: std::ops::RangeInclusive<f64>,
    unit: &str,
    decimals: usize,
) -> bool {
    let (lo, hi) = (*range.start(), *range.end());
    let mut now = value.to_f64();
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), LINE), Sense::hover());
    let y = row.top() + 37.;
    let (left, right) = (row.left() + 3., row.right() - 3.);
    let track = ui.interact(
        Rect::from_min_max(pos2(row.left(), y - 9.), pos2(row.right(), y + 9.)),
        own_id(ui, (label, "trilho")),
        Sense::click_and_drag(),
    );
    let unit_step = 10f64.powi(-(decimals as i32));
    if let Some(p) = track.interact_pointer_pos() {
        let t = f64::from(((p.x - left) / (right - left)).clamp(0., 1.));
        now = ((lo + (hi - lo) * t) / unit_step).round() * unit_step;
    }
    #[cfg(test)]
    crate::ui::marca(ui, &format!("{label} trilho"), track.rect);
    let step = Step {
        label,
        range,
        unit,
        decimals,
        step: if decimals > 1 { 0.1 } else { 1. },
        speed: (hi - lo) / 400.,
        live: true,
    };
    let field = Rect::from_min_size(
        pos2(row.right() - step.width(ui), row.top()),
        vec2(step.width(ui), 26.),
    );
    caption(
        ui,
        Rect::from_min_max(row.min, pos2(field.left() - 6., field.bottom())),
        label,
    );
    step.show(ui, field, &mut now);
    let changed = now != value.to_f64() && store(value, now.clamp(lo, hi), decimals);
    if changed {
        ui.ctx().request_repaint();
    }
    let c = t(ui);
    let t = (((value.to_f64() - lo) / (hi - lo)) as f32).clamp(0., 1.);
    let mark = pos2(left + (right - left) * t, y);
    let held = track.hovered() || track.dragged();
    let hot = motion::fade(ui.ctx(), track.id.with("ponteiro"), held);
    let p = ui.painter();
    let line = |to: f32| Rect::from_min_max(pos2(left - 2., y - 2.), pos2(to, y + 2.));
    p.rect_filled(line(right + 2.), 2., c.borda);
    p.rect_filled(line(mark.x), 2., c.primaria);
    p.circle_filled(mark, 7. + 5. * hot, c.primaria.gamma_multiply(0.18 * hot));
    p.circle(mark, 7., Color32::WHITE, Stroke::new(3.5_f32, c.primaria));
    changed
}

/// Opções lado a lado com texto. Vira grade de duas colunas quando não cabe em uma linha.
fn segment(ui: &mut Ui, active: &mut usize, items: &[(Option<Icon>, &str)]) -> bool {
    const HIGH: f32 = 28.;
    let font = FontId::proportional(12.5);
    let texts: Vec<_> = items
        .iter()
        .map(|(_, name)| {
            let ink = Color32::PLACEHOLDER;
            ui.painter()
                .layout_no_wrap((*name).into(), font.clone(), ink)
        })
        .collect();
    let most = texts.iter().map(|g| g.size().x).fold(0., f32::max);
    let full = ui.available_width() - 4.;
    let one = items.len() <= 5 && most + 10. <= full / items.len() as f32;
    let cols = if one { items.len() } else { 2 };
    let rows = items.len().div_ceil(cols);
    let cell = vec2(full / cols as f32, HIGH);
    let (area, _) =
        ui.allocate_exact_size(vec2(full + 4., HIGH * rows as f32 + 4.), Sense::hover());
    let c = t(ui);
    ui.painter().rect(
        area,
        theme::RAIO,
        c.elevado,
        Stroke::new(1_f32, c.borda),
        StrokeKind::Inside,
    );
    let icons = most + 28. <= cell.x;
    let old = *active;
    let place = |i: usize| {
        let at = area.min + vec2(2., 2.) + vec2((i % cols) as f32, (i / cols) as f32) * cell;
        let mut r = Rect::from_min_size(at, cell);
        if i + 1 == items.len() {
            // A última opção ocupa o que sobra da linha.
            r.max.x = area.right() - 2.;
        }
        r
    };
    let id = own_id(ui, (items[0].1, "marcador"));
    let thumb = (old < items.len()).then(|| theme::thumb(ui, id, area, place(old)));
    for (i, ((icon, name), text)) in items.iter().zip(texts).enumerate() {
        let r = place(i);
        let res = ui.interact(r, id.with(i), Sense::click());
        let on = *active == i;
        res.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), on, *name)
        });
        let hot = motion::fade(ui.ctx(), res.id.with("ponteiro"), res.hovered() && !on);
        if hot > 0. {
            let fill = c.tinta_ativa.gamma_multiply(hot);
            ui.painter().rect_filled(r, theme::RAIO - 2, fill);
        }
        let ink = theme::covered(ui, thumb, r);
        let icon = icon.filter(|_| icons);
        let lead = if icon.is_some() { 20. } else { 0. };
        let start = r.center().x - (text.size().x + lead) / 2.;
        if let Some(icon) = icon {
            let at = pos2(start + 7., r.center().y);
            crate::icons::paint(ui.painter(), at, 15., icon, ink);
        }
        let at = pos2(start + lead, r.center().y - text.size().y / 2.);
        ui.painter().galley_with_override_text_color(at, text, ink);
        if res.clicked() {
            *active = i;
        }
    }
    *active != old
}
/// Abas de uma seção.
pub(crate) fn tabs(ui: &mut Ui, active: &mut usize, items: &[(Icon, &str)]) -> bool {
    let items: Vec<_> = items.iter().map(|&(i, name)| (Some(i), name)).collect();
    let changed = segment(ui, active, &items);
    ui.add_space(4.);
    changed
}
/// Escolha entre poucas opções, só com texto.
pub(crate) fn choice<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut at = options
        .iter()
        .position(|(v, _)| v == value)
        .unwrap_or(usize::MAX);
    let items: Vec<_> = options.iter().map(|&(_, name)| (None, name)).collect();
    let changed = segment(ui, &mut at, &items);
    if changed {
        *value = options[at].0;
    }
    changed
}

/// Cancelar e Aplicar no pé da seção. Devolve `Some(true)` para Aplicar.
pub(super) fn confirm(ui: &mut Ui, on: bool, hint: &str) -> Option<bool> {
    ui.add_space(4.);
    let (foot, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
    let half = (foot.width() - 6.) / 2.;
    let c = t(ui);
    let mut answer = None;
    for (i, label) in ["Cancelar", "Aplicar"].into_iter().enumerate() {
        let r = Rect::from_min_size(foot.min + vec2((half + 6.) * i as f32, 0.), vec2(half, 32.));
        let text = RichText::new(label).size(12.5);
        let button = if i == 1 && on {
            Button::new(text.font(theme::titulo(12.5)).color(c.sobre_primaria))
                .fill(c.primaria)
                .stroke(Stroke::NONE)
        } else {
            Button::new(text.color(c.apoio))
                .fill(c.elevado)
                .stroke(Stroke::new(1_f32, c.contorno))
        };
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r));
        let res = inner
            .add_enabled_ui(on || i == 0, |ui| ui.add_sized(r.size(), button))
            .inner;
        let res = if i == 1 && !hint.is_empty() {
            res.on_hover_text(hint).on_disabled_hover_text(hint)
        } else {
            res
        };
        if res.clicked() {
            answer = Some(i == 1);
        }
    }
    answer
}
/// Lista com o nome na frente, na largura toda.
pub(crate) fn dropdown(ui: &mut Ui, name: &str, value: &str, options: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(62., 28.), Sense::hover());
        let font = FontId::proportional(12.5);
        let ink = t(ui).tinta;
        ui.painter()
            .text(area.left_center(), Align2::LEFT_CENTER, name, font, ink);
        egui::ComboBox::from_id_salt(name)
            .selected_text(value)
            .truncate()
            .width(ui.available_width())
            .height(420.)
            .show_ui(ui, options);
    });
}
/// Botão de texto com o tamanho pedido.
pub(crate) fn push(ui: &mut Ui, label: &str, on: bool, size: Vec2) -> egui::Response {
    ui.add_enabled_ui(on, |ui| {
        let ink = t(ui).tinta;
        let text = |ui: &Ui, width: f32| {
            let font = FontId::proportional(12.5);
            let mut job = egui::text::LayoutJob::simple_singleline(label.into(), font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(width);
            ui.painter().layout_job(job)
        };
        // Sem espaço o nome é cortado e aparece inteiro na dica.
        let wide = text(ui, f32::INFINITY).size().x + 16.;
        let size = vec2(size.x.max(wide.min(ui.available_width())), size.y);
        let (r, res) = ui.allocate_exact_size(size, Sense::click());
        res.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
        });
        let c = t(ui);
        let ink = press_face(ui, &res, r, c.elevado, c.contorno);
        let text = text(ui, r.width() - 8.);
        let cut = text.elided;
        let at = r.center() - text.size() / 2.;
        ui.painter().galley(at, text, ink);
        if cut { res.on_hover_text(label) } else { res }
    })
    .inner
}
/// O mesmo, na largura toda.
pub(crate) fn bar(ui: &mut Ui, label: &str, on: bool) -> egui::Response {
    let size = vec2(ui.available_width(), 32.);
    push(ui, label, on, size)
}
/// Botão de ação de um painel: ocupa a linha em coluna e só o nome quando há outros ao lado.
pub(crate) fn act(ui: &mut Ui, label: &str) -> egui::Response {
    act_on(ui, true, label)
}
pub(crate) fn act_on(ui: &mut Ui, on: bool, label: &str) -> egui::Response {
    if !ui.layout().is_horizontal() {
        return bar(ui, label, on);
    }
    let font = FontId::proportional(12.5);
    let ink = t(ui).tinta;
    let text = ui.painter().layout_no_wrap(label.into(), font, ink);
    push(ui, label, on, vec2(text.size().x + 24., 30.))
}
/// Botão na largura toda com ícone antes do nome.
fn pictured(ui: &mut Ui, icon: Icon, label: &str, tip: &str, on: bool) -> bool {
    let size = vec2(ui.available_width(), 34.);
    tile(ui, tip, on, false, size, |p, r, ink| {
        let text = p.layout_no_wrap(label.into(), FontId::proportional(12.5), ink);
        let left = r.center().x - (text.size().x + 26.) / 2.;
        crate::icons::paint(p, pos2(left + 9., r.center().y), 18., icon, ink);
        p.galley(
            pos2(left + 26., r.center().y - text.size().y / 2.),
            text,
            ink,
        );
    })
}
pub(crate) fn wide(label: &str, on: bool) -> Button<'static> {
    let text = RichText::new(label.to_owned()).size(12.5);
    Button::new(if on { text.strong() } else { text.weak() })
}

/// Botão com desenho próprio.
pub(crate) fn tile(
    ui: &mut Ui,
    tip: &str,
    on: bool,
    active: bool,
    size: Vec2,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) -> bool {
    let sense = if on { Sense::click() } else { Sense::hover() };
    let (r, res) = ui.allocate_exact_size(size, sense);
    res.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, on, active, tip));
    let c = t(ui);
    if !active {
        // Sem a borda, a grade de botões se confunde com um desenho.
        let edge = Stroke::new(1_f32, c.borda);
        ui.painter()
            .rect(r, theme::RAIO, c.elevado, edge, StrokeKind::Inside);
    }
    let ink = theme::face(ui, r, active, res.hovered(), on && ui.is_enabled());
    let lit = motion::fade(
        ui.ctx(),
        res.id.with("contorno"),
        active || (on && res.hovered()),
    );
    if lit > 0. {
        let edge = Stroke::new(1_f32, c.primaria.gamma_multiply(lit));
        ui.painter()
            .rect_stroke(r, theme::RAIO, edge, StrokeKind::Inside);
    }
    paint(ui.painter(), r, ink);
    res.on_hover_text(tip).clicked()
}
/// Botão só com o ícone.
pub(crate) fn icon_tile(
    ui: &mut Ui,
    icon: Icon,
    tip: &str,
    on: bool,
    active: bool,
    size: Vec2,
) -> bool {
    // Um botão só com desenho é sempre um quadrado.
    let side = size.min_elem();
    tile(ui, tip, on, active, Vec2::splat(side), |p, r, ink| {
        crate::icons::paint(p, r.center(), 20_f32.min(side - 4.), icon, ink);
    })
}
/// Linha com ícone, nome e uma frase.
pub(crate) fn line_button(ui: &mut Ui, icon: Icon, name: &str, hint: &str, on: bool) -> bool {
    let sense = if on { Sense::click() } else { Sense::hover() };
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), sense);
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, on, name));
    let ink = theme::face(ui, r, false, res.hovered(), on);
    let p = ui.painter();
    crate::icons::paint(p, r.left_center() + vec2(18., 0.), 20., icon, ink);
    let c = t(ui);
    let soft = if on { c.apoio } else { ink };
    for (dy, text, size, ink) in [(-8., name, 13., ink), (8., hint, 11.5, soft)] {
        let font = FontId::proportional(size);
        let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 42.);
        let galley = p.layout_job(job);
        let at = r.left_center() + vec2(38., dy - galley.size().y / 2.);
        p.galley(at, galley, ink);
    }
    res.clicked()
}
/// Largura de cada botão quando `n` dividem a linha.
pub(crate) fn share(ui: &Ui, n: usize, height: f32) -> Vec2 {
    let gap = ui.spacing().item_spacing.x;
    let width = (ui.available_width() - gap * (n - 1) as f32) / n as f32;
    vec2(width.floor(), height)
}
pub(crate) fn title(ui: &mut Ui, text: &str) {
    ui.add_space(6.);
    ui.label(RichText::new(text).size(12.).color(t(ui).apoio));
}
fn outline(p: &egui::Painter, c: egui::Pos2, x: f32, y: f32, w: f32, h: f32, ink: Color32) {
    p.rect_stroke(
        Rect::from_center_size(c + vec2(x, y), vec2(w, h)),
        1.,
        Stroke::new(1.6_f32, ink),
        StrokeKind::Middle,
    );
}
fn stroke(p: &egui::Painter, c: egui::Pos2, pts: &[[f32; 2]], ink: Color32) {
    p.add(egui::Shape::line(
        pts.iter().map(|q| c + vec2(q[0], q[1])).collect(),
        Stroke::new(1.7_f32, ink),
    ));
}
impl App {
    /// Recalcula a prévia só quando os controles ou as peças mudam.
    fn preview(&mut self, key: String, make: impl FnOnce(&Self) -> Result<Vec<Shape>>) {
        let source = self.chosen();
        let place = Some((self.panel, self.desktop.section));
        let g = &self.edit.ghost;
        if g.key == key && g.place == place && g.source == source {
            return;
        }
        let (shapes, error) = match make(self) {
            Ok(shapes) => (shapes, None),
            Err(e) => (vec![], Some(e.to_string())),
        };
        self.edit.ghost = Ghost {
            key,
            place,
            source,
            shapes,
            error,
            yellow: false,
        };
    }
    pub(crate) fn ghost(&self) -> &[Shape] {
        let g = &self.edit.ghost;
        let live = self.desktop.inspector
            && g.place == Some((self.panel, self.desktop.section))
            && g.source.len() == self.sel.len();
        if live { &g.shapes } else { &[] }
    }
    /// Prévia amarela do rastreamento, cheia ou só em contorno.
    pub(crate) fn show_trace(
        &mut self,
        key: String,
        make: impl FnOnce(&Self) -> Result<Vec<Shape>>,
    ) {
        self.preview(key, make);
        self.edit.ghost.yellow = true;
    }
    pub(crate) fn ghost_is_trace(&self) -> bool {
        self.edit.ghost.yellow
    }
    pub(crate) fn drop_ghost(&mut self) {
        self.edit.ghost = Default::default();
    }
    /// Aplica ou descarta a prévia atual.
    fn finish_ghost(&mut self, apply: bool) {
        let g = std::mem::take(&mut self.edit.ghost);
        if !apply {
            return;
        }
        self.run(|a| {
            if let Some(e) = g.error {
                anyhow::bail!(e);
            }
            ensure!(!g.shapes.is_empty(), "Selecione uma forma fechada");
            a.add(g.shapes, false);
            Ok(())
        });
    }

    pub(crate) fn bleed_preview(&mut self) -> &[Shape] {
        let cache = &mut self.edit.bleed;
        if self.doc.bleed.is_none() {
            *cache = Default::default();
        } else if cache.0 != self.doc.bleed || cache.1 != self.doc.shapes {
            let made = self.doc.bleed_shapes().into_iter().map(|(_, s)| s);
            *cache = (self.doc.bleed, self.doc.shapes.clone(), made.collect());
        }
        &self.edit.bleed.2
    }

    // ----- Posição e tamanho -----
    pub(super) fn transform_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        tabs(
            ui,
            &mut self.edit.transform,
            &[
                (Icon::AlignLeft, "Alinhar"),
                (Icon::Resize, "Tamanho"),
                (Icon::Move, "Mover"),
                (Icon::Rotate, "Girar"),
                (Icon::Shear, "Inclinar"),
            ],
        );
        match self.edit.transform {
            0 => self.align_tab(ui),
            1 => self.scale_tab(ui),
            2 => self.move_tab(ui),
            3 => self.rotate_tab(ui),
            _ => self.shear_tab(ui),
        }
        if self.sel.is_empty() {
            note(ui, "Selecione uma peça para usar estes ajustes.");
        }
    }
    /// Botão de um comando de objeto. Fica apagado quando a seleção não serve.
    fn op_tile(&mut self, ui: &mut Ui, icon: Icon, tip: &str, op: ObjectOp, size: Vec2) {
        let on = self.object_enabled(op);
        if icon_tile(ui, icon, tip, on, false, size) {
            self.run(|a| a.object(op));
        }
    }
    fn op_button(&mut self, ui: &mut Ui, label: &str, tip: &str, op: ObjectOp, size: Vec2) {
        let on = self.object_enabled(op);
        let res = push(ui, label, on, size);
        let res = if tip.is_empty() {
            res
        } else {
            res.on_hover_text(tip)
        };
        if res.clicked() {
            self.run(|a| a.object(op));
        }
    }
    fn align_tab(&mut self, ui: &mut Ui) {
        use ObjectOp::*;
        title(ui, "Entre as peças escolhidas");
        let (start, middle, end) = (Some(0.), Some(0.5), Some(1.));
        for row in [
            [
                (Icon::AlignLeft, "Alinhar à esquerda", Align([start, None])),
                (
                    Icon::AlignCenter,
                    "Centralizar na horizontal",
                    Align([middle, None]),
                ),
                (Icon::AlignRight, "Alinhar à direita", Align([end, None])),
            ],
            [
                (Icon::AlignTop, "Alinhar em cima", Align([None, start])),
                (
                    Icon::AlignMiddle,
                    "Centralizar na vertical",
                    Align([None, middle]),
                ),
                (Icon::AlignBottom, "Alinhar embaixo", Align([None, end])),
            ],
            [
                (
                    Icon::CenterBoth,
                    "Alinhar pelo centro",
                    Align([middle, middle]),
                ),
                (Icon::SpaceAcross, "Distribuir na horizontal", Space(0)),
                (Icon::SpaceDown, "Distribuir na vertical", Space(1)),
            ],
        ] {
            ui.horizontal(|ui| {
                let size = share(ui, 3, 38.);
                for (icon, tip, op) in row {
                    self.op_tile(ui, icon, tip, op, size);
                }
            });
        }
        title(ui, "Em relação à folha");
        let on = self.object_enabled(CenterPage);
        let tip = "Leva a seleção ao centro da folha";
        if pictured(ui, Icon::CenterSheet, "Centralizar na folha", tip, on) {
            self.run(|a| a.object(CenterPage));
        }
    }
    fn scale_tab(&mut self, ui: &mut Ui) {
        let bounds = self.bbox();
        ui.add_enabled_ui(bounds.is_some(), |ui| {
            title(ui, "Medidas");
            let mut size = bounds.map_or([0.; 2], |b| b.size());
            let old = size;
            let labels = [("L", "Largura"), ("A", "Altura")];
            pair(ui, self.settings.unit, labels, &mut size, 0. ..=10000.);
            if self.ratio
                && let Some(i) = (0..2).find(|&i| size[i] != old[i] && old[i] > 0.)
            {
                size[1 - i] = old[1 - i] * size[i] / old[i];
            }
            if size != old
                && let Some(b) = bounds
            {
                self.resize(b, size);
            }
            ui.check(&mut self.ratio, "Manter a proporção");
            title(ui, "Tamanhos prontos");
            for row in [[25., 50., 75.], [125., 150., 200.]] {
                ui.horizontal(|ui| {
                    let size = share(ui, 3, 28.);
                    for k in row {
                        let b = Button::new(format!("{k}%")).min_size(size);
                        if ui.add(b).clicked()
                            && let Some(b) = bounds
                        {
                            self.scale_by(b, [k / 100.; 2]);
                        }
                    }
                });
            }
            title(ui, "Porcentagem");
            let scale = &mut self.edit.scale;
            let old = *scale;
            for (i, label) in ["Largura", "Altura"].into_iter().enumerate() {
                if amount(ui, label, &mut scale[i], 1. ..=400., "%", 1) && self.ratio {
                    scale[1 - i] = (old[1 - i] * scale[i] / old[i]).clamp(1., 400.);
                }
            }
            if let Some(go) = confirm(ui, bounds.is_some(), "")
                && let Some(b) = bounds
            {
                let k = std::mem::replace(&mut self.edit.scale, [100.; 2]);
                if go {
                    self.scale_by(b, k.map(|v| v / 100.));
                }
            }
        });
    }
    /// Escala a partir do centro da seleção.
    fn scale_by(&mut self, b: Bounds, k: Pt) {
        if k == [1.; 2] {
            return;
        }
        let c = b.center();
        self.change(|s| s.transform(|p| std::array::from_fn(|i| c[i] + (p[i] - c[i]) * k[i])));
    }
    fn rotate_tab(&mut self, ui: &mut Ui) {
        let bounds = self.bbox();
        for (name, table) in [
            ("Girar", &crate::object_ops::ROTATE[..5]),
            ("Deixar no ângulo", &crate::object_ops::ROTATE[5..]),
        ] {
            title(ui, name);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                let size = share(ui, table.len(), 30.);
                for &(tip, op) in table {
                    let (ObjectOp::Rotate(a) | ObjectOp::RotateTo(a)) = op else {
                        continue;
                    };
                    let on = self.object_enabled(op);
                    if tile(ui, tip, on, false, size, |p, r, ink| {
                        let font = FontId::proportional(12.5);
                        p.text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            format!("{a}°"),
                            font,
                            ink,
                        );
                    }) {
                        self.run(|a| a.object(op));
                    }
                }
            });
        }
        ui.add_enabled_ui(bounds.is_some(), |ui| {
            title(ui, "Outro ângulo");
            amount(ui, "Ângulo", &mut self.edit.turn, -360. ..=360., "°", 1);
            if let Some(go) = confirm(ui, bounds.is_some(), "Sentido horário, em volta do pivô")
                && let Some(b) = bounds
            {
                let angle = std::mem::take(&mut self.edit.turn);
                if go && angle != 0. {
                    let center = self.pivot(b);
                    self.change(|s| s.rotate(center, angle));
                }
            }
        });
        title(ui, "Espelhar");
        ui.horizontal(|ui| {
            let size = share(ui, 2, 36.);
            let [across, down] = [0, 1].map(|i| crate::object_ops::MIRROR[i]);
            self.op_tile(ui, Icon::Flip, across.0, across.1, size);
            self.op_tile(ui, Icon::FlipDown, down.0, down.1, size);
        });
    }
    fn move_tab(&mut self, ui: &mut Ui) {
        let bounds = self.bbox();
        let on = bounds.is_some();
        ui.add_enabled_ui(on, |ui| {
            title(ui, "Um passo por clique");
            ui.horizontal(|ui| {
                let size = share(ui, 4, 34.);
                for (d, icon, tip) in [
                    ([-1., 0.], Icon::ArrowLeft, "Para a esquerda"),
                    ([1., 0.], Icon::ArrowRight, "Para a direita"),
                    ([0., -1.], Icon::ArrowUp, "Para cima"),
                    ([0., 1.], Icon::ArrowDown, "Para baixo"),
                ] {
                    if icon_tile(ui, icon, tip, on, false, size) {
                        let by = self.edit.nudge;
                        self.change(|s| s.translate([d[0] * by, d[1] * by]));
                    }
                }
            });
            entry(
                ui,
                "Tamanho do passo",
                &mut self.edit.nudge,
                0.01..=1000.,
                "mm",
                2,
            );
            title(ui, "Posição na folha");
            let center = bounds.map_or([0.; 2], |b| b.center());
            let mut at = center;
            let labels = [("X", "Centro na horizontal"), ("Y", "Centro na vertical")];
            let range = -10000. ..=10000.;
            pair(ui, self.settings.unit, labels, &mut at, range);
            if at != center {
                self.change(|s| s.translate([at[0] - center[0], at[1] - center[1]]));
            }
            title(ui, "Mover uma distância");
            for (i, label) in ["Horizontal", "Vertical"].into_iter().enumerate() {
                amount(ui, label, &mut self.edit.shift[i], -300. ..=300., "mm", 2);
            }
            if let Some(go) = confirm(ui, on, "") {
                let d = std::mem::take(&mut self.edit.shift);
                if go && d != [0.; 2] {
                    self.change(|s| s.translate(d));
                }
            }
        });
    }

    fn shear_tab(&mut self, ui: &mut Ui) {
        let bounds = self.bbox();
        let mut apply = None;
        ui.add_enabled_ui(bounds.is_some(), |ui| {
            for (axis, name) in ["Na horizontal", "Na vertical"].into_iter().enumerate() {
                title(ui, name);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    let size = share(ui, 6, 28.);
                    for d in [-45., -30., -15., 15., 30., 45.] {
                        ui.spacing_mut().button_padding.x = 2.;
                        let b = Button::new(RichText::new(format!("{d}°")).size(11.5));
                        if ui.add(b.min_size(size)).clicked() {
                            let mut v = [0.; 2];
                            v[axis] = d;
                            apply = Some(v);
                        }
                    }
                });
            }
            title(ui, "Outra inclinação");
            for (i, label) in ["Horizontal", "Vertical"].into_iter().enumerate() {
                amount(ui, label, &mut self.edit.lean[i], -80. ..=80., "°", 1);
            }
            if let Some(go) = confirm(ui, bounds.is_some(), "") {
                let v = std::mem::take(&mut self.edit.lean);
                apply = (go && v != [0.; 2]).then_some(v);
            }
        });
        if let Some((v, b)) = apply.zip(bounds) {
            let center = self.pivot(b);
            self.change(|s| crate::shape_lab::shear(s, center, v));
        }
    }

    // ----- Contorno -----
    pub(super) fn stroke_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        let first = self.sel.iter().copied().next();
        let line = |s: &Shape| {
            if s.fill {
                s.appearance.edge
            } else {
                Some(s.color)
            }
        };
        title(ui, "Cor");
        let current = first.map_or(Some(self.desktop.line_color), |i| line(&self.doc.shapes[i]));
        if let Some(color) = fill_panel::palette_grid(ui, current) {
            if let Some(c) = color {
                self.desktop.line_color = c;
            }
            if first.is_some() {
                self.change(|s| {
                    if s.fill {
                        s.appearance.edge = color;
                    } else if let Some(c) = color {
                        s.color = c;
                    }
                });
            }
        }
        let mut style = first.map_or_else(
            || Appearance {
                dashed: self.desktop.line_dashed,
                width: (f64::from(self.desktop.line_pt) / PT) as f32,
                ..Default::default()
            },
            |i| self.doc.shapes[i].appearance.clone(),
        );
        let old = style.clone();
        const STYLES: [(&str, bool, &[f32]); 5] = [
            ("Contínua", false, &[]),
            ("Tracejada", true, &[3., 2.]),
            ("Pontilhada", true, &[0.5, 1.5]),
            ("Traço e ponto", true, &[4., 1.5, 0.25, 1.5]),
            (
                "Traço e dois pontos",
                true,
                &[4., 1.5, 0.25, 1.5, 0.25, 1.5],
            ),
        ];
        let current = STYLES
            .iter()
            .position(|(_, on, pattern)| {
                *on == style.dashed && (!*on || style.dash_pattern() == *pattern)
            })
            .map_or("Personalizada", |i| STYLES[i].0);
        let mut width = f64::from(style.width) * PT;
        if amount(ui, "Espessura", &mut width, 0. ..=50., "pt", 2) {
            style.width = (width / PT) as f32;
        }
        title(ui, "Estilo");
        egui::ComboBox::from_id_salt("estilo de linha")
            .selected_text(current)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for (name, on, pattern) in STYLES {
                    if ui.selectable_label(name == current, name).clicked() {
                        style.dashed = on;
                        if on {
                            style.dash = [pattern[0], pattern[1]];
                            style.dash_tail = pattern[2..].to_vec();
                        }
                    }
                }
            });
        for (name, value, options) in [
            (
                "Quinas",
                &mut style.join,
                [
                    (Icon::CornerSharp, "Viva"),
                    (Icon::CornerRound, "Redonda"),
                    (Icon::CornerCut, "Chanfrada"),
                ],
            ),
            (
                "Pontas do traço",
                &mut style.cap,
                [
                    (Icon::CapFlat, "Reta"),
                    (Icon::CapRound, "Redonda"),
                    (Icon::CapSquare, "Quadrada"),
                ],
            ),
        ] {
            title(ui, name);
            ui.horizontal(|ui| {
                let size = share(ui, 3, 34.);
                for (i, (icon, tip)) in options.into_iter().enumerate() {
                    if icon_tile(ui, icon, tip, true, usize::from(*value) == i, size) {
                        *value = i as u8;
                    }
                }
            });
        }
        title(ui, "Sobre ou sob a cor");
        ui.horizontal(|ui| {
            let size = share(ui, 2, 34.);
            for (behind, icon, tip) in [
                (false, Icon::OverFill, "Sobre a cor de dentro"),
                (true, Icon::UnderFill, "Sob a cor de dentro"),
            ] {
                if icon_tile(ui, icon, tip, true, style.behind == behind, size) {
                    style.behind = behind;
                }
            }
        });
        if first.is_some() {
            ui.collapsing("Mais opções", |ui| {
                let mut hide = first.is_some_and(|i| self.doc.shapes[i].no_print);
                if ui.check(&mut hide, "Ocultar em PDF, PNG e JPEG").changed() {
                    self.change(|s| s.no_print = hide);
                }
                for (v, label) in [
                    (&mut style.opacity, "Opacidade da peça"),
                    (&mut style.fill_opacity, "Opacidade da cor"),
                    (&mut style.stroke_opacity, "Opacidade do traço"),
                ] {
                    amount(ui, label, v, 0. ..=100., "%", 0);
                }
                if style.dashed {
                    dash_editor(ui, &mut style);
                }
            });
        }
        if style == old {
            return;
        }
        if first.is_none() {
            self.desktop.line_dashed = style.dashed;
            self.desktop.line_pt = (f64::from(style.width) * PT) as f32;
            return;
        }
        let color = self.desktop.line_color;
        self.change(|s| {
            // Só o que mudou vai para as outras peças da seleção.
            let a = &mut s.appearance;
            if style.width != old.width {
                a.width = style.width;
                if s.fill && a.edge.is_none() {
                    a.edge = Some(color);
                }
            }
            if (style.dashed, style.dash, &style.dash_tail)
                != (old.dashed, old.dash, &old.dash_tail)
            {
                a.dashed = style.dashed;
                a.dash = style.dash;
                a.dash_tail.clone_from(&style.dash_tail);
            }
            if style.cap != old.cap {
                a.cap = style.cap;
            }
            if style.join != old.join {
                a.join = style.join;
            }
            if style.behind != old.behind {
                a.behind = style.behind;
            }
            if style.opacity != old.opacity {
                a.opacity = style.opacity;
            }
            if style.fill_opacity != old.fill_opacity {
                a.fill_opacity = style.fill_opacity;
            }
            if style.stroke_opacity != old.stroke_opacity {
                a.stroke_opacity = style.stroke_opacity;
            }
        });
    }

    // ----- Texto -----
    pub(super) fn text_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(4., 4.);
        tabs(
            ui,
            &mut self.edit.text,
            &[(Icon::Lettering, "Letra"), (Icon::Spelling, "Ortografia")],
        );
        if self.edit.text == 1 {
            self.spelling_ui(ui);
            return;
        }
        // Um texto selecionado comanda os controles e recebe cada mudança.
        let target = match self.sel[..] {
            [i] if self.inline.is_none() => self.doc.shapes[i].text.clone().map(|t| (i, t)),
            _ => None,
        };
        if self.edit.text_target != target {
            if let Some((_, settings)) = &target {
                self.load_lettering(settings);
            }
            self.edit.text_target.clone_from(&target);
        }
        self.font_warning(ui);
        let before = (self.font.clone(), self.pt, self.text_style.clone());
        ui.horizontal(|ui| {
            let mut name = if self.edit.typing {
                self.font_filter.clone()
            } else {
                self.font.clone()
            };
            let field = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .desired_width(ui.available_width() - 92.)
                    .min_size(vec2(0., 28.))
                    .vertical_align(Align::Center)
                    .hint_text("Pesquisar fonte"),
            );
            if field.gained_focus() {
                self.font_filter.clear();
                self.edit.typing = true;
            } else if field.changed() {
                self.font_filter = name;
            }
            ui.add(
                egui::DragValue::new(&mut self.pt)
                    .range(4.0..=2000.0)
                    .speed(0.5)
                    .custom_formatter(|v, _| number(v, 2))
                    .custom_parser(|t| t.trim().replace(',', ".").parse().ok()),
            )
            .on_hover_text("Tamanho da letra");
            ui.label("pt");
        });
        self.font_list(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let size = share(ui, 8, 30.) - vec2(2., 0.);
            let s = &mut self.text_style;
            for (v, tip, mark) in [
                (&mut s.bold, "Negrito", "N"),
                (&mut s.italic, "Itálico", "I"),
                (&mut s.underline, "Sublinhado", "S"),
                (&mut s.strikeout, "Tachado", "T"),
            ] {
                if tile(ui, tip, true, *v, size, |p, r, ink| {
                    let c = r.center();
                    if mark == "I" {
                        stroke(p, c, &[[2.5, -7.], [-2.5, 7.]], ink);
                        stroke(p, c, &[[-1., -7.], [6., -7.]], ink);
                        stroke(p, c, &[[-6., 7.], [1., 7.]], ink);
                        return;
                    }
                    let font = FontId::proportional(16.);
                    p.text(c, Align2::CENTER_CENTER, mark, font.clone(), ink);
                    match mark {
                        "N" => {
                            let c = c + vec2(0.8, 0.);
                            p.text(c, Align2::CENTER_CENTER, mark, font, ink);
                        }
                        "S" => stroke(p, c, &[[-6., 9.], [6., 9.]], ink),
                        _ => stroke(p, c, &[[-8., 1.], [8., 1.]], ink),
                    }
                }) {
                    *v = !*v;
                }
            }
            ui.add_space(8.);
            for (i, (icon, tip)) in [
                (Icon::TextLeft, "Esquerda"),
                (Icon::TextCenter, "Centro"),
                (Icon::TextRight, "Direita"),
                (Icon::TextJustify, "Justificado"),
            ]
            .into_iter()
            .enumerate()
            {
                if icon_tile(ui, icon, tip, true, s.alignment == i, size) {
                    s.alignment = i;
                }
            }
        });
        choice(
            ui,
            &mut self.text_style.vertical,
            &[(false, "Na horizontal"), (true, "Na vertical")],
        );
        let s = &mut self.text_style;
        let mut lines = s.leading / 1.33 * 100.;
        if amount(ui, "Entre linhas", &mut lines, 40. ..=300., "%", 1) {
            s.leading = lines * 1.33 / 100.;
        }
        let mut letters = s.tracking + 100.;
        if amount(ui, "Entre letras", &mut letters, 80. ..=200., "%", 1) {
            s.tracking = letters - 100.;
        }
        ui.check(&mut s.kerning, "Ajuste fino entre letras")
            .on_hover_text("Aproxima pares como AV e To");
        ui.collapsing("Palavras e largura", |ui| {
            let s = &mut self.text_style;
            amount(
                ui,
                "Entre palavras",
                &mut s.word_spacing,
                -20. ..=200.,
                "%",
                1,
            );
            amount(ui, "Largura da letra", &mut s.scale_x, 10. ..=400., "%", 1);
            amount(ui, "Altura da letra", &mut s.scale_y, 10. ..=400., "%", 1);
            if act(ui, "Restaurar estilo").clicked() {
                *s = Default::default();
            }
        });
        let mut content = false;
        if target.is_some() {
            ui.collapsing("Conteúdo", |ui| {
                content = ui
                    .add(
                        egui::TextEdit::multiline(&mut self.text)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
            });
        } else if self.inline.is_some() {
            note(
                ui,
                "Enter cria uma linha. Ctrl+Enter confirma. Esc cancela.",
            );
        } else {
            ui.collapsing("Inserir sem clicar na página", |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.text)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
                if act(ui, "Inserir texto").clicked() {
                    self.run(|a| {
                        let item = a.styled_text(&a.text, a.color)?;
                        a.add(vec![item], false);
                        Ok(())
                    });
                }
            });
        }
        let after = (&self.font, self.pt, &self.text_style);
        let changed = after != (&before.0, before.1, &before.2) || content;
        if changed
            && let Some((i, _)) = target
            && !self.text.trim().is_empty()
        {
            // Arrastar um controle ou digitar em seguida vale um só passo no histórico.
            let fresh = !ui.input(|i| i.pointer.any_down() && !i.pointer.any_pressed());
            self.run(|a| {
                let mut s = a.doc.shapes[i].clone();
                a.update_text(&mut s)?;
                if fresh || !a.edit.text_edited {
                    a.checkpoint();
                }
                a.edit.text_edited = true;
                a.edit.text_target = s.text.clone().map(|t| (i, t));
                a.doc.shapes[i] = s;
                Ok(())
            });
        } else if !ui.input(|i| i.pointer.any_down()) {
            self.edit.text_edited = false;
        }
    }
    /// Fontes desenhadas na própria letra, com as recentes no topo.
    fn font_list(&mut self, ui: &mut Ui) {
        let filter = if self.edit.typing {
            self.font_filter.to_lowercase()
        } else {
            String::new()
        };
        if self.edit.fonts.is_empty() {
            let names: std::collections::BTreeSet<_> = self
                .fonts
                .fontdb
                .faces()
                .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
                .collect();
            self.edit.fonts = names.into_iter().collect();
        }
        let matches = |name: &&String| name.to_lowercase().contains(&filter);
        // `None` é o título de um grupo.
        let mut rows: Vec<(Option<String>, &str)> = Vec::new();
        let recent: Vec<_> = self.settings.recent_fonts.iter().filter(matches).collect();
        if !recent.is_empty() {
            rows.push((None, "Usadas há pouco"));
            rows.extend(recent.into_iter().map(|n| (Some(n.clone()), "")));
        }
        rows.push((None, "Todas as fontes"));
        rows.extend(
            self.edit
                .fonts
                .iter()
                .filter(matches)
                .map(|n| (Some(n.clone()), "")),
        );
        let mut picked = None;
        let mut budget = 2;
        Frame::new()
            .stroke(Stroke::new(1_f32, t(ui).contorno))
            .corner_radius(theme::RAIO)
            .inner_margin(4)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                egui::ScrollArea::vertical()
                    .id_salt("lista de fontes")
                    .max_height(170.)
                    .min_scrolled_height(170.)
                    .auto_shrink([false, false])
                    .show_rows(ui, 24., rows.len(), |ui, range| {
                        for (name, group) in &rows[range] {
                            let wide = vec2(ui.available_width(), 24.);
                            let Some(name) = name else {
                                let (r, _) = ui.allocate_exact_size(wide, Sense::hover());
                                ui.painter().rect_filled(r, 0., t(ui).elevado);
                                ui.painter().text(
                                    r.left_center() + vec2(5., 0.),
                                    Align2::LEFT_CENTER,
                                    group,
                                    FontId::proportional(11.),
                                    t(ui).apoio,
                                );
                                continue;
                            };
                            let on = *name == self.font;
                            if !self.edit.samples.contains_key(name) && budget > 0 {
                                budget -= 1;
                                let made = self.font_sample(ui.ctx(), name);
                                self.edit.samples.insert(name.clone(), made);
                                ui.ctx().request_repaint();
                            }
                            let (r, res) = ui.allocate_exact_size(wide, Sense::click());
                            res.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::SelectableLabel,
                                    true,
                                    on,
                                    name,
                                )
                            });
                            let c = t(ui);
                            if on || res.hovered() {
                                let fill = if on { c.tinta_ativa } else { c.elevado };
                                ui.painter().rect_filled(r, 0., fill);
                            }
                            let start = r.left_center() + vec2(7., 0.);
                            if let Some(Some(t)) = self.edit.samples.get(name) {
                                let size = t.size_vec2() / 2.;
                                let area = Rect::from_min_size(start - vec2(0., size.y / 2.), size);
                                ui.painter().with_clip_rect(r).image(
                                    t.id(),
                                    area,
                                    Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                                    c.tinta,
                                );
                            } else {
                                ui.painter().text(
                                    start,
                                    Align2::LEFT_CENTER,
                                    name,
                                    FontId::proportional(13.),
                                    c.tinta,
                                );
                            }
                            if res.on_hover_text(name).clicked() {
                                picked = Some(name.clone());
                            }
                        }
                        crate::theme::follow_focus(ui);
                    });
            });
        if let Some(name) = picked {
            let recent = &mut self.settings.recent_fonts;
            recent.retain(|n| *n != name);
            recent.insert(0, name.clone());
            recent.truncate(6);
            self.font = name;
            self.edit.typing = false;
        }
    }
    /// Nome da fonte desenhado com ela mesma. Sem os glifos, devolve `None`.
    fn font_sample(&self, ctx: &egui::Context, name: &str) -> Option<egui::TextureHandle> {
        let settings = Lettering {
            content: name.into(),
            font: name.into(),
            height: 5.,
            size: Some(13.),
            style: Default::default(),
        };
        let mut s = self.render_lettering(&settings, [38, 42, 45]).ok()?;
        let b = s.bbox();
        s.fill = true;
        s.translate([0.3 - b.min[0], 0.3 - b.min[1]]);
        let size = b.size().map(|v| v + 0.6);
        if size[0] < 1. || size[1] < 1. || size[0] > 200. || size[1] > 20. {
            return None;
        }
        let doc = Doc {
            size,
            shapes: vec![s],
            ..Default::default()
        };
        let png = crate::output::encode(&doc, "png", 192).ok()?;
        let img = image::load_from_memory(&png).ok()?.into_rgba8();
        // Só a cobertura: a cor vem do tema na hora de pintar.
        let picture = egui::ColorImage {
            size: [img.width() as usize, img.height() as usize],
            pixels: img
                .pixels()
                .map(|p| Color32::from_white_alpha(p[3]))
                .collect(),
        };
        Some(ctx.load_texture("fonte", picture, egui::TextureOptions::LINEAR))
    }

    // ----- Selecionar por cor -----
    /// Peças com a cor pedida na linha ou no preenchimento.
    fn by_color(&self, line: bool, color: Color) -> Vec<usize> {
        let (groups, media) = (self.edit.pick_groups, self.edit.pick_media);
        let [w, h] = self.doc.size;
        self.doc
            .shapes
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                let b = s.bbox();
                let inside = b.max[0] >= 0. && b.max[1] >= 0. && b.min[0] <= w && b.min[1] <= h;
                !s.hidden
                    && !s.locked
                    && s.raster.is_none()
                    && (groups || s.group == 0)
                    && (inside || !media)
                    && paint_of(s, line) == Some(color)
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub(super) fn color_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 5.);
        choice(
            ui,
            &mut self.edit.pick_line,
            &[(true, "Pelo contorno"), (false, "Pelo preenchimento")],
        );
        let line = self.edit.pick_line;
        let colors: std::collections::BTreeSet<Color> = self
            .doc
            .visible()
            .filter(|s| !s.locked && s.raster.is_none())
            .filter_map(|s| paint_of(s, line))
            .collect();
        if colors.is_empty() {
            note(ui, "Nenhuma cor na folha.");
        }
        let mut picked = None;
        egui::ScrollArea::vertical()
            .id_salt("cores da página")
            .max_height(260.)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for color in colors {
                    let found = self.by_color(line, color);
                    let on = !found.is_empty() && found.iter().all(|i| self.sel.contains(i));
                    let wide = vec2(ui.available_width(), 26.);
                    let tip = format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
                    if tile(ui, &tip, true, on, wide, |p, r, ink| {
                        let swatch =
                            Rect::from_min_size(r.min + vec2(6., 4.), vec2(40., r.height() - 8.));
                        p.rect_filled(swatch, 2., rgb(color));
                        p.rect_stroke(
                            swatch,
                            2.,
                            Stroke::new(1_f32, theme::of(p.ctx()).borda_forte),
                            StrokeKind::Inside,
                        );
                        p.text(
                            r.left_center() + vec2(56., 0.),
                            Align2::LEFT_CENTER,
                            format!(
                                "{tip}  •  {}",
                                crate::ui::count(found.len(), "peça", "peças")
                            ),
                            FontId::proportional(12.),
                            ink,
                        );
                    }) {
                        picked = Some((found, on));
                    }
                }
                crate::theme::follow_focus(ui);
            });
        if let Some((found, on)) = picked {
            // Shift soma as cores; repetir o clique na cor retira.
            if ui.input(|i| i.modifiers.shift) {
                self.sel.retain(|i| !found.contains(i));
                if !on {
                    self.sel.extend(found);
                }
            } else {
                self.sel = found;
            }
        }
        title(ui, "Opções");
        ui.check(&mut self.edit.pick_groups, "Levar o grupo inteiro");
        ui.check(&mut self.edit.pick_media, "Só peças dentro da folha");
    }

    // ----- Combinar formas -----
    pub(super) fn modify_panel(&mut self, ui: &mut Ui) {
        use ObjectOp::*;
        ui.spacing_mut().item_spacing = vec2(6., 2.);
        let some = self.sel.len() > 1;
        for (icon, name, hint, op) in [
            (Icon::Union, "Unir", "Vira um contorno só", Some(Weld)),
            (
                Icon::Subtract,
                "Subtrair",
                "A peça da frente fura a de trás",
                Some(Subtract),
            ),
            (
                Icon::SubtractAll,
                "Subtrair tudo",
                "Cada peça perde o que a da frente cobre",
                Some(SubtractAll),
            ),
            (
                Icon::Intersect,
                "Interseccionar",
                "Fica só o que é comum a todas",
                Some(Intersect),
            ),
            (
                Icon::Keep,
                "Manter sobreposição",
                "Fica onde ao menos duas se cobrem",
                Some(Crop),
            ),
            (
                Icon::Divide,
                "Dividir",
                "Cada pedaço vira uma peça",
                Some(Divide),
            ),
            (
                Icon::Exclude,
                "Furar onde se cruzam",
                "Tira só a parte comum",
                None,
            ),
        ] {
            let on = op.map_or(some, |op| self.object_enabled(op));
            if line_button(ui, icon, name, hint, on) {
                self.run(|a| match op {
                    Some(op) => a.object(op),
                    None => {
                        let s = combine(&a.chosen(), "Excluir", 0.)?;
                        a.add(vec![s], true);
                        Ok(())
                    }
                });
            }
        }
        for (name, rows) in [
            (
                "Formas vazadas",
                &[
                    (
                        Icon::JoinHoles,
                        "Juntar",
                        "As de dentro viram furos da de fora",
                        Compound,
                    ),
                    (
                        Icon::SplitHoles,
                        "Soltar",
                        "Cada furo volta a ser uma peça",
                        Release,
                    ),
                ][..],
            ),
            (
                "Cor e traço",
                &[(
                    Icon::DetachLines,
                    "Separar linhas",
                    "O contorno e a cor viram duas peças",
                    DetachLines,
                )],
            ),
        ] {
            title(ui, name);
            for &(icon, name, hint, op) in rows {
                let on = self.object_enabled(op);
                if line_button(ui, icon, name, hint, on) {
                    self.run(|a| a.object(op));
                }
            }
        }
    }

    // ----- Borda paralela -----
    pub(super) fn offset_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        let ready = !self.sel.is_empty();
        if !ready {
            self.edit.offset = None;
        }
        ui.horizontal(|ui| {
            let half = share(ui, 2, 64.);
            for (inner, icon, name) in [
                (false, Icon::Outside, "Por fora"),
                (true, Icon::Inside, "Por dentro"),
            ] {
                let active = self.edit.offset == Some(inner);
                if tile(ui, name, ready, active, half, |p, r, ink| {
                    crate::icons::paint(p, r.center() - vec2(0., 10.), 26., icon, ink);
                    p.text(
                        r.center_bottom() - vec2(0., 12.),
                        Align2::CENTER_CENTER,
                        name,
                        FontId::proportional(12.5),
                        ink,
                    );
                }) {
                    self.edit.offset = Some(inner);
                }
            }
        });
        let live = self.edit.offset;
        ui.add_enabled_ui(live.is_some(), |ui| {
            let mut d = self.offset.abs();
            if amount(ui, "Distância", &mut d, 0. ..=100., "mm", 2) {
                self.offset = d;
            }
            title(ui, "Quinas");
            choice(
                ui,
                &mut self.edit.round,
                &[(false, "Vivas"), (true, "Redondas")],
            );
            ui.add_enabled_ui(!self.edit.round && live.is_some(), |ui| {
                amount(
                    ui,
                    "Tamanho máximo da ponta",
                    &mut self.edit.limit,
                    1. ..=10.,
                    "",
                    3,
                );
            });
        });
        let Some(inner) = live else {
            note(
                ui,
                if ready {
                    "Escolha o lado da borda."
                } else {
                    "Selecione uma forma fechada."
                },
            );
            confirm(ui, false, "Selecione uma forma fechada");
            return;
        };
        let distance = self.offset.abs() * if inner { -1. } else { 1. };
        let (round, limit) = (self.edit.round, self.edit.limit);
        self.preview(format!("{distance} {round} {limit}"), |a| {
            if distance == 0. {
                return Ok(vec![]);
            }
            Ok(vec![offset_shape(&a.chosen(), distance, round, limit)?])
        });
        self.ghost_error(ui);
        if let Some(go) = confirm(ui, true, "") {
            self.finish_ghost(go);
            self.edit.offset = None;
        }
    }
    fn ghost_error(&mut self, ui: &mut Ui) {
        if let Some(e) = &self.edit.ghost.error {
            ui.colored_label(t(ui).erro, e);
        }
    }

    // ----- Repetir -----
    pub(super) fn replicate_panel(&mut self, ui: &mut Ui) {
        use ObjectOp::*;
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        tabs(
            ui,
            &mut self.edit.replicate,
            &[
                (Icon::Directions, "Direções"),
                (Icon::Rows, "Grade"),
                (Icon::Ring, "Em círculo"),
                (Icon::Measure, "Medida exata"),
                (Icon::Along, "Ao longo de uma linha"),
            ],
        );
        let some = !self.sel.is_empty();
        match self.edit.replicate {
            0 => {
                for mirror in [false, true] {
                    let (name, verb) = if mirror {
                        ("Espelhar ao lado", "Espelhar")
                    } else {
                        ("Copiar ao lado", "Copiar")
                    };
                    title(ui, name);
                    ui.horizontal(|ui| {
                        let size = share(ui, 4, 36.);
                        for (d, icon, side) in [
                            ([-1, 0], Icon::ArrowLeft, "à esquerda"),
                            ([1, 0], Icon::ArrowRight, "à direita"),
                            ([0, -1], Icon::ArrowUp, "acima"),
                            ([0, 1], Icon::ArrowDown, "abaixo"),
                        ] {
                            let op = if mirror { Reflect(d) } else { Duplicate(d) };
                            self.op_tile(ui, icon, &format!("{verb} {side}"), op, size);
                        }
                    });
                }
                title(ui, "Em grade");
                for (n, across, down) in [
                    (3, "3 na linha", "3 na coluna"),
                    (4, "4 na linha", "4 na coluna"),
                ] {
                    ui.horizontal(|ui| {
                        let size = share(ui, 2, 30.);
                        self.op_button(ui, across, "", Grid(n, 1), size);
                        self.op_button(ui, down, "", Grid(1, n), size);
                    });
                }
                self.fill_sheet(ui);
                title(ui, "Em círculo, em volta do centro");
                ui.horizontal(|ui| {
                    let size = share(ui, 4, 30.);
                    for (n, tip) in [
                        (1, "Girar uma cópia"),
                        (2, "Girar duas cópias"),
                        (3, "Girar três cópias"),
                        (5, "Girar cinco cópias"),
                    ] {
                        self.op_button(ui, &format!("+{n}"), tip, Spin(n), size);
                    }
                });
                title(ui, "Várias cópias com espaço");
                ui.add_enabled_ui(some, |ui| self.copies_beside(ui));
            }
            1 => {
                ui.add_enabled_ui(some, |ui| self.copies_grid(ui));
                self.fill_sheet(ui);
            }
            2 => {
                ui.add_enabled_ui(some, |ui| self.copies_around(ui));
            }
            3 => {
                ui.add_enabled_ui(some, |ui| self.replicate_line(ui));
            }
            _ => return self.path_ui(ui),
        }
        if !some {
            note(ui, "Selecione as peças que vão se repetir.");
        }
    }

    fn fill_sheet(&mut self, ui: &mut Ui) {
        let on = self.object_enabled(ObjectOp::FillPage);
        let tip = "Repete até não caber mais";
        if pictured(ui, Icon::FillSheet, "Encher a folha", tip, on) {
            self.run(|a| a.object(ObjectOp::FillPage));
        }
    }
    /// Cópias em linha reta, em qualquer direção, com prévia.
    fn replicate_line(&mut self, ui: &mut Ui) {
        let c = &mut self.edit.copies;
        amount(ui, "Cópias", &mut c.0, 1. ..=100., "", 0);
        amount(ui, "Distância", &mut c.1, -200. ..=200., "mm", 2);
        amount(ui, "Direção", &mut c.2, 0. ..=360., "°", 1);
        ui.horizontal(|ui| {
            let size = share(ui, 4, 32.);
            for (angle, icon, tip) in [
                (180_f64, Icon::ArrowLeft, "Esquerda"),
                (0., Icon::ArrowRight, "Direita"),
                (270., Icon::ArrowUp, "Acima"),
                (90., Icon::ArrowDown, "Abaixo"),
            ] {
                if icon_tile(ui, icon, tip, true, c.2 == angle, size) {
                    c.2 = angle;
                }
            }
        });
        let spec = *c;
        if self.sel.is_empty() {
            self.drop_ghost();
        } else {
            self.preview(format!("copias {spec:?}"), |a| a.line_copies(spec));
        }
        ui.add_space(4.);
        if primary(ui, "Repetir") {
            self.finish_ghost(true);
        }
    }
    fn line_copies(&self, (count, gap, angle): (f64, f64, f64)) -> Result<Vec<Shape>> {
        let b = self.bbox().context("Selecione as peças para repetir")?;
        let count = count.round().clamp(1., 100.) as usize;
        ensure!(count * self.sel.len() <= 5000, "Limite de 5.000 peças");
        let (sin, cos) = angle.to_radians().sin_cos();
        let d = [cos, sin].map(|v| if v.abs() < 1e-9 { 0. } else { v });
        // Passo em que as caixas deixam de se cobrir, mais a distância pedida.
        let clear = (0..2)
            .filter(|&i| d[i] != 0.)
            .map(|i| b.size()[i] / d[i].abs())
            .fold(f64::INFINITY, f64::min);
        let mut ids = self.available_groups();
        let mut out = Vec::new();
        for k in 1..=count {
            let mut map = std::collections::BTreeMap::new();
            for mut s in self.chosen() {
                let by = (clear + gap) * k as f64;
                s.translate([d[0] * by, d[1] * by]);
                if s.group != 0 {
                    s.group = *map
                        .entry(s.group)
                        .or_insert_with(|| ids.next().unwrap_or(0));
                }
                out.push(s);
            }
        }
        Ok(out)
    }

    // ----- Traço à mão e pontos -----
    pub(super) fn sketch_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(4., 4.);
        if tabs(
            ui,
            &mut self.edit.sketch,
            &[
                (Icon::Sketch, "À mão"),
                (Icon::Ring, "Pontos"),
                (Icon::Photo, "Foto"),
            ],
        ) {
            self.drop_ghost();
        }
        if self.edit.sketch == 2 {
            match self.sel[..] {
                [i] if self.doc.shapes[i].raster.is_some() => self.stipple_panel(ui, i),
                _ => note(ui, "Selecione uma imagem para transformar em pontos."),
            }
            return;
        }
        let ready = !self.sel.is_empty();
        let dots = self.edit.sketch == 1;
        if dots {
            ui.check(&mut self.edit.dots.edge, "Pontos na borda");
            amount(
                ui,
                "Espaçamento",
                &mut self.edit.dots.step,
                0.5..=20.,
                "mm",
                2,
            );
            title(ui, "Pontos no interior");
            let size = share(ui, 5, 40.);
            ui.horizontal_wrapped(|ui| {
                for (i, name) in editing::DOTS.into_iter().enumerate() {
                    let on = self.edit.dots.pattern == i;
                    if tile(ui, name, true, on, size, |p, r, ink| {
                        if i == 0 {
                            sketch_icon(p, r.center(), SketchFill::None, ink);
                        }
                        for q in editing::dot_sample(i, 24., 4.8) {
                            p.circle_filled(
                                r.center() + vec2(q[0] as f32 - 12., q[1] as f32 - 12.),
                                1.2,
                                ink,
                            );
                        }
                    }) {
                        self.edit.dots.pattern = i;
                    }
                }
            });
        } else {
            title(ui, "Borda à mão");
            let size = share(ui, 5, 34.);
            ui.horizontal_wrapped(|ui| {
                for (kind, name) in sketch_fx::EDGES {
                    let on = self.edit.edge == kind;
                    if tile(ui, name, true, on, size, |p, r, ink| {
                        edge_icon(p, r.center(), kind, ink);
                    }) {
                        self.edit.edge = kind;
                    }
                }
            });
            title(ui, "Interior à mão");
            let size = share(ui, 5, 40.);
            ui.horizontal_wrapped(|ui| {
                for (kind, name) in editing::SKETCHES {
                    let on = self.edit.fill == kind;
                    if tile(ui, name, true, on, size, |p, r, ink| {
                        sketch_icon(p, r.center(), kind, ink);
                    }) {
                        self.edit.fill = kind;
                    }
                }
            });
            ui.add_enabled_ui(self.edit.fill != SketchFill::None, |ui| {
                amount(ui, "Espaçamento", &mut self.edit.step, 0.2..=20., "mm", 2);
                amount(ui, "Ângulo", &mut self.edit.angle, 0. ..=360., "°", 1);
            });
            self.sketch_details(ui);
        }
        let s = &self.edit;
        let spec = s.dots;
        let look = sketch_fx::Spec {
            edge: s.edge,
            fill: s.fill,
            step: s.step,
            angle: s.angle,
            look: s.look,
        };
        let chosen = if dots {
            spec.edge || spec.pattern != 0
        } else {
            look.fill != SketchFill::None || look.edge != Edge::None
        };
        if ready && chosen {
            self.preview(format!("{dots} {look:?} {spec:?}"), |a| {
                a.chosen()
                    .iter()
                    .map(|s| {
                        if dots {
                            editing::dotted(s, spec)
                        } else {
                            sketch_fx::apply(s, look)
                        }
                    })
                    .collect()
            });
            self.ghost_error(ui);
        } else {
            self.drop_ghost();
        }
        if let Some(go) = confirm(
            ui,
            ready && chosen,
            "Selecione uma forma e um preenchimento",
        ) {
            if ready && chosen {
                self.finish_ghost(go);
            }
            self.edit.fill = SketchFill::None;
            self.edit.edge = Edge::None;
            self.edit.dots.pattern = 0;
            self.edit.dots.edge = false;
        }
    }
    /// Só mostra as opções que o efeito escolhido usa.
    fn sketch_details(&mut self, ui: &mut Ui) {
        let (edge, fill) = (self.edit.edge, self.edit.fill);
        let any =
            |edges: &[Edge], fills: &[SketchFill]| edges.contains(&edge) || fills.contains(&fill);
        let look = &mut self.edit.look;
        ui.collapsing("Mais opções", |ui| {
            let brush = any(&[Edge::Rough, Edge::Charcoal], &[SketchFill::Charcoal]);
            let curls = any(
                &[Edge::Scribble, Edge::Curly],
                &[SketchFill::Curly, SketchFill::Scribble],
            );
            let loose = any(&[Edge::Scribble], &[SketchFill::Scribble]);
            if brush || any(&[Edge::Plain, Edge::Double], &[]) {
                amount(ui, "Largura", &mut look.width, 0.1..=10., "mm", 2);
            }
            if brush || loose || edge == Edge::Plain {
                amount(ui, "Densidade", &mut look.density, 1. ..=10., "", 0);
            }
            if edge == Edge::Plain {
                amount(ui, "Ondulação", &mut look.waver, 0. ..=100., "%", 0);
            }
            if brush {
                amount(
                    ui,
                    "Comprimento do traço",
                    &mut look.length,
                    1. ..=50.,
                    "mm",
                    2,
                );
                amount(ui, "Abertura", &mut look.splay, 0. ..=60., "°", 1);
                amount(ui, "Curvatura", &mut look.curvature, 0. ..=100., "%", 0);
            }
            if curls {
                amount(
                    ui,
                    "Distância entre laços",
                    &mut look.gap,
                    0.5..=20.,
                    "mm",
                    2,
                );
                amount(ui, "Tamanho do laço", &mut look.size, 0.3..=20., "mm", 2);
            }
            if loose {
                amount(ui, "Aleatoriedade", &mut look.random, 0. ..=100., "%", 0);
            }
            if fill == SketchFill::Stripe {
                amount(ui, "Varredura", &mut look.sweep, 0. ..=179., "°", 1);
            }
            if fill != SketchFill::None {
                amount(
                    ui,
                    "Distância da borda",
                    &mut look.inset,
                    -5. ..=20.,
                    "mm",
                    2,
                );
            }
            if edge == Edge::None && fill == SketchFill::None {
                note(ui, "Escolha uma borda ou um preenchimento.");
            } else if act(ui, "Restaurar").clicked() {
                *look = Default::default();
            }
        });
    }
}

/// Cor da linha ou do preenchimento, quando a peça tem.
fn paint_of(s: &Shape, line: bool) -> Option<Color> {
    match (line, s.fill) {
        (true, true) => s.appearance.edge,
        (true, false) | (false, true) => Some(s.color),
        (false, false) => None,
    }
}

fn edge_icon(p: &egui::Painter, c: egui::Pos2, kind: Edge, ink: Color32) {
    let base: Path = (0..=20)
        .map(|k| {
            let x = f64::from(k) * 2.;
            [x, 3. * (x * 0.16).sin()]
        })
        .collect();
    let thin = Stroke::new(1.1_f32, ink);
    let draw = |path: &Path| {
        p.add(egui::Shape::line(
            path.iter()
                .map(|q| c + vec2(q[0] as f32 - 20., q[1] as f32))
                .collect(),
            thin,
        ));
    };
    if kind == Edge::None {
        p.line_segment([c + vec2(-9., 9.), c + vec2(9., -9.)], thin);
        return;
    }
    let spec = sketch_fx::Spec {
        edge: kind,
        fill: SketchFill::None,
        step: 3.,
        angle: 0.,
        look: sketch_fx::Look {
            width: 5.,
            length: 16.,
            gap: 7.,
            size: 8.,
            splay: 10.,
            ..Default::default()
        },
    };
    if let Ok(s) = sketch_fx::apply(&Shape::new("", vec![base], INK), spec) {
        s.paths.iter().for_each(draw);
    }
}

fn dash_editor(ui: &mut Ui, style: &mut Appearance) {
    let mut pattern = style.dash_pattern();
    let count = pattern.len() / 2;
    let mut remove = None;
    egui::Grid::new("dash-pattern")
        .spacing(vec2(5., 3.))
        .show(ui, |ui| {
            ui.label("Traço (mm)");
            ui.label("Intervalo (mm)");
            ui.end_row();
            for (i, pair) in pattern.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                for value in pair {
                    ui.add(
                        egui::DragValue::new(value)
                            .range(0.01..=1000.)
                            .speed(0.05)
                            .max_decimals(3),
                    );
                }
                if count > 1 && ui.small_button("−").on_hover_text("Remover par").clicked() {
                    remove = Some(2 * i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        pattern.drain(i..i + 2);
    }
    if pattern.len() < 64 && act(ui, "+ Adicionar par").clicked() {
        pattern.extend_from_within(pattern.len() - 2..);
    }
    style.dash = [pattern[0], pattern[1]];
    style.dash_tail = pattern.split_off(2);
}

fn sketch_icon(p: &egui::Painter, c: egui::Pos2, kind: SketchFill, ink: Color32) {
    let r = 12.;
    if kind == SketchFill::Spiral {
        let pts: Vec<_> = (0..90)
            .map(|k| {
                let t = k as f32 * 0.25;
                [t * 0.52 * t.cos(), t * 0.52 * t.sin()]
            })
            .collect();
        stroke(p, c, &pts, ink);
        return;
    }
    let thin = Stroke::new(1.2_f32, ink);
    outline(p, c, 0., 0., 2. * r, 2. * r, ink);
    if kind == SketchFill::Concentric {
        outline(p, c, 0., 0., r * 1.35, r * 1.35, ink);
        outline(p, c, 0., 0., r * 0.7, r * 0.7, ink);
    }
    if matches!(
        kind,
        SketchFill::ZigZag | SketchFill::Curly | SketchFill::Scribble | SketchFill::Charcoal
    ) {
        let side = 2. * f64::from(r) - 2.;
        let square = Shape::new("", vec![Bounds::between([0.; 2], [side; 2]).rect()], INK);
        let spec = sketch_fx::Spec {
            edge: Edge::None,
            fill: kind,
            step: 5.,
            angle: if kind == SketchFill::ZigZag { 35. } else { 0. },
            look: sketch_fx::Look {
                gap: 4.5,
                size: 6.,
                length: 14.,
                density: 1,
                ..Default::default()
            },
        };
        if let Ok(s) = sketch_fx::apply(&square, spec) {
            for path in &s.paths {
                let line = path
                    .iter()
                    .map(|q| c + vec2(q[0] as f32 - r + 1., q[1] as f32 - r + 1.))
                    .collect();
                p.add(egui::Shape::line(line, Stroke::new(1_f32, ink)));
            }
        }
        return;
    }
    if kind == SketchFill::None {
        p.line_segment([c + vec2(-r, r), c + vec2(r, -r)], thin);
    }
    let clip = p.with_clip_rect(Rect::from_center_size(c, Vec2::splat(2. * r)));
    for k in -5..=5 {
        let at = k as f32 * 4.8;
        match kind {
            SketchFill::Grid | SketchFill::Stripe => {
                clip.line_segment([c + vec2(-r, at), c + vec2(r, at)], thin);
                if kind == SketchFill::Grid {
                    clip.line_segment([c + vec2(at, -r), c + vec2(at, r)], thin);
                }
            }
            SketchFill::Cross => {
                let at = at * 1.4;
                clip.line_segment([c + vec2(at - r, -r), c + vec2(at + r, r)], thin);
                clip.line_segment([c + vec2(at + r, -r), c + vec2(at - r, r)], thin);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
        Shape::new(
            "R",
            vec![Bounds::between([x, y], [x + w, y + h]).rect()],
            INK,
        )
    }
    #[test]
    fn preview_never_touches_the_project_until_applied() -> Result<()> {
        let mut a = App::default();
        a.doc.shapes = vec![rect(20., 20., 40., 30.)];
        a.sel = vec![0];
        a.panel = Panel::Design;
        a.desktop.section = Some(sections::PARALELA);
        a.desktop.inspector = true;
        let before = a.doc.clone();
        a.preview("1".into(), |a| {
            Ok(vec![offset_shape(&a.chosen(), 2., false, 2.)?])
        });
        assert_eq!(a.ghost().len(), 1);
        assert_eq!(a.ghost()[0].bbox().size().map(f64::round), [44., 34.]);
        assert!(a.doc == before && a.undo.is_empty());
        a.panel = Panel::Page;
        assert!(a.ghost().is_empty());
        a.panel = Panel::Design;
        a.finish_ghost(false);
        assert!(a.doc == before && a.ghost().is_empty());
        a.preview("1".into(), |a| {
            Ok(vec![offset_shape(&a.chosen(), -2., true, 2.)?])
        });
        a.finish_ghost(true);
        assert_eq!((a.doc.shapes.len(), a.undo.len()), (2, 1));
        assert_eq!(a.doc.shapes[1].bbox().size().map(f64::round), [36., 26.]);
        a.history(true);
        assert!(a.doc == before);
        Ok(())
    }
    #[test]
    fn sharp_and_round_corners_differ() -> Result<()> {
        use geo::Area;
        let s = [rect(0., 0., 20., 20.)];
        let area = |round| -> Result<f64> {
            Ok(offset_shape(&s, 5., round, 2.)?.polygons().unsigned_area())
        };
        assert!((area(false)? - 900.).abs() < 0.1, "{}", area(false)?);
        let round = 400. + 4. * 100. + std::f64::consts::PI * 25.;
        assert!((area(true)? - round).abs() < 1.5, "{}", area(true)?);
        Ok(())
    }
    #[test]
    fn colour_selection_honours_groups_and_media() {
        let mut a = App::default();
        a.doc.size = [100., 100.];
        let mut shapes = vec![
            rect(10., 10., 10., 10.),
            rect(30., 10., 10., 10.),
            rect(200., 10., 10., 10.),
            rect(50., 50., 10., 10.),
        ];
        for s in &mut shapes {
            s.fill = false;
            s.color = [9, 9, 9];
        }
        shapes[1].group = 3;
        shapes[3].fill = true;
        shapes[3].appearance.edge = None;
        a.doc.shapes = shapes;
        assert_eq!(a.by_color(true, [9, 9, 9]), [0, 1]);
        assert_eq!(a.by_color(false, [9, 9, 9]), [3]);
        a.edit.pick_groups = false;
        assert_eq!(a.by_color(true, [9, 9, 9]), [0]);
        a.edit.pick_media = false;
        assert_eq!(a.by_color(true, [9, 9, 9]), [0, 2]);
    }
    #[test]
    fn line_copies_keep_the_gap_and_split_groups() -> Result<()> {
        let mut a = App::default();
        a.doc.shapes = vec![rect(10., 10., 20., 10.), rect(12., 12., 5., 5.)];
        a.doc.shapes.iter_mut().for_each(|s| s.group = 7);
        a.sel = vec![0, 1];
        let right = a.line_copies((2., 3., 0.))?;
        assert_eq!(right.len(), 4);
        assert_eq!(right[0].bbox().min.map(f64::round), [33., 10.]);
        assert_eq!(right[2].bbox().min.map(f64::round), [56., 10.]);
        assert!(right[0].group == right[1].group && right[0].group != 7);
        assert_ne!(right[0].group, right[2].group);
        let down = a.line_copies((1., 0., 90.))?;
        assert_eq!(down[0].bbox().min.map(f64::round), [10., 20.]);
        Ok(())
    }
}
