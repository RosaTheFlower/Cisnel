// SPDX-License-Identifier: GPL-3.0-or-later
//! Efeitos presos a uma camada ou grupo. Nada muda na pintura: eles são refeitos ao desenhar.
//! Cada pedaço da imagem é calculado sozinho, com uma margem em volta, e o resultado é igual.
use super::compose::Buf;
use super::pixels::Area;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Shadow,
    InnerShadow,
    Glow,
    InnerGlow,
    Outline,
    Relief,
    Paint,
    Gradient,
    Blur,
    Sharpen,
    Light,
    Hue,
    Levels,
    Gray,
    Invert,
    Noise,
    Mosaic,
    Satin,
    Pattern,
    LongShadow,
    MotionBlur,
    Median,
    HighPass,
    Bloom,
    Split,
    Emboss,
    Edges,
    Sketch,
    Oil,
    Halftone,
    Dither,
    Wave,
    Vignette,
    Curves,
    Exposure,
    Tones,
    Warmth,
    Vibrance,
    Balance,
    Mixer,
    Colorize,
    PhotoFilter,
    GradientMap,
    Posterize,
    Threshold,
}
use Kind::*;
pub struct Param {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub start: f32,
    pub unit: &'static str,
    /// Escolha entre nomes, no lugar de um número.
    pub list: &'static [&'static str],
}
/// Medidas em pontos crescem com a resolução; ângulos e porcentagens, não.
const PX: &str = "px";
pub(super) const fn param(
    name: &'static str,
    min: f32,
    max: f32,
    start: f32,
    unit: &'static str,
) -> Param {
    Param {
        name,
        min,
        max,
        start,
        unit,
        list: &[],
    }
}
pub(super) const fn pick(name: &'static str, start: f32, list: &'static [&'static str]) -> Param {
    Param {
        name,
        min: 0.,
        max: list.len() as f32 - 1.,
        start,
        unit: "",
        list,
    }
}
/// Família de um efeito, na ordem do menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Enfeita a camada: sombra, contorno, relevo.
    Style,
    /// Muda os pontos olhando os vizinhos.
    Filter,
    /// Só cor, ponto a ponto. Serve de camada de ajuste.
    Tone,
}
pub fn class(kind: Kind) -> Class {
    match kind {
        Shadow | InnerShadow | Glow | InnerGlow | Outline | Relief | Paint | Gradient | Satin
        | Pattern | LongShadow => Class::Style,
        Light | Hue | Levels | Gray | Invert | Curves | Exposure | Tones | Warmth | Vibrance
        | Balance | Mixer | Colorize | PhotoFilter | GradientMap | Posterize | Threshold => {
            Class::Tone
        }
        _ => Class::Filter,
    }
}
pub struct Spec {
    pub kind: Kind,
    pub name: &'static str,
    pub hint: &'static str,
    /// Nome de cada cor usada.
    pub colors: &'static [&'static str],
    pub params: &'static [Param],
}
#[rustfmt::skip]
pub static SPECS: [Spec; 45] = [
    Spec { kind: Shadow, name: "Sombra", hint: "Atrás da pintura", colors: &["Cor"], params: &[
        param("Ângulo", 0., 360., 45., "°"), param("Distância", 0., 200., 12., PX), param("Desfoque", 0., 150., 12., PX), param("Força", 0., 95., 0., "%")] },
    Spec { kind: InnerShadow, name: "Sombra interna", hint: "Como um recorte no papel", colors: &["Cor"], params: &[
        param("Ângulo", 0., 360., 45., "°"), param("Distância", 0., 200., 8., PX), param("Desfoque", 0., 150., 10., PX), param("Força", 0., 95., 0., "%")] },
    Spec { kind: Glow, name: "Brilho externo", hint: "Luz em volta da pintura", colors: &["Cor"], params: &[
        param("Tamanho", 1., 150., 18., PX), param("Força", 0., 95., 30., "%")] },
    Spec { kind: InnerGlow, name: "Brilho interno", hint: "Luz a partir da borda, para dentro", colors: &["Cor"], params: &[
        param("Tamanho", 1., 150., 14., PX), param("Força", 0., 95., 20., "%")] },
    Spec { kind: Outline, name: "Contorno", hint: "Uma linha em volta da pintura", colors: &["Cor"], params: &[
        param("Largura", 1., 120., 6., PX), param("Para dentro", 0., 100., 0., "%")] },
    Spec { kind: Relief, name: "Relevo", hint: "Luz e sombra nas bordas", colors: &["Luz", "Sombra"], params: &[
        param("Ângulo", 0., 360., 225., "°"), param("Tamanho", 1., 80., 8., PX), param("Força", 0., 100., 60., "%")] },
    Spec { kind: Paint, name: "Cobrir com cor", hint: "Uma cor sobre toda a pintura", colors: &["Cor"], params: &[] },
    Spec { kind: Gradient, name: "Cobrir com degradê", hint: "De uma cor a outra", colors: &["Início", "Fim"], params: &[
        param("Ângulo", 0., 360., 90., "°")] },
    Spec { kind: Blur, name: "Desfocar", hint: "Amacia a camada inteira", colors: &[], params: &[
        param("Raio", 0., 100., 6., PX)] },
    Spec { kind: Sharpen, name: "Nitidez", hint: "Realça os detalhes", colors: &[], params: &[
        param("Força", 0., 300., 80., "%"), param("Raio", 1., 30., 2., PX)] },
    Spec { kind: Light, name: "Brilho e contraste", hint: "Clareia, escurece, separa os tons", colors: &[], params: &[
        param("Brilho", -100., 100., 0., "%"), param("Contraste", -100., 100., 0., "%")] },
    Spec { kind: Hue, name: "Matiz e saturação", hint: "Gira e intensifica as cores", colors: &[], params: &[
        param("Matiz", -180., 180., 0., "°"), param("Saturação", -100., 100., 0., "%"), param("Luminosidade", -100., 100., 0., "%")] },
    Spec { kind: Levels, name: "Níveis", hint: "Pontos de preto, meio e branco", colors: &[], params: &[
        param("Preto", 0., 254., 0., ""), param("Meio", 0.1, 5., 1., ""), param("Branco", 1., 255., 255., "")] },
    Spec { kind: Gray, name: "Preto e branco", hint: "Só os tons de cinza", colors: &[], params: &[
        param("Força", 0., 100., 100., "%")] },
    Spec { kind: Invert, name: "Inverter", hint: "O negativo da pintura", colors: &[], params: &[] },
    Spec { kind: Noise, name: "Granulado", hint: "Grão de filme", colors: &[], params: &[
        param("Força", 0., 100., 20., "%")] },
    Spec { kind: Mosaic, name: "Mosaico", hint: "Quadrados de uma cor só", colors: &[], params: &[
        param("Lado", 2., 100., 12., PX)] },
    Spec { kind: Satin, name: "Cetim", hint: "Dobras de luz por dentro da pintura", colors: &["Cor"], params: &[
        param("Ângulo", 0., 360., 20., "°"), param("Distância", 1., 120., 14., PX), param("Desfoque", 0., 120., 16., PX)] },
    Spec { kind: Pattern, name: "Cobrir com estampa", hint: "Listras, bolinhas ou xadrez sobre a pintura", colors: &["Desenho", "Fundo"], params: &[
        pick("Estampa", 0., &["Listras", "Bolinhas", "Xadrez", "Quadriculado", "Ziguezague"]), param("Tamanho", 2., 200., 24., PX), param("Ângulo", 0., 360., 45., "°"), param("Cheio", 5., 95., 50., "%")] },
    Spec { kind: LongShadow, name: "Sombra longa", hint: "Uma sombra reta que se estende", colors: &["Cor"], params: &[
        param("Ângulo", 0., 360., 45., "°"), param("Comprimento", 1., 200., 60., PX), param("Sumir", 0., 100., 0., "%")] },
    Spec { kind: MotionBlur, name: "Desfoque de movimento", hint: "Como uma foto tremida em uma direção", colors: &[], params: &[
        param("Ângulo", 0., 360., 0., "°"), param("Distância", 1., 150., 24., PX)] },
    Spec { kind: Median, name: "Tirar ruído", hint: "Some com pontinhos e riscos finos", colors: &[], params: &[
        param("Raio", 1., 12., 2., PX), param("Limite", 0., 100., 0., "%")] },
    Spec { kind: HighPass, name: "Passa-alta", hint: "Deixa só os detalhes, sobre cinza", colors: &[], params: &[
        param("Raio", 1., 100., 8., PX)] },
    Spec { kind: Bloom, name: "Luz difusa", hint: "As partes claras brilham em volta", colors: &[], params: &[
        param("Força", 0., 200., 70., "%"), param("Raio", 1., 100., 20., PX), param("A partir de", 0., 100., 55., "%")] },
    Spec { kind: Split, name: "Separar as cores", hint: "Vermelho e azul saem do lugar", colors: &[], params: &[
        param("Ângulo", 0., 360., 0., "°"), param("Distância", 0., 60., 6., PX)] },
    Spec { kind: Emboss, name: "Baixo-relevo", hint: "Pedra talhada, em cinza", colors: &[], params: &[
        param("Ângulo", 0., 360., 225., "°"), param("Altura", 1., 20., 2., PX), param("Força", 10., 500., 120., "%")] },
    Spec { kind: Edges, name: "Achar as bordas", hint: "Só os contornos da imagem", colors: &["Traço", "Fundo"], params: &[
        param("Força", 10., 500., 150., "%"), pick("Cor", 0., &["Da imagem", "Traço e fundo"])] },
    Spec { kind: Sketch, name: "Desenho a lápis", hint: "Traços cinza sobre papel", colors: &["Grafite", "Papel"], params: &[
        param("Traço", 1., 40., 8., PX), param("Força", 20., 300., 120., "%")] },
    Spec { kind: Oil, name: "Pintura a óleo", hint: "Manchas de tinta com bordas firmes", colors: &[], params: &[
        param("Pincel", 1., 16., 4., PX)] },
    Spec { kind: Halftone, name: "Retícula", hint: "Pontos de jornal ou serigrafia", colors: &["Tinta", "Papel"], params: &[
        param("Tamanho", 3., 60., 10., PX), param("Ângulo", 0., 90., 45., "°"), pick("Cores", 0., &["Uma tinta", "Quatro tintas"])] },
    Spec { kind: Dither, name: "Pontilhado", hint: "Só duas cores, com pontos soltos", colors: &["Escuro", "Claro"], params: &[
        param("Lado", 1., 20., 2., PX), param("Meio", 5., 95., 50., "%")] },
    Spec { kind: Wave, name: "Ondas", hint: "Entorta a imagem em ondas", colors: &[], params: &[
        param("Altura", 0., 80., 10., PX), param("Comprimento", 4., 600., 90., PX), param("Ângulo", 0., 360., 0., "°")] },
    Spec { kind: Vignette, name: "Vinheta", hint: "Escurece ou colore os cantos", colors: &["Cor"], params: &[
        param("Tamanho", 0., 100., 45., "%"), param("Maciez", 1., 100., 60., "%")] },
    Spec { kind: Curves, name: "Curvas", hint: "Muda cada tom por uma curva", colors: &[], params: &[] },
    Spec { kind: Exposure, name: "Exposição", hint: "Como abrir mais ou menos a câmera", colors: &[], params: &[
        param("Exposição", -5., 5., 0., ""), param("Pretos", -50., 50., 0., "%"), param("Gama", 0.1, 5., 1., "")] },
    Spec { kind: Tones, name: "Sombras e realces", hint: "Recupera o escuro e o claro demais", colors: &[], params: &[
        param("Sombras", -100., 100., 0., "%"), param("Realces", -100., 100., 0., "%"), param("Meios-tons", -100., 100., 0., "%")] },
    Spec { kind: Warmth, name: "Temperatura", hint: "Mais quente ou mais fria", colors: &[], params: &[
        param("Temperatura", -100., 100., 0., "%"), param("Verde e magenta", -100., 100., 0., "%")] },
    Spec { kind: Vibrance, name: "Vibração", hint: "Aviva as cores apagadas sem estourar as vivas", colors: &[], params: &[
        param("Vibração", -100., 100., 40., "%"), param("Saturação", -100., 100., 0., "%")] },
    Spec { kind: Balance, name: "Equilíbrio de cor", hint: "Puxa sombras, meios e luzes para uma cor", colors: &[], params: &[
        param("Sombras: vermelho", -100., 100., 0., ""), param("Sombras: verde", -100., 100., 0., ""), param("Sombras: azul", -100., 100., 0., ""),
        param("Meios: vermelho", -100., 100., 0., ""), param("Meios: verde", -100., 100., 0., ""), param("Meios: azul", -100., 100., 0., ""),
        param("Luzes: vermelho", -100., 100., 0., ""), param("Luzes: verde", -100., 100., 0., ""), param("Luzes: azul", -100., 100., 0., "")] },
    Spec { kind: Mixer, name: "Misturar canais", hint: "Quanto de cada canal entra em cada cor", colors: &[], params: &[
        param("Vermelho de vermelho", -200., 200., 100., "%"), param("Vermelho de verde", -200., 200., 0., "%"), param("Vermelho de azul", -200., 200., 0., "%"),
        param("Verde de vermelho", -200., 200., 0., "%"), param("Verde de verde", -200., 200., 100., "%"), param("Verde de azul", -200., 200., 0., "%"),
        param("Azul de vermelho", -200., 200., 0., "%"), param("Azul de verde", -200., 200., 0., "%"), param("Azul de azul", -200., 200., 100., "%")] },
    Spec { kind: Colorize, name: "Tingir", hint: "Tudo em tons de uma cor", colors: &[], params: &[
        param("Matiz", 0., 360., 210., "°"), param("Saturação", 0., 100., 50., "%"), param("Luminosidade", -100., 100., 0., "%")] },
    Spec { kind: PhotoFilter, name: "Filtro de lente", hint: "Um vidro colorido na frente da câmera", colors: &["Vidro"], params: &[
        param("Densidade", 0., 100., 35., "%")] },
    Spec { kind: GradientMap, name: "Mapa de degradê", hint: "Uma cor para o escuro, outra para o claro", colors: &["Escuro", "Claro"], params: &[
        param("Força", 0., 100., 100., "%")] },
    Spec { kind: Posterize, name: "Posterizar", hint: "Poucos tons, em faixas", colors: &[], params: &[
        param("Tons", 2., 32., 4., "")] },
    Spec { kind: Threshold, name: "Limiar", hint: "Só preto e branco", colors: &[], params: &[
        param("Limite", 1., 255., 128., "")] },
];
pub fn spec(kind: Kind) -> &'static Spec {
    SPECS.iter().find(|s| s.kind == kind).unwrap_or(&SPECS[0])
}

fn on() -> bool {
    true
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub kind: Kind,
    #[serde(default = "on")]
    pub on: bool,
    pub colors: [[u8; 4]; 2],
    pub v: Vec<f32>,
    /// Pontos das curvas, de 0 a 1: todas as cores, vermelho, verde e azul.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<Vec<[f32; 2]>>,
}
impl Effect {
    pub fn new(kind: Kind) -> Self {
        let v = spec(kind).params.iter().map(|p| p.start).collect();
        let colors = match kind {
            Shadow | InnerShadow => [[0, 0, 0, 150], [0; 4]],
            Glow | InnerGlow => [[255, 236, 150, 210], [0; 4]],
            Outline => [[255, 255, 255, 255], [0; 4]],
            Relief => [[255, 255, 255, 200], [0, 0, 0, 170]],
            Gradient => [[208, 20, 24, 255], [20, 20, 24, 255]],
            Satin => [[0, 0, 0, 120], [0; 4]],
            LongShadow => [[0, 0, 0, 90], [0; 4]],
            Vignette => [[0, 0, 0, 200], [0; 4]],
            Pattern => [[208, 20, 24, 255], [255, 255, 255, 255]],
            Edges | Sketch | Halftone | Dither | GradientMap => {
                [[20, 20, 24, 255], [255, 255, 255, 255]]
            }
            PhotoFilter => [[236, 138, 0, 255], [0; 4]],
            _ => [[208, 20, 24, 255], [0; 4]],
        };
        Self {
            kind,
            on: true,
            colors,
            v,
            curves: match kind {
                Curves => vec![vec![[0., 0.], [1., 1.]]; 4],
                _ => vec![],
            },
        }
    }
    pub fn valid(&self) -> bool {
        let known = spec(self.kind).params;
        self.v.len() >= known.len()
            && self.v.len() <= 16
            && self.v.iter().all(|v| v.is_finite())
            && (self.v.iter().zip(known)).all(|(v, p)| (p.min..=p.max).contains(v))
            && (self.kind != Curves || self.curves.len() == 4)
            && self.curves.iter().all(|c| {
                (2..=32).contains(&c.len())
                    && c.iter().flatten().all(|v| (0.0..=1.).contains(v))
                    && c.windows(2).all(|p| p[0][0] < p[1][0])
            })
    }
    pub fn scale(&mut self, k: f32) {
        for (v, p) in self.v.iter_mut().zip(spec(self.kind).params) {
            if p.unit == PX {
                *v = (*v * k).clamp(p.min, p.max);
            }
        }
    }
    /// Quanto o efeito alcança em volta de um ponto.
    fn reach(&self) -> i32 {
        let v: Vec<i32> = self.v.iter().map(|v| v.ceil() as i32).collect();
        match self.kind {
            Satin => v[1] + soft(self.v[2]) + 1,
            LongShadow | MotionBlur | Split => v[1] + 2,
            Median | Oil => v[0] + 1,
            HighPass | Sketch => soft(self.v[0]) + 1,
            Bloom => soft(self.v[1]) + 1,
            Emboss => v[1] + 2,
            Edges => 2,
            Halftone => 3 * v[0] + soft(self.v[0]) + 2,
            Dither => v[0] + 1,
            Wave => v[0] + 2,
            Shadow | InnerShadow => v[1] + soft(self.v[2]) + 1,
            Glow | InnerGlow => soft(self.v[0]) + 1,
            Outline => v[0] + 2,
            Relief => soft(self.v[1]) + 2,
            Blur => soft(self.v[0]) + 1,
            Sharpen => soft(self.v[1]) + 1,
            Mosaic => v[0] + 1,
            _ => 0,
        }
    }
}
/// Alcance de um desfoque de raio `r`.
fn soft(r: f32) -> i32 {
    3 * boxes(r) + 1
}
/// Meia largura das três caixas que imitam a curva suave.
fn boxes(r: f32) -> i32 {
    (r * 0.5).round() as i32
}
pub fn margin(list: &[Effect]) -> i32 {
    list.iter().filter(|e| e.on).map(Effect::reach).sum()
}

/// Desfoque em três passadas de caixa, nos dois sentidos. `N` valores por ponto.
pub fn blur<const N: usize>(px: &mut [[f32; N]], w: usize, h: usize, radius: f32) {
    let r = boxes(radius);
    if r < 1 || w == 0 || h == 0 {
        return;
    }
    let mut line = vec![[0.; N]; w.max(h)];
    let mut pass = |px: &mut [[f32; N]], start: usize, step: usize, n: usize| {
        let k = 1. / (2 * r + 1) as f32;
        for _ in 0..3 {
            for i in 0..n {
                line[i] = px[start + i * step];
            }
            // Fora da imagem vale transparente.
            let mut sum = [0.; N];
            for p in line.iter().take((r as usize).min(n)) {
                for c in 0..N {
                    sum[c] += p[c];
                }
            }
            for i in 0..n {
                if let Some(p) = line[..n].get(i + r as usize) {
                    for c in 0..N {
                        sum[c] += p[c];
                    }
                }
                if i > r as usize {
                    let p = line[i - r as usize - 1];
                    for c in 0..N {
                        sum[c] -= p[c];
                    }
                }
                px[start + i * step] = sum.map(|v| (v * k).max(0.));
            }
        }
    };
    for y in 0..h {
        pass(px, y * w, 1, w);
    }
    for x in 0..w {
        pass(px, x, w, h);
    }
}
/// Distância até a forma, em pontos, contada da borda suave dela.
pub fn distance(alpha: &[f32], w: usize, h: usize) -> Vec<f32> {
    const FAR: f32 = 1e12;
    let mut f: Vec<f32> = (alpha.iter())
        .map(|&a| {
            if a <= 0. {
                FAR
            } else {
                (0.5 - a).max(0.).powi(2)
            }
        })
        .collect();
    let most = w.max(h);
    let (mut line, mut at, mut z) = (vec![0.; most], vec![0_usize; most], vec![0_f32; most + 1]);
    let mut pass = |f: &mut [f32], start: usize, step: usize, n: usize| {
        for i in 0..n {
            line[i] = f[start + i * step];
        }
        let mut k = 0;
        at[0] = 0;
        z[0] = f32::NEG_INFINITY;
        z[1] = f32::INFINITY;
        for q in 1..n {
            let cross = |p: usize| {
                ((line[q] + (q * q) as f32) - (line[p] + (p * p) as f32)) / (2 * (q - p)) as f32
            };
            let mut s = cross(at[k]);
            while s <= z[k] && k > 0 {
                k -= 1;
                s = cross(at[k]);
            }
            if s > z[k] {
                k += 1;
            }
            at[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
        }
        k = 0;
        for q in 0..n {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let d = q as f32 - at[k] as f32;
            f[start + q * step] = (d * d + line[at[k]]).min(FAR);
        }
    };
    for x in 0..w {
        pass(&mut f, x, w, h);
    }
    for y in 0..h {
        pass(&mut f, y * w, 1, w);
    }
    f.into_iter().map(f32::sqrt).collect()
}
pub(super) fn color(c: [u8; 4]) -> ([f32; 3], f32) {
    let v = c.map(|v| f32::from(v) / 255.);
    ([v[0], v[1], v[2]], v[3])
}
/// Aplica uma conta de cor em cada ponto, sem mexer na transparência.
pub(super) fn each(buf: &mut Buf, f: impl Fn([f32; 3]) -> [f32; 3]) {
    for p in &mut buf.px {
        let a = p[3];
        if a > 0. {
            let c = f([p[0] / a, p[1] / a, p[2] / a]);
            for i in 0..3 {
                p[i] = c[i].clamp(0., 1.) * a;
            }
        }
    }
}
pub(super) fn grain(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32 * 2. - 1.
}
fn adjust(buf: &mut Buf, e: &Effect, whole: Area) {
    let area = buf.area;
    let (w, h) = (area.w() as usize, area.h() as usize);
    let v = &e.v;
    match e.kind {
        Blur => blur(&mut buf.px, w, h, v[0]),
        Sharpen => {
            let mut smooth = buf.px.clone();
            blur(&mut smooth, w, h, v[1].max(2.));
            let k = v[0] / 100.;
            for (p, s) in buf.px.iter_mut().zip(smooth) {
                for i in 0..3 {
                    p[i] = (p[i] + (p[i] - s[i]) * k).clamp(0., p[3]);
                }
            }
        }
        Light => {
            let (add, k) = (v[0] / 100., (1. + v[1] / 100.).powi(2));
            each(buf, |c| c.map(|c| (c - 0.5) * k + 0.5 + add));
        }
        Hue => {
            let (s, cos) = v[0].to_radians().sin_cos();
            let (k, l) = (1. + v[1] / 100., v[2] / 100.);
            each(buf, move |[r, g, b]| {
                // Gira em torno do cinza e guarda o brilho.
                let y = super::blend::luma([r, g, b]);
                let (i, q) = (
                    0.596 * r - 0.274 * g - 0.322 * b,
                    0.211 * r - 0.523 * g + 0.312 * b,
                );
                let (i, q) = ((i * cos - q * s) * k, (i * s + q * cos) * k);
                [
                    y + 0.956 * i + 0.621 * q,
                    y - 0.272 * i - 0.647 * q,
                    y - 1.106 * i + 1.703 * q,
                ]
                .map(|c| {
                    if l >= 0. {
                        c + (1. - c) * l
                    } else {
                        c * (1. + l)
                    }
                })
            });
        }
        Levels => {
            let (low, high) = (v[0] / 255., (v[2] / 255.).max(v[0] / 255. + 1. / 255.));
            let k = 1. / v[1];
            each(buf, |c| {
                c.map(|c| ((c - low) / (high - low)).clamp(0., 1.).powf(k))
            });
        }
        Gray => {
            let k = v[0] / 100.;
            each(buf, |c| {
                let y = super::blend::luma(c);
                c.map(|c| c + (y - c) * k)
            });
        }
        Invert => each(buf, |c| c.map(|c| 1. - c)),
        Noise => {
            let k = v[0] / 100. * 0.5;
            for (i, p) in buf.px.iter_mut().enumerate() {
                let (x, y) = ((i % w) as i32 + area.x0, (i / w) as i32 + area.y0);
                let n = grain(x, y) * k * p[3];
                let a = p[3];
                for c in &mut p[..3] {
                    *c = (*c + n).clamp(0., a);
                }
            }
        }
        Mosaic => {
            let side = v[0].round().max(1.) as i32;
            for y in area.y0.div_euclid(side)..=(area.y1 - 1).div_euclid(side) {
                for x in area.x0.div_euclid(side)..=(area.x1 - 1).div_euclid(side) {
                    let cell =
                        Area::new(x * side, y * side, (x + 1) * side, (y + 1) * side).cross(area);
                    let mut sum = [0.; 4];
                    let all =
                        || (cell.y0..cell.y1).flat_map(|y| (cell.x0..cell.x1).map(move |x| (x, y)));
                    for (x, y) in all() {
                        let p = buf.px[area.index(x, y)];
                        for c in 0..4 {
                            sum[c] += p[c];
                        }
                    }
                    let mean = sum.map(|v| v / cell.len().max(1) as f32);
                    for (x, y) in all() {
                        buf.px[area.index(x, y)] = mean;
                    }
                }
            }
        }
        _ if class(e.kind) == Class::Tone => tone(buf, e),
        _ => super::filters::apply(buf, e, whole),
    }
}
/// A transparência deslocada, desfocada e reforçada.
fn cast(alpha: &[f32], area: Area, angle: f32, far: f32, size: f32, force: f32) -> Vec<f32> {
    let (w, h) = (area.w(), area.h());
    let (s, c) = angle.to_radians().sin_cos();
    let (dx, dy) = ((c * far).round() as i32, (s * far).round() as i32);
    let mut out: Vec<[f32; 1]> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x - dx, y - dy)))
        .map(|(x, y)| {
            let inside = x >= 0 && y >= 0 && x < w && y < h;
            [if inside {
                alpha[(y * w + x) as usize]
            } else {
                0.
            }]
        })
        .collect();
    blur(&mut out, w as usize, h as usize, size);
    let k = 1. / (1. - force / 100.);
    out.into_iter().map(|[v]| (v * k).min(1.)).collect()
}
/// Pinta uma cor por baixo (`below`) ou por cima do que já existe.
fn lay(px: &mut [[f32; 4]], cover: impl Iterator<Item = f32>, c: [u8; 4], below: bool) {
    let (rgb, a) = color(c);
    for (p, k) in px.iter_mut().zip(cover) {
        let k = k * a;
        if k <= 0. {
            continue;
        }
        let top = [rgb[0] * k, rgb[1] * k, rgb[2] * k, k];
        let rest = 1. - if below { p[3] } else { k };
        for i in 0..4 {
            p[i] = if below {
                p[i] + top[i] * rest
            } else {
                top[i] + p[i] * rest
            };
        }
    }
}
/// Só as contas de cor, que valem ponto a ponto. É o que uma camada de ajuste usa.
pub fn tint(buf: &mut Buf, list: &[Effect]) {
    for e in list.iter().filter(|e| e.on && tones(e.kind)) {
        adjust(buf, e, buf.area);
    }
}
pub fn tones(kind: Kind) -> bool {
    class(kind) == Class::Tone
}
/// Uma curva suave que passa pelos pontos e nunca volta para trás, em 256 passos.
pub fn curve(points: &[[f32; 2]]) -> Vec<f32> {
    let n = points.len();
    let step: Vec<f32> = (points.windows(2))
        .map(|p| (p[1][1] - p[0][1]) / (p[1][0] - p[0][0]).max(1e-6))
        .collect();
    // Inclinações de Fritsch e Carlson: sem ondas entre um ponto e outro.
    let lean: Vec<f32> = (0..n)
        .map(
            |i| match (i.checked_sub(1).and_then(|i| step.get(i)), step.get(i)) {
                (Some(a), Some(b)) if a * b > 0. => 2. * a * b / (a + b),
                (Some(_), Some(_)) => 0.,
                (Some(a), None) | (None, Some(a)) => *a,
                _ => 0.,
            },
        )
        .collect();
    (0..256)
        .map(|i| {
            let x = i as f32 / 255.;
            let k = points.iter().take_while(|p| p[0] <= x).count();
            if k == 0 {
                return points[0][1];
            }
            if k == n {
                return points[n - 1][1];
            }
            let (a, b) = (points[k - 1], points[k]);
            let h = b[0] - a[0];
            let t = (x - a[0]) / h;
            let (t2, t3) = (t * t, t * t * t);
            let y = a[1] * (2. * t3 - 3. * t2 + 1.)
                + lean[k - 1] * h * (t3 - 2. * t2 + t)
                + b[1] * (3. * t2 - 2. * t3)
                + lean[k] * h * (t3 - t2);
            y.clamp(0., 1.)
        })
        .collect()
}
fn read(table: &[f32], v: f32) -> f32 {
    let x = v.clamp(0., 1.) * 255.;
    let i = (x as usize).min(254);
    table[i] + (table[i + 1] - table[i]) * (x - i as f32)
}
/// Cor de matiz `h` em graus, com saturação e luz de 0 a 1.
fn hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let a = s * l.min(1. - l);
    [0., 8., 4.].map(|n| {
        let k = (n + h / 30.) % 12.;
        l - a * (k - 3.).min(9. - k).clamp(-1., 1.)
    })
}
/// As contas de cor, uma por ponto.
fn tone(buf: &mut Buf, e: &Effect) {
    use super::blend::luma;
    let v = &e.v;
    let (one, two) = (color(e.colors[0]), color(e.colors[1]));
    let toward = |c: f32, k: f32| {
        if k >= 0. {
            c + (1. - c) * k
        } else {
            c * (1. + k)
        }
    };
    match e.kind {
        Curves => {
            let t: Vec<Vec<f32>> = e.curves.iter().map(|c| curve(c)).collect();
            if t.len() == 4 {
                each(buf, |c| {
                    std::array::from_fn(|i| read(&t[0], read(&t[i + 1], c[i])))
                });
            }
        }
        Exposure => {
            let (k, add, g) = (2_f32.powf(v[0]), v[1] / 100., 1. / v[2]);
            each(buf, |c| {
                c.map(|c| (c.powf(2.2) * k + add).max(0.).powf(g / 2.2))
            });
        }
        Tones => {
            let (dark, light, mid) = (v[0] / 100., v[1] / 100., v[2] / 100.);
            each(buf, |c| {
                let y = luma(c).clamp(0., 1.);
                let low = (1. - y).powi(3);
                let high = y.powi(3);
                let half = 4. * y * (1. - y);
                let to =
                    y + dark * low * 0.6 * (1. - y) + light * high * 0.6 * y + mid * half * 0.25;
                let k = if y > 0.001 { to / y } else { 1. };
                c.map(|c| c * k + if y <= 0.001 { to } else { 0. })
            });
        }
        Warmth => {
            let (w, g) = (v[0] / 100. * 0.25, v[1] / 100. * 0.2);
            each(buf, |c| {
                let new = [c[0] * (1. + w), c[1] * (1. - g), c[2] * (1. - w)];
                // Muda a cor e guarda o brilho.
                let d = luma(c) - luma(new);
                new.map(|v| v + d)
            });
        }
        Vibrance => {
            let (vib, sat) = (v[0] / 100., v[1] / 100.);
            each(buf, |c| {
                let y = luma(c);
                let high = c[0].max(c[1]).max(c[2]);
                let own = high - c[0].min(c[1]).min(c[2]);
                let k = (1. + sat) * (1. + vib * (1. - own));
                c.map(|c| y + (c - y) * k)
            });
        }
        Balance => each(buf, |c| {
            let y = luma(c).clamp(0., 1.);
            let part = [(1. - y).powi(2), 2. * y * (1. - y) * 1.4, y * y];
            let new: [f32; 3] = std::array::from_fn(|i| {
                c[i] + (0..3).map(|t| v[t * 3 + i] / 100. * part[t]).sum::<f32>() * 0.4
            });
            let d = luma(c) - luma(new);
            new.map(|v| v + d)
        }),
        Mixer => each(buf, |c| {
            std::array::from_fn(|i| (0..3).map(|j| c[j] * v[i * 3 + j] / 100.).sum())
        }),
        Colorize => {
            let l = v[2] / 100.;
            each(buf, |c| {
                hsl(v[0], v[1] / 100., toward(luma(c), l).clamp(0., 1.))
            });
        }
        PhotoFilter => {
            let k = v[0] / 100. * one.1;
            each(buf, |c| {
                let y = luma(c);
                let new: [f32; 3] = std::array::from_fn(|i| c[i] * (1. - k + k * one.0[i]));
                let d = (y - luma(new)) * 0.9;
                new.map(|v| v + d)
            });
        }
        GradientMap => {
            let k = v[0] / 100.;
            each(buf, |c| {
                let y = luma(c).clamp(0., 1.);
                std::array::from_fn(|i| c[i] + (one.0[i] + (two.0[i] - one.0[i]) * y - c[i]) * k)
            });
        }
        Posterize => {
            let n = v[0].round().max(2.);
            each(buf, |c| c.map(|c| (c * n).floor().min(n - 1.) / (n - 1.)));
        }
        Threshold => {
            let k = v[0] / 255.;
            each(buf, |c| [if luma(c) >= k { 1. } else { 0. }; 3]);
        }
        _ => {}
    }
}
/// As contas de cor em uma imagem comum. Devolve a cor de cada ponto, de 0 a 1.
pub fn tune(px: &[u8], area: Area, list: &[Effect]) -> Vec<[f32; 3]> {
    let solid = |p: &[u8; 4]| [0, 1, 2, 3].map(|i| if i < 3 { f32::from(p[i]) / 255. } else { 1. });
    let mut buf = Buf {
        area,
        px: px.as_chunks::<4>().0.iter().map(solid).collect(),
    };
    tint(&mut buf, list);
    buf.px.into_iter().map(|p| [p[0], p[1], p[2]]).collect()
}
/// Desenha os efeitos ligados. `whole` é a área da pintura inteira, para o degradê.
pub fn apply(buf: &mut Buf, list: &[Effect], fill: f32, whole: Area) {
    let live = || list.iter().filter(|e| e.on);
    for e in live().filter(|e| class(e.kind) != Class::Style) {
        adjust(buf, e, whole);
    }
    let area = buf.area;
    let (w, h) = (area.w() as usize, area.h() as usize);
    let alpha: Vec<f32> = buf.px.iter().map(|p| p[3]).collect();
    let styled = live().any(|e| class(e.kind) == Class::Style);
    // Dentro da pintura: a cor muda e a borda continua a mesma.
    let mut inner = std::mem::take(&mut buf.px);
    if fill < 1. {
        for p in &mut inner {
            *p = p.map(|v| v * fill);
        }
    }
    if !styled {
        buf.px = inner;
        return;
    }
    for kind in [
        Paint,
        Gradient,
        Pattern,
        Satin,
        Relief,
        InnerGlow,
        InnerShadow,
    ] {
        for e in live().filter(|e| e.kind == kind) {
            let v = &e.v;
            let inside = |k: Vec<f32>| k.into_iter().zip(&alpha).map(|(k, a)| k * a);
            match kind {
                Paint => lay(&mut inner, alpha.iter().copied(), e.colors[0], false),
                Gradient => {
                    let (s, c) = v[0].to_radians().sin_cos();
                    let (cx, cy) = (
                        (whole.x0 + whole.x1) as f32 / 2.,
                        (whole.y0 + whole.y1) as f32 / 2.,
                    );
                    let half = (whole.w() as f32 * c.abs() + whole.h() as f32 * s.abs()) / 2.;
                    let ends = e.colors.map(color);
                    for (i, p) in inner.iter_mut().enumerate() {
                        let (x, y) = (
                            (i % w) as f32 + area.x0 as f32,
                            (i / w) as f32 + area.y0 as f32,
                        );
                        let along = (x + 0.5 - cx) * c + (y + 0.5 - cy) * s;
                        let t = (along / half.max(0.5) / 2. + 0.5).clamp(0., 1.);
                        let a = ends[0].1 + (ends[1].1 - ends[0].1) * t;
                        let k = a * alpha[i];
                        for (n, v) in p[..3].iter_mut().enumerate() {
                            let c = ends[0].0[n] + (ends[1].0[n] - ends[0].0[n]) * t;
                            *v = c * k + *v * (1. - k);
                        }
                        p[3] = k + p[3] * (1. - k);
                    }
                }
                Pattern => {
                    let ink = super::filters::pattern(e, area);
                    for ((p, ink), a) in inner.iter_mut().zip(ink).zip(&alpha) {
                        let k = ink[3] * a;
                        for i in 0..3 {
                            p[i] = ink[i] * k + p[i] * (1. - k);
                        }
                        p[3] = k + p[3] * (1. - k);
                    }
                }
                Satin => {
                    // Onde a forma e a sombra dela não coincidem, a dobra escurece.
                    let one = cast(&alpha, area, v[0], v[1], v[2], 0.);
                    let two = cast(&alpha, area, v[0] + 180., v[1], v[2], 0.);
                    let k = one
                        .iter()
                        .zip(&two)
                        .map(|(a, b)| 1. - (a - b).abs())
                        .collect();
                    lay(&mut inner, inside(k), e.colors[0], false);
                }
                Relief => {
                    let mut soft: Vec<[f32; 1]> = alpha.iter().map(|&a| [a]).collect();
                    blur(&mut soft, w, h, v[1].max(2.));
                    let (s, c) = v[0].to_radians().sin_cos();
                    let k = v[1].max(2.) * v[2] / 100. * 1.6;
                    let slope: Vec<f32> = (0..w * h)
                        .map(|i| {
                            let (x, y) = (i % w, i / w);
                            let at = |x: usize, y: usize| soft[y.min(h - 1) * w + x.min(w - 1)][0];
                            let gx = at(x + 1, y) - at(x.saturating_sub(1), y);
                            let gy = at(x, y + 1) - at(x, y.saturating_sub(1));
                            // Encosta virada para a luz fica clara.
                            -(gx * c + gy * s) * k
                        })
                        .collect();
                    let part = |sign: f32| slope.iter().map(|v| (v * sign).clamp(0., 1.)).collect();
                    lay(&mut inner, inside(part(1.)), e.colors[0], false);
                    lay(&mut inner, inside(part(-1.)), e.colors[1], false);
                }
                InnerGlow | InnerShadow => {
                    let hole: Vec<f32> = alpha.iter().map(|a| 1. - a).collect();
                    let k = if kind == InnerGlow {
                        cast(&hole, area, 0., 0., v[0], v[1])
                    } else {
                        cast(&hole, area, v[0], v[1], v[2], v[3])
                    };
                    lay(&mut inner, inside(k), e.colors[0], false);
                }
                _ => {}
            }
        }
    }
    // Com a pintura transparente, o que fica atrás não pode aparecer através dela.
    let behind = |k: f32, a: f32| if fill < 1. { k * (1. - a) } else { k };
    for e in live().filter(|e| e.kind == Outline) {
        let inside = e.v[0] * e.v[1] / 100.;
        let outside = e.v[0] - inside;
        if inside > 0. {
            let hole: Vec<f32> = alpha.iter().map(|a| 1. - a).collect();
            let far = distance(&hole, w, h);
            let k = far
                .iter()
                .zip(&alpha)
                .map(|(d, a)| (inside + 0.5 - d).clamp(0., 1.) * a);
            lay(&mut inner, k, e.colors[0], false);
        }
        if outside > 0. {
            let far = distance(&alpha, w, h);
            let k = (far.iter().zip(&alpha))
                .map(|(d, &a)| behind((outside + 0.5 - d).clamp(0., 1.), a));
            lay(&mut inner, k, e.colors[0], true);
        }
    }
    for kind in [Glow, Shadow, LongShadow] {
        for e in live().filter(|e| e.kind == kind) {
            let v = &e.v;
            if kind == LongShadow {
                let k = super::filters::trail(&alpha, area, v);
                let k = k.into_iter().zip(&alpha).map(|(k, &a)| behind(k, a));
                lay(&mut inner, k, e.colors[0], true);
                continue;
            }
            let k = if kind == Glow {
                cast(&alpha, area, 0., 0., v[0], v[1])
            } else {
                cast(&alpha, area, v[0], v[1], v[2], v[3])
            };
            let k = k.into_iter().zip(&alpha).map(|(k, &a)| behind(k, a));
            lay(&mut inner, k, e.colors[0], true);
        }
    }
    buf.px = inner;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_is_exact() {
        let (w, h) = (31, 23);
        let mut a = vec![0.; w * h];
        a[11 * w + 15] = 1.;
        let d = distance(&a, w, h);
        for y in 0..h {
            for x in 0..w {
                let real = (x as f32 - 15.).hypot(y as f32 - 11.);
                assert!((d[y * w + x] - real).abs() < 0.001);
            }
        }
    }
    #[test]
    fn blur_keeps_the_light_and_the_center() {
        let (w, h) = (81, 61);
        let mut px = vec![[0_f32; 1]; w * h];
        px[30 * w + 40] = [100.];
        blur(&mut px, w, h, 10.);
        let sum: f32 = px.iter().map(|p| p[0]).sum();
        assert!((sum - 100.).abs() < 0.1, "{sum}");
        for d in 1..12 {
            assert!((px[30 * w + 40 + d][0] - px[30 * w + 40 - d][0]).abs() < 1e-4);
        }
        // O alcance declarado cobre tudo o que o desfoque espalha.
        let far = soft(10.) as usize;
        assert_eq!(px[30 * w + 40 + far][0], 0.);
    }
    #[test]
    fn every_effect_starts_valid() {
        for s in &SPECS {
            let mut e = Effect::new(s.kind);
            assert!(e.valid(), "{}", s.name);
            e.scale(3.);
            assert!(e.valid());
            e.scale(0.001);
            assert!(e.valid());
        }
    }
}
