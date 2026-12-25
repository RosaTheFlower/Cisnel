// SPDX-License-Identifier: GPL-3.0-or-later
//! A marca: um cisne de papel dobrado, em seis faces.
use crate::theme;
use eframe::egui::{Color32, Painter, Rect, Shape, Stroke, vec2};

/// Papel de cada face: bico, luz ou sombra.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Face {
    Beak,
    Light,
    Shade,
}
/// As faces em uma grade de 120, em sentido horário.
pub(crate) const PIECES: [(Face, [[f32; 2]; 3]); 6] = [
    (Face::Beak, [[5., 41.], [37., 12.], [44., 31.]]),
    (Face::Light, [[37., 12.], [65., 47.], [44., 31.]]),
    (Face::Shade, [[44., 31.], [65., 47.], [28., 86.]]),
    (Face::Light, [[63., 50.], [60., 110.], [28., 86.]]),
    (Face::Shade, [[67., 52.], [88., 78.], [64., 110.]]),
    (Face::Light, [[67., 52.], [115., 34.], [88., 78.]]),
];

pub(crate) fn paint(p: &Painter, rect: Rect) {
    let c = theme::of(p.ctx());
    let k = rect.width().min(rect.height()) / 120.;
    let origin = rect.center() - vec2(60., 61.) * k;
    for (face, points) in PIECES {
        let points = points.map(|[x, y]| origin + vec2(x, y) * k);
        let color: Color32 = c.marca[face as usize];
        p.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
    }
}
