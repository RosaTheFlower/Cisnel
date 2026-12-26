// SPDX-License-Identifier: GPL-3.0-or-later
//! Encaixe de peças: arruma os desenhos na folha para gastar menos material.
//!
//! A folha vira uma grade de pontos. Cada peça é posta no lugar mais alto e mais à esquerda
//! em que nenhum ponto dela, com a folga em volta, cai em outro já ocupado. A ordem das peças
//! muda muito o resultado, então várias ordens são tentadas e fica a melhor.
use crate::model::{Bounds, Pt, rings};
use geo::{BooleanOps, MultiPolygon, Rotate};
use std::collections::HashMap;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turns {
    None,
    Half,
    Quarter,
    Free,
}
impl Turns {
    fn angles(self) -> Vec<f64> {
        let n = match self {
            Self::None => 1,
            Self::Half => 2,
            Self::Quarter => 4,
            Self::Free => 16,
        };
        (0..n).map(|i| f64::from(i) * 360. / f64::from(n)).collect()
    }
}
/// O que encaixar. Peças com o mesmo `kind` têm o mesmo desenho.
pub struct Ask {
    pub areas: Vec<MultiPolygon<f64>>,
    pub kinds: Vec<usize>,
    pub size: Pt,
    pub gap: f64,
    pub turns: Turns,
    /// Aproveita os furos das peças grandes.
    pub holes: bool,
    /// Onde é proibido cortar em toda folha: fora da margem e sobre as marcas.
    pub blocked: MultiPolygon<f64>,
    /// O que já está na primeira folha e não vai sair do lugar.
    pub taken: MultiPolygon<f64>,
    pub sheets: usize,
    pub time: Duration,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub sheet: usize,
    pub angle: f64,
    /// Quanto andar depois de girar em torno do centro do desenho.
    pub shift: Pt,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Uma por peça, na ordem do pedido. Vazia quando não coube.
    pub spots: Vec<Option<Spot>>,
    /// Altura usada em cada folha, em mm.
    pub used: Vec<f64>,
    pub tries: usize,
}
impl Found {
    pub fn missing(&self) -> usize {
        self.spots.iter().filter(|s| s.is_none()).count()
    }
    /// Menor é melhor: peças de fora, folhas e altura da última.
    fn cost(&self) -> (usize, usize, f64) {
        let last = self.used.last().copied().unwrap_or(0.);
        // Entre soluções com a mesma última folha, vale a que gasta menos no total.
        let all: f64 = self.used.iter().sum();
        (self.missing(), self.used.len(), last + all / 1000.)
    }
}

/// Grade de pontos, com 64 por palavra.
#[derive(Clone)]
struct Bits {
    w: usize,
    h: usize,
    words: usize,
    rows: Vec<u64>,
    /// Fileiras sem nenhum ponto são puladas.
    any: Vec<bool>,
}
impl Bits {
    fn new(w: usize, h: usize) -> Self {
        let words = w.div_ceil(64).max(1);
        Self {
            w,
            h,
            words,
            rows: vec![0; words * h],
            any: vec![false; h],
        }
    }
    fn row(&self, y: usize) -> &[u64] {
        &self.rows[y * self.words..(y + 1) * self.words]
    }
    /// Pontos tocados por `area`, com `k` pontos por mm e a origem em `from`.
    fn draw(area: &MultiPolygon<f64>, from: Pt, k: f64, w: usize, h: usize) -> Self {
        use resvg::tiny_skia::{FillRule, Mask, PathBuilder, Transform};
        let mut out = Self::new(w, h);
        let mut path = PathBuilder::new();
        for ring in rings(area) {
            for (i, p) in ring.iter().enumerate() {
                let (x, y) = (((p[0] - from[0]) * k) as f32, ((p[1] - from[1]) * k) as f32);
                if i == 0 {
                    path.move_to(x, y)
                } else {
                    path.line_to(x, y)
                }
            }
            path.close();
        }
        let (Some(path), Some(mut mask)) = (path.finish(), Mask::new(w as u32, h as u32)) else {
            return out;
        };
        mask.fill_path(&path, FillRule::EvenOdd, true, Transform::identity());
        for y in 0..h {
            for (x, &v) in mask.data()[y * w..(y + 1) * w].iter().enumerate() {
                if v > 0 {
                    out.rows[y * out.words + x / 64] |= 1 << (x % 64);
                    out.any[y] = true;
                }
            }
        }
        out
    }
    /// Cresce `r` pontos para todo lado. A grade já tem de ter essa sobra em volta.
    fn grown(&self, r: usize) -> Self {
        let mut out = Self::new(self.w, self.h);
        let mut wide = vec![0_u64; self.words];
        for dy in 0..=r {
            let half = ((r * r - dy * dy) as f64).sqrt().round() as usize;
            for y in (0..self.h).filter(|&y| self.any[y]) {
                wide.fill(0);
                // Cada ponto cobre `half` para cada lado: anda para trás e estica.
                spread(self.row(y), half, &mut wide);
                for to in [y.checked_sub(dy), Some(y + dy)].into_iter().flatten() {
                    if to < self.h {
                        let at = to * out.words;
                        for (a, b) in out.rows[at..at + self.words].iter_mut().zip(&wide) {
                            *a |= b;
                        }
                        out.any[to] = true;
                    }
                }
            }
        }
        out
    }
    /// Trechos cheios de cada fileira: linha, começo e comprimento.
    fn runs(&self) -> Vec<(usize, usize, usize)> {
        let mut out = vec![];
        for y in (0..self.h).filter(|&y| self.any[y]) {
            let row = self.row(y);
            let mut start = None;
            for x in 0..=self.w {
                let on = x < self.w && row[x / 64] >> (x % 64) & 1 == 1;
                match (on, start) {
                    (true, None) => start = Some(x),
                    (false, Some(a)) => {
                        out.push((y, a, x - a));
                        start = None;
                    }
                    _ => {}
                }
            }
        }
        out
    }
}
/// `out |= row >> by`, com zeros entrando pelo fim.
fn or_right(row: &[u64], by: usize, out: &mut [u64]) {
    let (far, near) = (by / 64, by % 64);
    for i in 0..out.len().saturating_sub(far) {
        let low = row[i + far] >> near;
        let high = match (near, row.get(i + far + 1)) {
            (0, _) | (_, None) => 0,
            (_, Some(next)) => next << (64 - near),
        };
        out[i] |= low | high;
    }
}
fn or_left(row: &[u64], by: usize, out: &mut [u64]) {
    let (far, near) = (by / 64, by % 64);
    for i in far..out.len() {
        let high = row[i - far] << near;
        let low = if near > 0 && i > far {
            row[i - far - 1] >> (64 - near)
        } else {
            0
        };
        out[i] |= high | low;
    }
}
fn spread(row: &[u64], half: usize, out: &mut [u64]) {
    let mut right = row.to_vec();
    let mut left = row.to_vec();
    let mut done = 0;
    while done < half {
        let step = (done + 1).min(half - done);
        for (list, go) in [
            (&mut right, or_right as fn(&[u64], usize, &mut [u64])),
            (&mut left, or_left),
        ] {
            let old = list.clone();
            go(&old, step, list);
        }
        done += step;
    }
    for ((o, a), b) in out.iter_mut().zip(right).zip(left) {
        *o |= a | b;
    }
}

/// Uma peça em um giro, pronta para testar e para marcar na folha.
struct Pose {
    angle: f64,
    /// Canto do desenho girado, em mm, antes de andar.
    corner: Pt,
    size: Pt,
    w: usize,
    h: usize,
    runs: Vec<(usize, usize, usize)>,
    /// A peça com a folga, e quantos pontos ela passa do canto.
    fat: Bits,
    pad: usize,
}
struct Grid {
    k: f64,
    w: usize,
    h: usize,
    empty: Bits,
    first: Bits,
    poses: Vec<Vec<Pose>>,
}
fn frame(area: &MultiPolygon<f64>) -> Bounds {
    use geo::BoundingRect;
    area.bounding_rect().map_or(
        Bounds {
            min: [0.; 2],
            max: [0.; 2],
        },
        |r| Bounds {
            min: [r.min().x, r.min().y],
            max: [r.max().x, r.max().y],
        },
    )
}
/// Centro usado no giro. Quem aplica o resultado precisa girar em torno do mesmo ponto.
pub fn pivot(area: &MultiPolygon<f64>) -> Pt {
    frame(area).center()
}
impl Grid {
    fn new(ask: &Ask) -> Self {
        // Perto de 700 pontos no lado médio da folha: 0,4 mm em uma folha de 30 cm.
        let side = (ask.size[0] * ask.size[1]).sqrt();
        let k = (700. / side).clamp(1., 5.);
        let [w, h] = ask.size.map(|v| (v * k).floor().max(1.) as usize);
        let empty = Bits::draw(&ask.blocked, [0.; 2], k, w, h);
        let mut first = empty.clone();
        let taken = Bits::draw(&ask.taken, [0.; 2], k, w, h);
        for (a, b) in first.rows.iter_mut().zip(&taken.rows) {
            *a |= b;
        }
        for (a, b) in first.any.iter_mut().zip(&taken.any) {
            *a |= b;
        }
        // Um ponto a mais cobre o que o arredondamento da grade perde.
        let pad = (ask.gap * k).ceil() as usize + 1;
        let kinds = ask.kinds.iter().max().map_or(0, |m| m + 1);
        let poses = (0..kinds)
            .map(|kind| {
                let i = ask.kinds.iter().position(|&k| k == kind).unwrap_or(0);
                let area = if ask.holes {
                    ask.areas[i].clone()
                } else {
                    MultiPolygon(
                        (ask.areas[i].iter())
                            .map(|p| geo::Polygon::new(p.exterior().clone(), vec![]))
                            .collect(),
                    )
                };
                let [cx, cy] = pivot(&ask.areas[i]);
                let mut list: Vec<Pose> = vec![];
                for angle in ask.turns.angles() {
                    let turned = area.rotate_around_point(angle, geo::Point::new(cx, cy));
                    let b = frame(&turned);
                    let size = b.size();
                    let [pw, ph] = size.map(|v| (v * k).ceil() as usize + 1);
                    if pw > w || ph > h {
                        continue;
                    }
                    let runs = Bits::draw(&turned, b.min, k, pw, ph).runs();
                    // Um quadrado dá o mesmo desenho nos quatro giros.
                    if list.iter().any(|p| p.runs == runs) {
                        continue;
                    }
                    let edge = pad as f64 / k;
                    let from = b.min.map(|v| v - edge);
                    let fat = Bits::draw(&turned, from, k, pw + 2 * pad, ph + 2 * pad);
                    list.push(Pose {
                        angle,
                        corner: b.min,
                        size,
                        w: pw,
                        h: ph,
                        runs,
                        fat: fat.grown(pad),
                        pad,
                    });
                }
                list
            })
            .collect();
        Self {
            k,
            w,
            h,
            empty,
            first,
            poses,
        }
    }
    /// Lugar mais alto e mais à esquerda que serve, a partir da linha `low` e até `most`.
    fn place(&self, sheet: &Bits, pose: &Pose, low: usize, most: usize) -> Option<[usize; 2]> {
        let last = self.w - pose.w;
        let mut bad = vec![0_u64; sheet.words];
        let mut one = vec![0_u64; sheet.words];
        for y in low..=(self.h - pose.h).min(most) {
            bad.fill(0);
            for &(dy, start, long) in &pose.runs {
                if !sheet.any[y + dy] {
                    continue;
                }
                one.fill(0);
                or_right(sheet.row(y + dy), start, &mut one);
                let mut done = 1;
                while done < long {
                    let step = done.min(long - done);
                    let old = one.clone();
                    or_right(&old, step, &mut one);
                    done += step;
                }
                for (a, b) in bad.iter_mut().zip(&one) {
                    *a |= b;
                }
            }
            for (i, word) in bad.iter().enumerate() {
                if *word != u64::MAX {
                    let x = i * 64 + word.trailing_ones() as usize;
                    if x <= last {
                        return Some([x, y]);
                    }
                    break;
                }
            }
        }
        None
    }
    fn stamp(sheet: &mut Bits, pose: &Pose, [x, y]: [usize; 2]) {
        for fy in (0..pose.fat.h).filter(|&fy| pose.fat.any[fy]) {
            let Some(to) = (y + fy).checked_sub(pose.pad).filter(|&v| v < sheet.h) else {
                continue;
            };
            let at = to * sheet.words;
            let words = sheet.words;
            let line = &mut sheet.rows[at..at + words];
            let row = pose.fat.row(fy);
            // A folga da esquerda pode cair fora da folha.
            let (far, near) = if x >= pose.pad {
                ((x - pose.pad) / 64, (x - pose.pad) % 64)
            } else {
                let mut cut = vec![0; row.len()];
                or_right(row, pose.pad - x, &mut cut);
                for (a, b) in line.iter_mut().zip(&cut) {
                    *a |= b;
                }
                sheet.any[to] = true;
                continue;
            };
            for (i, &v) in row.iter().enumerate() {
                if let Some(a) = line.get_mut(far + i) {
                    *a |= v << near;
                }
                if near > 0
                    && let Some(a) = line.get_mut(far + i + 1)
                {
                    *a |= v >> (64 - near);
                }
            }
            sheet.any[to] = true;
        }
    }
    fn fill(&self, ask: &Ask, order: &[usize], stop: &dyn Fn() -> bool) -> Option<Found> {
        let mut sheets: Vec<Bits> = vec![];
        let mut found = Found {
            spots: vec![None; order.len()],
            used: vec![],
            tries: 1,
        };
        // Uma folha só enche: o mesmo desenho nunca cabe mais acima do que da última vez.
        let mut low: HashMap<(usize, usize, usize), usize> = HashMap::new();
        for &i in order {
            if stop() {
                return None;
            }
            let kind = ask.kinds[i];
            for n in 0..ask.sheets {
                if n == sheets.len() {
                    sheets.push(if n == 0 { &self.first } else { &self.empty }.clone());
                    found.used.push(0.);
                }
                let mut best: Option<(usize, usize, usize)> = None;
                for (j, pose) in self.poses[kind].iter().enumerate() {
                    let from = low.get(&(n, kind, j)).copied().unwrap_or(0);
                    let most = best.map_or(self.h, |b| b.0.saturating_sub(pose.h));
                    let Some([x, y]) = self.place(&sheets[n], pose, from, most) else {
                        if best.is_none() {
                            low.insert((n, kind, j), self.h);
                        }
                        continue;
                    };
                    low.insert((n, kind, j), y);
                    let next = (y + pose.h, x + pose.w, j);
                    if best.is_none_or(|b| next < b) {
                        best = Some(next);
                    }
                }
                let Some((bottom, right, j)) = best else {
                    if n + 1 == sheets.len() && found.used[n] == 0. {
                        // Nem uma folha vazia serve.
                        sheets.pop();
                        found.used.pop();
                        break;
                    }
                    continue;
                };
                let pose = &self.poses[kind][j];
                let at = [right - pose.w, bottom - pose.h];
                Self::stamp(&mut sheets[n], pose, at);
                let at = at.map(|v| v as f64 / self.k);
                found.used[n] = found.used[n].max(at[1] + pose.size[1]);
                found.spots[i] = Some(Spot {
                    sheet: n,
                    angle: pose.angle,
                    shift: [at[0] - pose.corner[0], at[1] - pose.corner[1]],
                });
                break;
            }
        }
        Some(found)
    }
}
/// Sorteio simples e fixo: o mesmo pedido, com o mesmo tempo, tende ao mesmo resultado.
struct Dice(u64);
impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}
/// Procura até o tempo acabar ou `halt` ligar. `tell` recebe cada resultado melhor.
pub fn search(ask: &Ask, halt: &AtomicBool, tell: &(dyn Fn(&Found) + Sync)) -> Found {
    let start = Instant::now();
    let n = ask.areas.len();
    let grid = Grid::new(ask);
    let size = |i: usize| frame(&ask.areas[i]).size();
    let mut plain: Vec<usize> = (0..n).collect();
    let by = |key: &dyn Fn(usize) -> f64| {
        let mut list = plain.clone();
        list.sort_by(|&a, &b| key(b).total_cmp(&key(a)));
        list
    };
    let starts = [
        by(&|i| size(i)[0] * size(i)[1]),
        by(&|i| size(i)[0].max(size(i)[1])),
        by(&|i| size(i)[1]),
        by(&|i| size(i)[0]),
    ];
    plain.clone_from(&starts[0]);
    let best: Mutex<Option<(Found, Vec<usize>)>> = Mutex::new(None);
    let tries = std::sync::atomic::AtomicUsize::new(0);
    let keep = |found: Found, order: Vec<usize>| {
        tries.fetch_add(1, Ordering::Relaxed);
        let Ok(mut best) = best.lock() else {
            return false;
        };
        let better = best.as_ref().is_none_or(|b| found.cost() < b.0.cost());
        if better {
            tell(&found);
            *best = Some((found, order));
        }
        better
    };
    // A primeira arrumação sai sempre, mesmo sem tempo nenhum.
    if let Some(found) = grid.fill(ask, &plain, &|| halt.load(Ordering::Relaxed)) {
        keep(found, plain.clone());
    }
    let over = || halt.load(Ordering::Relaxed) || start.elapsed() >= ask.time;
    let hands = std::thread::available_parallelism().map_or(1, |v| v.get().clamp(1, 6));
    std::thread::scope(|scope| {
        for hand in 0..hands {
            let (grid, keep, best, starts, over) = (&grid, &keep, &best, &starts, &over);
            scope.spawn(move || {
                let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ ((hand as u64 + 1) * 7919));
                for order in starts.iter().skip(1).skip(hand).step_by(hands) {
                    if over() {
                        return;
                    }
                    if let Some(found) = grid.fill(ask, order, over) {
                        keep(found, order.clone());
                    }
                }
                while !over() && n > 1 {
                    let Some(mut order) =
                        best.lock().ok().and_then(|b| Some(b.as_ref()?.1.clone()))
                    else {
                        return;
                    };
                    for _ in 0..1 + dice.below(3) {
                        let (a, b) = (dice.below(n), dice.below(n));
                        if dice.below(2) == 0 {
                            order.swap(a, b);
                        } else {
                            let one = order.remove(a);
                            order.insert(b, one);
                        }
                    }
                    if let Some(found) = grid.fill(ask, &order, over) {
                        keep(found, order);
                    }
                }
            });
        }
    });
    let mut out = match best.into_inner() {
        Ok(Some((found, _))) => found,
        _ => Found {
            spots: vec![None; n],
            ..Default::default()
        },
    };
    out.tries = tries.load(Ordering::Relaxed);
    out
}
/// Área de uma peça no lugar escolhido.
#[cfg(test)]
pub fn seated(area: &MultiPolygon<f64>, spot: &Spot) -> MultiPolygon<f64> {
    use geo::Translate;
    let [x, y] = pivot(area);
    area.rotate_around_point(spot.angle, geo::Point::new(x, y))
        .translate(spot.shift[0], spot.shift[1])
}
/// Tudo o que fica fora de `inside`, dentro da folha.
pub fn outside(size: Pt, inside: Bounds) -> MultiPolygon<f64> {
    let ring = |b: Bounds| geo::Polygon::new(geo::LineString::from(b.rect()), vec![]);
    let page = Bounds {
        min: [-1.; 2],
        max: size.map(|v| v + 1.),
    };
    MultiPolygon(vec![ring(page)]).difference(&MultiPolygon(vec![ring(inside)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{Area, Distance, Euclidean, LineString, Polygon};

    fn poly(points: &[Pt]) -> MultiPolygon<f64> {
        let mut p = points.to_vec();
        p.push(p[0]);
        MultiPolygon(vec![Polygon::new(LineString::from(p), vec![])])
    }
    fn ask(areas: Vec<MultiPolygon<f64>>, size: Pt, turns: Turns) -> Ask {
        Ask {
            kinds: (0..areas.len()).collect(),
            areas,
            size,
            gap: 2.,
            turns,
            holes: false,
            blocked: MultiPolygon(vec![]),
            taken: MultiPolygon(vec![]),
            sheets: 1,
            time: Duration::from_millis(300),
        }
    }
    fn run(ask: &Ask) -> Found {
        search(ask, &AtomicBool::new(false), &|_| {})
    }
    /// Nenhuma peça sai da folha nem chega mais perto do que a folga pedida.
    fn sound(ask: &Ask, found: &Found) {
        let list: Vec<_> = (ask.areas.iter().zip(&found.spots))
            .filter_map(|(a, s)| s.map(|s| (s.sheet, seated(a, &s))))
            .collect();
        for (i, (sheet, a)) in list.iter().enumerate() {
            let b = frame(a);
            assert!(b.min.iter().all(|v| *v >= -1e-6), "{b:?}");
            assert!((0..2).all(|k| b.max[k] <= ask.size[k] + 1e-6), "{b:?}");
            assert!(a.intersection(&ask.blocked).unsigned_area() < 1e-6);
            if *sheet == 0 {
                assert!(a.intersection(&ask.taken).unsigned_area() < 1e-6);
            }
            for (other, b) in &list[..i] {
                if sheet == other {
                    let near = Euclidean.distance(&a.0[0], &b.0[0]);
                    assert!(near >= ask.gap - 1e-6, "folga de {near}");
                }
            }
        }
    }

    #[test]
    fn triangles_lock_together_and_beat_their_boxes() {
        let tri = poly(&[[0., 0.], [40., 0.], [0., 40.]]);
        let ask = ask(vec![tri; 8], [100., 300.], Turns::Quarter);
        let found = run(&ask);
        assert_eq!(found.missing(), 0);
        sound(&ask, &found);
        // Em caixas, oito peças de 40 mm em duas colunas pediriam 166 mm.
        assert!(found.used[0] < 110., "usou {}", found.used[0]);
    }
    #[test]
    fn small_ones_go_inside_the_holes_only_when_asked() {
        let ring = poly(&[[0., 0.], [90., 0.], [90., 90.], [0., 90.]]).difference(&poly(&[
            [10., 10.],
            [80., 10.],
            [80., 80.],
            [10., 80.],
        ]));
        let small = poly(&[[0., 0.], [30., 0.], [30., 30.], [0., 30.]]);
        let mut ask = ask(vec![ring, small.clone(), small], [94., 200.], Turns::None);
        let found = run(&ask);
        assert!(found.used[0] > 120.);
        ask.holes = true;
        let found = run(&ask);
        sound(&ask, &found);
        assert!(found.used[0] < 92., "usou {}", found.used[0]);
    }
    #[test]
    fn it_keeps_off_what_is_there_and_opens_new_sheets() {
        let square = poly(&[[0., 0.], [45., 0.], [45., 45.], [0., 45.]]);
        let mut ask = ask(vec![square; 6], [100., 100.], Turns::None);
        ask.taken = poly(&[[0., 0.], [100., 0.], [100., 50.], [0., 50.]]);
        ask.blocked = outside(
            ask.size,
            Bounds {
                min: [2.; 2],
                max: [98.; 2],
            },
        );
        let found = run(&ask);
        assert_eq!(found.missing(), 4);
        sound(&ask, &found);
        ask.sheets = 5;
        let found = run(&ask);
        assert_eq!((found.missing(), found.used.len()), (0, 2));
        sound(&ask, &found);
        // Uma peça maior que a folha fica de fora, e as outras entram.
        ask.areas[0] = poly(&[[0., 0.], [150., 0.], [150., 45.], [0., 45.]]);
        let found = run(&ask);
        assert!(found.spots[0].is_none() && found.missing() == 1);
    }
    #[test]
    fn many_copies_stay_quick() {
        let star = {
            let p: Vec<Pt> = (0..10)
                .map(|i| {
                    let a = f64::from(i) * std::f64::consts::PI / 5.;
                    let r = if i % 2 == 0 { 15. } else { 6. };
                    [r * a.cos(), r * a.sin()]
                })
                .collect();
            poly(&p)
        };
        let mut ask = ask(vec![star; 60], [304.8, 304.8], Turns::Free);
        ask.kinds = vec![0; 60];
        let start = Instant::now();
        let found = run(&ask);
        assert_eq!(found.missing(), 0);
        sound(&ask, &found);
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{:?}",
            start.elapsed()
        );
    }
}
