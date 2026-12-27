// SPDX-License-Identifier: GPL-3.0-or-later
//! O estilo da linha: cor, espessura, tracejado e pontas. Uma peça tem um estilo próprio,
//! e cada trecho dela pode ter outro. O trecho guarda só o número do estilo na lista da peça.
use crate::curves::{Contour, Node};
use crate::lines::LineId;
use crate::model::{Action, Color, Doc, Path, Shape, distance};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Estilos prontos. Sem medidas, a linha é contínua. As medidas são traço, espaço, em mm.
pub(crate) const STYLES: [(&str, &[f32]); 12] = [
    ("Contínua", &[]),
    ("Tracejada", &[3., 2.]),
    ("Tracejada curta", &[1.5, 1.5]),
    ("Tracejada longa", &[8., 3.]),
    ("Pontilhada", &[0.5, 1.5]),
    ("Pontilhada aberta", &[0.5, 3.]),
    ("Picote", &[4., 1.]),
    ("Costura", &[5., 2.5, 1.5, 2.5]),
    ("Longa e curta", &[10., 2., 3., 2.]),
    ("Traço e ponto", &[4., 1.5, 0.25, 1.5]),
    ("Traço e dois pontos", &[4., 1.5, 0.25, 1.5, 0.25, 1.5]),
    (
        "Traço e três pontos",
        &[6., 1.5, 0.25, 1.5, 0.25, 1.5, 0.25, 1.5],
    ),
];
/// Mais traços que isto em um documento deixariam o envio lento.
const MOST: usize = 50_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LineLook {
    pub color: Color,
    pub width: f32,
    /// Traço, espaço, traço, espaço, em mm. Vazio é uma linha contínua.
    pub dash: Vec<f32>,
    pub cap: u8,
    pub join: u8,
    pub opacity: u8,
}
impl Default for LineLook {
    fn default() -> Self {
        Self {
            color: [0; 3],
            width: 0.2,
            dash: vec![],
            cap: 0,
            join: 0,
            opacity: 100,
        }
    }
}
impl LineLook {
    pub(crate) fn valid(&self) -> bool {
        self.dash.len() <= 64
            && self.dash.len().is_multiple_of(2)
            && self.dash.iter().all(|v| (0.01..=1000.).contains(v))
            && (0.0..=100.).contains(&self.width)
            && self.opacity <= 100
    }
}
/// O nome do estilo com estas medidas.
pub(crate) fn style_name(dash: &[f32]) -> &'static str {
    (STYLES.iter().find(|s| s.1 == dash)).map_or("Personalizada", |s| s.0)
}
impl crate::model::Appearance {
    /// As medidas do tracejado, ou nada na linha contínua.
    pub(crate) fn dashes(&self) -> Vec<f32> {
        if self.dashed {
            self.dash_pattern()
        } else {
            vec![]
        }
    }
    pub(crate) fn set_dashes(&mut self, dash: &[f32]) {
        self.dashed = dash.len() > 1;
        if self.dashed {
            self.dash = [dash[0], dash[1]];
            self.dash_tail = dash[2..].to_vec();
        }
    }
}

impl Contour {
    fn edge_count(&self) -> usize {
        self.nodes.len() - usize::from(!self.closed && !self.nodes.is_empty())
    }
    /// O número do estilo de cada trecho.
    pub(crate) fn edge_looks(&self) -> impl Iterator<Item = u16> + '_ {
        self.nodes[..self.edge_count()].iter().map(|n| n.look)
    }
    /// Pedaços seguidos com o mesmo estilo. Uma linha de um estilo só sai inteira.
    fn runs(&self) -> Vec<(u16, Self)> {
        let n = self.edge_count();
        let look = |i: usize| self.nodes[i % self.nodes.len()].look;
        if n == 0 {
            return vec![];
        }
        // Em uma linha fechada, o primeiro pedaço começa em uma troca de estilo.
        let first = if self.closed {
            (0..n).find(|&i| look(i) != look(i + n - 1))
        } else {
            (1..n).any(|i| look(i) != look(i - 1)).then_some(0)
        };
        let Some(first) = first else {
            return vec![(look(0), self.clone())];
        };
        let mut out: Vec<(u16, Self)> = vec![];
        for i in first..first + n {
            let next = self.nodes[(i + 1) % self.nodes.len()];
            match out.last_mut() {
                Some((id, c)) if *id == look(i) => c.nodes.push(next),
                _ => {
                    let nodes = vec![self.nodes[i % self.nodes.len()], next];
                    out.push((
                        look(i),
                        Self {
                            nodes,
                            closed: false,
                        },
                    ));
                }
            }
        }
        for (_, c) in &mut out {
            c.trim_ends();
        }
        out
    }
}

impl Shape {
    /// A cor da linha, se a peça tem linha.
    pub(crate) fn line_color(&self) -> Option<Color> {
        if self.fill || self.raster.is_some() {
            self.appearance.edge
        } else {
            Some(self.color)
        }
    }
    /// O estilo próprio da peça, que vale para os trechos sem outro.
    pub(crate) fn own_look(&self) -> LineLook {
        let a = &self.appearance;
        LineLook {
            color: self.line_color().unwrap_or(self.color),
            width: a.width,
            dash: a.dashes(),
            cap: a.cap,
            join: a.join,
            opacity: a.stroke_opacity,
        }
    }
    pub(crate) fn wear(&mut self, look: &LineLook) {
        if self.fill || self.raster.is_some() {
            self.appearance.edge = Some(look.color);
        } else {
            self.color = look.color;
        }
        let a = &mut self.appearance;
        a.width = look.width;
        a.set_dashes(&look.dash);
        a.cap = look.cap;
        a.join = look.join;
        a.stroke_opacity = look.opacity;
    }
    pub(crate) fn look(&self, id: u16) -> LineLook {
        match self.looks.get(usize::from(id).wrapping_sub(1)) {
            Some(look) => look.clone(),
            None => self.own_look(),
        }
    }
    /// O número deste estilo na peça, que entra na lista se for novo.
    pub(crate) fn look_id(&mut self, look: &LineLook) -> u16 {
        if self.line_color().is_some() && self.own_look() == *look {
            return 0;
        }
        let at = self.looks.iter().position(|l| l == look);
        let at = at.unwrap_or_else(|| {
            self.looks.push(look.clone());
            self.looks.len() - 1
        });
        u16::try_from(at + 1).unwrap_or(0)
    }
    /// Se algum trecho tem um estilo diferente do da peça.
    pub(crate) fn mixed(&self) -> bool {
        !self.looks.is_empty()
            && (self.curves.iter())
                .flat_map(Contour::edge_looks)
                .any(|id| id != 0 && usize::from(id) <= self.looks.len())
    }
    /// Tira da lista os estilos que nenhum trecho usa. O mais usado vira o da peça quando o
    /// dela não aparece mais, ou sempre, com `majority`.
    pub(crate) fn trim_looks(&mut self, majority: bool) {
        if self.looks.is_empty() {
            return;
        }
        if self.curves.is_empty() || self.raster.is_some() {
            self.looks.clear();
            return;
        }
        let known = self.looks.len();
        let mut used = vec![0_usize; known + 1];
        for id in self.curves.iter().flat_map(Contour::edge_looks) {
            used[Some(usize::from(id)).filter(|&i| i <= known).unwrap_or(0)] += 1;
        }
        let looks: Vec<LineLook> = (0..=known as u16).map(|i| self.look(i)).collect();
        let bare = self.line_color().is_none();
        let top = (0..=known).max_by_key(|&i| (used[i], std::cmp::Reverse(i)));
        if let Some(top) = top.filter(|_| used[0] == 0 || majority && !bare) {
            self.wear(&looks[top]);
        }
        self.looks.clear();
        let bare = self.line_color().is_none();
        let ids: Vec<u16> = (looks.iter().zip(&used).enumerate())
            .map(|(i, (look, &n))| {
                if n == 0 || i == 0 && bare {
                    0
                } else {
                    self.look_id(look)
                }
            })
            .collect();
        for node in self.curves.iter_mut().flat_map(|c| &mut c.nodes) {
            node.look = ids.get(usize::from(node.look)).copied().unwrap_or(0);
        }
    }
    /// Recebe os estilos de uma peça que vai entrar nesta. Os trechos dela mudam de número.
    pub(crate) fn take_looks(&mut self, other: &mut Self) {
        let same = other.looks.is_empty()
            && (other.line_color().is_none() || other.own_look() == self.own_look());
        if same || self.raster.is_some() || other.raster.is_some() {
            return;
        }
        other.make_editable();
        let known = other.looks.len() as u16;
        let ids: Vec<u16> = (0..=known)
            .map(|i| {
                let look = other.look(i);
                self.look_id(&look)
            })
            .collect();
        for node in other.curves.iter_mut().flat_map(|c| &mut c.nodes) {
            node.look = ids.get(usize::from(node.look)).copied().unwrap_or(0);
        }
    }
    /// A peça em partes de um estilo só: a cor de dentro e as linhas, na ordem do desenho.
    pub(crate) fn parts(&self) -> Vec<Self> {
        let mut bare = self.clone();
        bare.looks.clear();
        bare.appearance.edge = None;
        let mut lines = std::collections::BTreeMap::<u16, Vec<Contour>>::new();
        for (id, c) in self.curves.iter().flat_map(Contour::runs) {
            let id = if usize::from(id) > self.looks.len() {
                0
            } else {
                id
            };
            lines.entry(id).or_default().push(c);
        }
        if self.line_color().is_none() {
            lines.remove(&0);
        }
        let mut frame = bare.clone();
        frame.fill = false;
        frame.text = None;
        frame.paper = None;
        frame.figure = None;
        frame.appearance.gradient = None;
        frame.appearance.shadow = None;
        frame.curves.clear();
        let lines = lines.into_iter().map(|(id, curves)| {
            let mut line = frame.clone();
            line.curves = curves;
            line.wear(&self.look(id));
            line.rebuild_paths();
            line
        });
        let inside = self.fill.then_some(bare);
        if self.appearance.behind {
            lines.chain(inside).collect()
        } else {
            inside.into_iter().chain(lines).collect()
        }
    }
    /// Os traços de uma linha tracejada, um caminho para cada. `None` na linha contínua ou
    /// quando seriam mais de `most`.
    fn dash_paths(&self, most: usize) -> Option<Vec<Path>> {
        let parts = if self.mixed() {
            Cow::Owned(self.parts())
        } else {
            Cow::Borrowed(std::slice::from_ref(self))
        };
        if parts.iter().all(|p| p.appearance.dashes().is_empty()) {
            return None;
        }
        let mut out = vec![];
        for part in parts.iter() {
            if self.mixed() && part.fill {
                continue;
            }
            let pattern: Vec<f64> = (part.appearance.dashes().iter())
                .map(|&v| v.into())
                .collect();
            for path in &part.paths {
                if pattern.is_empty() {
                    out.push(path.clone());
                } else {
                    let long: f64 = path.windows(2).map(|e| distance(e[0], e[1])).sum();
                    let turn: f64 = pattern.iter().sum();
                    if out.len() as f64 + long / turn * pattern.len() as f64 / 2. > most as f64 {
                        return None;
                    }
                    dash(path, &pattern, &mut out);
                }
            }
        }
        Some(out)
    }
}
/// Corta um caminho em traços. A conta recomeça no primeiro ponto dele.
fn dash(path: &Path, pattern: &[f64], out: &mut Vec<Path>) {
    let (mut slot, mut left) = (0, pattern[0]);
    let mut now: Path = vec![path[0]];
    for e in path.windows(2) {
        let long = distance(e[0], e[1]);
        let mut done = 0.;
        while long - done > left {
            done += left;
            let at = std::array::from_fn(|i| e[0][i] + (e[1][i] - e[0][i]) * done / long);
            if slot % 2 == 0 {
                now.push(at);
                out.push(std::mem::take(&mut now));
            } else {
                now = vec![at];
            }
            slot = (slot + 1) % pattern.len();
            left = pattern[slot];
        }
        left -= long - done;
        if slot % 2 == 0 && long > 0. {
            now.push(e[1]);
        }
    }
    if now.len() > 1 {
        out.push(now);
    }
}
/// Cada peça com mais de um estilo vira um grupo de peças simples. É assim que ela vai para
/// a impressão e para os arquivos.
pub(crate) fn spread(mut doc: Cow<'_, Doc>) -> Cow<'_, Doc> {
    if !doc.shapes.iter().any(Shape::mixed) {
        return doc;
    }
    let list = &mut doc.to_mut().shapes;
    let ids = |s: &Shape| s.subgroups.iter().copied().fold(s.group, u32::max);
    let mut last = list.iter().map(ids).max().unwrap_or(0);
    for s in std::mem::take(list) {
        if !s.mixed() {
            list.push(s);
            continue;
        }
        last += 1;
        list.extend(s.parts().into_iter().map(|mut p| {
            if p.group == 0 {
                p.group = last;
            } else {
                p.subgroups.push(last);
            }
            // O corte segue nas linhas. A cor de dentro é só impressa.
            if p.fill {
                p.action = Action::Print;
            }
            p
        }));
    }
    doc
}
/// O corte, o vinco e a caneta param nos espaços do tracejado, quando o projeto pede.
pub(crate) fn follow(mut doc: Cow<'_, Doc>) -> Cow<'_, Doc> {
    if !doc.follow_dash {
        return doc;
    }
    let sent =
        |s: &Shape| s.action != Action::Print && !s.hidden && !s.send_outline && s.raster.is_none();
    let mut left = MOST;
    let made: Vec<_> = (doc.shapes.iter().enumerate())
        .filter(|(_, s)| sent(s))
        .filter_map(|(i, s)| {
            let paths = s.dash_paths(left)?;
            left = left.saturating_sub(paths.len());
            Some((i, paths))
        })
        .collect();
    if made.is_empty() {
        return doc;
    }
    let list = &mut doc.to_mut().shapes;
    for (i, paths) in made {
        let s = &mut list[i];
        s.curves.clear();
        s.looks.clear();
        s.text = None;
        s.figure = None;
        // Os traços são linhas abertas. A cor da linha continua valendo nos filtros.
        if let Some(edge) = s.appearance.edge.filter(|_| s.fill) {
            s.color = edge;
        }
        s.fill = false;
        s.paths = paths;
    }
    doc
}
/// Se o projeto tem alguma linha tracejada que vai para a máquina.
pub(crate) fn any_dashed(doc: &Doc) -> bool {
    (doc.visible().filter(|s| s.action != Action::Print))
        .any(|s| s.appearance.dashed || s.mixed() && s.looks.iter().any(|l| !l.dash.is_empty()))
}

/// O que recebe um estilo: as peças inteiras ou só alguns trechos.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    Pieces,
    Lines(Vec<LineId>),
    Edge(LineId, usize),
}
impl crate::App {
    /// No Editar nós, o estilo vale para as linhas escolhidas. Fora dele, para as peças.
    pub(crate) fn look_target(&self) -> Target {
        if self.tool == crate::Tool::Edit {
            let lines = self.picked_lines();
            if !lines.is_empty() {
                return Target::Lines(lines);
            }
        }
        Target::Pieces
    }
    /// O estilo que aparece nos ajustes, e se a peça tem linha.
    pub(crate) fn seen_look(&self, target: &Target) -> Option<(LineLook, bool)> {
        let of = |(i, j): LineId, k: usize| {
            let s = self.doc.shapes.get(i)?;
            let id = (s.curves.get(j))
                .and_then(|c| c.nodes.get(k))
                .map(|n| n.look);
            let id = id
                .filter(|&id| usize::from(id) <= s.looks.len())
                .unwrap_or(0);
            Some((s.look(id), id != 0 || s.line_color().is_some()))
        };
        match target {
            Target::Pieces => {
                let s = &self.doc.shapes[*self.sel.first()?];
                Some((s.own_look(), s.line_color().is_some()))
            }
            Target::Lines(lines) => of(*lines.first()?, 0),
            Target::Edge(line, k) => of(*line, *k),
        }
    }
    /// Muda o estilo do alvo em um passo do histórico.
    /// `shows` faz a linha aparecer em uma peça que estava sem ela.
    pub(crate) fn restyle(&mut self, target: &Target, shows: bool, f: impl Fn(&mut LineLook)) {
        match target {
            Target::Pieces => {
                let rest = self.desktop.line_color;
                self.change(|s| {
                    let bare = s.line_color().is_none();
                    let mut look = s.own_look();
                    if bare {
                        look.color = rest;
                    }
                    f(&mut look);
                    s.wear(&look);
                    if bare && !shows {
                        // Sem linha, o tracejado fica guardado para quando ela voltar.
                        s.appearance.edge = None;
                    }
                    s.looks.iter_mut().for_each(&f);
                    s.trim_looks(false);
                });
            }
            Target::Lines(lines) => {
                let lines: Vec<_> = lines.iter().map(|&l| (l, None)).collect();
                self.restyle_edges(&lines, f);
            }
            Target::Edge(line, k) => self.restyle_edges(&[(*line, Some(*k))], f),
        }
    }
    fn restyle_edges(&mut self, lines: &[(LineId, Option<usize>)], f: impl Fn(&mut LineLook)) {
        self.checkpoint();
        for &((i, j), only) in lines {
            let s = &mut self.doc.shapes[i];
            s.make_editable();
            let nodes: Vec<Node> = s.curves[j].nodes.clone();
            for (k, node) in nodes.iter().enumerate() {
                if only.is_none_or(|o| o == k) {
                    let mut look = s.look(node.look);
                    f(&mut look);
                    let id = s.look_id(&look);
                    s.curves[j].nodes[k].look = id;
                }
            }
        }
        for &((i, _), _) in lines {
            self.doc.shapes[i].trim_looks(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Bounds, INK};
    use crate::{App, Tool};

    fn square() -> App {
        let mut a = App::default();
        let mut s = Shape::new(
            "Q",
            vec![Bounds::between([10.; 2], [50.; 2]).rect()],
            [9, 90, 200],
        );
        s.appearance.edge = Some(INK);
        a.doc.shapes = vec![s];
        a.sel = vec![0];
        a
    }
    fn styles(s: &Shape) -> Vec<&'static str> {
        (s.curves[0].edge_looks())
            .map(|id| style_name(&s.look(id).dash))
            .collect()
    }
    #[test]
    fn a_dotted_side_survives_apart_and_together() -> anyhow::Result<()> {
        let mut a = square();
        a.split_lines(true)?;
        assert_eq!(a.doc.shapes.len(), 4);
        assert!(a.doc.shapes.iter().all(|s| s.color == INK && !s.fill));
        // O primeiro lado fica pontilhado, vermelho e grosso.
        a.sel = vec![0];
        a.restyle(&Target::Pieces, true, |l| {
            l.dash = vec![0.5, 1.5];
            l.width = 2.;
            l.color = [220, 0, 0];
        });
        a.sel = vec![0, 1, 2, 3];
        a.join_lines()?;
        assert_eq!(a.doc.shapes.len(), 1);
        let s = a.doc.shapes[0].clone();
        assert!(s.fill && s.color == [9, 90, 200] && s.appearance.edge == Some(INK));
        let mut seen = styles(&s);
        seen.sort_unstable();
        assert_eq!(
            seen,
            ["Contínua", "Contínua", "Contínua", "Pontilhada"],
            "{s:?}"
        );
        assert_eq!(s.looks.len(), 1);
        assert_eq!(s.looks[0].color, [220, 0, 0]);
        a.doc.validate()?;
        // Vai e volta no arquivo, e separa de novo com o mesmo estilo.
        let text = serde_json::to_string(&a.doc)?;
        assert_eq!(serde_json::from_str::<Doc>(&text)?.shapes[0], s);
        a.split_lines(true)?;
        let dotted: Vec<_> = (a.doc.shapes.iter())
            .filter(|s| s.appearance.dashed)
            .collect();
        assert_eq!(dotted.len(), 1);
        assert_eq!(
            (dotted[0].color, dotted[0].appearance.width),
            ([220, 0, 0], 2.)
        );
        assert!(a.doc.shapes.iter().all(|s| s.looks.is_empty()));
        Ok(())
    }
    #[test]
    fn point_edits_keep_each_side_in_its_place() {
        let mut a = square();
        a.tool = Tool::Edit;
        a.restyle(&Target::Edge((0, 0), 1), false, |l| l.dash = vec![3., 2.]);
        let s = &a.doc.shapes[0];
        let side = |s: &Shape| -> Bounds {
            let line = s.parts().into_iter().find(|p| p.appearance.dashed).unwrap();
            line.bbox()
        };
        let right = |b: Bounds| b.min[0] == 50. && b.max[0] == 50. && b.size()[1] == 40.;
        assert!(right(side(s)));
        // Ponto novo no meio, sentido trocado, outro começo e pontos a mais tirados.
        a.edit_lines(&[(0, 0)], |c| c.insert(1, 0.5));
        assert!(right(side(&a.doc.shapes[0])));
        a.edit_lines(&[(0, 0)], Contour::reverse);
        assert!(right(side(&a.doc.shapes[0])));
        a.edit_lines(&[(0, 0)], |c| {
            c.break_at(2);
        });
        assert!(right(side(&a.doc.shapes[0])));
        assert!(!a.doc.shapes[0].fill);
        a.pen.lines = vec![(0, 0)];
        a.close_lines(true);
        assert!(a.doc.shapes[0].fill, "fechar devolve a cor de dentro");
        a.simplify_lines(crate::lines::UNSEEN);
        let s = &a.doc.shapes[0];
        assert!(right(side(s)));
        assert_eq!(s.curves[0].nodes.len(), 4);
        // O estilo da peça inteira passa por cima dos trechos.
        a.pen.lines.clear();
        a.tool = Tool::Select;
        a.restyle(&Target::Pieces, false, |l| l.dash = vec![]);
        assert!(a.doc.shapes[0].looks.is_empty() && !a.doc.shapes[0].mixed());
    }
    #[test]
    fn files_show_each_side_with_its_style() -> anyhow::Result<()> {
        let mut a = square();
        a.tool = Tool::Edit;
        a.restyle(&Target::Edge((0, 0), 0), false, |l| {
            l.dash = vec![3., 2.];
            l.color = [220, 0, 0];
        });
        let xml = crate::output::svg(&a.doc);
        assert_eq!(xml.matches("<path").count(), 3);
        assert_eq!(xml.matches(r#"stroke-dasharray="3 2""#).count(), 1);
        assert!(xml.contains(r##"stroke="#dc0000""##));
        let dxf = String::from_utf8(crate::output::encode(&a.doc, "dxf", 300)?)?;
        assert_eq!(dxf.matches("\n6\nCISNEL_DASH_1\n").count(), 1);
        let eps = String::from_utf8(crate::output::encode(&a.doc, "eps", 300)?)?;
        assert_eq!(eps.matches("[3 2] 0 setdash").count(), 1);
        let back = crate::import::studio3::studio(&crate::output::encode(&a.doc, "studio3", 300)?)?;
        assert_eq!(back.iter().filter(|s| s.appearance.dashed).count(), 1);
        // Na tela impressa há tinta vermelha em cima e nenhuma nos outros lados.
        let px = crate::output::pixels(&a.doc, 300)?;
        let red = |p: &&image::Rgba<u8>| p[0] > 150 && p[1] < 60 && p[2] < 60 && p[3] > 99;
        assert!(px.pixels().filter(red).count() > 200);
        // O corte continua uma linha só, sem parar nas trocas de estilo.
        let sent = crate::send_actions::outlined_document(Cow::Borrowed(&a.doc));
        assert_eq!(crate::output::cut_paths(&sent).len(), 1);
        Ok(())
    }
    #[test]
    fn the_machine_follows_the_dashes_only_when_asked() {
        let mut doc = Doc::default();
        let mut s = Shape::new("L", vec![vec![[0., 5.], [20., 5.]]], INK);
        s.appearance.set_dashes(&[3., 2.]);
        doc.shapes = vec![s];
        assert!(any_dashed(&doc));
        assert_eq!(follow(Cow::Borrowed(&doc)).shapes[0].paths.len(), 1);
        doc.follow_dash = true;
        let sent = follow(Cow::Borrowed(&doc)).into_owned();
        let runs: Vec<_> = (sent.shapes[0].paths.iter())
            .map(|p| [p[0][0], p[p.len() - 1][0]])
            .collect();
        assert_eq!(runs, [[0., 3.], [5., 8.], [10., 13.], [15., 18.]]);
        assert!(!sent.shapes[0].fill);
        // O traço dobra na quina sem parar.
        doc.shapes[0].paths = vec![vec![[0., 0.], [2., 0.], [2., 9.]]];
        let sent = follow(Cow::Borrowed(&doc)).into_owned();
        assert_eq!(sent.shapes[0].paths[0], vec![[0., 0.], [2., 0.], [2., 1.]]);
        // Linhas contínuas e medidas pequenas demais ficam como estão.
        doc.shapes[0].appearance.set_dashes(&[]);
        assert_eq!(follow(Cow::Borrowed(&doc)).shapes[0].paths.len(), 1);
        doc.shapes[0].appearance.set_dashes(&[0.01, 0.01]);
        doc.shapes[0].paths = vec![vec![[0., 0.], [5000., 0.]]];
        assert_eq!(follow(Cow::Borrowed(&doc)).shapes[0].paths.len(), 1);
    }
}
