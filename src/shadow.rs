// SPDX-License-Identifier: GPL-3.0-or-later
//! Sombra viva: fica guardada na peça e só vira forma ao imprimir, exportar ou liberar.
use super::*;
use crate::picture::Picture;
use geo::BooleanOps;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, sync::Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shadow {
    /// Deslocamento em milímetros.
    pub offset: Pt,
    pub transparency: u8,
    pub color: Color,
    /// Presa à peça: o deslocamento gira junto. Falso mantém a direção da luz.
    pub fixed: bool,
    /// Ângulo da peça quando a sombra fixa foi criada.
    pub base: f64,
    /// O corte contorna a peça e a sombra.
    pub cut: bool,
}
impl Default for Shadow {
    fn default() -> Self {
        Self {
            offset: [4., 2.],
            transparency: 65,
            color: [0; 3],
            fixed: false,
            base: 0.,
            cut: true,
        }
    }
}
impl Shadow {
    pub fn valid(&self) -> bool {
        self.offset.iter().all(|v| v.abs() <= 1000.)
            && self.transparency <= 100
            && self.base.is_finite()
    }
    /// Deslocamento na página para uma peça girada em `angle` graus.
    pub fn at(&self, angle: f64) -> Pt {
        self.turned(self.offset, angle - self.base)
    }
    /// Muda o deslocamento para que ele fique em `page` na página.
    pub fn put(&mut self, page: Pt, angle: f64) {
        self.offset = self
            .turned(page, self.base - angle)
            .map(|v| v.clamp(-1000., 1000.));
    }
    fn turned(&self, [x, y]: Pt, degrees: f64) -> Pt {
        if !self.fixed {
            return [x, y];
        }
        let (s, c) = degrees.to_radians().sin_cos();
        [c * x - s * y, s * x + c * y]
    }
}

/// Silhueta de uma imagem em uma cor só, com a transparência original.
pub(crate) fn solid_shape(data: &Arc<Picture>, [r, g, b]: Color) -> Arc<Picture> {
    let data = data.clone();
    Arc::new(Picture::later(data.heavy(), move || {
        let mut img = images::decode(&data).ok()?;
        for p in img.pixels_mut() {
            *p = image::Rgba([r, g, b, p[3]]);
        }
        Some(img)
    }))
}
/// Silhueta branca para a tela, que a pinta na cor da sombra.
pub fn stencil(data: &Arc<Picture>) -> Option<Arc<Picture>> {
    static MADE: Mutex<Vec<(Arc<Picture>, Arc<Picture>)>> = Mutex::new(Vec::new());
    let mut made = MADE.lock().ok()?;
    if let Some((_, white)) = made.iter().find(|(d, _)| Arc::ptr_eq(d, data)) {
        return Some(white.clone());
    }
    // Solta as imagens que só este cache ainda segura.
    made.retain(|(d, _)| Arc::strong_count(d) > 1);
    let white = solid_shape(data, [255; 3]);
    made.push((data.clone(), white.clone()));
    Some(white)
}

impl Shape {
    fn shade(
        &self,
        raster: impl FnOnce(&Arc<Picture>, Color) -> Option<Arc<Picture>>,
    ) -> Option<Self> {
        let shadow = self.appearance.shadow?;
        let mut out = self.clone();
        if let Some(data) = &self.raster {
            out.raster = Some(raster(data, shadow.color)?);
        }
        let old = &self.appearance;
        out.appearance = if self.raster.is_some() || self.paths.iter().all(closed) {
            out.fill = true;
            Default::default()
        } else {
            // Uma linha aberta projeta a própria linha.
            out.fill = false;
            Appearance {
                width: old.width,
                dashed: old.dashed,
                dash: old.dash,
                dash_tail: old.dash_tail.clone(),
                cap: old.cap,
                join: old.join,
                ..Default::default()
            }
        };
        out.appearance.opacity = 100 - shadow.transparency.min(100);
        out.color = shadow.color;
        out.text = None;
        out.image_field = None;
        out.embroidery_thread = None;
        out.action = Action::Print;
        out.send_outline = false;
        out.name = "Sombra".into();
        out.translate(shadow.at(self.angle));
        Some(out)
    }
    /// A sombra como peça comum, já com a cor na imagem.
    pub fn shadow_shape(&self) -> Option<Self> {
        self.shade(|data, color| Some(solid_shape(data, color)))
    }
    /// A sombra para a tela. A imagem vem em branco, para receber a cor ao desenhar.
    pub fn shadow_view(&self) -> Option<Self> {
        self.shade(|data, _| stencil(data))
    }
}
/// Troca cada sombra viva por uma peça logo atrás da original, e o contorno de cada imagem
/// por uma linha própria.
pub fn cast(doc: &Doc) -> Cow<'_, Doc> {
    crate::looks::spread(shades(doc))
}
fn shades(doc: &Doc) -> Cow<'_, Doc> {
    let plain = |s: &Shape| {
        s.appearance.shadow.is_none() && (s.raster.is_none() || s.appearance.edge.is_none())
    };
    if doc.shapes.iter().all(plain) {
        return Cow::Borrowed(doc);
    }
    let mut page = doc.clone();
    page.shapes = std::mem::take(&mut page.shapes)
        .into_iter()
        .flat_map(|mut s| {
            let shade = s.shadow_shape();
            s.appearance.shadow = None;
            let line = s.picture_line(true);
            if line.is_some() {
                s.appearance.edge = None;
            }
            let behind = s.appearance.behind;
            let (under, over) = if behind { (line, None) } else { (None, line) };
            (shade.into_iter().chain(under)).chain([s]).chain(over)
        })
        .collect();
    Cow::Owned(page)
}
/// Passa o corte para o contorno externo da peça com a sombra.
pub fn cut_around(mut doc: Cow<'_, Doc>) -> Cow<'_, Doc> {
    let wanted = |s: &Shape| {
        s.appearance.shadow.is_some_and(|w| w.cut)
            && s.action == Action::Cut
            && !s.hidden
            && s.raster.is_none()
            && s.paths.iter().all(closed)
    };
    if !doc.shapes.iter().any(wanted) {
        return doc;
    }
    for s in doc.to_mut().shapes.iter_mut().filter(|s| wanted(s)) {
        let Some(shade) = s.shadow_shape() else {
            continue;
        };
        let area = s.polygons().union(&shade.polygons());
        s.paths = area
            .0
            .iter()
            .map(|p| p.exterior().0.iter().map(|q| [q.x, q.y]).collect())
            .collect();
        s.curves.clear();
        s.text = None;
        s.appearance.shadow = None;
    }
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    fn art() -> Shape {
        let mut s = Shape::new(
            "Arte",
            vec![Bounds::between([20.; 2], [40.; 2]).rect()],
            [255, 0, 0],
        );
        s.fill = true;
        s.appearance.shadow = Some(Shadow {
            offset: [10., 0.],
            transparency: 0,
            ..Default::default()
        });
        s
    }
    #[test]
    fn shadow_prints_behind_and_cut_can_follow_it() -> Result<()> {
        let mut doc = Doc {
            size: [100.; 2],
            shapes: vec![art()],
            ..Default::default()
        };
        let png = |d: &Doc| -> Result<_> {
            Ok(image::load_from_memory(&output::encode(d, "png", 254)?)?.into_rgba8())
        };
        let img = png(&doc)?;
        assert_eq!(img.get_pixel(300, 300).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(450, 300).0, [0, 0, 0, 255]);
        assert_eq!(img.get_pixel(550, 300)[3], 0);
        assert!(output::svg(&doc).matches("<path").count() == 2);
        // Um caminho de corte só, em volta das duas.
        let cut = cut_around(Cow::Borrowed(&doc));
        assert_eq!(bounds(&cut.shapes).unwrap().max, [50., 40.]);
        assert_eq!(output::cut_paths(&cut).len(), 1);
        doc.shapes[0].appearance.shadow.as_mut().unwrap().cut = false;
        let cut = cut_around(Cow::Borrowed(&doc));
        assert_eq!(bounds(&cut.shapes).unwrap().max, [40.; 2]);
        // Projetos antigos não mudam, e o novo guarda tudo.
        let saved = output::encode(&doc, output::PROJECT_EXT, 96)?;
        assert_eq!(serde_json::from_slice::<Doc>(&saved)?, doc);
        doc.shapes[0].appearance.shadow = None;
        assert!(!serde_json::to_string(&doc)?.contains("shadow"));
        Ok(())
    }
    #[test]
    fn fixed_shadow_turns_with_the_piece() {
        let mut s = art();
        s.rotate([30.; 2], 90.);
        let at = |s: &Shape| s.shadow_shape().unwrap().bbox().center();
        assert!(distance(at(&s), [40., 30.]) < 1e-6);
        s.appearance.shadow.as_mut().unwrap().fixed = true;
        assert!(distance(at(&s), [30., 40.]) < 1e-6);
        let mut w = s.appearance.shadow.unwrap();
        w.put([3., 7.], s.angle);
        assert!(distance(w.at(s.angle), [3., 7.]) < 1e-9);
    }
    #[test]
    fn photo_shadow_keeps_its_transparency() -> Result<()> {
        let mut img = image::RgbaImage::from_pixel(8, 8, image::Rgba([9, 200, 9, 255]));
        img.put_pixel(0, 0, image::Rgba([0; 4]));
        let frame = Bounds::between([10.; 2], [18.; 2]);
        let mut s =
            images::raster_shape(&Shape::new("Foto", vec![frame.rect()], INK), &img, frame)?;
        s.appearance.shadow = Some(Shadow {
            color: [1, 2, 3],
            ..Default::default()
        });
        let shade = s.shadow_shape().unwrap();
        let out = images::decode(shade.raster.as_ref().unwrap())?;
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(out.get_pixel(4, 4).0, [1, 2, 3, 255]);
        let [a, b] = [(); 2].map(|()| s.shadow_view().unwrap().raster.unwrap());
        assert!(Arc::ptr_eq(&a, &b));
        Ok(())
    }
}
