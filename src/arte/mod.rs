// SPDX-License-Identifier: GPL-3.0-or-later
//! Edição de imagem em camadas, uma por prancheta. É a aba Avançado.
//!
//! [`Art`] guarda camadas e grupos em pixels. [`compose`] junta tudo em uma imagem,
//! um pedaço por vez, e [`stage`] mostra na tela só o que mudou.
pub mod blend;
pub mod brush;
mod camadas;
mod color;
pub mod compose;
pub mod effects;
pub mod fill;
pub mod pixels;
#[cfg(test)]
mod provas;
pub mod select;
pub mod stage;
mod tools;
mod view;

use crate::model::{Bounds, Doc, Pt, Shape};
use anyhow::{Result, ensure};
use blend::Blend;
use effects::Effect;
use pixels::{Area, Pixels};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    sync::{Arc, Mutex},
};
pub(crate) use tools::{Studio, shortcuts};

/// Resolução de fábrica, em pontos por polegada.
pub const DPI: u32 = 150;
/// Lado máximo da imagem e total de pontos, para caber na memória.
pub const MOST: f64 = 12_000.;
pub const MOST_PIXELS: f64 = 60_000_000.;

fn yes() -> bool {
    true
}
fn is_yes(v: &bool) -> bool {
    *v
}
fn no(v: &bool) -> bool {
    !*v
}
fn full(v: &u8) -> bool {
    *v == 100
}
fn hundred() -> u8 {
    100
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mask {
    /// Vale a transparência destes pontos: cheio mostra, vazio esconde.
    pub pixels: Pixels,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub on: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: u32,
    /// Grupo que contém esta camada. Zero é a raiz.
    #[serde(default)]
    pub parent: u32,
    #[serde(default, skip_serializing_if = "no")]
    pub group: bool,
    pub name: String,
    #[serde(default, skip_serializing_if = "no")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "no")]
    pub locked: bool,
    /// Pinta só onde já há pintura.
    #[serde(default, skip_serializing_if = "no")]
    pub keep_alpha: bool,
    /// Aparece só dentro da camada de baixo.
    #[serde(default, skip_serializing_if = "no")]
    pub clip: bool,
    #[serde(default = "hundred", skip_serializing_if = "full")]
    pub opacity: u8,
    /// Opacidade da pintura, sem mexer nos efeitos.
    #[serde(default = "hundred", skip_serializing_if = "full")]
    pub fill: u8,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default)]
    pub offset: [i32; 2],
    #[serde(default, skip_serializing_if = "Pixels::is_empty")]
    pub pixels: Pixels,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<Mask>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
}
impl Layer {
    pub fn new(id: u32, name: impl Into<String>) -> Self {
        Self {
            id,
            parent: 0,
            group: false,
            name: name.into(),
            hidden: false,
            locked: false,
            keep_alpha: false,
            clip: false,
            opacity: 100,
            fill: 100,
            blend: Blend::Normal,
            offset: [0; 2],
            pixels: Pixels::default(),
            mask: None,
            effects: vec![],
        }
    }
    pub fn live_effects(&self) -> impl Iterator<Item = &Effect> {
        self.effects.iter().filter(|e| e.on)
    }
}
/// Camadas de uma prancheta, de baixo para cima.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Art {
    pub dpi: u32,
    pub layers: Vec<Layer>,
    /// Camada em uso. Escolher outra não altera o projeto.
    #[serde(default)]
    pub active: u32,
}
impl PartialEq for Art {
    fn eq(&self, o: &Self) -> bool {
        self.dpi == o.dpi && self.layers == o.layers
    }
}
/// Para onde uma camada vai quando é arrastada na lista.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drop {
    Above(u32),
    Below(u32),
    Into(u32),
}
impl Art {
    pub fn new(dpi: u32) -> Self {
        Self {
            dpi,
            layers: vec![Layer::new(1, "Camada 1")],
            active: 1,
        }
    }
    /// Maior resolução que cabe na memória para esta folha, até a pedida.
    pub fn fitting(size: Pt, dpi: u32) -> u32 {
        let ok = |dpi: f64| {
            let [w, h] = size.map(|v| v * dpi / 25.4);
            w.max(h) <= MOST && w * h <= MOST_PIXELS
        };
        (20..=dpi.max(20))
            .rev()
            .find(|&d| ok(f64::from(d)))
            .unwrap_or(20)
    }
    pub fn canvas(&self, size: Pt) -> [i32; 2] {
        size.map(|v| (v * f64::from(self.dpi) / 25.4).round().max(1.) as i32)
    }
    pub fn at(&self, id: u32) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }
    pub fn get(&self, id: u32) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.id == id)
    }
    pub fn next_id(&self) -> u32 {
        self.layers.iter().map(|l| l.id).max().unwrap_or(0) + 1
    }
    /// Filhos diretos, de baixo para cima.
    pub fn children(&self, parent: u32) -> impl DoubleEndedIterator<Item = &Layer> + Clone {
        self.layers.iter().filter(move |l| l.parent == parent)
    }
    pub fn inside(&self, id: u32, group: u32) -> bool {
        let mut now = id;
        for _ in 0..=self.layers.len() {
            if now == group {
                return true;
            }
            match self.get(now) {
                Some(l) if l.parent != 0 => now = l.parent,
                _ => return false,
            }
        }
        true
    }
    /// A camada e tudo o que há dentro dela.
    pub fn family(&self, id: u32) -> Vec<u32> {
        (self.layers.iter())
            .filter(|l| self.inside(l.id, id))
            .map(|l| l.id)
            .collect()
    }
    /// Travada por ela mesma ou por um grupo acima.
    pub fn is_locked(&self, id: u32) -> bool {
        self.above(id).any(|l| l.locked)
    }
    pub fn is_hidden(&self, id: u32) -> bool {
        self.above(id).any(|l| l.hidden)
    }
    fn above(&self, id: u32) -> impl Iterator<Item = &Layer> {
        let mut next = id;
        let mut left = self.layers.len() + 1;
        std::iter::from_fn(move || {
            left = left.checked_sub(1)?;
            let l = self.get(next)?;
            next = l.parent;
            Some(l)
        })
    }
    /// Acrescenta logo acima da camada em uso, no mesmo grupo.
    pub fn insert(&mut self, mut layer: Layer) -> u32 {
        layer.id = self.next_id();
        let id = layer.id;
        match self.at(self.active) {
            Some(i) => {
                layer.parent = self.layers[i].parent;
                self.layers.insert(i + 1, layer);
            }
            None => self.layers.push(layer),
        }
        self.active = id;
        id
    }
    pub fn remove(&mut self, id: u32) {
        let gone = self.family(id);
        let parent = self.get(id).map_or(0, |l| l.parent);
        let next = {
            let near: Vec<_> = self.children(parent).map(|l| l.id).collect();
            let i = near.iter().position(|&n| n == id).unwrap_or(0);
            (near.get(i.wrapping_sub(1)).or(near.get(i + 1)).copied()).unwrap_or(parent)
        };
        self.layers.retain(|l| !gone.contains(&l.id));
        if self.get(self.active).is_none() {
            self.active = self.get(next).or(self.layers.last()).map_or(0, |l| l.id);
        }
    }
    pub fn duplicate(&mut self, id: u32) -> Option<u32> {
        let family = self.family(id);
        let mut ids = std::collections::HashMap::new();
        let mut copies = vec![];
        let chosen = self.layers.iter().filter(|l| family.contains(&l.id));
        for (next, l) in (self.next_id()..).zip(chosen) {
            ids.insert(l.id, next);
            let mut c = l.clone();
            c.id = next;
            copies.push(c);
        }
        for c in &mut copies {
            c.parent = ids.get(&c.parent).copied().unwrap_or(c.parent);
        }
        let new = *ids.get(&id)?;
        if let Some(c) = copies.iter_mut().find(|c| c.id == new) {
            c.name = format!("{} (cópia)", c.name.trim_end_matches(" (cópia)"));
        }
        let at = self.at(id)? + 1;
        self.layers.splice(at..at, copies);
        self.active = new;
        Some(new)
    }
    /// Tira a camada de onde está e põe no destino. Um grupo nunca entra em si mesmo.
    pub fn relocate(&mut self, id: u32, to: Drop) -> bool {
        let (Drop::Above(target) | Drop::Below(target) | Drop::Into(target)) = to;
        if id == target || self.inside(target, id) || self.get(target).is_none() {
            return false;
        }
        let Some(from) = self.at(id) else {
            return false;
        };
        let mut layer = self.layers.remove(from);
        let i = self.at(target).unwrap_or(0);
        let (at, parent) = match to {
            Drop::Above(_) => (i + 1, self.layers[i].parent),
            Drop::Below(_) => (i, self.layers[i].parent),
            // Em cima de tudo o que o grupo já tem.
            Drop::Into(_) => {
                if !self.layers[i].group {
                    self.layers.insert(from, layer);
                    return false;
                }
                (self.layers.len(), target)
            }
        };
        layer.parent = parent;
        self.layers.insert(at, layer);
        true
    }
    /// Sobe ou desce um lugar entre as irmãs.
    pub fn nudge(&mut self, id: u32, up: bool) -> bool {
        let Some(parent) = self.get(id).map(|l| l.parent) else {
            return false;
        };
        let near: Vec<_> = self.children(parent).map(|l| l.id).collect();
        let i = near.iter().position(|&n| n == id).unwrap_or(0);
        let other = if up {
            near.get(i + 1)
        } else {
            i.checked_sub(1).and_then(|i| near.get(i))
        };
        match other {
            Some(&o) => self.relocate(id, if up { Drop::Above(o) } else { Drop::Below(o) }),
            None => false,
        }
    }
    /// Junta camadas em um grupo novo, no lugar da mais alta.
    pub fn group(&mut self, ids: &[u32]) -> Option<u32> {
        // Quem já está dentro de outra escolhida vai junto com ela.
        let tops: Vec<u32> = (self.layers.iter().map(|l| l.id))
            .filter(|id| ids.contains(id))
            .filter(|&id| !ids.iter().any(|&o| o != id && self.inside(id, o)))
            .collect();
        let last = *tops.last()?;
        let parent = self.get(last)?.parent;
        let id = self.next_id();
        let n = self.layers.iter().filter(|l| l.group).count() + 1;
        let mut g = Layer::new(id, format!("Grupo {n}"));
        g.group = true;
        g.blend = Blend::Through;
        g.parent = parent;
        let at = self.at(last)? + 1;
        self.layers.insert(at, g);
        for l in &mut self.layers {
            if tops.contains(&l.id) {
                l.parent = id;
            }
        }
        self.active = id;
        Some(id)
    }
    /// Desfaz o grupo e deixa as camadas no lugar dele.
    pub fn ungroup(&mut self, id: u32) -> bool {
        let Some(g) = self.get(id).filter(|l| l.group).cloned() else {
            return false;
        };
        let (kids, mut rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.layers)
            .into_iter()
            .partition(|l| l.parent == id);
        let at = rest.iter().position(|l| l.id == id).unwrap_or(0);
        let top = kids.last().map(|l| l.id);
        rest.splice(
            at..=at,
            kids.into_iter().map(|mut l| {
                l.parent = g.parent;
                l.hidden |= g.hidden;
                l
            }),
        );
        self.layers = rest;
        self.active = top.or(self.layers.last().map(|l| l.id)).unwrap_or(0);
        true
    }
    /// Área ocupada pela pintura, já no lugar dela na prancheta.
    pub fn extent(&self, id: u32) -> Option<Area> {
        let l = self.get(id)?;
        if l.group {
            return (self.children(id).filter(|c| !c.hidden))
                .filter_map(|c| self.extent(c.id))
                .reduce(Area::union);
        }
        l.pixels.extent().map(|a| a.shift(l.offset))
    }
    pub fn shift(&mut self, id: u32, by: [i32; 2]) {
        for id in self.family(id) {
            if let Some(l) = self.get_mut(id) {
                for (v, d) in l.offset.iter_mut().zip(by) {
                    *v = (*v + d).clamp(-100_000, 100_000);
                }
            }
        }
    }
    /// Funde a camada com a de baixo, ou o grupo em uma camada só.
    pub fn flatten(&mut self, ids: &[u32], canvas: [i32; 2]) -> Option<u32> {
        let kept: Vec<u32> = (self.layers.iter().map(|l| l.id))
            .filter(|&id| ids.iter().any(|&o| self.inside(id, o)))
            .collect();
        let top = *ids.iter().max_by_key(|&&id| self.at(id))?;
        let (name, parent) = {
            let low = ids.iter().min_by_key(|&&id| self.at(id))?;
            (self.get(*low)?.name.clone(), self.get(top)?.parent)
        };
        let mut part = self.clone();
        part.layers.retain(|l| kept.contains(&l.id));
        for l in &mut part.layers {
            if !kept.contains(&l.parent) {
                l.parent = 0;
            }
        }
        // A opacidade e a mistura do conjunto já entram na imagem fundida.
        let area = (ids
            .iter()
            .filter_map(|&id| part.reach(id))
            .reduce(Area::union))
        .unwrap_or(Area::new(0, 0, 1, 1))
        .union(Area::new(0, 0, canvas[0], canvas[1]));
        let img = compose::render(&part, area);
        let id = self.next_id();
        let mut out = Layer::new(id, name);
        out.parent = parent;
        out.pixels = Pixels::from_rgba(&img, area);
        let at = self.at(top)? + 1;
        self.layers.insert(at, out);
        self.layers.retain(|l| !kept.contains(&l.id));
        self.active = id;
        Some(id)
    }
    /// Área da pintura com o que os efeitos espalham em volta.
    pub fn reach(&self, id: u32) -> Option<Area> {
        let l = self.get(id)?;
        let own = if l.group {
            (self.children(id).filter_map(|c| self.reach(c.id))).reduce(Area::union)?
        } else {
            l.pixels.extent()?.shift(l.offset)
        };
        Some(own.grow(effects::margin(&l.effects)))
    }
    /// Muda a resolução e redesenha as camadas no tamanho novo.
    pub fn resample(&mut self, dpi: u32) {
        let k = f64::from(dpi) / f64::from(self.dpi);
        for l in &mut self.layers {
            l.pixels = l.pixels.scaled(k);
            l.offset = l.offset.map(|v| (f64::from(v) * k).round() as i32);
            if let Some(m) = &mut l.mask {
                m.pixels = m.pixels.scaled(k);
            }
            for e in &mut l.effects {
                e.scale(k as f32);
            }
        }
        self.dpi = dpi;
    }
    pub fn validate(&self, size: Pt) -> Result<()> {
        ensure!(
            (20..=1200).contains(&self.dpi),
            "Resolução da arte inválida"
        );
        let [w, h] = self.canvas(size).map(f64::from);
        ensure!(
            w * h <= MOST_PIXELS * 1.05,
            "Arte grande demais para esta folha"
        );
        ensure!(self.layers.len() <= 1000, "Camadas demais");
        let mut ids: Vec<_> = self.layers.iter().map(|l| l.id).collect();
        ids.sort_unstable();
        ids.dedup();
        ensure!(
            ids.len() == self.layers.len() && ids.first() != Some(&0),
            "Camadas com o mesmo número"
        );
        for l in &self.layers {
            ensure!(
                l.opacity <= 100
                    && l.fill <= 100
                    && l.offset.iter().all(|v| v.abs() <= 100_000)
                    && l.effects.len() <= 40
                    && l.effects.iter().all(Effect::valid),
                "Camada “{}” inválida",
                l.name
            );
            let mut now = l.parent;
            for step in 0.. {
                if now == 0 {
                    break;
                }
                ensure!(step < 64, "Grupos de camadas em círculo");
                let up = self.get(now).filter(|g| g.group);
                now = up
                    .ok_or_else(|| anyhow::anyhow!("Grupo de camadas ausente"))?
                    .parent;
            }
            l.pixels.check()?;
            if let Some(m) = &l.mask {
                m.pixels.check()?;
            }
        }
        Ok(())
    }
    /// Há algo que apareça?
    pub fn blank(&self) -> bool {
        (self.layers.iter()).all(|l| l.group || l.pixels.is_empty() || self.is_hidden(l.id))
    }
}
/// Imagem pronta da arte, guardada enquanto ela não muda.
fn flat(art: &Arc<Art>, size: Pt) -> Option<Arc<String>> {
    type Kept = Vec<(Arc<Art>, [i32; 2], Arc<String>)>;
    static MADE: Mutex<Kept> = Mutex::new(Vec::new());
    let canvas = art.canvas(size);
    let mut made = MADE.lock().ok()?;
    if let Some((_, _, png)) = made
        .iter()
        .find(|(a, c, _)| Arc::ptr_eq(a, art) && *c == canvas)
    {
        return Some(png.clone());
    }
    made.retain(|(a, _, _)| Arc::strong_count(a) > 1);
    let area = Area::new(0, 0, canvas[0], canvas[1]);
    let img = image::RgbaImage::from_raw(
        canvas[0] as u32,
        canvas[1] as u32,
        compose::render(art, area),
    )?;
    let png = crate::images::encode_pixels(&img).ok()?;
    if made.len() > 3 {
        made.remove(0);
    }
    made.push((art.clone(), canvas, png.clone()));
    Some(png)
}
/// A arte em uma peça do tamanho da folha, só para imprimir.
pub fn piece(art: &Arc<Art>, size: Pt) -> Option<Shape> {
    if art.blank() {
        return None;
    }
    let frame = Bounds {
        min: [0.; 2],
        max: size,
    };
    let mut s = Shape::new("Arte da prancheta", vec![frame.rect()], crate::model::INK);
    s.action = crate::model::Action::Print;
    s.raster = Some(flat(art, size)?);
    Some(s)
}
impl Doc {
    /// A prancheta com a arte embaixo das peças, para imprimir e exportar.
    pub fn with_art(&self) -> Cow<'_, Doc> {
        let Some(art) = &self.art else {
            return Cow::Borrowed(self);
        };
        let mut page = self.clone();
        page.art = None;
        page.shapes.splice(0..0, piece(art, self.size));
        Cow::Owned(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn square(art: &mut Art, name: &str, area: Area, color: [u8; 4]) -> u32 {
        let mut l = Layer::new(0, name);
        l.pixels.fill(area, color);
        art.insert(l)
    }
    fn names(art: &Art) -> Vec<(String, u32)> {
        art.layers
            .iter()
            .map(|l| (l.name.clone(), l.parent))
            .collect()
    }
    #[test]
    fn layers_group_move_and_come_back() {
        let mut art = Art::new(100);
        let a = 1;
        let b = square(&mut art, "B", Area::new(0, 0, 10, 10), [255, 0, 0, 255]);
        let c = square(&mut art, "C", Area::new(5, 5, 15, 15), [0, 255, 0, 255]);
        let g = art.group(&[b, c]).unwrap();
        assert_eq!(art.children(g).map(|l| l.id).collect::<Vec<_>>(), [b, c]);
        assert_eq!(art.extent(g), Some(Area::new(0, 0, 15, 15)));
        // O grupo não entra nele mesmo nem em um filho.
        assert!(!art.relocate(g, Drop::Into(g)) && !art.relocate(g, Drop::Above(b)));
        assert!(art.relocate(a, Drop::Into(g)));
        assert_eq!(art.children(g).map(|l| l.id).collect::<Vec<_>>(), [b, c, a]);
        assert!(art.nudge(a, false));
        assert_eq!(art.children(g).map(|l| l.id).collect::<Vec<_>>(), [b, a, c]);
        art.get_mut(g).unwrap().locked = true;
        assert!(art.is_locked(b));
        art.shift(g, [3, 4]);
        assert_eq!(art.extent(b), Some(Area::new(3, 4, 13, 14)));
        let copy = art.duplicate(g).unwrap();
        assert_eq!(art.children(copy).count(), 3);
        art.validate([50., 50.]).unwrap();
        art.remove(copy);
        assert!(art.ungroup(g));
        assert_eq!(
            names(&art),
            [("B".into(), 0), ("Camada 1".into(), 0), ("C".into(), 0)]
        );
        art.validate([50., 50.]).unwrap();
    }
    #[test]
    fn art_prints_under_the_pieces_and_is_never_cut() -> Result<()> {
        let mut art = Art::new(254);
        square(&mut art, "Azul", Area::new(0, 0, 50, 100), [0, 0, 255, 255]);
        let mut doc = Doc {
            size: [10., 10.],
            ..Doc::default()
        };
        doc.art = Some(Arc::new(art));
        let img = image::load_from_memory(&crate::output::encode(&doc, "png", 254)?)?.into_rgba8();
        assert_eq!(img.dimensions(), (100, 100));
        assert_eq!(img.get_pixel(20, 50).0, [0, 0, 255, 255]);
        assert_eq!(img.get_pixel(80, 50).0[3], 0);
        assert!(crate::output::cut_paths(&doc.with_art()).is_empty());
        assert!(crate::output::svg(&doc).contains("data:image/png"));
        let back: Doc = serde_json::from_slice(&crate::output::encode(&doc, "cisnel", 96)?)?;
        back.validate()?;
        assert_eq!(back, doc);
        Ok(())
    }
    #[test]
    fn merging_keeps_the_look() {
        let mut art = Art::new(100);
        let b = square(&mut art, "B", Area::new(0, 0, 20, 20), [200, 40, 40, 255]);
        let c = square(&mut art, "C", Area::new(10, 10, 30, 30), [40, 200, 90, 128]);
        art.get_mut(c).unwrap().blend = Blend::Multiply;
        art.get_mut(c).unwrap().offset = [-3, 2];
        let area = Area::new(0, 0, 40, 40);
        let before = compose::render(&art, area);
        art.flatten(&[b, c], [40, 40]).unwrap();
        assert_eq!(art.layers.len(), 2);
        let after = compose::render(&art, area);
        for (a, b) in before.iter().zip(&after) {
            assert!(a.abs_diff(*b) <= 1);
        }
    }
    #[test]
    fn resolution_follows_the_memory() {
        assert_eq!(Art::fitting([304.8; 2], 300), 300);
        let big = Art::fitting([3000., 3000.], 300);
        let art = Art::new(big);
        assert!(
            art.canvas([3000., 3000.])
                .iter()
                .all(|&v| f64::from(v) <= MOST)
        );
        let mut art = Art::new(100);
        square(&mut art, "A", Area::new(10, 10, 60, 60), [9, 9, 9, 255]);
        art.resample(200);
        let e = art.extent(art.active).unwrap();
        assert!((e.x0 - 20).abs() <= 1 && (e.x1 - 120).abs() <= 1, "{e:?}");
    }
}
