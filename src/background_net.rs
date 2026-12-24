// SPDX-License-Identifier: GPL-3.0-or-later
//! Rede neural do Remover fundo: diz onde está a figura principal da foto.
//!
//! Usa a U²-Net (Qin e outros, licença Apache-2.0) com pesos de 8 bits guardados no
//! próprio executável. Nada sai do computador. A resposta é um mapa pequeno, de
//! 320 × 320; a divisa fina e a transparência saem de `background_mask.rs` e
//! `background_matte.rs`. Créditos em `CREDITOS.md`.
use super::mask::Watch;
use image::RgbaImage;
use rten::{Model, ModelOptions, NodeId, Value, ValueOrView, op_registry};
use rten_tensor::{NdTensor, prelude::*};

static WEIGHTS: &[u8] = include_bytes!("../modelos/u2net-8bits.onnx");
/// A rede faz parte deste executável.
pub const READY: bool = true;
/// Lado da imagem que a rede recebe e do mapa que ela devolve.
const SIDE: usize = 320;
/// Blocos da rede. O cancelamento é conferido entre um e outro.
const STAGES: usize = 11;

/// Chance de cada parte da foto ser a figura principal.
#[derive(Clone, Debug, PartialEq)]
pub struct Prior {
    /// Parte da foto que a rede viu: esquerda, topo, direita e base, em pixels.
    frame: [f32; 4],
    map: Vec<f32>,
}
impl Prior {
    /// Mapa ampliado para `w` × `h`. Fora do trecho visto a chance é zero.
    pub fn at(&self, photo: (u32, u32), w: usize, h: usize) -> Vec<f32> {
        let [x0, y0, x1, y1] = self.frame;
        let (kx, ky) = (photo.0 as f32 / w as f32, photo.1 as f32 / h as f32);
        let place = |v: f32| {
            let v = (v * SIDE as f32 - 0.5).clamp(0., (SIDE - 1) as f32);
            (v as usize, (v as usize + 1).min(SIDE - 1), v.fract())
        };
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            let v = ((y as f32 + 0.5) * ky - y0) / (y1 - y0);
            for x in 0..w {
                let u = ((x as f32 + 0.5) * kx - x0) / (x1 - x0);
                if !(0. ..=1.).contains(&u) || !(0. ..=1.).contains(&v) {
                    out.push(0.);
                    continue;
                }
                let ((ax, bx, fx), (ay, by, fy)) = (place(u), place(v));
                let get = |x: usize, y: usize| self.map[y * SIDE + x];
                let top = get(ax, ay) * (1. - fx) + get(bx, ay) * fx;
                let low = get(ax, by) * (1. - fx) + get(bx, by) * fx;
                out.push(top * (1. - fy) + low * fy);
            }
        }
        out
    }
    fn mass(&self) -> f32 {
        let [x0, y0, x1, y1] = self.frame;
        self.map.iter().sum::<f32>() / self.map.len() as f32 * (x1 - x0) * (y1 - y0)
    }
    /// Retângulo em volta da figura, com folga, em pixels da foto.
    fn bounds(&self, (w, h): (u32, u32)) -> Option<[f32; 4]> {
        let [x0, y0, x1, y1] = self.frame;
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for (i, v) in self.map.iter().enumerate() {
            if *v > 0.4 {
                let p = [(i % SIDE) as f32, (i / SIDE) as f32];
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k] + 1.);
                }
            }
        }
        if lo[0] > hi[0] {
            return None;
        }
        let step = [(x1 - x0) / SIDE as f32, (y1 - y0) / SIDE as f32];
        let pad: [f32; 2] = std::array::from_fn(|k| (hi[k] - lo[k]) * 0.12 + 4.);
        Some([
            (x0 + (lo[0] - pad[0]) * step[0]).max(x0).floor(),
            (y0 + (lo[1] - pad[1]) * step[1]).max(y0).floor(),
            (x0 + (hi[0] + pad[0]) * step[0]).min(x1.min(w as f32)),
            (y0 + (hi[1] + pad[1]) * step[1]).min(y1.min(h as f32)),
        ])
    }
}

/// Procura a figura principal, só dentro de `area` quando ela existe.
///
/// `None` quer dizer cancelado. `Some(None)`, que a rede não achou uma figura clara.
pub fn find(photo: &RgbaImage, area: Option<[f32; 4]>, watch: &Watch) -> Option<Option<Prior>> {
    let (w, h) = photo.dimensions();
    let whole = area.unwrap_or([0., 0., w as f32, h as f32]);
    let Ok(model) = open() else {
        return Some(None);
    };
    watch.step(0.06)?;
    let Some(first) = look(&model, photo, whole, watch, [0.06, 0.52])? else {
        return Some(None);
    };
    let size = |r: [f32; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    let mut best = first;
    // Figura pequena: olha de novo, mais de perto. O mapa fica bem mais nítido.
    if let Some(near) = best.bounds((w, h))
        && size(near) < size(whole) * 0.55
        && size(near) > 64.
        && let Some(second) = look(&model, photo, near, watch, [0.52, 1.])?
        && second.mass() > best.mass() * 0.5
    {
        best = second;
    }
    watch.step(1.)?;
    let clear = best.map.iter().copied().fold(0., f32::max) > 0.5
        && best.mass() > size([0., 0., w as f32, h as f32]) * 0.001;
    Some(clear.then_some(best))
}

fn open() -> Result<Model, rten::LoadError> {
    ModelOptions::with_ops(op_registry!(
        Add,
        Concat,
        Conv,
        DequantizeLinear,
        MaxPool,
        Relu,
        Resize,
        Sigmoid
    ))
    .load_static_slice(WEIGHTS)
}

/// Uma passada da rede no trecho `frame`. `None` de fora quer dizer cancelado.
fn look(
    model: &Model,
    photo: &RgbaImage,
    frame: [f32; 4],
    watch: &Watch,
    [from, to]: [f32; 2],
) -> Option<Option<Prior>> {
    let input = prepare(photo, frame);
    let node = |name: &str| model.node_id(name).ok();
    let mut known: Vec<(NodeId, Value)> = vec![(node("foto")?, input.into())];
    for stage in 1..=STAGES + 1 {
        let goal = if stage > STAGES {
            node("mapa")?
        } else {
            node(&format!("etapa{stage}"))?
        };
        let inputs = known
            .iter()
            .map(|(id, value)| (*id, ValueOrView::from(value)))
            .collect();
        let Ok([value]) = model.run_n(inputs, [goal], None) else {
            return Some(None);
        };
        if stage == 1 {
            // A foto só entra no primeiro bloco.
            known.clear();
        }
        known.push((goal, value));
        watch.step(from + (to - from) * stage as f32 / (STAGES + 1) as f32)?;
    }
    let (_, value) = known.pop()?;
    let Ok(map) = NdTensor::<f32, 4>::try_from(value) else {
        return Some(None);
    };
    let map: Vec<f32> = map.iter().map(|v| v.clamp(0., 1.)).collect();
    Some((map.len() == SIDE * SIDE).then_some(Prior { frame, map }))
}

/// Trecho da foto em 320 × 320, com as cores na escala usada no treino da rede.
fn prepare(photo: &RgbaImage, frame: [f32; 4]) -> NdTensor<f32, 4> {
    let [x0, y0, x1, y1] = frame.map(|v| v.max(0.) as u32);
    let (w, h) = ((x1 - x0).max(1), (y1 - y0).max(1));
    let part = image::imageops::crop_imm(photo, x0, y0, w, h);
    let side = SIDE as u32;
    // Reduz em duas etapas: a primeira é rápida mesmo com fotos enormes.
    let half = (w.min(side * 3), h.min(side * 3));
    let small = if half == (w, h) {
        part.to_image()
    } else {
        image::imageops::thumbnail(&*part, half.0, half.1)
    };
    let small = image::imageops::resize(&small, side, side, image::imageops::Lanczos3);
    // O que já é transparente entra como branco.
    let color = |p: &image::Rgba<u8>, c: usize| {
        let a = f32::from(p[3]) / 255.;
        f32::from(p[c]) / 255. * a + 1. - a
    };
    let top = small
        .pixels()
        .flat_map(|p| [color(p, 0), color(p, 1), color(p, 2)])
        .fold(0.01, f32::max);
    let mut data = Vec::with_capacity(3 * SIDE * SIDE);
    for c in 0..3 {
        let (mean, spread) = ([0.485, 0.456, 0.406][c], [0.229, 0.224, 0.225][c]);
        data.extend(small.pixels().map(|p| (color(p, c) / top - mean) / spread));
    }
    NdTensor::from_data([1, 3, SIDE, SIDE], data)
}
