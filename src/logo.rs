// SPDX-License-Identifier: GPL-3.0-or-later
//! A marca: um quadrado cortado em três pedaços por um corte inclinado e outro vertical.
use crate::theme::{SELECAO, TRENA};
use eframe::egui::{Color32, Painter, Rect, Shape, Stroke, vec2};

/// Pedaços em uma grade de 64 × 64, em sentido horário.
pub(crate) const PIECES: [(Color32, [[f32; 2]; 4]); 3] = [
    (SELECAO, [[4., 4.], [60., 4.], [60., 22.], [4., 42.]]),
    (TRENA, [[60., 29.], [60., 60.], [33., 60.], [33., 38.6]]),
    (SELECAO, [[4., 49.], [26., 41.], [26., 60.], [4., 60.]]),
];

pub(crate) fn paint(p: &Painter, rect: Rect) {
    let k = rect.width().min(rect.height()) / 64.;
    let origin = rect.center() - vec2(32., 32.) * k;
    for (color, points) in PIECES {
        let points = points.map(|[x, y]| origin + vec2(x, y) * k);
        p.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
    }
}
