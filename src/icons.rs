// SPDX-License-Identifier: GPL-3.0-or-later
//! Todos os desenhos da interface, em grade de 24, uma cor e traço de 1,75.
//! Pontas arredondadas, cantos retos. Parte cheia só onde ela diz algo.
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Icon {
    // Comandos
    New,
    Open,
    Save,
    Print,
    Cut,
    Copy,
    Paste,
    Undo,
    Redo,
    SelectAll,
    Deselect,
    ByColor,
    Fit,
    ZoomArea,
    Search,
    ZoomDrag,
    Pan,
    Settings,
    Theme,
    Plus,
    Minus,
    Close,
    Down,
    Right,
    /// Tira o inspetor da borda e devolve.
    Float,
    Dock,
    // Peças
    Lock,
    Unlock,
    Group,
    Ungroup,
    Front,
    Back,
    Duplicate,
    Union,
    Flip,
    Delete,
    // Ferramentas
    Select,
    Lasso,
    Dropper,
    Edit,
    Rect,
    Rounded,
    Ellipse,
    Star,
    Polygon,
    Line,
    Polyline,
    Curve,
    Arc,
    Pencil,
    Smooth,
    Text,
    Knife,
    Eraser,
    Note,
    // Seções
    Sheet,
    Guides,
    Marks,
    Fill,
    Outline,
    Lettering,
    Adjust,
    Position,
    Combine,
    Parallel,
    Repeat,
    Nodes,
    Trace,
    Photo,
    Sketch,
    Layers,
    Nest,
    Card,
    Toolbox,
    More,
    Mounting,
    Split,
    Table,
    Gems,
    Bend,
    // Posição e tamanho
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignTop,
    AlignMiddle,
    AlignBottom,
    CenterBoth,
    SpaceAcross,
    SpaceDown,
    CenterSheet,
    Resize,
    Move,
    Rotate,
    Shear,
    FlipDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    // Combinar formas
    Subtract,
    SubtractAll,
    Intersect,
    Keep,
    Divide,
    Exclude,
    JoinHoles,
    SplitHoles,
    DetachLines,
    // Borda e traço
    Outside,
    Inside,
    CornerSharp,
    CornerRound,
    CornerCut,
    CapFlat,
    CapRound,
    CapSquare,
    OverFill,
    UnderFill,
    // Repetir
    Directions,
    Rows,
    Ring,
    Measure,
    Along,
    FillSheet,
    // Texto
    TextLeft,
    TextCenter,
    TextRight,
    TextJustify,
    Spelling,
    // Cor e ajustes
    Solid,
    Gradient,
    Texture,
    Gray,
    Hue,
    Light,
    Gamma,
    Invert,
    Sepia,
    Balance,
    Shadow,
    // Mais ferramentas
    Puzzle,
    Relief,
    Code,
    Glyphs,
    TypeMaker,
    // Remover fundo
    Person,
    Wand,
    Brush,
    CutLine,
    // Vista e envio
    Eye,
    EyeOff,
    Tiles,
    List,
    AllLines,
    EdgeOnly,
    NoCut,
    Unplugged,
    Plugged,
    Simulated,
}

/// Lápis na grade de 24 do ícone.
struct Pen<'a> {
    p: &'a Painter,
    origin: Pos2,
    unit: f32,
    ink: Color32,
}
const WEIGHT: f32 = 1.75;
type At = (f32, f32);

impl Pen<'_> {
    fn at(&self, (x, y): At) -> Pos2 {
        self.origin + vec2(x, y) * self.unit
    }
    fn stroke(&self, width: f32) -> Stroke {
        // Abaixo de um ponto e pouco o traço some nas telas comuns.
        Stroke::new((width * self.unit).max(1.15), self.ink)
    }
    fn cap(&self, at: At, width: f32) {
        self.p
            .circle_filled(self.at(at), self.stroke(width).width / 2., self.ink);
    }
    fn line_of(&self, points: &[At], width: f32) {
        let square = points
            .windows(2)
            .all(|e| e[0].0 == e[1].0 || e[0].1 == e[1].1);
        if square {
            // Trechos retos saem separados: assim o egui os alinha aos pontos da tela.
            let half = self.stroke(width).width / 2.;
            for (i, e) in points.windows(2).enumerate() {
                let (a, b) = (self.at(e[0]), self.at(e[1]));
                let along = (b - a).normalized() * half;
                let first = if i == 0 { Pos2::ZERO.to_vec2() } else { along };
                let last = if i + 2 == points.len() {
                    Pos2::ZERO.to_vec2()
                } else {
                    along
                };
                self.p
                    .line_segment([a - first, b + last], self.stroke(width));
            }
        } else {
            let points = points.iter().map(|&q| self.at(q)).collect();
            self.p.add(Shape::line(points, self.stroke(width)));
        }
        for end in [points[0], points[points.len() - 1]] {
            self.cap(end, width);
        }
    }
    fn line(&self, points: &[At]) {
        self.line_of(points, WEIGHT);
    }
    fn closed(&self, points: &[At]) {
        let points = points.iter().map(|&q| self.at(q)).collect();
        self.p.add(Shape::closed_line(points, self.stroke(WEIGHT)));
    }
    /// Área cheia e convexa.
    fn fill(&self, points: &[At]) {
        let points = points.iter().map(|&q| self.at(q)).collect();
        self.p
            .add(Shape::convex_polygon(points, self.ink, Stroke::NONE));
    }
    fn area(&self, a: At, b: At) -> Rect {
        Rect::from_two_pos(self.at(a), self.at(b))
    }
    fn rect(&self, a: At, b: At) {
        self.p
            .rect_stroke(self.area(a, b), 0., self.stroke(WEIGHT), StrokeKind::Middle);
    }
    fn block(&self, a: At, b: At) {
        self.p.rect_filled(self.area(a, b), 0., self.ink);
    }
    fn circle(&self, c: At, r: f32) {
        self.p
            .circle_stroke(self.at(c), r * self.unit, self.stroke(WEIGHT));
    }
    fn dot(&self, c: At, r: f32) {
        self.p.circle_filled(self.at(c), r * self.unit, self.ink);
    }
    /// Arco em voltas: 0 é a direita e cresce no sentido do relógio.
    fn arc(&self, (x, y): At, r: f32, from: f32, to: f32, width: f32) {
        let points: Vec<_> = (0..=20)
            .map(|i| {
                let (s, c) = ((from + (to - from) * i as f32 / 20.) * TAU).sin_cos();
                (x + r * c, y + r * s)
            })
            .collect();
        self.line_of(&points, width);
    }
    fn curve(&self, a: At, b: At, c: At, d: At) {
        let points: Vec<_> = (0..=16)
            .map(|i| {
                let t = i as f32 / 16.;
                let u = 1. - t;
                let k = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
                (
                    k[0] * a.0 + k[1] * b.0 + k[2] * c.0 + k[3] * d.0,
                    k[0] * a.1 + k[1] * b.1 + k[2] * c.1 + k[3] * d.1,
                )
            })
            .collect();
        self.line_of(&points, WEIGHT);
    }
    /// Moldura tracejada de seleção.
    fn dashes(&self) {
        for (a, b) in [(3., 6.5), (10.25, 13.75), (17.5, 21.)] {
            for e in [3., 21.] {
                self.line(&[(a, e), (b, e)]);
                self.line(&[(e, a), (e, b)]);
            }
        }
    }
    fn node(&self, (x, y): At) {
        self.block((x - 2.4, y - 2.4), (x + 2.4, y + 2.4));
    }
    fn cross(&self, (x, y): At, r: f32) {
        self.line(&[(x - r, y - r), (x + r, y + r)]);
        self.line(&[(x + r, y - r), (x - r, y + r)]);
    }
    fn plus(&self, (x, y): At, r: f32) {
        self.line(&[(x - r, y), (x + r, y)]);
        self.line(&[(x, y - r), (x, y + r)]);
    }
    fn regular(&self, c: At, n: usize, r: [f32; 2], turn: f32) -> Vec<At> {
        (0..n)
            .map(|i| {
                let (s, k) = (i as f32 / n as f32 * TAU + turn).sin_cos();
                (c.0 + r[i % 2] * k, c.1 + r[i % 2] * s)
            })
            .collect()
    }
}

pub(crate) fn paint(p: &Painter, center: Pos2, size: f32, icon: Icon, ink: Color32) {
    let i = Pen {
        p,
        origin: center - vec2(size, size) / 2.,
        unit: size / 24.,
        ink,
    };
    match icon {
        Icon::New => {
            i.line(&[(12.5, 21.), (5., 21.), (5., 3.), (18., 3.), (18., 11.)]);
            i.plus((18., 18.), 3.5);
        }
        Icon::Open => {
            i.line(&[
                (3., 18.5),
                (3., 4.5),
                (9., 4.5),
                (11.5, 7.5),
                (19.5, 7.5),
                (19.5, 11.),
            ]);
            i.closed(&[(3., 19.5), (6.5, 11.), (22., 11.), (18.8, 19.5)]);
        }
        Icon::Save => {
            i.line(&[(12., 3.), (12., 14.)]);
            i.line(&[(7.3, 10.), (12., 14.6), (16.7, 10.)]);
            i.line(&[(3.5, 14.5), (3.5, 20.5), (20.5, 20.5), (20.5, 14.5)]);
        }
        Icon::Print => {
            i.line(&[(7., 8.), (7., 3.), (17., 3.), (17., 8.)]);
            i.line(&[
                (7., 17.),
                (3., 17.),
                (3., 8.),
                (21., 8.),
                (21., 17.),
                (17., 17.),
            ]);
            i.rect((7., 13.5), (17., 21.));
        }
        Icon::Cut => {
            i.line(&[(8., 15.6), (17., 3.)]);
            i.line(&[(16., 15.6), (7., 3.)]);
            i.circle((6.2, 18.1), 2.8);
            i.circle((17.8, 18.1), 2.8);
        }
        Icon::Copy => {
            i.line(&[(6.5, 16.), (3.5, 16.), (3.5, 3.), (14.5, 3.), (14.5, 5.)]);
            i.rect((9., 8.), (20.5, 21.));
        }
        Icon::Paste => {
            i.line(&[
                (8., 5.),
                (4.5, 5.),
                (4.5, 21.),
                (19.5, 21.),
                (19.5, 5.),
                (16., 5.),
            ]);
            i.block((8.5, 2.5), (15.5, 7.));
            i.line(&[(8.5, 12.), (15.5, 12.)]);
            i.line(&[(8.5, 16.5), (13., 16.5)]);
        }
        Icon::Undo | Icon::Redo => {
            let m = |x: f32| if icon == Icon::Undo { x } else { 24. - x };
            let mut path = vec![(m(3.5), 8.5), (m(14.), 8.5)];
            path.extend((1..12).map(|k| {
                let (s, c) = (k as f32 / 12. * PI).sin_cos();
                (m(14. + 5.75 * s), 14.25 - 5.75 * c)
            }));
            path.extend([(m(14.), 20.), (m(8.), 20.)]);
            i.line(&path);
            i.line(&[(m(8.3), 3.7), (m(3.5), 8.5), (m(8.3), 13.3)]);
        }
        Icon::SelectAll => {
            i.dashes();
            i.block((7.5, 7.5), (16.5, 16.5));
        }
        Icon::Deselect => {
            i.dashes();
            i.cross((12., 12.), 3.6);
        }
        Icon::ByColor => {
            i.dashes();
            i.dot((12., 13.8), 3.7);
            i.fill(&[(12., 6.), (15.3, 12.2), (8.7, 12.2)]);
        }
        Icon::Fit => {
            for (x, a) in [(3., 8.), (21., 16.)] {
                for (y, b) in [(3., 8.), (21., 16.)] {
                    i.line(&[(a, y), (x, y), (x, b)]);
                }
            }
        }
        Icon::ZoomArea => {
            i.line(&[(8.5, 17.), (3., 17.), (3., 3.), (20., 3.), (20., 7.5)]);
            i.circle((14.8, 14.), 4.4);
            i.line(&[(18.1, 17.3), (21.5, 20.7)]);
        }
        Icon::Search => {
            i.circle((10.5, 10.5), 6.5);
            i.line(&[(15.3, 15.3), (20.5, 20.5)]);
        }
        Icon::ZoomDrag => {
            i.circle((9., 9.5), 6.);
            i.line(&[(13.4, 13.9), (18.5, 19.)]);
            i.line(&[(20.5, 3.), (20.5, 12.)]);
            i.line(&[(18.3, 5.2), (20.5, 3.), (22.7, 5.2)]);
            i.line(&[(18.3, 9.8), (20.5, 12.), (22.7, 9.8)]);
        }
        Icon::Pan => {
            let mut path = vec![
                (8.5, 21.),
                (3.9, 15.4),
                (3.6, 13.1),
                (5.6, 12.4),
                (7.5, 14.),
            ];
            for (x, y, foot) in [(9., 6., 11.), (12., 4.5, 11.), (15., 5.5, 11.)] {
                for k in 0..=6 {
                    let (s, c) = (k as f32 / 6. * PI).sin_cos();
                    path.push((x - 1.5 * c, y - 1.5 * s));
                }
                path.push((x + 1.5, foot));
            }
            for k in 0..=6 {
                let (s, c) = (k as f32 / 6. * PI).sin_cos();
                path.push((18. - 1.5 * c, 8. - 1.5 * s));
            }
            path.extend([(19.5, 15.), (18.6, 18.4), (16.5, 21.)]);
            i.closed(&path);
        }
        Icon::Settings => {
            for (y, x) in [(5.5, 15.5), (12., 8.), (18.5, 14.)] {
                i.line(&[(3., y), (21., y)]);
                i.dot((x, y), 2.8);
            }
        }
        Icon::Theme => {
            i.circle((12., 12.), 8.7);
            i.fill(
                &(0..=20)
                    .map(|k| {
                        let (s, c) = (k as f32 / 20. * PI).sin_cos();
                        (12. + 8.7 * s, 12. - 8.7 * c)
                    })
                    .collect::<Vec<_>>(),
            );
        }
        Icon::Plus => i.plus((12., 12.), 7.5),
        Icon::Close => i.cross((12., 12.), 7.),
        Icon::Down => i.line(&[(4., 8.), (12., 16.), (20., 8.)]),
        Icon::Right => i.line(&[(8., 4.), (16., 12.), (8., 20.)]),
        Icon::Float => {
            i.line(&[(16., 14.5), (16., 20.5), (3.5, 20.5), (3.5, 8.), (9.5, 8.)]);
            i.rect((10., 3.5), (20.5, 14.));
        }
        Icon::Dock => {
            i.rect((3., 4.), (21., 20.));
            i.block((13.5, 4.), (21., 20.));
        }
        Icon::Minus => i.line(&[(4.5, 12.), (19.5, 12.)]),
        Icon::Lock | Icon::Unlock => {
            i.rect((5., 11.), (19., 21.));
            i.arc((12., 7.), 4., 0.5, 1., WEIGHT);
            i.line(&[(8., 7.), (8., 11.)]);
            if icon == Icon::Lock {
                i.line(&[(16., 7.), (16., 11.)]);
            }
            i.line(&[(12., 14.8), (12., 17.2)]);
        }
        Icon::Group => {
            i.rect((3., 3.), (21., 21.));
            i.block((6.3, 6.3), (12., 12.));
            i.block((13., 13.), (17.7, 17.7));
        }
        Icon::Ungroup => {
            i.rect((3., 3.), (11., 11.));
            i.rect((13., 13.), (21., 21.));
            i.line(&[(15.5, 8.5), (19.5, 4.5)]);
            i.line(&[(4.5, 19.5), (8.5, 15.5)]);
        }
        Icon::Front => {
            i.block((3., 3.), (15., 15.));
            i.line(&[(18.5, 9.), (21., 9.), (21., 21.), (9., 21.), (9., 18.5)]);
        }
        Icon::Back => {
            i.rect((3., 3.), (15., 15.));
            i.block((17.5, 9.), (21.5, 21.5));
            i.block((9., 17.5), (18., 21.5));
        }
        Icon::Duplicate => {
            i.line(&[(3.5, 14.5), (3.5, 3.5), (14.5, 3.5)]);
            i.rect((8., 8.), (20.5, 20.5));
            i.plus((14.25, 14.25), 3.);
        }
        Icon::Union => i.closed(&[
            (3., 3.),
            (15., 3.),
            (15., 9.),
            (21., 9.),
            (21., 21.),
            (9., 21.),
            (9., 15.),
            (3., 15.),
        ]),
        Icon::Flip => {
            for y in [2.5, 10., 17.5] {
                i.line(&[(12., y), (12., y + 4.)]);
            }
            i.closed(&[(9., 5.5), (9., 18.5), (2.5, 18.5)]);
            i.fill(&[(14.6, 4.2), (22., 19.3), (14.6, 19.3)]);
        }
        Icon::Delete => {
            i.line(&[(3.5, 6.), (20.5, 6.)]);
            i.line(&[(9., 6.), (9., 3.), (15., 3.), (15., 6.)]);
            i.line(&[(5.5, 6.), (6.5, 21.), (17.5, 21.), (18.5, 6.)]);
            i.line(&[(12., 10.5), (12., 16.5)]);
        }
        Icon::Select => {
            let path = [
                (5., 2.5),
                (5., 19.),
                (9.1, 15.3),
                (11.9, 21.4),
                (15., 20.),
                (12.2, 13.9),
                (17.7, 13.5),
            ];
            i.fill(&[path[0], path[2], path[1]]);
            i.fill(&[path[0], path[5], path[2]]);
            i.fill(&[path[0], path[6], path[5]]);
            i.fill(&[path[2], path[5], path[4], path[3]]);
            i.closed(&path);
        }
        Icon::Lasso => {
            let ring: Vec<_> = (0..32)
                .map(|k| {
                    let (s, c) = (k as f32 / 32. * TAU).sin_cos();
                    (12. + 9. * c, 9. + 6. * s)
                })
                .collect();
            i.closed(&ring);
            i.curve((6.3, 13.8), (4.5, 17.5), (10.5, 16.), (8., 21.5));
        }
        Icon::Dropper => {
            i.fill(&[(15.6, 5.6), (18.8, 2.4), (21.6, 5.2), (18.4, 8.4)]);
            i.line(&[(12.7, 5.7), (18.3, 11.3)]);
            i.line(&[
                (13.5, 7.),
                (6., 14.5),
                (6., 17.6),
                (9.1, 17.6),
                (16.9, 10.2),
            ]);
            i.dot((4., 21.), 1.7);
        }
        Icon::Edit => {
            i.closed(&[(9., 8.), (9., 21.), (12.8, 17.4), (20.5, 17.2)]);
            i.node((5., 5.));
        }
        Icon::Rect => i.rect((3., 5.), (21., 19.)),
        Icon::Rounded => {
            i.p.rect_stroke(
                i.area((3., 5.), (21., 19.)),
                5. * i.unit,
                i.stroke(WEIGHT),
                StrokeKind::Middle,
            );
        }
        Icon::Ellipse => i.circle((12., 12.), 8.7),
        Icon::Star => i.closed(&i.regular((12., 12.8), 10, [10., 4.3], -PI / 2.)),
        Icon::Polygon => i.closed(&i.regular((12., 12.), 6, [9.6; 2], 0.)),
        Icon::Line => {
            i.line(&[(5., 19.), (19., 5.)]);
            i.node((5., 19.));
            i.node((19., 5.));
        }
        Icon::Polyline => {
            i.line(&[(4.5, 18.), (9.5, 7.), (14.5, 17.), (19.5, 6.)]);
            i.node((4.5, 18.));
            i.node((19.5, 6.));
        }
        Icon::Curve => {
            i.closed(&[(12., 21.5), (6.5, 11.5), (9., 3.), (15., 3.), (17.5, 11.5)]);
            i.line(&[(12., 20.), (12., 13.5)]);
            i.circle((12., 11.), 1.7);
        }
        Icon::Arc => {
            i.arc((19., 19.), 14., 0.5, 0.75, WEIGHT);
            i.node((5., 19.));
            i.node((19., 5.));
        }
        Icon::Pencil => {
            i.closed(&[
                (3.5, 7.5),
                (7.5, 3.5),
                (18.7, 14.7),
                (21., 21.),
                (14.7, 18.7),
            ]);
            i.line(&[(6.8, 10.8), (10.8, 6.8)]);
            i.fill(&[(19.3, 16.4), (21.6, 21.6), (16.4, 19.3)]);
        }
        Icon::Smooth => {
            i.closed(&[(8., 6.), (11.5, 2.5), (18.5, 9.5), (20.3, 14.8), (15., 13.)]);
            i.curve((2.5, 20.), (7., 13.5), (11.5, 24.5), (21., 18.7));
        }
        Icon::Text => {
            i.dashes();
            i.line(&[(8., 8.), (16., 8.)]);
            i.line(&[(12., 8.), (12., 16.5)]);
        }
        Icon::Knife => {
            i.block((2., 8.), (11.5, 16.));
            i.closed(&[(11.5, 8.9), (22., 8.9), (17.4, 15.1), (11.5, 15.1)]);
            i.line(&[(18.4, 9.3), (14.6, 14.7)]);
        }
        Icon::Eraser => {
            i.closed(&[(8.5, 12.5), (15., 3.), (22., 7.8), (15.5, 17.3)]);
            i.fill(&[(8.5, 12.5), (11.4, 8.3), (18.4, 13.1), (15.5, 17.3)]);
            i.line(&[(2.5, 12.5), (5., 12.5)]);
            i.line(&[(2.5, 16.7), (8., 16.7)]);
            i.line(&[(2.5, 20.9), (18., 20.9)]);
        }
        Icon::Note => {
            i.closed(&[
                (3., 4.),
                (21., 4.),
                (21., 16.),
                (11.5, 16.),
                (6.5, 21.),
                (6.5, 16.),
                (3., 16.),
            ]);
            i.line(&[(7., 8.3), (17., 8.3)]);
            i.line(&[(7., 11.9), (13., 11.9)]);
        }
        Icon::Sheet => {
            i.rect((3., 2.5), (21., 16.));
            i.line(&[(12.5, 2.5), (12.5, 11.), (3., 11.)]);
            i.line(&[(3., 20.5), (21., 20.5)]);
            i.line(&[(3., 18.7), (3., 22.3)]);
            i.line(&[(21., 18.7), (21., 22.3)]);
        }
        Icon::Guides => {
            i.line(&[(9., 2.5), (9., 21.5)]);
            i.line(&[(2.5, 15.), (21.5, 15.)]);
            for at in [(4.7, 8.5), (15.7, 8.5), (4.7, 19.7), (15.7, 19.7)] {
                i.dot(at, 1.6);
            }
        }
        Icon::Marks => {
            i.circle((12., 12.), 5.2);
            i.plus((12., 12.), 9.5);
        }
        Icon::Fill => {
            i.rect((4., 4.), (20., 20.));
            i.fill(&[(20., 4.), (20., 20.), (4., 20.)]);
        }
        Icon::Outline => {
            for (k, width) in [1.2, 2.5, 4.4].into_iter().enumerate() {
                let from = 0.54 + k as f32 / 3.;
                i.arc((12., 12.), 8., from, from + 0.25, width);
            }
        }
        Icon::Lettering => {
            i.line_of(&[(5.5, 4.), (18.5, 4.)], 2.2);
            i.line_of(&[(12., 4.), (12., 16.)], 2.2);
            i.line(&[(3., 20.5), (21., 20.5)]);
            i.line(&[(3., 18.7), (3., 22.3)]);
            i.line(&[(21., 18.7), (21., 22.3)]);
        }
        Icon::Adjust => {
            for (x, y) in [(5., 15.5), (12., 7.5), (19., 12.5)] {
                i.line(&[(x, 3.), (x, 21.)]);
                i.block((x - 3., y - 1.8), (x + 3., y + 1.8));
            }
        }
        Icon::Position => {
            i.line(&[(12., 8.), (3., 8.), (3., 21.), (16., 21.), (16., 12.)]);
            i.line(&[(9.5, 14.5), (21., 3.)]);
            i.line(&[(14.5, 3.), (21., 3.), (21., 9.5)]);
        }
        Icon::Combine => {
            i.rect((9., 9.), (21., 21.));
            i.closed(&[(9., 2.7), (16., 16.), (2., 16.)]);
            i.fill(&[(9., 9.), (12.3, 9.), (16., 16.), (9., 16.)]);
        }
        Icon::Parallel => {
            i.line(&[(4., 21.), (4., 4.), (21., 4.)]);
            i.line(&[(10.5, 21.), (10.5, 10.5), (21., 10.5)]);
        }
        Icon::Repeat => {
            i.block((1.5, 8.7), (8., 15.3));
            i.rect((10., 9.5), (15., 14.5));
            i.rect((17.5, 9.5), (22.5, 14.5));
        }
        Icon::Nodes => {
            i.line(&[(5., 18.5), (12., 5.5), (19., 18.5)]);
            for at in [(5., 18.5), (12., 5.5), (19., 18.5)] {
                i.node(at);
            }
        }
        Icon::Trace => {
            i.line(&[
                (6., 21.),
                (11., 21.),
                (11., 16.5),
                (16., 16.5),
                (16., 12.),
                (21., 12.),
                (21., 7.5),
            ]);
            i.curve((2.5, 16.5), (8., 16.), (8., 7.), (16., 2.5));
        }
        Icon::Photo => {
            i.closed(&[
                (2.5, 7.5),
                (7., 7.5),
                (9., 4.),
                (15., 4.),
                (17., 7.5),
                (21.5, 7.5),
                (21.5, 20.5),
                (2.5, 20.5),
            ]);
            i.closed(&[(9.5, 11.), (14.5, 11.), (16.5, 17.), (7.5, 17.)]);
        }
        Icon::Sketch => {
            i.curve((2.5, 11.), (6., -1.), (8.5, 17.5), (12.5, 8.));
            i.curve((12.5, 8.), (14.5, 3.5), (17., 12.5), (21.5, 5.));
            for k in 0..5 {
                i.dot((3.8 + 4.1 * k as f32, 18.7), 1.6);
            }
        }
        Icon::Layers => {
            i.rect((3., 3.5), (14.5, 7.5));
            i.rect((6.3, 10.), (17.8, 14.));
            i.rect((9.5, 16.5), (21., 20.5));
        }
        Icon::Nest => {
            for turn in [false, true] {
                let m = |(x, y): At| if turn { (24. - x, 24. - y) } else { (x, y) };
                i.closed(
                    &[
                        (3., 3.),
                        (7., 3.),
                        (7., 17.),
                        (13., 17.),
                        (13., 21.),
                        (3., 21.),
                    ]
                    .map(m),
                );
            }
        }
        Icon::Card => {
            i.line(&[(2., 20.5), (22., 20.5)]);
            i.line(&[(10.2, 20.), (15.5, 4.), (20.8, 20.)]);
            i.fill(&[(2.8, 20.5), (5.8, 13.), (8.8, 20.5)]);
        }
        Icon::Toolbox => {
            i.rect((3., 8.), (21., 20.));
            i.line(&[(8., 8.), (8., 4.), (16., 4.), (16., 8.)]);
            i.line(&[(3., 13.5), (9.5, 13.5)]);
            i.line(&[(14.5, 13.5), (21., 13.5)]);
            i.block((9.8, 11.5), (14.2, 15.5));
        }
        Icon::More => {
            for x in [5., 12., 19.] {
                i.dot((x, 12.), 2.);
            }
        }
        Icon::Mounting => {
            i.rect((3., 3.), (21., 21.));
            for (a, b) in [
                ((6., 6.), (11., 11.)),
                ((13., 6.), (18., 11.)),
                ((6., 13.), (11., 18.)),
            ] {
                i.block(a, b);
            }
        }
        Icon::Split => {
            i.rect((3., 3.), (21., 21.));
            for a in [6., 10.7, 15.4] {
                i.line(&[(a, 12.), (a + 2.6, 12.)]);
                i.line(&[(12., a), (12., a + 2.6)]);
            }
        }
        Icon::Table => {
            i.rect((3., 4.), (21., 20.));
            i.block((3., 4.), (21., 9.));
            i.line(&[(3., 14.5), (21., 14.5)]);
            i.line(&[(9.5, 9.), (9.5, 20.)]);
        }
        Icon::Gems => {
            for at in i.regular((12., 12.), 9, [8.; 2], -PI / 2.) {
                i.dot(at, 1.9);
            }
        }
        Icon::Bend => {
            i.arc((12., 20.), 13., 0.59, 0.91, WEIGHT);
            i.arc((12., 20.), 7., 0.59, 0.91, WEIGHT);
            for a in [0.59_f32, 0.91] {
                let (s, c) = (a * TAU).sin_cos();
                i.line(&[(12. + 7. * c, 20. + 7. * s), (12. + 13. * c, 20. + 13. * s)]);
            }
        }
        Icon::AlignLeft
        | Icon::AlignCenter
        | Icon::AlignRight
        | Icon::AlignTop
        | Icon::AlignMiddle
        | Icon::AlignBottom => {
            let (down, side) = match icon {
                Icon::AlignLeft => (false, 0),
                Icon::AlignCenter => (false, 1),
                Icon::AlignRight => (false, 2),
                Icon::AlignTop => (true, 0),
                Icon::AlignMiddle => (true, 1),
                _ => (true, 2),
            };
            let m = |x: f32, y: f32| if down { (y, x) } else { (x, y) };
            let guide = [3., 12., 21.][side];
            i.line(&[m(guide, 2.5), m(guide, 21.5)]);
            for (y, long) in [(5., 14.), (14., 8.)] {
                let from = [6., 12. - long / 2., 18. - long][side];
                i.block(m(from, y), m(from + long, y + 5.));
            }
        }
        Icon::CenterBoth => {
            i.line(&[(12., 2.), (12., 22.)]);
            i.line(&[(2., 12.), (22., 12.)]);
            i.block((7.5, 7.5), (16.5, 16.5));
        }
        Icon::SpaceAcross | Icon::SpaceDown => {
            let m = |x: f32, y: f32| {
                if icon == Icon::SpaceDown {
                    (y, x)
                } else {
                    (x, y)
                }
            };
            i.line(&[m(3., 3.), m(3., 21.)]);
            i.line(&[m(21., 3.), m(21., 21.)]);
            i.block(m(9.5, 6.), m(14.5, 18.));
        }
        Icon::CenterSheet => {
            i.rect((4.5, 2.5), (19.5, 21.5));
            i.block((8.5, 8.5), (15.5, 15.5));
        }
        Icon::Resize => {
            i.rect((3., 3.), (21., 21.));
            i.block((3., 12.), (12., 21.));
        }
        Icon::Move | Icon::Directions => {
            let gap = if icon == Icon::Move { 0. } else { 7. };
            if icon == Icon::Directions {
                i.block((8.5, 8.5), (15.5, 15.5));
            }
            for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                let at = |along: f32, across: f32| {
                    (12. + x * along - y * across, 12. + y * along + x * across)
                };
                if gap == 0. {
                    i.line(&[at(0., 0.), at(9.5, 0.)]);
                }
                i.line(&[at(6.7, -2.8), at(9.7, 0.), at(6.7, 2.8)]);
            }
        }
        Icon::Rotate => {
            i.arc((12., 12.5), 8.3, -0.18, 0.62, WEIGHT);
            i.fill(&[(1., 9.6), (9.2, 8.4), (4., 2.)]);
        }
        Icon::Shear => i.closed(&[(8., 4.), (22., 4.), (16., 20.), (2., 20.)]),
        Icon::FlipDown => {
            for x in [2.5, 10., 17.5] {
                i.line(&[(x, 12.), (x + 4., 12.)]);
            }
            i.closed(&[(5.5, 9.), (18.5, 9.), (18.5, 2.5)]);
            i.fill(&[(4.2, 14.6), (19.3, 14.6), (19.3, 22.)]);
        }
        Icon::ArrowLeft | Icon::ArrowRight | Icon::ArrowUp | Icon::ArrowDown => {
            let m = |x: f32, y: f32| match icon {
                Icon::ArrowLeft => (24. - x, y),
                Icon::ArrowRight => (x, y),
                Icon::ArrowUp => (y, 24. - x),
                _ => (y, x),
            };
            i.line(&[m(3.5, 12.), m(20., 12.)]);
            i.line(&[m(13.5, 5.), m(20.5, 12.), m(13.5, 19.)]);
        }
        // Duas folhas que se cobrem de (9, 9) a (15, 15). A parte cheia é o que sobra.
        Icon::Subtract => {
            i.fill(&[(3., 3.), (15., 3.), (15., 9.), (3., 9.)]);
            i.block((3., 9.), (9., 15.));
            i.rect((9., 9.), (21., 21.));
        }
        Icon::SubtractAll => {
            i.block((3., 3.), (15., 7.));
            i.block((3., 7.), (7., 15.));
            i.block((9.5, 9.5), (21., 21.));
        }
        Icon::Intersect => {
            i.line(&[(9., 15.), (3., 15.), (3., 3.), (15., 3.), (15., 9.)]);
            i.line(&[(15., 9.), (21., 9.), (21., 21.), (9., 21.), (9., 15.)]);
            i.block((9., 9.), (15., 15.));
        }
        Icon::Keep => {
            i.block((8., 8.), (16., 16.));
            for (x, a) in [(3., 6.5), (21., 17.5)] {
                for (y, b) in [(3., 6.5), (21., 17.5)] {
                    i.line(&[(a, y), (x, y), (x, b)]);
                }
            }
        }
        Icon::Divide => {
            i.closed(&[
                (2.5, 2.5),
                (13., 2.5),
                (13., 7.),
                (7., 7.),
                (7., 13.),
                (2.5, 13.),
            ]);
            i.block((9.5, 9.5), (14.5, 14.5));
            i.closed(&[
                (21.5, 21.5),
                (11., 21.5),
                (11., 17.),
                (17., 17.),
                (17., 11.),
                (21.5, 11.),
            ]);
        }
        Icon::Exclude => {
            i.block((3., 3.), (15., 9.));
            i.block((3., 9.), (9., 15.));
            i.block((15., 9.), (21., 21.));
            i.block((9., 15.), (15., 21.));
        }
        Icon::JoinHoles => {
            i.block((3., 3.), (21., 7.5));
            i.block((3., 16.5), (21., 21.));
            i.block((3., 7.), (7.5, 17.));
            i.block((16.5, 7.), (21., 17.));
        }
        Icon::SplitHoles => {
            i.rect((2.5, 2.5), (16., 16.));
            i.block((13., 13.), (21.5, 21.5));
        }
        Icon::DetachLines => {
            i.block((3., 9.5), (14.5, 21.));
            i.line(&[(7.5, 4.), (20., 4.), (20., 16.5)]);
        }
        Icon::Outside => {
            i.block((7.5, 7.5), (16.5, 16.5));
            i.rect((2.5, 2.5), (21.5, 21.5));
        }
        Icon::Inside => {
            i.line_of(&[(3., 3.), (21., 3.), (21., 21.), (3., 21.), (3., 3.)], 3.);
            i.rect((8.5, 8.5), (15.5, 15.5));
        }
        Icon::CornerSharp => i.line_of(&[(6., 20.), (6., 6.), (20., 6.)], 3.6),
        Icon::CornerRound => {
            let mut path = vec![(6., 20.), (6., 15.)];
            path.extend((1..12).map(|k| {
                let (s, c) = (k as f32 / 12. * PI / 2.).sin_cos();
                (15. - 9. * c, 15. - 9. * s)
            }));
            path.extend([(15., 6.), (20., 6.)]);
            i.line_of(&path, 3.6);
        }
        Icon::CornerCut => i.line_of(&[(6., 20.), (6., 13.), (13., 6.), (20., 6.)], 3.6),
        Icon::CapFlat | Icon::CapRound | Icon::CapSquare => {
            i.block((9., 8.), (22., 16.));
            i.line(&[(9., 3.), (9., 21.)]);
            match icon {
                Icon::CapRound => i.dot((9., 12.), 4.),
                Icon::CapSquare => i.block((4.5, 8.), (9., 16.)),
                _ => {}
            }
        }
        Icon::OverFill => {
            i.block((8., 8.), (16., 16.));
            i.line_of(&[(5., 5.), (19., 5.), (19., 19.), (5., 19.), (5., 5.)], 3.6);
        }
        Icon::UnderFill => {
            i.rect((3., 3.), (21., 21.));
            i.block((6., 6.), (18., 18.));
        }
        Icon::Rows => {
            for x in [3., 9.5, 16.] {
                for y in [3., 9.5, 16.] {
                    i.block((x, y), (x + 5., y + 5.));
                }
            }
        }
        Icon::Ring => {
            for at in i.regular((12., 12.), 6, [8.5; 2], -PI / 2.) {
                i.node(at);
            }
        }
        Icon::Measure => {
            i.block((2.5, 3.), (8.5, 12.));
            i.rect((16., 3.8), (21., 11.2));
            i.line(&[(3., 18.), (21., 18.)]);
            i.line(&[(3., 15.5), (3., 20.5)]);
            i.line(&[(21., 15.5), (21., 20.5)]);
        }
        Icon::Along => {
            i.curve((2.5, 20.), (9., 7.), (15., 28.), (21.5, 14.));
            for (x, y) in [(4.5, 9.5), (12., 11.5), (19.5, 6.)] {
                i.node((x, y));
            }
        }
        Icon::FillSheet => {
            i.rect((3.5, 2.5), (20.5, 21.5));
            for x in [6.5, 13.] {
                for y in [5.3, 10.2, 15.1] {
                    i.block((x, y), (x + 4.5, y + 3.3));
                }
            }
        }
        Icon::TextLeft | Icon::TextCenter | Icon::TextRight | Icon::TextJustify => {
            for (k, long) in [18., 11., 18., 11.].into_iter().enumerate() {
                let y = 4.5 + 5. * k as f32;
                let (from, long) = match icon {
                    Icon::TextLeft => (3., long),
                    Icon::TextCenter => (12. - long / 2., long),
                    Icon::TextRight => (21. - long, long),
                    _ => (3., 18.),
                };
                i.line(&[(from, y), (from + long, y)]);
            }
        }
        Icon::Spelling => {
            i.line(&[(3., 5.), (17., 5.)]);
            i.line(&[(3., 10.), (11., 10.)]);
            i.line(&[(6., 16.5), (10.5, 21.), (21., 10.)]);
        }
        Icon::Solid => i.block((3.5, 3.5), (20.5, 20.5)),
        Icon::Gradient => {
            i.rect((3.5, 3.5), (20.5, 20.5));
            for (x, w) in [(3.5, 6.), (11., 3.), (15.5, 1.5)] {
                i.block((x, 3.5), (x + w, 20.5));
            }
        }
        Icon::Texture => {
            i.rect((3.5, 3.5), (20.5, 20.5));
            for (x, y) in [
                (3.5, 3.5),
                (14.8, 3.5),
                (9.2, 9.2),
                (3.5, 14.8),
                (14.8, 14.8),
            ] {
                i.block((x, y), (x + 5.7, y + 5.7));
            }
        }
        Icon::Gray => {
            i.rect((3., 5.), (21., 19.));
            i.block((3., 5.), (9., 19.));
            for y in [6.5, 10.2, 13.9, 17.5] {
                i.line(&[(9., y), (15., y)]);
            }
        }
        Icon::Hue => {
            i.dot((12., 12.), 3.2);
            i.arc((12., 12.), 8.7, 0.04, 0.42, WEIGHT);
            i.arc((12., 12.), 8.7, 0.54, 0.92, WEIGHT);
            i.fill(&[(17., 13.8), (23.5, 13.8), (20.2, 8.6)]);
            i.fill(&[(0.5, 10.2), (7., 10.2), (3.8, 15.4)]);
        }
        Icon::Light => {
            i.circle((12., 12.), 4.5);
            for k in 0..8 {
                let (s, c) = (k as f32 / 8. * TAU).sin_cos();
                i.line(&[
                    (12. + 7.8 * c, 12. + 7.8 * s),
                    (12. + 10. * c, 12. + 10. * s),
                ]);
            }
        }
        Icon::Gamma => {
            i.line(&[(3., 3.), (3., 21.), (21., 21.)]);
            i.curve((3., 21.), (4.5, 9.), (12., 4.5), (21., 4.));
        }
        Icon::Invert => {
            i.rect((3., 3.), (21., 21.));
            i.circle((12., 12.), 5.2);
            i.fill(
                &(0..=16)
                    .map(|k| {
                        let (s, c) = (k as f32 / 16. * PI).sin_cos();
                        (12. + 5.2 * s, 12. - 5.2 * c)
                    })
                    .collect::<Vec<_>>(),
            );
        }
        Icon::Sepia => {
            i.rect((3., 3.), (21., 21.));
            i.rect((7., 6.5), (17., 14.5));
            i.fill(&[(7., 14.5), (11.5, 9.), (16., 14.5)]);
        }
        Icon::Balance => {
            i.circle((12., 8.2), 5.);
            i.circle((7.8, 15.3), 5.);
            i.circle((16.2, 15.3), 5.);
        }
        Icon::Shadow => {
            i.rect((3., 3.), (15.5, 15.5));
            i.block((17.2, 7.5), (21., 21.));
            i.block((7.5, 17.2), (17.5, 21.));
        }
        Icon::Puzzle => {
            i.line(&[
                (9., 6.5),
                (3.5, 6.5),
                (3.5, 20.5),
                (17.5, 20.5),
                (17.5, 15.5),
            ]);
            i.line(&[(12.5, 6.5), (17.5, 6.5), (17.5, 11.5)]);
            i.arc((10.75, 5.), 2.6, 0.42, 1.08, WEIGHT);
            i.arc((19., 13.5), 2.6, 0.67, 1.33, WEIGHT);
        }
        Icon::Relief => {
            for y in [6., 12., 18.] {
                i.line(&[(2.5, y), (6., y)]);
                i.curve((6., y), (9., y - 5.), (15., y - 5.), (18., y));
                i.line(&[(18., y), (21.5, y)]);
            }
        }
        Icon::Code => {
            for (x, w) in [(2.5, 2.5), (7., 1.4), (10.5, 3.2), (15.5, 1.4), (19., 2.5)] {
                i.block((x, 4.), (x + w, 20.));
            }
        }
        Icon::Glyphs => {
            i.rect((3., 3.), (21., 21.));
            i.line(&[(12., 3.), (12., 21.)]);
            i.line(&[(3., 12.), (21., 12.)]);
            i.dot((7.5, 7.5), 1.8);
            i.plus((16.5, 7.5), 2.2);
            i.cross((7.5, 16.5), 1.8);
            i.circle((16.5, 16.5), 1.8);
        }
        Icon::TypeMaker => {
            i.line(&[(4.5, 20.), (12., 3.5), (19.5, 20.)]);
            i.line(&[(7.5, 14.5), (16.5, 14.5)]);
            i.node((4.5, 20.));
            i.node((19.5, 20.));
        }
        Icon::Person => {
            i.dashes();
            i.dot((12., 9.), 3.4);
            i.fill(&[
                (6., 20.),
                (7., 15.5),
                (9.5, 13.8),
                (14.5, 13.8),
                (17., 15.5),
                (18., 20.),
            ]);
        }
        Icon::Wand => {
            i.line_of(&[(3.5, 20.5), (13., 11.)], 3.);
            i.line(&[(16.5, 2.5), (16.5, 5.5)]);
            i.line(&[(16.5, 10.5), (16.5, 13.5)]);
            i.line(&[(11., 8.), (13., 8.)]);
            i.line(&[(19.5, 8.), (22., 8.)]);
        }
        Icon::Brush => {
            i.line_of(&[(20.5, 3.5), (12.5, 11.5)], 3.);
            i.fill(&[(9., 11.), (13., 15.), (10.5, 19.), (3., 21.), (5., 14.)]);
        }
        Icon::CutLine => {
            i.dashes();
            i.dot((12., 12.), 4.6);
        }
        Icon::Eye | Icon::EyeOff => {
            i.curve((2., 12.), (6.5, 4.5), (17.5, 4.5), (22., 12.));
            i.curve((2., 12.), (6.5, 19.5), (17.5, 19.5), (22., 12.));
            if icon == Icon::Eye {
                i.dot((12., 12.), 3.2);
            } else {
                i.line(&[(4., 20.5), (20., 3.5)]);
            }
        }
        Icon::Tiles => {
            for (x, y) in [(3.5, 3.5), (13.5, 3.5), (3.5, 13.5), (13.5, 13.5)] {
                i.rect((x, y), (x + 7., y + 7.));
            }
        }
        Icon::List => {
            for y in [5., 12., 19.] {
                i.dot((4.5, y), 1.7);
                i.line(&[(9., y), (21., y)]);
            }
        }
        Icon::AllLines => {
            i.rect((3., 3.), (21., 21.));
            i.rect((8.5, 8.5), (15.5, 15.5));
        }
        Icon::EdgeOnly => i.rect((3., 3.), (21., 21.)),
        Icon::NoCut => {
            i.dashes();
            i.line(&[(3., 21.), (21., 3.)]);
        }
        Icon::Unplugged | Icon::Plugged => {
            // Tomada em pé: os pinos entram na base ou ficam soltos dela.
            let lift = if icon == Icon::Plugged { 3.5 } else { 0. };
            i.line(&[(12., 1.5), (12., 4. + lift)]);
            i.block((7., 4. + lift), (17., 9.5 + lift));
            for x in [9.5, 14.5] {
                i.line(&[(x, 9.5 + lift), (x, 13.)]);
            }
            i.closed(&[(5., 17.), (19., 17.), (19., 22.), (5., 22.)]);
            if icon == Icon::Plugged {
                i.block((5., 13.), (19., 22.));
            }
        }
        Icon::Simulated => {
            i.dashes();
            i.fill(&[(9., 7.), (17., 12.), (9., 17.)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    #[rustfmt::skip]
    const ALL: &[Icon] = &[
        Icon::New, Icon::Open, Icon::Save, Icon::Print, Icon::Cut, Icon::Copy, Icon::Paste,
        Icon::Undo, Icon::Redo, Icon::SelectAll, Icon::Deselect, Icon::ByColor, Icon::Fit,
        Icon::ZoomArea, Icon::Search, Icon::ZoomDrag, Icon::Pan, Icon::Settings, Icon::Theme, Icon::Plus,
        Icon::Minus,
        Icon::Close, Icon::Down, Icon::Right, Icon::Float, Icon::Dock, Icon::Lock, Icon::Unlock, Icon::Group, Icon::Ungroup, Icon::Front, Icon::Back,
        Icon::Duplicate, Icon::Union, Icon::Flip, Icon::Delete, Icon::Select, Icon::Lasso,
        Icon::Dropper, Icon::Edit, Icon::Rect, Icon::Rounded, Icon::Ellipse, Icon::Star,
        Icon::Polygon, Icon::Line, Icon::Polyline, Icon::Curve, Icon::Arc, Icon::Pencil,
        Icon::Smooth, Icon::Text, Icon::Knife, Icon::Eraser, Icon::Note, Icon::Sheet,
        Icon::Guides, Icon::Marks, Icon::Fill, Icon::Outline, Icon::Lettering, Icon::Adjust,
        Icon::Position, Icon::Combine, Icon::Parallel, Icon::Repeat, Icon::Nodes, Icon::Trace,
        Icon::Photo, Icon::Sketch, Icon::Layers, Icon::Nest, Icon::Card, Icon::Toolbox,
        Icon::More, Icon::Mounting, Icon::Split, Icon::Table, Icon::Gems, Icon::Bend,
        Icon::AlignLeft, Icon::AlignCenter, Icon::AlignRight, Icon::AlignTop, Icon::AlignMiddle, Icon::AlignBottom,
        Icon::CenterBoth, Icon::SpaceAcross, Icon::SpaceDown, Icon::CenterSheet, Icon::Resize, Icon::Move,
        Icon::Rotate, Icon::Shear, Icon::FlipDown, Icon::ArrowLeft, Icon::ArrowRight, Icon::ArrowUp,
        Icon::ArrowDown, Icon::Subtract, Icon::SubtractAll, Icon::Intersect, Icon::Keep, Icon::Divide,
        Icon::Exclude, Icon::JoinHoles, Icon::SplitHoles, Icon::DetachLines, Icon::Outside, Icon::Inside,
        Icon::CornerSharp, Icon::CornerRound, Icon::CornerCut, Icon::CapFlat, Icon::CapRound, Icon::CapSquare,
        Icon::OverFill, Icon::UnderFill, Icon::Directions, Icon::Rows, Icon::Ring, Icon::Measure,
        Icon::Along, Icon::FillSheet, Icon::TextLeft, Icon::TextCenter, Icon::TextRight, Icon::TextJustify,
        Icon::Spelling, Icon::Solid, Icon::Gradient, Icon::Texture,
        Icon::Gray, Icon::Hue, Icon::Light, Icon::Gamma, Icon::Invert, Icon::Sepia,
        Icon::Balance, Icon::Shadow, Icon::Puzzle, Icon::Relief, Icon::Code, Icon::Glyphs, Icon::TypeMaker, Icon::Person, Icon::Wand, Icon::Brush, Icon::CutLine, Icon::Eye, Icon::EyeOff, Icon::Tiles, Icon::List,
        Icon::AllLines, Icon::EdgeOnly, Icon::NoCut, Icon::Unplugged, Icon::Plugged, Icon::Simulated,
    ];
    fn shapes(size: egui::Vec2, draw: impl Fn(&Painter)) -> (egui::Context, egui::FullOutput) {
        let ctx = egui::Context::default();
        // Os discos prontos moram na textura, que esta pintura simples não lê.
        ctx.tessellation_options_mut(|o| o.prerasterized_discs = false);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            draw(&ctx.layer_painter(egui::LayerId::background()))
        });
        (ctx, out)
    }
    /// Pinta as formas em uma imagem, triângulo por triângulo, sem placa de vídeo.
    fn picture(size: [u32; 2], back: Color32, draw: impl Fn(&Painter)) -> image::RgbaImage {
        let area = vec2(size[0] as f32, size[1] as f32);
        let (ctx, out) = shapes(area, draw);
        let mut img = image::RgbaImage::from_pixel(size[0], size[1], image::Rgba(back.to_array()));
        for part in ctx.tessellate(out.shapes, 1.) {
            let egui::epaint::Primitive::Mesh(mesh) = part.primitive else {
                continue;
            };
            for t in mesh.indices.chunks(3) {
                let v = [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize]);
                let [a, b, c] = v.map(|v| v.pos);
                let full = (b - a).rot90().dot(c - a);
                if full.abs() < 1e-6 {
                    continue;
                }
                let r = Rect::from_points(&[a, b, c]);
                for y in r.top().max(0.) as u32..(r.bottom().ceil() as u32).min(size[1]) {
                    for x in r.left().max(0.) as u32..(r.right().ceil() as u32).min(size[0]) {
                        let q = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                        let k = [(b, c), (c, a), (a, b)]
                            .map(|(m, n)| (n - m).rot90().dot(q - m) / full);
                        // A borda comum pertence a um só triângulo.
                        if k.iter().any(|w| !(0. ..=1.).contains(w)) || k[0] == 0. {
                            continue;
                        }
                        let mix = |n: usize| -> f32 {
                            (0..3).map(|i| f32::from(v[i].color[n]) * k[i]).sum()
                        };
                        let alpha = mix(3) / 255.;
                        let p = img.get_pixel_mut(x, y);
                        for n in 0..3 {
                            p.0[n] = (mix(n) + f32::from(p.0[n]) * (1. - alpha)).min(255.) as u8;
                        }
                    }
                }
            }
        }
        img
    }

    #[test]
    fn every_icon_stays_inside_its_cell() -> anyhow::Result<()> {
        let mut seen = std::collections::HashMap::new();
        let mut counts = Vec::new();
        for &icon in ALL {
            for size in [16., 20., 32.] {
                let cell = Rect::from_min_size(Pos2::new(8., 8.), vec2(size, size));
                let (_, out) = shapes(vec2(60., 60.), |p| {
                    paint(p, cell.center(), size, icon, Color32::WHITE)
                });
                assert!(!out.shapes.is_empty(), "{icon:?}");
                for s in &out.shapes {
                    let r = s.shape.visual_bounding_rect();
                    assert!(cell.expand(0.8).contains_rect(r), "{icon:?} {size} {r:?}");
                }
            }
            let small = picture([16, 16], Color32::WHITE, |p| {
                paint(p, Pos2::new(8., 8.), 16., icon, Color32::BLACK)
            });
            let dark = small.pixels().filter(|p| p.0[0] < 128).count();
            counts.push((icon, dark));
            if let Some(other) = seen.insert(small.into_raw(), icon) {
                panic!("{icon:?} igual a {other:?}");
            }
        }
        // Prancha para conferir com os olhos, nos dois temas.
        let cols = 13;
        let rows = ALL.len().div_ceil(cols) as u32;
        let (w, h) = (cols as u32 * 100, rows * 44);
        let mut sheet = image::RgbaImage::new(w, h * 2);
        for (k, c) in [&crate::theme::CLARO, &crate::theme::ESCURO]
            .into_iter()
            .enumerate()
        {
            let part = picture([w, h], c.painel, |p| {
                for (n, &icon) in ALL.iter().enumerate() {
                    let at = vec2((n % cols) as f32 * 100., (n / cols) as f32 * 44. + 22.);
                    for (x, size) in [(16., 16.), (42., 20.), (76., 32.)] {
                        paint(p, at.to_pos2() + vec2(x, 0.), size, icon, c.tinta);
                    }
                }
            });
            image::imageops::replace(&mut sheet, &part, 0, i64::from(h) * k as i64);
        }
        std::fs::create_dir_all("target")?;
        sheet.save("target/icones.png")?;
        for (icon, dark) in counts {
            assert!((5..170).contains(&dark), "{icon:?} {dark}");
        }
        Ok(())
    }
}
