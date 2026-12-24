// SPDX-License-Identifier: GPL-3.0-or-later
//! Prévia do recorte na tela.
use super::mask::{Stroke, rows};
use super::recipe::Sampler;
use crate::model::Color;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2, vec2};
use image::RgbaImage;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Backdrop {
    #[default]
    Checker,
    White,
    Black,
    Custom,
    /// A foto original esmaecida, para achar o que falta recuperar.
    Ghost,
    Mask,
}
impl Backdrop {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Checker, "Fundo xadrez"),
        (Self::White, "Fundo branco"),
        (Self::Black, "Fundo preto"),
        (Self::Custom, "Fundo de outra cor"),
        (Self::Ghost, "Foto original esmaecida"),
        (Self::Mask, "Só a máscara: branco fica, preto sai"),
    ];
}

/// Posição da imagem na tela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Pontos da tela por pixel da imagem.
    pub zoom: f32,
    /// Pixel da imagem no centro da área.
    pub center: Vec2,
}
impl Camera {
    pub fn fit(rect: Rect, size: Vec2) -> Self {
        let room = (rect.size() - vec2(24., 24.)).max(vec2(20., 20.));
        Self {
            zoom: (room.x / size.x).min(room.y / size.y).min(8.),
            center: size / 2.,
        }
    }
    pub fn image(&self, rect: Rect, p: Pos2) -> [f32; 2] {
        let v = (p - rect.center()) / self.zoom + self.center;
        [v.x, v.y]
    }
    pub fn screen(&self, rect: Rect, [x, y]: [f32; 2]) -> Pos2 {
        rect.center() + (vec2(x, y) - self.center) * self.zoom
    }
    /// Muda o zoom sem tirar do lugar o ponto sob o cursor.
    pub fn zoom_at(&mut self, rect: Rect, p: Pos2, factor: f32) {
        let [x, y] = self.image(rect, p);
        self.zoom = (self.zoom * factor).clamp(0.01, 40.);
        self.center = vec2(x, y) - (p - rect.center()) / self.zoom;
    }
}

pub struct Scene<'a> {
    pub photo: &'a [RgbaImage],
    pub cut: &'a [RgbaImage],
    pub camera: Camera,
    pub backdrop: Backdrop,
    pub color: Color,
    pub fill: Option<Color>,
    /// Parte da largura que mostra a foto original.
    pub compare: Option<f32>,
    /// Traços ainda não calculados.
    pub strokes: Vec<&'a Stroke>,
    /// Marcas do automático, só como cor por cima.
    pub hints: Vec<&'a Stroke>,
    pub around: Color,
    /// Força da cor das marcas, de 0 a 1.
    pub tint: f32,
}
impl Scene<'_> {
    /// Desenha a área visível com `density` pixels por ponto da tela.
    pub fn draw(&self, size: Vec2, density: f32) -> egui::ColorImage {
        let w = ((size.x * density).round() as usize).max(1);
        let h = ((size.y * density).round() as usize).max(1);
        let zoom = self.camera.zoom * density;
        let (photo, cut) = (Sampler::new(self.photo, zoom), Sampler::new(self.cut, zoom));
        let whole = [self.photo[0].width() as f32, self.photo[0].height() as f32];
        let left = self.camera.center.x - w as f32 / 2. / zoom;
        let top = self.camera.center.y - h as f32 / 2. / zoom;
        // Força do pincel por ponto da tela: positiva mantém, negativa apaga.
        let paint = |strokes: &[&Stroke]| {
            let mut force = vec![];
            for s in strokes {
                if force.is_empty() {
                    force = vec![0f32; w * h];
                }
                let on_screen = Stroke {
                    points: s
                        .points
                        .iter()
                        .map(|p| [(p[0] - left) * zoom, (p[1] - top) * zoom])
                        .collect(),
                    radius: s.radius * zoom,
                    ..(*s).clone()
                };
                let goal = if s.keep { 1. } else { -1. };
                on_screen.cover(w, h, |i, v| force[i] += (goal - force[i]) * v);
            }
            force
        };
        let (strokes, hints) = (paint(&self.strokes), paint(&self.hints));
        let split = self.compare.map_or(-1., |v| v * w as f32);
        let mut pixels = vec![Color32::BLACK; w * h];
        rows(&mut pixels, w, |py, row| {
            let y = top + (py as f32 + 0.5) / zoom;
            for (px, out) in row.iter_mut().enumerate() {
                let x = left + (px as f32 + 0.5) / zoom;
                if x < 0. || y < 0. || x >= whole[0] || y >= whole[1] {
                    *out = Color32::from_rgb(self.around[0], self.around[1], self.around[2]);
                    continue;
                }
                let cell = ((px as f32 / density / 9.) as usize
                    + (py as f32 / density / 9.) as usize)
                    .is_multiple_of(2);
                let old = photo.at(x, y);
                let original = (px as f32) < split;
                let mut top = if original { old } else { cut.at(x, y) };
                if !original {
                    if let Some(v) = strokes.get(py * w + px).filter(|v| **v != 0.) {
                        let goal = if *v > 0. { old } else { [0.; 4] };
                        top = std::array::from_fn(|i| top[i] + (goal[i] - top[i]) * v.abs());
                    }
                    if let Some(fill) = self.fill
                        && self.backdrop != Backdrop::Mask
                    {
                        let gap = ((old[3] - top[3]) / 255.).max(0.);
                        for i in 0..3 {
                            top[i] += f32::from(fill[i]) * gap;
                        }
                        top[3] = top[3].max(old[3]);
                    }
                }
                let rest = 1. - top[3] / 255.;
                let mut color: [f32; 3] = if self.backdrop == Backdrop::Mask && !original {
                    [top[3]; 3]
                } else {
                    let under: [f32; 3] = match self.backdrop {
                        Backdrop::Custom => self.color.map(f32::from),
                        Backdrop::White => [255.; 3],
                        Backdrop::Black => [0.; 3],
                        Backdrop::Ghost => {
                            let base = if cell { 228. } else { 212. };
                            std::array::from_fn(|i| {
                                base * (1. - 0.3 * old[3] / 255.) + old[i] * 0.3
                            })
                        }
                        _ => [if cell { 255. } else { 214. }; 3],
                    };
                    std::array::from_fn(|i| top[i] + under[i] * rest)
                };
                if let Some(v) = hints.get(py * w + px).filter(|v| **v != 0.)
                    && !original
                {
                    let tint = if *v > 0. {
                        [20., 190., 90.]
                    } else {
                        [235., 50., 60.]
                    };
                    let k = self.tint * v.abs();
                    color = std::array::from_fn(|i| color[i] + (tint[i] - color[i]) * k);
                }
                let [r, g, b] = color.map(|v| v.round().clamp(0., 255.) as u8);
                *out = Color32::from_rgb(r, g, b);
            }
        });
        egui::ColorImage {
            size: [w, h],
            pixels,
        }
    }
}
