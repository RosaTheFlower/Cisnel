// SPDX-License-Identifier: GPL-3.0-or-later
//! Receita do recorte: soma automático, cores, varinha, pincéis e acabamento em uma máscara.
//!
//! A receita guarda só as escolhas. Desfazer é voltar à receita anterior, e o motor
//! reaproveita as etapas que não mudaram.
use super::color::{Lab, difference, lab_picked};
use super::mask::{Hints, Stroke, Watch, already_clear, automatic, patches, rows};
use super::matte::matte;
use super::net::{self, Prior};
use crate::model::{Color, Path, Pt, Shape, closed, rings};
use anyhow::{Result, ensure};
use geo::{Buffer, Simplify};
use image::{Rgba, RgbaImage};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Wand {
    pub at: [u32; 2],
    pub tolerance: f32,
    pub linked: bool,
    pub keep: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Stroke(Stroke),
    Wand(Wand),
    Invert,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Picked {
    pub color: Color,
    /// Onde a pessoa clicou. Cor escolhida na paleta não tem lugar.
    pub at: Option<[u32; 2]>,
    /// Escolhida com o recorte invertido: vale para o lado oposto.
    pub flip: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub automatic: bool,
    pub hints: Hints,
    pub colors: Vec<Picked>,
    pub tolerance: f32,
    pub softness: f32,
    pub linked: bool,
    pub edits: Vec<Edit>,
    /// Manchas soltas e furos menores que esta parte da imagem, em %.
    pub islands: f32,
    pub holes: f32,
    /// Medidas em pixels da imagem.
    pub smooth: f32,
    pub grow: f32,
    pub feather: f32,
    /// Quanto retirar da cor do fundo que sobrou nas beiradas, em %.
    pub clean: f32,
    pub fill: Option<Color>,
}
impl Default for Recipe {
    fn default() -> Self {
        Self {
            automatic: true,
            hints: Hints::default(),
            colors: vec![],
            tolerance: 12.,
            softness: 6.,
            linked: true,
            edits: vec![],
            islands: 0.02,
            holes: 0.,
            smooth: 0.,
            grow: 0.,
            feather: 0.,
            clean: 100.,
            fill: None,
        }
    }
}
impl Recipe {
    pub fn inverted(&self) -> bool {
        self.edits.iter().filter(|e| **e == Edit::Invert).count() % 2 == 1
    }
    /// Só o que decide a primeira máscara, antes da varinha e dos pincéis.
    fn base(&self) -> Self {
        let mut key = Self {
            automatic: self.automatic,
            colors: self.colors.clone(),
            ..Self::default()
        };
        if self.automatic {
            key.hints = self.hints.clone();
        }
        if !self.colors.is_empty() {
            key.tolerance = self.tolerance;
            key.softness = self.softness;
            key.linked = self.linked;
        }
        key
    }
    /// A receita sem a cor de fundo, que só entra na prévia e no fim.
    pub fn cutting(&self) -> Self {
        Self {
            fill: None,
            ..self.clone()
        }
    }
    /// Verdadeiro quando `other` pede o mesmo corte automático.
    pub fn same_automatic(&self, other: &Self) -> bool {
        self.automatic == other.automatic && (!self.automatic || self.hints == other.hints)
    }
}

/// Resultado pronto para mostrar e para aplicar.
pub struct Output {
    /// Imagem recortada e as cópias reduzidas à metade, para a prévia.
    pub cut: Vec<RgbaImage>,
    pub mask: Vec<u8>,
}

struct Edited {
    base: Recipe,
    done: Vec<Edit>,
    mask: Vec<u8>,
    /// 1 onde o pincel mandou manter, 2 onde mandou apagar.
    touched: Vec<u8>,
}
pub struct Engine {
    photo: Arc<RgbaImage>,
    automatic: Option<(Hints, Arc<Vec<u8>>)>,
    /// Resposta da rede neural para a área marcada. Os traços não mudam isso.
    seen: Option<(Option<[f32; 4]>, Option<Prior>)>,
    base: Option<(Recipe, Arc<Vec<u8>>)>,
    edited: Option<Edited>,
}
impl Engine {
    pub fn new(photo: Arc<RgbaImage>) -> Self {
        Self {
            photo,
            automatic: None,
            seen: None,
            base: None,
            edited: None,
        }
    }
    /// Calcula a máscara e a imagem. Devolve `None` quando foi cancelado.
    pub fn render(&mut self, recipe: &Recipe, watch: &Watch) -> Option<Output> {
        let mask = self.mask(recipe, watch)?;
        let photo = self.photo.clone();
        watch.step(0.9)?;
        let cut = paint(&photo, &mask, recipe);
        watch.step(0.96)?;
        Some(Output {
            cut: halves(cut),
            mask,
        })
    }
    /// Corte automático, com a rede neural quando a imagem é uma foto.
    fn separate(&mut self, hints: &Hints, watch: &Watch) -> Option<Vec<u8>> {
        // Em fundo liso a conta exata, na resolução original, ganha dos outros caminhos.
        if (hints.art || !net::READY) && !already_clear(&self.photo) {
            watch.phase(0., 0.8);
            let made = super::flat::separate(&self.photo, hints, watch)?;
            if made.is_some() {
                watch.phase(0., 1.);
                return made;
            }
        }
        let net = net::READY && !hints.art && !already_clear(&self.photo);
        if net && self.seen.as_ref().is_none_or(|s| s.0 != hints.area) {
            watch.phase(0., 0.4);
            self.seen = Some((hints.area, net::find(&self.photo, hints.area, watch)?));
        }
        let seen = self.seen.as_ref().filter(|_| net);
        watch.phase(if net { 0.4 } else { 0. }, 0.8);
        let map = seen.and_then(|s| s.1.as_ref());
        let mask = automatic(&self.photo, map, hints, watch);
        watch.phase(0., 1.);
        mask
    }
    pub fn mask(&mut self, recipe: &Recipe, watch: &Watch) -> Option<Vec<u8>> {
        watch.phase(0., 1.);
        watch.step(0.)?;
        let (w, h) = (self.photo.width() as usize, self.photo.height() as usize);
        let key = recipe.base();
        if self.base.as_ref().is_none_or(|b| b.0 != key) {
            let start = if recipe.automatic {
                match &self.automatic {
                    Some((hints, mask)) if *hints == recipe.hints => mask.clone(),
                    _ => {
                        let mask = Arc::new(self.separate(&recipe.hints, watch)?);
                        self.automatic = Some((recipe.hints.clone(), mask.clone()));
                        mask
                    }
                }
            } else {
                Arc::new(vec![255; w * h])
            };
            let mask = if recipe.colors.is_empty() {
                start
            } else {
                let mut mask = Arc::unwrap_or_clone(start);
                self.apply_colors(&mut mask, recipe, watch)?;
                Arc::new(mask)
            };
            self.base = Some((key.clone(), mask));
        }
        let base = self.base.as_ref()?.1.clone();
        let mut state = match self.edited.take() {
            Some(e) if e.base == key && recipe.edits.starts_with(&e.done) => e,
            _ => Edited {
                base: key,
                done: vec![],
                mask: base.to_vec(),
                touched: vec![0; w * h],
            },
        };
        for edit in &recipe.edits[state.done.len()..] {
            match edit {
                Edit::Invert => {
                    state.mask.iter_mut().for_each(|v| *v = 255 - *v);
                    state
                        .touched
                        .iter_mut()
                        .for_each(|v| *v = [0, 2, 1][*v as usize]);
                }
                Edit::Stroke(s) => {
                    let goal = if s.keep { 255. } else { 0. };
                    s.cover(w, h, |i, v| {
                        let old = f32::from(state.mask[i]);
                        state.mask[i] = (old + (goal - old) * v).round() as u8;
                        if v > 0.5 {
                            state.touched[i] = if s.keep { 1 } else { 2 };
                        }
                    });
                }
                Edit::Wand(wand) => {
                    let color = average(&self.photo, wand.at);
                    let found = select(
                        &self.photo,
                        &[lab_picked(color)],
                        [wand.tolerance, 3.],
                        wand.linked.then_some(&[wand.at][..]),
                        watch,
                    )?;
                    for (m, s) in state.mask.iter_mut().zip(&found) {
                        *m = if wand.keep {
                            (*m).max(*s)
                        } else {
                            (*m).min(255 - s)
                        };
                    }
                }
            }
            state.done.push(edit.clone());
        }
        let mut mask = state.mask.clone();
        if recipe.islands > 0. {
            clear_patches(&mut mask, &state.touched, w, recipe.islands, true);
        }
        if recipe.holes > 0. {
            clear_patches(&mut mask, &state.touched, w, recipe.holes, false);
        }
        self.edited = Some(state);
        watch.step(0.8)?;
        if recipe.smooth > 0. {
            blur(&mut mask, w, h, recipe.smooth);
            // Endurece de volta: some o serrilhado, fica cerca de 1,5 px de transição.
            let k = (recipe.smooth * 2.5 / 1.5).max(1.);
            mask.iter_mut().for_each(|v| {
                *v = ((f32::from(*v) - 127.5) * k + 127.5).clamp(0., 255.) as u8;
            });
        }
        watch.step(0.84)?;
        if recipe.grow != 0. {
            grow(&mut mask, w, h, recipe.grow);
        }
        if recipe.feather > 0. {
            blur(&mut mask, w, h, recipe.feather);
        }
        for (m, p) in mask.iter_mut().zip(self.photo.pixels()) {
            if p[3] < 255 {
                *m = (u16::from(*m) * u16::from(p[3]) / 255) as u8;
            }
        }
        Some(mask)
    }
    fn apply_colors(&self, mask: &mut [u8], recipe: &Recipe, watch: &Watch) -> Option<()> {
        let (w, h) = self.photo.dimensions();
        for flip in [false, true] {
            let mine: Vec<&Picked> = recipe.colors.iter().filter(|c| c.flip == flip).collect();
            if mine.is_empty() {
                continue;
            }
            let colors: Vec<Lab> = mine.iter().map(|c| lab_picked(c.color)).collect();
            let mut seeds: Vec<[u32; 2]> = mine.iter().filter_map(|c| c.at).collect();
            if seeds.len() < mine.len() {
                // Cor da paleta: começa pelas bordas da foto.
                seeds.extend((0..w).flat_map(|x| [[x, 0], [x, h - 1]]));
                seeds.extend((0..h).flat_map(|y| [[0, y], [w - 1, y]]));
            }
            let found = select(
                &self.photo,
                &colors,
                [recipe.tolerance, recipe.softness],
                recipe.linked.then_some(&seeds[..]),
                watch,
            )?;
            for (m, s) in mask.iter_mut().zip(&found) {
                *m = if flip {
                    (*m).max(*s)
                } else {
                    (*m).min(255 - s)
                };
            }
        }
        Some(())
    }
}

/// Média 3 x 3 dos pixels visíveis.
pub fn average(photo: &RgbaImage, [x, y]: [u32; 2]) -> Color {
    let (w, h) = photo.dimensions();
    let mut sum = [0u32; 4];
    for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
        for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
            let p = photo.get_pixel(nx, ny);
            if p[3] > 0 {
                for i in 0..3 {
                    sum[i] += u32::from(p[i]);
                }
                sum[3] += 1;
            }
        }
    }
    std::array::from_fn(|i| ((sum[i] + sum[3] / 2) / sum[3].max(1)) as u8)
}

/// Pixels parecidos com `colors`, de 0 a 255. Com `seeds`, só os ligados a elas.
fn select(
    photo: &RgbaImage,
    colors: &[Lab],
    [tolerance, softness]: [f32; 2],
    seeds: Option<&[[u32; 2]]>,
    watch: &Watch,
) -> Option<Vec<u8>> {
    let (w, h) = (photo.width() as usize, photo.height() as usize);
    let px = photo.as_raw();
    let mut found = vec![0u8; w * h];
    rows(&mut found, w, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            let p = &px[(y * w + x) * 4..][..4];
            if p[3] == 0 {
                continue;
            }
            let me = lab_picked([p[0], p[1], p[2]]);
            let d = colors
                .iter()
                .map(|c| difference(*c, me))
                .fold(f32::MAX, f32::min);
            let t = ((tolerance + softness - d) / softness.max(0.01)).clamp(0., 1.);
            *v = (t * t * (3. - 2. * t) * 255.).round() as u8;
        }
    });
    watch.step(0.6)?;
    if let Some(seeds) = seeds {
        let mut reached = vec![false; w * h];
        let mut stack = Vec::new();
        for s in seeds {
            let i = s[1] as usize * w + s[0] as usize;
            if found[i] > 0 && !reached[i] {
                reached[i] = true;
                stack.push(i as u32);
            }
        }
        while let Some(i) = stack.pop() {
            let i = i as usize;
            let mut go = |j: usize| {
                if found[j] > 0 && !reached[j] {
                    reached[j] = true;
                    stack.push(j as u32);
                }
            };
            if !i.is_multiple_of(w) {
                go(i - 1);
            }
            if !(i + 1).is_multiple_of(w) {
                go(i + 1);
            }
            if i >= w {
                go(i - w);
            }
            if i + w < w * h {
                go(i + w);
            }
        }
        for (v, r) in found.iter_mut().zip(&reached) {
            if !r {
                *v = 0;
            }
        }
    }
    watch.step(0.7)?;
    // O pixel da beirada mistura as duas cores: mede a mistura em vez de deixar um halo.
    let line: Vec<u8> = found.iter().map(|v| 255 - v).collect();
    let edges = (1..w * h)
        .filter(|&i| (line[i] > 127) != (line[i - 1] > 127))
        .count();
    if edges < 200_000 {
        let band = 2.2 + w.max(h) as f32 / 4000.;
        let keep = matte(photo, &line, band, false, watch)?;
        for (v, k) in found.iter_mut().zip(&keep) {
            *v = (*v).max(255 - k);
        }
    }
    Some(found)
}

/// Remove manchas soltas (`islands`) ou fecha furos menores que `share` % da imagem.
fn clear_patches(mask: &mut [u8], touched: &[u8], w: usize, share: f32, islands: bool) {
    let side: Vec<bool> = mask
        .iter()
        .map(|v| if islands { *v > 25 } else { *v > 229 })
        .collect();
    let (label, mut sizes) = patches(&side, w, islands);
    // O que a pessoa pintou não é sobra.
    let mine = if islands { 1 } else { 2 };
    for (l, t) in label.iter().zip(touched) {
        if *t == mine {
            sizes[*l as usize] = u32::MAX;
        }
    }
    if !islands {
        let h = side.len() / w;
        let edge = (0..w)
            .flat_map(|x| [x, (h - 1) * w + x])
            .chain((0..h).flat_map(|y| [y * w, y * w + w - 1]));
        for i in edge {
            sizes[label[i] as usize] = u32::MAX;
        }
    }
    let limit = side.len() as f32 * share / 100.;
    for (v, l) in mask.iter_mut().zip(&label) {
        if islands && *l == 0 && *v > 0 && *v <= 25 {
            continue;
        }
        if *l != 0 && (sizes[*l as usize] as f32) < limit {
            *v = if islands { 0 } else { 255 };
        }
    }
}

/// Desfoque próximo do gaussiano: três médias em caixa.
fn blur(mask: &mut [u8], w: usize, h: usize, sigma: f32) {
    let width = (4. * sigma * sigma + 1.).sqrt();
    // Fração do raio: mistura duas caixas vizinhas para o ajuste não andar aos saltos.
    let radius = ((width - 1.) / 2.).max(0.);
    let (r, part) = (radius as usize, radius.fract());
    let size = 1. / (2. * radius + 1.);
    let mut data: Vec<f32> = mask.iter().map(|v| f32::from(*v)).collect();
    let mut next = vec![0f32; data.len()];
    for _ in 0..3 {
        rows(&mut next, w, |y, row| {
            let src = &data[y * w..(y + 1) * w];
            let at = |x: isize| src[x.clamp(0, w as isize - 1) as usize];
            let ri = r as isize;
            let mut sum: f32 = (-ri..=ri).map(at).sum();
            for (x, v) in row.iter_mut().enumerate() {
                let x = x as isize;
                *v = (sum + part * (at(x - ri - 1) + at(x + ri + 1))) * size;
                sum += at(x + ri + 1) - at(x - ri);
            }
        });
        let threads = 1.max(h / 64);
        let share = h.div_ceil(threads) * w;
        let next = &next;
        // Cada faixa soma as próprias colunas, linha a linha.
        rows_of(&mut data, share, |part_index, chunk| {
            let y0 = (part_index * share / w) as isize;
            let line = |y: isize| {
                let y = y.clamp(0, h as isize - 1) as usize;
                &next[y * w..(y + 1) * w]
            };
            let ri = r as isize;
            let mut sum = vec![0f32; w];
            for k in -ri..=ri {
                for (s, v) in sum.iter_mut().zip(line(y0 + k)) {
                    *s += v;
                }
            }
            for (i, row) in chunk.chunks_mut(w).enumerate() {
                let y = y0 + i as isize;
                let (up, down, old) = (line(y - ri - 1), line(y + ri + 1), line(y - ri));
                for x in 0..w {
                    row[x] = (sum[x] + part * (up[x] + down[x])) * size;
                    sum[x] += down[x] - old[x];
                }
            }
        });
    }
    for (m, v) in mask.iter_mut().zip(&data) {
        *m = v.round().clamp(0., 255.) as u8;
    }
}
fn rows_of<T: Send>(out: &mut [T], share: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let mut parts: Vec<(usize, &mut [T])> = out.chunks_mut(share).enumerate().collect();
    rows(&mut parts, 1, |_, part| {
        for (i, chunk) in part {
            f(*i, chunk);
        }
    });
}

/// Expande (positivo) ou contrai a máscara, mantendo as beiradas macias.
fn grow(mask: &mut Vec<u8>, w: usize, h: usize, amount: f32) {
    let wide = amount > 0.;
    let whole = amount.abs().ceil() as usize;
    let part = amount.abs() - (whole as f32 - 1.);
    let mut next = vec![0u8; mask.len()];
    for step in 0..whole {
        // Quadrado e losango alternados formam um octógono, quase um círculo.
        let square = step % 5 == 1 || step % 5 == 3;
        let src = &*mask;
        rows(&mut next, w, |y, row| {
            let line = |y: usize| &src[y * w..(y + 1) * w];
            let (up, me, down) = (line(y.saturating_sub(1)), line(y), line((y + 1).min(h - 1)));
            let pick = |a: u8, b: u8| if wide { a.max(b) } else { a.min(b) };
            let column = |x: usize| pick(pick(up[x], me[x]), down[x]);
            for (x, v) in row.iter_mut().enumerate() {
                let (l, r) = (x.saturating_sub(1), (x + 1).min(w - 1));
                *v = if square {
                    pick(pick(column(l), column(x)), column(r))
                } else {
                    pick(pick(me[l], column(x)), me[r])
                };
            }
        });
        if step + 1 == whole {
            for (m, n) in mask.iter_mut().zip(&next) {
                let (a, b) = (f32::from(*m), f32::from(*n));
                *m = (a + (b - a) * part).round() as u8;
            }
        } else {
            std::mem::swap(mask, &mut next);
        }
    }
}

/// Aplica a máscara e limpa a cor das beiradas.
fn paint(photo: &RgbaImage, mask: &[u8], recipe: &Recipe) -> RgbaImage {
    let w = photo.width() as usize;
    let mut out = photo.clone();
    rows(&mut out, w * 4, |y, row| {
        for (p, m) in row.chunks_exact_mut(4).zip(&mask[y * w..]) {
            p[3] = *m;
            if *m == 0 {
                // Não deixa o fundo escondido dentro do arquivo.
                p[..3].fill(0);
            }
        }
    });
    if recipe.clean > 0. {
        clean_edges(photo, mask, &mut out, recipe);
    }
    out
}
/// Põe uma cor no lugar do que saiu, sem preencher o que já era transparente.
#[cfg(test)]
pub fn finish_for_test(photo: &RgbaImage, mask: &[u8], recipe: &Recipe) -> RgbaImage {
    paint(photo, mask, recipe)
}
pub fn fill_removed(photo: &RgbaImage, cut: &mut RgbaImage, fill: Color) {
    let (w, source) = (photo.width() as usize, photo.as_raw());
    rows(cut, w * 4, |y, row| {
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let old = source[(y * w + x) * 4 + 3];
            if old == 0 {
                continue;
            }
            let a = (f32::from(p[3]) / f32::from(old)).min(1.);
            for i in 0..3 {
                p[i] = (f32::from(p[i]) * a + f32::from(fill[i]) * (1. - a)).round() as u8;
            }
            p[3] = old;
        }
    });
}

/// Troca a cor dos pontos semitransparentes pela cor da figura ao lado.
fn clean_edges(photo: &RgbaImage, mask: &[u8], out: &mut RgbaImage, recipe: &Recipe) {
    const TILE: usize = 128;
    let (w, h) = (photo.width() as usize, photo.height() as usize);
    let px = photo.as_raw();
    let amount = recipe.clean / 100.;
    let radius = (recipe.feather * 2. + w.max(h) as f32 / 400. + 3.).clamp(4., 60.) as usize;
    // Opacidade relativa: a transparência que já existia não é fundo misturado.
    let share = |i: usize| {
        let old = px[i * 4 + 3];
        if old == 0 {
            0.
        } else {
            (f32::from(mask[i]) / f32::from(old)).min(1.)
        }
    };
    let columns = w.div_ceil(TILE);
    let mut tiles: Vec<Vec<(u32, [u8; 3])>> = vec![vec![]; columns * h.div_ceil(TILE)];
    rows(&mut tiles, 1, |tile, result| {
        let (tx, ty) = (tile % columns * TILE, tile / columns * TILE);
        let (ex, ey) = ((tx + TILE).min(w), (ty + TILE).min(h));
        let mixed = |i: usize| (1..=252).contains(&mask[i]) && share(i) < 0.99;
        if !(ty..ey).any(|y| (tx..ex).any(|x| mixed(y * w + x))) {
            return;
        }
        let (x0, y0) = (tx.saturating_sub(radius), ty.saturating_sub(radius));
        let (x1, y1) = ((ex + radius).min(w), (ey + radius).min(h));
        let (tw, th) = (x1 - x0, y1 - y0);
        // Somas de cor da figura e do fundo: [r, g, b, peso] de cada lado.
        let mut sums = vec![[0f32; 8]; tw * th];
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y * w + x;
                if px[i * 4 + 3] < 8 {
                    continue;
                }
                let a = share(i);
                let edge = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
                let deep = |limit: &dyn Fn(f32) -> bool| {
                    edge || [i - 1, i + 1, i - w, i + w]
                        .iter()
                        .all(|j| limit(share(*j)))
                };
                let front = if a > 0.98 && deep(&|v| v > 0.98) {
                    1.
                } else {
                    0.01 * a * a
                };
                let back = if a < 0.02 && deep(&|v| v < 0.02) {
                    1.
                } else {
                    0.01 * (1. - a) * (1. - a)
                };
                let s = &mut sums[(y - y0) * tw + x - x0];
                for c in 0..3 {
                    let v = f32::from(px[i * 4 + c]);
                    s[c] = v * front;
                    s[4 + c] = v * back;
                }
                s[3] = front;
                s[7] = back;
            }
        }
        box_sums(&mut sums, tw, th, radius / 2);
        box_sums(&mut sums, tw, th, radius - radius / 2);
        for y in ty..ey {
            for x in tx..ex {
                let i = y * w + x;
                if !mixed(i) {
                    continue;
                }
                let s = &sums[(y - y0) * tw + x - x0];
                if s[3] < 1e-4 {
                    continue;
                }
                let a = share(i);
                let color = std::array::from_fn(|c| {
                    let me = f32::from(px[i * 4 + c]);
                    let front = s[c] / s[3];
                    let back = if s[7] < 1e-4 { me } else { s[4 + c] / s[7] };
                    let pure = front + a * a * a * (me - a * front - (1. - a) * back);
                    (me + (pure - me) * amount).round().clamp(0., 255.) as u8
                });
                result[0].push((i as u32, color));
            }
        }
    });
    let raw: &mut [u8] = out;
    for (i, color) in tiles.into_iter().flatten() {
        raw[i as usize * 4..][..3].copy_from_slice(&color);
    }
}
fn box_sums(data: &mut Vec<[f32; 8]>, w: usize, h: usize, radius: usize) {
    let (mut a, mut b) = (w, h);
    for _ in 0..2 {
        let mut next = vec![[0f32; 8]; data.len()];
        for y in 0..b {
            let row = &data[y * a..(y + 1) * a];
            let mut sum = [0f32; 8];
            let add = |v: &[f32; 8], k: f32, sum: &mut [f32; 8]| {
                for i in 0..8 {
                    sum[i] += v[i] * k;
                }
            };
            for v in &row[..radius.min(a)] {
                add(v, 1., &mut sum);
            }
            for x in 0..a {
                if x + radius < a {
                    add(&row[x + radius], 1., &mut sum);
                }
                if x > radius {
                    add(&row[x - radius - 1], -1., &mut sum);
                }
                next[x * b + y] = sum.map(|v| v.max(0.));
            }
        }
        *data = next;
        std::mem::swap(&mut a, &mut b);
    }
}

/// Cópias reduzidas à metade até caber folgado na tela.
pub fn halves(first: RgbaImage) -> Vec<RgbaImage> {
    let mut all = vec![first];
    while let Some(last) = all.last()
        && last.width().max(last.height()) > 700
        && last.width().min(last.height()) > 1
    {
        let (w, h) = (last.width() as usize / 2, last.height() as usize / 2);
        let (sw, src) = (last.width() as usize, last.as_raw());
        let mut next = RgbaImage::new(w as u32, h as u32);
        rows(&mut next, w * 4, |y, row| {
            for (x, p) in row.chunks_exact_mut(4).enumerate() {
                let i = (y * 2 * sw + x * 2) * 4;
                let four = [i, i + 4, i + sw * 4, i + sw * 4 + 4];
                let alpha: u32 = four.iter().map(|j| u32::from(src[j + 3])).sum();
                for c in 0..3 {
                    let sum: u32 = four
                        .iter()
                        .map(|j| u32::from(src[j + c]) * u32::from(src[j + 3]))
                        .sum();
                    p[c] = (sum + alpha / 2).checked_div(alpha).unwrap_or(0) as u8;
                }
                p[3] = ((alpha + 2) / 4) as u8;
            }
        });
        all.push(next);
    }
    all
}

/// Contorno da figura em milímetros da página, já afastado de `offset`.
/// `frame` é o quadro da imagem, que pode estar girado ou esticado.
pub fn outline(
    mask: &[u8],
    [w, h]: [usize; 2],
    frame: &Path,
    offset: f64,
    outer: bool,
    color: Color,
) -> Result<Shape> {
    let k = (w.max(h).div_ceil(1600)).max(1);
    let (gw, gh) = (w.div_ceil(k), h.div_ceil(k));
    // Um ponto vazio em volta fecha o contorno quando a figura encosta na borda.
    let (tw, th) = (gw + 2, gh + 2);
    let mut small = vec![0u8; tw * th];
    for y in 0..gh {
        for x in 0..gw {
            let (mut sum, mut count) = (0u32, 0u32);
            for sy in y * k..((y + 1) * k).min(h) {
                for sx in x * k..((x + 1) * k).min(w) {
                    sum += u32::from(mask[sy * w + sx]);
                    count += 1;
                }
            }
            small[(y + 1) * tw + x + 1] = (sum / count.max(1)) as u8;
        }
    }
    let values: Vec<f64> = small.iter().map(|v| f64::from(*v)).collect();
    let found = contour::ContourBuilder::new(tw, th, true).contours(&values, &[127.5])?;
    let place = |[x, y]: Pt| -> Pt {
        let u = ((x - 1.) * k as f64 / w as f64).clamp(0., 1.);
        let v = ((y - 1.) * k as f64 / h as f64).clamp(0., 1.);
        std::array::from_fn(|i| {
            frame[0][i] + (frame[1][i] - frame[0][i]) * u + (frame[3][i] - frame[0][i]) * v
        })
    };
    let side = |i: usize| (frame[i][0] - frame[0][0]).hypot(frame[i][1] - frame[0][1]);
    let unit = (side(1) / gw as f64).max(side(3) / gh as f64);
    let mut art = Shape::new("Contorno de corte", vec![], color);
    for mut path in rings(found[0].geometry()) {
        let area: f64 = path
            .windows(2)
            .map(|e| e[0][0] * e[1][1] - e[1][0] * e[0][1])
            .sum::<f64>()
            .abs()
            / 2.;
        if area < 12. {
            continue;
        }
        path.iter_mut().for_each(|p| *p = place(*p));
        art.paths.push(path);
    }
    ensure!(
        !art.paths.is_empty(),
        "Não sobrou nada para contornar. Mantenha uma parte da imagem."
    );
    // Meio ponto da grade basta para tirar o serrilhado sem sair do lugar.
    let detail = (unit * 0.5).clamp(0.01, 0.25);
    let solid = |shape: &Shape| {
        if !outer {
            return shape.polygons();
        }
        use geo::winding_order::Winding;
        let all: Vec<_> = shape
            .paths
            .iter()
            .filter(|p| closed(p))
            .map(|p| {
                let mut ring = geo::LineString::from(p.clone());
                ring.make_ccw_winding();
                geo::Polygon::new(ring, vec![])
            })
            .collect();
        geo::unary_union(&all)
    };
    let mut area = solid(&art).simplify(detail);
    if offset != 0. {
        area = area.buffer(offset).simplify(0.02);
    }
    if outer {
        area.0
            .iter_mut()
            .for_each(|p| *p = geo::Polygon::new(p.exterior().clone(), vec![]));
    }
    art.paths = rings(&area);
    ensure!(
        !art.paths.is_empty(),
        "A distância é grande demais para dentro. Use um valor menor."
    );
    art.fill = false;
    art.no_print = true;
    Ok(art)
}

/// Pixel da prévia: escolhe a cópia reduzida certa e interpola.
pub struct Sampler<'a> {
    level: &'a RgbaImage,
    scale: f32,
    sharp: bool,
}
impl<'a> Sampler<'a> {
    /// `zoom` é quantos pixels da tela cada pixel da imagem ocupa.
    pub fn new(levels: &'a [RgbaImage], zoom: f32) -> Self {
        let want = (1. / zoom).log2().round().max(0.) as usize;
        let level = &levels[want.min(levels.len() - 1)];
        Self {
            level,
            scale: level.width() as f32 / levels[0].width() as f32,
            sharp: zoom >= 4.,
        }
    }
    /// Cor com transparência já multiplicada, de 0 a 255.
    pub fn at(&self, x: f32, y: f32) -> [f32; 4] {
        let (w, h) = (self.level.width() as i32, self.level.height() as i32);
        let get = |x: i32, y: i32| {
            let Rgba(p) = *self
                .level
                .get_pixel(x.clamp(0, w - 1) as u32, y.clamp(0, h - 1) as u32);
            let a = f32::from(p[3]);
            let k = a / 255.;
            [
                f32::from(p[0]) * k,
                f32::from(p[1]) * k,
                f32::from(p[2]) * k,
                a,
            ]
        };
        let (u, v) = (x * self.scale, y * self.scale);
        if self.sharp {
            return get(u.floor() as i32, v.floor() as i32);
        }
        let (u, v) = (u - 0.5, v - 0.5);
        let (x0, y0) = (u.floor(), v.floor());
        let (fx, fy) = (u - x0, v - y0);
        let (x0, y0) = (x0 as i32, y0 as i32);
        let four = [
            get(x0, y0),
            get(x0 + 1, y0),
            get(x0, y0 + 1),
            get(x0 + 1, y0 + 1),
        ];
        std::array::from_fn(|i| {
            (four[0][i] * (1. - fx) + four[1][i] * fx) * (1. - fy)
                + (four[2][i] * (1. - fx) + four[3][i] * fx) * fy
        })
    }
}
