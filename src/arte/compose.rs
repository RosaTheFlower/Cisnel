// SPDX-License-Identifier: GPL-3.0-or-later
//! Junta camadas, grupos, máscaras e efeitos em uma imagem.
use super::pixels::{Area, TILE};
use super::{Art, Layer, blend, blend::Blend, effects};

/// Pedaço da imagem, com a cor já multiplicada pela transparência.
pub struct Buf {
    pub area: Area,
    pub px: Vec<[f32; 4]>,
}
impl Buf {
    fn blank(area: Area) -> Self {
        Self {
            area,
            px: vec![[0.; 4]; area.len()],
        }
    }
    fn crop(self, area: Area) -> Self {
        if self.area == area {
            return self;
        }
        let w = area.w() as usize;
        let mut px = Vec::with_capacity(area.len());
        for y in area.y0..area.y1 {
            let i = self.area.index(area.x0, y);
            px.extend_from_slice(&self.px[i..i + w]);
        }
        Self { area, px }
    }
    fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            let a = p[3];
            if a <= 0.001 {
                out.extend([0; 4]);
                continue;
            }
            let k = 255. / a;
            for c in &p[..3] {
                out.push((c * k + 0.5).min(255.) as u8);
            }
            out.push((a * 255. + 0.5).min(255.) as u8);
        }
        out
    }
}
/// Os filhos de um grupo, cada um com as camadas presas a ele.
pub(super) fn rows(art: &Art, parent: u32) -> Vec<(&Layer, Vec<&Layer>)> {
    let mut out: Vec<(&Layer, Vec<&Layer>)> = vec![];
    for l in art.children(parent) {
        match out.last_mut() {
            Some((_, clips)) if l.clip => clips.push(l),
            _ => out.push((l, vec![])),
        }
    }
    out
}
fn stack(art: &Art, parent: u32, out: &mut Buf) {
    for (l, clips) in rows(art, parent) {
        // Quem está preso some junto com a base.
        if l.hidden || l.opacity == 0 {
            continue;
        }
        if l.adjust {
            retouch(l, out);
            continue;
        }
        let through = l.group
            && l.blend == Blend::Through
            && clips.is_empty()
            && l.live_effects().next().is_none();
        let masked = l.mask.as_ref().is_some_and(|m| m.on);
        if through && l.opacity == 100 && l.fill == 100 && !masked {
            stack(art, l.id, out);
        } else if through {
            // O grupo age sobre o que está embaixo, e a opacidade dele diz quanto disso vale.
            let mut new = Buf {
                area: out.area,
                px: out.px.clone(),
            };
            stack(art, l.id, &mut new);
            let k = f32::from(l.opacity) * f32::from(l.fill) / 10_000.;
            for ((p, n), m) in out.px.iter_mut().zip(new.px).zip(cover(l, out.area)) {
                for i in 0..4 {
                    p[i] += (n[i] - p[i]) * k * m;
                }
            }
        } else if let Some(top) = node(art, l, &clips, out.area) {
            blend::over(
                l.blend,
                &mut out.px,
                &top.px,
                f32::from(l.opacity) / 100.,
                false,
            );
        }
    }
}
fn content(art: &Art, l: &Layer, area: Area) -> Buf {
    let mut buf = Buf::blank(area);
    if l.group {
        stack(art, l.id, &mut buf);
    } else {
        l.pixels
            .rows(area.shift(l.offset.map(|v| -v)), |x, y, row| {
                let i = area.index(x + l.offset[0], y + l.offset[1]);
                for (d, p) in buf.px[i..].iter_mut().zip(row.as_chunks::<4>().0) {
                    let a = f32::from(p[3]) / 255.;
                    let k = a / 255.;
                    *d = [
                        f32::from(p[0]) * k,
                        f32::from(p[1]) * k,
                        f32::from(p[2]) * k,
                        a,
                    ];
                }
            });
    }
    if l.mask.as_ref().is_some_and(|m| m.on) {
        for (p, k) in buf.px.iter_mut().zip(cover(l, area)) {
            *p = p.map(|v| v * k);
        }
    }
    buf
}
/// Quanto da camada aparece em cada ponto, segundo a máscara dela.
pub(super) fn cover(l: &Layer, area: Area) -> Vec<f32> {
    let Some(m) = l.mask.as_ref().filter(|m| m.on) else {
        return vec![1.; area.len()];
    };
    let mut cover = vec![0.; area.len()];
    m.pixels
        .rows(area.shift(l.offset.map(|v| -v)), |x, y, row| {
            let i = area.index(x + l.offset[0], y + l.offset[1]);
            for (d, p) in cover[i..].iter_mut().zip(row.as_chunks::<4>().0) {
                *d = f32::from(p[3]) / 255.;
            }
        });
    cover
}
/// Camada de ajuste: muda a cor do que já está pronto embaixo dela.
fn retouch(l: &Layer, buf: &mut Buf) {
    let mut new = Buf {
        area: buf.area,
        px: buf.px.clone(),
    };
    effects::tint(&mut new, &l.effects);
    if l.blend != Blend::Normal {
        let mut both = buf.px.clone();
        blend::over(l.blend, &mut both, &new.px, 1., true);
        new.px = both;
    }
    let k = f32::from(l.opacity) / 100.;
    for ((p, n), m) in buf.px.iter_mut().zip(new.px).zip(cover(l, new.area)) {
        for i in 0..3 {
            p[i] += (n[i] - p[i]) * k * m;
        }
    }
}
/// Uma camada com máscara, camadas presas e efeitos, sem a opacidade dela.
fn node(art: &Art, l: &Layer, clips: &[&Layer], area: Area) -> Option<Buf> {
    // Longe da pintura não há o que calcular.
    let reach = art.reach(l.id)?;
    if reach.cross(area).is_empty() {
        return None;
    }
    let big = area.grow(effects::margin(&l.effects));
    let mut buf = content(art, l, big);
    for c in clips.iter().filter(|c| !c.hidden) {
        if c.adjust {
            retouch(c, &mut buf);
            continue;
        }
        if let Some(top) = node(art, c, &[], big) {
            blend::over(
                c.blend,
                &mut buf.px,
                &top.px,
                f32::from(c.opacity) / 100.,
                true,
            );
        }
    }
    let fill = f32::from(l.fill) / 100.;
    if fill < 1. || l.live_effects().next().is_some() {
        let whole = art.extent(l.id).unwrap_or(area);
        effects::apply(&mut buf, &l.effects, fill, whole);
    }
    Some(buf.crop(area))
}
/// Um pedaço pronto, em RGBA comum.
pub fn part(art: &Art, area: Area) -> Vec<u8> {
    let mut out = Buf::blank(area);
    stack(art, 0, &mut out);
    out.bytes()
}
/// Reparte o trabalho entre os processadores e devolve os resultados na ordem.
pub fn share<T: Sync, R: Send>(jobs: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(jobs.len());
    if n < 2 {
        return jobs.iter().map(work).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..n)
            .map(|_| {
                s.spawn(|| {
                    let mut own = vec![];
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(job) = jobs.get(i) else {
                            return own;
                        };
                        own.push((i, work(job)));
                    }
                })
            })
            .collect();
        hands
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}
/// A área inteira, em faixas.
pub fn render(art: &Art, area: Area) -> Vec<u8> {
    let bands: Vec<_> = (area.y0..area.y1)
        .step_by(TILE as usize)
        .map(|y| Area::new(area.x0, y, area.x1, (y + TILE).min(area.y1)))
        .collect();
    share(&bands, |&a| part(art, a)).concat()
}

#[cfg(test)]
mod tests {
    use super::super::effects::{Effect, Kind, SPECS};
    use super::super::tests::square;
    use super::super::{Mask, pixels::Pixels};
    use super::*;

    fn dot(art: &Art, x: i32, y: i32) -> [u8; 4] {
        part(art, Area::new(x, y, x + 1, y + 1)).try_into().unwrap()
    }
    #[test]
    fn opacity_masks_clips_and_groups_combine() {
        let mut art = Art::new(100);
        let low = square(&mut art, "Baixo", Area::new(0, 0, 20, 20), [255, 0, 0, 255]);
        let top = square(&mut art, "Cima", Area::new(10, 0, 40, 20), [0, 0, 255, 255]);
        assert_eq!(dot(&art, 15, 5), [0, 0, 255, 255]);
        art.get_mut(top).unwrap().opacity = 50;
        assert_eq!(dot(&art, 15, 5), [128, 0, 128, 255]);
        assert_eq!(dot(&art, 30, 5), [0, 0, 255, 128]);
        art.get_mut(top).unwrap().clip = true;
        assert_eq!(dot(&art, 30, 5), [0; 4]);
        assert_eq!(dot(&art, 15, 5), [128, 0, 128, 255]);
        art.get_mut(top).unwrap().clip = false;
        let mut pixels = Pixels::default();
        pixels.fill(Area::new(0, 0, 40, 10), [0, 0, 0, 255]);
        art.get_mut(top).unwrap().mask = Some(Mask { pixels, on: true });
        assert_eq!(dot(&art, 30, 15), [0; 4]);
        assert_eq!(dot(&art, 30, 5), [0, 0, 255, 128]);
        let g = art.group(&[low, top]).unwrap();
        assert_eq!(dot(&art, 15, 5), [128, 0, 128, 255]);
        // O grupo fecha as camadas antes de aplicar a própria opacidade.
        art.get_mut(g).unwrap().opacity = 50;
        assert_eq!(dot(&art, 15, 5), [128, 0, 128, 128]);
        art.get_mut(g).unwrap().hidden = true;
        assert_eq!(dot(&art, 15, 5), [0; 4]);
    }
    /// O ladrilho calculado sozinho tem de ser igual ao pedaço da imagem inteira.
    #[test]
    fn effects_have_no_seams() {
        for s in &SPECS {
            // Sem ajuste nenhum, estes não mudam nada.
            let mut art = Art::new(100);
            let id = square(
                &mut art,
                "A",
                Area::new(40, 40, 150, 130),
                [220, 120, 40, 255],
            );
            art.get_mut(id)
                .unwrap()
                .pixels
                .fill(Area::new(70, 60, 90, 110), [20, 160, 200, 120]);
            // Um risco fino e uns pontos, para os filtros que procuram detalhes.
            for i in 0..12 {
                let at = Area::new(100 + i * 3, 60 + i * 5, 102 + i * 3, 61 + i * 5);
                (art.get_mut(id).unwrap().pixels).fill(at, [250, 250, 10 * i as u8, 255]);
            }
            let mut e = Effect::new(s.kind);
            if s.kind == Kind::Light {
                e.v[0] = 20.;
            }
            if s.kind == Kind::Hue {
                e.v[0] = 90.;
            }
            match s.kind {
                Kind::Levels => e.v = vec![30., 1.5, 220.],
                Kind::Curves => e.curves[0] = vec![[0., 0.2], [0.5, 0.3], [1., 0.9]],
                Kind::Exposure | Kind::Warmth | Kind::Tones | Kind::Balance => e.v[0] = 1.,
                Kind::Mixer => e.v[1] = 60.,
                _ => {}
            }
            if matches!(s.kind, Kind::Warmth | Kind::Tones | Kind::Balance) {
                e.v[0] = 90.;
            }
            art.get_mut(id).unwrap().effects.push(e);
            let all = Area::new(0, 0, 200, 180);
            let whole = part(&art, all);
            let plain = {
                let mut a = art.clone();
                a.layers.iter_mut().for_each(|l| l.effects.clear());
                part(&a, all)
            };
            assert!(whole != plain, "{} não fez nada", s.name);
            for piece in [
                Area::new(30, 30, 95, 77),
                Area::new(95, 77, 200, 180),
                Area::new(0, 100, 60, 180),
            ] {
                let own = part(&art, piece);
                for y in piece.y0..piece.y1 {
                    for x in piece.x0..piece.x1 {
                        let (i, j) = (all.index(x, y) * 4, piece.index(x, y) * 4);
                        let (a, b) = (&whole[i..i + 4], &own[j..j + 4]);
                        // A cor de um ponto quase invisível não conta.
                        let close = a[3].abs_diff(b[3]) <= 1
                            && (a[3] < 8 || (0..3).all(|k| a[k].abs_diff(b[k]) <= 2));
                        assert!(close, "{} em {x},{y}: {a:?} {b:?}", s.name);
                    }
                }
            }
        }
    }
    #[test]
    fn shadow_and_outline_land_where_expected() {
        let mut art = Art::new(100);
        let id = square(
            &mut art,
            "A",
            Area::new(20, 20, 60, 60),
            [255, 255, 255, 255],
        );
        let mut shadow = Effect::new(Kind::Shadow);
        shadow.v = vec![0., 20., 0., 0.];
        shadow.colors[0] = [0, 0, 0, 255];
        let mut line = Effect::new(Kind::Outline);
        line.v = vec![5., 0.];
        line.colors[0] = [255, 0, 0, 255];
        art.get_mut(id).unwrap().effects = vec![shadow, line];
        assert_eq!(dot(&art, 40, 40), [255; 4]);
        assert_eq!(dot(&art, 62, 40), [255, 0, 0, 255]);
        assert_eq!(dot(&art, 72, 40), [0, 0, 0, 255]);
        assert_eq!(dot(&art, 82, 40), [0; 4]);
        // Sem a pintura, ficam só os efeitos.
        art.get_mut(id).unwrap().fill = 0;
        assert_eq!(dot(&art, 17, 40), [255, 0, 0, 255]);
        assert_eq!(dot(&art, 25, 40), [0; 4]);
    }
}
