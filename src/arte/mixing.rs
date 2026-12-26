// SPDX-License-Identifier: GPL-3.0-or-later
//! Misturas e ajustes que ficaram no Desenhar. A conta depende do que está embaixo, então é
//! refeita fora da tela sempre que uma peça de baixo, ou a própria, muda.
use super::objects;
use crate::App;
use crate::model::{Pt, Shape};
use eframe::egui;
use std::{sync::Arc, thread::JoinHandle};

/// Resolução da prévia. Impressão e exportação usam a da imagem.
const DPI: u32 = 110;

#[derive(Clone, PartialEq)]
struct Ask {
    shape: Shape,
    below: Vec<Shape>,
    size: Pt,
}
pub(crate) struct Mix {
    ask: Ask,
    made: Option<Shape>,
    job: Option<JoinHandle<Option<Shape>>>,
    /// Pedido que a conta em curso atende.
    doing: Option<Ask>,
    seen: bool,
}
impl Mix {
    /// O resultado para esta peça, mesmo que ainda seja o de um instante atrás.
    pub fn shown(&self, s: &Shape) -> Option<&Shape> {
        let same = |a: &Shape| match (&a.raster, &s.raster) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        self.made.as_ref().filter(|_| same(&self.ask.shape))
    }
}
impl App {
    /// Confere cada mistura à vista. Devolve logo; o resultado chega em outro quadro.
    pub(crate) fn sync_mixes(&mut self, ctx: &egui::Context) {
        let mut list = std::mem::take(&mut self.arte.mixes);
        list.iter_mut().for_each(|m| m.seen = false);
        for b in 0..self.doc.board_count() {
            let shapes = self.doc.board_shapes(b);
            let size = self.doc.board_size(b);
            for (i, s) in shapes.iter().enumerate() {
                if s.hidden || !s.mixes() {
                    continue;
                }
                let area = s.frame().pad(5.);
                let near = |o: &&Shape| {
                    let c = o.frame();
                    !o.hidden && (0..2).all(|i| c.min[i] <= area.max[i] && c.max[i] >= area.min[i])
                };
                let same = |m: &&mut Mix| {
                    !m.seen
                        && match (&m.ask.shape.raster, &s.raster) {
                            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                            _ => false,
                        }
                };
                let below = shapes[..i].iter().filter(near);
                if let Some(m) = list.iter_mut().find(same) {
                    m.seen = true;
                    let still = m.ask.size == size
                        && m.ask.shape == *s
                        && m.ask.below.iter().eq(below.clone());
                    if !still {
                        m.ask = Ask {
                            shape: s.clone(),
                            below: below.cloned().collect(),
                            size,
                        };
                    }
                    continue;
                }
                list.push(Mix {
                    ask: Ask {
                        shape: s.clone(),
                        below: below.cloned().collect(),
                        size,
                    },
                    made: None,
                    job: None,
                    doing: None,
                    seen: true,
                });
            }
        }
        list.retain(|m| m.seen);
        for m in &mut list {
            if m.job.as_ref().is_some_and(|j| j.is_finished())
                && let Some(job) = m.job.take()
            {
                m.made = job.join().unwrap_or_default();
            }
            if m.job.is_none() && m.doing.as_ref() != Some(&m.ask) {
                m.doing = Some(m.ask.clone());
                let (ask, ctx) = (m.ask.clone(), ctx.clone());
                m.job = Some(std::thread::spawn(move || {
                    // Uma mistura em cima de outra conta com a de baixo já pronta.
                    let mut below = ask.below;
                    for i in 0..below.len() {
                        if below[i].mixes() {
                            match objects::mixed(&below[..i], &below[i], ask.size, DPI) {
                                Some(s) => below[i] = s,
                                None => below[i].hidden = true,
                            }
                        }
                    }
                    let made = objects::mixed(&below, &ask.shape, ask.size, DPI);
                    ctx.request_repaint();
                    made
                }));
            }
        }
        self.images.extra = (list.iter())
            .filter_map(|m| m.made.as_ref()?.raster.clone())
            .collect();
        self.arte.mixes = list;
    }
    /// O que desenhar no lugar de uma mistura. `None` para uma peça comum.
    pub(crate) fn mixed_view(&self, s: &Shape) -> Option<Option<&Shape>> {
        s.mixes()
            .then(|| self.arte.mixes.iter().find_map(|m| m.shown(s)))
    }
}
