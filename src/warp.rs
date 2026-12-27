// SPDX-License-Identifier: GPL-3.0-or-later
//! Distorções: modelos, malha livre, perspectiva e superfície cônica.
use crate::images::{decode, raster_shape};
use crate::model::*;
use anyhow::{Context, Result, ensure};
use std::f64::consts::PI;

pub const TEMPLATES: &[&str] = &[
    "Arco",
    "Arco inferior",
    "Arco superior",
    "Arqueado",
    "Saliência",
    "Bandeira",
    "Onda",
    "Peixe",
    "Subida",
    "Olho de peixe",
    "Inflar",
    "Apertar",
    "Torcer",
];

/// Mapa no quadrado unitário. `k` vai de -1 a 1 e `aspect` é altura/largura.
fn template(kind: usize, k: f64, aspect: f64, [u, v]: Pt) -> Pt {
    let hump = (PI * u).sin();
    match kind {
        0 => {
            // A largura vira um arco e a altura segue o raio.
            let angle = k * PI;
            if angle.abs() < 1e-4 {
                return [u, v];
            }
            let r = 1. / angle;
            let a = (u - 0.5) * angle;
            let rad = r + (0.5 - v) * aspect;
            [0.5 + rad * a.sin(), 0.5 + (r - rad * a.cos()) / aspect]
        }
        1 => [u, v + k * 0.5 * hump * v],
        2 => [u, v - k * 0.5 * hump * (1. - v)],
        3 => [u, v - k * 0.5 * hump],
        4 => [u, v + k * 0.5 * hump * (2. * v - 1.)],
        5 => [u, v + k * 0.35 * (2. * PI * u).sin()],
        6 => [
            u + k * 0.12 * (2. * PI * v).sin(),
            v + k * 0.35 * (2. * PI * u).sin(),
        ],
        7 => {
            let s = 1. + k * 0.8 * (2. * PI * u).sin();
            [u, 0.5 + (v - 0.5) * s]
        }
        8 => [u, v - k * 0.6 * u * u * (3. - 2. * u)],
        9..=12 => {
            let (x, y) = (2. * u - 1., 2. * v - 1.);
            let r = x.hypot(y) / 2f64.sqrt();
            if kind == 12 {
                let (s, c) = (k * PI * (1. - r).max(0.)).sin_cos();
                return [0.5 + (x * c - y * s) / 2., 0.5 + (x * s + y * c) / 2.];
            }
            let f = match kind {
                9 => 1. + k * 0.6 * (1. - r) * (1. - r),
                10 => 1. + k * 0.35 * (1. - x * x).max(0.) * (1. - y * y).max(0.),
                _ => 1. - k * 0.35 * (1. - r),
            };
            [0.5 + x * f / 2., 0.5 + y * f / 2.]
        }
        _ => [u, v],
    }
}

#[derive(Clone, Debug)]
pub enum Warp {
    Template(usize, f64),
    /// Pontos de controle n × m em unidades da caixa, linha a linha.
    Mesh(usize, Vec<Pt>),
    /// Cantos em sentido horário a partir do superior esquerdo.
    Perspective([Pt; 4]),
    /// Diâmetro do topo, da base e altura, em mm.
    Cone([f64; 3]),
}
fn bernstein(n: usize, t: f64) -> Vec<f64> {
    let mut b = vec![1.];
    for _ in 1..n {
        let mut next = vec![0.; b.len() + 1];
        for (i, v) in b.iter().enumerate() {
            next[i] += v * (1. - t);
            next[i + 1] += v * t;
        }
        b = next;
    }
    b
}
/// Setor que cobre a lateral do cone: raio do topo, da base e ângulo em radianos.
pub fn cone_sector([top, bottom, height]: [f64; 3]) -> Result<Option<[f64; 3]>> {
    ensure!(
        [top, bottom, height]
            .iter()
            .all(|v| (1. ..=2000.).contains(v)),
        "Informe diâmetros e altura entre 1 e 2.000 mm"
    );
    let slant = height.hypot((top - bottom) / 2.);
    if (top - bottom).abs() < 0.01 {
        return Ok(None);
    }
    let big = slant * top.max(bottom) / (top - bottom).abs();
    let small = big - slant;
    let angle = PI * top.max(bottom) / big;
    ensure!(angle < 2. * PI, "O cone é aberto demais para planificar");
    Ok(Some(if top > bottom {
        [big, small, angle]
    } else {
        [small, big, angle]
    }))
}
pub fn cone_template(size: [f64; 3]) -> Result<Shape> {
    let mut path: Path = Vec::new();
    match cone_sector(size)? {
        None => path = Bounds::between([0.; 2], [PI * size[0], size[2]]).rect(),
        Some([top, bottom, angle]) => {
            let dir = if top > bottom { -PI / 2. } else { PI / 2. };
            let steps = 180;
            for (r, forward) in [(top, true), (bottom, false)] {
                for i in 0..=steps {
                    let t = i as f64 / steps as f64;
                    let t = if forward { t } else { 1. - t };
                    let a = dir + (t - 0.5) * angle * if top > bottom { 1. } else { -1. };
                    path.push([r * a.cos(), r * a.sin()]);
                }
            }
            path.push(path[0]);
        }
    }
    let mut s = Shape::new("Gabarito cônico", vec![path], INK);
    s.fill = false;
    let b = s.bbox().min;
    s.translate([10. - b[0], 10. - b[1]]);
    Ok(s)
}
impl Warp {
    pub fn map(&self, frame: Bounds) -> Result<Box<dyn Fn(Pt) -> Pt>> {
        let size = frame.size();
        ensure!(size.iter().all(|v| *v > 0.1), "A seleção não tem área");
        let unit = move |p: Pt| -> Pt { std::array::from_fn(|i| (p[i] - frame.min[i]) / size[i]) };
        let place = move |p: Pt| -> Pt { std::array::from_fn(|i| frame.min[i] + p[i] * size[i]) };
        Ok(match self.clone() {
            Warp::Template(kind, k) => {
                ensure!(kind < TEMPLATES.len(), "Modelo desconhecido");
                let aspect = size[1] / size[0];
                Box::new(move |p| place(template(kind, k.clamp(-1., 1.), aspect, unit(p))))
            }
            Warp::Mesh(cols, points) => {
                ensure!(
                    cols >= 2 && points.len() % cols == 0 && points.len() / cols >= 2,
                    "Malha inválida"
                );
                let rows = points.len() / cols;
                Box::new(move |p| {
                    let [u, v] = unit(p);
                    let (bu, bv) = (bernstein(cols, u), bernstein(rows, v));
                    let mut out = [0.; 2];
                    for (i, q) in points.iter().enumerate() {
                        let w = bu[i % cols] * bv[i / cols];
                        out[0] += w * q[0];
                        out[1] += w * q[1];
                    }
                    place(out)
                })
            }
            Warp::Perspective(q) => {
                for i in 0..4 {
                    let [a, b, c] = [q[i], q[(i + 1) % 4], q[(i + 2) % 4]];
                    ensure!(
                        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) > 1e-4,
                        "Os cantos se cruzam. Mantenha um quadrilátero convexo."
                    );
                }
                let [a, b, c, d] = q;
                let s: Pt = std::array::from_fn(|i| a[i] - b[i] + c[i] - d[i]);
                let [d1, d2]: [Pt; 2] = [
                    std::array::from_fn(|i| b[i] - c[i]),
                    std::array::from_fn(|i| d[i] - c[i]),
                ];
                let det = d1[0] * d2[1] - d2[0] * d1[1];
                let g = (s[0] * d2[1] - s[1] * d2[0]) / det;
                let h = (d1[0] * s[1] - d1[1] * s[0]) / det;
                Box::new(move |p| {
                    let [u, v] = unit(p);
                    let w = 1. + g * u + h * v;
                    place(std::array::from_fn(|i| {
                        (a[i] + ((1. + g) * b[i] - a[i]) * u + ((1. + h) * d[i] - a[i]) * v) / w
                    }))
                })
            }
            Warp::Cone(size) => {
                let Some([top, bottom, angle]) = cone_sector(size)? else {
                    return Ok(Box::new(|p| p));
                };
                let mid = (top + bottom) / 2.;
                ensure!(
                    frame.size()[0] <= mid * angle + 0.01,
                    "A arte é mais larga que a volta do objeto"
                );
                ensure!(
                    frame.size()[1] <= (top - bottom).abs() + 0.01,
                    "A arte é mais alta que o objeto"
                );
                let [cx, cy] = frame.center();
                let sign = if top > bottom { 1. } else { -1. };
                // Conserva as medidas no meio da altura da arte.
                Box::new(move |[x, y]| {
                    let a = (x - cx) / mid;
                    let r = mid - sign * (y - cy);
                    [cx + r * a.sin(), cy + sign * (mid - r * a.cos())]
                })
            }
        })
    }
}
/// Divide cada trecho para a curva aparecer na peça distorcida.
fn dense(path: &Path, step: f64) -> Path {
    let mut out = vec![path[0]];
    for e in path.windows(2) {
        let n = (distance(e[0], e[1]) / step).ceil().clamp(1., 2000.) as usize;
        for j in 1..=n {
            let t = j as f64 / n as f64;
            out.push(std::array::from_fn(|i| e[0][i] + (e[1][i] - e[0][i]) * t));
        }
    }
    out
}
pub fn apply(shapes: &[Shape], warp: &Warp) -> Result<Vec<Shape>> {
    let frame = bounds(shapes).context("Selecione as peças para distorcer")?;
    let map = warp.map(frame)?;
    apply_map(shapes, &map)
}
/// Leva cada ponto pela função `map`, que pode entortar as retas.
pub(crate) fn apply_map(shapes: &[Shape], map: &dyn Fn(Pt) -> Pt) -> Result<Vec<Shape>> {
    let frame = bounds(shapes).context("Selecione as peças para distorcer")?;
    let step = (frame.size()[0].max(frame.size()[1]) / 150.).clamp(0.2, 5.);
    shapes
        .iter()
        .map(|s| {
            if s.raster.is_some() {
                return warp_image(s, map);
            }
            let mut out = s.clone();
            out.text = None;
            out.curves.clear();
            out.angle = 0.;
            for p in out.paths.iter_mut().filter(|p| !p.is_empty()) {
                let end = closed(p);
                let line: Path = dense(p, step).into_iter().map(map).collect();
                // Remove pontos redundantes sem perder a curva.
                use geo::Simplify;
                *p = geo::LineString::from(line)
                    .simplify(0.01)
                    .0
                    .into_iter()
                    .map(|c| [c.x, c.y])
                    .collect();
                if end && p.first() != p.last() {
                    p.push(p[0]);
                }
            }
            ensure!(
                out.paths.iter().flatten().flatten().all(|v| v.is_finite()),
                "A distorção passou do limite"
            );
            Ok(out)
        })
        .collect()
}
/// Redesenha a imagem por triângulos da malha distorcida.
pub(crate) fn warp_image(s: &Shape, map: &dyn Fn(Pt) -> Pt) -> Result<Shape> {
    const N: usize = 48;
    let src = decode(s.raster.as_ref().context("Imagem ausente")?)?;
    let q = &s.paths[0];
    let at = |i: usize, j: usize| -> Pt {
        let (u, v) = (i as f64 / N as f64, j as f64 / N as f64);
        map(std::array::from_fn(|k| {
            q[0][k] + (q[1][k] - q[0][k]) * u + (q[3][k] - q[0][k]) * v
        }))
    };
    let grid: Vec<Pt> = (0..=N)
        .flat_map(|j| (0..=N).map(move |i| (i, j)))
        .map(|(i, j)| at(i, j))
        .collect();
    let mut b = Bounds {
        min: grid[0],
        max: grid[0],
    };
    for p in &grid {
        b.min = std::array::from_fn(|i| b.min[i].min(p[i]));
        b.max = std::array::from_fn(|i| b.max[i].max(p[i]));
    }
    let original = distance(q[0], q[1]).max(0.1);
    let mut scale = src.width() as f64 / original;
    let side = b.size()[0].max(b.size()[1]);
    ensure!(
        side.is_finite() && side > 0.,
        "A distorção passou do limite"
    );
    scale = scale.min(4000. / side);
    let [w, h] = b.size().map(|v| (v * scale).ceil().max(2.) as u32);
    let mut out = image::RgbaImage::new(w, h);
    let px = |p: Pt| [(p[0] - b.min[0]) * scale, (p[1] - b.min[1]) * scale];
    let (sw, sh) = ((src.width() - 1) as f64, (src.height() - 1) as f64);
    for j in 0..N {
        for i in 0..N {
            let id = |a: usize, b: usize| {
                (
                    grid[b * (N + 1) + a],
                    [a as f64 / N as f64, b as f64 / N as f64],
                )
            };
            let c = [id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)];
            for t in [[c[0], c[1], c[2]], [c[0], c[2], c[3]]] {
                let p = t.map(|v| px(v.0));
                let det = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1])
                    - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
                if det.abs() < 1e-9 {
                    continue;
                }
                let lo = |k: usize| {
                    p.iter()
                        .map(|v| v[k])
                        .fold(f64::MAX, f64::min)
                        .floor()
                        .max(0.) as u32
                };
                let hi = |k: usize, m: u32| {
                    (p.iter()
                        .map(|v| v[k])
                        .fold(f64::MIN, f64::max)
                        .ceil()
                        .max(0.) as u32)
                        .min(m - 1)
                };
                for y in lo(1)..=hi(1, h) {
                    for x in lo(0)..=hi(0, w) {
                        let (dx, dy) = (x as f64 + 0.5 - p[0][0], y as f64 + 0.5 - p[0][1]);
                        let r = (dx * (p[2][1] - p[0][1]) - dy * (p[2][0] - p[0][0])) / det;
                        let q = (dy * (p[1][0] - p[0][0]) - dx * (p[1][1] - p[0][1])) / det;
                        if r < -1e-6 || q < -1e-6 || r + q > 1. + 1e-6 {
                            continue;
                        }
                        let uv: Pt = std::array::from_fn(|k| {
                            t[0].1[k] + (t[1].1[k] - t[0].1[k]) * r + (t[2].1[k] - t[0].1[k]) * q
                        });
                        if let Some(c) = image::imageops::interpolate_bilinear(
                            &src,
                            (uv[0] * sw).clamp(0., sw) as f32,
                            (uv[1] * sh).clamp(0., sh) as f32,
                        ) {
                            out.put_pixel(x, y, c);
                        }
                    }
                }
            }
        }
    }
    let end = [b.min[0] + w as f64 / scale, b.min[1] + h as f64 / scale];
    let frame = Bounds {
        min: b.min,
        max: end,
    };
    let mut made = raster_shape(s, &out, frame)?;
    if let Some(plain) = &s.undyed {
        // As cores guardadas deformam junto, para poderem voltar depois.
        let mut twin = s.clone();
        twin.raster = Some(plain.clone());
        twin.undyed = None;
        made.undyed = warp_image(&twin, map)?.raster;
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Area;

    fn art() -> Shape {
        Shape::new(
            "R",
            vec![Bounds::between([10., 10.], [110., 60.]).rect()],
            INK,
        )
    }
    #[test]
    fn templates_start_neutral_and_stay_finite() -> Result<()> {
        for (kind, name) in TEMPLATES.iter().enumerate() {
            let same = apply(&[art()], &Warp::Template(kind, 0.))?;
            assert!(
                (same[0].polygons().unsigned_area() - 5000.).abs() < 1.,
                "{}",
                name
            );
            for k in [-1., -0.4, 0.5, 1.] {
                let out = apply(&[art()], &Warp::Template(kind, k))?;
                assert!(
                    out[0]
                        .paths
                        .iter()
                        .flatten()
                        .flatten()
                        .all(|v| v.is_finite())
                );
                if k.abs() < 1. {
                    let moved = (out[0].polygons().unsigned_area() - 5000.).abs() > 1.
                        || distance(out[0].bbox().min, [10., 10.]) > 0.1
                        || out[0].paths[0].len() > 8;
                    // Uma borda reta não mostra torção nem saliência central.
                    assert!(moved || kind >= 9, "{}", name);
                }
            }
        }
        Ok(())
    }
    #[test]
    fn mesh_and_perspective_hit_their_corners() -> Result<()> {
        let mut points: Vec<Pt> = (0..16)
            .map(|i| [(i % 4) as f64 / 3., (i / 4) as f64 / 3.])
            .collect();
        let frame = art().bbox();
        let map = Warp::Mesh(4, points.clone()).map(frame)?;
        for p in [[10., 10.], [37., 22.], [110., 60.]] {
            assert!(distance(map(p), p) < 1e-9);
        }
        points[0] = [-0.5, -0.5];
        assert!(distance(Warp::Mesh(4, points).map(frame)?([10., 10.]), [-40., -15.]) < 1e-9);
        let q = [[0.2, 0.], [0.8, 0.1], [1., 1.], [0., 0.9]];
        let map = Warp::Perspective(q).map(frame)?;
        for (p, want) in [[10., 10.], [110., 10.], [110., 60.], [10., 60.]]
            .iter()
            .zip(q)
        {
            assert!(distance(map(*p), [10. + want[0] * 100., 10. + want[1] * 50.]) < 1e-9);
        }
        assert!(
            Warp::Perspective([[0., 0.], [1., 1.], [1., 0.], [0., 1.]])
                .map(frame)
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn cone_template_matches_the_object_circumference() -> Result<()> {
        let size = [90., 70., 150.];
        let [top, bottom, angle] = cone_sector(size)?.unwrap();
        assert!((top * angle - PI * 90.).abs() < 1e-9 && (bottom * angle - PI * 70.).abs() < 1e-9);
        let slant = 150f64.hypot(10.);
        let area = angle * (top * top - bottom * bottom) / 2.;
        assert!((area - PI * (45. + 35.) * slant).abs() < 1e-6);
        assert!((cone_template(size)?.polygons().unsigned_area() / area - 1.).abs() < 1e-3);
        let out = apply(&[art()], &Warp::Cone(size))?;
        assert!((out[0].polygons().unsigned_area() / 5000. - 1.).abs() < 1e-3);
        // O topo, com raio maior, fica mais largo que a base.
        assert!(apply(&[art()], &Warp::Cone([20., 15., 150.])).is_err());
        assert!(cone_sector([80., 80., 100.])?.is_none());
        assert!(cone_template([60., 90., 100.])?.bbox().size()[0] > 50.);
        Ok(())
    }
    #[test]
    fn images_follow_the_same_warp() -> Result<()> {
        let img = image::RgbaImage::from_fn(100, 50, |x, _| {
            image::Rgba(if x < 50 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            })
        });
        let s = raster_shape(&art(), &img, art().bbox())?;
        let out = &apply(
            &[s],
            &Warp::Perspective([[0., 0.], [1., 0.25], [1., 0.75], [0., 1.]]),
        )?[0];
        let b = out.bbox();
        assert!((b.size()[0] - 100.).abs() < 1.1 && (b.size()[1] - 50.).abs() < 1.1);
        let px = decode(out.raster.as_ref().unwrap())?;
        assert_eq!(px.get_pixel(98, 2).0[3], 0);
        assert_eq!(px.get_pixel(98, 25).0, [0, 0, 255, 255]);
        assert_eq!(px.get_pixel(2, 25).0, [255, 0, 0, 255]);
        Ok(())
    }
}
