// SPDX-License-Identifier: GPL-3.0-or-later
//! A arte na tela, em texturas de um ladrilho. Só o pedaço que mudou é refeito.
use super::pixels::{Area, TILE};
use super::{Art, Layer, compose, effects};
use crate::model::Pt;
use eframe::egui::{self, Color32, Pos2, Rect, TextureHandle, pos2};
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
    time::Instant,
};

/// Projeto aberto e número da prancheta.
pub type Key = (usize, u32);
struct Shown {
    art: Arc<Art>,
    canvas: [i32; 2],
    tiles: HashMap<[i32; 2], TextureHandle>,
    dirty: BTreeSet<[i32; 2]>,
    pass: u64,
}
#[derive(Default)]
pub struct Stage {
    shown: HashMap<Key, Shown>,
}
/// Tudo da camada, menos os pontos.
fn same_look(a: &Layer, b: &Layer) -> bool {
    let mask = |l: &Layer| l.mask.as_ref().map(|m| m.on);
    (
        a.parent, a.group, a.hidden, a.clip, a.opacity, a.fill, a.blend, a.offset, a.adjust,
    ) == (
        b.parent, b.group, b.hidden, b.clip, b.opacity, b.fill, b.blend, b.offset, b.adjust,
    ) && mask(a) == mask(b)
        && a.effects == b.effects
}
/// Quem recebe a pintura desta camada antes da tela: a base em que ela está presa e os grupos.
fn chain<'a>(art: &'a Art, l: &'a Layer) -> Vec<&'a Layer> {
    let mut out = vec![l];
    let mut now = l;
    for _ in 0..art.layers.len() {
        if now.clip {
            let mut base = None;
            for s in art.children(now.parent) {
                if s.id == now.id {
                    break;
                }
                if !s.clip {
                    base = Some(s);
                }
            }
            out.extend(base);
        }
        match art.get(now.parent) {
            Some(up) => {
                out.push(up);
                now = up;
            }
            None => break,
        }
    }
    out
}
/// Área da tela afetada por uma mudança em `area` da camada.
fn spread(art: &Art, l: &Layer, area: Area) -> Area {
    let mut area = area;
    for up in chain(art, l) {
        area = area.grow(effects::margin(&up.effects));
        // O degradê acompanha o tamanho da pintura, então muda por inteiro.
        if up.live_effects().any(|e| e.kind == effects::Kind::Gradient)
            && let Some(all) = art.reach(up.id)
        {
            area = area.union(all);
        }
    }
    area
}
/// O que precisa ser refeito. `None` é a imagem inteira.
pub fn changes(old: &Art, new: &Art) -> Option<Vec<Area>> {
    if old.dpi != new.dpi {
        return None;
    }
    let common = |a: &Art, b: &Art| {
        (a.layers.iter().map(|l| l.id))
            .filter(|&id| b.get(id).is_some())
            .collect::<Vec<_>>()
    };
    if common(old, new) != common(new, old) {
        return None;
    }
    // Um ajuste vale para a folha toda.
    let tuned = |l: &Layer, o: &Art| {
        l.adjust
            && o.get(l.id).is_none_or(|n| {
                !same_look(l, n)
                    || l.mask.as_ref().map(|m| &m.pixels) != n.mask.as_ref().map(|m| &m.pixels)
            })
    };
    if old.layers.iter().any(|l| tuned(l, new)) || new.layers.iter().any(|l| tuned(l, old)) {
        return None;
    }
    let mut out = vec![];
    let mut whole = |art: &Art, l: &Layer| {
        if let Some(a) = art.reach(l.id) {
            out.push(spread(art, l, a));
        }
    };
    for l in &old.layers {
        if new.get(l.id).is_none_or(|n| !same_look(l, n)) {
            whole(old, l);
        }
    }
    for l in &new.layers {
        if old.get(l.id).is_none_or(|o| !same_look(l, o)) {
            whole(new, l);
        }
    }
    for l in &new.layers {
        let Some(o) = old.get(l.id) else {
            continue;
        };
        let mut keys = l.pixels.changed(&o.pixels);
        if let (Some(a), Some(b)) = (&l.mask, &o.mask) {
            keys.extend(a.pixels.changed(&b.pixels));
        }
        for k in keys {
            let a = Area::tile(k).shift(l.offset);
            out.push(spread(new, l, a));
            if o.live_effects().any(|e| e.kind == effects::Kind::Gradient) {
                out.push(spread(old, o, a));
            }
        }
    }
    Some(out)
}
impl Shown {
    fn mark(&mut self, area: Area) {
        let inside = area.cross(Area::new(0, 0, self.canvas[0], self.canvas[1]));
        self.dirty.extend(inside.tiles());
    }
}
impl Stage {
    /// Prepara a arte da prancheta. `view` é a parte à vista, em pontos da imagem.
    /// Se o tempo do quadro acabar, o resto fica para o próximo.
    pub fn sync(&mut self, ctx: &egui::Context, key: Key, art: &Arc<Art>, size: Pt, view: Area) {
        let canvas = art.canvas(size);
        let pass = ctx.cumulative_pass_nr();
        let all = Area::new(0, 0, canvas[0], canvas[1]);
        let s = self.shown.entry(key).or_insert_with(|| Shown {
            art: art.clone(),
            canvas: [0; 2],
            tiles: HashMap::new(),
            dirty: BTreeSet::new(),
            pass,
        });
        s.pass = pass;
        if s.canvas != canvas {
            s.canvas = canvas;
            s.tiles.clear();
            s.mark(all);
        } else if !Arc::ptr_eq(&s.art, art) {
            match changes(&s.art, art) {
                None => s.mark(all),
                Some(areas) => areas.into_iter().for_each(|a| s.mark(a)),
            }
        }
        s.art = art.clone();
        let start = Instant::now();
        let hands = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(8);
        loop {
            let seen: BTreeSet<_> = view.cross(all).tiles().collect();
            let next: Vec<_> = s
                .dirty
                .intersection(&seen)
                .copied()
                .take(hands * 2)
                .collect();
            if next.is_empty() {
                break;
            }
            if start.elapsed().as_millis() > 24 {
                ctx.request_repaint();
                break;
            }
            let done = compose::share(&next, |&k| {
                let area = Area::tile(k).cross(all);
                let px = compose::part(art, area);
                let size = [area.w() as usize, area.h() as usize];
                egui::ColorImage::from_rgba_unmultiplied(size, &px)
            });
            for (k, img) in next.into_iter().zip(done) {
                s.dirty.remove(&k);
                let look = egui::TextureOptions {
                    magnification: egui::TextureFilter::Nearest,
                    minification: egui::TextureFilter::Linear,
                    wrap_mode: egui::TextureWrapMode::ClampToEdge,
                    mipmap_mode: Some(egui::TextureFilter::Linear),
                };
                match s.tiles.get_mut(&k) {
                    Some(t) if t.size() == img.size => t.set(img, look),
                    _ => {
                        s.tiles.insert(k, ctx.load_texture("arte", img, look));
                    }
                }
            }
        }
    }
    /// Desenha com `k` pontos de tela por ponto de imagem, a partir de `origin`.
    pub fn paint(&self, p: &egui::Painter, key: Key, place: impl Fn([f32; 2]) -> Pos2) {
        let Some(s) = self.shown.get(&key) else {
            return;
        };
        for (&k, t) in &s.tiles {
            let a = Area::tile(k).cross(Area::new(0, 0, s.canvas[0], s.canvas[1]));
            let corners = [
                ([a.x0, a.y0], pos2(0., 0.)),
                ([a.x1, a.y0], pos2(1., 0.)),
                ([a.x1, a.y1], pos2(1., 1.)),
                ([a.x0, a.y1], pos2(0., 1.)),
            ]
            .map(|(at, uv)| (place(at.map(|v| v as f32)), uv));
            let r = Rect::from_points(&corners.map(|c| c.0));
            if !r.intersects(p.clip_rect()) {
                continue;
            }
            let mut mesh = egui::Mesh::with_texture(t.id());
            for (pos, uv) in corners {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos,
                    uv,
                    color: Color32::WHITE,
                });
            }
            mesh.indices = vec![0, 1, 2, 0, 2, 3];
            p.add(mesh);
        }
    }
    /// Solta as pranchetas que não aparecem há um tempo.
    pub fn sweep(&mut self, pass: u64) {
        self.shown.retain(|_, s| pass.saturating_sub(s.pass) < 120);
    }
}
const _: () = assert!(TILE == 256);

#[cfg(test)]
mod tests {
    use super::super::brush::{Act, Brush, Stroke};
    use super::super::effects::{Effect, Kind};
    use super::super::tests::square;
    use super::*;

    /// O que não foi marcado como mudado tem de estar igual na imagem nova.
    #[test]
    fn only_what_changed_is_redrawn() {
        let mut art = Art::new(100);
        let a = square(
            &mut art,
            "A",
            Area::new(20, 20, 300, 300),
            [200, 90, 40, 255],
        );
        let b = square(
            &mut art,
            "B",
            Area::new(600, 500, 900, 700),
            [40, 90, 200, 200],
        );
        let g = art.group(&[a, b]).unwrap();
        art.get_mut(g)
            .unwrap()
            .effects
            .push(Effect::new(Kind::Shadow));
        let all = Area::new(0, 0, 1000, 800);
        type Change = Box<dyn Fn(&mut Art)>;
        let list: Vec<(&str, Change)> = vec![
            ("nada", Box::new(|_| {})),
            (
                "opacidade",
                Box::new(move |x| x.get_mut(b).unwrap().opacity = 40),
            ),
            ("mover", Box::new(move |x| x.shift(a, [30, 5]))),
            (
                "sumir",
                Box::new(move |x| x.get_mut(g).unwrap().hidden = true),
            ),
            ("excluir", Box::new(move |x| x.remove(b))),
            ("ordem", Box::new(move |x| assert!(x.nudge(a, true)))),
            (
                "degradê",
                Box::new(move |x| {
                    x.get_mut(a)
                        .unwrap()
                        .effects
                        .push(Effect::new(Kind::Gradient))
                }),
            ),
            (
                "pintar",
                Box::new(move |x| {
                    let l = x.get_mut(a).unwrap();
                    let (base, act) = (l.pixels.clone(), Act::Paint([0, 0, 0, 255]));
                    let mut s = Stroke::new(act, Brush::default(), &base, [0; 2], None, false);
                    s.to(&mut l.pixels, [500., 100.], 1., true);
                }),
            ),
        ];
        for (name, change) in list {
            let mut new = art.clone();
            change(&mut new);
            let marked: Vec<_> = match changes(&art, &new) {
                None => vec![all],
                Some(v) => v,
            };
            assert_eq!(marked.is_empty(), name == "nada", "{name}");
            let (x, y) = (compose::render(&art, all), compose::render(&new, all));
            for (i, (p, q)) in x
                .as_chunks::<4>()
                .0
                .iter()
                .zip(y.as_chunks::<4>().0)
                .enumerate()
            {
                let (px, py) = ((i % 1000) as i32, (i / 1000) as i32);
                assert!(
                    p == q || marked.iter().any(|m| m.has(px, py)),
                    "{name}: {px},{py} mudou sem aviso"
                );
            }
        }
    }
}
