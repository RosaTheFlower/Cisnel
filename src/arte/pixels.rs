// SPDX-License-Identifier: GPL-3.0-or-later
//! Pontos de uma camada em ladrilhos de 256. Copiar uma camada divide os ladrilhos,
//! e pintar só refaz os que o pincel tocou. As cores ficam em RGBA comum, sem pré-multiplicar.
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

pub const TILE: i32 = 256;
const BYTES: usize = (TILE * TILE * 4) as usize;

/// Retângulo em pontos. O fim não entra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}
impl Area {
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }
    pub fn w(self) -> i32 {
        (self.x1 - self.x0).max(0)
    }
    pub fn h(self) -> i32 {
        (self.y1 - self.y0).max(0)
    }
    pub fn len(self) -> usize {
        self.w() as usize * self.h() as usize
    }
    pub fn is_empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
    pub fn union(self, o: Self) -> Self {
        Self::new(
            self.x0.min(o.x0),
            self.y0.min(o.y0),
            self.x1.max(o.x1),
            self.y1.max(o.y1),
        )
    }
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.x0.max(o.x0),
            self.y0.max(o.y0),
            self.x1.min(o.x1),
            self.y1.min(o.y1),
        )
    }
    pub fn grow(self, d: i32) -> Self {
        Self::new(self.x0 - d, self.y0 - d, self.x1 + d, self.y1 + d)
    }
    pub fn shift(self, [x, y]: [i32; 2]) -> Self {
        Self::new(self.x0 + x, self.y0 + y, self.x1 + x, self.y1 + y)
    }
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
    /// Posição do ponto em uma lista por linhas.
    pub fn index(self, x: i32, y: i32) -> usize {
        (y - self.y0) as usize * self.w() as usize + (x - self.x0) as usize
    }
    /// Ladrilhos tocados.
    pub fn tiles(self) -> impl Iterator<Item = [i32; 2]> {
        let none = self.is_empty();
        let (x0, x1) = (self.x0.div_euclid(TILE), (self.x1 - 1).div_euclid(TILE));
        let (y0, y1) = (self.y0.div_euclid(TILE), (self.y1 - 1).div_euclid(TILE));
        (y0..=y1)
            .flat_map(move |y| (x0..=x1).map(move |x| [x, y]))
            .filter(move |_| !none)
    }
    pub fn tile([x, y]: [i32; 2]) -> Self {
        Self::new(x * TILE, y * TILE, (x + 1) * TILE, (y + 1) * TILE)
    }
}

#[derive(Default)]
pub struct Tile {
    /// Vazio só na recuperação, enquanto `coded` aponta para a lista de imagens.
    px: Vec<u8>,
    coded: OnceLock<Arc<String>>,
    extent: OnceLock<Option<Area>>,
}
impl Clone for Tile {
    fn clone(&self) -> Self {
        Self {
            px: self.px.clone(),
            coded: self.coded.clone(),
            extent: self.extent.clone(),
        }
    }
}
impl std::fmt::Debug for Tile {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Tile({:?})", self.extent())
    }
}
impl PartialEq for Tile {
    fn eq(&self, o: &Self) -> bool {
        self.px == o.px
    }
}
impl Tile {
    fn blank() -> Self {
        Self {
            px: vec![0; BYTES],
            ..Self::default()
        }
    }
    fn extent(&self) -> Option<Area> {
        *self.extent.get_or_init(|| {
            let mut out: Option<Area> = None;
            for (y, row) in self.px.chunks_exact(TILE as usize * 4).enumerate() {
                let on = |p: &[u8]| p[3] != 0;
                let Some(a) = row.chunks_exact(4).position(on) else {
                    continue;
                };
                let b = row.chunks_exact(4).rposition(on).unwrap_or(a);
                let line = Area::new(a as i32, y as i32, b as i32 + 1, y as i32 + 1);
                out = Some(out.map_or(line, |o| o.union(line)));
            }
            out
        })
    }
    fn code(&self) -> Result<Arc<String>> {
        if let Some(c) = self.coded.get() {
            return Ok(c.clone());
        }
        let mut png = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            &mut png,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Adaptive,
        );
        image::ImageEncoder::write_image(
            encoder,
            &self.px,
            TILE as u32,
            TILE as u32,
            image::ExtendedColorType::Rgba8,
        )?;
        Ok(self
            .coded
            .get_or_init(|| Arc::new(STANDARD.encode(png)))
            .clone())
    }
    fn decode(text: String) -> Result<Self> {
        if text.starts_with('@') {
            let tile = Self::default();
            let _ = tile.coded.set(Arc::new(text));
            return Ok(tile);
        }
        ensure!(text.len() < 2_000_000, "Ladrilho grande demais");
        let img =
            image::load_from_memory_with_format(&STANDARD.decode(&text)?, image::ImageFormat::Png)?
                .into_rgba8();
        ensure!(
            img.dimensions() == (TILE as u32, TILE as u32),
            "Ladrilho no tamanho errado"
        );
        let tile = Self {
            px: img.into_raw(),
            ..Self::default()
        };
        let _ = tile.coded.set(Arc::new(text));
        Ok(tile)
    }
}

/// Pontos de uma camada. O que não tem ladrilho é transparente.
#[derive(Clone, Debug, Default)]
pub struct Pixels {
    tiles: BTreeMap<[i32; 2], Arc<Tile>>,
}
impl PartialEq for Pixels {
    fn eq(&self, o: &Self) -> bool {
        self.tiles.len() == o.tiles.len()
            && (self.tiles.iter().zip(&o.tiles))
                .all(|((k, a), (l, b))| k == l && (Arc::ptr_eq(a, b) || a == b))
    }
}
impl Serialize for Pixels {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let list: Result<Vec<_>> = self
            .tiles
            .iter()
            .map(|(&[x, y], t)| Ok((x, y, t.code()?)))
            .collect();
        list.map_err(serde::ser::Error::custom)?.serialize(out)
    }
}
impl<'de> Deserialize<'de> for Pixels {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let list = Vec::<(i32, i32, String)>::deserialize(input)?;
        let tiles: Result<_> = (list.into_iter())
            .map(|(x, y, t)| Ok(([x, y], Arc::new(Tile::decode(t)?))))
            .collect();
        Ok(Self {
            tiles: tiles.map_err(serde::de::Error::custom)?,
        })
    }
}
impl Pixels {
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
    pub fn tiles(&self) -> impl Iterator<Item = (&[i32; 2], &Arc<Tile>)> {
        self.tiles.iter()
    }
    /// Ladrilhos diferentes entre duas versões da mesma camada.
    pub fn changed(&self, o: &Self) -> Vec<[i32; 2]> {
        let differs = |k: &[i32; 2], t: &Arc<Tile>, o: &Self| {
            o.tiles.get(k).is_none_or(|u| !Arc::ptr_eq(t, u))
        };
        let mut out: Vec<_> = self
            .tiles
            .iter()
            .filter(|(k, t)| differs(k, t, o))
            .map(|(k, _)| *k)
            .collect();
        out.extend(o.tiles.keys().filter(|k| !self.tiles.contains_key(*k)));
        out
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            (self.tiles.iter())
                .all(|(k, t)| t.px.len() == BYTES && k.iter().all(|v| v.abs() < 1000)),
            "Pontos da camada inválidos"
        );
        Ok(())
    }
    /// Troca cada ladrilho por outro. A recuperação usa para não repetir imagens.
    pub fn map_tiles(&mut self, mut f: impl FnMut(&Arc<Tile>) -> Result<Arc<Tile>>) -> Result<()> {
        for t in self.tiles.values_mut() {
            *t = f(t)?;
        }
        Ok(())
    }
    pub fn get(&self, x: i32, y: i32) -> [u8; 4] {
        let key = [x.div_euclid(TILE), y.div_euclid(TILE)];
        self.tiles.get(&key).map_or([0; 4], |t| {
            let i = (y.rem_euclid(TILE) * TILE + x.rem_euclid(TILE)) as usize * 4;
            [t.px[i], t.px[i + 1], t.px[i + 2], t.px[i + 3]]
        })
    }
    /// Percorre os trechos de linha com pintura: x, y e os pontos.
    pub fn rows(&self, area: Area, mut f: impl FnMut(i32, i32, &[u8])) {
        for key in area.tiles() {
            let Some(t) = self.tiles.get(&key) else {
                continue;
            };
            let a = Area::tile(key).cross(area);
            for y in a.y0..a.y1 {
                let i = (y.rem_euclid(TILE) * TILE + a.x0.rem_euclid(TILE)) as usize * 4;
                f(a.x0, y, &t.px[i..i + a.w() as usize * 4]);
            }
        }
    }
    /// Muda trechos de linha e cria os ladrilhos que faltam.
    pub fn edit(&mut self, area: Area, mut f: impl FnMut(i32, i32, &mut [u8])) {
        for key in area.tiles() {
            let t = self
                .tiles
                .entry(key)
                .or_insert_with(|| Arc::new(Tile::blank()));
            let t = Arc::make_mut(t);
            (t.coded, t.extent) = Default::default();
            let a = Area::tile(key).cross(area);
            for y in a.y0..a.y1 {
                let i = (y.rem_euclid(TILE) * TILE + a.x0.rem_euclid(TILE)) as usize * 4;
                f(a.x0, y, &mut t.px[i..i + a.w() as usize * 4]);
            }
        }
    }
    /// Solta os ladrilhos sem nenhum ponto.
    pub fn trim(&mut self) {
        self.tiles.retain(|_, t| t.extent().is_some());
    }
    pub fn extent(&self) -> Option<Area> {
        (self.tiles.iter())
            .filter_map(|(&[x, y], t)| t.extent().map(|a| a.shift([x * TILE, y * TILE])))
            .reduce(Area::union)
    }
    pub fn fill(&mut self, area: Area, color: [u8; 4]) {
        self.edit(area, |_, _, row| {
            for p in row.chunks_exact_mut(4) {
                p.copy_from_slice(&color);
            }
        });
    }
    /// Cópia em uma imagem comum, por linhas.
    pub fn to_rgba(&self, area: Area) -> Vec<u8> {
        let mut out = vec![0; area.len() * 4];
        self.rows(area, |x, y, row| {
            let i = area.index(x, y) * 4;
            out[i..i + row.len()].copy_from_slice(row);
        });
        out
    }
    pub fn from_rgba(px: &[u8], area: Area) -> Self {
        let mut out = Self::default();
        out.put(px, area);
        out.trim();
        out
    }
    pub fn from_image(img: &image::RgbaImage, [x, y]: [i32; 2]) -> Self {
        let area = Area::new(x, y, x + img.width() as i32, y + img.height() as i32);
        Self::from_rgba(img.as_raw(), area)
    }
    pub fn put(&mut self, px: &[u8], area: Area) {
        self.edit(area, |x, y, row| {
            let i = area.index(x, y) * 4;
            let n = row.len();
            row.copy_from_slice(&px[i..i + n]);
        });
    }
    pub fn image(&self, area: Area) -> Option<image::RgbaImage> {
        image::RgbaImage::from_raw(area.w() as u32, area.h() as u32, self.to_rgba(area))
    }
    pub fn scaled(&self, k: f64) -> Self {
        let Some(e) = self.extent() else {
            return Self::default();
        };
        super::fill::warp(self, e, |x, y| [x / k, y / k], {
            let at = |v: i32| f64::from(v) * k;
            Area::new(
                at(e.x0).floor() as i32,
                at(e.y0).floor() as i32,
                at(e.x1).ceil() as i32,
                at(e.y1).ceil() as i32,
            )
        })
    }
}
/// Lista de imagens repetidas da recuperação: cada ladrilho vira um número.
impl Tile {
    pub fn pointer(n: usize) -> Arc<Self> {
        let t = Self::default();
        let _ = t.coded.set(Arc::new(format!("@{n}")));
        Arc::new(t)
    }
    pub fn follow(&self, list: &[Arc<Self>]) -> Result<Arc<Self>> {
        let n = (self.coded.get())
            .and_then(|c| c.strip_prefix('@'))
            .and_then(|n| n.parse::<usize>().ok())
            .context("Referência de camada inválida na recuperação")?;
        list.get(n)
            .cloned()
            .context("Camada ausente na recuperação")
    }
}
impl Serialize for Tile {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        self.code()
            .map_err(serde::ser::Error::custom)?
            .serialize(out)
    }
}
impl<'de> Deserialize<'de> for Tile {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        Self::decode(String::deserialize(input)?).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cross_borders_and_share_memory() -> Result<()> {
        let mut p = Pixels::default();
        let a = Area::new(-10, 250, 300, 262);
        p.fill(a, [1, 2, 3, 200]);
        assert_eq!(p.extent(), Some(a));
        assert_eq!(p.get(-10, 250), [1, 2, 3, 200]);
        assert_eq!(p.get(300, 250), [0; 4]);
        let copy = p.clone();
        assert!(copy.changed(&p).is_empty());
        p.fill(Area::new(290, 255, 291, 256), [9; 4]);
        assert_eq!(p.changed(&copy), [[1, 0]]);
        assert_eq!(copy.get(290, 255), [1, 2, 3, 200]);
        let back: Pixels = serde_json::from_str(&serde_json::to_string(&p)?)?;
        assert_eq!(back, p);
        assert_eq!(Pixels::from_rgba(&p.to_rgba(a), a), p);
        p.fill(a, [0; 4]);
        p.trim();
        assert!(p.is_empty());
        Ok(())
    }
}
