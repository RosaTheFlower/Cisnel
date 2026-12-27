// SPDX-License-Identifier: GPL-3.0-or-later
//! Formas prontas com medidas que continuam editáveis depois de desenhar: pontas da estrela,
//! lados do polígono, dentes da engrenagem. A forma guarda o que é e o quadro em que está.
use crate::canvas::{arc, rounded};
use crate::curves::{Contour, Node};
use crate::model::{Bounds, Pt, Shape, distance};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Um valor que a pessoa muda.
pub(crate) struct Knob {
    pub name: &'static str,
    pub low: f64,
    pub high: f64,
    pub start: f64,
    pub unit: &'static str,
    pub decimals: usize,
}
const fn knob(name: &'static str, low: f64, high: f64, start: f64, unit: &'static str) -> Knob {
    Knob {
        name,
        low,
        high,
        start,
        unit,
        decimals: 0,
    }
}
const ROUND: Knob = knob("Arredondar pontas", 0., 100., 0., "%");
type Make = fn(&[f64; 3], Pt) -> Vec<Contour>;
pub(crate) struct Kind {
    pub name: &'static str,
    pub knobs: &'static [Knob],
    make: Make,
}
const fn kind(name: &'static str, knobs: &'static [Knob], make: Make) -> Kind {
    Kind { name, knobs, make }
}
/// O projeto guarda a posição nesta lista: uma forma nova entra sempre no fim.
pub(crate) const KINDS: [Kind; 31] = [
    kind(
        "Estrela",
        &[
            knob("Pontas", 3., 60., 5., ""),
            knob("Profundidade", 2., 95., 52., "%"),
            ROUND,
        ],
        |v, s| {
            let n = count(v[0], 3) * 2;
            let ring = |i: usize| if i % 2 == 1 { 1. - v[1] / 100. } else { 1. };
            vec![soften(&around(n, s, ring), v[2] / 100.)]
        },
    ),
    kind(
        "Polígono",
        &[knob("Lados", 3., 60., 6., ""), ROUND],
        |v, s| vec![soften(&around(count(v[0], 3), s, |_| 1.), v[1] / 100.)],
    ),
    kind(
        "Retângulo arredondado",
        &[Knob {
            decimals: 2,
            ..knob("Raio dos cantos", 0.01, 500., 5., "mm")
        }],
        |v, s| vec![rounded(Bounds::between([0.; 2], s), v[0])],
    ),
    kind(
        "Triângulo",
        &[knob("Posição da ponta", 0., 100., 50., "%"), ROUND],
        |v, s| scaled(&[[v[0] / 100., 0.], [1., 1.], [0., 1.]], s, v[1]),
    ),
    kind("Losango", &[ROUND], |v, s| {
        scaled(&[[0.5, 0.], [1., 0.5], [0.5, 1.], [0., 0.5]], s, v[0])
    }),
    kind(
        "Trapézio",
        &[knob("Recuo de cima", 0., 49., 22., "%"), ROUND],
        |v, s| {
            let a = v[0] / 100.;
            scaled(&[[a, 0.], [1. - a, 0.], [1., 1.], [0., 1.]], s, v[1])
        },
    ),
    kind(
        "Paralelogramo",
        &[knob("Inclinação", 0., 90., 25., "%"), ROUND],
        |v, s| {
            let a = v[0] / 100.;
            scaled(&[[a, 0.], [1., 0.], [1. - a, 1.], [0., 1.]], s, v[1])
        },
    ),
    kind(
        "Coração",
        &[knob("Profundidade", 5., 45., 24., "%")],
        |v, s| {
            let d = v[0] / 100.;
            // Largura cheia aos 28% da altura; o vinco de cima desce com a profundidade.
            vec![loops(
                &[
                    ([0.5, d], Some([0.5, d * 0.3]), Some([0.5, d * 0.3])),
                    ([0.26, 0.], Some([0.4, 0.]), Some([0.12, 0.])),
                    ([0., 0.3], Some([0., 0.13]), Some([0., 0.58])),
                    ([0.5, 1.], Some([0.34, 0.82]), Some([0.66, 0.82])),
                    ([1., 0.3], Some([1., 0.58]), Some([1., 0.13])),
                    ([0.74, 0.], Some([0.88, 0.]), Some([0.6, 0.])),
                ],
                s,
            )]
        },
    ),
    kind("Gota", &[knob("Bojo", 40., 90., 64., "%")], |v, s| {
        let y = v[0] / 100.;
        let k = 0.5522847498;
        vec![loops(
            &[
                ([0.5, 0.], Some([0.42, y * 0.3]), Some([0.58, y * 0.3])),
                ([1., y], Some([1., y * 0.62]), Some([1., y + (1. - y) * k])),
                (
                    [0.5, 1.],
                    Some([0.5 + 0.5 * k, 1.]),
                    Some([0.5 - 0.5 * k, 1.]),
                ),
                ([0., y], Some([0., y + (1. - y) * k]), Some([0., y * 0.62])),
            ],
            s,
        )]
    }),
    kind(
        "Flor",
        &[
            knob("Pétalas", 3., 40., 6., ""),
            knob("Profundidade", 5., 90., 38., "%"),
        ],
        |v, s| vec![petals(count(v[0], 3), v[1] / 100., s)],
    ),
    kind(
        "Selo ondulado",
        &[
            knob("Ondas", 6., 80., 20., ""),
            knob("Altura das ondas", 1., 40., 8., "%"),
        ],
        |v, s| vec![waves(count(v[0], 6), v[1] / 100., s)],
    ),
    kind(
        "Engrenagem",
        &[
            knob("Dentes", 4., 60., 12., ""),
            knob("Altura dos dentes", 3., 60., 18., "%"),
            knob("Furo", 0., 80., 30., "%"),
        ],
        |v, s| {
            let n = count(v[0], 4);
            let low = 1. - v[1] / 100.;
            let teeth: Vec<Pt> = (0..n)
                .flat_map(|i| {
                    // Base mais larga que o topo, para o dente não ficar frágil no papel.
                    [(-0.29, low), (-0.17, 1.), (0.17, 1.), (0.29, low)]
                        .map(|(d, r)| polar(TAU * (i as f64 + d) / n as f64, r, s))
                })
                .collect();
            let mut out = vec![soften(&teeth, 0.)];
            out.extend(hole(v[2] / 100., s));
            out
        },
    ),
    kind("Anel", &[knob("Furo", 5., 95., 60., "%")], |v, s| {
        let mut out = vec![arc(Bounds::between([0.; 2], s), -90., 360.)];
        out.extend(hole(v[0] / 100., s));
        out
    }),
    kind(
        "Fatia",
        &[
            knob("Abertura", 5., 355., 90., "°"),
            knob("Início", 0., 360., 0., "°"),
        ],
        |v, s| {
            let mut c = arc(Bounds::between([0.; 2], s), v[1] - 90., v[0]);
            c.nodes.push(Node::corner(s.map(|l| l / 2.)));
            c.closed = true;
            vec![c]
        },
    ),
    kind("Meia-lua", &[knob("Fase", 5., 95., 45., "%")], |v, s| {
        // O lado de dentro é uma meia elipse que vai de lua fina a quase cheia.
        let k = 0.5522847498;
        let x = v[0] / 100.;
        let x = 1. - x;
        vec![loops(
            &[
                ([1., 0.], Some([1. - x, 0.]), Some([1. - k, 0.])),
                (
                    [0., 0.5],
                    Some([0., 0.5 - 0.5 * k]),
                    Some([0., 0.5 + 0.5 * k]),
                ),
                ([1., 1.], Some([1. - k, 1.]), Some([1. - x, 1.])),
                (
                    [1. - x, 0.5],
                    Some([1. - x, 0.5 + 0.5 * k]),
                    Some([1. - x, 0.5 - 0.5 * k]),
                ),
            ],
            s,
        )]
    }),
    kind(
        "Seta",
        &[
            knob("Tamanho da ponta", 5., 95., 45., "%"),
            knob("Espessura da haste", 5., 100., 46., "%"),
            ROUND,
        ],
        |v, s| {
            let (x, h) = (1. - v[0] / 100., v[1] / 200.);
            let (a, b) = (0.5 - h, 0.5 + h);
            let list = [
                [0., a],
                [x, a],
                [x, 0.],
                [1., 0.5],
                [x, 1.],
                [x, b],
                [0., b],
            ];
            scaled(&list, s, v[2])
        },
    ),
    kind(
        "Seta dupla",
        &[
            knob("Tamanho da ponta", 5., 49., 28., "%"),
            knob("Espessura da haste", 5., 100., 46., "%"),
            ROUND,
        ],
        |v, s| {
            let (x, h) = (v[0] / 100., v[1] / 200.);
            let (a, b, y) = (0.5 - h, 0.5 + h, 1. - x);
            let list = [
                [0., 0.5],
                [x, 0.],
                [x, a],
                [y, a],
                [y, 0.],
                [1., 0.5],
                [y, 1.],
                [y, b],
                [x, b],
                [x, 1.],
            ];
            scaled(&list, s, v[2])
        },
    ),
    kind(
        "Cruz",
        &[knob("Espessura", 5., 95., 34., "%"), ROUND],
        |v, s| {
            let (a, b) = (0.5 - v[0] / 200., 0.5 + v[0] / 200.);
            let list = [
                [a, 0.],
                [b, 0.],
                [b, a],
                [1., a],
                [1., b],
                [b, b],
                [b, 1.],
                [a, 1.],
                [a, b],
                [0., b],
                [0., a],
                [a, a],
            ];
            scaled(&list, s, v[1])
        },
    ),
    kind("Placa", &[knob("Cantos", 2., 49., 18., "%")], |v, s| {
        // Cantos cavados para dentro.
        let r = s[0].min(s[1]) * v[0] / 100.;
        let k = 0.5522847498 * r;
        let [w, h] = s;
        let turn = |at: Pt, incoming: Option<Pt>, outgoing: Option<Pt>| Node {
            point: at,
            incoming,
            outgoing,
            look: 0,
        };
        vec![Contour {
            nodes: vec![
                turn([r, 0.], Some([r, k]), None),
                turn([w - r, 0.], None, Some([w - r, k])),
                turn([w, r], Some([w - k, r]), None),
                turn([w, h - r], None, Some([w - k, h - r])),
                turn([w - r, h], Some([w - r, h - k]), None),
                turn([r, h], None, Some([r, h - k])),
                turn([0., h - r], Some([k, h - r]), None),
                turn([0., r], None, Some([k, r])),
            ],
            closed: true,
        }]
    }),
    kind(
        "Etiqueta",
        &[
            knob("Bico", 5., 80., 28., "%"),
            knob("Furo", 0., 50., 16., "%"),
            ROUND,
        ],
        |v, s| {
            let [w, h] = s;
            let x = w * v[0] / 100.;
            let y = (h * 0.24).min(x * 0.8);
            let list = [[0., y], [x, 0.], [w, 0.], [w, h], [x, h], [0., h - y]];
            let mut out = vec![soften(&list, v[2] / 100.)];
            let r = w.min(h) * v[1] / 200.;
            if r > 1e-6 {
                let c = [(x * 0.62).max(r * 1.5), h / 2.];
                out.push(arc(Bounds::between(c, c).pad(r), -90., 360.));
            }
            out
        },
    ),
    kind(
        "Bandeirola",
        &[knob("Corte de baixo", 0., 80., 26., "%")],
        |v, s| {
            let y = 1. - v[0] / 100.;
            scaled(&[[0., 0.], [1., 0.], [1., 1.], [0.5, y], [0., 1.]], s, 0.)
        },
    ),
    kind(
        "Balão de fala",
        &[
            knob("Posição da ponta", 10., 90., 30., "%"),
            knob("Altura da ponta", 5., 50., 22., "%"),
            knob("Cantos", 0., 100., 60., "%"),
        ],
        |v, s| {
            let [w, h] = s;
            let y = h * (1. - v[1] / 100.);
            let r = (w.min(y) * 0.5 * v[2] / 100.).max(1e-4);
            let mut c = rounded(Bounds::between([0.; 2], [w, y]), r);
            // A ponta entra no lado de baixo, que a forma percorre da direita para a esquerda.
            let wide = (w - 2. * r).min(w * 0.18).max(w * 0.04);
            let mid = (w * v[0] / 100.)
                .clamp((r + wide / 2.).min(w / 2.), (w - r - wide / 2.).max(w / 2.));
            let tip = mid + (w * v[0] / 100. - w / 2.) * 0.25;
            let at = (c.nodes.iter())
                .rposition(|n| distance(n.point, [w - r, y]) < 1e-6)
                .map_or(c.nodes.len(), |i| i + 1);
            let list = [
                [mid + wide / 2., y],
                [tip.clamp(0., w), h],
                [mid - wide / 2., y],
            ];
            c.nodes.splice(at..at, list.map(Node::corner));
            vec![c]
        },
    ),
    kind("Nuvem", &[knob("Gomos", 5., 24., 9., "")], |v, s| {
        vec![puffs(count(v[0], 5), s)]
    }),
    kind("Raio", &[ROUND], |v, s| {
        let list = [
            [0.62, 0.],
            [0.14, 0.56],
            [0.46, 0.56],
            [0.34, 1.],
            [0.88, 0.4],
            [0.55, 0.4],
        ];
        scaled(&list, s, v[0])
    }),
    kind("Semicírculo", &[], |_, [w, h]| {
        let mut c = arc(Bounds::between([0.; 2], [w, h * 2.]), 180., 180.);
        c.closed = true;
        vec![c]
    }),
    kind(
        "Folha",
        &[knob("Curvatura", 10., 100., 62., "%")],
        |v, s| {
            let k = v[0] / 100. * 0.95;
            vec![loops(
                &[
                    ([0., 1.], Some([k, 1.]), Some([0., 1. - k])),
                    ([1., 0.], Some([1. - k, 0.]), Some([1., k])),
                ],
                s,
            )]
        },
    ),
    kind(
        "Janela em arco",
        &[knob("Altura do arco", 5., 95., 50., "%")],
        |v, [w, h]| {
            let y = h * v[0] / 100.;
            let mut c = arc(Bounds::between([0.; 2], [w, y * 2.]), 180., 180.);
            c.nodes.extend([[w, h], [0., h]].map(Node::corner));
            c.closed = true;
            vec![c]
        },
    ),
    kind("Escudo", &[knob("Bico", 20., 80., 52., "%")], |v, s| {
        let y = 1. - v[0] / 100.;
        vec![loops(
            &[
                ([0., 0.], None, None),
                ([1., 0.], None, None),
                ([1., y], None, Some([1., y + (1. - y) * 0.5])),
                (
                    [0.5, 1.],
                    Some([0.78, y + (1. - y) * 0.88]),
                    Some([0.22, y + (1. - y) * 0.88]),
                ),
                ([0., y], Some([0., y + (1. - y) * 0.5]), None),
            ],
            s,
        )]
    }),
    kind(
        "Faixa",
        &[knob("Recorte das pontas", 0., 45., 12., "%")],
        |v, s| {
            let e = v[0] / 100.;
            let list = [
                [0., 0.],
                [1., 0.],
                [1. - e, 0.5],
                [1., 1.],
                [0., 1.],
                [e, 0.5],
            ];
            scaled(&list, s, 0.)
        },
    ),
    kind(
        "Moldura",
        &[
            knob("Espessura", 2., 90., 24., "%"),
            knob("Arredondar pontas", 0., 100., 0., "%"),
        ],
        |v, [w, h]| {
            // A mesma largura dos quatro lados, também em uma moldura comprida.
            let e = w.min(h) / 2. * v[0] / 100.;
            let r = (w.min(h) / 2. * v[1] / 100.).max(0.);
            let ring = |b: Bounds, r: f64| {
                let [x, y] = b.min;
                let [u, v] = b.max;
                if r > 1e-4 {
                    rounded(b, r)
                } else {
                    soften(&[[x, y], [u, y], [u, v], [x, v]], 0.)
                }
            };
            vec![
                ring(Bounds::between([0.; 2], [w, h]), r),
                ring(Bounds::between([e; 2], [w - e, h - e]), r - e),
            ]
        },
    ),
    kind("Espiral", &[knob("Voltas", 1., 20., 4., "")], |v, s| {
        let turns = v[0].round().max(1.);
        let steps = turns as usize * 8;
        let part = turns * TAU / steps as f64;
        let nodes = (0..=steps)
            .map(|i| {
                let turn = part * i as f64;
                let r = turn / (turns * TAU);
                let here = polar(turn, r, s);
                // A alça é um terço do passo na direção em que a espiral anda ali.
                let grow = 1. / (turns * TAU);
                let (sin, cos) = turn.sin_cos();
                let go = [
                    s[0] / 2. * (grow * sin + r * cos) * part / 3.,
                    -s[1] / 2. * (grow * cos - r * sin) * part / 3.,
                ];
                Node {
                    point: here,
                    incoming: (i > 0).then_some([here[0] - go[0], here[1] - go[1]]),
                    outgoing: (i < steps).then_some([here[0] + go[0], here[1] + go[1]]),
                    look: 0,
                }
            })
            .collect();
        vec![Contour {
            nodes,
            closed: false,
        }]
    }),
];
pub(crate) const STAR: u8 = 0;
pub(crate) const POLYGON: u8 = 1;
pub(crate) const ROUNDED: u8 = 2;

fn count(v: f64, least: usize) -> usize {
    (v.round() as usize).max(least)
}
/// Ponto na elipse do quadro, com zero no alto e no sentido do relógio.
fn polar(turn: f64, r: f64, [w, h]: Pt) -> Pt {
    [
        w / 2. * (1. + r * turn.sin()),
        h / 2. * (1. - r * turn.cos()),
    ]
}
fn around(n: usize, s: Pt, r: impl Fn(usize) -> f64) -> Vec<Pt> {
    (0..n)
        .map(|i| polar(TAU * i as f64 / n as f64, r(i), s))
        .collect()
}
fn hole(part: f64, [w, h]: Pt) -> Option<Contour> {
    let c = [w / 2., h / 2.];
    let (x, y) = (c[0] * part, c[1] * part);
    let b = Bounds::between([c[0] - x, c[1] - y], [c[0] + x, c[1] + y]);
    (part > 0.001).then(|| arc(b, -90., 360.))
}
fn scaled(points: &[Pt], [w, h]: Pt, round: f64) -> Vec<Contour> {
    let list: Vec<Pt> = points.iter().map(|p| [p[0] * w, p[1] * h]).collect();
    vec![soften(&list, round / 100.)]
}
type Corner = (Pt, Option<Pt>, Option<Pt>);
fn loops(nodes: &[Corner], [w, h]: Pt) -> Contour {
    let at = |p: Pt| [p[0] * w, p[1] * h];
    Contour {
        nodes: (nodes.iter())
            .map(|&(p, a, b)| Node {
                point: at(p),
                incoming: a.map(at),
                outgoing: b.map(at),
                look: 0,
            })
            .collect(),
        closed: true,
    }
}
/// O polígono com as quinas arredondadas. `part` é quanto do lado cada canto pode usar.
fn soften(points: &[Pt], part: f64) -> Contour {
    let mut list: Vec<Pt> = vec![];
    for &p in points {
        // Com um valor no limite, dois vértices podem cair no mesmo lugar.
        if list.last().is_none_or(|&q| distance(p, q) > 1e-9) {
            list.push(p);
        }
    }
    if list.len() > 1 && distance(list[0], list[list.len() - 1]) < 1e-9 {
        list.pop();
    }
    let n = list.len();
    if part < 1e-4 || n < 3 {
        return Contour {
            nodes: list.into_iter().map(Node::corner).collect(),
            closed: true,
        };
    }
    let part = part.min(1.) * 0.5;
    let mut nodes: Vec<Node> = vec![];
    for i in 0..n {
        let (a, p, b) = (list[(i + n - 1) % n], list[i], list[(i + 1) % n]);
        let reach = part * distance(a, p).min(distance(p, b));
        let toward = |q: Pt, d: f64| {
            let l = distance(p, q).max(1e-12);
            std::array::from_fn(|k| p[k] + (q[k] - p[k]) * d / l)
        };
        let (from, to): (Pt, Pt) = (toward(a, reach), toward(b, reach));
        let (h0, h1) = (toward(a, reach * 0.42), toward(b, reach * 0.42));
        // No máximo dois cantos vizinhos se encontram no meio do lado e viram um nó só.
        if let Some(last) = nodes.last_mut().filter(|l| distance(l.point, from) < 1e-9) {
            last.outgoing = Some(h0);
        } else {
            nodes.push(Node {
                point: from,
                incoming: None,
                outgoing: Some(h0),
                look: 0,
            });
        }
        nodes.push(Node {
            point: to,
            incoming: Some(h1),
            outgoing: None,
            look: 0,
        });
    }
    if distance(nodes[0].point, nodes[nodes.len() - 1].point) < 1e-9 {
        nodes[0].incoming = nodes.pop().and_then(|n| n.incoming);
    }
    Contour {
        nodes,
        closed: true,
    }
}
/// Pétalas redondas: um nó em cada vão, com as alças abrindo a pétala.
fn petals(n: usize, depth: f64, s: Pt) -> Contour {
    let step = TAU / n as f64;
    let low = 1. - depth;
    let wide = (step * 0.5).min(0.8);
    let high = (8. - 2. * low * (step * 0.5).cos()) / (6. * wide.cos());
    let unit = [2.; 2];
    let nodes = (0..n)
        .map(|i| {
            let mid = step * (i as f64 + 0.5);
            Node {
                point: polar(mid, low, unit),
                incoming: Some(polar(mid - step * 0.5 + wide, high, unit)),
                outgoing: Some(polar(mid + step * 0.5 - wide, high, unit)),
                look: 0,
            }
        })
        .collect();
    let mut c = Contour {
        nodes,
        closed: true,
    };
    // Com poucas pétalas a curva passa da conta dos lados. A mais longe encosta no quadro.
    let far = (c.flatten().into_iter()).fold(1e-9, |r, p| distance(p, [1.; 2]).max(r));
    for node in &mut c.nodes {
        node.transform(|p| [0, 1].map(|k| (1. + (p[k] - 1.) / far) * s[k] / 2.));
    }
    c
}
/// Borda em onda suave: alto e baixo se alternam, sempre com a alça na tangente.
fn waves(n: usize, depth: f64, s: Pt) -> Contour {
    let step = PI / n as f64;
    let nodes = (0..2 * n)
        .map(|i| {
            let (turn, r) = (step * i as f64, if i % 2 == 0 { 1. } else { 1. - depth });
            let hand = |side: f64| {
                let far = r * step * 0.38;
                polar(turn + side * far.atan2(r), r.hypot(far), s)
            };
            Node {
                point: polar(turn, r, s),
                incoming: Some(hand(-1.)),
                outgoing: Some(hand(1.)),
                look: 0,
            }
        })
        .collect();
    Contour {
        nodes,
        closed: true,
    }
}
/// Quantos gomos a nuvem pode ter.
const PUFFS: usize = 9;
/// A nuvem de `n` gomos no quadro pedido. A união das bolas é feita uma vez por quantidade.
fn puffs(n: usize, [w, h]: Pt) -> Contour {
    static MADE: [std::sync::OnceLock<Contour>; PUFFS + 1] =
        [const { std::sync::OnceLock::new() }; PUFFS + 1];
    let n = n.min(PUFFS);
    let mut c = MADE[n].get_or_init(|| cloud(n)).clone();
    for node in &mut c.nodes {
        node.transform(|p| [p[0] * w, p[1] * h]);
    }
    c
}
/// Bolas em cima de uma base reta, unidas em um contorno só, em um quadro de lado 1.
fn cloud(n: usize) -> Contour {
    let ball = |x: f64, y: f64, r: f64| {
        let c = arc(Bounds::between([x, y], [x, y]).pad(r), 0., 360.);
        Shape::from_curves("", vec![c], [0; 3])
    };
    let base = rounded(Bounds::between([4., 34.], [96., 60.]), 13.);
    let mut parts = vec![Shape::from_curves("", vec![base], [0; 3])];
    parts.extend((0..n).map(|i| {
        let t = (i as f64 + 0.5) / n as f64;
        let rise = (PI * t).sin();
        // Alturas alternadas, para a nuvem não virar uma flor.
        let step = if i % 2 == 0 { 0. } else { 4. };
        let r = 46. / n as f64 + 5. * rise + 3.;
        ball(13. + 74. * t, 38. - 20. * rise + step, r)
    }));
    let area = crate::combine::unite(parts.iter().map(crate::combine::solid).collect());
    let mut s = Shape::new("", vec![], [0; 3]);
    crate::combine::Source::of(&parts).put(&mut s, &crate::combine::clean(area));
    let b = s.bbox();
    let [w, h] = b.size().map(|v| v.max(1e-9));
    s.transform(|p| [(p[0] - b.min[0]) / w, (p[1] - b.min[1]) / h]);
    s.curves.into_iter().next().unwrap_or_default()
}
/// Deixa prontas as formas que dão trabalho.
pub(crate) fn warm() {
    (2..=PUFFS).for_each(|n| {
        puffs(n, [1.; 2]);
    });
}

/// O que a peça é, com os valores escolhidos e onde o quadro dela está.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub kind: u8,
    pub values: [f64; 3],
    /// Medida do quadro no desenho original, em mm.
    pub size: Pt,
    /// Canto de cima à esquerda, o da direita e o de baixo, onde a peça está agora.
    pub frame: [Pt; 3],
}
/// Valores de fábrica de uma forma.
pub(crate) fn usual(kind: u8) -> [f64; 3] {
    let knobs = KINDS.get(usize::from(kind)).map_or(&[][..], |k| k.knobs);
    std::array::from_fn(|i| knobs.get(i).map_or(0., |k| k.start))
}
impl Figure {
    pub(crate) fn new(kind: u8, values: [f64; 3], b: Bounds) -> Self {
        let [x, y] = b.min;
        let [u, v] = b.max;
        Self {
            kind,
            values,
            size: b.size(),
            frame: [[x, y], [u, y], [x, v]],
        }
    }
    pub(crate) fn valid(&self) -> bool {
        let Some(kind) = KINDS.get(usize::from(self.kind)) else {
            return false;
        };
        let ranges = kind.knobs.iter().zip(self.values);
        ranges.clone().count() == kind.knobs.len()
            && ranges
                .into_iter()
                .all(|(k, v)| (k.low..=k.high).contains(&v))
            && self.size.iter().all(|v| (1e-6..1e6).contains(v))
            && self.frame.iter().flatten().all(|v| v.abs() < 1e6)
    }
    pub(crate) fn kind(&self) -> &'static Kind {
        &KINDS[usize::from(self.kind).min(KINDS.len() - 1)]
    }
    /// Os contornos no lugar da peça.
    pub(crate) fn contours(&self) -> Vec<Contour> {
        let size = self.size.map(|v| v.max(1e-6));
        let mut out = (self.kind().make)(&self.values, size);
        let [o, r, d] = self.frame;
        for node in out.iter_mut().flat_map(|c| &mut c.nodes) {
            node.transform(|p| {
                let (u, v) = (p[0] / size[0], p[1] / size[1]);
                std::array::from_fn(|k| o[k] + (r[k] - o[k]) * u + (d[k] - o[k]) * v)
            });
        }
        out
    }
    pub(crate) fn shape(self, color: [u8; 3]) -> Shape {
        let mut s = Shape::from_curves(self.kind().name, self.contours(), color);
        s.figure = Some(self);
        s
    }
    /// Se a peça ainda é a forma pronta. Depois de editar os nós ela é um desenho livre.
    pub(crate) fn matches(&self, s: &Shape) -> bool {
        let made = self.contours();
        s.curves.len() == made.len()
            && s.curves.iter().zip(&made).all(|(a, b)| {
                a.nodes.len() == b.nodes.len()
                    && a.nodes.iter().zip(&b.nodes).all(|(a, b)| {
                        let same = |p: Option<Pt>, q: Option<Pt>| match (p, q) {
                            (Some(p), Some(q)) => distance(p, q) < 1e-3,
                            (None, None) => true,
                            _ => false,
                        };
                        same(Some(a.point), Some(b.point))
                            && same(a.incoming, b.incoming)
                            && same(a.outgoing, b.outgoing)
                    })
            })
    }
}
/// A forma pronta de uma peça que ainda não foi editada à mão.
pub(crate) fn of(s: &Shape) -> Option<&Figure> {
    s.figure.as_ref().filter(|f| f.valid() && f.matches(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Area;

    #[test]
    fn every_figure_is_closed_simple_and_inside_its_frame() {
        let b = Bounds::between([10., 20.], [70., 60.]);
        for (i, kind) in KINDS.iter().enumerate() {
            let ends = |pick: fn(&Knob) -> f64| -> [f64; 3] {
                std::array::from_fn(|k| kind.knobs.get(k).map_or(0., pick))
            };
            for values in [usual(i as u8), ends(|k| k.low), ends(|k| k.high)] {
                let f = Figure::new(i as u8, values, b);
                assert!(f.valid(), "{}", kind.name);
                let s = f.shape([0; 3]);
                assert!(of(&s).is_some(), "{} {values:?}", kind.name);
                // Só a espiral é uma linha aberta.
                assert_eq!(s.fill, kind.name != "Espiral", "{}", kind.name);
                let area = s.polygons().unsigned_area();
                assert!(area > 1. || !s.fill, "{} {values:?} {area}", kind.name);
                let r = s.bbox();
                for k in 0..2 {
                    assert!(
                        r.min[k] > b.min[k] - 0.5 && r.max[k] < b.max[k] + 0.5,
                        "{} {values:?} {r:?}",
                        kind.name
                    );
                }
            }
        }
    }
    #[test]
    fn values_change_after_moving_turning_and_stretching() {
        let b = Bounds::between([0.; 2], [40.; 2]);
        let mut s = Figure::new(STAR, usual(STAR), b).shape([0; 3]);
        assert_eq!(s.curves[0].nodes.len(), 10);
        s.transform(|p| [p[0] * 2., p[1] + 5.]);
        s.rotate([10.; 2], 33.);
        let mut f = of(&s).expect("ainda é estrela").clone();
        f.values[0] = 8.;
        let more = f.shape([0; 3]);
        assert_eq!(more.curves[0].nodes.len(), 16);
        use geo::Centroid;
        let mid = |s: &Shape| s.polygons().centroid().map(|p| [p.x(), p.y()]);
        assert!(distance(mid(&more).unwrap(), mid(&s).unwrap()) < 1e-3);
        // Um nó mudado à mão vira desenho livre.
        s.curves[0].nodes[0].point[0] += 1.;
        s.rebuild_paths();
        assert!(of(&s).is_none());
    }
}
