// SPDX-License-Identifier: GPL-3.0-or-later
//! Comandos sobre peças. Grupos se movem como uma unidade.
use super::*;
use crate::combine::{self, Source};
use anyhow::bail;
use geo::{BooleanOps, MultiPolygon};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ObjectOp {
    Flip(usize),
    /// Para o topo ou para o fundo.
    Extreme(bool),
    /// Um nível acima ou abaixo.
    Step(bool),
    Align([Option<f64>; 2]),
    Space(usize),
    CenterPage,
    Rotate(f64),
    /// Ângulo final de cada unidade, girada no próprio centro.
    RotateTo(f64),
    Duplicate([i32; 2]),
    Reflect([i32; 2]),
    Spin(usize),
    Grid(usize, usize),
    FillPage,
    Weld,
    Intersect,
    Subtract,
    Crop,
    SubtractAll,
    Divide,
    Exclude,
    DetachLines,
    ToPath,
    Compound,
    Release,
    Simplify,
    Link,
    Unlink,
}
use ObjectOp::*;

type Edit = Box<dyn Fn(&mut Shape)>;
pub(crate) type Item = (&'static str, ObjectOp);
pub(crate) const MIRROR: &[Item] = &[
    ("Virar horizontalmente", Flip(0)),
    ("Virar verticalmente", Flip(1)),
];
pub(crate) const ARRANGE: &[Item] = &[
    ("Trazer para a frente", Extreme(true)),
    ("Enviar para trás", Extreme(false)),
    ("Avançar", Step(true)),
    ("Recuar", Step(false)),
];
pub(crate) const ALIGN: &[Item] = &[
    ("Alinhar meio/centro", Align([Some(0.5), Some(0.5)])),
    ("Alinhar à esquerda", Align([Some(0.), None])),
    ("Centralizar", Align([Some(0.5), None])),
    ("Alinhar à direita", Align([Some(1.), None])),
    ("Alinhar à parte superior", Align([None, Some(0.)])),
    ("Alinhar ao meio", Align([None, Some(0.5)])),
    ("Alinhar à parte inferior", Align([None, Some(1.)])),
    ("Espaçar horizontalmente", Space(0)),
    ("Espaçar verticalmente", Space(1)),
    ("Centralizar na folha", CenterPage),
];
pub(crate) const ROTATE: &[Item] = &[
    ("Girar 45° em sentido horário", Rotate(45.)),
    ("Girar 90° em sentido horário", Rotate(90.)),
    ("Girar 180°", Rotate(180.)),
    ("Girar 45° em sentido anti-horário", Rotate(-45.)),
    ("Girar 90° em sentido anti-horário", Rotate(-90.)),
    ("Girar para 0°", RotateTo(0.)),
    ("Girar para 90°", RotateTo(90.)),
    ("Girar para 180°", RotateTo(180.)),
    ("Girar para 270°", RotateTo(270.)),
];
pub(crate) const REPLICATE: &[Item] = &[
    ("Copiar à esquerda", Duplicate([-1, 0])),
    ("Copiar à direita", Duplicate([1, 0])),
    ("Copiar acima", Duplicate([0, -1])),
    ("Copiar abaixo", Duplicate([0, 1])),
    ("Espelhar à esquerda", Reflect([-1, 0])),
    ("Espelhar à direita", Reflect([1, 0])),
    ("Espelhar acima", Reflect([0, -1])),
    ("Espelhar abaixo", Reflect([0, 1])),
    ("Girar uma cópia", Spin(1)),
    ("Girar duas cópias", Spin(2)),
    ("Girar três cópias", Spin(3)),
    ("Girar cinco cópias", Spin(5)),
    ("Linha de três", Grid(3, 1)),
    ("Linha de quatro", Grid(4, 1)),
    ("Coluna de três", Grid(1, 3)),
    ("Coluna de quatro", Grid(1, 4)),
    ("Encher a folha", FillPage),
];
pub(crate) const MODIFY: &[Item] = &[
    ("Unir", Weld),
    ("Interseccionar", Intersect),
    ("Subtrair", Subtract),
    ("Manter sobreposição", Crop),
    ("Subtrair tudo", SubtractAll),
    ("Dividir", Divide),
    ("Furar onde se cruzam", Exclude),
    ("Separar linhas", DetachLines),
    ("Vincular dentro da forma", Link),
    ("Desvincular", Unlink),
];
pub(crate) const PATHS: &[Item] = &[
    ("Converter em caminho", ToPath),
    ("Juntar forma vazada", Compound),
    ("Soltar forma vazada", Release),
    ("Simplificar", Simplify),
];

/// Submenus de Objeto, na ordem da tela. O botão direito mostra os mesmos.
pub(crate) const OBJECT: [(&str, &[Item]); 7] = [
    ("Combinar", MODIFY),
    ("Caminhos", PATHS),
    ("Alinhar", ALIGN),
    ("Ordem", ARRANGE),
    ("Girar", ROTATE),
    ("Espelhar", MIRROR),
    ("Repetir", REPLICATE),
];
fn free(mut s: Shape) -> Shape {
    s.group = 0;
    s.subgroups.clear();
    s.inside = false;
    s
}
/// A peça `base` com outra área. `None` quando não sobra nada.
fn piece(base: &Shape, area: MultiPolygon<f64>, from: &Source) -> Result<Option<Shape>> {
    let area = combine::clean(area);
    if area.0.is_empty() {
        return Ok(None);
    }
    if base.raster.is_some() {
        return base.carve(&area);
    }
    let mut s = base.clone();
    from.put(&mut s, &area);
    s.fill |= !base.paths.iter().any(closed);
    s.joined = true;
    Ok((!s.paths.is_empty()).then_some(s))
}
/// As linhas abertas da peça, que não têm área para entrar na conta.
fn loose(s: &Shape) -> Option<Shape> {
    if s.raster.is_some() || s.paths.iter().all(closed) {
        return None;
    }
    let mut line = s.clone();
    let open = |i: &usize| !closed(&s.paths[*i]);
    let keep: Vec<usize> = (0..s.paths.len()).filter(open).collect();
    line.paths = keep.iter().map(|&i| s.paths[i].clone()).collect();
    if !s.curves.is_empty() {
        line.curves = keep.iter().map(|&i| s.curves[i].clone()).collect();
    }
    line.text = None;
    line.fill = false;
    Some(line)
}
/// Pedaços de uma linha dentro ou fora da área.
fn clip_lines(line: &Shape, area: &MultiPolygon<f64>, inside: bool) -> Option<Shape> {
    let lines = geo::MultiLineString(
        (line.paths.iter())
            .map(|p| geo::LineString::from(p.clone()))
            .collect(),
    );
    let mut s = line.clone();
    s.curves.clear();
    s.paths = area
        .clip(&lines, !inside)
        .into_iter()
        .map(|l| l.0.iter().map(|c| [c.x, c.y]).collect::<Path>())
        .filter(|p| p.len() > 1)
        .collect();
    (!s.paths.is_empty()).then_some(s)
}
/// O quadro da imagem inclui as bordas suaves, que o contorno deixa de fora.
fn room(s: &Shape, area: &MultiPolygon<f64>) -> MultiPolygon<f64> {
    if s.raster.is_none() {
        return area.clone();
    }
    let frame = geo::LineString::from(s.paths[0].clone());
    MultiPolygon(vec![geo::Polygon::new(frame, vec![])])
}
/// Contas entre peças. Recebe as unidades de trás para a frente: um grupo conta como uma
/// peça só, e as peças dele continuam separadas no resultado.
pub(crate) fn blend(units: &[Vec<Shape>], op: ObjectOp) -> Result<Vec<Shape>> {
    let areas: Vec<Vec<MultiPolygon<f64>>> = units
        .iter()
        .map(|u| u.iter().map(combine::solid).collect())
        .collect();
    let whole: Vec<MultiPolygon<f64>> = areas.iter().map(|a| combine::unite(a.clone())).collect();
    let from = Source::of(units.iter().flatten());
    let filled = whole.iter().filter(|a| !a.0.is_empty()).count();
    ensure!(
        filled > usize::from(op != Weld),
        "Use pelo menos duas formas fechadas. Uma linha aberta não tem área"
    );
    let mut out = vec![];
    // Cada peça da unidade perde ou guarda a parte coberta por `other`.
    let cut = |u: usize, other: &MultiPolygon<f64>, keep: bool, out: &mut Vec<Shape>| {
        for (s, area) in units[u].iter().zip(&areas[u]) {
            let mine = room(s, area);
            let left = if keep {
                mine.intersection(other)
            } else {
                mine.difference(other)
            };
            out.extend(piece(s, left, &from)?);
            out.extend(loose(s).and_then(|l| clip_lines(&l, other, keep)));
        }
        anyhow::Ok(())
    };
    match op {
        Weld => {
            // A peça da frente dá a aparência. As linhas abertas seguem soltas.
            let flat = || units.iter().flatten().zip(areas.iter().flatten());
            let (base, _) = flat()
                .filter(|(s, a)| s.raster.is_none() && !a.0.is_empty())
                .last()
                .context("Selecione formas fechadas")?;
            let list = flat().filter(|(s, _)| s.raster.is_none());
            let sum = combine::unite(list.map(|(_, a)| a.clone()).collect());
            let mut one = free(piece(base, sum, &from)?.context("Resultado vazio")?);
            one.layer = units[0][0].layer;
            one.name = "União".into();
            one.angle = 0.;
            let mut art: Vec<Shape> = (units.iter().flatten())
                .filter(|s| s.raster.is_some())
                .cloned()
                .collect();
            if !art.is_empty() {
                let picture = match art.len() {
                    1 => art.remove(0),
                    _ => crate::paper::merge(&art)?,
                };
                one.paper = Some(crate::paper::Paper::of(&picture)?.into());
            }
            out.push(one);
            out.extend(units.iter().flatten().filter_map(loose).map(free));
        }
        Subtract => {
            let base = whole.iter().position(|a| !a.0.is_empty()).unwrap_or(0);
            let cutters = combine::unite(whole[base + 1..].to_vec());
            cut(base, &cutters, false, &mut out)?;
        }
        Intersect => {
            let mut rest = whole[1].clone();
            for a in &whole[2..] {
                rest = rest.intersection(a);
            }
            cut(0, &rest, true, &mut out)?;
        }
        // Cada peça perde o que as da frente cobrem.
        SubtractAll => {
            let mut above = MultiPolygon(vec![]);
            for u in (0..units.len()).rev() {
                let mut part = vec![];
                cut(u, &above, false, &mut part)?;
                out.splice(0..0, part);
                above = above.union(&whole[u]);
            }
        }
        // Fica a área comum a pelo menos duas peças.
        Crop => {
            let mut seen = MultiPolygon(vec![]);
            let mut shared = MultiPolygon(vec![]);
            for a in &whole {
                shared = shared.union(&seen.intersection(a));
                seen = seen.union(a);
            }
            let base = (units.iter().flatten())
                .find(|s| s.raster.is_none())
                .unwrap_or(&units[0][0]);
            out.extend(piece(base, shared, &from)?.map(free));
        }
        // Tira só a parte comum, e o que sobra vira uma peça.
        Exclude => {
            let mut sum = MultiPolygon(vec![]);
            for a in &whole {
                sum = sum.xor(a);
            }
            let base = (units.iter().flatten().rev())
                .find(|s| s.raster.is_none())
                .context("Selecione pelo menos uma forma")?;
            out.extend(piece(base, sum, &from)?.map(free));
        }
        Divide => {
            let mut parts: Vec<(&Shape, MultiPolygon<f64>)> = vec![];
            for (s, area) in units.iter().flatten().zip(areas.iter().flatten()) {
                let mut next = vec![];
                let mut left = area.clone();
                for (owner, part) in parts {
                    if !touch(&part, area) {
                        next.push((owner, part));
                        continue;
                    }
                    left = left.difference(&part);
                    // A cor visível da sobreposição é a da peça da frente.
                    next.push((s, part.intersection(area)));
                    next.push((owner, part.difference(area)));
                }
                next.push((s, left));
                next.retain(|p| !p.1.0.is_empty());
                ensure!(next.len() <= 2000, "Peças demais para dividir de uma vez");
                parts = next;
            }
            for (owner, part) in parts {
                for p in part {
                    out.extend(piece(owner, MultiPolygon(vec![p]), &from)?.map(free));
                }
            }
        }
        _ => bail!("Operação inválida"),
    }
    ensure!(!out.is_empty(), "As peças não se cruzam, e nada sobraria");
    Ok(out)
}
fn touch(a: &MultiPolygon<f64>, b: &MultiPolygon<f64>) -> bool {
    use geo::{BoundingRect, Intersects};
    match (a.bounding_rect(), b.bounding_rect()) {
        (Some(a), Some(b)) => a.intersects(&b),
        _ => false,
    }
}

fn detach(input: Vec<Shape>) -> Result<Vec<Shape>> {
    let mut found = false;
    let mut out = Vec::new();
    for mut s in input {
        let Some(edge) = s.appearance.edge.filter(|_| s.fill) else {
            out.push(s);
            continue;
        };
        found = true;
        let mut line = s.drawn().into_owned();
        line.fill = false;
        line.color = edge;
        line.appearance.edge = None;
        line.name = format!("{} • linha", s.name);
        line.text = None;
        s.appearance.edge = None;
        s.text = None;
        // O corte segue só com a linha, sem passar duas vezes no mesmo caminho.
        s.action = Action::Print;
        out.extend([s, line]);
    }
    ensure!(found, "Selecione uma peça com preenchimento e linha");
    Ok(out)
}

impl App {
    /// Índices selecionados, com cada grupo reunido em uma unidade.
    fn units(&self) -> Vec<Vec<usize>> {
        let mut units: Vec<(u32, Vec<usize>)> = Vec::new();
        let mut order = self.sel.clone();
        order.sort_unstable();
        for i in order {
            let group = self.doc.shapes[i].group;
            match units.iter_mut().find(|u| group != 0 && u.0 == group) {
                Some(unit) => unit.1.push(i),
                None => units.push((group, vec![i])),
            }
        }
        units.into_iter().map(|u| u.1).collect()
    }
    pub(crate) fn object_enabled(&self, op: ObjectOp) -> bool {
        let shapes = || self.sel.iter().map(|&i| &self.doc.shapes[i]);
        match op {
            Align(_) => self.units().len() > 1,
            Space(_) => self.units().len() > 2,
            Compound => self.sel.len() > 1,
            // Um texto ou uma peça de vários contornos também pode virar um contorno só.
            Weld => match self.sel[..] {
                [] => false,
                [i] => self.doc.shapes[i].paths.len() > 1,
                _ => shapes().any(|s| s.raster.is_some() || s.paths.iter().any(closed)),
            },
            Intersect | Subtract | Crop | SubtractAll | Divide | Exclude => self.units().len() > 1,
            DetachLines => shapes().any(|s| s.fill && s.appearance.edge.is_some()),
            ToPath => shapes().any(|s| s.text.is_some()),
            Link => self.sel.len() > 1,
            Unlink => {
                shapes().any(|s| s.inside || s.paper.is_some())
                    || self.host().is_some_and(|i| !self.contents(i).is_empty())
            }
            Release => shapes().any(|s| match &s.raster {
                Some(data) => data.outline_ready().is_some_and(|o| o.rings.len() > 1),
                None => s.paths.len() > 1,
            }),
            _ => !self.sel.is_empty(),
        }
    }
    /// Move cada unidade em um único passo do histórico.
    fn shift_units(&mut self, moves: Vec<(Vec<usize>, Pt)>) {
        if moves.iter().all(|(_, d)| d.iter().all(|v| v.abs() < 1e-9)) {
            return;
        }
        self.checkpoint();
        for (unit, delta) in moves {
            for i in unit {
                self.doc.shapes[i].translate(delta);
            }
        }
    }
    /// Troca a seleção no mesmo ponto da pilha e mantém a camada de cada peça.
    fn swap_selected(&mut self, items: Vec<Shape>) {
        let at = self.sel.iter().copied().min().unwrap_or(0);
        self.checkpoint();
        self.remove_selected();
        self.sel = (at..at + items.len()).collect();
        self.doc.shapes.splice(at..at, items);
        self.pen = Default::default();
    }
    /// Acrescenta cópias da seleção. Cada cópia ganha grupos próprios.
    fn place_copies(&mut self, edits: Vec<Edit>) -> Result<()> {
        ensure!(!edits.is_empty(), "Não cabem mais cópias na página");
        ensure!(
            edits.len().saturating_mul(self.sel.len()) <= 5000,
            "Limite de 5.000 peças"
        );
        let source = self.chosen();
        let mut ids = self.available_groups();
        let mut copies = Vec::with_capacity(edits.len() * source.len());
        for edit in edits {
            let mut groups = std::collections::BTreeMap::new();
            for mut s in source.iter().cloned() {
                edit(&mut s);
                if s.group != 0 {
                    s.group = *groups.entry(s.group).or_insert_with(|| ids.next().unwrap());
                }
                copies.push(s);
            }
        }
        self.checkpoint();
        let start = self.doc.shapes.len();
        self.doc.shapes.extend(copies);
        self.sel = (start..self.doc.shapes.len()).collect();
        Ok(())
    }
    fn step(&mut self, forward: bool) {
        // Um grupo contíguo conta como um só nível.
        let mut blocks: Vec<(bool, Vec<usize>)> = Vec::new();
        for (i, s) in self.doc.shapes.iter().enumerate() {
            let on = self.sel.contains(&i);
            match blocks.last_mut() {
                Some((_, last)) if s.group != 0 && self.doc.shapes[last[0]].group == s.group => {
                    last.push(i)
                }
                _ => blocks.push((on, vec![i])),
            }
        }
        let n = blocks.len();
        let mut moved = false;
        for k in 1..n {
            let (a, b) = if forward {
                (n - 1 - k, n - k)
            } else {
                (k, k - 1)
            };
            if blocks[a].0 && !blocks[b].0 {
                blocks.swap(a, b);
                moved = true;
            }
        }
        if !moved {
            return;
        }
        let order: Vec<usize> = blocks.into_iter().flat_map(|b| b.1).collect();
        self.checkpoint();
        self.doc.shapes = order.iter().map(|&i| self.doc.shapes[i].clone()).collect();
        self.sel = (0..order.len())
            .filter(|&k| self.sel.contains(&order[k]))
            .collect();
    }
    pub(crate) fn object(&mut self, op: ObjectOp) -> Result<()> {
        let Some(b) = self.bbox() else { return Ok(()) };
        self.sel.sort_unstable();
        let [cx, cy] = b.center();
        let pitch: Pt = b.size().map(|v| v + self.gap);
        match op {
            Flip(axis) => self.change(|s| {
                s.angle = turn_angle(-s.angle);
                s.transform(|mut p| {
                    p[axis] = 2. * [cx, cy][axis] - p[axis];
                    p
                })
            }),
            Rotate(angle) => self.change(|s| s.rotate([cx, cy], angle)),
            RotateTo(target) => {
                let turns: Vec<_> = self
                    .units()
                    .into_iter()
                    .map(|unit| {
                        let turn = turn_angle(target - self.doc.shapes[unit[0]].angle);
                        (unit, turn)
                    })
                    .filter(|(_, turn)| *turn != 0.)
                    .collect();
                if !turns.is_empty() {
                    self.checkpoint();
                }
                for (unit, turn) in turns {
                    let center = bounds(unit.iter().map(|&i| &self.doc.shapes[i]))
                        .unwrap()
                        .center();
                    for i in unit {
                        self.doc.shapes[i].rotate(center, turn);
                    }
                }
            }
            Extreme(front) => {
                let chosen = self.chosen();
                self.checkpoint();
                self.remove_selected();
                let n = if front { self.doc.shapes.len() } else { 0 };
                self.sel = (n..n + chosen.len()).collect();
                self.doc.shapes.splice(n..n, chosen);
            }
            Step(forward) => self.step(forward),
            Align(factors) => {
                let moves = self
                    .units()
                    .into_iter()
                    .map(|unit| {
                        let u = bounds(unit.iter().map(|&i| &self.doc.shapes[i])).unwrap();
                        let delta = std::array::from_fn(|k| {
                            factors[k].map_or(0., |f| {
                                b.min[k] + b.size()[k] * f - u.min[k] - u.size()[k] * f
                            })
                        });
                        (unit, delta)
                    })
                    .collect();
                self.shift_units(moves);
            }
            Space(axis) => {
                let mut units: Vec<_> = self
                    .units()
                    .into_iter()
                    .map(|u| {
                        let r = bounds(u.iter().map(|&i| &self.doc.shapes[i])).unwrap();
                        (u, r)
                    })
                    .collect();
                ensure!(units.len() > 2, "Selecione pelo menos três peças");
                units.sort_by(|a, b| a.1.center()[axis].total_cmp(&b.1.center()[axis]));
                let used: f64 = units.iter().map(|u| u.1.size()[axis]).sum();
                let gap = (b.size()[axis] - used) / (units.len() - 1) as f64;
                let mut at = b.min[axis];
                let moves = units
                    .into_iter()
                    .map(|(unit, r)| {
                        let mut delta = [0.; 2];
                        delta[axis] = at - r.min[axis];
                        at += r.size()[axis] + gap;
                        (unit, delta)
                    })
                    .collect();
                self.shift_units(moves);
            }
            CenterPage => {
                let [w, h] = self.doc.size;
                self.shift_units(vec![(self.sel.clone(), [w / 2. - cx, h / 2. - cy])]);
            }
            Duplicate(dir) => {
                let d: Pt = std::array::from_fn(|k| dir[k] as f64 * pitch[k]);
                self.place_copies(vec![Box::new(move |s| s.translate(d))])?;
            }
            Reflect(dir) => {
                let d: Pt = std::array::from_fn(|k| dir[k] as f64 * pitch[k]);
                self.place_copies(vec![Box::new(move |s| {
                    s.angle = turn_angle(-s.angle);
                    s.transform(|[x, y]| {
                        if dir[0] != 0 {
                            [2. * cx - x + d[0], y]
                        } else {
                            [x, 2. * cy - y + d[1]]
                        }
                    })
                })])?;
            }
            Spin(copies) => {
                let edits = (1..=copies)
                    .map(|k| {
                        let turn = 180. * k as f64 / (copies + 1) as f64;
                        Box::new(move |s: &mut Shape| s.rotate([cx, cy], turn)) as Edit
                    })
                    .collect();
                self.place_copies(edits)?;
            }
            Grid(..) | FillPage => {
                let range = |k: usize| -> std::ops::RangeInclusive<i64> {
                    match op {
                        Grid(cols, rows) => 0..=[cols, rows][k] as i64 - 1,
                        _ => {
                            let step = pitch[k].max(0.1);
                            let fits = |room: f64| ((room + 1e-7) / step).floor().max(0.) as i64;
                            -fits(b.min[k])..=fits(self.doc.size[k] - b.max[k])
                        }
                    }
                };
                let (cols, rows) = (range(0), range(1));
                let count = |r: &std::ops::RangeInclusive<i64>| (r.end() - r.start() + 1) as usize;
                ensure!(
                    count(&cols)
                        .saturating_mul(count(&rows))
                        .saturating_mul(self.sel.len())
                        <= 5000,
                    "Limite de 5.000 peças"
                );
                let mut edits: Vec<Edit> = Vec::new();
                for row in rows {
                    for col in cols.clone() {
                        if (col, row) != (0, 0) {
                            let d = [col as f64 * pitch[0], row as f64 * pitch[1]];
                            edits.push(Box::new(move |s| s.translate(d)));
                        }
                    }
                }
                self.place_copies(edits)?;
            }
            Weld if self.chosen().iter().all(|s| s.raster.is_some()) => {
                let one = crate::paper::merge(&self.chosen())?;
                self.swap_selected(vec![one]);
            }
            Weld | Intersect | Subtract | Crop | SubtractAll | Divide | Exclude => {
                let mut units = self.units();
                if units.len() == 1 && op != Weld {
                    bail!("Selecione pelo menos duas peças ou grupos");
                }
                units.sort_by_key(|u| u[0]);
                let units: Vec<Vec<Shape>> = (units.iter())
                    .map(|u| u.iter().map(|&i| self.doc.shapes[i].clone()).collect())
                    .collect();
                self.swap_selected(blend(&units, op)?);
            }
            DetachLines => {
                let items = detach(self.chosen())?;
                self.swap_selected(items);
            }
            ToPath => self.change(|s| {
                if s.text.take().is_some() {
                    s.make_editable();
                }
            }),
            Compound => {
                let mut items = self.chosen_drawn().into_iter();
                let mut first = items.next().context("Selecione as peças")?;
                ensure!(items.len() > 0, "Selecione pelo menos duas peças");
                for s in items {
                    first.append_paths(s);
                }
                first.group = 0;
                first.subgroups.clear();
                first.text = None;
                first.fill &= first.paths.iter().all(closed);
                self.swap_selected(vec![first]);
            }
            Release => {
                let mut out = Vec::new();
                for mut s in self.chosen() {
                    if s.raster.is_some() {
                        // Cada desenho solto da imagem vira uma imagem.
                        let parts = s.split_picture(&MultiPolygon(vec![]), true)?;
                        out.extend(if parts.is_empty() { vec![s] } else { parts });
                        continue;
                    }
                    if s.paths.len() < 2 {
                        out.push(s);
                        continue;
                    }
                    s.group = 0;
                    s.subgroups.clear();
                    s.text = None;
                    let mut curves = std::mem::take(&mut s.curves).into_iter();
                    for path in std::mem::take(&mut s.paths) {
                        let mut part = s.clone();
                        part.paths = vec![path];
                        part.curves = curves.next().into_iter().collect();
                        out.push(part);
                    }
                }
                self.swap_selected(out);
            }
            Link => self.link_selection(),
            Unlink => self.unlink_selection(),
            Simplify => self.change(|s| {
                if s.raster.is_none() {
                    s.simplify(0.25)
                }
            }),
        }
        Ok(())
    }
    /// Cópia deslocada que conserva a camada da peça original.
    pub(crate) fn duplicate(&mut self) {
        if !self.sel.is_empty() {
            self.run(|a| a.place_copies(vec![Box::new(|s| s.translate([5., 5.]))]));
        }
    }
    pub(crate) fn paste_in_front(&mut self) {
        let mut items = self.clipboard.clone();
        if items.is_empty() {
            return;
        }
        let mut ids = self.available_groups();
        let mut groups = std::collections::BTreeMap::new();
        for s in items.iter_mut().filter(|s| s.group != 0) {
            s.group = *groups.entry(s.group).or_insert_with(|| ids.next().unwrap());
        }
        self.checkpoint();
        let start = self.doc.shapes.len();
        self.doc.shapes.extend(items);
        self.sel = (start..self.doc.shapes.len()).collect();
    }
    /// X e Y mostram o centro da seleção.
    pub(crate) fn position_fields(&mut self, ui: &mut egui::Ui, b: Bounds) {
        let center = b.center();
        let mut loc = center;
        for (axis, label) in ["X", "Y"].iter().enumerate() {
            self.settings
                .unit
                .field(ui, label, &mut loc[axis], -10000., 10000.);
        }
        if loc != center {
            self.change(|s| s.translate([loc[0] - center[0], loc[1] - center[1]]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Area;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
        Shape::new(
            "R",
            vec![Bounds::between([x, y], [x + w, y + h]).rect()],
            INK,
        )
    }
    fn app(shapes: Vec<Shape>) -> App {
        let mut a = App::default();
        a.doc.size = [100., 80.];
        a.sel = (0..shapes.len()).collect();
        a.doc.shapes = shapes;
        a
    }
    fn mins(a: &App) -> Vec<Pt> {
        a.doc
            .shapes
            .iter()
            .map(|s| s.bbox().min.map(|v| (v * 1e6).round() / 1e6))
            .collect()
    }
    fn area(s: &Shape) -> f64 {
        s.polygons().unsigned_area()
    }

    #[test]
    fn boolean_commands_match_expected_areas() -> Result<()> {
        // Três quadrados de 20 mm em escada: cada par vizinho divide 100 mm².
        let mut shapes = vec![
            rect(0., 0., 20., 20.),
            rect(10., 10., 20., 20.),
            rect(20., 20., 20., 20.),
        ];
        for (i, s) in shapes.iter_mut().enumerate() {
            s.color = [i as u8; 3];
            s.layer = i as u32 + 1;
        }
        let close = |a: f64, b: f64| (a - b).abs() < 1e-3;
        let run = |op| -> Result<App> {
            let mut a = app(shapes.clone());
            a.object(op)?;
            assert_eq!(a.undo.len(), 1);
            let result = a.doc.shapes.clone();
            a.history(true);
            assert_eq!(a.doc.shapes, shapes);
            a.doc.shapes = result;
            Ok(a)
        };
        let weld = run(Weld)?.doc.shapes;
        assert!(weld.len() == 1 && close(area(&weld[0]), 1000.) && weld[0].color == [2; 3]);
        let crop = run(Crop)?.doc.shapes;
        assert!(crop.len() == 1 && close(area(&crop[0]), 200.));
        let all = run(SubtractAll)?.doc.shapes;
        assert_eq!(all.len(), 3);
        for (s, (size, layer)) in all.iter().zip([(300., 1), (300., 2), (400., 3)]) {
            assert!(close(area(s), size) && s.layer == layer);
        }
        let parts = run(Divide)?.doc.shapes;
        assert!(close(parts.iter().map(area).sum(), 1000.));
        // Duas sobreposições e as duas metades que restam da peça do meio.
        assert_eq!(parts.len(), 6);
        assert_eq!(parts.iter().filter(|s| close(area(s), 100.)).count(), 4);
        // Um vértice em comum não gera área partilhada pelas três.
        assert!(run(Intersect).is_err());
        // Nove peças de 5 mm, uma a cada milímetro: um pedaço por milímetro.
        let mut many = app((0..9).map(|i| rect(i as f64, 0., 5., 5.)).collect());
        many.object(Divide)?;
        assert!(many.doc.shapes.len() == 13 && many.undo.len() == 1);
        Ok(())
    }

    fn disc(x: f64, y: f64, r: f64) -> Shape {
        let b = Bounds::between([x - r, y - r], [x + r, y + r]);
        let mut s = Shape::new("Disco", vec![], INK);
        s.curves = vec![crate::canvas::arc(b, 0., 360.)];
        s.rebuild_paths();
        s.fill = true;
        s
    }
    #[test]
    fn curves_come_back_from_every_operation() -> Result<()> {
        let pair = || vec![vec![disc(20., 20., 10.)], vec![disc(30., 20., 10.)]];
        // Dois discos de raio 10 a 10 mm um do outro.
        let lens = 200. * (std::f64::consts::PI / 3.) - 5. * 300_f64.sqrt();
        let full = 100. * std::f64::consts::PI;
        for (op, want) in [
            (Weld, 2. * full - lens),
            (Intersect, lens),
            (Subtract, full - lens),
            (Exclude, 2. * (full - lens)),
        ] {
            let out = blend(&pair(), op)?;
            let got: f64 = out.iter().map(area).sum();
            assert!((got / want - 1.).abs() < 6e-3, "{op:?} {got} {want}");
            for c in out.iter().flat_map(|s| &s.curves) {
                assert!(c.nodes.len() <= 12, "{op:?} {}", c.nodes.len());
                assert!(c.nodes.iter().any(|n| n.outgoing.is_some()));
            }
            assert!(out.iter().all(|s| !s.curves.is_empty()), "{op:?}");
        }
        Ok(())
    }
    #[test]
    fn overlapping_letters_and_groups_count_as_one_piece() -> Result<()> {
        // Um texto em que as letras se encostam: a área comum não vira furo.
        let mut word = rect(0., 0., 10., 10.);
        word.paths.push(rect(5., 0., 10., 10.).paths.remove(0));
        word.text = Some(crate::model::Lettering {
            size: None,
            content: "ab".into(),
            style: Default::default(),
            font: "Arial".into(),
            height: 10.,
        });
        let out = blend(&[vec![word.clone()], vec![rect(12., 0., 10., 10.)]], Weld)?;
        assert!(out.len() == 1 && out[0].paths.len() == 1);
        assert!((area(&out[0]) - 220.).abs() < 1e-3);
        // Um texto sozinho também une as próprias letras.
        let mut one = app(vec![word]);
        assert!(one.object_enabled(Weld));
        one.object(Weld)?;
        assert_eq!(one.doc.shapes[0].paths.len(), 1);
        // O grupo da frente corta a peça de trás inteiro e some.
        let mut shapes = vec![
            rect(0., 0., 30., 10.),
            rect(2., 2., 4., 4.),
            rect(12., 2., 4., 4.),
        ];
        shapes[1].group = 3;
        shapes[2].group = 3;
        let mut a = app(shapes);
        a.object(Subtract)?;
        assert_eq!(a.doc.shapes.len(), 1);
        assert!((area(&a.doc.shapes[0]) - 268.).abs() < 1e-3);
        Ok(())
    }
    #[test]
    fn open_lines_and_looks_survive() -> Result<()> {
        let line = Shape::new("Linha", vec![vec![[-5., 5.], [25., 5.]]], [9; 3]);
        let mut back = rect(0., 0., 20., 10.);
        back.appearance.gradient = Some([7; 3]);
        let crop = blend(&[vec![line], vec![back.clone()]], Crop);
        assert!(crop.is_err(), "uma linha não tem área para cruzar");
        let mut cross = rect(0., 0., 20., 10.);
        cross.paths.push(vec![[-5., 5.], [25., 5.]]);
        let out = blend(&[vec![cross], vec![rect(10., 0., 30., 10.)]], Subtract)?;
        // Metade do quadro e o pedaço da linha que ficou fora do corte.
        assert!((out.iter().map(area).sum::<f64>() - 100.).abs() < 1e-3);
        let open: Vec<_> = (out.iter())
            .filter(|s| s.paths.iter().any(|p| !closed(p)))
            .collect();
        assert_eq!(open.len(), 1);
        assert!((open[0].bbox().size()[0] - 15.).abs() < 1e-6);
        let kept = blend(&[vec![back], vec![rect(10., 0., 30., 10.)]], Subtract)?;
        assert_eq!(kept[0].appearance.gradient, Some([7; 3]));
        Ok(())
    }

    #[test]
    fn detached_line_is_cut_only_once() -> Result<()> {
        let mut s = rect(0., 0., 20., 20.);
        s.appearance.edge = Some([255, 0, 0]);
        let mut a = app(vec![s]);
        a.object(DetachLines)?;
        assert_eq!(a.doc.shapes.len(), 2);
        assert!(a.doc.shapes[0].fill && !a.doc.shapes[1].fill);
        assert_eq!(a.doc.shapes[1].color, [255, 0, 0]);
        assert_eq!(output::cut_paths(&a.doc).len(), 1);
        Ok(())
    }

    #[test]
    fn groups_align_space_and_reorder_as_units() -> Result<()> {
        let mut shapes = vec![
            rect(0., 0., 10., 10.),
            rect(20., 30., 5., 5.),
            rect(30., 40., 5., 5.),
            rect(80., 5., 10., 10.),
        ];
        shapes[1].group = 7;
        shapes[2].group = 7;
        let mut a = app(shapes.clone());
        a.object(Align([None, Some(0.)]))?;
        assert_eq!(mins(&a), [[0., 0.], [20., 0.], [30., 10.], [80., 0.]]);
        let mut a = app(shapes.clone());
        a.object(Space(0))?;
        // Unidades de 10, 15 e 10 mm em 90 mm: dois vãos de 27,5 mm.
        assert_eq!(mins(&a), [[0., 0.], [37.5, 30.], [47.5, 40.], [80., 5.]]);
        let mut a = app(shapes);
        a.sel = vec![0];
        a.object(Step(true))?;
        assert_eq!(a.sel, [2]);
        assert_eq!(
            a.doc.shapes.iter().map(|s| s.group).collect::<Vec<_>>(),
            [7, 7, 0, 0]
        );
        a.object(Step(true))?;
        assert_eq!(a.sel, [3]);
        let steps = a.undo.len();
        a.object(Step(true))?;
        assert_eq!((a.sel.as_slice(), a.undo.len()), (&[3][..], steps));
        a.object(Step(false))?;
        a.object(Step(false))?;
        assert_eq!(a.sel, [0]);
        assert!(!a.object_enabled(Align([Some(0.), None])));
        assert!(a.object_enabled(CenterPage));
        a.object(CenterPage)?;
        assert_eq!(a.bbox().unwrap().center(), [50., 40.]);
        Ok(())
    }

    #[test]
    fn replicate_keeps_layers_groups_and_page_limits() -> Result<()> {
        let mut shapes = vec![rect(10., 10., 10., 10.), rect(12., 12., 4., 4.)];
        shapes[0].layer = 3;
        shapes[1].layer = 5;
        shapes[0].group = 1;
        shapes[1].group = 1;
        let mut a = app(shapes.clone());
        a.object(FillPage)?;
        // Passo de 13 mm: sete colunas e cinco linhas com o original.
        assert_eq!(a.doc.shapes.len(), 2 * 7 * 5);
        let page = bounds(&a.doc.shapes).unwrap();
        assert!(page.min.iter().all(|&v| v >= 0.) && page.max[0] <= 100. && page.max[1] <= 80.);
        assert!(
            a.doc
                .shapes
                .chunks(2)
                .all(|c| c[0].layer == 3 && c[1].layer == 5)
        );
        assert!(a.doc.shapes.chunks(2).all(|c| c[0].group == c[1].group));
        let groups: std::collections::BTreeSet<_> = a.doc.shapes.iter().map(|s| s.group).collect();
        assert_eq!(groups.len(), a.doc.shapes.len() / 2);
        a.history(true);
        assert_eq!(a.doc.shapes, shapes);

        let mut a = app(vec![rect(10., 10., 20., 10.)]);
        a.object(Reflect([1, 0]))?;
        assert_eq!(mins(&a)[1], [33., 10.]);
        let mut a = app(vec![rect(10., 10., 20., 10.)]);
        a.object(Spin(1))?;
        assert_eq!(mins(&a)[1], [15., 5.]);
        let mut a = app(vec![rect(10., 10., 20., 10.)]);
        a.object(Grid(1, 4))?;
        assert_eq!(mins(&a)[3], [10., 49.]);
        Ok(())
    }

    #[test]
    fn rotate_to_uses_each_piece_angle_and_survives_saving() -> Result<()> {
        let mut shapes = vec![rect(0., 0., 20., 10.), rect(50., 40., 20., 10.)];
        shapes[0].rotate([10., 5.], 30.);
        shapes[1].rotate([60., 45.], -45.);
        let mut a = app(shapes);
        let bytes = serde_json::to_vec(&a.doc)?;
        a.doc = serde_json::from_slice(&bytes)?;
        a.object(RotateTo(90.))?;
        for (s, center) in a.doc.shapes.iter().zip([[10., 5.], [60., 45.]]) {
            let b = s.bbox();
            assert!((b.size()[0] - 10.).abs() < 1e-6 && (b.size()[1] - 20.).abs() < 1e-6);
            assert!(distance(b.center(), center) < 1e-6);
            assert_eq!(s.angle, 90.);
        }
        let steps = a.undo.len();
        a.object(RotateTo(90.))?;
        assert_eq!(a.undo.len(), steps);
        // Projetos antigos não têm o campo.
        let old = serde_json::to_value(rect(0., 0., 1., 1.))?;
        assert!(old.get("angle").is_none());
        a.doc.shapes[0].layer = 4;
        a.layer = 1;
        a.sel = vec![0];
        a.duplicate();
        assert_eq!(a.doc.shapes[2].layer, 4);
        Ok(())
    }

    #[test]
    fn compound_round_trip_and_paste_in_front_keep_position() -> Result<()> {
        let shapes = vec![rect(0., 0., 20., 20.), rect(5., 5., 10., 10.)];
        let mut a = app(shapes.clone());
        a.object(Compound)?;
        assert_eq!(a.doc.shapes.len(), 1);
        assert!((area(&a.doc.shapes[0]) - 300.).abs() < 1e-6);
        a.object(Release)?;
        assert_eq!(
            a.doc
                .shapes
                .iter()
                .map(Shape::bbox)
                .map(|b| (b.min, b.max))
                .collect::<Vec<_>>(),
            shapes
                .iter()
                .map(Shape::bbox)
                .map(|b| (b.min, b.max))
                .collect::<Vec<_>>()
        );
        a.clipboard = a.chosen();
        a.paste_in_front();
        assert_eq!(mins(&a)[2..], mins(&a)[..2]);
        Ok(())
    }
}
