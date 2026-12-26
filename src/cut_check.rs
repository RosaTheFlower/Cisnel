// SPDX-License-Identifier: GPL-3.0-or-later
//! Verificador de corte: acha, antes do envio, o que costuma estragar material.
use crate::model::{Action, Bounds, Doc, Path, Pt, Shape, closed, distance};
use geo::{Area, BooleanOps, Buffer, Centroid, LineString, MultiPolygon, Polygon};
use std::collections::HashMap;

/// Medidas, em mm, a partir das quais algo é pequeno demais para o material.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Limits {
    pub thin: f64,
    pub small: f64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            thin: 1.,
            small: 3.,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Outside,
    OnMark,
    AlmostClosed,
    Crossing,
    Repeated,
    Thin,
    Small,
    Overlap,
    Heavy,
    Open,
    Beside,
}
/// Quanto o achado importa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    Bad,
    Watch,
    Hint,
}
impl Kind {
    pub fn weight(self) -> Weight {
        match self {
            Self::Outside | Self::OnMark | Self::AlmostClosed | Self::Crossing => Weight::Bad,
            Self::Repeated | Self::Thin | Self::Small | Self::Overlap => Weight::Watch,
            Self::Heavy | Self::Open | Self::Beside => Weight::Hint,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Outside => "Corte fora da folha",
            Self::OnMark => "Corte sobre a marca de registro",
            Self::AlmostClosed => "Contorno que não fecha",
            Self::Crossing => "Contorno que se cruza",
            Self::Repeated => "Corte repetido no mesmo lugar",
            Self::Thin => "Parte fina demais",
            Self::Small => "Corte pequeno demais",
            Self::Overlap => "Peças que se cruzam",
            Self::Heavy => "Traço com pontos demais",
            Self::Open => "Linha com pontas soltas",
            Self::Beside => "Peça ao lado da folha",
        }
    }
    /// O que acontece no material, em uma frase.
    pub fn why(self) -> &'static str {
        match self {
            Self::Outside => "A máquina não alcança essa parte.",
            Self::OnMark => "A lâmina corta a marca e a leitura pode falhar.",
            Self::AlmostClosed => "A peça fica presa por um pedaço sem corte.",
            Self::Crossing => "A lâmina passa por cima do próprio corte e solta pedaços.",
            Self::Repeated => "A lâmina passa duas vezes e pode cortar a base.",
            Self::Thin => "Pode rasgar ao retirar a sobra.",
            Self::Small => "Pode sair junto com a lâmina.",
            Self::Overlap => "Uma peça corta a outra.",
            Self::Heavy => "A máquina engasga e o corte treme.",
            Self::Open => "Não solta uma peça. Certo para vinco e depilação.",
            Self::Beside => "Fica de fora deste envio.",
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub kind: Kind,
    /// Posição na prancheta e número do caminho dentro da peça.
    pub shape: usize,
    pub path: Option<usize>,
    pub at: Pt,
    /// Medida que levou ao aviso, em mm. Zero quando não há.
    pub size: f64,
    pub fixable: bool,
}

fn span(p: &Path) -> Bounds {
    p.iter().skip(1).fold(
        Bounds {
            min: p[0],
            max: p[0],
        },
        |b, &q| b.with(q),
    )
}
fn long(p: &Path) -> f64 {
    p.windows(2).map(|e| distance(e[0], e[1])).sum()
}
/// Ponto em que duas arestas se cruzam. Encostar pela ponta não conta.
fn crossing([a, b]: [Pt; 2], [c, d]: [Pt; 2]) -> Option<Pt> {
    let (r, s) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
    let det = r[0] * s[1] - r[1] * s[0];
    if det.abs() < 1e-12 {
        return None;
    }
    let w = [c[0] - a[0], c[1] - a[1]];
    let t = (w[0] * s[1] - w[1] * s[0]) / det;
    let u = (w[0] * r[1] - w[1] * r[0]) / det;
    // A folga, em mm, deixa passar pontas que só se tocam.
    let (et, eu) = (
        0.02 / r[0].hypot(r[1]).max(1e-9),
        0.02 / s[0].hypot(s[1]).max(1e-9),
    );
    let inside = |v: f64, e: f64| v > e && v < 1. - e;
    (inside(t, et) && inside(u, eu)).then(|| [a[0] + r[0] * t, a[1] + r[1] * t])
}
/// Arestas guardadas em quadrados, para só comparar as vizinhas.
struct Near<'a> {
    map: HashMap<(i32, i32), Vec<(usize, usize)>>,
    paths: &'a [(usize, usize, Path)],
}
impl<'a> Near<'a> {
    fn new(paths: &'a [(usize, usize, Path)]) -> Self {
        let edges: usize = paths.iter().map(|p| p.2.len()).sum();
        let total: f64 = paths.iter().map(|p| long(&p.2)).sum();
        let cell = (total / edges.max(1) as f64 * 3.).clamp(1., 40.);
        let mut map: HashMap<_, Vec<_>> = HashMap::new();
        for (i, (.., p)) in paths.iter().enumerate() {
            for (e, w) in p.windows(2).enumerate() {
                for key in Self::cells(cell, [w[0], w[1]]) {
                    map.entry(key).or_default().push((i, e));
                }
            }
        }
        Self { map, paths }
    }
    fn cells(cell: f64, [a, b]: [Pt; 2]) -> Vec<(i32, i32)> {
        let to = |v: f64| (v / cell).floor() as i32;
        let (x0, x1) = (to(a[0].min(b[0])), to(a[0].max(b[0])));
        let (y0, y1) = (to(a[1].min(b[1])), to(a[1].max(b[1])));
        let mut out = vec![];
        if i64::from(x1 - x0 + 1) * i64::from(y1 - y0 + 1) <= 64 {
            for x in x0..=x1 {
                out.extend((y0..=y1).map(|y| (x, y)));
            }
            return out;
        }
        // Uma aresta comprida só passa por alguns quadrados da caixa dela.
        let n = (distance(a, b) / cell * 2.).ceil() as usize + 1;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let p = [0, 1].map(|k| to(a[k] + (b[k] - a[k]) * t));
            for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                out.push((p[0] + dx, p[1] + dy));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
    fn edge(&self, (i, e): (usize, usize)) -> [Pt; 2] {
        let p = &self.paths[i].2;
        [p[e], p[e + 1]]
    }
    /// O primeiro cruzamento de cada par de caminhos.
    fn crossings(&self) -> Vec<(usize, usize, Pt)> {
        let mut seen: HashMap<(usize, usize), Pt> = HashMap::new();
        for list in self.map.values() {
            for (n, &a) in list.iter().enumerate() {
                for &b in &list[..n] {
                    let pair = (a.0.min(b.0), a.0.max(b.0));
                    if seen.contains_key(&pair) {
                        continue;
                    }
                    if let Some(at) = crossing(self.edge(a), self.edge(b)) {
                        seen.insert(pair, at);
                    }
                }
            }
        }
        let mut out: Vec<_> = seen.into_iter().map(|((a, b), p)| (a, b, p)).collect();
        out.sort_by_key(|v| (v.0, v.1));
        out
    }
}
/// O mesmo caminho, comece onde começar e vá para que lado for, com 0,01 mm de tolerância.
fn same(p: &Path) -> (usize, [i64; 6]) {
    let ring = closed(p);
    let points = &p[..p.len() - usize::from(ring)];
    let b = span(p);
    let mut sum = [0.; 2];
    for q in points {
        sum = [sum[0] + q[0], sum[1] + q[1]];
    }
    let round = |v: f64| (v * 50.).round() as i64;
    let n = points.len() as f64;
    (
        points.len(),
        [
            round(b.min[0]),
            round(b.min[1]),
            round(b.max[0]),
            round(b.max[1]),
            round(sum[0] / n),
            round(sum[1] / n) ^ round(long(p)),
        ],
    )
}
/// Pedaços mais estreitos que `thin`, com um ponto no meio de cada um.
fn slivers(area: &MultiPolygon<f64>, thin: f64) -> Vec<Pt> {
    let r = thin / 2.;
    // Encolher e crescer de volta apaga só o que é estreito.
    let opened = area.buffer(-r).buffer(r * 1.02);
    let mut out: Vec<(f64, Pt)> = (area.difference(&opened).0.iter())
        .filter_map(|p| {
            let size = p.unsigned_area();
            let c = p.centroid()?;
            // O arredondamento das quinas também sobra aqui, em pedacinhos.
            (size > 1.2 * thin * thin).then_some((size, [c.x(), c.y()]))
        })
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.truncate(12);
    out.into_iter().map(|v| v.1).collect()
}
pub fn check(doc: &Doc, limits: Limits) -> Vec<Issue> {
    let mut out: Vec<Issue> = vec![];
    let mut paths: Vec<(usize, usize, Path)> = vec![];
    let page = Bounds {
        min: [-0.01; 2],
        max: doc.size.map(|v| v + 0.01),
    };
    let zones = if doc.marks && doc.registration_valid() {
        doc.registration_zones()
    } else {
        vec![]
    };
    let mut known: HashMap<_, (usize, usize)> = HashMap::new();
    for (i, s) in doc.shapes.iter().enumerate() {
        if s.hidden || s.action == Action::Print {
            continue;
        }
        // Uma imagem é cortada pelo desenho dela, que só muda mudando a imagem.
        let own = s.raster.is_none();
        let shape = s.drawn();
        let mut add = |kind, path, at, size, fixable| {
            out.push(Issue {
                kind,
                shape: i,
                path,
                at,
                size,
                fixable: fixable && own && !s.locked,
            });
        };
        if !crate::plotter::on_sheet(&shape, doc.size) {
            add(Kind::Beside, None, shape.bbox().center(), 0., false);
            continue;
        }
        let mut solid = vec![];
        for (j, p) in shape.paths.iter().enumerate().filter(|(_, p)| p.len() > 1) {
            let b = span(p);
            let size = b.size()[0].max(b.size()[1]);
            if let Some(&at) = p.iter().find(|q| !page.contains(**q)) {
                add(Kind::Outside, Some(j), at, 0., false);
            }
            // Uma aresta comprida pode atravessar a marca sem ter ponta nela.
            let steps = |e: &[Pt]| {
                let (a, b) = (e[0], e[1]);
                let n = (distance(a, b) / 1.5).ceil().clamp(1., 4000.) as usize;
                (0..=n).map(move |i| {
                    let t = i as f64 / n as f64;
                    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
                })
            };
            let zone = |q: &Pt| zones.iter().any(|z| z.contains(*q));
            let hit = if zones.is_empty() {
                None
            } else {
                p.windows(2).flat_map(steps).find(zone)
            };
            if let Some(at) = hit {
                add(Kind::OnMark, Some(j), at, 0., false);
            }
            if s.action == Action::Cut && size < limits.small && closed(p) {
                add(Kind::Small, Some(j), b.center(), size, true);
                continue;
            }
            match known.get(&same(p)) {
                Some(_) => {
                    add(Kind::Repeated, Some(j), b.center(), 0., true);
                    continue;
                }
                None => {
                    known.insert(same(p), (i, j));
                }
            }
            let track = long(p);
            if p.len() > 300 && track / (p.len() as f64) < 0.05 {
                add(Kind::Heavy, Some(j), p[0], p.len() as f64, true);
            }
            if closed(p) {
                solid.push(p.clone());
            } else if s.action == Action::Cut {
                let away = distance(p[0], p[p.len() - 1]);
                if p.len() > 2 && away < (track * 0.05).clamp(0.05, 2.) {
                    add(Kind::AlmostClosed, Some(j), p[0], away, true);
                } else {
                    add(Kind::Open, Some(j), p[0], 0., false);
                }
            }
            paths.push((i, j, p.clone()));
        }
        if s.action == Action::Cut && !solid.is_empty() {
            let mut area = MultiPolygon(vec![]);
            for p in &solid {
                let ring = Polygon::new(LineString::from(p.clone()), vec![]);
                area = area.xor(&ring);
            }
            for at in slivers(&area, limits.thin) {
                add(Kind::Thin, None, at, limits.thin, false);
            }
        }
    }
    for (a, b, at) in Near::new(&paths).crossings() {
        let ((i, j, _), (k, l, _)) = (&paths[a], &paths[b]);
        let cut = |i: usize| doc.shapes[i].action == Action::Cut;
        if !cut(*i) || !cut(*k) {
            continue;
        }
        let own = i == k;
        out.push(Issue {
            kind: if own { Kind::Crossing } else { Kind::Overlap },
            shape: *k,
            path: Some(if own && j == l { *j } else { *l }),
            at,
            size: 0.,
            fixable: false,
        });
    }
    out.sort_by_key(|i| (i.kind.weight(), i.kind, i.shape));
    out
}
/// Conserta o que tem conserto certo. Devolve quantos achados foram resolvidos.
pub fn fix(shapes: &mut Vec<Shape>, issues: &[Issue]) -> usize {
    let mut done = 0;
    let mut gone: Vec<(usize, usize)> = vec![];
    for issue in issues.iter().filter(|i| i.fixable) {
        let (Some(s), Some(j)) = (shapes.get_mut(issue.shape), issue.path) else {
            continue;
        };
        if j >= s.paths.len() {
            continue;
        }
        match issue.kind {
            Kind::AlmostClosed => {
                s.text = None;
                if let Some(c) = s.curves.get_mut(j) {
                    if c.nodes.len() > 2 && issue.size < 0.01 {
                        c.nodes.pop();
                    }
                    c.closed = true;
                    s.paths[j] = c.flatten();
                } else {
                    let first = s.paths[j][0];
                    s.paths[j].push(first);
                }
            }
            Kind::Heavy => {
                s.text = None;
                s.curves.clear();
                use geo::Simplify;
                let thin = LineString::from(s.paths[j].clone()).simplify(0.02);
                if thin.0.len() > 3 {
                    s.paths[j] = thin.0.into_iter().map(|c| [c.x, c.y]).collect();
                }
            }
            Kind::Small | Kind::Repeated => {
                if gone.contains(&(issue.shape, j)) {
                    continue;
                }
                gone.push((issue.shape, j));
            }
            _ => continue,
        }
        done += 1;
    }
    // Do fim para o começo, para os números dos que faltam continuarem valendo.
    gone.sort_unstable();
    for (i, j) in gone.into_iter().rev() {
        let s = &mut shapes[i];
        s.text = None;
        s.paths.remove(j);
        if j < s.curves.len() {
            s.curves.remove(j);
        }
    }
    shapes.retain(|s| !s.paths.is_empty());
    done
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::INK;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Path {
        Bounds::between([x, y], [x + w, y + h]).rect()
    }
    fn doc(list: Vec<Vec<Path>>) -> Doc {
        Doc {
            size: [200.; 2],
            shapes: (list.into_iter())
                .map(|p| Shape::new("Peça", p, INK))
                .collect(),
            ..Doc::default()
        }
    }
    fn kinds(d: &Doc) -> Vec<Kind> {
        check(d, Limits::default()).iter().map(|i| i.kind).collect()
    }

    #[test]
    fn a_clean_sheet_has_nothing_to_say() {
        let ring = vec![rect(10., 10., 60., 60.), rect(25., 25., 20., 20.)];
        let mut d = doc(vec![ring, vec![rect(100., 10., 40., 40.)]]);
        assert_eq!(kinds(&d), []);
        // Um triângulo agudo não é uma parte fina.
        d.shapes.push(Shape::new(
            "Ponta",
            vec![vec![[10., 150.], [60., 140.], [60., 160.], [10., 150.]]],
            INK,
        ));
        assert_eq!(kinds(&d), []);
        // O que só é impresso não interessa à lâmina.
        let mut print = Shape::new("Foto", vec![rect(150., 150., 90., 90.)], INK);
        print.action = Action::Print;
        d.shapes.push(print);
        assert_eq!(kinds(&d), []);
    }
    #[test]
    fn each_problem_is_named() {
        use Kind::*;
        assert_eq!(
            kinds(&doc(vec![vec![rect(180., 10., 40., 40.)]])),
            [Outside]
        );
        // Ao lado da folha, um aviso só, mesmo com defeito de corte.
        assert_eq!(kinds(&doc(vec![vec![rect(400., 10., 2., 2.)]])), [Beside]);
        assert_eq!(kinds(&doc(vec![vec![rect(10., 10., 2., 2.)]])), [Small]);
        assert_eq!(kinds(&doc(vec![vec![rect(10., 10., 60., 0.6)]])), [Thin]);
        // Haltere: duas bolas ligadas por um fio de 0,5 mm.
        let bar = vec![
            [10., 10.],
            [30., 10.],
            [30., 19.75],
            [60., 19.75],
            [60., 10.],
            [80., 10.],
            [80., 30.],
            [60., 30.],
            [60., 20.25],
            [30., 20.25],
            [30., 30.],
            [10., 30.],
            [10., 10.],
        ];
        assert_eq!(kinds(&doc(vec![vec![bar]])), [Thin]);
        let open = vec![[10., 10.], [60., 10.], [60., 60.], [10., 60.], [10., 10.4]];
        assert_eq!(kinds(&doc(vec![vec![open]])), [AlmostClosed]);
        assert_eq!(
            kinds(&doc(vec![vec![vec![[10., 10.], [90., 90.]]]])),
            [Open]
        );
        let bow = vec![[10., 10.], [60., 60.], [60., 10.], [10., 60.], [10., 10.]];
        assert_eq!(kinds(&doc(vec![vec![bow]])), [Crossing]);
        let twice = vec![vec![rect(10., 10., 30., 30.)]; 2];
        assert_eq!(kinds(&doc(twice)), [Repeated]);
        let over = vec![
            vec![rect(10., 10., 30., 30.)],
            vec![rect(25., 25., 30., 30.)],
        ];
        assert_eq!(kinds(&doc(over)), [Overlap]);
        let dense: Path = (0..=4000)
            .map(|i| {
                let a = f64::from(i % 4000) / 4000. * std::f64::consts::TAU;
                [80. + 20. * a.cos(), 80. + 20. * a.sin()]
            })
            .collect();
        assert_eq!(kinds(&doc(vec![vec![dense]])), [Heavy]);
        let mut d = doc(vec![vec![rect(12., 12., 60., 60.)]]);
        d.marks = true;
        assert!(kinds(&d).contains(&OnMark));
    }
    #[test]
    fn fixing_leaves_a_sheet_that_passes() {
        let open = vec![[10., 10.], [60., 10.], [60., 60.], [10., 60.], [10., 10.4]];
        let mut d = doc(vec![
            vec![rect(100., 10., 30., 30.), rect(105., 15., 1., 1.)],
            vec![rect(100., 10., 30., 30.)],
            vec![open],
            vec![rect(150., 150., 2., 1.)],
        ]);
        let found = check(&d, Limits::default());
        assert_eq!(fix(&mut d.shapes, &found), 4);
        assert_eq!(kinds(&d), []);
        assert_eq!(d.shapes.len(), 2);
        assert!(d.validate().is_ok());
    }
    #[test]
    fn a_heavy_sheet_is_checked_in_a_moment() {
        let list = (0..900)
            .map(|i| {
                let (x, y) = (f64::from(i % 30) * 6.5 + 1., f64::from(i / 30) * 6.5 + 1.);
                vec![crate::model::radial(
                    Bounds::between([x, y], [x + 5., y + 5.]),
                    120,
                    false,
                )]
            })
            .collect();
        let start = std::time::Instant::now();
        assert_eq!(kinds(&doc(list)), []);
        assert!(start.elapsed().as_secs_f64() < 10., "{:?}", start.elapsed());
    }
}
