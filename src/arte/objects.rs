// SPDX-License-Identifier: GPL-3.0-or-later
//! As camadas do Avançado e as peças do Desenhar são as mesmas coisas, vistas de dois jeitos.
//!
//! Ao abrir a aba, [`lift`] transforma cada peça da prancheta em camada: imagem vira pontos,
//! desenho vira uma camada de peça, e grupo vira grupo. Ao sair, [`Doc::settled`] faz a volta.
//! Uma camada com efeitos, máscara ou outras presas a ela vira uma imagem comum que guarda
//! as camadas dentro ([`Piece`]), então pode ser movida lá e continuar editável aqui.
//! O que ninguém mudou volta exatamente como era.
use super::blend::{self, Blend};
use super::pixels::{Area, Pixels};
use super::{Art, Layer, compose, effects, fill};
use crate::model::{Action, Bounds, Doc, INK, Pt, Shape};
use crate::picture::Picture;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::BTreeMap, sync::Arc};

/// Acima disso, desenhos vizinhos dividem uma camada, para a lista não ficar sem fim.
const MOST_LAYERS: usize = 60;
const MOST_IN_GROUP: usize = 12;

/// Nome de cada grupo do Desenhar, pelo caminho dele: "3" ou "3/1".
pub type Names = BTreeMap<String, String>;

/// As camadas que formam uma imagem do Desenhar. A primeira é a base; as outras estão
/// dentro dela ou presas a ela.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub dpi: u32,
    /// Pedaço da prancheta que a imagem mostra, em pontos.
    pub area: [i32; 4],
    pub layers: Vec<Layer>,
}
/// De onde a camada veio, para voltar igual quando ninguém mexeu nela. Não vai para o arquivo.
#[derive(Clone, Debug, Default)]
pub struct Origin(Option<Arc<(Vec<Layer>, Shape)>>);
impl PartialEq for Origin {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Origin {
    pub fn shape(&self) -> Option<&Shape> {
        self.0.as_deref().map(|(_, s)| s)
    }
}
fn area([x0, y0, x1, y1]: [i32; 4]) -> Area {
    Area::new(x0, y0, x1, y1)
}
impl Piece {
    pub fn base(&self) -> Option<&Layer> {
        self.layers.iter().find(|l| l.parent == 0 && !l.clip)
    }
    /// O resultado depende do que está embaixo?
    pub fn mixes(&self) -> bool {
        self.base()
            .is_some_and(|b| b.adjust || !matches!(b.blend, Blend::Normal | Blend::Through))
    }
    pub fn valid(&self) -> bool {
        let a = area(self.area);
        let art = Art {
            dpi: self.dpi,
            layers: self.layers.clone(),
            active: 0,
        };
        !a.is_empty()
            && a.w().max(a.h()) <= 60_000
            && self.base().is_some()
            && art.validate([1.; 2]).is_ok()
    }
    fn render(self) -> Option<image::RgbaImage> {
        let a = area(self.area);
        let base = self.base()?.clone();
        let art = Art {
            dpi: self.dpi,
            layers: self.layers,
            active: 0,
        };
        let px = if base.adjust {
            // Um ajuste não tem pintura: o que se vê é onde ele vale.
            compose::cover(&base, a)
                .into_iter()
                .flat_map(|k| [255, 255, 255, (k * 255. + 0.5) as u8])
                .collect()
        } else {
            compose::render(&art, a)
        };
        image::RgbaImage::from_raw(a.w() as u32, a.h() as u32, px)
    }
    pub fn picture(self) -> Picture {
        let copy = self.clone();
        let heavy = area(self.area).len() > 250_000;
        Picture::later(heavy, move || copy.render()).with_piece(self)
    }
}
impl Shape {
    pub fn piece(&self) -> Option<&Arc<Piece>> {
        self.raster.as_ref()?.piece()
    }
    pub fn mixes(&self) -> bool {
        self.piece().is_some_and(|p| p.mixes())
    }
    fn path(&self) -> Vec<u32> {
        if self.group == 0 {
            return vec![];
        }
        std::iter::once(self.group)
            .chain(self.subgroups.iter().copied())
            .collect()
    }
    fn put_path(&mut self, path: &[u32]) {
        self.group = path.first().copied().unwrap_or(0);
        self.subgroups = path.get(1..).unwrap_or_default().to_vec();
    }
}
fn key(path: &[u32]) -> String {
    let list: Vec<_> = path.iter().map(u32::to_string).collect();
    list.join("/")
}

// ---- Desenhar → Avançado ----

/// Resolução em que a prancheta será pintada.
fn best_dpi(doc: &Doc) -> u32 {
    if let Some(d) = doc.art_dpi {
        return Art::fitting(doc.size, d);
    }
    let own = |s: &Shape| -> Option<f64> {
        if let Some(p) = s.piece() {
            return Some(f64::from(p.dpi));
        }
        let img = s.raster.as_ref()?.size()?;
        let q = s.paths.first()?;
        let wide = (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1]);
        Some(f64::from(img[0]) / wide.max(0.01) * 25.4)
    };
    let most = doc.shapes.iter().filter_map(own).fold(0., f64::max);
    let step = [150, 200, 300].into_iter().find(|&d| most <= f64::from(d));
    Art::fitting(doc.size, step.unwrap_or(300))
}
/// Pontos das peças desenhadas, já no lugar delas na prancheta.
fn drawn(shapes: &[Shape], dpi: u32) -> Pixels {
    let mm = 25.4 / f64::from(dpi);
    let seen = || shapes.iter().filter(|s| !s.hidden);
    let mut list: Vec<Shape> = seen().cloned().collect();
    let shades: Vec<_> = seen().filter_map(Shape::shadow_view).collect();
    let Some(b) =
        (list.iter().chain(&shades).map(Shape::frame)).reduce(|a, b| a.with(b.min).with(b.max))
    else {
        return Pixels::default();
    };
    let line = |s: &Shape| f64::from(s.appearance.width);
    let wide = seen().map(line).fold(0., f64::max) + 4. * mm;
    let low = b.min.map(|v| ((v - wide) / mm).floor() as i32);
    let high = b.max.map(|v| ((v + wide) / mm).ceil() as i32);
    let place = Area::new(low[0], low[1], high[0], high[1]);
    for s in &mut list {
        s.no_print = false;
        s.translate(low.map(|v| -f64::from(v) * mm));
        // Uma linha de corte finíssima sumiria entre os pontos.
        if s.raster.is_none() && !s.fill {
            s.appearance.width = s.appearance.width.max(2. * mm as f32);
        }
    }
    let page = Doc {
        size: [place.w(), place.h()].map(|v| f64::from(v) * mm),
        shapes: list,
        ..Doc::default()
    };
    crate::output::pixels(&page, dpi)
        .map_or_else(|_| Pixels::default(), |img| Pixels::from_image(&img, low))
}
/// Leva um ponto da imagem para a prancheta: x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Clone, Copy)]
struct Map([f64; 6]);
impl Map {
    /// Da imagem de `w`×`h` pontos para o quadro dela, em pontos da prancheta.
    fn of(shape: &Shape, [w, h]: [f64; 2], from: Pt, dpi: u32) -> Self {
        let k = f64::from(dpi) / 25.4;
        let q = &shape.paths[0];
        let at = q[0].map(|v| v * k);
        let x = [0, 1].map(|i| (q[1][i] - q[0][i]) * k / w);
        let y = [0, 1].map(|i| (q[3][i] - q[0][i]) * k / h);
        let at = [0, 1].map(|i| at[i] - x[i] * from[0] - y[i] * from[1]);
        Self([x[0], x[1], y[0], y[1], at[0], at[1]])
    }
    fn go(&self, [x, y]: Pt) -> Pt {
        let [a, b, c, d, e, f] = self.0;
        [a * x + c * y + e, b * x + d * y + f]
    }
    fn back(&self, [x, y]: Pt) -> Pt {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        let det = if det.abs() < 1e-12 { 1e-12 } else { det };
        let (x, y) = (x - e, y - f);
        [(x * d - y * c) / det, (y * a - x * b) / det]
    }
    fn size(&self) -> f64 {
        let [a, b, c, d, ..] = self.0;
        (a * d - b * c).abs().sqrt()
    }
    /// Só anda, sem mudar de tamanho nem girar. `span` é o lado maior da imagem.
    fn step(&self, span: f64) -> Option<[i32; 2]> {
        let [a, b, c, d, e, f] = self.0;
        let slack = 0.25 / span.max(1.);
        let still = [a - 1., b, c, d - 1.].iter().all(|v| v.abs() <= slack);
        still.then(|| [e, f].map(|v| v.round() as i32))
    }
    /// Área que `a` ocupa depois do mapa.
    fn spread(&self, a: Area) -> Area {
        let c = [[a.x0, a.y0], [a.x1, a.y0], [a.x1, a.y1], [a.x0, a.y1]]
            .map(|p| self.go(p.map(f64::from)));
        let low = |k: usize| c.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
        let high = |k: usize| c.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
        // Um resíduo da conta não pode criar uma fileira a mais.
        Area::new(
            (low(0) + 0.02).floor() as i32,
            (low(1) + 0.02).floor() as i32,
            (high(0) - 0.02).ceil() as i32,
            (high(1) - 0.02).ceil() as i32,
        )
    }
}
fn picture_layer(s: &Shape, dpi: u32) -> Layer {
    let mut l = Layer::new(1, &s.name);
    let Some(img) = s.raster.as_ref().and_then(|r| r.image().ok()) else {
        return l;
    };
    let size = [f64::from(img.width()), f64::from(img.height())];
    let map = Map::of(s, size, [0.; 2], dpi);
    if let Some(at) = map.step(size[0].max(size[1])) {
        l.pixels = Pixels::from_image(&img, [0; 2]);
        l.offset = at;
        return l;
    }
    // Uma redução grande passa antes por uma cópia menor.
    let cut = (1. / map.size() / 6.).floor();
    let (small, map) = if cut >= 2. {
        let to = |v: u32| ((f64::from(v) / cut).round() as u32).max(1);
        let small = image::imageops::thumbnail(&*img, to(img.width()), to(img.height()));
        let size = [f64::from(small.width()), f64::from(small.height())];
        (Cow::Owned(small), Map::of(s, size, [0.; 2], dpi))
    } else {
        (Cow::Borrowed(&*img), map)
    };
    let from = Area::new(0, 0, small.width() as i32, small.height() as i32);
    let old = small.as_raw().as_chunks::<4>().0;
    l.pixels = fill::redraw(old, from, |x, y| map.back([x, y]), map.spread(from));
    l
}
/// Camadas guardadas dentro de uma imagem, levadas para onde ela está agora.
fn piece_layers(s: &Shape, p: &Piece, dpi: u32) -> Vec<Layer> {
    let a = area(p.area);
    let size = [f64::from(a.w()), f64::from(a.h())];
    let map = Map::of(s, size, [f64::from(a.x0), f64::from(a.y0)], dpi);
    let mut layers = p.layers.clone();
    if let Some(by) = map.step(size[0].max(size[1])).filter(|_| p.dpi == dpi) {
        for l in &mut layers {
            l.offset = [l.offset[0] + by[0], l.offset[1] + by[1]];
        }
        return layers;
    }
    let (old, new) = (25.4 / f64::from(p.dpi), 25.4 / f64::from(dpi));
    for l in &mut layers {
        let offset = l.offset.map(f64::from);
        let redo = |px: &Pixels| -> Pixels {
            let Some(from) = px.extent() else {
                return Pixels::default();
            };
            let to = map.spread(from.shift(l.offset));
            let back = |x: f64, y: f64| {
                let [x, y] = map.back([x, y]);
                [x - offset[0], y - offset[1]]
            };
            fill::warp(px, from, back, to)
        };
        if let Some(m) = &mut l.mask {
            m.pixels = redo(&m.pixels);
        }
        match &mut l.object {
            Some(list) => {
                for s in Arc::make_mut(list) {
                    s.transform(|q| {
                        let q = [0, 1].map(|i| q[i] / old + offset[i]);
                        map.go(q).map(|v| v * new)
                    });
                }
                l.pixels = Pixels::default();
            }
            None => l.pixels = redo(&l.pixels),
        }
        l.offset = [0; 2];
        for e in &mut l.effects {
            e.scale(map.size() as f32);
        }
    }
    layers
}
struct Lift<'a> {
    art: Art,
    names: &'a Names,
    /// Peças demais: as vizinhas dividem camadas.
    tight: bool,
}
impl Lift<'_> {
    fn push(&mut self, mut l: Layer, parent: u32) -> u32 {
        l.id = self.art.next_id();
        l.parent = parent;
        self.art.layers.push(l);
        self.art.next_id() - 1
    }
    fn objects(&mut self, mut list: Vec<Shape>, depth: usize, parent: u32, name: Option<String>) {
        let own = list[0].path().get(depth).copied().unwrap_or(0);
        for s in &mut list {
            let path = s.path();
            s.put_path(&path[depth.min(path.len())..]);
        }
        let name = name.unwrap_or_else(|| match &list[..] {
            [one] => one.name.clone(),
            many => format!("Peças do Desenhar ({})", many.len()),
        });
        let mut l = Layer::new(0, name);
        l.hidden = list.iter().all(|s| s.hidden);
        l.locked = list.iter().all(|s| s.locked);
        if l.hidden {
            list.iter_mut().for_each(|s| s.hidden = false);
        }
        if l.locked {
            list.iter_mut().for_each(|s| s.locked = false);
        }
        if let [one] = &mut list[..] {
            l.opacity = std::mem::replace(&mut one.appearance.opacity, 100);
        }
        l.link = own;
        l.object = Some(Arc::new(list));
        self.push(l, parent);
    }
    fn image(&mut self, s: &Shape, depth: usize, parent: u32) {
        let mut layers = match s.piece() {
            Some(p) => piece_layers(s, p, self.art.dpi),
            None => vec![picture_layer(s, self.art.dpi)],
        };
        let first = self.art.next_id();
        let ids: BTreeMap<u32, u32> = (layers.iter().map(|l| l.id)).zip(first..).collect();
        for l in &mut layers {
            l.parent = ids.get(&l.parent).copied().unwrap_or(parent);
            l.id = ids[&l.id];
        }
        let Some(base) = layers.iter().position(|l| l.parent == parent && !l.clip) else {
            return;
        };
        let l = &mut layers[base];
        l.name.clone_from(&s.name);
        (l.hidden, l.locked) = (s.hidden, s.locked);
        l.opacity = s.appearance.opacity;
        let mut kept = s.clone();
        let path = s.path();
        kept.put_path(&path[depth.min(path.len())..]);
        let origin = Origin(Some(Arc::new((layers.clone(), kept))));
        layers[base].origin = origin;
        self.art.layers.extend(layers);
    }
    fn level(&mut self, list: &[&Shape], depth: usize, parent: u32) {
        let mut run: Vec<Shape> = vec![];
        let flush = |me: &mut Self, run: &mut Vec<Shape>| {
            if !run.is_empty() {
                me.objects(std::mem::take(run), depth, parent, None);
            }
        };
        for (group, unit) in units(list, depth) {
            let plain = unit.iter().all(|s| s.raster.is_none());
            if self.tight && plain {
                run.extend(unit.iter().map(|&s| s.clone()));
                continue;
            }
            flush(self, &mut run);
            let Some(group) = group else {
                if plain {
                    self.objects(vec![unit[0].clone()], depth, parent, None);
                } else {
                    self.image(unit[0], depth, parent);
                }
                continue;
            };
            let path = &unit[0].path()[..=depth];
            let name = (self.names.get(&key(path)).cloned())
                .unwrap_or_else(|| format!("Grupo {}", key(path)));
            if plain && unit.len() > MOST_IN_GROUP {
                let list = unit.iter().map(|&s| s.clone()).collect();
                self.objects(list, depth, parent, Some(name));
                continue;
            }
            let mut l = Layer::new(0, name);
            l.group = true;
            l.blend = Blend::Through;
            l.link = group;
            let id = self.push(l, parent);
            self.level(unit, depth + 1, id);
        }
        flush(self, &mut run);
    }
}
/// Peças vizinhas do mesmo grupo, na profundidade `depth`. Uma peça solta vem sozinha.
fn units<'a, 'b>(list: &'b [&'a Shape], depth: usize) -> Vec<(Option<u32>, &'b [&'a Shape])> {
    let at = |s: &Shape| match depth {
        0 => Some(s.group).filter(|g| *g != 0),
        d => s.subgroups.get(d - 1).copied(),
    };
    let mut out = vec![];
    let mut i = 0;
    while i < list.len() {
        let group = at(list[i]);
        let same = |s: &&&Shape| group.is_some() && at(s) == group;
        let n = list[i..].iter().take_while(same).count().max(1);
        out.push((group, &list[i..i + n]));
        i += n;
    }
    out
}
fn count(list: &[&Shape], depth: usize) -> usize {
    (units(list, depth).into_iter())
        .map(|(group, unit)| {
            let plain = unit.iter().all(|s| s.raster.is_none());
            match group {
                Some(_) if !plain || unit.len() <= MOST_IN_GROUP => 1 + count(unit, depth + 1),
                _ => 1,
            }
        })
        .sum()
}
/// As peças da prancheta em camadas, com uma camada nova em cima para começar a pintar.
pub fn lift(doc: &Doc) -> Art {
    let list: Vec<&Shape> = doc.shapes.iter().collect();
    let mut up = Lift {
        art: Art {
            dpi: best_dpi(doc),
            layers: vec![],
            active: 0,
        },
        names: &doc.group_names,
        tight: count(&list, 0) > MOST_LAYERS,
    };
    up.level(&list, 0, 0);
    let n = up.art.layers.iter().filter(|l| !l.group).count() + 1;
    let active = up.push(Layer::new(0, format!("Camada {n}")), 0);
    up.art.active = active;
    up.art.redraw_objects();
    up.art
}
impl Art {
    /// Refaz os pontos das camadas de peça que ainda não têm.
    pub fn redraw_objects(&mut self) {
        let dpi = self.dpi;
        let need = |l: &Layer| l.object.is_some() && l.pixels.is_empty();
        let jobs: Vec<(usize, Arc<Vec<Shape>>)> = (self.layers.iter().enumerate())
            .filter(|(_, l)| need(l))
            .filter_map(|(i, l)| Some((i, l.object.clone()?)))
            .collect();
        let done = compose::share(&jobs, |(i, list)| (*i, drawn(list, dpi)));
        for (i, px) in done {
            self.layers[i].pixels = px;
        }
    }
}

// ---- Avançado → Desenhar ----

/// Só um punhado de pontos com opacidade: cabe em uma imagem comum.
fn simple(l: &Layer) -> bool {
    !l.group
        && !l.adjust
        && !l.keep_alpha
        && l.mask.is_none()
        && l.effects.is_empty()
        && l.fill == 100
        && l.blend == Blend::Normal
}
/// Grupo que só organiza, sem mudar a aparência do que tem dentro.
fn plain_group(l: &Layer) -> bool {
    l.group
        && l.mask.is_none()
        && l.effects.is_empty()
        && l.fill == 100
        && l.opacity == 100
        && matches!(l.blend, Blend::Normal | Blend::Through)
}
/// As mesmas camadas, a não ser pelo lugar. Devolve quanto andaram.
fn moved(now: &[&Layer], was: &[Layer]) -> Option<[i32; 2]> {
    let step = |a: &Layer, b: &Layer| [a.offset[0] - b.offset[0], a.offset[1] - b.offset[1]];
    let by = step(now.first()?, was.first()?);
    fn at(id: u32, mut list: impl Iterator<Item = u32>) -> Option<usize> {
        list.position(|i| i == id)
    }
    let same = now.len() == was.len()
        && now.iter().zip(was).enumerate().all(|(i, (a, b))| {
            let up = at(a.parent, now.iter().map(|l| l.id));
            let mut c = b.clone();
            (c.id, c.parent, c.offset) = (a.id, a.parent, a.offset);
            if i == 0 || (b.parent == was[0].parent && !b.clip) {
                (c.hidden, c.locked, c.opacity) = (a.hidden, a.locked, a.opacity);
                c.name.clone_from(&a.name);
            }
            step(a, b) == by && up == at(b.parent, was.iter().map(|l| l.id)) && **a == c
        });
    same.then_some(by)
}
struct Lower<'a> {
    art: &'a Art,
    page: Area,
    out: Vec<Shape>,
    names: Names,
    next: u32,
}
impl Lower<'_> {
    fn mm(&self) -> f64 {
        25.4 / f64::from(self.art.dpi)
    }
    fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
    fn put(&mut self, mut s: Shape, path: &[u32], hidden: bool, locked: bool) {
        let mut whole = path.to_vec();
        whole.extend(s.path());
        s.put_path(&whole);
        s.hidden |= hidden;
        s.locked |= locked;
        self.out.push(s);
    }
    fn objects(&mut self, l: &Layer, list: &[Shape], path: &[u32], hidden: bool, locked: bool) {
        let by = l.offset.map(|v| f64::from(v) * self.mm());
        // Uma cópia da camada não pode dividir o grupo com a original.
        let mut groups = BTreeMap::new();
        for s in list {
            let mut s = s.clone();
            if l.offset != [0; 2] {
                s.translate(by);
            }
            if l.link == 0 && s.group != 0 {
                s.group = *groups.entry(s.group).or_insert_with(|| self.fresh());
            }
            if let [_] = list {
                s.name.clone_from(&l.name);
                s.appearance.opacity = l.opacity;
            } else if l.opacity != 100 {
                let now = u16::from(s.appearance.opacity) * u16::from(l.opacity);
                s.appearance.opacity = (now / 100) as u8;
            }
            self.put(s, path, hidden, locked);
        }
    }
    fn image(&mut self, l: &Layer, clips: &[&Layer], path: &[u32], hidden: bool, locked: bool) {
        let mut ids = self.art.family(l.id);
        for c in clips {
            ids.extend(self.art.family(c.id));
        }
        let kin: Vec<&Layer> = (self.art.layers.iter())
            .filter(|x| ids.contains(&x.id))
            .collect();
        let origin = l.origin.0.as_deref();
        let mm = self.mm();
        let mut s = match origin {
            Some((_, s)) => s.clone(),
            None => {
                let mut s = Shape::new(&l.name, vec![], INK);
                s.action = Action::Print;
                // Quem recebe a peça escolhe a camada de corte.
                s.layer = 0;
                s
            }
        };
        s.name.clone_from(&l.name);
        s.appearance.opacity = l.opacity;
        (s.hidden, s.locked) = (false, false);
        if let Some((was, _)) = origin
            && let Some(by) = moved(&kin, was)
        {
            if by != [0; 2] {
                s.translate(by.map(|v| f64::from(v) * mm));
            }
            return self.put(s, path, hidden, locked);
        }
        // Longe demais da folha não interessa, e a imagem não cresce sem limite.
        let near = self.page.grow(self.page.w().max(self.page.h()));
        let place = if l.adjust {
            let mask = l.mask.as_ref().filter(|m| m.on);
            mask.map_or(Some(self.page), |m| {
                m.pixels.extent().map(|a| a.shift(l.offset))
            })
            .map(|a| a.cross(self.page))
        } else {
            self.art.reach(l.id).map(|a| a.cross(near))
        };
        let Some(place) = place.filter(|a| !a.is_empty()) else {
            return;
        };
        let raster = if clips.is_empty() && simple(l) {
            let (px, at) = (l.pixels.clone(), place.shift(l.offset.map(|v| -v)));
            Picture::later(place.len() > 250_000, move || px.image(at))
        } else {
            let mut layers: Vec<Layer> = kin.into_iter().cloned().collect();
            for x in &mut layers {
                x.origin = Origin::default();
                if x.id == l.id || clips.iter().any(|c| c.id == x.id) {
                    x.parent = 0;
                }
                if x.id == l.id {
                    (x.hidden, x.locked, x.opacity, x.clip) = (false, false, 100, false);
                }
            }
            Piece {
                dpi: self.art.dpi,
                area: [place.x0, place.y0, place.x1, place.y1],
                layers,
            }
            .picture()
        };
        s.raster = Some(Arc::new(raster));
        s.undyed = None;
        s.angle = 0.;
        s.curves.clear();
        s.paths = vec![
            Bounds {
                min: [place.x0, place.y0].map(|v| f64::from(v) * mm),
                max: [place.x1, place.y1].map(|v| f64::from(v) * mm),
            }
            .rect(),
        ];
        self.put(s, path, hidden, locked);
    }
    fn level(&mut self, parent: u32, path: &[u32], hidden: bool, locked: bool) {
        for (l, clips) in compose::rows(self.art, parent) {
            let (hidden, locked) = (hidden || l.hidden, locked || l.locked);
            if let Some(list) = &l.object {
                self.objects(l, list, path, hidden, locked);
                if clips.is_empty() {
                    continue;
                }
            } else if plain_group(l) && clips.is_empty() {
                let id = if l.link == 0 { self.fresh() } else { l.link };
                let mut path = path.to_vec();
                path.push(id);
                if l.name != format!("Grupo {}", key(&path)) {
                    self.names.insert(key(&path), l.name.clone());
                }
                self.level(l.id, &path, hidden, locked);
                continue;
            }
            self.image(l, &clips, path, hidden, locked);
        }
    }
}
impl Doc {
    /// A prancheta só com peças: cada camada do Avançado vira uma.
    pub fn settled(&self) -> Cow<'_, Doc> {
        let Some(art) = &self.art else {
            return Cow::Borrowed(self);
        };
        let [w, h] = art.canvas(self.size);
        let used = |s: &Shape| s.path().into_iter().max().unwrap_or(0);
        let inside = (art.layers.iter()).flat_map(|l| l.object.iter().flat_map(|o| o.iter()));
        let links = art.layers.iter().map(|l| l.link);
        let most = self
            .shapes
            .iter()
            .chain(inside)
            .map(used)
            .chain(links)
            .max();
        let mut low = Lower {
            art,
            page: Area::new(0, 0, w, h),
            out: vec![],
            names: Names::new(),
            next: most.unwrap_or(0) + 1,
        };
        low.level(0, &[], false, false);
        let (out, mut names) = (low.out, low.names);
        // Um grupo que dividiu a camada com outras peças não perde o nome.
        for (k, name) in &self.group_names {
            let own = |s: &Shape| key(&s.path()).starts_with(k.as_str());
            if !names.contains_key(k) && out.iter().any(own) {
                names.insert(k.clone(), name.clone());
            }
        }
        let mut page = self.clone();
        page.art = None;
        page.art_dpi = Some(art.dpi);
        // Nos projetos da versão 0.7 a arte ficava embaixo das peças.
        page.shapes.splice(0..0, out);
        page.group_names = names;
        Cow::Owned(page)
    }
    /// O mesmo nas pranchetas guardadas, vindas de projetos da versão 0.7.
    pub fn settle_boards(&mut self) {
        for i in 0..self.boards.list.len() {
            let has = self.boards.list[i]
                .sheet
                .as_ref()
                .is_some_and(|s| s.art.is_some());
            if has {
                let mut d = self.board_doc(i).settled().into_owned();
                d.shapes.iter_mut().for_each(|s| s.layer = s.layer.max(1));
                self.boards.list[i].sheet = Some(Arc::new(d.board_sheet(0)));
            }
        }
    }
    /// Para imprimir e exportar: só peças, e cada mistura já calculada com o que há embaixo.
    pub fn with_art(&self) -> Cow<'_, Doc> {
        let mut page = self.settled();
        for i in 0..page.shapes.len() {
            let s = &page.shapes[i];
            if s.mixes() && !s.hidden && !s.no_print {
                let made = mixed(&page.shapes[..i], s, page.size, u32::MAX);
                let page = page.to_mut();
                match made {
                    Some(m) => page.shapes[i] = m,
                    None => page.shapes[i].hidden = true,
                }
            }
        }
        page
    }
}
/// Calcula uma mistura ou um ajuste com as peças que estão embaixo. O resultado é uma
/// imagem comum que, posta por cima delas, mostra a conta pronta.
pub fn mixed(below: &[Shape], s: &Shape, size: Pt, dpi: u32) -> Option<Shape> {
    let piece = s.piece()?;
    let base = piece.base()?;
    let sheet = Bounds::between([0.; 2], size);
    let b = s.frame();
    let low = [0, 1].map(|i| b.min[i].max(sheet.min[i]));
    let high = [0, 1].map(|i| b.max[i].min(sheet.max[i]));
    if (0..2).any(|i| high[i] <= low[i]) {
        return None;
    }
    let dpi = piece.dpi.min(dpi).max(10);
    let mm = 25.4 / f64::from(dpi);
    let low = low.map(|v| (v / mm + 0.02).floor());
    let high = high.map(|v| (v / mm - 0.02).ceil());
    let [w, h] = [0, 1].map(|i| (high[i] - low[i]).max(1.));
    let shot = |list: Vec<Shape>| {
        let page = Doc {
            size: [w * mm, h * mm],
            shapes: list,
            ..Doc::default()
        };
        crate::output::pixels(&page, dpi).ok()
    };
    let part = |s: &Shape| {
        let mut s = s.clone();
        s.no_print = false;
        s.translate(low.map(|v| -v * mm));
        s
    };
    let near = |o: &&Shape| {
        let far = o.appearance.width as f64 + 60.;
        let c = o.frame().pad(far);
        !o.hidden && !o.no_print && (0..2).all(|i| c.min[i] <= b.max[i] && c.max[i] >= b.min[i])
    };
    let back = shot(below.iter().filter(near).map(part).collect())?;
    let mut top = shot(vec![part(s)])?;
    let tuned = base.adjust.then(|| {
        let area = Area::new(0, 0, back.width() as i32, back.height() as i32);
        let mut list = base.effects.clone();
        list.iter_mut()
            .for_each(|e| e.scale(dpi as f32 / piece.dpi as f32));
        effects::tune(back.as_raw(), area, &list)
    });
    let unit = |p: &[u8]| [p[0], p[1], p[2]].map(|v| f32::from(v) / 255.);
    for (i, (p, q)) in top.pixels_mut().zip(back.pixels()).enumerate() {
        if p[3] == 0 || q[3] == 0 {
            if tuned.is_some() {
                p[3] = 0;
            }
            continue;
        }
        let under = f32::from(q[3]) / 255.;
        let c = match &tuned {
            Some(list) => {
                p[3] = (f32::from(p[3]) * under).round() as u8;
                list[i]
            }
            None => {
                let own = unit(&p.0);
                let mix = blend::mix(base.blend, unit(&q.0), own);
                std::array::from_fn(|k| own[k] + (mix[k] - own[k]) * under)
            }
        };
        for k in 0..3 {
            p[k] = (c[k].clamp(0., 1.) * 255.).round() as u8;
        }
    }
    let mut out = s.clone();
    out.paths = vec![
        Bounds {
            min: low.map(|v| v * mm),
            max: [low[0] + w, low[1] + h].map(|v| v * mm),
        }
        .rect(),
    ];
    out.appearance.opacity = 100;
    out.appearance.shadow = None;
    out.raster = Some(Arc::new(Picture::from_pixels(top)));
    out.undyed = None;
    Some(out)
}
/// Grava e lê com cuidado: um projeto adulterado não pode derrubar o programa.
pub fn check(piece: &Piece) -> Result<()> {
    anyhow::ensure!(piece.valid(), "Camadas da imagem inválidas");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::Mask;
    use super::super::effects::{Effect, Kind};
    use super::super::tests::square;
    use super::*;

    fn photo(name: &str, b: Bounds) -> Shape {
        let img = image::RgbaImage::from_fn(300, 200, |x, y| {
            image::Rgba([x as u8, y as u8, 90, if x < 40 { 0 } else { 255 }])
        });
        let mut s = Shape::new(name, vec![b.rect()], INK);
        s.action = Action::Print;
        s.raster = Some(Arc::new(Picture::from_pixels(img)));
        s
    }
    fn at(list: [f64; 4]) -> Bounds {
        Bounds::between([list[0], list[1]], [list[2], list[3]])
    }
    fn piece(name: &str, b: [f64; 4]) -> Shape {
        let mut s = Shape::new(name, vec![at(b).rect()], [200, 30, 40]);
        s.fill = true;
        s
    }
    fn desk() -> Doc {
        let mut shapes = vec![
            photo("Foto", at([5., 5., 35., 25.])),
            piece("Quadro", [30., 30., 50., 50.]),
            photo("Virada", at([50., 50., 80., 70.])),
            piece("A", [10., 60., 20., 70.]),
            piece("B", [22., 60., 32., 70.]),
            piece("C", [34., 60., 44., 70.]),
            piece("Oculta", [0., 0., 9., 9.]),
        ];
        shapes[2].rotate([65., 60.], 30.);
        for (i, sub) in [(3, vec![]), (4, vec![1]), (5, vec![1])] {
            shapes[i].group = 7;
            shapes[i].subgroups = sub;
        }
        shapes[0].appearance.opacity = 60;
        shapes[0].layer = 4;
        shapes[1].layer = 9;
        shapes[6].hidden = true;
        shapes[6].locked = true;
        let mut doc = Doc {
            size: [100., 100.],
            shapes,
            ..Doc::default()
        };
        doc.group_names.insert("7".into(), "Selos".into());
        doc
    }
    fn lifted(doc: &Doc) -> Doc {
        let mut up = doc.clone();
        up.art = Some(Arc::new(lift(doc)));
        up.shapes.clear();
        up
    }
    fn near(a: &image::RgbaImage, b: &image::RgbaImage, slack: u8) -> f64 {
        assert_eq!(a.dimensions(), b.dimensions());
        let bad = (a.pixels().zip(b.pixels())).filter(|(a, b)| {
            a[3].abs_diff(b[3]) > slack
                || (a[3] > 24 && (0..3).any(|i| a[i].abs_diff(b[i]) > slack))
        });
        bad.count() as f64 / a.pixels().len() as f64
    }
    #[test]
    fn what_nobody_touched_comes_back_the_same() {
        let doc = desk();
        let up = lifted(&doc);
        let art = up.art.as_ref().unwrap();
        let names: Vec<_> = art.children(0).map(|l| l.name.as_str()).collect();
        assert_eq!(names[..5], ["Foto", "Quadro", "Virada", "Selos", "Oculta"]);
        assert_eq!(*up.settled(), doc);
        // Uma volta completa no arquivo também.
        let back: Doc =
            serde_json::from_str(&serde_json::to_string(&*up.settled()).unwrap()).unwrap();
        assert_eq!(back, doc);
        // E o que se vê é igual dos dois lados.
        let [w, h] = art.canvas(doc.size);
        let seen = compose::render(art, Area::new(0, 0, w, h));
        let seen = image::RgbaImage::from_raw(w as u32, h as u32, seen).unwrap();
        let mut plain = doc.clone();
        plain.shapes.iter_mut().for_each(|s| s.no_print = false);
        let drawn = crate::output::pixels(&plain, art.dpi).unwrap();
        let off = near(&seen, &drawn, 24);
        assert!(off < 0.02, "{off}");
    }
    #[test]
    fn moving_a_layer_only_moves_the_piece() {
        let doc = desk();
        let mut up = lifted(&doc);
        let art = Arc::make_mut(up.art.as_mut().unwrap());
        let mm = 25.4 / f64::from(art.dpi);
        let id = art.layers.iter().find(|l| l.name == "Foto").unwrap().id;
        art.shift(id, [10, -4]);
        let g = art.layers.iter().find(|l| l.group).unwrap().id;
        art.shift(g, [0, 20]);
        art.duplicate(g);
        let page = up.settled();
        let mut want = doc.shapes[0].clone();
        want.translate([10. * mm, -4. * mm]);
        let near = |a: Bounds, b: Bounds| {
            (0..2).all(|i| (a.min[i] - b.min[i]).abs() < 1e-9 && (a.max[i] - b.max[i]).abs() < 1e-9)
        };
        let s = &page.shapes[0];
        assert!(near(s.bbox(), want.bbox()) && s.raster == want.raster && s.layer == 4);
        assert_eq!(page.shapes.len(), doc.shapes.len() + 3);
        // A cópia do grupo é outro grupo.
        let groups: std::collections::BTreeSet<_> = page.shapes.iter().map(|s| s.group).collect();
        assert_eq!(groups.len(), 3, "{groups:?}");
    }
    #[test]
    fn effects_and_masks_travel_inside_the_image() {
        let mut art = Art::new(100);
        let low = square(
            &mut art,
            "Base",
            Area::new(20, 20, 120, 100),
            [200, 60, 20, 255],
        );
        let top = square(
            &mut art,
            "Presa",
            Area::new(0, 0, 70, 200),
            [20, 60, 200, 255],
        );
        art.get_mut(top).unwrap().clip = true;
        let mut pixels = Pixels::default();
        pixels.fill(Area::new(20, 20, 120, 60), [0, 0, 0, 255]);
        let l = art.get_mut(low).unwrap();
        l.mask = Some(Mask { pixels, on: true });
        l.effects.push(Effect::new(Kind::Shadow));
        l.opacity = 50;
        let mut doc = Doc {
            size: [50.8; 2],
            ..Doc::default()
        };
        doc.art = Some(Arc::new(art.clone()));
        let mut page = doc.settled().into_owned();
        assert_eq!(page.shapes.len(), 1);
        assert_eq!(page.shapes[0].appearance.opacity, 50);
        let all = Area::new(0, 0, 200, 200);
        let shot = |a: &Art| image::RgbaImage::from_raw(200, 200, compose::render(a, all)).unwrap();
        let out = crate::output::pixels(&page, 100).unwrap();
        assert!(near(&shot(&art), &out, 24) < 0.002);
        // Ida e volta pelo arquivo conserva as camadas.
        page = serde_json::from_str(&serde_json::to_string(&page).unwrap()).unwrap();
        let again = lift(&page);
        let l = again.layers.iter().find(|l| l.name == "Base").unwrap();
        assert!(l.mask.is_some() && l.effects.len() == 1 && l.opacity == 50);
        assert!(near(&shot(&again), &shot(&art), 1) < 0.001);
        // Dobrada no Desenhar, continua editável e com o dobro do tamanho.
        page.shapes[0].transform(|p| p.map(|v| v * 0.5));
        let half = lift(&page);
        let l = half.layers.iter().find(|l| l.name == "Base").unwrap();
        let e = half.extent(l.id).unwrap();
        assert!((e.w() - 50).abs() <= 1 && (e.h() - 40).abs() <= 1, "{e:?}");
        assert!((l.effects[0].v[1] - 6.).abs() < 0.2);
    }
    #[test]
    fn a_picture_far_from_the_sheet_survives_both_tabs() {
        // Sobra de uma prancheta excluída, a três folhas de distância.
        let img = image::RgbaImage::from_pixel(60, 40, image::Rgba([200, 30, 30, 255]));
        let base = Shape::new("Foto", vec![], INK);
        let b = Bounds::between([310., 5.], [350., 32.]);
        let doc = Doc {
            size: [100.; 2],
            shapes: vec![crate::images::raster_shape(&base, &img, b).unwrap()],
            ..Doc::default()
        };
        let back = lifted(&doc).settled().into_owned();
        assert_eq!(back.shapes.len(), 1);
        assert!(back.shapes[0].raster == doc.shapes[0].raster);
        let (a, b) = (back.shapes[0].bbox(), doc.shapes[0].bbox());
        assert!((a.min[0] - b.min[0]).abs() < 0.2 && (a.max[1] - b.max[1]).abs() < 0.2);
    }
    #[test]
    fn blends_and_adjustments_look_the_same_when_printed() {
        let mut art = Art::new(100);
        square(
            &mut art,
            "Fundo",
            Area::new(10, 10, 190, 150),
            [220, 180, 40, 255],
        );
        square(
            &mut art,
            "Meio",
            Area::new(60, 40, 120, 140),
            [40, 160, 220, 180],
        );
        let m = square(
            &mut art,
            "Mista",
            Area::new(30, 60, 180, 120),
            [230, 40, 120, 220],
        );
        art.get_mut(m).unwrap().blend = Blend::Multiply;
        art.get_mut(m).unwrap().opacity = 80;
        let mut tune = Layer::new(0, "Ajuste");
        tune.adjust = true;
        tune.effects.push(Effect::new(Kind::Invert));
        tune.opacity = 70;
        let mut pixels = Pixels::default();
        pixels.fill(Area::new(0, 0, 100, 200), [0, 0, 0, 255]);
        tune.mask = Some(Mask { pixels, on: true });
        art.insert(tune);
        let mut doc = Doc {
            size: [50.8; 2],
            ..Doc::default()
        };
        doc.art = Some(Arc::new(art.clone()));
        let all = Area::new(0, 0, 200, 200);
        let seen = image::RgbaImage::from_raw(200, 200, compose::render(&art, all)).unwrap();
        let png = crate::output::encode(&doc, "png", 100).unwrap();
        let out = image::load_from_memory(&png).unwrap().into_rgba8();
        let off = near(&seen, &out, 8);
        assert!(off < 0.01, "{off}");
        // Na volta, a mistura e o ajuste ainda são camadas.
        let again = lift(&doc.settled());
        let kinds: Vec<_> = again.children(0).map(|l| (l.blend, l.adjust)).collect();
        assert_eq!(kinds[2], (Blend::Multiply, false));
        assert_eq!(kinds[3], (Blend::Normal, true));
    }
    #[test]
    fn a_crowded_drawing_shares_layers() {
        let mut doc = desk();
        for i in 0..300 {
            let x = f64::from(i % 20) * 5.;
            let y = f64::from(i / 20) * 5.;
            doc.shapes
                .push(piece(&format!("P{i}"), [x, y, x + 3., y + 3.]));
        }
        let up = lifted(&doc);
        assert!(up.art.as_ref().unwrap().layers.len() < 12);
        assert_eq!(*up.settled(), doc);
    }
}
