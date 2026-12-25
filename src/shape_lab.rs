// SPDX-License-Identifier: GPL-3.0-or-later
//! Geradores de formas: prontas, quebra-cabeça, cartão, sombra e peças em linha.
use crate::curves::{Contour, Node};
use crate::model::*;
use anyhow::{Context, Result, ensure};
use geo::{BooleanOps, Buffer, LineString, MultiLineString, MultiPolygon, Polygon};
use std::f64::consts::{PI, TAU};

pub const FLEXI: &[&str] = &[
    "Coração",
    "Seta",
    "Seta dupla",
    "Engrenagem",
    "Cruz",
    "Lua",
    "Anel",
    "Balão de fala",
    "Gota",
    "Flor",
    "Etiqueta",
    "Faixa",
    "Explosão",
    "Espiral",
    "Trapézio",
    "Paralelogramo",
    "Setor",
    "Moldura",
];

fn node(point: Pt, incoming: Option<Pt>, outgoing: Option<Pt>) -> Node {
    Node {
        point,
        incoming,
        outgoing,
    }
}
fn corners(points: Vec<Pt>) -> Contour {
    Contour {
        nodes: points.into_iter().map(Node::corner).collect(),
        closed: true,
    }
}
/// Arco por Béziers de até 45°, do ângulo `from` ao `to`, em radianos.
fn arc_nodes(center: Pt, r: Pt, from: f64, to: f64) -> Vec<Node> {
    let parts = ((to - from).abs() / (PI / 4.)).ceil().max(1.) as usize;
    let step = (to - from) / parts as f64;
    let k = 4. / 3. * (step / 4.).tan();
    (0..=parts)
        .map(|i| {
            let (s, c) = (from + step * i as f64).sin_cos();
            let p = [center[0] + r[0] * c, center[1] + r[1] * s];
            let d = [-r[0] * s * k, r[1] * c * k];
            node(
                p,
                (i > 0).then_some([p[0] - d[0], p[1] - d[1]]),
                (i < parts).then_some([p[0] + d[0], p[1] + d[1]]),
            )
        })
        .collect()
}
pub(crate) fn circle(center: Pt, r: Pt) -> Contour {
    let mut nodes = arc_nodes(center, r, 0., TAU);
    let last = nodes.pop().unwrap();
    nodes[0].incoming = last.incoming;
    Contour {
        nodes,
        closed: true,
    }
}
/// Forma no quadrado unitário, ajustada ao retângulo. `depth` vai de 0 a 1.
pub fn flexi(kind: usize, frame: Bounds, points: usize, depth: f64, color: Color) -> Result<Shape> {
    let name = FLEXI.get(kind).context("Forma desconhecida")?;
    ensure!(
        frame.size().iter().all(|v| *v > 0.1),
        "Informe largura e altura maiores que zero"
    );
    let d = depth.clamp(0.02, 0.98);
    let n = points.clamp(3, 60);
    let mut curves = match kind {
        0 => {
            let dip = 0.12 + 0.3 * d;
            vec![Contour {
                nodes: vec![
                    node([0.5, dip], Some([0.42, dip - 0.2]), Some([0.58, dip - 0.2])),
                    node([1., 0.3], Some([1., 0.02]), Some([1., 0.58])),
                    node([0.5, 1.], Some([0.68, 0.8]), Some([0.32, 0.8])),
                    node([0., 0.3], Some([0., 0.58]), Some([0., 0.02])),
                ],
                closed: true,
            }]
        }
        1 | 2 => {
            let (t, head) = (0.5 - d * 0.45, 0.35);
            let mut p = vec![
                [1. - head, t],
                [1. - head, 0.],
                [1., 0.5],
                [1. - head, 1.],
                [1. - head, 1. - t],
            ];
            if kind == 1 {
                p.extend([[0., 1. - t], [0., t]]);
            } else {
                p.extend([[head, 1. - t], [head, 1.], [0., 0.5], [head, 0.], [head, t]]);
            }
            vec![corners(p)]
        }
        3 | 12 => {
            let inner = 0.5 * (1. - d * if kind == 3 { 0.5 } else { 0.8 });
            let at = |r: f64, a: f64| [0.5 + r * a.cos(), 0.5 + r * a.sin()];
            let mut p = Vec::new();
            for i in 0..n {
                let a = TAU * i as f64 / n as f64 - PI / 2.;
                let s = TAU / n as f64;
                if kind == 3 {
                    p.extend([
                        at(inner, a - s * 0.3),
                        at(0.5, a - s * 0.18),
                        at(0.5, a + s * 0.18),
                        at(inner, a + s * 0.3),
                    ]);
                } else {
                    p.extend([at(0.5, a), at(inner, a + s / 2.)]);
                }
            }
            let mut out = vec![corners(p)];
            if kind == 3 {
                out.push(circle([0.5; 2], [inner * 0.4; 2]));
            }
            out
        }
        4 => {
            let t = 0.5 - d * 0.45;
            let u = 1. - t;
            vec![corners(vec![
                [t, 0.],
                [u, 0.],
                [u, t],
                [1., t],
                [1., u],
                [u, u],
                [u, 1.],
                [t, 1.],
                [t, u],
                [0., u],
                [0., t],
                [t, t],
            ])]
        }
        5 => {
            let mut outer = arc_nodes([0.5; 2], [0.5; 2], PI / 2., PI * 1.5);
            let inner = arc_nodes([0.5; 2], [0.5 * (1. - d); 2], PI * 1.5, PI / 2.);
            outer.last_mut().unwrap().outgoing = inner[0].outgoing;
            outer[0].incoming = inner.last().unwrap().incoming;
            outer.extend(inner[1..inner.len() - 1].iter().copied());
            vec![Contour {
                nodes: outer,
                closed: true,
            }]
        }
        6 => vec![
            circle([0.5; 2], [0.5; 2]),
            circle([0.5; 2], [0.5 * (1. - d); 2]),
        ],
        7 => {
            let r = 0.15 * d.max(0.1) * 2.;
            let base = 0.76;
            let mut nodes = Vec::new();
            for (c, from) in [([1. - r, r], -PI / 2.), ([1. - r, base - r], 0.)] {
                nodes.extend(arc_nodes(c, [r; 2], from, from + PI / 2.));
            }
            nodes.extend([[0.45, base], [0.2, 1.], [0.27, base]].map(Node::corner));
            for (c, from) in [([r, base - r], PI / 2.), ([r, r], PI)] {
                nodes.extend(arc_nodes(c, [r; 2], from, from + PI / 2.));
            }
            vec![Contour {
                nodes,
                closed: true,
            }]
        }
        8 => {
            let w = 0.25 + 0.25 * d;
            vec![Contour {
                nodes: vec![
                    node([0.5, 0.], None, None),
                    node(
                        [0.5 + w, 0.66],
                        Some([0.5 + w, 0.45]),
                        Some([0.5 + w, 0.88]),
                    ),
                    node(
                        [0.5, 1.],
                        Some([0.5 + w * 0.6, 1.]),
                        Some([0.5 - w * 0.6, 1.]),
                    ),
                    node(
                        [0.5 - w, 0.66],
                        Some([0.5 - w, 0.88]),
                        Some([0.5 - w, 0.45]),
                    ),
                ],
                closed: true,
            }]
        }
        9 => {
            let at = |r: f64, a: f64| [0.5 + r * a.cos(), 0.5 + r * a.sin()];
            let (inner, s) = (0.5 * (1. - d * 0.7), TAU / n as f64);
            let nodes = (0..n)
                .flat_map(|i| {
                    let a = s * i as f64 - PI / 2.;
                    let out = inner + (0.5 - inner) * 1.33;
                    // Uma pétala entre dois vales, com as alças para fora.
                    [node(
                        at(inner, a - s / 2.),
                        Some(at(out, a - s / 2. - s * 0.12)),
                        Some(at(out, a - s / 2. + s * 0.12)),
                    )]
                })
                .collect();
            vec![Contour {
                nodes,
                closed: true,
            }]
        }
        10 => vec![
            corners(vec![
                [0.25 * d + 0.05, 0.],
                [1., 0.],
                [1., 1.],
                [0.25 * d + 0.05, 1.],
                [0., 0.5],
            ]),
            circle([0.25 * d + 0.08, 0.5], [0.05, 0.05]),
        ],
        11 => {
            let e = 0.25 * d;
            vec![corners(vec![
                [0., 0.],
                [1., 0.],
                [1. - e, 0.5],
                [1., 1.],
                [0., 1.],
                [e, 0.5],
            ])]
        }
        13 => {
            let turns = n as f64 / 3.;
            let steps = (turns * 48.).ceil() as usize;
            let path: Path = (0..=steps)
                .map(|i| {
                    let t = i as f64 / steps as f64;
                    let (s, c) = (t * turns * TAU).sin_cos();
                    [0.5 + 0.5 * t * c, 0.5 + 0.5 * t * s]
                })
                .collect();
            vec![Contour::from_path(&path)]
        }
        14 => {
            let e = 0.45 * d;
            vec![corners(vec![[e, 0.], [1. - e, 0.], [1., 1.], [0., 1.]])]
        }
        15 => {
            let e = 0.6 * d;
            vec![corners(vec![[e, 0.], [1., 0.], [1. - e, 1.], [0., 1.]])]
        }
        16 => {
            let mut nodes = arc_nodes([0.5; 2], [0.5; 2], -PI / 2., -PI / 2. + TAU * d);
            nodes.push(Node::corner([0.5; 2]));
            vec![Contour {
                nodes,
                closed: true,
            }]
        }
        _ => {
            let e = 0.45 * d;
            vec![
                corners(vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]]),
                corners(vec![[e, e], [1. - e, e], [1. - e, 1. - e], [e, 1. - e]]),
            ]
        }
    };
    // Ajusta o contorno real ao retângulo pedido.
    let real = bounds([&Shape::from_curves("", curves.clone(), color)]).context("Forma vazia")?;
    for c in &mut curves {
        for n in &mut c.nodes {
            n.transform(|p| {
                std::array::from_fn(|i| {
                    frame.min[i] + (p[i] - real.min[i]) * frame.size()[i] / real.size()[i].max(1e-9)
                })
            });
        }
    }
    let mut shape = Shape::from_curves(name, curves, color);
    if kind == 13 {
        shape.fill = false;
    }
    Ok(shape)
}

/// Dente entre dois pontos. `sign` escolhe o lado.
fn tab(a: Pt, b: Pt, sign: f64, size: f64, shift: f64) -> Vec<Node> {
    let l = distance(a, b).max(1e-9);
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let v = [-u[1] * sign, u[0] * sign];
    let at = |x: f64, y: f64| -> Pt { std::array::from_fn(|i| a[i] + (u[i] * x + v[i] * y) * l) };
    let c = 0.5 + shift;
    let (neck, head, tall) = (size * 0.45, size * 0.8, size * 1.35);
    vec![
        node(
            at(c - neck, size * 0.12),
            Some(at(c - neck * 0.7, -size * 0.12)),
            Some(at(c - neck * 1.15, size * 0.3)),
        ),
        node(
            at(c - head, size * 0.78),
            Some(at(c - head, size * 0.5)),
            Some(at(c - head, tall)),
        ),
        node(
            at(c, tall),
            Some(at(c - head * 0.55, tall)),
            Some(at(c + head * 0.55, tall)),
        ),
        node(
            at(c + head, size * 0.78),
            Some(at(c + head, tall)),
            Some(at(c + head, size * 0.5)),
        ),
        node(
            at(c + neck, size * 0.12),
            Some(at(c + neck * 1.15, size * 0.3)),
            Some(at(c + neck * 0.7, -size * 0.12)),
        ),
    ]
}
/// Linhas internas e borda. Cada divisa é cortada uma vez.
pub fn puzzle(
    target: &Shape,
    cols: usize,
    rows: usize,
    size: f64,
    seed: u64,
) -> Result<Vec<Shape>> {
    ensure!(
        (1..=60).contains(&cols) && (1..=60).contains(&rows) && cols * rows > 1,
        "Use de 2 a 3.600 peças"
    );
    ensure!((0.08..=0.3).contains(&size), "Encaixe fora do intervalo");
    ensure!(
        target.paths.iter().all(closed),
        "Selecione uma imagem ou forma fechada"
    );
    let b = target.bbox();
    let cell = [b.size()[0] / cols as f64, b.size()[1] / rows as f64];
    ensure!(
        cell.iter().all(|v| *v >= 5.),
        "As peças ficam menores que 5 mm"
    );
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut lines = Vec::new();
    for axis in 0..2 {
        let (across, along) = ([cols, rows][axis], [cols, rows][1 - axis]);
        for i in 1..across {
            let at = |j: usize| -> Pt {
                let mut p = b.min;
                p[axis] += cell[axis] * i as f64;
                p[1 - axis] += cell[1 - axis] * j as f64;
                p
            };
            let mut nodes = vec![Node::corner(at(0))];
            for j in 0..along {
                let sign = if random() < 0.5 { 1. } else { -1. };
                // O dente cabe na menor dimensão da peça vizinha.
                let fit = (cell[axis] / cell[1 - axis]).min(1.);
                nodes.extend(tab(
                    at(j),
                    at(j + 1),
                    sign,
                    size * fit,
                    (random() - 0.5) * 0.12,
                ));
                nodes.push(Node::corner(at(j + 1)));
            }
            lines.push(Contour {
                nodes,
                closed: false,
            });
        }
    }
    let frame = target.paths.len() == 1
        && target.paths[0].len() == 5
        && target.paths[0].iter().all(|p| {
            (0..2).all(|i| (p[i] - b.min[i]).abs() < 1e-6 || (p[i] - b.max[i]).abs() < 1e-6)
        });
    let mut inner = Shape::from_curves("Quebra-cabeça", lines, INK);
    inner.fill = false;
    if !frame {
        let lines = MultiLineString(inner.paths.iter().cloned().map(LineString::from).collect());
        inner.curves.clear();
        inner.paths = target
            .polygons()
            .clip(&lines, false)
            .into_iter()
            .map(|l| l.0.iter().map(|c| [c.x, c.y]).collect())
            .filter(|p: &Path| p.len() > 1)
            .collect();
        ensure!(!inner.paths.is_empty(), "As divisões não atingem a forma");
    }
    let mut edge = target.clone();
    edge.raster = None;
    edge.image_field = None;
    edge.text = None;
    edge.fill = false;
    edge.color = INK;
    edge.name = "Borda do quebra-cabeça".into();
    for s in [&mut inner, &mut edge] {
        s.action = Action::Cut;
        s.no_print = true;
        s.layer = target.layer;
        s.group = 0;
        s.subgroups.clear();
    }
    Ok(vec![inner, edge])
}

#[derive(Clone, Debug, PartialEq)]
pub struct PopUp {
    /// Distância entre a figura e o fundo do cartão aberto a 90°.
    pub depth: f64,
    pub strips: usize,
    pub strip_width: f64,
    /// Altura do corte da base acima do ponto mais baixo.
    pub sink: f64,
    /// Zero usa a ação Vincar. Outro valor perfura com esse traço, em mm.
    pub perforation: f64,
    pub card: Option<Pt>,
}
impl Default for PopUp {
    fn default() -> Self {
        Self {
            depth: 20.,
            strips: 2,
            strip_width: 6.,
            sink: 2.,
            perforation: 2.,
            card: None,
        }
    }
}
fn perforate(line: &Path, dash: f64) -> Vec<Path> {
    let l = distance(line[0], line[1]);
    let count = ((l + dash) / (2. * dash)).floor().max(1.) as usize;
    let gap = if count > 1 {
        (l - dash * count as f64) / (count - 1) as f64
    } else {
        0.
    };
    let at =
        |t: f64| std::array::from_fn(|i| line[0][i] + (line[1][i] - line[0][i]) * t / l.max(1e-9));
    (0..count)
        .map(|i| {
            let start = (dash + gap) * i as f64;
            vec![at(start), at((start + dash).min(l))]
        })
        .collect()
}
/// Figura em pé, paralela ao fundo, presa por tiras de mesmo comprimento que a profundidade.
pub fn pop_up(input: &[Shape], o: &PopUp) -> Result<Vec<Shape>> {
    ensure!(!input.is_empty(), "Selecione uma forma fechada");
    ensure!(
        input
            .iter()
            .all(|s| s.raster.is_none() && s.paths.iter().all(closed)),
        "Selecione formas vetoriais fechadas"
    );
    ensure!(
        o.depth >= 2. && o.strip_width >= 1. && (1..=20).contains(&o.strips),
        "Medidas do cartão inválidas"
    );
    let mut art = MultiPolygon(vec![]);
    for s in input {
        art = art.union(&s.polygons());
    }
    let b = bounds(input).context("Forma vazia")?;
    let [w, h] = b.size();
    ensure!(
        o.sink >= 0. && o.sink < h * 0.5,
        "O corte da base passa da metade da forma"
    );
    let base = b.max[1] - o.sink.max(0.01);
    let keep = Polygon::new(
        LineString::from(
            Bounds::between([b.min[0] - 1., b.min[1] - 1.], [b.max[0] + 1., base]).rect(),
        ),
        vec![],
    );
    let art = art.intersection(&keep);
    ensure!(
        w > o.strip_width * o.strips as f64,
        "As tiras não cabem na largura da forma"
    );
    // Contornos externos: a figura precisa ficar presa em uma peça só.
    ensure!(
        art.0.len() == 1,
        "Una a figura em uma só peça antes de criar o cartão"
    );
    let mut folds: Vec<Path> = Vec::new();
    let mut union = art.clone();
    let mut back = Vec::new();
    for i in 0..o.strips {
        let c = b.min[0] + w * (i as f64 + 0.5) / o.strips as f64;
        let (x1, x2) = (c - o.strip_width / 2., c + o.strip_width / 2.);
        // A dobra fica no ponto mais baixo do topo dentro da tira.
        let mut fold = f64::MIN;
        for k in 0..=24 {
            let x = x1 + (x2 - x1) * k as f64 / 24.;
            let ray = MultiLineString(vec![LineString::from(vec![[x, b.min[1] - 1.], [x, base]])]);
            let top = art
                .clip(&ray, false)
                .into_iter()
                .flat_map(|l| l.0)
                .map(|p| p.y)
                .fold(f64::MAX, f64::min);
            ensure!(
                top < f64::MAX,
                "Uma tira ficou fora da figura. Mude a quantidade ou a largura."
            );
            fold = fold.max(top);
        }
        ensure!(
            fold < base - 3.,
            "A figura é baixa demais no ponto de uma tira"
        );
        let strip = Bounds::between([x1, fold - o.depth], [x2, fold]);
        union = union.union(&Polygon::new(LineString::from(strip.rect()), vec![]));
        folds.push(vec![[x1, fold], [x2, fold]]);
        back.push((x1, x2, fold - o.depth));
        folds.push(vec![[x1, fold - o.depth], [x2, fold - o.depth]]);
    }
    let mut cuts: Vec<Path> = Vec::new();
    for ring in rings(&union) {
        let mut current: Path = Vec::new();
        let mut parts: Vec<Path> = Vec::new();
        for e in ring.windows(2) {
            let flat = (e[0][1] - e[1][1]).abs() < 1e-6;
            let on_base = flat && (e[0][1] - base).abs() < 1e-6;
            let on_back = flat
                && back.iter().any(|&(x1, x2, y)| {
                    (e[0][1] - y).abs() < 1e-6
                        && e[0][0].min(e[1][0]) >= x1 - 1e-6
                        && e[0][0].max(e[1][0]) <= x2 + 1e-6
                });
            if on_base || on_back {
                if on_base {
                    folds.push(vec![e[0], e[1]]);
                }
                if current.len() > 1 {
                    parts.push(std::mem::take(&mut current));
                }
                current.clear();
            } else {
                if current.is_empty() {
                    current.push(e[0]);
                }
                current.push(e[1]);
            }
        }
        if current.len() > 1 {
            // Une o fim ao começo quando o anel não partiu de uma dobra.
            if let Some(first) = parts.first_mut()
                && distance(*current.last().unwrap(), first[0]) < 1e-9
            {
                current.extend(first.drain(1..));
                *first = current;
            } else {
                parts.push(current);
            }
        }
        cuts.extend(parts);
    }
    ensure!(
        folds.iter().any(|f| (f[0][1] - base).abs() < 1e-6),
        "A base da figura não toca o cartão"
    );
    // Com o cartão a 90°, a dobra central fica atrás da base pela profundidade.
    let center = base - o.depth;
    let card = o.card.map(|[cw, ch]| {
        let x = b.center()[0] - cw / 2.;
        Bounds::between([x, center - ch], [x + cw, center + ch])
    });
    if let Some(c) = card {
        let u = bounds(&[piece_of(&union)]).context("Forma vazia")?;
        ensure!(
            c.min[0] < u.min[0]
                && c.max[0] > u.max[0]
                && c.min[1] < u.min[1]
                && c.max[1] > u.max[1],
            "A figura não cabe no cartão. Aumente o cartão."
        );
    }
    let (lo, hi) = card.map_or((b.min[0] - 10., b.max[0] + 10.), |c| (c.min[0], c.max[0]));
    let line = MultiLineString(vec![LineString::from(vec![[lo, center], [hi, center]])]);
    folds.extend(
        union
            .clip(&line, true)
            .into_iter()
            .map(|l| l.0.iter().map(|p| [p.x, p.y]).collect::<Path>())
            .filter(|p| p.len() > 1 && distance(p[0], *p.last().unwrap()) > 0.2),
    );
    let mut fold = Shape::new(
        "Dobras do pop-up",
        if o.perforation > 0. {
            folds
                .iter()
                .flat_map(|f| perforate(&vec![f[0], *f.last().unwrap()], o.perforation))
                .collect()
        } else {
            folds
        },
        [192, 54, 82],
    );
    fold.fill = false;
    if o.perforation <= 0. {
        fold.action = Action::Score;
    }
    let mut cut = Shape::new("Cortes do pop-up", cuts, INK);
    cut.fill = false;
    let mut out = vec![fold, cut];
    if let Some(c) = card {
        let mut edge = Shape::new("Cartão", vec![c.rect()], INK);
        edge.fill = false;
        out.push(edge);
    }
    Ok(out)
}
fn piece_of(poly: &MultiPolygon<f64>) -> Shape {
    Shape::new("", rings(poly), INK)
}

/// Cópia escura atrás da peça. `long` estende a sombra até o deslocamento.
pub fn shadow(
    s: &Shape,
    offset: Pt,
    spread: f64,
    long: bool,
    color: Color,
    opacity: u8,
) -> Result<Shape> {
    ensure!(s.paths.iter().all(closed), "Selecione uma forma fechada");
    let mut poly = if s.raster.is_some() {
        MultiPolygon(vec![Polygon::new(
            LineString::from(s.paths[0].clone()),
            vec![],
        )])
    } else {
        s.polygons()
    };
    if spread != 0. {
        poly = poly.buffer(spread);
    }
    let moved = |d: Pt| {
        use geo::Translate;
        poly.translate(d[0], d[1])
    };
    let result = if long {
        let steps = (offset[0].hypot(offset[1]) / 0.5).ceil().clamp(1., 200.) as usize;
        let all: Vec<_> = (0..=steps)
            .flat_map(|i| moved(offset.map(|v| v * i as f64 / steps as f64)).0)
            .collect();
        geo::unary_union(&all)
    } else {
        moved(offset)
    };
    let mut out = piece_of(&result);
    ensure!(!out.paths.is_empty(), "A sombra ficou vazia");
    out.name = "Sombra".into();
    out.color = color;
    out.fill = true;
    out.action = Action::Print;
    out.layer = s.layer;
    out.appearance.opacity = opacity.min(100);
    Ok(out)
}

fn along(guide: &Path, pos: f64) -> (Pt, f64) {
    let mut left = pos;
    for e in guide.windows(2) {
        let l = distance(e[0], e[1]);
        if left <= l || std::ptr::eq(&e[1], guide.last().unwrap()) {
            let t = left / l.max(1e-9);
            return (
                std::array::from_fn(|i| e[0][i] + (e[1][i] - e[0][i]) * t),
                (e[1][1] - e[0][1]).atan2(e[1][0] - e[0][0]).to_degrees(),
            );
        }
        left -= l;
    }
    (*guide.last().unwrap(), 0.)
}
/// Distribui cópias ao longo da guia. Retorna um conjunto por posição.
pub fn on_path(
    items: &[Shape],
    guide: &Path,
    count: usize,
    turn: bool,
    shift: f64,
) -> Result<Vec<Vec<Shape>>> {
    ensure!((1..=500).contains(&count), "Use de 1 a 500 cópias");
    let total: f64 = guide.windows(2).map(|e| distance(e[0], e[1])).sum();
    ensure!(total > 0.1, "O caminho não tem comprimento");
    let center = bounds(items).context("Selecione um objeto")?.center();
    let step = if closed(guide) {
        total / count as f64
    } else {
        total / (count.max(2) - 1) as f64
    };
    Ok((0..count)
        .map(|i| {
            let (p, angle) = along(guide, step * i as f64);
            let normal = (angle - 90.).to_radians();
            let p = [p[0] + shift * normal.cos(), p[1] + shift * normal.sin()];
            items
                .iter()
                .cloned()
                .map(|mut s| {
                    if turn {
                        s.rotate(center, angle);
                    }
                    s.translate([p[0] - center[0], p[1] - center[1]]);
                    s
                })
                .collect()
        })
        .collect())
}

pub fn shear(s: &mut Shape, center: Pt, degrees: Pt) {
    let [x, y] = degrees.map(|d| d.clamp(-80., 80.).to_radians().tan());
    s.transform(|p| [p[0] + x * (p[1] - center[1]), p[1] + y * (p[0] - center[0])]);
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

    #[test]
    fn flexible_shapes_fill_the_requested_frame() -> Result<()> {
        let frame = Bounds::between([10., 20.], [60., 90.]);
        for (kind, name) in FLEXI.iter().enumerate() {
            for (points, depth) in [(3, 0.1), (8, 0.5), (24, 0.95)] {
                let s = flexi(kind, frame, points, depth, INK)?;
                let b = s.bbox();
                for i in 0..2 {
                    assert!((b.min[i] - frame.min[i]).abs() < 0.05, "{name}");
                    assert!((b.max[i] - frame.max[i]).abs() < 0.05, "{name}");
                }
                assert!(s.curves.iter().all(Contour::valid));
                if kind != 13 {
                    assert!(s.polygons().unsigned_area() > 50., "{name}");
                }
            }
        }
        assert!(flexi(99, frame, 5, 0.5, INK).is_err());
        Ok(())
    }

    #[test]
    fn puzzle_cuts_each_edge_once_and_keeps_area() -> Result<()> {
        let target = rect(5., 5., 120., 90.);
        for seed in 0..12 {
            let parts = puzzle(&target, 4, 3, 0.2, seed)?;
            assert_eq!(parts[0].paths.len(), 3 + 2);
            // As linhas dividem a folha em 12 peças, sem sobras.
            let lines = MultiLineString(
                parts[0]
                    .paths
                    .iter()
                    .cloned()
                    .map(LineString::from)
                    .collect(),
            );
            let cut = lines.buffer(0.005);
            let mut pieces = target.polygons().difference(&cut);
            // Descarta poeira numérica do próprio teste.
            pieces.0.retain(|p| p.unsigned_area() > 1e-6);
            assert_eq!(pieces.0.len(), 12, "semente {seed}");
            for p in &pieces {
                assert!((400. ..1500.).contains(&p.unsigned_area()));
            }
        }
        let round = Shape::new(
            "C",
            vec![radial(Bounds::between([0.; 2], [100.; 2]), 90, false)],
            INK,
        );
        let clipped = puzzle(&round, 5, 5, 0.2, 1)?;
        assert!(
            clipped[0]
                .paths
                .iter()
                .flatten()
                .all(|p| distance(*p, [50.; 2]) < 50.1)
        );
        assert!(puzzle(&target, 60, 60, 0.2, 1).is_err());
        Ok(())
    }

    #[test]
    fn pop_up_folds_flat_and_stands_at_the_chosen_depth() -> Result<()> {
        let o = PopUp {
            depth: 15.,
            strips: 2,
            strip_width: 6.,
            sink: 0.,
            perforation: 0.,
            card: Some([100., 70.]),
        };
        let parts = pop_up(&[rect(0., 0., 60., 40.)], &o)?;
        let folds = &parts[0].paths;
        assert_eq!(parts[0].action, Action::Score);
        let level = |y: f64| folds.iter().filter(|f| (f[0][1] - y).abs() < 0.02).count();
        // Base, frente e fundo das tiras, e a dobra central fora da figura.
        assert_eq!(level(40.), 1);
        assert_eq!(level(0.), 2);
        assert_eq!(level(-15.), 2);
        assert_eq!(level(25.), 2);
        // Tiras e chão entre dobra e base têm o mesmo comprimento: fecha plano.
        let center = 40. - o.depth - 0.01;
        assert!((parts[2].bbox().center()[1] - center).abs() < 1e-6);
        // Nenhum corte passa sobre as dobras que seguram a peça.
        for path in &parts[1].paths {
            for e in path.windows(2) {
                let flat = (e[0][1] - e[1][1]).abs() < 1e-9;
                assert!(
                    !(flat && ((e[0][1] - 39.99).abs() < 1e-3 || (e[0][1] + 15.).abs() < 1e-3))
                );
            }
        }
        let dashed = pop_up(
            &[rect(0., 0., 60., 40.)],
            &PopUp {
                perforation: 2.,
                ..o.clone()
            },
        )?;
        assert_eq!(dashed[0].action, Action::Cut);
        assert!(
            dashed[0]
                .paths
                .iter()
                .all(|p| distance(p[0], p[1]) <= 2.0001)
        );
        assert!(pop_up(&[rect(0., 0., 200., 40.)], &o).is_err());
        assert!(pop_up(&[rect(0., 0., 20., 20.), rect(40., 0., 20., 20.)], &o).is_err());
        Ok(())
    }

    #[test]
    fn shadow_path_copies_and_shear_measure_right() -> Result<()> {
        let s = rect(0., 0., 20., 10.);
        let flat = shadow(&s, [5., 3.], 0., false, [0; 3], 40)?;
        assert_eq!(flat.bbox().min, [5., 3.]);
        let long = shadow(&s, [10., 0.], 0., true, [0; 3], 40)?;
        assert!((long.polygons().unsigned_area() - 300.).abs() < 0.01);
        let sets = on_path(
            std::slice::from_ref(&s),
            &vec![[0., 0.], [100., 0.], [100., 100.]],
            3,
            true,
            0.,
        )?;
        let centers: Vec<_> = sets.iter().map(|v| v[0].bbox().center()).collect();
        assert!(distance(centers[0], [0., 0.]) < 1e-6);
        assert!(distance(centers[1], [100., 0.]) < 1e-6);
        assert!(distance(centers[2], [100., 100.]) < 1e-6);
        assert!((sets[2][0].bbox().size()[0] - 10.).abs() < 1e-6);
        let ring = radial(Bounds::between([0.; 2], [50.; 2]), 60, false);
        assert_eq!(
            on_path(std::slice::from_ref(&s), &ring, 6, false, 0.)?.len(),
            6
        );
        let mut skew = s.clone();
        shear(&mut skew, s.bbox().center(), [45., 0.]);
        assert!((skew.bbox().size()[0] - 30.).abs() < 1e-6);
        assert!((skew.polygons().unsigned_area() - 200.).abs() < 1e-6);
        Ok(())
    }
}
