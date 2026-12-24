// SPDX-License-Identifier: GPL-3.0-or-later
//! Cor perceptual e os modelos de cor da figura e do fundo.

pub type Lab = [f32; 3];

fn cube_root(x: f32) -> f32 {
    // Estimativa pelos bits e dois passos de Newton: erro abaixo de 1e-5.
    let mut y = f32::from_bits(x.to_bits() / 3 + 0x2a51_2400);
    y = (2. * y + x / (y * y)) / 3.;
    (2. * y + x / (y * y)) / 3.
}
fn linear() -> &'static [f32; 256] {
    static TABLE: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let v = i as f32 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        })
    })
}
/// OKLab em escala 0 a 100, próxima da diferença que o olho percebe.
pub fn lab(rgb: [u8; 3]) -> Lab {
    lab_with(rgb, 1e-7)
}
/// Para escolher por cor: com um pouco de luz somada, o ruído quase preto não parece
/// uma cor diferente.
pub fn lab_picked(rgb: [u8; 3]) -> Lab {
    lab_with(rgb, 0.002)
}
fn lab_with([r, g, b]: [u8; 3], flare: f32) -> Lab {
    let t = linear();
    let (r, g, b) = (t[r as usize], t[g as usize], t[b as usize]);
    let l = cube_root(0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b + flare);
    let m = cube_root(0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b + flare);
    let s = cube_root(0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b + flare);
    [
        100. * (0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s),
        100. * (1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s),
        100. * (0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s),
    ]
}
/// Distância de cor. O brilho pesa menos, para tolerar sombra e iluminação desigual.
pub fn difference(a: Lab, b: Lab) -> f32 {
    let [l, u, v] = std::array::from_fn(|i| a[i] - b[i]);
    (0.6 * l * l + 2.5 * (u * u + v * v)).sqrt()
}
pub fn square(a: Lab, b: Lab) -> f32 {
    (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum()
}

/// Mistura de gaussianas com covariância completa.
pub struct Mixture {
    parts: Vec<Part>,
}
struct Part {
    mean: Lab,
    inverse: [[f32; 3]; 3],
    offset: f32,
}
impl Mixture {
    pub fn new(samples: &[(Lab, f32)], count: usize) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let centers = cluster(samples, count);
        let mut sums = vec![[0f64; 10]; centers.len()];
        for &(c, weight) in samples {
            let k = nearest(&centers, c);
            let s = &mut sums[k];
            let (c, m) = (c.map(f64::from), f64::from(weight));
            s[0] += m;
            for i in 0..3 {
                s[1 + i] += m * c[i];
            }
            for (slot, (i, j)) in [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)]
                .into_iter()
                .enumerate()
            {
                s[4 + slot] += m * c[i] * c[j];
            }
        }
        let total: f64 = sums.iter().map(|s| s[0]).sum();
        let parts = sums
            .iter()
            .filter(|s| s[0] > total * 1e-3)
            .map(|s| {
                let n = s[0];
                let mean: [f64; 3] = std::array::from_fn(|i| s[1 + i] / n);
                let cov = |slot: usize, i: usize, j: usize| {
                    s[4 + slot] / n - mean[i] * mean[j] + if i == j { 1.5 } else { 0. }
                };
                let (a, b, c) = (cov(0, 0, 0), cov(1, 0, 1), cov(2, 0, 2));
                let (d, e, f) = (cov(3, 1, 1), cov(4, 1, 2), cov(5, 2, 2));
                let det =
                    (a * (d * f - e * e) - b * (b * f - c * e) + c * (b * e - c * d)).max(1e-3);
                let inv = [
                    [d * f - e * e, c * e - b * f, b * e - c * d],
                    [c * e - b * f, a * f - c * c, b * c - a * e],
                    [b * e - c * d, b * c - a * e, a * d - b * b],
                ];
                Part {
                    mean: mean.map(|v| v as f32),
                    inverse: inv.map(|r| r.map(|v| (v / det) as f32)),
                    offset: (0.5 * det.ln() - (n / total).ln()) as f32,
                }
            })
            .collect();
        Some(Self { parts })
    }
    /// Menos o logaritmo da probabilidade, pelo componente mais provável.
    pub fn cost(&self, c: Lab) -> f32 {
        self.parts
            .iter()
            .map(|p| {
                let d: Lab = std::array::from_fn(|i| c[i] - p.mean[i]);
                let q: f32 = (0..3)
                    .map(|i| d[i] * (0..3).map(|j| p.inverse[i][j] * d[j]).sum::<f32>())
                    .sum();
                p.offset + 0.5 * q
            })
            .fold(f32::MAX, f32::min)
    }
}
pub fn nearest(centers: &[Lab], c: Lab) -> usize {
    let mut best = (f32::MAX, 0);
    for (k, &m) in centers.iter().enumerate() {
        let d = square(m, c);
        if d < best.0 {
            best = (d, k);
        }
    }
    best.1
}
/// k-médias com início determinístico: o mesmo desenho dá sempre o mesmo recorte.
pub fn cluster(samples: &[(Lab, f32)], count: usize) -> Vec<Lab> {
    let step = (samples.len() / 6000).max(1);
    let some: Vec<_> = samples.iter().step_by(step).copied().collect();
    let average = |items: &mut dyn Iterator<Item = (Lab, f32)>| {
        let mut sum = [0f32; 4];
        for (c, m) in items {
            for i in 0..3 {
                sum[i] += c[i] * m;
            }
            sum[3] += m;
        }
        (sum[3] > 0.).then(|| [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3]])
    };
    let Some(first) = average(&mut some.iter().copied()) else {
        return vec![samples[0].0];
    };
    let mut centers = vec![first];
    let mut far = vec![f32::MAX; some.len()];
    while centers.len() < count {
        let last = centers[centers.len() - 1];
        let mut best = (0., 0);
        for (i, (c, m)) in some.iter().enumerate() {
            far[i] = far[i].min(square(*c, last));
            // A raiz evita que um pixel perdido vire centro.
            let v = far[i].min(900.) * m.sqrt();
            if v > best.0 {
                best = (v, i);
            }
        }
        if best.0 < 4. {
            break;
        }
        centers.push(some[best.1].0);
    }
    for _ in 0..8 {
        let owner: Vec<usize> = some.iter().map(|(c, _)| nearest(&centers, *c)).collect();
        for (k, center) in centers.iter_mut().enumerate() {
            let mut mine = some
                .iter()
                .zip(&owner)
                .filter(|(_, o)| **o == k)
                .map(|(s, _)| *s);
            if let Some(m) = average(&mut mine) {
                *center = m;
            }
        }
    }
    centers
}

pub fn percentile(values: &[f32], at: f32) -> f32 {
    let mut v: Vec<f32> = values
        .iter()
        .step_by((values.len() / 20000).max(1))
        .copied()
        .collect();
    v.sort_by(f32::total_cmp);
    v.get(((v.len().max(1) - 1) as f32 * at) as usize)
        .copied()
        .unwrap_or(0.)
}
