// SPDX-License-Identifier: GPL-3.0-or-later
//! Efeitos do STUDIO3. O arquivo guarda só o contorno e os parâmetros, como em
//! `spacing=0.4;theta=0.0;effect=zigzag`. As linhas são refeitas aqui, em milímetros.
use super::*;
use crate::editing::{SketchFill, hatch, sketch};
use crate::shape_lab::circle;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Effect {
    pub name: String,
    values: BTreeMap<String, String>,
    /// Giro da peça na página, em graus.
    turn: f64,
}
/// Limites para um arquivo estranho não travar a leitura.
const MOST_HOLES: usize = 20_000;

impl Effect {
    /// Todos os efeitos da peça. `none` junto de outro quer dizer que o contorno fica.
    pub(super) fn read_all(properties: &[u8], transform: &[u8]) -> Vec<Self> {
        let key = b"effect=";
        let found: Vec<_> = properties
            .windows(key.len())
            .enumerate()
            .filter(|(_, w)| w == key)
            .filter_map(|(at, _)| Self::read(properties, at, transform))
            .collect();
        if found.iter().all(|fx| fx.name == "none") {
            return vec![];
        }
        found
    }
    /// Lê `chave=valor;…;effect=nome` e o giro da matriz da peça.
    fn read(properties: &[u8], end: usize, transform: &[u8]) -> Option<Self> {
        let name = effect_name(&properties[end..])?;
        let plain = |c: &&u8| c.is_ascii_alphanumeric() || b"=;._-+".contains(c);
        let len = properties[..end].iter().rev().take_while(plain).count();
        let text = String::from_utf8_lossy(&properties[end - len..end]);
        let values = text
            .split(';')
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let turn = match (float(transform, 0), float(transform, 12)) {
            (Some(a), Some(b)) if a.is_finite() && b.is_finite() => {
                f64::from(b).atan2(f64::from(a)).to_degrees()
            }
            _ => 0.,
        };
        Some(Self { name, values, turn })
    }
    fn number(&self, key: &str) -> Option<f64> {
        let v: f64 = self.values.get(key)?.parse().ok()?;
        v.is_finite().then_some(v)
    }
    /// Peças que ficam no lugar do contorno. `None` quando o efeito não é conhecido.
    pub(super) fn draw(&self, outline: &Shape) -> Option<Vec<Shape>> {
        let step = self.number("spacing").filter(|v| *v > 0.);
        let theta = self.number("theta").unwrap_or(0.).to_degrees() + self.turn;
        // Só o que tem área pode ser preenchido.
        let mut area = outline.clone();
        area.text = None;
        let rows = |angle: f64| hatch(&area, step?.max(0.1), angle).ok().map(|s| s.paths);
        let rings = || {
            let made = sketch(&area, SketchFill::Concentric, 0, step?.max(0.1), 0.);
            Some(made.map(|s| s.paths).unwrap_or_default())
        };
        let lines = |paths: Vec<Path>, name: &str| {
            let mut s = outline.clone();
            s.name = name.into();
            s.text = None;
            s.curves.clear();
            s.fill = false;
            s.paths = paths;
            s
        };
        match self.name.as_str() {
            "none" => Some(vec![outline.clone()]),
            "puncher" => {
                let (r, gap) = (self.number("puncher_radius")?, self.number("puncher_gap")?);
                let holes = holes(&outline.paths, gap, r)?;
                let mut s = Shape::from_curves("Furos", holes, outline.color);
                s.fill = false;
                s.appearance = outline.appearance.clone();
                s.action = outline.action;
                Some(vec![s])
            }
            // O ziguezague toma o lugar do contorno, que o arquivo repete se for preciso.
            "zigzag" => {
                let rows = rows(theta)?;
                let joined = crate::sketch_fx::zigzag(rows, &area.polygons(), step?);
                Some(vec![lines(joined, "Ziguezague")])
            }
            "concentric" => Some(vec![
                outline.clone(),
                lines(rings()?, "Linhas concêntricas"),
            ]),
            "merge" => {
                let fill = match self.number("algorithm")? as i64 {
                    0 => rings()?,
                    2 => rows(theta)?,
                    _ => return None,
                };
                Some(vec![outline.clone(), lines(fill, "Preenchimento")])
            }
            _ => None,
        }
        .map(|mut made: Vec<Shape>| {
            made.retain(|s| !s.paths.is_empty());
            made
        })
    }
}

/// Todos os efeitos em ordem. Um desconhecido deixa a peça como está.
pub(super) fn draw_all(effects: &[Effect], outline: &Shape) -> Option<Vec<Shape>> {
    let mut out: Vec<Shape> = Vec::new();
    for fx in effects {
        for piece in fx.draw(outline)? {
            if !out.contains(&piece) {
                out.push(piece);
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Furos ao longo dos caminhos, um a cada `gap`, a partir do primeiro ponto.
fn holes(paths: &[Path], gap: f64, radius: f64) -> Option<Vec<Contour>> {
    if !(0.05..=200.).contains(&radius) || !(0.1..=1000.).contains(&gap) {
        return None;
    }
    let mut out = Vec::new();
    for path in paths {
        let total: f64 = path.windows(2).map(|e| distance(e[0], e[1])).sum();
        let mut count = (total / gap + 1e-6).floor() as usize + 1;
        // No caminho fechado o último furo cairia sobre o primeiro.
        if closed(path) && count > 1 && total - (count - 1) as f64 * gap < gap / 2. {
            count -= 1;
        }
        if out.len() + count > MOST_HOLES {
            return None;
        }
        let (mut edge, mut start) = (0, 0.);
        for i in 0..count {
            let want = i as f64 * gap;
            while edge + 2 < path.len() {
                let long = distance(path[edge], path[edge + 1]);
                if start + long >= want {
                    break;
                }
                start += long;
                edge += 1;
            }
            let (a, b) = (path[edge], *path.get(edge + 1)?);
            let t = ((want - start) / distance(a, b).max(1e-9)).clamp(0., 1.);
            let at = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
            out.push(circle(at, [radius; 2]));
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(text: &str) -> Effect {
        let mut turn = vec![0; 36];
        turn[..4].copy_from_slice(&1f32.to_le_bytes());
        let bytes = format!("\0\x05{text}\0\0");
        Effect::read_all(bytes.as_bytes(), &turn).pop().unwrap()
    }
    fn square() -> Shape {
        let frame = Bounds::between([10., 10.], [30., 30.]).rect();
        let mut s = Shape::new("Quadro", vec![frame], [0, 0, 255]);
        s.fill = false;
        s
    }

    #[test]
    fn holes_follow_the_path() {
        let fx = effect("requires_emboss=false;puncher_radius=1.3;puncher_gap=6.8;effect=puncher");
        let mut line = square();
        line.paths = vec![vec![[10., 48.], [10., 116.68]]];
        let made = fx.draw(&line).unwrap();
        assert_eq!((made.len(), made[0].paths.len()), (1, 11));
        let size = made[0].bbox().size();
        assert!((size[0] - 2.6).abs() < 0.01 && (size[1] - 70.6).abs() < 0.01);
        // Um risco menor que o intervalo é um furo só.
        line.paths = vec![vec![[10., 48.], [10.02, 48.]]];
        assert_eq!(fx.draw(&line).unwrap()[0].paths.len(), 1);
        // Volta fechada: 80 mm a cada 6,8 dão 12, sem repetir o primeiro.
        assert_eq!(fx.draw(&square()).unwrap()[0].paths.len(), 12);
        let odd = effect("puncher_radius=1.3;puncher_gap=0;effect=puncher");
        assert_eq!(odd.draw(&square()), None);
    }

    #[test]
    fn none_keeps_the_outline_beside_another_effect() {
        let both = b"requires_emboss=false;effect=none\0\x01spacing=2;theta=0;effect=zigzag\0";
        let all = Effect::read_all(both, &[0; 36]);
        let names: Vec<_> = all.iter().map(|fx| fx.name.as_str()).collect();
        assert_eq!(names, ["none", "zigzag"]);
        let made = draw_all(&all, &square()).unwrap();
        assert_eq!(made.len(), 2);
        assert_eq!(made[0].paths, square().paths);
        assert!(Effect::read_all(b"effect=none;", &[0; 36]).is_empty());
    }

    #[test]
    fn fills_stay_inside_and_keep_the_action() {
        let mut s = square();
        s.action = Action::Draw;
        for (text, pieces, outline) in [
            ("spacing=2;theta=-0.79;offset=0.0;effect=zigzag", 1, false),
            ("spacing=2;effect=concentric", 2, true),
            ("spacing=2;algorithm=0;theta=0.0;effect=merge", 2, true),
            ("spacing=2;algorithm=2;theta=0.0;effect=merge", 2, true),
        ] {
            let made = effect(text).draw(&s).unwrap();
            assert_eq!(made.len(), pieces, "{text}");
            assert_eq!(made[0].paths == s.paths, outline);
            let lines = made.last().unwrap();
            assert_eq!(lines.action, Action::Draw);
            assert!(!lines.fill && !lines.paths.is_empty());
            let frame = s.bbox().pad(0.001);
            assert!(lines.paths.iter().flatten().all(|&p| frame.contains(p)));
        }
        for unknown in [
            "spacing=2;algorithm=9;effect=merge",
            "spacing=2;effect=novo",
        ] {
            assert_eq!(effect(unknown).draw(&s), None);
        }
    }
}
