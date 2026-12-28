// SPDX-License-Identifier: GPL-3.0-or-later
//! Pranchetas: várias páginas no mesmo projeto.
//! A prancheta ativa mora no próprio [`Doc`], então desenho, corte e exportação
//! trabalham com ela sem saber das outras. As demais ficam guardadas em [`Board`].
use crate::arte::Art;
use crate::model::{
    Bleed, Bounds, Doc, Guides, Pt, Registration, Shape, bounds, load_project_shapes,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

/// Espaço de fábrica entre pranchetas, em mm.
pub const GAP: f64 = 60.;
pub const MOST: usize = 100;

/// Tudo o que muda de uma prancheta para outra.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub size: Pt,
    #[serde(default, deserialize_with = "load_project_shapes")]
    pub shapes: Vec<Shape>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layer_names: BTreeMap<u32, String>,
    #[serde(default)]
    pub guides: Guides,
    #[serde(default)]
    pub registration_settings: Registration,
    #[serde(default)]
    pub marks: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bleed: Option<f64>,
    #[serde(default, skip_serializing_if = "Bleed::plain")]
    pub bleed_keep: Bleed,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<Arc<Art>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art_dpi: Option<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub group_names: BTreeMap<String, String>,
}
impl Sheet {
    pub fn blank(size: Pt) -> Self {
        let doc = Doc::default();
        Self {
            size,
            shapes: vec![],
            layer_names: BTreeMap::new(),
            guides: doc.guides,
            registration_settings: doc.registration_settings,
            marks: false,
            bleed: None,
            bleed_keep: doc.bleed_keep,
            art: None,
            art_dpi: None,
            group_names: BTreeMap::new(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Board {
    /// Não muda nem se repete dentro do projeto.
    pub id: u32,
    pub name: String,
    /// Canto superior esquerdo no mapa, em mm.
    pub at: Pt,
    /// Vazio na prancheta ativa, que está no documento.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Arc<Sheet>>,
}
/// Lista vazia quer dizer uma prancheta só, como nos projetos antigos.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Boards {
    pub active: usize,
    pub list: Vec<Board>,
}
impl Boards {
    pub fn single(&self) -> bool {
        self.list.is_empty()
    }
}
fn same(a: &Option<Arc<Art>>, b: &Option<Arc<Art>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
        (None, None) => true,
        _ => false,
    }
}
/// Uma prancheta vista de fora, esteja ela no documento ou guardada.
struct Face<'a> {
    size: Pt,
    shapes: &'a [Shape],
    layer_names: &'a BTreeMap<u32, String>,
    guides: &'a Guides,
    registration_settings: Registration,
    marks: bool,
    bleed: Option<f64>,
    bleed_keep: Bleed,
    art: &'a Option<Arc<Art>>,
    art_dpi: Option<u32>,
    group_names: &'a BTreeMap<String, String>,
}
impl PartialEq for Face<'_> {
    fn eq(&self, o: &Self) -> bool {
        self.size == o.size
            && self.marks == o.marks
            && self.bleed == o.bleed
            && self.bleed_keep == o.bleed_keep
            && self.registration_settings == o.registration_settings
            && self.guides == o.guides
            && self.layer_names == o.layer_names
            && self.group_names == o.group_names
            && same(self.art, o.art)
            && self.shapes == o.shapes
    }
}
/// Escolher outra prancheta não é uma alteração do projeto.
impl PartialEq for Doc {
    fn eq(&self, o: &Self) -> bool {
        self.material == o.material
            && self.unchecked == o.unchecked
            && self.follow_dash == o.follow_dash
            && (self.pressure, self.speed, self.passes, self.blade)
                == (o.pressure, o.speed, o.passes, o.blade)
            && self.boards.list.len() == o.boards.list.len()
            && (self.boards.list.iter().zip(&o.boards.list))
                .all(|(a, b)| a.id == b.id && a.at == b.at && a.name == b.name)
            && (0..self.board_count()).all(|i| {
                let stored = |d: &Self| d.boards.list.get(i).and_then(|b| b.sheet.clone());
                match (stored(self), stored(o)) {
                    (Some(a), Some(b)) if Arc::ptr_eq(&a, &b) => true,
                    _ => self.face(i) == o.face(i),
                }
            })
    }
}
/// Lado da prancheta em uso em que entra a nova.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}
impl Doc {
    fn face(&self, i: usize) -> Face<'_> {
        if let Some(s) = self.boards.list.get(i).and_then(|b| b.sheet.as_ref()) {
            return Face {
                size: s.size,
                shapes: &s.shapes,
                layer_names: &s.layer_names,
                guides: &s.guides,
                registration_settings: s.registration_settings,
                marks: s.marks,
                bleed: s.bleed,
                bleed_keep: s.bleed_keep,
                art: &s.art,
                art_dpi: s.art_dpi,
                group_names: &s.group_names,
            };
        }
        Face {
            size: self.size,
            shapes: &self.shapes,
            layer_names: &self.layer_names,
            guides: &self.guides,
            registration_settings: self.registration_settings,
            marks: self.marks,
            bleed: self.bleed,
            bleed_keep: self.bleed_keep,
            art: &self.art,
            art_dpi: self.art_dpi,
            group_names: &self.group_names,
        }
    }
    pub fn board_count(&self) -> usize {
        self.boards.list.len().max(1)
    }
    pub fn board(&self) -> usize {
        self.boards.active
    }
    /// Número fixo da prancheta, para guardar vistas e imagens dela.
    pub fn board_id(&self, i: usize) -> u32 {
        self.boards.list.get(i).map_or(1, |b| b.id)
    }
    pub fn board_name(&self, i: usize) -> String {
        self.boards
            .list
            .get(i)
            .map(|b| b.name.trim())
            .filter(|n| !n.is_empty())
            .map_or_else(|| format!("Prancheta {}", i + 1), str::to_owned)
    }
    pub fn board_size(&self, i: usize) -> Pt {
        self.face(i).size
    }
    pub fn board_shapes(&self, i: usize) -> &[Shape] {
        self.face(i).shapes
    }
    pub fn board_art(&self, i: usize) -> Option<&Arc<Art>> {
        self.face(i).art.as_ref()
    }
    pub fn board_at(&self, i: usize) -> Pt {
        self.boards.list.get(i).map_or([0.; 2], |b| b.at)
    }
    /// Área da prancheta no mapa.
    pub fn board_area(&self, i: usize) -> Bounds {
        let ([x, y], [w, h]) = (self.board_at(i), self.board_size(i));
        Bounds {
            min: [x, y],
            max: [x + w, y + h],
        }
    }
    /// Canto da prancheta `i` contado a partir da ativa.
    pub fn board_offset(&self, i: usize) -> Pt {
        let (a, b) = (self.board_at(i), self.board_at(self.board()));
        [a[0] - b[0], a[1] - b[1]]
    }
    /// Um documento só com a prancheta `i`, para exportar ou ver em miniatura.
    pub fn board_doc(&self, i: usize) -> Doc {
        let f = self.face(i);
        Doc {
            size: f.size,
            shapes: f.shapes.to_vec(),
            layer_names: f.layer_names.clone(),
            guides: f.guides.clone(),
            registration_settings: f.registration_settings,
            marks: f.marks,
            bleed: f.bleed,
            bleed_keep: f.bleed_keep,
            art: f.art.clone(),
            art_dpi: f.art_dpi,
            group_names: f.group_names.clone(),
            boards: Boards::default(),
            unchecked: self.unchecked,
            follow_dash: self.follow_dash,
            material: self.material.clone(),
            pressure: self.pressure,
            speed: self.speed,
            passes: self.passes,
            blade: self.blade,
        }
    }
    fn swap_sheet(&mut self, s: &mut Sheet) {
        use std::mem::swap;
        swap(&mut self.size, &mut s.size);
        swap(&mut self.shapes, &mut s.shapes);
        swap(&mut self.layer_names, &mut s.layer_names);
        swap(&mut self.guides, &mut s.guides);
        swap(
            &mut self.registration_settings,
            &mut s.registration_settings,
        );
        swap(&mut self.marks, &mut s.marks);
        swap(&mut self.bleed, &mut s.bleed);
        swap(&mut self.bleed_keep, &mut s.bleed_keep);
        swap(&mut self.art, &mut s.art);
        swap(&mut self.art_dpi, &mut s.art_dpi);
        swap(&mut self.group_names, &mut s.group_names);
    }
    /// Põe a prancheta `i` no documento e guarda a que estava nele.
    pub fn use_board(&mut self, i: usize) {
        if i == self.boards.active || i >= self.boards.list.len() {
            return;
        }
        let Some(mut sheet) = self.boards.list[i].sheet.take() else {
            return;
        };
        let old = std::mem::replace(&mut self.boards.active, i);
        self.swap_sheet(Arc::make_mut(&mut sheet));
        self.boards.list[old].sheet = Some(sheet);
    }
    fn listed(&mut self) {
        if self.boards.list.is_empty() {
            self.boards.list.push(Board {
                id: 1,
                name: String::new(),
                at: [0.; 2],
                sheet: None,
            });
            self.boards.active = 0;
        }
    }
    /// Acrescenta uma prancheta à direita da última. Devolve o número dela.
    pub fn add_board(&mut self, sheet: Sheet, name: String) -> Result<usize> {
        self.add_board_to(sheet, name, Side::Right, GAP)
    }
    /// Acrescenta uma prancheta em um dos lados da ativa, depois das que já estão lá.
    pub fn add_board_to(
        &mut self,
        sheet: Sheet,
        name: String,
        to: Side,
        gap: f64,
    ) -> Result<usize> {
        ensure!(
            self.board_count() < MOST,
            "Limite de {MOST} pranchetas por projeto"
        );
        self.listed();
        let id = self.boards.list.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        let mut at = self.board_at(self.board());
        // Só a fileira ou a coluna da ativa empurra a nova.
        let (go, side) = match to {
            Side::Left | Side::Right => (0, 1),
            Side::Above | Side::Below => (1, 0),
        };
        let back = matches!(to, Side::Left | Side::Above);
        let lane = (0..self.board_count())
            .map(|i| self.board_area(i))
            .filter(|a| a.min[side] < at[side] + sheet.size[side] && a.max[side] > at[side]);
        at[go] = if back {
            lane.map(|a| a.min[go]).fold(f64::INFINITY, f64::min) - gap - sheet.size[go]
        } else {
            lane.map(|a| a.max[go]).fold(f64::NEG_INFINITY, f64::max) + gap
        };
        self.boards.list.push(Board {
            id,
            name,
            at,
            sheet: Some(Arc::new(sheet)),
        });
        Ok(self.boards.list.len() - 1)
    }
    /// Cópia do conteúdo de uma prancheta.
    pub fn board_sheet(&self, i: usize) -> Sheet {
        let d = self.board_doc(i);
        Sheet {
            size: d.size,
            shapes: d.shapes,
            layer_names: d.layer_names,
            guides: d.guides,
            registration_settings: d.registration_settings,
            marks: d.marks,
            bleed: d.bleed,
            bleed_keep: d.bleed_keep,
            art: d.art,
            art_dpi: d.art_dpi,
            group_names: d.group_names,
        }
    }
    pub fn copy_board(&mut self, i: usize, to: Side, gap: f64) -> Result<usize> {
        let name = format!("{} (cópia)", self.board_name(i));
        self.add_board_to(self.board_sheet(i), name, to, gap)
    }
    /// Tira só a folha. As peças ficam no mesmo ponto do mapa e passam para a prancheta em
    /// uso. Devolve quantas ficaram.
    pub fn remove_board(&mut self, i: usize) -> usize {
        if self.boards.list.len() < 2 || i >= self.boards.list.len() {
            return 0;
        }
        if i == self.boards.active {
            self.use_board(if i + 1 < self.boards.list.len() {
                i + 1
            } else {
                i - 1
            });
        }
        let by = self.board_offset(i);
        let left = self.board_doc(i);
        self.boards.list.remove(i);
        if self.boards.active > i {
            self.boards.active -= 1;
        }
        self.adopt(left, by)
    }
    /// Junta à prancheta em uso as peças de outra, afastadas por `by`.
    fn adopt(&mut self, left: Doc, by: Pt) -> usize {
        let whole = |d: Doc| {
            let mut d = d.settled().into_owned();
            d.shapes.iter_mut().for_each(|s| s.layer = s.layer.max(1));
            d
        };
        let left = whole(left);
        if left.shapes.is_empty() {
            return 0;
        }
        if self.art.is_some() {
            *self = whole(std::mem::take(self));
        }
        // Os grupos das duas podem usar os mesmos números.
        let top = self.shapes.iter().map(|s| s.group).max().unwrap_or(0);
        for (key, name) in left.group_names {
            let (first, rest) = key.split_once('/').unwrap_or((&key, ""));
            let Ok(id) = first.parse::<u32>() else {
                continue;
            };
            let slash = if rest.is_empty() { "" } else { "/" };
            let key = format!("{}{slash}{rest}", id.saturating_add(top));
            self.group_names.insert(key, name);
        }
        for (id, name) in left.layer_names {
            self.layer_names.entry(id).or_insert(name);
        }
        let count = left.shapes.len();
        self.shapes.extend(left.shapes.into_iter().map(|mut s| {
            s.translate(by);
            if s.group != 0 {
                s.group = s.group.saturating_add(top);
            }
            s
        }));
        count
    }
    /// Troca a ordem na lista. O lugar no mapa não muda.
    pub fn shift_board(&mut self, i: usize, down: bool) {
        let j = if down { i + 1 } else { i.wrapping_sub(1) };
        if i.max(j) >= self.boards.list.len() {
            return;
        }
        self.boards.list.swap(i, j);
        let a = &mut self.boards.active;
        *a = match *a {
            k if k == i => j,
            k if k == j => i,
            k => k,
        };
    }
    pub fn rename_board(&mut self, i: usize, name: &str) {
        self.listed();
        if let Some(b) = self.boards.list.get_mut(i) {
            b.name = name.trim().chars().take(60).collect();
        }
    }
    pub fn place_board(&mut self, i: usize, at: Pt) {
        if let Some(b) = self.boards.list.get_mut(i) {
            b.at = at.map(|v| v.clamp(-100_000., 100_000.));
        }
    }
    /// Muda a medida e afasta ou aproxima as vizinhas: as da direita, na mesma fileira, e as
    /// fileiras de baixo. Os espaços entre elas continuam os mesmos.
    pub fn resize_board(&mut self, i: usize, size: Pt) {
        let size = size.map(|v| v.clamp(1., 10_000.));
        let old = self.board_area(i);
        let areas: Vec<_> = (0..self.board_count())
            .map(|k| self.board_area(k))
            .collect();
        match self.boards.list.get_mut(i).and_then(|b| b.sheet.as_mut()) {
            Some(s) => Arc::make_mut(s).size = size,
            None => self.size = size,
        }
        let in_row = |a: &Bounds| a.min[1] < old.max[1] && a.max[1] > old.min[1];
        let wider = size[0] - old.size()[0];
        // A fileira desce até onde a mais alta dela termina.
        let floor = |own: f64| {
            (areas.iter().enumerate())
                .filter(|&(k, a)| k != i && in_row(a))
                .map(|(_, a)| a.max[1])
                .fold(own, f64::max)
        };
        let taller = floor(old.min[1] + size[1]) - floor(old.max[1]);
        let under = floor(old.max[1]);
        for (k, a) in areas.iter().enumerate().filter(|&(k, _)| k != i) {
            let mut at = a.min;
            if a.min[1] >= under - 1e-6 {
                at[1] += taller;
            } else if in_row(a) && a.min[0] >= old.max[0] - 1e-6 {
                at[0] += wider;
            }
            if at != a.min {
                self.place_board(k, at);
            }
        }
    }
    /// Todas com a mesma medida, sem mudar os espaços.
    pub fn resize_all_boards(&mut self, size: Pt) {
        for i in 0..self.board_count() {
            self.resize_board(i, size);
        }
    }
    /// Alinha as pranchetas em fileiras de `cols`, na ordem da lista.
    pub fn grid_boards(&mut self, cols: usize, gap: f64) {
        let n = self.boards.list.len();
        let mut y = 0.;
        for row in (0..n).collect::<Vec<_>>().chunks(cols.max(1)) {
            let mut x = 0.;
            let mut tall = 0_f64;
            for &i in row {
                let [w, h] = self.board_size(i);
                self.place_board(i, [x, y]);
                x += w + gap;
                tall = tall.max(h);
            }
            y += tall + gap;
        }
    }
    /// Aproxima ou afasta sem desfazer a arrumação: colunas e fileiras ficam onde
    /// estão, só o espaço entre elas passa a ser `gap`.
    pub fn space_boards(&mut self, gap: f64) {
        let n = self.boards.list.len();
        let mut moved = false;
        for axis in 0..2 {
            let mut order: Vec<_> = (0..n).collect();
            order.sort_by(|&a, &b| self.board_at(a)[axis].total_cmp(&self.board_at(b)[axis]));
            let (mut from, mut end, mut shift) = (f64::NAN, f64::NEG_INFINITY, 0.);
            for i in order {
                let a = self.board_area(i);
                if from.is_nan() {
                    from = a.min[axis];
                } else if a.min[axis] >= end - 1e-6 {
                    // Começa uma faixa nova: o vão até a anterior vira `gap`.
                    shift += gap - (a.min[axis] - end);
                    moved = true;
                }
                end = end.max(a.max[axis]);
                let mut at = self.board_at(i);
                at[axis] += shift;
                self.place_board(i, at);
            }
        }
        if !moved && n > 1 {
            // Tudo encavalado: não há faixas a separar.
            self.grid_boards(((n as f64).sqrt().ceil()) as usize, gap);
        }
    }
    pub fn check_boards(&self) -> Result<()> {
        let list = &self.boards.list;
        ensure!(list.len() <= MOST, "Pranchetas demais no projeto");
        if list.is_empty() {
            return Ok(());
        }
        ensure!(
            self.boards.active < list.len()
                && (list.iter().enumerate())
                    .all(|(i, b)| b.sheet.is_none() == (i == self.boards.active)),
            "Lista de pranchetas inválida"
        );
        let mut ids: Vec<_> = list.iter().map(|b| b.id).collect();
        ids.sort_unstable();
        ids.dedup();
        ensure!(ids.len() == list.len(), "Pranchetas com o mesmo número");
        for (i, b) in list.iter().enumerate() {
            ensure!(
                b.at.iter().all(|v| v.abs() <= 100_000.) && b.name.chars().count() <= 200,
                "Prancheta fora do mapa"
            );
            if b.sheet.is_some() {
                self.board_doc(i).validate()?;
            }
        }
        Ok(())
    }
    /// Prancheta sob um ponto contado a partir da ativa.
    pub fn board_under(&self, [x, y]: Pt) -> Option<usize> {
        let [ax, ay] = self.board_at(self.board());
        let inside = |&i: &usize| self.board_area(i).contains([x + ax, y + ay]);
        let active = self.board();
        Some(active)
            .filter(inside)
            .or_else(|| (0..self.board_count()).rev().find(inside))
    }
    /// Leva peças da ativa para outra prancheta, no mesmo ponto do mapa.
    pub fn send_to_board(&mut self, picks: &[usize], to: usize) -> Vec<usize> {
        let [dx, dy] = self.board_offset(to);
        let mut picks = picks.to_vec();
        picks.sort_unstable();
        let mut items: Vec<_> = picks.iter().rev().map(|&i| self.shapes.remove(i)).collect();
        items.reverse();
        self.use_board(to);
        // Grupos da outra prancheta podem usar os mesmos números.
        let top = self.shapes.iter().map(|s| s.group).max().unwrap_or(0);
        for s in &mut items {
            s.translate([-dx, -dy]);
            if s.group != 0 {
                s.group += top;
            }
        }
        let first = self.shapes.len();
        self.shapes.extend(items);
        (first..self.shapes.len()).collect()
    }
    /// Retângulo que envolve todas as pranchetas, contado a partir da ativa.
    pub fn all_boards(&self) -> Bounds {
        let [ax, ay] = self.board_at(self.board());
        let mut all = self.board_area(self.board());
        for i in 0..self.board_count() {
            let a = self.board_area(i);
            for k in 0..2 {
                all.min[k] = all.min[k].min(a.min[k]);
                all.max[k] = all.max[k].max(a.max[k]);
            }
        }
        Bounds {
            min: [all.min[0] - ax, all.min[1] - ay],
            max: [all.max[0] - ax, all.max[1] - ay],
        }
    }
}
/// Centro das peças escolhidas, que decide em qual prancheta elas caíram.
pub fn middle(shapes: &[Shape], picks: &[usize]) -> Option<Pt> {
    bounds(picks.iter().filter_map(|&i| shapes.get(i))).map(Bounds::center)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::INK;

    fn piece(x: f64) -> Shape {
        Shape::new(
            "Peça",
            vec![Bounds::between([x, 10.], [x + 20., 30.]).rect()],
            INK,
        )
    }
    fn three() -> Doc {
        let mut d = Doc {
            size: [100., 100.],
            shapes: vec![piece(10.)],
            ..Doc::default()
        };
        d.add_board(Sheet::blank([50., 80.]), "Frente".into())
            .unwrap();
        d.add_board(Sheet::blank([200., 40.]), String::new())
            .unwrap();
        d
    }
    #[test]
    fn switching_is_not_a_change_and_editing_is() {
        let mut d = three();
        let before = d.clone();
        assert_eq!(d.board_at(1), [100. + GAP, 0.]);
        assert_eq!(d.board_at(2), [150. + 2. * GAP, 0.]);
        d.use_board(2);
        assert_eq!((d.size, d.shapes.len(), d.board()), ([200., 40.], 0, 2));
        assert_eq!(d, before);
        assert_eq!(d.board_shapes(0).len(), 1);
        d.shapes.push(piece(1.));
        assert_ne!(d, before);
        d.use_board(0);
        assert_ne!(d, before);
        assert_eq!(d.board_name(1), "Frente");
        assert_eq!(d.board_name(2), "Prancheta 3");
    }
    #[test]
    fn old_projects_stay_the_same_and_new_ones_survive_the_file() -> Result<()> {
        let single = Doc::default();
        let text = serde_json::to_string(&single)?;
        assert!(!text.contains("boards") && !text.contains("\"art\""));
        assert_eq!(serde_json::from_str::<Doc>(&text)?, single);
        let mut d = three();
        d.use_board(1);
        let back: Doc = serde_json::from_slice(&crate::output::encode(&d, "cisnel", 96)?)?;
        back.validate()?;
        assert_eq!(back, d);
        assert_eq!(back.board(), 1);
        // Duas ativas ao mesmo tempo não são um projeto válido.
        d.boards.list[0].sheet = None;
        assert!(d.validate().is_err());
        Ok(())
    }
    #[test]
    fn removing_and_moving_keep_the_active_one() {
        let mut d = three();
        d.use_board(1);
        d.remove_board(0);
        assert_eq!((d.board(), d.board_count(), d.size), (0, 2, [50., 80.]));
        d.shift_board(0, true);
        assert_eq!((d.board(), d.size), (1, [50., 80.]));
        d.remove_board(1);
        assert_eq!((d.board(), d.size), (0, [200., 40.]));
        d.remove_board(0);
        assert_eq!(d.board_count(), 1);
        d.check_boards().unwrap();
    }
    #[test]
    fn removing_a_board_leaves_its_pieces_in_place() {
        let mut d = three();
        let q = |x: f64, group| {
            let mut s = Shape::new(
                "Q",
                vec![Bounds::between([x, 5.], [x + 10., 15.]).rect()],
                INK,
            );
            s.group = group;
            s
        };
        // Onde cada peça está no mapa, sem olhar de quem ela é.
        let map = |d: &Doc| -> Vec<[i64; 2]> {
            let mut all: Vec<_> = (0..d.board_count())
                .flat_map(|i| {
                    let [x, y] = d.board_at(i);
                    d.board_shapes(i).iter().map(move |s| {
                        let m = s.bbox().min;
                        [(m[0] + x) * 100., (m[1] + y) * 100.].map(|v| v.round() as i64)
                    })
                })
                .collect();
            all.sort_unstable();
            all
        };
        d.shapes = vec![q(5., 1)];
        d.use_board(1);
        d.shapes = vec![q(20., 1), q(40., 1)];
        d.group_names.insert("1".into(), "Par".into());
        d.group_names.insert("1/4".into(), "Dentro".into());
        d.layer_names.insert(3, "Vinil".into());
        d.use_board(2);
        d.shapes = vec![q(1., 0)];
        d.use_board(0);
        let before = map(&d);
        assert!(before.len() >= 4);
        // A do meio, com a primeira em uso.
        assert_eq!(d.remove_board(1), 2);
        assert_eq!((d.board(), d.board_count(), d.shapes.len()), (0, 2, 3));
        assert_eq!(map(&d), before);
        assert_eq!(d.shapes[1].group, d.shapes[2].group);
        assert_ne!(d.shapes[0].group, d.shapes[1].group);
        assert_eq!(d.group_names["2"], "Par");
        assert_eq!(d.group_names["2/4"], "Dentro");
        assert_eq!(d.layer_names[&3], "Vinil");
        // A própria em uso: a vizinha recebe.
        assert_eq!(d.remove_board(0), 3);
        assert_eq!((d.board_count(), d.shapes.len()), (1, 4));
        assert_eq!(map(&d), before);
        d.check_boards().unwrap();
    }
    #[test]
    fn a_new_board_goes_beside_or_below() {
        let mut d = three();
        let blank = || Sheet::blank([50., 50.]);
        let i = d
            .add_board_to(blank(), String::new(), Side::Below, 20.)
            .unwrap();
        assert_eq!(d.board_at(i), [0., 120.]);
        // Outra embaixo passa da que já está lá.
        let i = d
            .add_board_to(blank(), String::new(), Side::Below, 20.)
            .unwrap();
        assert_eq!(d.board_at(i), [0., 190.]);
        d.use_board(3);
        let i = d.copy_board(3, Side::Right, 20.).unwrap();
        assert_eq!(d.board_at(i), [70., 120.]);
        // Para trás a folha nova termina antes da vizinha.
        d.use_board(0);
        let i = d
            .add_board_to(blank(), String::new(), Side::Left, 20.)
            .unwrap();
        assert_eq!(d.board_at(i), [-70., 0.]);
        let i = d
            .add_board_to(blank(), String::new(), Side::Above, 20.)
            .unwrap();
        assert_eq!(d.board_at(i), [0., -70.]);
    }
    #[test]
    fn the_neighbours_follow_a_new_size() {
        let mut d = three();
        d.add_board_to(Sheet::blank([100.; 2]), String::new(), Side::Below, 60.)
            .unwrap();
        d.grid_boards(3, 30.);
        let at = |d: &Doc| (0..4).map(|i| d.board_at(i)).collect::<Vec<_>>();
        let before = at(&d);
        assert_eq!(before, [[0., 0.], [130., 0.], [210., 0.], [0., 130.]]);
        // Maior: a fileira anda para a direita e a de baixo desce.
        d.resize_board(0, [300., 250.]);
        assert_eq!(at(&d), [[0., 0.], [330., 0.], [410., 0.], [0., 280.]]);
        // Voltar à medida volta tudo.
        d.resize_board(0, [100., 100.]);
        assert_eq!(at(&d), before);
        // A do meio não mexe na primeira nem na fileira de baixo, que segue a mais alta.
        d.resize_board(1, [80., 90.]);
        assert_eq!(at(&d), [[0., 0.], [130., 0.], [240., 0.], [0., 130.]]);
        d.resize_all_boards([210., 297.]);
        for i in 0..4 {
            assert_eq!(d.board_size(i), [210., 297.]);
            for j in 0..i {
                let (a, b) = (d.board_area(i), d.board_area(j));
                let apart = |k: usize| a.min[k] >= b.max[k] + 29.9 || b.min[k] >= a.max[k] + 29.9;
                assert!(apart(0) || apart(1), "{i} {j}");
            }
        }
    }
    #[test]
    fn spacing_keeps_the_layout() {
        let mut d = three();
        d.grid_boards(2, 30.);
        let at = |d: &Doc| (0..3).map(|i| d.board_at(i)).collect::<Vec<_>>();
        assert_eq!(at(&d), [[0., 0.], [130., 0.], [0., 130.]]);
        d.space_boards(10.);
        // A terceira passa por baixo das duas: as colunas continuam encavaladas com ela.
        assert_eq!(at(&d)[2], [0., 110.]);
        d.grid_boards(3, 30.);
        d.space_boards(5.);
        assert_eq!(at(&d), [[0., 0.], [105., 0.], [160., 0.]]);
        d.space_boards(50.);
        assert_eq!(at(&d), [[0., 0.], [150., 0.], [250., 0.]]);
    }
    #[test]
    fn pieces_change_boards_without_moving_on_the_map() {
        let mut d = three();
        d.shapes[0].group = 1;
        d.shapes[0].translate([165., 0.]);
        let to = d.board_under(middle(&d.shapes, &[0]).unwrap()).unwrap();
        assert_eq!(to, 1);
        assert_eq!(d.send_to_board(&[0], to), [0]);
        assert_eq!(d.board(), 1);
        assert_eq!(d.shapes[0].bbox().min, [10. + 165. - 100. - GAP, 10.]);
        assert!(d.board_shapes(0).is_empty());
    }
}
