// SPDX-License-Identifier: GPL-3.0-or-later
//! Misturas entre camadas, com as fórmulas públicas do W3C Compositing and Blending.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Blend {
    #[default]
    Normal,
    /// Só em grupos: as camadas se misturam com o que está embaixo do grupo.
    Through,
    Darken,
    Multiply,
    ColorBurn,
    Lighten,
    Screen,
    ColorDodge,
    Add,
    Overlay,
    SoftLight,
    HardLight,
    Difference,
    Exclusion,
    Subtract,
    Hue,
    Saturation,
    Color,
    Luminosity,
    LinearBurn,
    DarkerColor,
    LighterColor,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Divide,
}
use Blend::*;
/// Nome e uma linha de separação antes de cada família.
pub const ALL: [(Blend, &str, bool); 27] = [
    (Through, "Direto (só grupos)", false),
    (Normal, "Normal", false),
    (Darken, "Escurecer", true),
    (Multiply, "Multiplicar", false),
    (ColorBurn, "Queimar cor", false),
    (LinearBurn, "Queimar por igual", false),
    (DarkerColor, "Cor mais escura", false),
    (Lighten, "Clarear", true),
    (Screen, "Projetar", false),
    (ColorDodge, "Abrir cor", false),
    (Add, "Somar", false),
    (LighterColor, "Cor mais clara", false),
    (Overlay, "Contrastar", true),
    (SoftLight, "Luz suave", false),
    (HardLight, "Luz dura", false),
    (VividLight, "Luz viva", false),
    (LinearLight, "Luz direta", false),
    (PinLight, "Luz pontual", false),
    (HardMix, "Mistura dura", false),
    (Difference, "Diferença", true),
    (Exclusion, "Exclusão", false),
    (Subtract, "Subtrair", false),
    (Divide, "Dividir", false),
    (Hue, "Matiz", true),
    (Saturation, "Saturação", false),
    (Color, "Cor", false),
    (Luminosity, "Luminosidade", false),
];
impl Blend {
    pub fn name(self) -> &'static str {
        ALL.iter().find(|b| b.0 == self).map_or("", |b| b.1)
    }
}
pub fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}
fn with_luma(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - luma(c);
    let c = c.map(|v| v + d);
    let l = luma(c);
    let low = c[0].min(c[1]).min(c[2]);
    let high = c[0].max(c[1]).max(c[2]);
    if low < 0. {
        c.map(|v| l + (v - l) * l / (l - low))
    } else if high > 1. {
        c.map(|v| l + (v - l) * (1. - l) / (high - l))
    } else {
        c
    }
}
fn sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}
fn with_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let low = c[0].min(c[1]).min(c[2]);
    let range = sat(c);
    if range <= 0. {
        return [0.; 3];
    }
    c.map(|v| (v - low) * s / range)
}
/// Cor resultante, com `b` embaixo e `s` em cima, de 0 a 1 e sem transparência.
pub fn mix(mode: Blend, b: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    let each = |f: fn(f32, f32) -> f32| std::array::from_fn(|i| f(b[i], s[i]));
    fn hard(b: f32, s: f32) -> f32 {
        if s <= 0.5 {
            2. * b * s
        } else {
            1. - 2. * (1. - b) * (1. - s)
        }
    }
    match mode {
        Normal | Through => s,
        Darken => each(f32::min),
        Multiply => each(|b, s| b * s),
        ColorBurn => each(|b, s| {
            if b >= 1. {
                1.
            } else if s <= 0. {
                0.
            } else {
                1. - ((1. - b) / s).min(1.)
            }
        }),
        Lighten => each(f32::max),
        Screen => each(|b, s| b + s - b * s),
        ColorDodge => each(|b, s| {
            if b <= 0. {
                0.
            } else if s >= 1. {
                1.
            } else {
                (b / (1. - s)).min(1.)
            }
        }),
        Add => each(|b, s| (b + s).min(1.)),
        Overlay => each(|b, s| hard(s, b)),
        HardLight => each(hard),
        SoftLight => each(|b, s| {
            if s <= 0.5 {
                b - (1. - 2. * s) * b * (1. - b)
            } else {
                let d = if b <= 0.25 {
                    ((16. * b - 12.) * b + 4.) * b
                } else {
                    b.sqrt()
                };
                b + (2. * s - 1.) * (d - b)
            }
        }),
        Difference => each(|b, s| (b - s).abs()),
        Exclusion => each(|b, s| b + s - 2. * b * s),
        Subtract => each(|b, s| (b - s).max(0.)),
        Hue => with_luma(with_sat(s, sat(b)), luma(b)),
        Saturation => with_luma(with_sat(b, sat(s)), luma(b)),
        Color => with_luma(s, luma(b)),
        Luminosity => with_luma(b, luma(s)),
        LinearBurn => each(|b, s| (b + s - 1.).max(0.)),
        DarkerColor => {
            if luma(s) < luma(b) {
                s
            } else {
                b
            }
        }
        LighterColor => {
            if luma(s) > luma(b) {
                s
            } else {
                b
            }
        }
        VividLight => each(|b, s| {
            if s <= 0.5 {
                if s <= 0. {
                    if b >= 1. { 1. } else { 0. }
                } else {
                    1. - ((1. - b) / (2. * s)).min(1.)
                }
            } else if s >= 1. {
                if b <= 0. { 0. } else { 1. }
            } else {
                (b / (2. * (1. - s))).min(1.)
            }
        }),
        LinearLight => each(|b, s| (b + 2. * s - 1.).clamp(0., 1.)),
        PinLight => each(|b, s| {
            if s <= 0.5 {
                b.min(2. * s)
            } else {
                b.max(2. * s - 1.)
            }
        }),
        HardMix => each(|b, s| if b + s >= 1. { 1. } else { 0. }),
        Divide => each(|b, s| {
            if s <= 0. {
                if b <= 0. { 0. } else { 1. }
            } else {
                (b / s).min(1.)
            }
        }),
    }
}
/// Junta uma linha sobre outra. As duas têm a cor já multiplicada pela transparência.
/// Com `clip`, a transparência de baixo não muda.
pub fn over(mode: Blend, low: &mut [[f32; 4]], top: &[[f32; 4]], opacity: f32, clip: bool) {
    if matches!(mode, Normal | Through) && !clip {
        for (d, s) in low.iter_mut().zip(top) {
            let k = 1. - s[3] * opacity;
            for i in 0..4 {
                d[i] = s[i] * opacity + d[i] * k;
            }
        }
        return;
    }
    for (d, s) in low.iter_mut().zip(top) {
        let sa = s[3] * opacity;
        if sa <= 0. || (clip && d[3] <= 0.) {
            continue;
        }
        let da = d[3];
        let top: [f32; 3] = std::array::from_fn(|i| s[i] / s[3]);
        let mixed = if da > 0. {
            let under = std::array::from_fn(|i| (d[i] / da).min(1.));
            mix(mode, under, top)
        } else {
            top
        };
        if clip {
            for i in 0..3 {
                d[i] += (mixed[i] * da - d[i]) * sa;
            }
            continue;
        }
        for i in 0..3 {
            let c = (1. - da) * top[i] + da * mixed[i];
            d[i] = c * sa + d[i] * (1. - sa);
        }
        d[3] = sa + da * (1. - sa);
    }
}

#[test]
fn blends_match_known_values() {
    let near = |a: [f32; 3], b: [f32; 3]| {
        assert!(
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.002),
            "{a:?} {b:?}"
        )
    };
    let (b, s) = ([0.2, 0.5, 0.8], [0.6, 0.4, 0.1]);
    near(mix(Multiply, b, s), [0.12, 0.2, 0.08]);
    near(mix(Screen, b, s), [0.68, 0.7, 0.82]);
    near(mix(Overlay, b, s), [0.24, 0.4, 0.64]);
    near(mix(Difference, b, s), [0.4, 0.1, 0.7]);
    // Matiz, cor e luminosidade guardam o brilho de quem o fornece.
    assert!((luma(mix(Color, b, s)) - luma(b)).abs() < 0.002);
    assert!((luma(mix(Luminosity, b, s)) - luma(s)).abs() < 0.002);
    for (mode, ..) in ALL {
        for v in mix(mode, b, s) {
            assert!((-0.001..=1.001).contains(&v), "{mode:?} {v}");
        }
        // Em cima do vazio, toda mistura mostra a própria camada.
        let mut low = [[0.; 4]];
        over(mode, &mut low, &[[0.3, 0.2, 0.05, 0.5]], 1., false);
        near([low[0][0], low[0][1], low[0][2]], [0.3, 0.2, 0.05]);
        assert_eq!(low[0][3], 0.5);
    }
}
