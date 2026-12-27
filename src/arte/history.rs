// SPDX-License-Identifier: GPL-3.0-or-later
//! Janelas do histórico e do histograma.
use super::pixels::Area;
use super::trial::row_back;
use super::{Art, compose};
use crate::App;
use crate::model::Doc;
use crate::theme::t;
use crate::ui::note;
use eframe::egui::{self, Align2, Color32, FontId, Sense, Stroke, StrokeKind, pos2, vec2};
use std::{sync::Arc, thread::JoinHandle};

/// Nomes dos passos, guardados enquanto os documentos são os mesmos.
#[derive(Default)]
pub(crate) struct Steps(Vec<(usize, usize, String)>);
/// Quantos pontos há em cada tom: vermelho, verde, azul e brilho.
type Bars = Box<[[f32; 256]; 4]>;
#[derive(Default)]
pub(crate) struct Histogram {
    pub open: bool,
    made: Option<(Arc<Art>, Bars)>,
    job: Option<(Arc<Art>, JoinHandle<Bars>)>,
}
/// O que mudou de um momento para o outro, em poucas palavras.
fn describe(a: &Doc, b: &Doc) -> String {
    if a.board_id(a.board()) != b.board_id(b.board()) {
        return "Outra prancheta".into();
    }
    if a.size != b.size {
        return "Tamanho da folha".into();
    }
    let (Some(x), Some(y)) = (&a.art, &b.art) else {
        return if a.art.is_some() != b.art.is_some() {
            "Peças do Desenhar"
        } else {
            "Mudança no Desenhar"
        }
        .into();
    };
    if x.dpi != y.dpi {
        return "Resolução".into();
    }
    let new: Vec<_> = y.layers.iter().filter(|l| x.get(l.id).is_none()).collect();
    let gone: Vec<_> = x.layers.iter().filter(|l| y.get(l.id).is_none()).collect();
    match (&new[..], &gone[..]) {
        ([one], []) if one.group => return format!("Agrupar em {}", one.name),
        ([one], []) => return format!("Camada nova: {}", one.name),
        ([], [one]) => return format!("Excluir {}", one.name),
        ([one], _) => return format!("Juntar em {}", one.name),
        ([], [_, ..]) => return "Excluir camadas".into(),
        ([_, ..], _) => return "Camadas novas".into(),
        _ => {}
    }
    for l in &y.layers {
        let Some(o) = x.get(l.id).filter(|o| *o != l) else {
            continue;
        };
        let name = &l.name;
        let mask = |l: &super::Layer| l.mask.as_ref().map(|m| m.on);
        return if o.pixels != l.pixels && l.object.is_none() {
            format!("Pintar em {name}")
        } else if o.object != l.object {
            format!("Mudar {name}")
        } else if o.offset != l.offset {
            format!("Mover {name}")
        } else if mask(o) != mask(l) || o.mask != l.mask {
            format!("Máscara de {name}")
        } else if o.effects != l.effects {
            format!("Efeitos de {name}")
        } else if o.name != l.name {
            format!("Renomear para {name}")
        } else if o.hidden != l.hidden {
            format!("{} {name}", if l.hidden { "Ocultar" } else { "Mostrar" })
        } else if o.parent != l.parent {
            format!("Mudar {name} de grupo")
        } else {
            format!("Aparência de {name}")
        };
    }
    "Ordem das camadas".into()
}
impl App {
    pub(super) fn history_window(&mut self, ctx: &egui::Context) {
        if !self.arte.history {
            return;
        }
        // Momentos do mais antigo ao mais novo; o do meio é o de agora.
        let list: Vec<Option<Arc<Doc>>> = (self.undo.iter().cloned().map(Some))
            .chain([None])
            .chain(self.redo.iter().rev().cloned().map(Some))
            .collect();
        let now = self.undo.len();
        let key = |i: usize| list[i].as_ref().map_or(0, |d| Arc::as_ptr(d) as usize);
        let art = self.doc.art.as_ref().map_or(0, |a| Arc::as_ptr(a) as usize);
        let mut names = vec!["Começo".to_owned()];
        let mut kept = vec![];
        for i in 1..list.len() {
            // O momento de agora muda sem mudar de endereço, então a arte entra na conta.
            let k = |i: usize| if i == now { art } else { key(i) };
            let (a, b) = (k(i - 1), k(i));
            let old = self.arte.steps.0.iter().find(|s| (s.0, s.1) == (a, b));
            let name = match old {
                Some(s) if self.arte.gesture.is_some() || i != now => s.2.clone(),
                _ => {
                    let d = |i: usize| list[i].as_deref().unwrap_or(&self.doc);
                    describe(d(i - 1), d(i))
                }
            };
            kept.push((a, b, name.clone()));
            names.push(name);
        }
        self.arte.steps.0 = kept;
        let mut go = None;
        let mut open = true;
        let screen = ctx.screen_rect();
        egui::Window::new("Histórico")
            .open(&mut open)
            .default_pos(pos2(screen.left() + 120., 150.))
            .default_size(vec2(250., 320.))
            .show(ctx, |ui| {
                crate::shell::chrome(ui);
                note(
                    ui,
                    "Clique volta ao momento. O pincel marca de onde o Pincel do histórico copia.",
                );
                let tall = (screen.height() - 330.).clamp(100., 480.);
                egui::ScrollArea::vertical()
                    .max_height(tall)
                    .auto_shrink([false, true])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        for (i, name) in names.iter().enumerate() {
                            let size = vec2(ui.available_width(), 26.);
                            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                            let id = ui.id().with(("momento", i));
                            let mark = egui::Rect::from_min_size(r.min, vec2(26., 26.));
                            let body = egui::Rect::from_min_max(mark.right_top(), r.max);
                            let res = ui.interact(body, id, Sense::click());
                            crate::help::info(&res, || {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::SelectableLabel,
                                    true,
                                    i == now,
                                    name,
                                )
                            });
                            row_back(ui, r, i == now, res.hovered());
                            let c = t(ui);
                            let ink = if i > now { c.apoio } else { c.tinta };
                            ui.painter().text(
                                body.left_center() + vec2(6., 0.),
                                Align2::LEFT_CENTER,
                                name,
                                FontId::proportional(13.),
                                ink,
                            );
                            if res.clicked() {
                                go = Some(i);
                            }
                            let pick = ui.interact(mark, id.with("fonte"), Sense::click());
                            let tip = "Copiar deste momento com o Pincel do histórico";
                            crate::help::info(&pick, || {
                                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip)
                            });
                            let on = match (&self.arte.past, &list[i]) {
                                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                                (None, _) => i == 0 && now > 0,
                                _ => false,
                            };
                            if on || pick.hovered() {
                                let ink = if on { c.primaria } else { c.apoio };
                                let icon = crate::icons::Icon::PastBrush;
                                crate::icons::paint(ui.painter(), mark.center(), 16., icon, ink);
                            }
                            if pick.on_hover_text(tip).clicked() {
                                self.arte.past.clone_from(&list[i]);
                            }
                        }
                    });
            });
        self.arte.history = open;
        if let Some(i) = go {
            self.finish_turn(true);
            for _ in i..now {
                self.history(true);
            }
            for _ in now..i {
                self.history(false);
            }
        }
    }
    pub(super) fn histogram_window(&mut self, ctx: &egui::Context) {
        if !self.arte.histogram.open {
            return;
        }
        let art = self.art_now();
        let canvas = art.canvas(self.doc.size);
        let idle = self.arte.gesture.is_none();
        let h = &mut self.arte.histogram;
        if h.job.as_ref().is_some_and(|j| j.1.is_finished())
            && let Some((a, job)) = h.job.take()
            && let Ok(bins) = job.join()
        {
            h.made = Some((a, bins));
        }
        let fresh = h.made.as_ref().is_some_and(|m| Arc::ptr_eq(&m.0, &art));
        if !fresh && h.job.is_none() && idle {
            let (own, ctx) = (art.clone(), ctx.clone());
            let job = std::thread::spawn(move || {
                let out = count(&own, canvas);
                ctx.request_repaint();
                out
            });
            h.job = Some((art, job));
        }
        let mut open = true;
        egui::Window::new("Histograma")
            .open(&mut open)
            .resizable(false)
            .default_pos(pos2(ctx.screen_rect().left() + 120., 480.))
            .show(ctx, |ui| {
                crate::shell::chrome(ui);
                let (r, _) = ui.allocate_exact_size(vec2(258., 120.), Sense::hover());
                let c = t(ui);
                let p = ui.painter_at(r);
                let edge = Stroke::new(1_f32, c.borda);
                p.rect(r, 0., c.elevado, edge, StrokeKind::Inside);
                let Some((_, bins)) = &h.made else {
                    return;
                };
                let inks = [
                    Color32::from_rgba_unmultiplied(230, 60, 60, 110),
                    Color32::from_rgba_unmultiplied(60, 190, 90, 110),
                    Color32::from_rgba_unmultiplied(80, 120, 240, 110),
                    c.tinta.gamma_multiply(0.55),
                ];
                for (line, ink) in bins.iter().zip(inks) {
                    let mut m = egui::Mesh::default();
                    for (i, v) in line.iter().enumerate() {
                        let x = r.left() + 1. + i as f32;
                        let top = r.bottom() - v * (r.height() - 6.);
                        let bar = egui::Rect::from_min_max(pos2(x, top), pos2(x + 1., r.bottom()));
                        m.add_colored_rect(bar, ink);
                    }
                    p.add(m);
                }
                note(ui, "Escuro à esquerda, claro à direita.");
            });
        self.arte.histogram.open = open;
    }
}
/// Quantos pontos há de cada tom, de 0 a 1 em relação ao mais comum.
fn count(art: &Art, [w, h]: [i32; 2]) -> Bars {
    let mut bins = Box::new([[0_f32; 256]; 4]);
    // Uma linha a cada quatro já dá a mesma figura.
    let rows: Vec<Area> = (0..h)
        .step_by(4)
        .map(|y| Area::new(0, y, w, y + 1))
        .collect();
    for px in compose::share(&rows, |&a| compose::part(art, a)) {
        for p in px.as_chunks::<4>().0.iter().filter(|p| p[3] > 0) {
            for i in 0..3 {
                bins[i][usize::from(p[i])] += 1.;
            }
            let y = super::blend::luma([p[0], p[1], p[2]].map(f32::from));
            bins[3][(y as usize).min(255)] += 1.;
        }
    }
    // As pontas costumam ter um pico que esconderia o resto.
    let most = (bins.iter())
        .flat_map(|b| b[2..254].iter().copied())
        .fold(1., f32::max);
    for v in bins.iter_mut().flatten() {
        *v = (*v / most).min(1.).sqrt();
    }
    bins
}

#[test]
fn steps_have_names() {
    let base = Doc {
        art: Some(Arc::new(Art::new(100))),
        ..Doc::default()
    };
    let with = |f: &dyn Fn(&mut Art)| {
        let mut d = base.clone();
        f(Arc::make_mut(d.art.as_mut().unwrap()));
        d
    };
    let say = |f: &dyn Fn(&mut Art)| describe(&base, &with(f));
    assert_eq!(
        say(&|a| a.layers[0].pixels.fill(Area::new(0, 0, 5, 5), [1; 4])),
        "Pintar em Camada 1"
    );
    assert_eq!(say(&|a| a.layers[0].offset = [3, 0]), "Mover Camada 1");
    assert_eq!(say(&|a| a.layers[0].hidden = true), "Ocultar Camada 1");
    let new = say(&|a| _ = a.insert(super::Layer::new(0, "Fundo")));
    assert_eq!(new, "Camada nova: Fundo");
}
