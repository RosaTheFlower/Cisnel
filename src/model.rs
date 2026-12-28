// SPDX-License-Identifier: GPL-3.0-or-later
use crate::curves::Contour;
use anyhow::{Context, Result, bail, ensure};
use geo::{BooleanOps, Buffer, LineString, MultiPolygon, Polygon, Simplify};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

pub type Pt = [f64; 2];
pub type Path = Vec<Pt>;
pub type Color = [u8; 3];
pub const INK: Color = [26, 64, 74];
pub const TEAL: Color = [0, 147, 139];
pub const COLORS: [Color; 12] = [
    INK,
    TEAL,
    [87, 187, 157],
    [178, 211, 132],
    [251, 188, 73],
    [233, 104, 69],
    [192, 54, 82],
    [247, 163, 183],
    [143, 100, 187],
    [83, 119, 204],
    [20, 24, 33],
    [255; 3],
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Cut,
    Score,
    Draw,
    Print,
}
impl Action {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cut => "Cortar",
            Self::Score => "Vincar",
            Self::Draw => "Desenhar",
            Self::Print => "Imprimir",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Lettering {
    #[serde(default)]
    pub style: crate::typography::TextStyle,
    pub content: String,
    pub font: String,
    pub height: f64,
    /// Corpo da letra em pontos. Sem ele, vale a altura do bloco (projetos antigos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Appearance {
    pub gradient_angle: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radial_gradient: Option<[f64; 4]>,
    pub dash: [f32; 2],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dash_tail: Vec<f32>,
    pub opacity: u8,
    pub fill_opacity: u8,
    pub stroke_opacity: u8,
    pub edge: Option<Color>,
    pub width: f32,
    pub gradient: Option<Color>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gradient_stops: Vec<(f32, Color)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gradient_alpha: Vec<u8>,
    pub dashed: bool,
    /// Ponta: 0 reta, 1 redonda, 2 quadrada.
    #[serde(skip_serializing_if = "plain")]
    pub cap: u8,
    /// Canto: 0 vivo, 1 redondo, 2 chanfrado.
    #[serde(skip_serializing_if = "plain")]
    pub join: u8,
    /// Desenha a linha atrás do preenchimento.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub behind: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<crate::shadow::Shadow>,
}
fn plain(v: &u8) -> bool {
    *v == 0
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            gradient_angle: 0.,
            radial_gradient: None,
            dash: [3., 2.],
            dash_tail: Vec::new(),
            opacity: 100,
            fill_opacity: 100,
            stroke_opacity: 100,
            edge: None,
            width: 0.2,
            gradient: None,
            gradient_stops: Vec::new(),
            gradient_alpha: Vec::new(),
            dashed: false,
            cap: 0,
            join: 0,
            behind: false,
            shadow: None,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Shape {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embroidery_thread: Option<u32>,
    #[serde(default)]
    pub appearance: Appearance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raster: Option<std::sync::Arc<crate::picture::Picture>>,
    /// A imagem antes de receber uma cor, para ela poder voltar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undyed: Option<std::sync::Arc<crate::picture::Picture>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Lettering>,
    #[serde(default)]
    pub no_print: bool,
    pub name: String,
    /// Bézier source when present. Each contour has a corresponding flattened
    /// path for preview, clipping, and machines that only support straight moves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<Contour>,
    pub paths: Vec<Path>,
    /// Giro acumulado em graus, em sentido horário. Só orienta “Girar para”.
    #[serde(default, skip_serializing_if = "upright")]
    pub angle: f64,
    pub color: Color,
    pub fill: bool,
    pub action: Action,
    #[serde(default)]
    pub send_outline: bool,
    #[serde(default)]
    pub send_holder: u8,
    pub layer: u32,
    pub group: u32,
    /// Child IDs are scoped to their parent, outermost first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subgroups: Vec<u32>,
    pub hidden: bool,
    pub locked: bool,
    /// Imagem ou padrão que preenche a forma.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<std::sync::Arc<crate::paper::Paper>>,
    /// O arquivo de onde a foto veio, com os metadados.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<std::sync::Arc<crate::origin::Origin>>,
    /// Forma pronta, com os valores que ainda podem mudar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<crate::figures::Figure>,
    /// Resultado de Unir e das outras contas entre peças.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joined: bool,
    /// Vinculada dentro de outra forma do mesmo grupo.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inside: bool,
    /// Estilos de linha de trechos que não seguem o da peça. Veja `looks.rs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<crate::looks::LineLook>,
    /// A cor que havia dentro antes de a linha ser aberta. Volta quando ela fecha.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hollow: Option<Color>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guides {
    pub lines: [Vec<f64>; 2],
    pub hidden: bool,
    pub locked: bool,
    pub ignore: bool,
}
impl Guides {
    pub fn closest(&self, axis: usize, x: f64, tol: f64) -> Option<(usize, f64)> {
        if self.hidden {
            return None;
        }
        self.lines[axis]
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, v)| (x - v).abs() <= tol)
            .min_by(|(_, a), (_, b)| (x - a).abs().total_cmp(&(x - b).abs()))
    }
    pub fn align(&self, axis: usize, values: &[f64], tol: f64) -> Option<f64> {
        if self.ignore {
            return None;
        }
        values
            .iter()
            .filter_map(|&x| self.closest(axis, x, tol).map(|(_, v)| v - x))
            .min_by(|a, b| a.abs().total_cmp(&b.abs()))
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Registration {
    pub inset: [f64; 4],
    pub length: f64,
    pub width: f32,
    /// Quatro marcas em L. Falso mantém o quadrado e dois L das máquinas anteriores.
    pub four: bool,
}
impl Default for Registration {
    fn default() -> Self {
        Self {
            inset: [10.; 4],
            length: 20.,
            width: 0.5,
            four: false,
        }
    }
}
/// O que a sangria usa quando é ligada.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bleed {
    /// Largura, em mm.
    pub width: f64,
    /// Vale também para as formas. Sem isto, só para as imagens.
    pub shapes: bool,
}
impl Default for Bleed {
    fn default() -> Self {
        Self {
            width: 1.27,
            shapes: true,
        }
    }
}
impl Bleed {
    pub(crate) fn plain(&self) -> bool {
        *self == Self::default()
    }
    /// Um arquivo mexido à mão não pode pedir uma sangria impossível.
    pub fn safe(self) -> Self {
        let width = if self.width.is_finite() {
            self.width.clamp(0.1, 20.)
        } else {
            Self::default().width
        };
        Self { width, ..self }
    }
}
/// Linha mais fina que isto é só a de corte, e não um contorno desenhado. Em mm.
const DRAWN: f32 = 0.5;
impl Shape {
    /// A peça alargada em `radius` mm, na cor que ela tem na beirada.
    fn bled(&self, radius: f64, shapes: bool) -> Option<Self> {
        let picture = self.raster.is_some();
        if !picture && !(shapes && self.paths.iter().all(closed)) {
            return None;
        }
        let look = &self.appearance;
        let line = if picture || self.fill {
            look.edge
        } else {
            (look.width >= DRAWN).then_some(self.color)
        };
        // Com contorno, é a cor dele que continua para fora, e não o que está dentro.
        let line = line.filter(|_| look.width > 0. && look.stroke_opacity > 0 && !look.dashed);
        if line.is_none() && picture {
            return self.picture_bleed(radius);
        }
        if line.is_none() && !self.fill {
            return None;
        }
        let area = self.drawn().polygons();
        let mut wide = area.buffer(radius);
        if !self.fill && !picture {
            // Dentro de uma forma vazia não entra tinta.
            wide = geo::BooleanOps::difference(&wide, &area);
        }
        let mut out = self.clone();
        out.paths = rings(&wide);
        out.raster = None;
        out.image_field = None;
        out.text = None;
        out.curves.clear();
        out.looks.clear();
        out.fill = true;
        out.action = Action::Print;
        out.name = "Sangria".into();
        out.appearance.shadow = None;
        if let Some(color) = line {
            out.color = color;
            out.paper = None;
            out.appearance = Appearance {
                opacity: look.opacity,
                fill_opacity: look.stroke_opacity,
                ..Default::default()
            };
        }
        out.appearance.edge = None;
        (!out.paths.is_empty()).then_some(out)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Doc {
    /// As camadas da aba Avançado, só enquanto ela está aberta. Fora dela, são peças.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<std::sync::Arc<crate::arte::Art>>,
    /// Resolução escolhida no Avançado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art_dpi: Option<u32>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub group_names: crate::arte::objects::Names,
    /// A pessoa pediu para o Verificador de Corte não avisar neste projeto.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unchecked: bool,
    /// A máquina para nos espaços das linhas tracejadas.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_dash: bool,
    /// As outras pranchetas do projeto. Veja `boards.rs`.
    #[serde(default, skip_serializing_if = "crate::boards::Boards::single")]
    pub boards: crate::boards::Boards,
    #[serde(default)]
    pub registration_settings: Registration,
    #[serde(default)]
    pub guides: Guides,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub layer_names: std::collections::BTreeMap<u32, String>,
    pub size: Pt,
    #[serde(deserialize_with = "load_project_shapes")]
    pub shapes: Vec<Shape>,
    pub marks: bool,
    /// Sangria de impressão em mm. O corte não muda.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bleed: Option<f64>,
    /// Ajustes da sangria, que ficam mesmo com ela desligada.
    #[serde(default, skip_serializing_if = "Bleed::plain")]
    pub bleed_keep: Bleed,
    pub material: String,
    pub pressure: u8,
    #[serde(serialize_with = "crate::speed::save")]
    pub speed: f64,
    pub passes: u8,
    pub blade: u8,
}
pub(crate) fn load_project_shapes<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<Vec<Shape>, D::Error> {
    let mut shapes = Vec::<Shape>::deserialize(reader)?;
    for shape in &mut shapes {
        if shape.embroidery_thread.is_none() && shape.raster.is_none() && shape.text.is_none() {
            // Earlier projects only recorded the original thread number in the name.
            shape.embroidery_thread = shape
                .name
                .strip_prefix("Bordado • fio ")
                .and_then(|number| number.parse::<u32>().ok())
                .filter(|&id| id > 0);
        }
    }
    Ok(shapes)
}
impl Default for Doc {
    fn default() -> Self {
        Self {
            unchecked: false,
            follow_dash: false,
            art: None,
            art_dpi: None,
            group_names: Default::default(),
            boards: Default::default(),
            bleed: None,
            bleed_keep: Default::default(),
            layer_names: Default::default(),
            guides: Default::default(),
            registration_settings: Default::default(),
            size: [304.8; 2],
            shapes: vec![],
            marks: false,
            material: "Vinil".into(),
            pressure: 10,
            speed: 5.,
            passes: 1,
            blade: 1,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub min: Pt,
    pub max: Pt,
}
impl Bounds {
    pub fn center(self) -> Pt {
        std::array::from_fn(|i| (self.min[i] + self.max[i]) / 2.)
    }
    pub fn size(self) -> Pt {
        std::array::from_fn(|i| self.max[i] - self.min[i])
    }
    pub fn with(self, p: Pt) -> Self {
        Self {
            min: std::array::from_fn(|i| self.min[i].min(p[i])),
            max: std::array::from_fn(|i| self.max[i].max(p[i])),
        }
    }
    pub fn pad(self, d: f64) -> Self {
        Self {
            min: self.min.map(|x| x - d),
            max: self.max.map(|x| x + d),
        }
    }
    pub fn contains(self, p: Pt) -> bool {
        (0..2).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i])
    }
    pub fn rect(self) -> Path {
        let [x, y] = self.min;
        let [r, b] = self.max;
        vec![[x, y], [r, y], [r, b], [x, b], [x, y]]
    }
    pub fn between(a: Pt, b: Pt) -> Self {
        Self {
            min: [a[0].min(b[0]), a[1].min(b[1])],
            max: [a[0].max(b[0]), a[1].max(b[1])],
        }
    }
}
pub fn bounds<'a>(items: impl IntoIterator<Item = &'a Shape>) -> Option<Bounds> {
    let mut b: Option<Bounds> = None;
    let mut add = |p: Pt| {
        b = Some(match b {
            Some(b) => b.with(p),
            None => Bounds { min: p, max: p },
        })
    };
    for s in items {
        match s.extent() {
            // Uma imagem mede só o que tem desenho.
            Some(points) => points.into_iter().for_each(&mut add),
            None => s.paths.iter().flatten().copied().for_each(&mut add),
        }
    }
    b
}
pub(crate) fn path_bounds(path: &Path) -> Option<Bounds> {
    let &p = path.first()?;
    let one = Bounds { min: p, max: p };
    Some(path.iter().fold(one, |b, &p| b.with(p)))
}
pub fn distance(a: Pt, b: Pt) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn upright(angle: &f64) -> bool {
    *angle == 0.
}
/// Leva o ângulo a 0..360 e remove o resíduo de idas e voltas.
pub fn turn_angle(degrees: f64) -> f64 {
    let v = (degrees.rem_euclid(360.) * 1e8).round() / 1e8;
    if v >= 360. { 0. } else { v }
}
pub fn closed(p: &Path) -> bool {
    p.len() > 3 && p.first() == p.last()
}
pub fn radial(b: Bounds, n: usize, star: bool) -> Path {
    let [x, y] = b.center();
    let [w, h] = b.size();
    let mut p: Path = (0..n)
        .map(|i| {
            let t = TAU * i as f64 / n as f64;
            let k = if star && i % 2 == 1 { 0.24 } else { 0.5 };
            [x + k * w * t.sin(), y - k * h * t.cos()]
        })
        .collect();
    p.push(p[0]);
    p
}
impl Shape {
    pub fn new(name: &str, paths: Vec<Path>, color: Color) -> Self {
        let fill = paths.iter().all(closed);
        Self {
            embroidery_thread: None,
            name: name.into(),
            appearance: Default::default(),
            raster: None,
            photo: None,
            undyed: None,
            image_field: None,
            text: None,
            no_print: false,
            curves: vec![],
            paths,
            angle: 0.,
            color,
            fill,
            action: Action::Cut,
            send_outline: false,
            send_holder: 0,
            layer: 1,
            group: 0,
            subgroups: Vec::new(),
            hidden: false,
            locked: false,
            paper: None,
            figure: None,
            joined: false,
            inside: false,
            looks: Vec::new(),
            hollow: None,
        }
    }
    pub fn from_curves(name: &str, curves: Vec<Contour>, color: Color) -> Self {
        let mut shape = Self::new(name, curves.iter().map(Contour::flatten).collect(), color);
        shape.curves = curves;
        shape
    }
    pub fn make_editable(&mut self) {
        if self.curves.is_empty() && self.raster.is_none() {
            self.curves = self.paths.iter().map(Contour::from_path).collect();
        }
    }
    pub fn rebuild_paths(&mut self) {
        if !self.curves.is_empty() {
            self.paths = self.curves.iter().map(Contour::flatten).collect();
        }
    }
    pub fn append_paths(&mut self, mut other: Shape) {
        self.take_looks(&mut other);
        if !self.curves.is_empty() || !other.curves.is_empty() {
            if self.curves.is_empty() {
                self.curves
                    .extend(self.paths.iter().map(Contour::from_path));
            }
            if other.curves.is_empty() {
                self.curves
                    .extend(other.paths.iter().map(Contour::from_path));
            } else {
                self.curves.append(&mut other.curves);
            }
        }
        self.paths.append(&mut other.paths);
    }
    pub fn bbox(&self) -> Bounds {
        bounds([self]).unwrap()
    }
    pub fn transform(&mut self, f: impl Fn(Pt) -> Pt) {
        if let Some(paper) = &mut self.paper {
            std::sync::Arc::make_mut(paper).follow(&f);
        }
        if let Some(figure) = &mut self.figure {
            figure.frame = figure.frame.map(&f);
        }
        if !self.curves.is_empty() {
            for contour in &mut self.curves {
                for node in &mut contour.nodes {
                    node.transform(&f);
                }
            }
            self.rebuild_paths();
            return;
        }
        for p in self.paths.iter_mut().flatten() {
            *p = f(*p);
        }
    }
    pub fn translate(&mut self, [dx, dy]: Pt) {
        self.transform(|[x, y]| [x + dx, y + dy]);
    }
    pub fn rotate(&mut self, [cx, cy]: Pt, degrees: f64) {
        let (s, c) = degrees.to_radians().sin_cos();
        self.angle = turn_angle(self.angle + degrees);
        self.transform(|[x, y]| {
            [
                cx + c * (x - cx) - s * (y - cy),
                cy + s * (x - cx) + c * (y - cy),
            ]
        });
    }
    pub fn polygons(&self) -> MultiPolygon<f64> {
        let paths = self.art_paths();
        // Milhares de pedras soltas não entram na conta: só o que se toca precisa dela.
        let (alone, mixed) = crate::combine::apart(paths.iter().filter(|p| closed(p)));
        let mut out = MultiPolygon(alone);
        if !mixed.is_empty() {
            let made = MultiPolygon(mixed).union_with_fill_rule(
                &MultiPolygon::<f64>(vec![]),
                geo::algorithm::bool_ops::FillRule::EvenOdd,
            );
            out.0.extend(made.0);
        }
        out
    }
    pub fn hit(&self, point: Pt, tol: f64) -> bool {
        if !self.bbox().pad(tol).contains(point) {
            return false;
        }
        let [x, y] = point;
        let mut inside = false;
        for path in self.art_paths().iter() {
            for edge in path.windows(2) {
                let [[a, b], [c, d]] = [edge[0], edge[1]];
                let (u, v) = (c - a, d - b);
                let t = (((x - a) * u + (y - b) * v) / (u * u + v * v).max(1e-12)).clamp(0., 1.);
                if distance(point, [a + u * t, b + v * t]) < tol {
                    return true;
                }
                if (self.fill || self.raster.is_some())
                    && closed(path)
                    && (b > y) != (d > y)
                    && x < a + (y - b) * u / v
                {
                    inside = !inside
                }
            }
        }
        inside
    }
    pub fn simplify(&mut self, tol: f64) {
        self.curves.clear();
        self.text = None;
        for p in &mut self.paths {
            let line = LineString::from(p.clone()).simplify(tol);
            if line.0.len() >= if closed(p) { 4 } else { 2 } {
                *p = line.0.into_iter().map(|c| [c.x, c.y]).collect();
            }
        }
    }
}
pub fn rings(polys: &MultiPolygon<f64>) -> Vec<Path> {
    polys
        .iter()
        .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
        .filter(|l| l.0.len() >= 4)
        .map(|l| l.0.iter().map(|c| [c.x, c.y]).collect())
        .collect()
}
/// Contorno que envolve as peças, afastado por `offset`.
pub fn combine(input: &[Shape], op: &str, offset: f64) -> Result<Shape> {
    ensure!(
        !input.is_empty() && input.iter().all(|s| s.paths.iter().any(closed)),
        "Selecione contornos fechados"
    );
    let mut shape = input[0].drawn().into_owned();
    shape.appearance.gradient = None;
    shape.appearance.radial_gradient = None;
    shape.appearance.gradient_stops.clear();
    shape.appearance.gradient_alpha.clear();
    let mut poly = crate::combine::unite(input.iter().map(crate::combine::solid).collect());
    let mut from = crate::combine::Source::of(input);
    if offset != 0. {
        poly = poly.buffer(offset);
        from = Default::default();
    }
    from.put(&mut shape, &poly);
    shape.fill = false;
    shape.color = INK;
    shape.group = 0;
    shape.subgroups.clear();
    shape.paper = None;
    shape.inside = false;
    shape.joined = false;
    shape.name = op.into();
    ensure!(!shape.paths.is_empty(), "Resultado vazio");
    Ok(shape)
}
/// Contorno externo (`distance` positivo) ou interno, com canto vivo ou redondo.
#[cfg(test)]
pub fn offset_shape(input: &[Shape], distance: f64, round: bool, limit: f64) -> Result<Shape> {
    let corners = crate::border::Corners {
        round,
        calm: None,
        limit,
    };
    crate::border::offset(input, distance, corners)
}
pub fn stones(shapes: &[Shape], diameter: f64, gap: f64) -> Result<Shape> {
    let mut paths = vec![];
    for path in shapes.iter().flat_map(|s| &s.paths) {
        let length: f64 = path.windows(2).map(|p| distance(p[0], p[1])).sum();
        if length < diameter {
            continue;
        }
        let count = (length / (diameter + gap)).floor().max(1.);
        let step = length / count;
        let mut next = 0.;
        for e in path.windows(2) {
            let len = distance(e[0], e[1]);
            if len < 1e-6 {
                continue;
            }
            while next < len - 1e-7 {
                ensure!(paths.len() < 10000, "Limite de 10.000 pedras");
                let center = std::array::from_fn(|i| e[0][i] + (e[1][i] - e[0][i]) * next / len);
                paths.push(radial(
                    Bounds {
                        min: center,
                        max: center,
                    }
                    .pad(diameter / 2.),
                    24,
                    false,
                ));
                next += step;
            }
            next -= len;
        }
    }
    ensure!(!paths.is_empty(), "Contorno pequeno demais");
    Ok(Shape::new("Strass", paths, TEAL))
}
impl Doc {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.size.iter().all(|x| (1.0..=10000.).contains(x)),
            "Página inválida"
        );
        self.check_boards()?;
        if let Some(art) = &self.art {
            art.validate(self.size)?;
        }
        for s in &self.shapes {
            if let Some(field) = &s.image_field {
                ensure!(
                    s.raster.is_some() && !field.trim().is_empty() && !field.contains(['{', '}']),
                    "Campo de imagem inválido."
                );
            }
            ensure!(s.angle.is_finite(), "Ângulo da peça inválido");
            ensure!(s.send_holder <= 2, "Suporte da peça inválido");
            ensure!(
                s.subgroups.len() < 64 && !s.subgroups.contains(&0),
                "Hierarquia de grupos inválida"
            );
            if !s.curves.is_empty() {
                ensure!(
                    s.raster.is_none()
                        && s.curves.len() == s.paths.len()
                        && s.curves.iter().all(Contour::valid),
                    "Curva Bézier inválida"
                );
                for (curve, path) in s.curves.iter().zip(&s.paths) {
                    let points = curve.flatten();
                    ensure!(
                        points.len() == path.len()
                            && points
                                .iter()
                                .zip(path)
                                .all(|(&a, &b)| distance(a, b) < 0.00001),
                        "Os pontos de corte divergem da curva Bézier"
                    );
                }
            }
            ensure!(
                s.appearance.gradient_angle.is_finite()
                    && s.appearance
                        .radial_gradient
                        .is_none_or(|[x, y, rx, ry]| x.is_finite()
                            && y.is_finite()
                            && x.abs() <= 10000.
                            && y.abs() <= 10000.
                            && (0.000001..=10000.).contains(&rx)
                            && (0.000001..=10000.).contains(&ry))
                    && s.appearance.gradient_stops.len() <= 64
                    && (s.appearance.gradient_alpha.is_empty()
                        || (s.appearance.gradient_alpha.len()
                            == s.appearance.gradient_stops.len() + 2
                            && s.appearance.gradient_alpha.iter().all(|&a| a <= 100)))
                    && s.appearance
                        .gradient_stops
                        .iter()
                        .all(|(v, _)| (0.0..=1.0).contains(v))
                    && s.appearance
                        .gradient_stops
                        .windows(2)
                        .all(|w| w[0].0 <= w[1].0)
                    && s.appearance.dash_tail.len() <= 62
                    && s.appearance.dash_tail.len().is_multiple_of(2)
                    && s.appearance
                        .dash
                        .iter()
                        .chain(&s.appearance.dash_tail)
                        .all(|v| (0.01..=1000.).contains(v))
                    && s.looks.iter().all(crate::looks::LineLook::valid)
                    && s.appearance.shadow.is_none_or(|w| w.valid())
                    && s.appearance.opacity <= 100
                    && s.appearance.fill_opacity <= 100
                    && s.appearance.stroke_opacity <= 100
                    && (0.0..=100.).contains(&s.appearance.width),
                "Estilo inválido"
            );
            ensure!(
                s.paper
                    .as_ref()
                    .is_none_or(|p| s.raster.is_none() && p.valid()),
                "Papel de fundo inválido"
            );
            if let Some(data) = &s.raster {
                ensure!(
                    s.paths.len() == 1 && s.paths[0].len() == 5 && closed(&s.paths[0]),
                    "Imagem sem moldura válida"
                );
                ensure!(data.valid(), "Imagem inválida");
            }
            ensure!(
                !s.paths.is_empty()
                    && s.paths
                        .iter()
                        .all(|p| p.len() >= 2 && p.iter().flatten().all(|x| x.abs() < 1e6)),
                "Geometria inválida"
            );
        }
        Ok(())
    }
    pub fn visible(&self) -> impl Iterator<Item = &Shape> {
        self.shapes.iter().filter(|s| !s.hidden)
    }
    /// Cópias alargadas de cada peça, para ficar atrás dela na impressão.
    pub fn bleed_shapes(&self) -> Vec<(usize, Shape)> {
        let Some(radius) = self.bleed.filter(|r| *r > 0.) else {
            return vec![];
        };
        self.shapes
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.hidden && !s.no_print && !self.sheltered(s))
            .filter_map(|(i, s)| Some((i, s.bled(radius, self.bleed_keep.shapes)?)))
            .collect()
    }
    /// Se a peça está dentro de outra que é pintada. A sangria dela só apareceria do lado de
    /// fora da dona, onde não é para sair nada.
    fn sheltered(&self, s: &Shape) -> bool {
        fn path(s: &Shape) -> impl Iterator<Item = u32> + '_ {
            let all = std::iter::once(s.group).chain(s.subgroups.iter().copied());
            all.filter(|&id| id != 0)
        }
        s.inside
            && s.group != 0
            && (self.shapes.iter())
                .filter(|h| !h.inside && h.group == s.group)
                .filter(|h| path(h).zip(path(s)).filter(|(a, b)| a == b).count() == path(h).count())
                .max_by_key(|h| h.subgroups.len())
                .is_some_and(|h| !h.hidden && (h.fill || h.raster.is_some()))
    }
    /// Página pronta para imprimir, com a sangria embaixo de toda a arte.
    pub fn for_print(&self) -> std::borrow::Cow<'_, Self> {
        let extra = self.bleed_shapes();
        if extra.is_empty() {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut page = self.clone();
        page.shapes.splice(0..0, extra.into_iter().map(|(_, s)| s));
        std::borrow::Cow::Owned(page)
    }
    pub fn registration_bounds(&self) -> Bounds {
        let [left, top, right, bottom] = self.registration_settings.inset;
        Bounds {
            min: [left, top],
            max: [self.size[0] - right, self.size[1] - bottom],
        }
    }
    pub fn registration_valid(&self) -> bool {
        let r = self.registration_settings;
        r.inset.iter().all(|v| (1.0..=1000.).contains(v))
            && (5.0..=100.).contains(&r.length)
            && (0.1..=2.).contains(&r.width)
            && self
                .registration_bounds()
                .size()
                .iter()
                .all(|v| *v > r.length + if r.four { r.length } else { 5. })
    }
    pub fn registration_zones(&self) -> Vec<Bounds> {
        let Bounds {
            min: [x, y],
            max: [r, b],
        } = self.registration_bounds();
        let l = self.registration_settings.length;
        let four = self.registration_settings.four;
        let first = if four { l } else { 5. };
        let mut zones = vec![
            Bounds::between([x, y], [x + first, y + first]),
            Bounds::between([r - l, y], [r, y + l]),
            Bounds::between([x, b - l], [x + l, b]),
        ];
        if four {
            zones.push(Bounds::between([r - l, b - l], [r, b]));
        }
        zones.into_iter().map(|a| a.pad(2.)).collect()
    }
    pub fn registration(&self) -> Vec<Shape> {
        if !self.marks || !self.registration_valid() {
            return vec![];
        }
        let Bounds {
            min: [x, y],
            max: [r, b],
        } = self.registration_bounds();
        let l = self.registration_settings.length;
        let mut marks = Shape::new(
            "Registro",
            vec![
                vec![[r - l, y], [r, y], [r, y + l]],
                vec![[x, b - l], [x, b], [x + l, b]],
            ],
            [0; 3],
        );
        marks.action = Action::Print;
        marks.appearance.width = self.registration_settings.width;
        if self.registration_settings.four {
            marks.paths.extend([
                vec![[x + l, y], [x, y], [x, y + l]],
                vec![[r - l, b], [r, b], [r, b - l]],
            ]);
            return vec![marks];
        }
        let mut square = Shape::new(
            "Registro",
            vec![Bounds::between([x, y], [x + 5., y + 5.]).rect()],
            [0; 3],
        );
        square.appearance.width = 0.;
        square.action = Action::Print;
        vec![marks, square]
    }
}

// Best short-side fit with 90° rotation and free-rectangle splitting.
pub fn nest(input: &mut [Shape], page: Pt, gap: f64) -> Result<()> {
    rectangular_nest(input, page, gap, &NestOptions::default())
}
fn rectangular_nest(input: &mut [Shape], page: Pt, gap: f64, options: &NestOptions) -> Result<()> {
    let mut free = vec![Bounds {
        min: [gap; 2],
        max: page,
    }];
    let mut order: Vec<_> = (0..input.len()).collect();
    order.sort_by(|&a, &b| {
        let area = |i: usize| input[i].bbox().size().iter().product::<f64>();
        area(b).total_cmp(&area(a))
    });
    for i in order {
        let s = &mut input[i];
        let mut alternatives = vec![];
        for angle in options.angles() {
            let mut candidate = s.clone();
            if angle != 0. {
                candidate.rotate(s.bbox().center(), angle)
            }
            let [w, h] = candidate.bbox().size().map(|x| x + gap);
            alternatives.push((w, h, candidate));
        }
        let mut best = None;
        let mut score = f64::INFINITY;
        for f in &free {
            let [fw, fh] = f.size();
            for &(x, y, ref candidate) in &alternatives {
                let cost = (fw - x).min(fh - y);
                if cost >= -1e-7 && cost < score {
                    score = cost;
                    best = Some((f.min, x, y, candidate));
                }
            }
        }
        let Some(([a, b], x, y, chosen)) = best else {
            bail!("Falta espaço na página")
        };
        *s = chosen.clone();
        let [left, top] = s.bbox().min;
        s.translate([a - left, b - top]);
        let (r, d) = (a + x, b + y);
        let mut next = vec![];
        for f in free {
            let [l, t] = f.min;
            let [u, v] = f.max;
            if r <= l || d <= t || a >= u || b >= v {
                next.push(f);
                continue;
            }
            if a > l {
                next.push(Bounds { max: [a, v], ..f })
            }
            if b > t {
                next.push(Bounds { max: [u, b], ..f })
            }
            if r < u {
                next.push(Bounds { min: [r, t], ..f })
            }
            if d < v {
                next.push(Bounds { min: [l, d], ..f })
            }
        }
        free = next
            .iter()
            .enumerate()
            .filter(|(idx, f)| {
                !next.iter().enumerate().any(|(j, g)| {
                    j != *idx
                        && g.contains(f.min)
                        && g.contains(f.max)
                        && (g.min != f.min || g.max != f.max || j < *idx)
                })
            })
            .map(|(_, f)| *f)
            .collect();
    }
    Ok(())
}
pub fn weed(input: &[Shape], margin: f64) -> Result<Shape> {
    let frame = bounds(input)
        .ok_or_else(|| anyhow::anyhow!("Selecione peças"))?
        .pad(margin);
    let mut paths = vec![frame.rect()];
    for axis in 0..2 {
        let mut spans: Vec<_> = input
            .iter()
            .map(|s| {
                let b = s.bbox();
                (b.min[axis], b.max[axis])
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = spans[0].1;
        for (lo, hi) in spans {
            if lo - end > 0.1 {
                let mut p = frame.min;
                let mut q = frame.max;
                p[axis] = (lo + end) / 2.;
                q[axis] = p[axis];
                paths.push(vec![p, q])
            }
            end = end.max(hi);
        }
    }
    let mut line = Shape::new("Depilação", paths, COLORS[6]);
    line.fill = false;
    Ok(line)
}

// Treat grouped components as a single rigid piece when packing.
pub fn arrange(items: &mut [Shape], page: Pt, gap: f64, contour: bool) -> Result<()> {
    pack_groups(
        items,
        page,
        gap,
        &NestOptions {
            contour,
            ..Default::default()
        },
    )
}
#[derive(Clone, PartialEq)]
pub struct NestOptions {
    pub contour: bool,
    pub holes: bool,
    grain: bool,
    groups: bool,
    words: bool,
    align: bool,
    rotations: usize,
}
impl Default for NestOptions {
    fn default() -> Self {
        Self {
            contour: false,
            holes: false,
            grain: false,
            groups: true,
            words: true,
            align: false,
            rotations: 4,
        }
    }
}
impl NestOptions {
    pub fn ui(&mut self, ui: &mut eframe::egui::Ui) {
        use crate::ui::Check as _;
        ui.check(&mut self.contour, "Intertravar contornos");
        ui.add_enabled_ui(self.contour, |ui| {
            ui.check(&mut self.holes, "Encaixar peças em furos");
        });
        ui.check(&mut self.grain, "Manter sentido da fibra");
        ui.add_enabled_ui(!self.grain, |ui| {
            ui.check(&mut self.align, "Alinhar peças inclinadas");
            crate::shell::edit_sections::amount(
                ui,
                "Orientações",
                &mut self.rotations,
                1. ..=16.,
                "",
                0,
            );
        });
        ui.check(&mut self.words, "Manter palavras inteiras");
        ui.check(&mut self.groups, "Manter grupos");
    }
    fn angles(&self) -> impl Iterator<Item = f64> {
        let count = if self.grain { 2 } else { self.rotations.max(1) };
        (0..count).map(move |i| i as f64 * 360. / count as f64)
    }
}
fn split_letters(item: Shape) -> Vec<Shape> {
    if item.text.is_none() || item.paths.len() < 2 {
        return vec![item];
    }
    let mut parts: Vec<Shape> = vec![];
    for (index, path) in item.paths.iter().enumerate() {
        let mut part = item.clone();
        part.paths = vec![path.clone()];
        part.curves = item.curves.get(index).cloned().into_iter().collect();
        part.text = None;
        let mut i = 0;
        while i < parts.len() {
            let a = parts[i].bbox();
            let b = part.bbox();
            if a.min[0] <= b.max[0]
                && a.max[0] >= b.min[0]
                && a.min[1] <= b.max[1]
                && a.max[1] >= b.min[1]
            {
                part.append_paths(parts.remove(i));
                i = 0;
            } else {
                i += 1
            }
        }
        parts.push(part);
    }
    parts
}
pub fn arrange_options(
    items: &mut Vec<Shape>,
    page: Pt,
    gap: f64,
    options: &NestOptions,
) -> Result<()> {
    let mut work = items.clone();
    if !options.groups {
        for s in &mut work {
            s.group = 0;
            s.subgroups.clear();
        }
    }
    if !options.words {
        work = work.into_iter().flat_map(split_letters).collect();
    }
    pack_groups(&mut work, page, gap, options)?;
    *items = work;
    Ok(())
}
fn pack_groups(items: &mut [Shape], page: Pt, gap: f64, options: &NestOptions) -> Result<()> {
    use std::collections::BTreeMap;
    let mut groups = BTreeMap::<(u32, usize), Vec<usize>>::new();
    for (index, item) in items.iter().enumerate() {
        groups
            .entry((item.group, if item.group == 0 { index } else { 0 }))
            .or_default()
            .push(index);
    }
    let mut pieces: Vec<_> = groups
        .values()
        .map(|ids| {
            let mut group = Shape::new("Conjunto", vec![], INK);
            for &id in ids {
                group.append_paths(items[id].clone());
            }
            group
        })
        .collect();
    if options.align && !options.grain {
        use geo::MinimumRotatedRect;
        for piece in &mut pieces {
            let points = geo::MultiPoint::from_iter(
                piece
                    .paths
                    .iter()
                    .flatten()
                    .map(|p| geo::Point::new(p[0], p[1])),
            );
            if let Some(rect) = points.minimum_rotated_rect() {
                let edge = &rect.exterior().0;
                let angle = (edge[1].y - edge[0].y)
                    .atan2(edge[1].x - edge[0].x)
                    .to_degrees();
                piece.rotate(piece.bbox().center(), (angle / 90.).round() * 90. - angle);
            }
        }
    }
    if options.contour {
        ensure!(
            pieces.len() <= 80,
            "Para mais de 80 peças, use o encaixe retangular"
        );
        ensure!(
            pieces.iter().all(|s| s.paths.iter().all(closed)),
            "O encaixe por contorno exige caminhos fechados"
        );
        let lengths: Vec<Vec<usize>> = groups
            .values()
            .map(|ids| ids.iter().map(|&id| items[id].paths.len()).collect())
            .collect();
        contour_nest(&mut pieces, page, gap, options, &lengths)?;
    } else {
        rectangular_nest(&mut pieces, page, gap, options)?;
    }
    for (piece, ids) in pieces.into_iter().zip(groups.values()) {
        let mut paths = piece.paths.into_iter();
        let mut curves = piece.curves.into_iter();
        for &i in ids {
            items[i].paths = paths.by_ref().take(items[i].paths.len()).collect();
            if items[i].curves.is_empty() {
                // Skip the temporary line contours created for mixed groups.
                curves.by_ref().take(items[i].paths.len()).for_each(drop);
            } else {
                items[i].curves = curves.by_ref().take(items[i].paths.len()).collect();
            }
        }
    }
    Ok(())
}

fn contour_nest(
    items: &mut [Shape],
    page: Pt,
    gap: f64,
    options: &NestOptions,
    lengths: &[Vec<usize>],
) -> Result<()> {
    use geo::{Intersects, Translate};
    let mut order: Vec<_> = (0..items.len()).collect();
    order.sort_by_cached_key(|&i| {
        std::cmp::Reverse((items[i].bbox().size().iter().product::<f64>() * 100.) as u64)
    });
    let mut occupied: Vec<(Bounds, MultiPolygon<f64>)> = vec![];
    let mut xs = vec![gap];
    let mut ys = vec![gap];
    for i in order {
        let mut choices = vec![];
        for angle in options.angles() {
            let mut s = items[i].clone();
            s.rotate(s.bbox().center(), angle);
            let [x, y] = s.bbox().min;
            s.translate([-x, -y]);
            // Treat overlapping paths as occupied, allowing concave outlines.
            let mut poly = MultiPolygon(vec![]);
            if options.holes {
                // Apply even-odd within each compound shape only. Separate
                // group members and crossing outlines remain occupied.
                let mut paths = s.paths.iter();
                for &count in &lengths[i] {
                    let rings: Vec<_> = paths
                        .by_ref()
                        .take(count)
                        .map(|p| Polygon::new(LineString::from(p.clone()), vec![]))
                        .collect();
                    let simple = rings.iter().enumerate().all(|(n, a)| {
                        rings[..n]
                            .iter()
                            .all(|b| !a.exterior().intersects(b.exterior()))
                    });
                    let mut part = MultiPolygon(vec![]);
                    for ring in rings {
                        part = if simple {
                            part.xor(&ring)
                        } else {
                            part.union(&ring)
                        };
                    }
                    poly = poly.union(&part);
                }
            } else {
                for path in &s.paths {
                    poly = poly.union(&Polygon::new(LineString::from(path.clone()), vec![]));
                }
            }
            ensure!(!poly.0.is_empty(), "Caminho sem área");
            choices.push((s.bbox().size(), s, poly));
        }
        let mut best = None;
        let mut score = f64::INFINITY;
        for &y in &ys {
            for &x in &xs {
                for (size, s, poly) in &choices {
                    let right = x + size[0];
                    let bottom = y + size[1];
                    let cost = bottom + right / (page[0] * 100.);
                    if right + gap > page[0] + 1e-6
                        || bottom + gap > page[1] + 1e-6
                        || cost >= score
                    {
                        continue;
                    }
                    let shape = poly.translate(x, y);
                    if occupied.iter().any(|(b, other)| {
                        x <= b.max[0]
                            && right >= b.min[0]
                            && y <= b.max[1]
                            && bottom >= b.min[1]
                            && shape.intersects(other)
                    }) {
                        continue;
                    }
                    let mut candidate = s.clone();
                    candidate.translate([x, y]);
                    best = Some((candidate, shape));
                    score = cost;
                }
            }
        }
        let (s, shape) = best.context("Sem espaço para os contornos")?;
        let b = s.bbox();
        for (axis, coords) in [(0, &mut xs), (1, &mut ys)] {
            // Include corners inside bounding boxes for L-shaped pieces.
            coords.push(b.max[axis] + gap);
            if options.holes {
                for ring in shape.iter().flat_map(|p| p.interiors()) {
                    if coords.len() >= 140 {
                        break;
                    }
                    if let Some(min) = ring
                        .points()
                        .map(|p| [p.x(), p.y()][axis])
                        .min_by(f64::total_cmp)
                    {
                        coords.push(min + gap);
                    }
                }
            }
            for pt in s.paths.iter().flatten().take(24) {
                if coords.len() >= 140 {
                    break;
                }
                coords.push(pt[axis] + gap);
            }
            coords.sort_by(f64::total_cmp);
            coords.dedup_by(|a, b| (*a - *b).abs() < 0.001);
        }
        occupied.push((b.pad(gap), shape.buffer((gap - 0.0001).max(0.))));
        items[i] = s;
    }
    Ok(())
}

#[test]
fn contour_holes_opt_in() -> Result<()> {
    let outer = Bounds::between([0.; 2], [20.; 2]).rect();
    let hole = Bounds::between([5.; 2], [15.; 2]).rect();
    let small = Shape::new("Peça", vec![Bounds::between([0.; 2], [8.; 2]).rect()], INK);
    let mut items = vec![
        Shape::new("Moldura", vec![hole.clone(), outer.clone()], INK),
        small.clone(),
    ];
    let mut opts = NestOptions {
        contour: true,
        rotations: 1,
        ..Default::default()
    };
    assert!(arrange_options(&mut items, [22.; 2], 1., &opts).is_err());
    opts.holes = true;
    assert!(arrange_options(&mut items, [23.; 2], 1.2, &opts).is_err());
    arrange_options(&mut items, [22.; 2], 1., &opts)?;
    assert!(distance(items[1].bbox().min, [7.; 2]) < 0.001);
    let mut grouped = vec![
        Shape::new("Base", vec![outer], INK),
        Shape::new("Dentro", vec![hole], INK),
        small,
    ];
    grouped[0].group = 1;
    grouped[1].group = 1;
    assert!(arrange_options(&mut grouped, [22.; 2], 1., &opts).is_err());
    Ok(())
}

#[test]
fn optional_layer_names() -> Result<()> {
    let legacy = serde_json::to_value(Doc::default())?;
    assert!(legacy.get("layer_names").is_none());
    let mut doc: Doc = serde_json::from_value(legacy)?;
    doc.layer_names.insert(2, "Vinil".into());
    let loaded: Doc = serde_json::from_slice(&serde_json::to_vec(&doc)?)?;
    assert_eq!(loaded.layer_names, doc.layer_names);
    Ok(())
}
impl Appearance {
    pub fn paint_alpha(&self, fill: bool) -> u8 {
        let channel = if fill {
            self.fill_opacity
        } else {
            self.stroke_opacity
        };
        ((u16::from(self.opacity) * u16::from(channel) + 50) / 100) as u8
    }
    pub fn stop_alpha(&self, index: usize) -> u8 {
        self.gradient_alpha.get(index).copied().unwrap_or(100)
    }
    pub fn dash_pattern(&self) -> Vec<f32> {
        self.dash.iter().chain(&self.dash_tail).copied().collect()
    }
    pub fn gradient_axis(&self, b: Bounds) -> [Pt; 2] {
        let (sin, cos) = self.gradient_angle.to_radians().sin_cos();
        let d = [cos, sin].map(|v| if v.abs() < 1e-12 { 0. } else { v });
        let [w, h] = b.size();
        let half = (w * d[0].abs() + h * d[1].abs()) * 0.5;
        let c = b.center();
        [-1., 1.].map(|sign| std::array::from_fn(|i| c[i] + sign * half * d[i]))
    }
}

#[test]
fn print_pattern_limits_and_legacy_files() -> Result<()> {
    let mut item = Shape::new("Linha", vec![vec![[0., 0.], [5., 0.]]], INK);
    item.appearance.dashed = true;
    let mut doc = Doc::default();
    doc.shapes.push(item);
    let old = serde_json::to_string(&doc)?;
    assert!(!old.contains("dash_tail"));
    let mut restored: Doc = serde_json::from_str(&old)?;
    assert_eq!(restored.shapes[0].appearance.dash_pattern(), vec![3., 2.]);
    restored.shapes[0].appearance.dash_tail = vec![0.25; 62];
    restored.validate()?;
    assert_eq!(
        restored,
        serde_json::from_slice::<Doc>(&serde_json::to_vec(&restored)?)?
    );
    for invalid in [vec![0.2], vec![0., 1.], vec![1.; 64]] {
        restored.shapes[0].appearance.dash_tail = invalid;
        assert!(restored.validate().is_err());
    }
    Ok(())
}
