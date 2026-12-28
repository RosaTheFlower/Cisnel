// SPDX-License-Identifier: GPL-3.0-or-later
//! Todos os desenhos da interface, em grade de 24, uma cor e traço de 1,7.
//! Pontas e cantos arredondados. Parte cheia só onde ela diz algo.
use eframe::egui::{Color32, Mesh, Painter, Pos2, Shape, Stroke, vec2};
use geo::TriangulateEarcut;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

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
    Tool,
    History,
    Help,
    ArcBend,
    Wave,
    Zigzag,
    Trace,
    Photo,
    Info,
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
    // Pranchetas, conversor e Avançado
    Board,
    Convert,
    Bucket,
    Stamp,
    Smudge,
    Blur,
    Burn,
    Marquee,
    MarqueeOval,
    Mask,
    Clip,
    Folder,
    Effects,
    MergeDown,
    PolyLasso,
    MagnetLasso,
    QuickSelect,
    Crop,
    Heal,
    HealFrom,
    RedEye,
    Liquify,
    Sharpen,
    Sponge,
    PastBrush,
    MagicEraser,
    ColorEraser,
    Play,
    Pause,
    Loop,
    Keyboard,
}

/// Os desenhos: uma linha por ícone, com o nome e os traços. `!` marca parte cheia.
const DRAWINGS: &str = include_str!("icons.txt");
const WEIGHT: f32 = 1.7;

/// Um traço já em pontos, na grade de 24.
struct Part {
    points: Vec<[f32; 2]>,
    closed: bool,
    /// Triângulos da parte cheia.
    fill: Vec<u32>,
}
thread_local! {
    static READY: RefCell<HashMap<Icon, Rc<[Part]>>> = RefCell::default();
}

fn parts(icon: Icon) -> Rc<[Part]> {
    READY.with_borrow_mut(|ready| {
        let new = || {
            let name = format!("{icon:?}");
            DRAWINGS
                .lines()
                .find_map(|line| line.split_once(' ').filter(|(n, _)| *n == name))
                .map_or_else(Vec::new, |(_, d)| d.split('|').flat_map(read).collect())
                .into()
        };
        ready.entry(icon).or_insert_with(new).clone()
    })
}
fn read(d: &str) -> Vec<Part> {
    let (full, d) = d.strip_prefix('!').map_or((false, d), |d| (true, d));
    let mut out: Vec<Part> = Vec::new();
    let Ok(path) = kurbo::BezPath::from_svg(d) else {
        return out;
    };
    // Um vigésimo de unidade não se nota nem no ícone de 48.
    kurbo::flatten(path, 0.03, |e| match e {
        kurbo::PathEl::MoveTo(p) => out.push(Part {
            points: vec![[p.x as f32, p.y as f32]],
            closed: false,
            fill: Vec::new(),
        }),
        kurbo::PathEl::LineTo(p) => {
            if let Some(part) = out.last_mut() {
                part.points.push([p.x as f32, p.y as f32]);
            }
        }
        kurbo::PathEl::ClosePath => {
            if let Some(part) = out.last_mut() {
                part.closed = true;
            }
        }
        _ => {}
    });
    for part in &mut out {
        // Pontos repetidos deixariam farpas na borda.
        part.points
            .dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.02);
        if part.closed
            && part.points.len() > 2
            && let (Some(a), Some(b)) = (part.points.first(), part.points.last())
            && (a[0] - b[0]).hypot(a[1] - b[1]) < 0.02
        {
            part.points.pop();
        }
        if full {
            let ring = part.points.iter().map(|&[x, y]| (x, y)).collect();
            let area = geo::Polygon::<f32>::new(ring, vec![]);
            let cut = area.earcut_triangles_raw();
            // O corte devolve os pontos dele, com o primeiro repetido no fim.
            let n = part.points.len();
            part.fill = (cut.triangle_indices.iter())
                .map(|&i| (i % n) as u32)
                .collect();
        }
    }
    out.retain(|p| p.points.len() > 1);
    out
}

pub(crate) fn paint(p: &Painter, center: Pos2, size: f32, icon: Icon, ink: Color32) {
    let origin = center - vec2(size, size) / 2.;
    let unit = size / 24.;
    // Abaixo de um ponto e pouco o traço some nas telas comuns.
    let stroke = Stroke::new((WEIGHT * unit).max(1.2), ink);
    for part in parts(icon).iter() {
        let points: Vec<_> = (part.points.iter())
            .map(|&[x, y]| origin + vec2(x, y) * unit)
            .collect();
        if !part.fill.is_empty() {
            let mut mesh = Mesh::default();
            for &at in &points {
                mesh.colored_vertex(at, ink);
            }
            mesh.indices.clone_from(&part.fill);
            p.add(mesh);
        }
        if part.closed {
            // O traço por cima arredonda e suaviza a borda da parte cheia.
            p.add(Shape::closed_line(points, stroke));
            continue;
        }
        let ends = [points[0], points[points.len() - 1]];
        if points.len() == 2 {
            // Trecho reto sozinho: o egui o alinha aos pontos da tela.
            p.line_segment(ends, stroke);
        } else {
            p.add(Shape::line(points, stroke));
        }
        for end in ends {
            p.circle_filled(end, stroke.width / 2., ink);
        }
    }
}

impl Icon {
    pub(crate) fn named(name: &str) -> Option<Self> {
        ALL.iter().copied().find(|i| format!("{i:?}") == name)
    }
}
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
    Icon::Photo, Icon::Info, Icon::Sketch, Icon::Layers, Icon::Nest, Icon::Card, Icon::Toolbox,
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
    Icon::Board, Icon::Convert, Icon::Bucket, Icon::Stamp, Icon::Smudge, Icon::Blur, Icon::Burn, Icon::Marquee, Icon::MarqueeOval, Icon::Mask, Icon::Clip, Icon::Folder, Icon::Effects, Icon::MergeDown, Icon::PolyLasso, Icon::MagnetLasso, Icon::QuickSelect, Icon::Crop, Icon::Heal, Icon::HealFrom, Icon::RedEye, Icon::Liquify, Icon::Sharpen, Icon::Sponge, Icon::PastBrush, Icon::MagicEraser, Icon::ColorEraser, Icon::Play, Icon::Pause, Icon::Loop, Icon::Keyboard, Icon::Tool, Icon::History, Icon::Help, Icon::ArcBend, Icon::Wave, Icon::Zigzag,
];

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Rect};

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
