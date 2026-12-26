// SPDX-License-Identifier: GPL-3.0-or-later
//! O que um PSD guarda em volta da pintura: efeitos, ajustes de cor, preenchimentos e máscara
//! vetorial, pelo documento público do formato. O que tem par aqui continua editável. O resto
//! entra na lista de `missed`, para o aviso ao abrir.
use super::effects::{Effect, Kind, spec};
use super::fill::{Way, along, ramp};
use super::layered::Reader;
use super::pixels::{Area, Pixels};
use anyhow::{Context, Result, bail, ensure};

#[derive(Default)]
pub(super) struct Extra {
    pub effects: Vec<Effect>,
    /// Camada de ajuste.
    pub adjust: Option<Effect>,
    /// Preenchimento no lugar da pintura.
    pub fill: Option<Fill>,
    /// Traço de uma forma, e se ela é só o traço.
    pub stroke: Option<Effect>,
    pub hollow: bool,
    /// Pedaços da máscara vetorial, com a operação de cada um.
    pub vector: Option<Vector>,
    pub missed: Vec<&'static str>,
}
pub(super) enum Fill {
    Solid([u8; 4]),
    Ramp(Ramp),
}
/// Degradê de um preenchimento, com todas as paradas.
pub(super) struct Ramp {
    stops: Vec<(f32, [u8; 4])>,
    way: Way,
    angle: f64,
    scale: f64,
    shift: [f64; 2],
}
impl Fill {
    /// Pinta a folha. `area` é onde o preenchimento aparece, que dá o tamanho do degradê.
    pub fn draw(&self, page: Area, area: Area) -> Pixels {
        let mut out = Pixels::default();
        match self {
            Self::Solid(c) => out.fill(page, *c),
            Self::Ramp(r) => {
                let (w, h) = (f64::from(area.w()), f64::from(area.h()));
                let (sin, cos) = r.angle.to_radians().sin_cos();
                let half = (w * cos.abs() + h * sin.abs()) / 2. * r.scale;
                let mid = [
                    f64::from(area.x0) + w * (0.5 + r.shift[0]),
                    f64::from(area.y0) + h * (0.5 + r.shift[1]),
                ];
                let end = |k: f64| [mid[0] + cos * half * k, mid[1] + sin * half * k];
                let start = if r.way == Way::Straight {
                    end(-1.)
                } else {
                    mid
                };
                let (a, b) = (start.map(|v| v as f32), end(1.).map(|v| v as f32));
                out.edit(page, |x, y, row| {
                    for (i, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        *p = ramp(&r.stops, along(a, b, r.way, x + i as i32, y));
                    }
                });
            }
        }
        out
    }
}
fn stops<'a>(g: &'a Item, key: &str) -> &'a [Item] {
    match g.get(key) {
        Some(Item::List(l)) => l,
        _ => &[],
    }
}
fn ramp_of(d: &Item) -> Option<Ramp> {
    let g = d.get("Grad")?;
    let at = |s: &Item| s.number("Lctn").map(|v| (v / 4096.).clamp(0., 1.) as f32);
    let colors: Vec<(f32, [u8; 4])> = (stops(g, "Clrs").iter())
        .filter_map(|s| Some((at(s)?, s.color("Clr", 100.)?)))
        .collect();
    let clear: Vec<(f32, [u8; 4])> = (stops(g, "Trns").iter())
        .filter_map(|s| {
            let v = (s.number("Opct")? * 2.55).round().clamp(0., 255.) as u8;
            Some((at(s)?, [0, 0, 0, v]))
        })
        .collect();
    if colors.is_empty() {
        return None;
    }
    // As duas listas têm lugares próprios: a junção para em todos eles.
    let mut places: Vec<f32> = colors.iter().chain(&clear).map(|s| s.0).collect();
    places.sort_by(f32::total_cmp);
    places.dedup();
    let mut stops: Vec<(f32, [u8; 4])> = (places.into_iter())
        .map(|t| {
            let mut c = solid(&colors, t);
            if !clear.is_empty() {
                c[3] = solid(&clear, t)[3];
            }
            (t, c)
        })
        .collect();
    if d.on("Rvrs") {
        stops.reverse();
        stops.iter_mut().for_each(|s| s.0 = 1. - s.0);
    }
    let shift = |k| {
        let v = d.get("Ofst").and_then(|o| o.number(k)).unwrap_or(0.);
        v / 100.
    };
    Some(Ramp {
        stops,
        way: match d.word("Type").trim_end() {
            "Rdl" => Way::Round,
            "Angl" => Way::Turn,
            "Rflc" => Way::Mirror,
            "Dmnd" => Way::Diamond,
            _ => Way::Straight,
        },
        angle: light(d.number("Angl").unwrap_or(90.)),
        scale: d.number("Scl").unwrap_or(100.).clamp(1., 1000.) / 100.,
        shift: [shift("Hrzn"), shift("Vrtc")],
    })
}
/// Cor em `t`, sem deixar a transparência de uma parada sumir com a cor dela.
fn solid(list: &[(f32, [u8; 4])], t: f32) -> [u8; 4] {
    let i = list.partition_point(|s| s.0 <= t);
    match (i.checked_sub(1).and_then(|i| list.get(i)), list.get(i)) {
        (Some(a), Some(b)) => {
            let k = (t - a.0) / (b.0 - a.0).max(1e-6);
            std::array::from_fn(|i| {
                let (a, b) = (f32::from(a.1[i]), f32::from(b.1[i]));
                (a + (b - a) * k).round() as u8
            })
        }
        (Some(a), None) | (None, Some(a)) => a.1,
        _ => [0; 4],
    }
}
/// Contornos em frações da folha: âncora com as duas alças, na ordem do arquivo.
/// Um contorno: operação, se é fechado e os nós.
type Part = (i16, bool, Vec<[[f64; 2]; 3]>);
pub(super) struct Vector {
    invert: bool,
    parts: Vec<Part>,
}
/// Valor de um descritor do PSD.
enum Item {
    Map(Vec<(String, Item)>),
    List(Vec<Item>),
    Number(f64),
    Word(String),
    Bool(bool),
    Other,
}
impl Item {
    fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Map(m) => m.iter().find(|(k, _)| k.trim_end() == key).map(|(_, v)| v),
            _ => None,
        }
    }
    fn number(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            Self::Number(v) if v.is_finite() => Some(*v),
            _ => None,
        }
    }
    fn on(&self, key: &str) -> bool {
        matches!(self.get(key), Some(Self::Bool(true)))
    }
    fn word(&self, key: &str) -> &str {
        match self.get(key) {
            Some(Self::Word(w)) => w,
            _ => "",
        }
    }
    /// Cor com a opacidade do efeito, em centésimos.
    fn color(&self, key: &str, opacity: f64) -> Option<[u8; 4]> {
        let c = self.get(key)?;
        let v = |k| c.number(k).map(|v| v.round().clamp(0., 255.) as u8);
        let gray = || {
            let k = c.number("Gry")?;
            Some([(255. - k * 2.55).round().clamp(0., 255.) as u8; 3])
        };
        let [r, g, b] = match (v("Rd"), v("Grn"), v("Bl")) {
            (Some(r), Some(g), Some(b)) => [r, g, b],
            _ => gray()?,
        };
        Some([r, g, b, (opacity * 2.55).round().clamp(0., 255.) as u8])
    }
}
fn text(r: &mut Reader) -> Result<String> {
    let n = r.u32()? as usize;
    ensure!(n * 2 <= r.left(), "Texto do PSD cortado");
    let v: Vec<u16> = (0..n).map(|_| r.u16()).collect::<Result<_>>()?;
    Ok(String::from_utf16_lossy(&v))
}
fn key(r: &mut Reader) -> Result<String> {
    let n = match r.u32()? as usize {
        0 => 4,
        n => n,
    };
    Ok(String::from_utf8_lossy(r.take(n)?).into_owned())
}
fn map(r: &mut Reader, depth: usize) -> Result<Item> {
    text(r)?;
    key(r)?;
    let n = r.u32()? as usize;
    let mut out = vec![];
    for _ in 0..n {
        let name = key(r)?;
        out.push((name, item(r, depth + 1)?));
    }
    Ok(Item::Map(out))
}
fn item(r: &mut Reader, depth: usize) -> Result<Item> {
    ensure!(depth < 24, "Descritor do PSD fundo demais");
    let kind: [u8; 4] = r.take(4)?.try_into()?;
    Ok(match &kind {
        b"Objc" | b"GlbO" => map(r, depth)?,
        b"VlLs" => {
            let n = r.u32()? as usize;
            let mut out = vec![];
            for _ in 0..n {
                out.push(item(r, depth + 1)?);
            }
            Item::List(out)
        }
        b"doub" => Item::Number(r.f64()?),
        b"UntF" => {
            r.take(4)?;
            Item::Number(r.f64()?)
        }
        b"UnFl" => {
            r.take(4)?;
            let n = r.u32()? as usize;
            r.take(n.checked_mul(8).context("PSD cortado")?)?;
            Item::Other
        }
        b"long" => Item::Number(f64::from(r.i32()?)),
        b"comp" => {
            r.take(8)?;
            Item::Other
        }
        b"bool" => Item::Bool(r.u8()? != 0),
        b"TEXT" => Item::Word(text(r)?),
        b"enum" => {
            key(r)?;
            Item::Word(key(r)?)
        }
        b"type" | b"GlbC" => {
            text(r)?;
            key(r)?;
            Item::Other
        }
        b"alis" | b"tdta" | b"Pth " => {
            r.block()?;
            Item::Other
        }
        _ => bail!("Descritor do PSD desconhecido"),
    })
}
/// Descritor precedido da versão dele.
fn described(r: &mut Reader) -> Result<Item> {
    ensure!(r.u32()? == 16, "Descritor do PSD de outra versão");
    map(r, 0)
}
/// Efeito com os valores presos aos limites daqui.
fn make(kind: Kind, colors: &[[u8; 4]], v: &[f64]) -> Effect {
    let mut e = Effect::new(kind);
    for (o, c) in e.colors.iter_mut().zip(colors) {
        *o = *c;
    }
    for ((o, v), p) in e.v.iter_mut().zip(v).zip(spec(kind).params) {
        *o = (*v as f32).clamp(p.min, p.max);
    }
    e
}
/// Ângulo da luz do PSD, contado para cima, na conta daqui, para baixo.
fn light(a: f64) -> f64 {
    (-a).rem_euclid(360.)
}
fn style(d: &Item, id: &str, global: f64) -> Option<Effect> {
    let opacity = d.number("Opct").unwrap_or(100.);
    let angle = if d.on("uglg") {
        global
    } else {
        d.number("lagl").unwrap_or(global)
    };
    // O tamanho do PSD é até onde o desfoque chega. O raio daqui vai uma vez e meia além.
    let size = d.number("blur").unwrap_or(0.);
    let soft = size * 0.67;
    let (far, tight) = (
        d.number("Dstn").unwrap_or(0.),
        d.number("Ckmt").unwrap_or(0.),
    );
    let color = |k| d.color(k, opacity);
    Some(match id {
        "DrSh" | "IrSh" => {
            let kind = if id == "DrSh" {
                Kind::Shadow
            } else {
                Kind::InnerShadow
            };
            // A sombra cai do lado contrário ao da luz.
            let to = (light(angle) + 180.) % 360.;
            make(kind, &[color("Clr")?], &[to, far, soft, tight])
        }
        "OrGl" => make(Kind::Glow, &[color("Clr")?], &[size, tight.max(40.)]),
        "IrGl" => make(Kind::InnerGlow, &[color("Clr")?], &[size, tight.max(20.)]),
        "FrFX" => {
            let inside = match d.word("Styl") {
                "InsF" => 100.,
                "CtrF" => 50.,
                _ => 0.,
            };
            let wide = d.number("Sz").unwrap_or(1.);
            make(Kind::Outline, &[color("Clr")?], &[wide, inside])
        }
        "SoFi" => make(Kind::Paint, &[color("Clr")?], &[]),
        "GrFl" => gradient(d, opacity)?,
        "ChFX" => make(Kind::Satin, &[color("Clr")?], &[light(angle), far, soft]),
        "ebbl" => {
            let high = d.color("hglC", d.number("hglO").unwrap_or(75.))?;
            let dark = d.color("sdwC", d.number("sdwO").unwrap_or(75.))?;
            make(Kind::Relief, &[high, dark], &[light(angle), size, 60.])
        }
        _ => return None,
    })
}
/// Degradê pelas cores das duas pontas.
fn gradient(d: &Item, opacity: f64) -> Option<Effect> {
    let Item::List(stops) = d.get("Grad")?.get("Clrs")? else {
        return None;
    };
    let (mut a, mut b) = (
        stops.first()?.color("Clr", opacity)?,
        stops.last()?.color("Clr", opacity)?,
    );
    if d.on("Rvrs") {
        std::mem::swap(&mut a, &mut b);
    }
    let angle = light(d.number("Angl").unwrap_or(90.));
    Some(make(Kind::Gradient, &[a, b], &[angle]))
}
fn curves(r: &mut Reader) -> Result<Effect> {
    let mut e = Effect::new(Kind::Curves);
    r.u8()?;
    ensure!(matches!(r.u16()?, 1 | 4), "Curvas de outra versão");
    let which = r.u32()?;
    for bit in 0..4 {
        if which & (1 << bit) == 0 {
            continue;
        }
        let n = r.u16()? as usize;
        let mut list: Vec<[f32; 2]> = vec![];
        for _ in 0..n {
            let (y, x) = (r.u16()?, r.u16()?);
            let p = [x, y].map(|v| (f32::from(v) / 255.).min(1.));
            if list.last().is_none_or(|l| l[0] < p[0]) {
                list.push(p);
            }
        }
        if (2..=32).contains(&list.len()) {
            e.curves[bit] = list;
        }
    }
    Ok(e)
}
fn whole(r: &mut Reader, n: usize) -> Result<Vec<f64>> {
    (0..n).map(|_| Ok(f64::from(r.i16()?))).collect()
}
fn tone(id: &[u8; 4], r: &mut Reader) -> Result<Option<Effect>> {
    let e = |kind, v: &[f64]| Ok(Some(make(kind, &[], v)));
    match id {
        b"nvrt" => e(Kind::Invert, &[]),
        b"post" => e(Kind::Posterize, &whole(r, 1)?),
        b"thrs" => e(Kind::Threshold, &whole(r, 1)?),
        b"brit" => {
            let v = whole(r, 2)?;
            e(Kind::Light, &[v[0] / 2.55, v[1]])
        }
        b"levl" => {
            r.i16()?;
            let mut rows = [[0.; 5]; 4];
            for v in rows.iter_mut().flatten() {
                *v = f64::from(r.i16()?);
            }
            let plain = |v: &[f64; 5]| *v == [0., 255., 0., 255., 100.];
            let all = rows[0];
            if rows[1..].iter().all(plain) && (all[2], all[3]) == (0., 255.) {
                return e(Kind::Levels, &[all[0], all[4] / 100., all[1]]);
            }
            // Canais separados ou saída limitada: a mesma conta, em curvas.
            let mut e = Effect::new(Kind::Curves);
            for (curve, v) in e.curves.iter_mut().zip(&rows).filter(|(_, v)| !plain(v)) {
                let level = |i: i32| {
                    let x = f64::from(i) / 24.;
                    let k = ((x * 255. - v[0]) / (v[1] - v[0]).max(1.)).clamp(0., 1.);
                    let y = v[2] + k.powf(100. / v[4].max(1.)) * (v[3] - v[2]);
                    [x as f32, (y / 255.).clamp(0., 1.) as f32]
                };
                *curve = (0..=24).map(level).collect();
            }
            Ok(Some(e))
        }
        b"hue2" => {
            r.u16()?;
            let tint = r.u8()? != 0;
            r.u8()?;
            let v: Vec<f64> = (0..6)
                .map(|_| Ok(f64::from(r.i16()?)))
                .collect::<Result<_>>()?;
            if tint {
                e(Kind::Colorize, &[v[0].rem_euclid(360.), v[1], v[2]])
            } else {
                e(Kind::Hue, &v[3..])
            }
        }
        b"blnc" => e(Kind::Balance, &whole(r, 9)?),
        b"mixr" => {
            let v = whole(r, 17)?;
            // Versão, tons de cinza e, por canal, três partes, uma sem uso e a constante.
            let part = |c: usize| [v[2 + c * 5], v[3 + c * 5], v[4 + c * 5]];
            let from = |c| if v[1] == 1. { part(0) } else { part(c) };
            e(Kind::Mixer, &[from(0), from(1), from(2)].concat())
        }
        b"expA" => {
            r.u16()?;
            let v = [r.f32()?, r.f32()?, r.f32()?].map(f64::from);
            e(Kind::Exposure, &[v[0], v[1] * 100., v[2]])
        }
        b"vibA" => {
            let d = described(r)?;
            let n = |k| d.number(k).unwrap_or(0.);
            e(Kind::Vibrance, &[n("vibrance"), n("Strt")])
        }
        b"curv" => Ok(Some(curves(r)?)),
        _ => Ok(None),
    }
}
fn vector(r: &mut Reader) -> Result<Option<Vector>> {
    r.u32()?;
    let flags = r.u32()?;
    let mut parts: Vec<Part> = vec![];
    while r.left() >= 26 {
        let mut rec = Reader::new(r.take(26)?);
        match rec.u16()? {
            kind @ (0 | 3) => {
                rec.u16()?;
                parts.push((rec.i16()?, kind == 0, vec![]));
            }
            1 | 2 | 4 | 5 => {
                let mut p = || -> Result<[f64; 2]> {
                    let (y, x) = (rec.i32()?, rec.i32()?);
                    Ok([x, y].map(|v| f64::from(v) / f64::from(1 << 24)))
                };
                let knot = [p()?, p()?, p()?];
                if let Some(last) = parts.last_mut() {
                    last.2.push(knot);
                }
            }
            _ => {}
        }
    }
    // O bit 2 desliga a máscara.
    let on = flags & 4 == 0;
    let invert = flags & 1 != 0;
    Ok(on.then_some(Vector { invert, parts }))
}
/// Lê um dos blocos que vêm depois do nome da camada.
pub(super) fn take(id: &[u8; 4], data: &[u8], global: f64, out: &mut Extra) {
    let r = &mut Reader::new(data);
    match id {
        b"lfx2" | b"lmfx" => {
            let Ok(d) = r.u32().and_then(|_| described(r)) else {
                out.missed.push("efeitos");
                return;
            };
            if matches!(d.get("masterFXSwitch"), Some(Item::Bool(false))) {
                return;
            }
            // Nesta ordem um efeito não encobre o outro.
            let mut list = vec![];
            for id in [
                "ebbl", "SoFi", "GrFl", "ChFX", "IrGl", "IrSh", "FrFX", "OrGl", "DrSh",
            ] {
                let Some(e) = d.get(id).filter(|e| e.on("enab")) else {
                    continue;
                };
                match style(e, id, global) {
                    Some(e) => list.push(e),
                    None => out.missed.push("efeitos"),
                }
            }
            if d.get("patternFill").is_some_and(|e| e.on("enab")) {
                out.missed.push("estampas");
            }
            out.effects = list;
        }
        b"nvrt" | b"post" | b"thrs" | b"brit" | b"levl" | b"hue2" | b"blnc" | b"mixr" | b"expA"
        | b"vibA" | b"curv" => match tone(id, r) {
            Ok(Some(e)) => out.adjust = Some(e),
            _ => out.missed.push("ajustes de cor"),
        },
        b"blwh" | b"selc" | b"phfl" | b"grdm" | b"clrL" => out.missed.push("ajustes de cor"),
        b"SoCo" => match described(r).ok().and_then(|d| d.color("Clr", 100.)) {
            Some(c) => out.fill = Some(Fill::Solid(c)),
            None => out.missed.push("preenchimentos"),
        },
        b"GdFl" => match described(r).ok().and_then(|d| ramp_of(&d)) {
            Some(e) => out.fill = Some(Fill::Ramp(e)),
            None => out.missed.push("preenchimentos"),
        },
        b"PtFl" => out.missed.push("estampas"),
        b"vmsk" | b"vsms" => match vector(r) {
            Ok(v) => out.vector = v,
            Err(_) => out.missed.push("máscaras vetoriais"),
        },
        // O brilho das versões novas vem em um descritor, e o bloco antigo fica zerado.
        b"CgEd" => {
            if let Ok(d) = described(r) {
                let n = |k| d.number(k).unwrap_or(0.);
                let k = if d.on("useLegacy") {
                    [1., 1.]
                } else {
                    [0.35, 0.4]
                };
                let v = [n("Brgh") * k[0], n("Cntr") * k[1]];
                out.adjust = Some(make(Kind::Light, &[], &v));
            }
        }
        // O traço de uma forma vira um contorno.
        b"vstk" => {
            let Ok(d) = described(r) else {
                out.missed.push("traços de formas");
                return;
            };
            if !d.on("strokeEnabled") {
                return;
            }
            let opacity = d.number("strokeStyleOpacity").unwrap_or(100.);
            let color = (d.get("strokeStyleContent")).and_then(|c| c.color("Clr", opacity));
            let Some(c) = color else {
                out.missed.push("traços de formas");
                return;
            };
            let inside = match d.word("strokeStyleLineAlignment") {
                "strokeStyleAlignInside" => 100.,
                "strokeStyleAlignCenter" => 50.,
                _ => 0.,
            };
            let wide = d.number("strokeStyleLineWidth").unwrap_or(1.);
            out.stroke = Some(make(Kind::Outline, &[c], &[wide, inside]));
            out.hollow = !d.on("fillEnabled");
        }
        _ => {}
    }
}
impl Vector {
    /// Quanto cada ponto da folha aparece, de 0 a 1.
    pub fn cover(&self, page: Area) -> Option<Vec<f32>> {
        use resvg::tiny_skia::{FillRule, Mask, PathBuilder, Transform};
        let (w, h) = (page.w() as u32, page.h() as u32);
        let at = |p: [f64; 2]| [p[0] * f64::from(w), p[1] * f64::from(h)].map(|v| v as f32);
        let mut all: Option<Vec<f32>> = None;
        let mut i = 0;
        while i < self.parts.len() {
            let op = self.parts[i].0;
            // Os contornos sem operação própria são furos do anterior.
            let end = (i + 1..self.parts.len())
                .find(|&k| self.parts[k].0 != -1)
                .unwrap_or(self.parts.len());
            let mut b = PathBuilder::new();
            for (_, closed, knots) in &self.parts[i..end] {
                let Some(first) = knots.first() else {
                    continue;
                };
                let p = at(first[1]);
                b.move_to(p[0], p[1]);
                let turn = knots.iter().skip(1).chain(closed.then_some(first));
                for (a, k) in knots.iter().zip(turn) {
                    let (c, d, e) = (at(a[2]), at(k[0]), at(k[1]));
                    b.cubic_to(c[0], c[1], d[0], d[1], e[0], e[1]);
                }
                b.close();
            }
            let mut m = Mask::new(w, h)?;
            if let Some(path) = b.finish() {
                m.fill_path(&path, FillRule::EvenOdd, true, Transform::identity());
            }
            let new = m.data().iter().map(|v| f32::from(*v) / 255.);
            // Tirar ou cruzar logo de saída vale sobre a folha cheia.
            let old = all.unwrap_or_else(|| {
                let full = if matches!(op, 2 | 3) { 1. } else { 0. };
                vec![full; (w * h) as usize]
            });
            all = Some(
                (old.iter().zip(new))
                    .map(|(&a, b)| match op {
                        0 => a + b - 2. * a * b,
                        2 => a * (1. - b),
                        3 => a * b,
                        _ => a + b - a * b,
                    })
                    .collect(),
            );
            i = end;
        }
        let mut all = all.unwrap_or_else(|| vec![1.; (w * h) as usize]);
        if self.invert {
            all.iter_mut().for_each(|v| *v = 1. - *v);
        }
        Some(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(out: &mut Vec<u8>, key: &str) {
        let n = if key.len() == 4 { 0 } else { key.len() as u32 };
        out.extend(n.to_be_bytes());
        out.extend(key.as_bytes());
    }
    fn head(out: &mut Vec<u8>, count: u32) {
        out.extend([0; 4]);
        name(out, "null");
        out.extend(count.to_be_bytes());
    }
    fn color(out: &mut Vec<u8>, rgb: [f64; 3]) {
        name(out, "Clr ");
        out.extend(b"Objc");
        head(out, 3);
        for (k, v) in ["Rd  ", "Grn ", "Bl  "].iter().zip(rgb) {
            name(out, k);
            out.extend(b"doub");
            out.extend(v.to_be_bytes());
        }
    }
    #[test]
    fn styles_become_effects_here() {
        let mut b = [0_u32, 16].map(u32::to_be_bytes).concat();
        head(&mut b, 2);
        name(&mut b, "FrFX");
        b.extend(b"Objc");
        head(&mut b, 4);
        name(&mut b, "enab");
        b.extend(b"bool\x01");
        name(&mut b, "Sz  ");
        b.extend(b"UntF#Pxl");
        b.extend(7_f64.to_be_bytes());
        name(&mut b, "Opct");
        b.extend(b"UntF#Prc");
        b.extend(50_f64.to_be_bytes());
        color(&mut b, [10., 20., 30.]);
        name(&mut b, "patternFill");
        b.extend(b"Objc");
        head(&mut b, 1);
        name(&mut b, "enab");
        b.extend(b"bool\x01");
        let mut x = Extra::default();
        take(b"lfx2", &b, 120., &mut x);
        assert_eq!(x.missed, ["estampas"]);
        assert_eq!(x.effects.len(), 1);
        let e = &x.effects[0];
        assert_eq!((e.kind, e.v[0]), (Kind::Outline, 7.));
        assert_eq!(e.colors[0], [10, 20, 30, 127]);
        // Cortado em qualquer ponto, vira aviso.
        for n in 0..b.len() {
            let mut x = Extra::default();
            take(b"lfx2", &b[..n], 120., &mut x);
            assert_eq!((x.effects.len(), &x.missed[..]), (0, &["efeitos"][..]));
        }
    }
    #[test]
    fn levels_keep_the_simple_form_when_they_can() {
        let row = |v: [i16; 5]| v.map(i16::to_be_bytes).concat();
        let plain = [0, 255, 0, 255, 100];
        let mut x = Extra::default();
        let mut b = vec![0, 2];
        b.extend(
            [[20, 200, 0, 255, 150], plain, plain, plain]
                .map(row)
                .concat(),
        );
        take(b"levl", &b, 0., &mut x);
        let e = x.adjust.take().unwrap();
        assert_eq!((e.kind, &e.v[..]), (Kind::Levels, &[20., 1.5, 200.][..]));
        let mut b = vec![0, 2];
        b.extend(
            [plain, [0, 255, 255, 0, 100], plain, plain]
                .map(row)
                .concat(),
        );
        take(b"levl", &b, 0., &mut x);
        let e = x.adjust.unwrap();
        assert!(e.kind == Kind::Curves && e.valid());
        assert_eq!((e.curves[1][0], e.curves[1][24]), ([0., 1.], [1., 0.]));
        assert_eq!(e.curves[2], [[0., 0.], [1., 1.]]);
    }
}
