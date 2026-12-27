// SPDX-License-Identifier: GPL-3.0-or-later
//! A borda paralela sem pontas nem reentrâncias a mais. Peças separadas ou com furos deixam
//! bicos onde os arcos de uma encontram os da outra; aqui eles são preenchidos.
use crate::curves::Contour;
use crate::model::{Path, Pt, Shape, combine, distance, rings};
use anyhow::{Result, ensure};
use geo::algorithm::buffer::{BufferStyle, LineJoin};
use geo::{Area, BooleanOps, Buffer, MultiPolygon};

/// Quinas da borda.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corners {
    pub round: bool,
    /// Sem os bicos. O número é quanto suavizar: 1 é o normal.
    pub calm: Option<f64>,
    /// Tamanho máximo da ponta viva, em vezes a distância.
    pub limit: f64,
}

fn grow(area: &MultiPolygon<f64>, by: f64, join: LineJoin<f64>) -> MultiPolygon<f64> {
    area.buffer_with_style(BufferStyle::new(by).line_join(join))
}
/// Arcos com desvio de menos de um centésimo de milímetro.
fn soft(area: &MultiPolygon<f64>, by: f64) -> MultiPolygon<f64> {
    let step = (0.02 / by.abs().max(0.01)).sqrt().clamp(0.005, 0.2);
    grow(area, by, LineJoin::Round(step))
}
/// Preenche o que um disco deste raio não alcança por fora.
fn close(area: &MultiPolygon<f64>, by: f64) -> MultiPolygon<f64> {
    soft(&soft(area, by), -by)
}
/// Tira o que um disco deste raio não alcança por dentro.
fn open(area: &MultiPolygon<f64>, by: f64) -> MultiPolygon<f64> {
    soft(&soft(area, -by), by)
}
/// Os vãos rasos viram uma linha quase reta. Os fundos ficam, com o fundo arredondado.
fn calm(area: &MultiPolygon<f64>, far: f64) -> MultiPolygon<f64> {
    let wide = close(area, 10. * far);
    let gaps = wide.difference(area);
    let shallow: Vec<_> = gaps
        .0
        .into_iter()
        .filter(|gap| {
            let gap = MultiPolygon(vec![gap.clone()]);
            soft(&gap, -far / 4.).unsigned_area() < 1e-6
        })
        .collect();
    // A folga une os pedaços que só se encostam.
    let filled = area.union(&soft(&MultiPolygon(shallow), 0.01));
    close(&filled, far)
}

/// A volta sem os restos da conta: idas e voltas no mesmo lugar e pontos quase juntos, que
/// dariam uma direção errada à curva. Começa no lado mais longo, longe dos arcos.
fn clean(ring: &Path) -> Path {
    let mut p = ring[..ring.len() - 1].to_vec();
    let back = |a: Pt, b: Pt, c: Pt| {
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        distance(a, b) < 1e-6 || u[0] * v[0] + u[1] * v[1] < -0.98 * distance(a, b) * distance(b, c)
    };
    let mut i = 0;
    let mut calm = 0;
    while p.len() > 3 && calm < p.len() {
        let n = p.len();
        i %= n;
        if back(p[(i + n - 1) % n], p[i], p[(i + 1) % n]) {
            p.remove(i);
            i = i.saturating_sub(1);
            calm = 0;
        } else {
            i += 1;
            calm += 1;
        }
    }
    let n = p.len();
    let long = |i: &usize| distance(p[*i], p[(i + 1) % n]);
    let from = (0..n).max_by(|a, b| long(a).total_cmp(&long(b)));
    p.rotate_left(from.unwrap_or(0));
    p.push(p[0]);
    let line = geo::Simplify::simplify(&geo::LineString::from(p), 0.01).0;
    let mut out: Path = vec![];
    for q in line[..line.len() - 1].iter().map(|q| [q.x, q.y]) {
        if out.last().is_none_or(|&l| distance(l, q) > 0.05)
            && (out.is_empty() || distance(out[0], q) > 0.05)
        {
            out.push(q);
        }
    }
    out.push(out[0]);
    out
}

/// Borda por fora (`by` positivo) ou por dentro.
pub fn offset(input: &[Shape], by: f64, corners: Corners) -> Result<Shape> {
    let mut out = combine(input, "Contorno", 0.)?;
    // Abaixo deste ângulo a ponta é cortada. O canto reto sempre fica vivo.
    let sharp = LineJoin::Miter(2. * (1. / corners.limit.clamp(1.5, 20.)).asin());
    let join = if corners.round {
        LineJoin::Round(0.1)
    } else {
        sharp.clone()
    };
    let area = out.polygons();
    let Some(power) = corners.calm else {
        out.paths = rings(&grow(&area, by, join));
        ensure!(!out.paths.is_empty(), "A distância é maior que a forma");
        return Ok(out);
    };
    let far = 2. * by.abs() * power;
    let smooth = calm(&soft(&area, by), far);
    let made = match (by > 0., corners.round) {
        (true, true) => smooth,
        // A peça já sem os vãos dá a borda, e só as quinas dela ficam vivas.
        (true, false) => {
            // Cada quina volta a ser um ponto só, senão a ponta sairia chanfrada.
            let whole = geo::Simplify::simplify(&soft(&smooth, -by), 0.02);
            close(&grow(&whole, by, sharp), far)
        }
        (false, true) => {
            let round = open(&smooth, by.abs() * power);
            if round.0.len() == smooth.0.len() {
                round
            } else {
                smooth
            }
        }
        (false, false) => smooth,
    };
    // Restos da conta entre arcos, menores que um furo de alfinete.
    let real = |p: &&Path| {
        geo::Polygon::new(geo::LineString::from((*p).clone()), vec![]).unsigned_area() > 0.05
    };
    let lines: Vec<Contour> = (rings(&made).iter().filter(real))
        .map(|p| {
            let far = clean(p);
            crate::lines::simplify(&Contour::from_path(&far), 0.03)
        })
        .collect();
    ensure!(!lines.is_empty(), "A distância é maior que a forma");
    out.curves = lines;
    out.rebuild_paths();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{INK, closed};

    /// Quinas viradas para dentro, vistas de meio em meio milímetro.
    fn nicks(s: &Shape) -> usize {
        assert!(s.paths.iter().all(closed));
        let count = |p: &Path| {
            let side: f64 = (p.windows(2))
                .map(|e| e[0][0] * e[1][1] - e[1][0] * e[0][1])
                .sum();
            let mut dots: Path = vec![];
            let mut left = 0.;
            for e in p.windows(2) {
                let long = distance(e[0], e[1]);
                while left < long {
                    dots.push(std::array::from_fn(|k| {
                        e[0][k] + (e[1][k] - e[0][k]) * left / long
                    }));
                    left += 0.5;
                }
                left -= long;
            }
            let n = dots.len();
            (0..n)
                .filter(|&i| {
                    let (a, b, c) = (dots[(i + n - 1) % n], dots[i], dots[(i + 1) % n]);
                    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
                    let turn = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
                    turn * side.signum() < -0.35
                })
                .count()
        };
        s.paths.iter().map(count).sum()
    }
    fn shape(points: &[[f64; 2]]) -> Shape {
        let mut p = points.to_vec();
        p.push(p[0]);
        Shape::new("P", vec![p], INK)
    }
    /// Um pássaro de dobradura, com frestas entre as partes.
    fn bird() -> Vec<Shape> {
        let k = 0.33;
        [
            vec![[134., 30.], [155., 88.], [38., 117.]],
            vec![[155., 88.], [217., 137.], [107., 253.]],
            vec![[209., 145.], [107., 253.], [205., 327.]],
            vec![[227., 155.], [288., 230.], [216., 327.]],
            vec![[232., 150.], [372., 97.], [292., 228.]],
        ]
        .iter()
        .map(|p| shape(&p.iter().map(|q| q.map(|v| v * k)).collect::<Vec<_>>()))
        .collect()
    }
    fn with(round: bool, calm: bool) -> Corners {
        Corners {
            round,
            calm: calm.then_some(1.),
            limit: 2.,
        }
    }
    #[test]
    fn the_simplified_border_has_no_nicks_between_parts() -> Result<()> {
        for d in [1.5, 3., 6.] {
            for round in [true, false] {
                let plain = offset(&bird(), d, with(round, false))?;
                let calm = offset(&bird(), d, with(round, true))?;
                assert!(nicks(&plain) > 1, "{d} {round}");
                assert_eq!(nicks(&calm), 0, "{d} {round}");
                assert_eq!(calm.paths.len(), 1);
                // Cobre a borda comum e não passa muito dela.
                let [a, b] = [&plain, &calm].map(|s| s.polygons());
                assert!(a.difference(&b).unsigned_area() < 0.02 * a.unsigned_area());
                assert!(b.unsigned_area() < 1.12 * a.unsigned_area(), "{d} {round}");
            }
        }
        Ok(())
    }
    #[test]
    fn simple_shapes_stay_the_same_and_the_inside_works() -> Result<()> {
        let square = [shape(&[[0., 0.], [40., 0.], [40., 40.], [0., 40.]])];
        for round in [true, false] {
            for d in [4., -4.] {
                let [a, b] = [false, true].map(|c| offset(&square, d, with(round, c)));
                let (a, b) = (a?.polygons(), b?.polygons());
                let off = a.difference(&b).unsigned_area() + b.difference(&a).unsigned_area();
                let most = if d < 0. && round { 20. } else { 2. };
                assert!(off < most, "{round} {d}: {off}");
            }
        }
        assert!(offset(&square, -30., with(true, true)).is_err());
        Ok(())
    }
    #[test]
    fn a_traced_drawing_is_quick_enough_to_follow_the_slider() -> Result<()> {
        let ring: Path = (0..=4000)
            .map(|k| {
                let a = f64::from(k % 4000) * std::f64::consts::TAU / 4000.;
                let r = 80. + 6. * (a * 23.).sin() + 0.4 * (a * 311.).sin();
                [100. + r * a.cos(), 100. + r * a.sin()]
            })
            .collect();
        let s = [Shape::new("T", vec![ring], INK)];
        let start = std::time::Instant::now();
        let out = offset(&s, 3., with(true, true))?;
        let took = start.elapsed().as_secs_f64();
        eprintln!(
            "borda simplificada: {took:.2} s, {} pontos",
            out.curves[0].nodes.len()
        );
        assert!(took < 2.);
        Ok(())
    }
}
