// SPDX-License-Identifier: GPL-3.0-or-later
//! Ajustes e sombra: sete efeitos de imagem, um por vez, com prévia na própria página,
//! e a sombra viva da peça.
use super::edit_sections::{amount, choice, confirm, share, tabs, title, wide};
use super::*;
use crate::icons::Icon;
use crate::image_effects::{EFFECTS, Effect};
use egui::TextureHandle;

#[derive(Default)]
pub(crate) struct State {
    effect: Effect,
    /// Seleção à qual a prévia pertence.
    target: Vec<usize>,
    /// Imagem original reduzida, para o controle responder sem atraso.
    small: Vec<(Arc<crate::picture::Picture>, image::RgbaImage)>,
    shown: Vec<(Arc<crate::picture::Picture>, Effect, TextureHandle)>,
    /// Aba Sombra aberta.
    shadow: bool,
    /// Alça da sombra visível na página.
    knob: bool,
}

#[cfg(test)]
impl State {
    pub(crate) fn shadow_tab_for_test(&mut self) {
        self.shadow = true;
    }
}
/// Desenho de cada efeito, na ordem de `EFFECTS`, e o da sombra por último.
const ICONS: [Icon; EFFECTS.len() + 1] = [
    Icon::Gray,
    Icon::Hue,
    Icon::Light,
    Icon::Gamma,
    Icon::Invert,
    Icon::Sepia,
    Icon::Balance,
    Icon::Shadow,
];

impl App {
    /// Peças da seleção que aceitam efeito: imagens e preenchimentos em degradê.
    fn effect_targets(&self) -> Vec<usize> {
        self.sel
            .iter()
            .copied()
            .filter(|&i| {
                self.doc.shapes.get(i).is_some_and(|s| {
                    !s.locked && (s.raster.is_some() || (s.fill && s.appearance.gradient.is_some()))
                })
            })
            .collect()
    }

    pub(super) fn effects(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        if self.fx.target != self.sel {
            self.fx.target.clone_from(&self.sel);
            self.fx.effect = Effect::new(self.fx.effect.kind);
        }
        let mut kind = if self.fx.shadow {
            EFFECTS.len()
        } else {
            self.fx.effect.kind
        };
        let names = EFFECTS.iter().map(|e| e.0).chain(["Sombra"]);
        let items: Vec<_> = ICONS.into_iter().zip(names).collect();
        if tabs(ui, &mut kind, &items) {
            self.fx.shadow = kind == EFFECTS.len();
            self.fx.knob = false;
            self.fx.effect = Effect::new(if self.fx.shadow { 0 } else { kind });
        }
        if self.fx.shadow {
            return self.shadow_tab(ui);
        }
        let rows = EFFECTS[self.fx.effect.kind].1;
        for (value, (label, lo, hi)) in self.fx.effect.values.iter_mut().zip(rows) {
            let range = f64::from(*lo)..=f64::from(*hi);
            amount(ui, label, value, range, "", 1);
        }
        let targets = self.effect_targets();
        let hint = if targets.is_empty() {
            "Selecione uma imagem ou um preenchimento em degradê"
        } else {
            ""
        };
        match confirm(ui, !targets.is_empty(), hint) {
            Some(true) => self.run(|a| a.apply_effect(&targets)),
            Some(false) => self.fx.effect = Effect::new(self.fx.effect.kind),
            None => {}
        }
        if targets.is_empty() {
            note(ui, "Selecione uma imagem ou um preenchimento em degradê.");
        }
    }

    /// Muda a sombra das peças marcadas.
    fn set_shadow(&mut self, edit: impl Fn(&mut Shape)) {
        self.checkpoint();
        for &i in &self.sel {
            let s = &mut self.doc.shapes[i];
            if !s.locked {
                edit(s);
            }
        }
    }

    fn shadow_tab(&mut self, ui: &mut Ui) {
        let first = self
            .sel
            .iter()
            .copied()
            .find(|&i| !self.doc.shapes[i].locked);
        let now = first.and_then(|i| self.doc.shapes[i].appearance.shadow);
        let mut next = now.unwrap_or_default();
        let on = now.is_some();
        let current = now.map_or(0, |w| 1 + usize::from(w.fixed));
        let mut wanted = current;
        ui.add_enabled_ui(first.is_some(), |ui| {
            choice(
                ui,
                &mut wanted,
                &[(0, "Sem sombra"), (1, "Luz parada"), (2, "Gira com a peça")],
            );
        });
        note(
            ui,
            match current {
                _ if first.is_none() => "Selecione uma peça.",
                1 => "A sombra cai sempre para o mesmo lado, mesmo girando a peça.",
                2 => "A sombra acompanha a peça quando ela gira.",
                _ => "Escolha como a sombra se comporta.",
            },
        );
        if wanted != current {
            self.set_shadow(|s| {
                s.appearance.shadow = (wanted > 0).then(|| {
                    let mut w = s.appearance.shadow.unwrap_or_default();
                    // A sombra não sai do lugar ao trocar de tipo.
                    let page = w.at(s.angle);
                    (w.fixed, w.base) = (wanted == 2, s.angle);
                    w.put(page, s.angle);
                    w
                });
            });
            self.fx.knob &= wanted > 0;
            return;
        }
        ui.add_enabled_ui(on, |ui| {
            title(ui, "Posição");
            amount(
                ui,
                "Para o lado",
                &mut next.offset[0],
                -100. ..=100.,
                "mm",
                1,
            );
            amount(
                ui,
                "Para baixo",
                &mut next.offset[1],
                -100. ..=100.,
                "mm",
                1,
            );
            ui.horizontal(|ui| {
                let half = share(ui, 2, 32.);
                let label = if self.fx.knob {
                    "Concluir"
                } else {
                    "Arrastar na página"
                };
                if ui
                    .add_sized(half, wide(label, on))
                    .on_hover_text("Mostra na página uma alça para arrastar a sombra")
                    .clicked()
                {
                    self.fx.knob = !self.fx.knob;
                }
                if ui
                    .add_sized(half, wide("Transformar em peça", on))
                    .on_hover_text("Transforma a sombra em uma peça separada")
                    .clicked()
                {
                    self.release_shadow();
                }
            });
            // O projeto guarda a transparência; a tela mostra o contrário dela.
            let mut opacity = 100. - f64::from(next.transparency);
            if amount(ui, "Opacidade", &mut opacity, 0. ..=100., "%", 0) {
                next.transparency = 100 - opacity.round() as u8;
            }
            ui.check(&mut next.cut, "Incluir a sombra no corte");
            title(ui, "Cor da sombra");
            if let Some(Some(color)) = fill_panel::palette_grid(ui, Some(next.color)) {
                next.color = color;
            }
        });
        let Some(old) = now.filter(|w| *w != next) else {
            return;
        };
        // Só o que mudou vai para as outras peças da seleção.
        self.set_shadow(|s| {
            if let Some(w) = &mut s.appearance.shadow {
                for k in 0..2 {
                    if old.offset[k] != next.offset[k] {
                        w.offset[k] = next.offset[k];
                    }
                }
                if old.transparency != next.transparency {
                    w.transparency = next.transparency;
                }
                if old.color != next.color {
                    w.color = next.color;
                }
                if old.cut != next.cut {
                    w.cut = next.cut;
                }
            }
        });
    }

    fn release_shadow(&mut self) {
        self.checkpoint();
        let mut order = self.sel.clone();
        order.sort_unstable();
        let mut made = 0;
        for i in order {
            let s = &mut self.doc.shapes[i + made];
            if s.locked {
                continue;
            }
            if let Some(shade) = s.shadow_shape() {
                s.appearance.shadow = None;
                self.doc.shapes.insert(i + made, shade);
                for k in self.sel.iter_mut().filter(|k| **k >= i + made) {
                    *k += 1;
                }
                made += 1;
            }
        }
        self.fx.knob = false;
        self.message = "A sombra virou uma peça separada".into();
    }

    /// Centro da alça que arrasta a sombra, quando está à mostra.
    pub(crate) fn shadow_knob(&self) -> Option<Pt> {
        if !(self.fx.knob && self.fx.shadow)
            || self.panel != Panel::Effects
            || !self.desktop.inspector
        {
            return None;
        }
        let s = self
            .sel
            .iter()
            .map(|&i| &self.doc.shapes[i])
            .find(|s| !s.locked && s.appearance.shadow.is_some())?;
        Some(s.shadow_view()?.bbox().center())
    }

    fn apply_effect(&mut self, targets: &[usize]) -> Result<()> {
        let effect = self.fx.effect;
        ensure!(
            !targets.is_empty(),
            "Selecione uma imagem ou um preenchimento em degradê"
        );
        if effect.neutral() {
            return Ok(());
        }
        let items = targets
            .iter()
            .map(|&i| Ok((i, effect.apply(&self.doc.shapes[i])?)))
            .collect::<Result<Vec<_>>>()?;
        self.checkpoint();
        for (i, s) in items {
            self.doc.shapes[i] = s;
        }
        self.fx.effect = Effect::new(effect.kind);
        self.message = format!("{} aplicado", EFFECTS[effect.kind].0);
        Ok(())
    }

    /// Efeito ainda não aplicado, para a página mostrar o resultado.
    pub(crate) fn pending_effect(&self) -> Option<(Effect, Vec<usize>)> {
        let live = self.panel == Panel::Effects
            && self.desktop.inspector
            && !self.fx.effect.neutral()
            && self.fx.target == self.sel;
        live.then(|| (self.fx.effect, self.effect_targets()))
    }

    pub(crate) fn effect_texture(
        &mut self,
        ctx: &egui::Context,
        data: &Arc<crate::picture::Picture>,
        effect: Effect,
    ) -> Option<egui::TextureId> {
        let fx = &mut self.fx;
        if let Some((_, _, t)) = fx
            .shown
            .iter()
            .find(|(d, e, _)| Arc::ptr_eq(d, data) && *e == effect)
        {
            return Some(t.id());
        }
        if !fx.small.iter().any(|(d, _)| Arc::ptr_eq(d, data)) {
            let img = crate::images::decode(data).ok()?;
            let most = img.width().max(img.height());
            let img = if most > 1000 {
                let f = 1000. / f64::from(most);
                let side = |v: u32| ((f64::from(v) * f) as u32).max(1);
                image::imageops::thumbnail(&img, side(img.width()), side(img.height()))
            } else {
                img
            };
            // Guarda só o necessário para as imagens em edição.
            if fx.small.len() >= 12 {
                fx.small.remove(0);
            }
            fx.small.push((data.clone(), img));
        }
        let mut img = fx
            .small
            .iter()
            .find(|(d, _)| Arc::ptr_eq(d, data))?
            .1
            .clone();
        effect.pixels(&mut img);
        let picture = egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        );
        let texture = ctx.load_texture("efeito", picture, egui::TextureOptions::LINEAR);
        let id = texture.id();
        fx.shown.retain(|(d, _, _)| !Arc::ptr_eq(d, data));
        fx.shown.push((data.clone(), effect, texture));
        Some(id)
    }

    /// Libera as prévias quando não há efeito em edição.
    pub(crate) fn drop_effect_previews(&mut self) {
        self.fx.shown.clear();
        self.fx.small.clear();
    }
}

#[test]
fn effect_previews_first_and_applies_in_one_step() -> Result<()> {
    let mut app = App::default();
    let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 100, 50, 90]));
    let frame = Bounds::between([10.; 2], [50.; 2]);
    let photo =
        crate::images::raster_shape(&Shape::new("Foto", vec![frame.rect()], INK), &img, frame)?;
    let plain = Shape::new("Forma", vec![frame.rect()], INK);
    app.doc.shapes = vec![photo, plain];
    app.sel = vec![0, 1];
    app.panel = Panel::Effects;
    app.desktop.inspector = true;
    app.fx.target = app.sel.clone();
    let before = app.doc.clone();
    assert!(app.pending_effect().is_none());
    app.fx.effect = Effect {
        kind: 4,
        values: [100., 0., 0.],
    };
    assert_eq!(app.pending_effect().unwrap().1, [0]);
    assert!(app.doc == before && app.undo.is_empty());
    app.apply_effect(&[0])?;
    let data = app.doc.shapes[0].raster.as_ref().unwrap();
    let now = crate::images::decode(data)?.get_pixel(3, 3).0;
    assert_eq!(now, [55, 155, 205, 90]);
    assert!(app.doc.shapes[1] == before.shapes[1]);
    assert!(app.pending_effect().is_none() && app.undo.len() == 1);
    app.history(true);
    assert!(app.doc == before);
    // Outra seleção não herda o efeito em edição.
    app.fx.effect.values[0] = 40.;
    app.sel = vec![1];
    assert!(app.pending_effect().is_none());
    Ok(())
}
#[test]
fn shadow_is_edited_moved_and_released() {
    let mut app = App::default();
    let rect = Bounds::between([20.; 2], [40.; 2]).rect();
    app.doc.shapes = vec![
        Shape::new("A", vec![rect.clone()], INK),
        Shape::new("B", vec![rect], INK),
    ];
    for s in &mut app.doc.shapes {
        s.appearance.shadow = Some(Default::default());
    }
    app.sel = vec![1, 0];
    app.panel = Panel::Effects;
    app.desktop.inspector = true;
    assert!(app.shadow_knob().is_none());
    (app.fx.shadow, app.fx.knob) = (true, true);
    assert_eq!(app.shadow_knob(), Some([34., 32.]));
    app.release_shadow();
    let names: Vec<_> = app.doc.shapes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Sombra", "A", "Sombra", "B"]);
    assert_eq!(app.sel, [3, 1]);
    assert!(app.doc.shapes.iter().all(|s| s.appearance.shadow.is_none()));
    app.history(true);
    assert_eq!(app.doc.shapes.len(), 2);
}
