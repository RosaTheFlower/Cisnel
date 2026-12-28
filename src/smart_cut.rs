// SPDX-License-Identifier: GPL-3.0-or-later
//! Laços e ganchos para as lâminas que só giram andando: rotativa e kraft.
//! A lâmina precisa chegar a cada canto já virada para a próxima aresta. O laço passa do
//! canto e volta pela sobra. O gancho é um traço curto na sobra, na direção da aresta,
//! usado quando o laço entraria na peça.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Knife {
    #[default]
    Standard,
    Rotary,
    /// 2 mm no suporte 1 e 3 mm no suporte 2.
    Kraft,
}
impl Knife {
    pub fn special(self) -> bool {
        self != Self::Standard
    }
    pub fn name(self, holder: u8) -> &'static str {
        match self {
            Self::Standard => "Lâmina manual",
            Self::Rotary => "Lâmina rotativa",
            Self::Kraft if holder == 2 => "Lâmina kraft 3 mm",
            Self::Kraft => "Lâmina kraft 2 mm",
        }
    }
    /// Compatibilidade informada pelo fabricante e por revendas.
    pub fn fits(self, model: &str, holder: u8) -> bool {
        let new_wide = model.starts_with("Cameo4")
            || model.starts_with("Cameo5")
            || model == "Cameo_Pro_MK-II";
        match (self, holder) {
            (Self::Standard, _) => true,
            (Self::Rotary | Self::Kraft, 2) => new_wide,
            (Self::Kraft, 1) => {
                new_wide || matches!(model, "Cameo3" | "Portrait2" | "Portrait3" | "Portrait4")
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Smart {
    pub on: bool,
    /// Diâmetro do laço e comprimento do gancho, em milímetros.
    pub size: f64,
    /// Quanto o corte passa do fim, em milímetros.
    pub overcut: f64,
}
impl Default for Smart {
    fn default() -> Self {
        Self {
            on: true,
            size: 3.,
            overcut: 0.5,
        }
    }
}
impl Smart {
    pub fn valid(&self) -> bool {
        (1. ..=15.).contains(&self.size) && (0. ..=5.).contains(&self.overcut)
    }
}

const CORNER: f64 = 30.;
const CELL: f64 = 5.;

fn add([a, b]: Pt, [x, y]: Pt, k: f64) -> Pt {
    [a + x * k, b + y * k]
}
fn cross(a: Pt, b: Pt) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn unit(a: Pt, b: Pt) -> Pt {
    let d = distance(a, b).max(1e-12);
    [(b[0] - a[0]) / d, (b[1] - a[1]) / d]
}
fn spin([x, y]: Pt, radians: f64) -> Pt {
    let (s, c) = radians.sin_cos();
    [c * x - s * y, s * x + c * y]
}
/// Giro com sinal entre duas direções, em radianos.
fn turn(a: Pt, b: Pt) -> f64 {
    cross(a, b).atan2(a[0] * b[0] + a[1] * b[1])
}
fn loops(p: &[Pt]) -> bool {
    p.len() > 3 && distance(p[0], p[p.len() - 1]) < 1e-6
}
fn area(p: &[Pt]) -> f64 {
    p.windows(2).map(|e| cross(e[0], e[1])).sum()
}
fn encloses(p: &[Pt], [x, y]: Pt) -> bool {
    p.windows(2).fold(false, |odd, e| {
        let [a, b] = [e[0], e[1]];
        odd ^ ((a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0])
    })
}
fn meet(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<Pt> {
    let (r, s, q) = (add(b, a, -1.), add(d, c, -1.), add(c, a, -1.));
    let k = cross(r, s);
    if k.abs() < 1e-12 {
        return None;
    }
    let (t, u) = (cross(q, s) / k, cross(q, r) / k);
    ((0. ..=1.).contains(&t) && (0. ..=1.).contains(&u)).then(|| add(a, r, t))
}

/// O que os laços não podem cruzar.
struct Field {
    lines: Vec<[Pt; 2]>,
    cells: HashMap<[i32; 2], Vec<usize>>,
    frame: Bounds,
    zones: Vec<Bounds>,
}
fn cells(a: Pt, b: Pt) -> impl Iterator<Item = [i32; 2]> {
    let c = Bounds::between(a, b);
    let [lo, hi] = [c.min, c.max].map(|p| p.map(|v| (v / CELL).floor() as i32));
    (lo[0]..=hi[0]).flat_map(move |x| (lo[1]..=hi[1]).map(move |y| [x, y]))
}
impl Field {
    fn new<'a>(paths: impl Iterator<Item = &'a Path>, frame: Bounds, zones: Vec<Bounds>) -> Self {
        let lines: Vec<_> = paths
            .flat_map(|p| p.windows(2).map(|e| [e[0], e[1]]))
            .collect();
        let mut map: HashMap<_, Vec<_>> = HashMap::new();
        for (i, &[a, b]) in lines.iter().enumerate() {
            for cell in cells(a, b) {
                map.entry(cell).or_default().push(i);
            }
        }
        Self {
            lines,
            cells: map,
            frame,
            zones,
        }
    }
    /// O traço cabe na página e só toca nos cortes junto de `corner`.
    fn free(&self, path: &[Pt], corner: Pt) -> bool {
        path.iter().all(|&p| self.frame.contains(p))
            && path.windows(2).all(|e| {
                let b = Bounds::between(e[0], e[1]);
                self.zones
                    .iter()
                    .all(|z| (0..2).any(|k| b.max[k] < z.min[k] || b.min[k] > z.max[k]))
                    && cells(e[0], e[1]).all(|cell| {
                        self.cells.get(&cell).into_iter().flatten().all(|&i| {
                            let [c, d] = self.lines[i];
                            meet(e[0], e[1], c, d).is_none_or(|p| distance(p, corner) < 0.05)
                        })
                    })
            })
    }
}

#[derive(Default)]
pub struct Route {
    /// Percurso completo de cada caminho de origem, na ordem recebida.
    pub paths: Vec<Vec<Path>>,
    /// Só os traços acrescentados, para mostrar na tela.
    pub extra: Vec<Path>,
    /// Cantos sem espaço para laço nem gancho.
    pub tight: usize,
}

/// `waste`: lado da sobra, 1 à esquerda do sentido do corte (produto vetorial positivo),
/// -1 à direita e 0 quando os dois lados servem.
struct Tracer<'a> {
    field: &'a Field,
    smart: Smart,
    waste: f64,
    route: &'a mut Route,
    done: Vec<Path>,
    run: Path,
}
impl Tracer<'_> {
    fn sizes(&self) -> [f64; 3] {
        [1., 0.5, 0.25].map(|k| (self.smart.size * k).max(0.5))
    }
    fn extra(&mut self, path: &[Pt]) {
        self.route.extra.push(path.to_vec());
    }
    fn lift(&mut self) {
        let run = std::mem::take(&mut self.run);
        if run.len() > 1 {
            self.done.push(run);
        }
    }
    /// Traço solto na sobra que deixa a lâmina virada para `out`.
    fn hook(&mut self, c: Pt, into: Pt, out: Pt) {
        self.lift();
        let angle = turn(into, out);
        let sharp = angle.abs().to_degrees() > 1.;
        let sides: &[f64] = match self.waste {
            w if w > 0. => &[1.],
            w if w < 0. => &[-1.],
            _ => &[1., -1.],
        };
        for size in self.sizes() {
            for &side in sides {
                // Meio da abertura entre as duas arestas, do lado da sobra.
                let away = if sharp {
                    let bend = unit([0.; 2], add(out, into, -1.));
                    add([0.; 2], bend, angle.signum() * side)
                } else {
                    spin(out, side * std::f64::consts::FRAC_PI_2)
                };
                let narrow = sharp && angle.signum() == side;
                let half = if narrow {
                    (std::f64::consts::PI - angle.abs()) / 2.
                } else {
                    std::f64::consts::FRAC_PI_2
                };
                let gap = size * 0.6 / half.sin().max(0.15);
                for k in [1., 1.6, 2.4] {
                    let m = add(c, away, gap * k);
                    let stroke = [add(m, out, -size / 2.), add(m, out, size / 2.)];
                    if self.field.free(&stroke, c) && self.field.free(&[c, m], c) {
                        self.extra(&stroke);
                        self.done.push(stroke.to_vec());
                        self.run = vec![c];
                        return;
                    }
                }
            }
        }
        self.route.tight += 1;
        self.run = vec![c];
    }
    /// Entrada reta ou curva pela sobra, já na direção do corte.
    fn enter(&mut self, c: Pt, into: Pt, out: Pt, corner: bool) {
        let angle = turn(into, out);
        // No canto, o prolongamento da aresta cai na sobra se o giro foge dela.
        let straight = !corner || self.waste * angle < 0. || self.waste == 0.;
        for size in self.sizes() {
            let lead: Path = if corner && straight {
                vec![add(c, out, -size), c]
            } else if !corner && self.waste != 0. {
                let normal = spin(out, self.waste * std::f64::consts::FRAC_PI_2);
                let center = add(c, normal, size);
                (0..=6)
                    .rev()
                    .map(|i| {
                        let back = -self.waste * f64::from(i) * 10_f64.to_radians();
                        add(center, spin(normal, back), -size)
                    })
                    .collect()
            } else if !corner {
                vec![add(c, out, -size), c]
            } else {
                break;
            };
            if self.field.free(&lead, c) {
                self.extra(&lead);
                self.run = lead;
                return;
            }
        }
        self.hook(c, into, out);
    }
    fn corner(&mut self, c: Pt, into: Pt, out: Pt) {
        let angle = turn(into, out);
        let bend = (angle.abs() / 2.).tan();
        if self.waste * angle <= 0. && angle.abs().to_degrees() < 150. {
            for size in self.sizes() {
                let r = (size / 2.).max(self.smart.overcut / bend);
                let reach = r * bend;
                let a = add(c, into, reach);
                // O laço gira para o lado oposto ao canto.
                let side = -angle.signum();
                let normal = spin(into, side * std::f64::consts::FRAC_PI_2);
                let center = add(a, normal, r);
                let sweep = std::f64::consts::TAU - angle.abs();
                let n = (sweep.to_degrees() / 12.).ceil() as usize;
                let mut path = vec![c];
                path.extend((0..=n).map(|i| {
                    let t = side * sweep * i as f64 / n as f64;
                    add(center, spin(normal, t), -r)
                }));
                path.push(c);
                if self.field.free(&path, c) {
                    self.extra(&path);
                    self.run.extend(&path[1..]);
                    return;
                }
            }
        }
        self.hook(c, into, out);
    }
}

fn trace(path: &Path, waste: f64, field: &Field, smart: Smart, route: &mut Route) -> Vec<Path> {
    let mut p = path.clone();
    p.dedup_by(|a, b| distance(*a, *b) < 1e-6);
    if p.len() < 2 {
        return vec![path.clone()];
    }
    let ring = loops(&p);
    let sharp = |a: Pt, b: Pt, c: Pt| turn(unit(a, b), unit(b, c)).to_degrees().abs() > CORNER;
    let mut start_corner = false;
    if ring {
        p.pop();
        let n = p.len();
        let at = |i: usize| p[i % n];
        // Começa em um canto, de preferência um que aceite entrada reta.
        let found = |open: bool| {
            (0..n).find(|&i| {
                let [a, b, c] = [at(i + n - 1), at(i), at(i + 1)];
                sharp(a, b, c) && (!open || waste * turn(unit(a, b), unit(b, c)) < 0.)
            })
        };
        if let Some(i) = found(true).or_else(|| found(false)) {
            p.rotate_left(i);
            start_corner = true;
        }
        p.push(p[0]);
    }
    let n = p.len();
    let first = unit(p[0], p[1]);
    let last = unit(p[n - 2], p[n - 1]);
    let mut t = Tracer {
        field,
        smart,
        waste,
        route,
        done: vec![],
        run: vec![],
    };
    t.enter(p[0], if ring { last } else { first }, first, start_corner);
    for i in 1..n - 1 {
        t.run.push(p[i]);
        if sharp(p[i - 1], p[i], p[i + 1]) {
            t.corner(p[i], unit(p[i - 1], p[i]), unit(p[i], p[i + 1]));
        }
    }
    t.run.push(p[n - 1]);
    if ring && smart.overcut > 0. {
        if !start_corner {
            // Repete o começo do contorno para fechar o corte.
            let mut left = smart.overcut;
            for e in p.windows(2) {
                let d = distance(e[0], e[1]);
                t.run.push(add(e[0], unit(e[0], e[1]), d.min(left)));
                left -= d;
                if left <= 0. {
                    break;
                }
            }
        } else if waste * turn(last, first) < 0. {
            let tail = [p[0], add(p[0], last, smart.overcut)];
            if field.free(&tail, p[0]) {
                t.extra(&tail);
                t.run.push(tail[1]);
            }
        }
    }
    t.lift();
    t.done
}

/// `cuts` são os caminhos a cortar. `others` são os demais, que os laços também evitam.
pub fn route<'a>(
    cuts: &[&'a Path],
    others: impl Iterator<Item = &'a Path>,
    frame: Bounds,
    zones: Vec<Bounds>,
    smart: Smart,
) -> Route {
    let mut seen: std::collections::HashSet<_> =
        cuts.iter().map(|p| std::ptr::from_ref::<Path>(p)).collect();
    let mut all = cuts.to_vec();
    all.extend(others.filter(|p| seen.insert(std::ptr::from_ref(*p))));
    let boxed: Vec<_> = all
        .iter()
        .filter(|p| loops(p))
        .filter_map(|p| {
            let mut b = Bounds {
                min: *p.first()?,
                max: *p.first()?,
            };
            for q in p.iter() {
                for (k, &v) in q.iter().enumerate() {
                    b.min[k] = b.min[k].min(v);
                    b.max[k] = b.max[k].max(v);
                }
            }
            Some((*p, b))
        })
        .collect();
    let field = Field::new(all.iter().copied(), frame, zones);
    let mut out = Route::default();
    for &path in cuts {
        let waste = if loops(path) {
            // Meio de uma aresta, para não cair no canto de um vizinho.
            let probe = [0, 1].map(|k| (path[0][k] + path[1][k]) / 2.);
            let depth = boxed
                .iter()
                .filter(|(p, b)| !std::ptr::eq(*p, path) && b.contains(probe) && encloses(p, probe))
                .count();
            // Contorno de fora joga a sobra para fora; furo, para dentro.
            let inside = area(path).signum();
            if depth % 2 == 0 { -inside } else { inside }
        } else {
            0.
        };
        let made = trace(path, waste, &field, smart, &mut out);
        out.paths.push(made);
    }
    out
}

impl App {
    /// Laços e ganchos do trabalho atual. Só recalcula quando algo muda.
    pub(crate) fn smart_view(&mut self) -> Arc<(Vec<Path>, usize)> {
        use std::hash::{Hash, Hasher};
        let doc = self.cut_document();
        let mut h = std::hash::DefaultHasher::new();
        serde_json::to_string(&*self.send_setup())
            .unwrap_or_default()
            .hash(&mut h);
        doc.size.map(f64::to_bits).hash(&mut h);
        (doc.marks, doc.passes).hash(&mut h);
        serde_json::to_string(&doc.registration_settings)
            .unwrap_or_default()
            .hash(&mut h);
        for (s, path) in output::cut_paths(&doc) {
            (s.layer, s.color, s.send_holder, path.len()).hash(&mut h);
            for p in path {
                p.map(f64::to_bits).hash(&mut h);
            }
        }
        let key = h.finish();
        if self.smart.0 != key {
            let made = plotter::smart_extras(&doc, &self.send_setup());
            drop(doc);
            self.smart = (key, Arc::new(made));
        }
        self.smart.1.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn page() -> Bounds {
        Bounds::between([0.; 2], [200.; 2])
    }
    fn make(paths: &[Path]) -> Route {
        let cuts: Vec<_> = paths.iter().collect();
        route(&cuts, std::iter::empty(), page(), vec![], Smart::default())
    }
    fn square(a: f64, b: f64) -> Path {
        Bounds::between([a; 2], [b; 2]).rect()
    }
    /// Cada trecho novo da lâmina começa na direção em que ela já está, com folga de 31°.
    fn steady(route: &Route) {
        for made in &route.paths {
            let mut heading: Option<Pt> = None;
            for run in made {
                // O gancho existe para virar a lâmina: só ele pode mudar a direção.
                if route.extra.contains(run) {
                    heading = None;
                }
                for e in run.windows(2).filter(|e| distance(e[0], e[1]) > 1e-6) {
                    let d = unit(e[0], e[1]);
                    if let Some(h) = heading {
                        assert!(turn(h, d).to_degrees().abs() < 31., "{h:?} {d:?} {run:?}");
                    }
                    heading = Some(d);
                }
            }
        }
    }
    #[test]
    fn square_gets_outer_loops_and_the_piece_stays_whole() {
        for reverse in [false, true] {
            let mut p = square(50., 90.);
            if reverse {
                p.reverse();
            }
            let made = make(&[p]);
            assert_eq!(made.tight, 0);
            // Entrada, três laços e o passe final, sem levantar.
            assert_eq!((made.paths[0].len(), made.extra.len()), (1, 5));
            steady(&made);
            let core = Bounds::between([50.01; 2], [89.99; 2]);
            assert!(made.extra.iter().flatten().all(|&q| !core.contains(q)));
        }
    }
    #[test]
    fn hole_and_inner_corners_never_bite_the_piece() {
        // Furo: os traços ficam dentro dele.
        let made = make(&[square(20., 120.), square(50., 90.)]);
        assert_eq!(made.tight, 0);
        steady(&made);
        let ring = |q: Pt| {
            Bounds::between([20.01; 2], [119.99; 2]).contains(q)
                && !Bounds::between([49.99; 2], [90.01; 2]).contains(q)
        };
        assert!(made.extra.iter().flatten().all(|&q| !ring(q)));
        // Um L tem um canto para dentro, resolvido com gancho.
        let shape = vec![
            [50., 50.],
            [90., 50.],
            [90., 70.],
            [70., 70.],
            [70., 90.],
            [50., 90.],
            [50., 50.],
        ];
        let made = make(std::slice::from_ref(&shape));
        assert_eq!((made.tight, made.paths[0].len()), (0, 3));
        steady(&made);
        for e in made.extra.iter().flat_map(|p| p.windows(2)) {
            let m = [0, 1].map(|k| (e[0][k] + e[1][k]) / 2.);
            let border = shape.windows(2).any(|s| {
                (distance(s[0], m) + distance(m, s[1]) - distance(s[0], s[1])).abs() < 1e-6
            });
            assert!(border || !encloses(&shape, m), "{m:?}");
        }
    }
    #[test]
    fn circle_enters_by_an_arc_and_closes_past_the_start() {
        let p: Path = (0..=72)
            .map(|i| {
                let a = f64::from(i % 72) * 5_f64.to_radians();
                [100. + 30. * a.cos(), 100. + 30. * a.sin()]
            })
            .collect();
        let made = make(&[p]);
        assert_eq!(
            (made.tight, made.paths[0].len(), made.extra.len()),
            (0, 1, 1)
        );
        steady(&made);
        assert!(
            made.extra[0]
                .iter()
                .all(|&q| distance(q, [100.; 2]) > 29.99)
        );
    }
    #[test]
    fn neighbours_and_page_edge_are_respected() {
        // Peça vizinha a 1 mm e canto da página: nada cruza a outra nem sai da folha.
        let a = square(1., 40.);
        let b: Path = a.iter().map(|p| [p[0] + 40., p[1]]).collect();
        let made = make(&[a, b]);
        assert!(!made.extra.is_empty());
        for &q in made.extra.iter().flatten() {
            assert!(page().contains(q));
            for x in [1., 41.] {
                assert!(!Bounds::between([x + 0.05, 1.05], [x + 38.95, 39.95]).contains(q));
            }
        }
    }
    #[test]
    fn blades_follow_the_published_compatibility() {
        assert!(Knife::Rotary.fits("Cameo4", 2) && Knife::Rotary.fits("Cameo5_Alpha", 2));
        assert!(!Knife::Rotary.fits("Cameo4", 1) && !Knife::Rotary.fits("Cameo3", 2));
        assert!(!Knife::Rotary.fits("Portrait4", 2) && Knife::Kraft.fits("Portrait3", 1));
        assert!(!Knife::Kraft.fits("Cameo3", 2) && !Knife::Kraft.fits("Cameo2", 1));
    }
}
