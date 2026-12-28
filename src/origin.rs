// SPDX-License-Identifier: GPL-3.0-or-later
//! De onde uma foto veio: o arquivo, a medida de origem e os metadados que a câmera gravou.
//! O projeto guarda só os pontos da imagem, então isto é lido uma vez, ao importar.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Origin {
    pub file: String,
    pub format: String,
    pub bytes: u64,
    /// Largura e altura no arquivo, em pontos, já de pé.
    pub size: [u32; 2],
    /// Pontos por polegada que o arquivo declara.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dpi: Option<[f64; 2]>,
    pub depth: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<(String, String)>,
    /// Onde a foto foi tirada. Fica fora do projeto, que pode ser mandado para outra pessoa.
    #[serde(skip)]
    pub place: Option<String>,
}
/// Mais que isto em um campo é dado interno da câmera, e não algo para ler.
const LONG: usize = 300;
const MOST: usize = 200;

impl Origin {
    pub fn read(data: &[u8], file: &str) -> Self {
        let mut out = Self {
            file: file.into(),
            bytes: data.len() as u64,
            ..Default::default()
        };
        if let Ok(reader) =
            image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()
        {
            use image::ImageFormat as F;
            out.format = match reader.format() {
                Some(F::Png) => "PNG".into(),
                Some(F::Jpeg) => "JPEG".into(),
                Some(F::WebP) => "WebP".into(),
                Some(F::Bmp) => "BMP".into(),
                Some(F::Gif) => "GIF".into(),
                Some(F::Tiff) => "TIFF".into(),
                Some(other) => format!("{other:?}"),
                None => String::new(),
            };
            if let Ok((w, h)) = reader.into_dimensions() {
                out.size = [w, h];
            }
        }
        match out.format.as_str() {
            "JPEG" => out.jpeg(data),
            "PNG" => out.png(data),
            "WebP" => out.webp(data),
            "TIFF" => out.exif(data),
            "BMP" => out.bmp(data),
            _ => None,
        };
        let turned = |(n, v): &(String, String)| n == "Orientação" && v.contains("90°");
        if out.tags.iter().any(turned) {
            out.size.swap(0, 1);
        }
        out.tags.truncate(MOST);
        out
    }
    fn tag(&mut self, name: &str, value: impl Into<String>) {
        let value: String = value.into();
        let value: String = value.trim_matches(['\0', ' ', '\n', '\r']).into();
        let odd = value.chars().any(|c| c.is_control() && !c.is_whitespace());
        if !value.is_empty() && !odd && !self.tags.iter().any(|(n, _)| n == name) {
            let long = value.chars().count() > LONG;
            let mut value: String = value.chars().take(LONG).collect();
            if long {
                value.push('…');
            }
            self.tags.push((name.into(), value));
        }
    }
    fn jpeg(&mut self, data: &[u8]) -> Option<()> {
        let mut at = 2;
        loop {
            while *data.get(at)? != 0xff {
                at += 1;
            }
            let kind = *data.get(at + 1)?;
            if kind == 0xff || kind == 0 || (0xd0..=0xd8).contains(&kind) {
                at += if kind == 0xff { 1 } else { 2 };
                continue;
            }
            // Depois daqui só há pontos.
            if kind == 0xda || kind == 0xd9 {
                return Some(());
            }
            let long = usize::from(u16::from_be_bytes(
                data.get(at + 2..at + 4)?.try_into().ok()?,
            ));
            let body = data.get(at + 4..at + 2 + long)?;
            match kind {
                0xe0 if body.starts_with(b"JFIF\0") && body.len() >= 12 => {
                    let [x, y] =
                        [8, 10].map(|i| f64::from(u16::from_be_bytes([body[i], body[i + 1]])));
                    self.density(x, y, [0., 1., 2.54][usize::from(body[7].min(2))]);
                }
                0xe1 if body.starts_with(b"Exif\0\0") => {
                    let _ = self.exif(&body[6..]);
                }
                0xe2 if body.starts_with(b"ICC_PROFILE\0") => self.profile(body.get(14..)?),
                0xfe => self.tag("Comentário", String::from_utf8_lossy(body)),
                0xc0..=0xcf if !matches!(kind, 0xc4 | 0xc8 | 0xcc) && body.len() > 5 => {
                    let mode = match body[5] {
                        1 => "Tons de cinza",
                        4 => "CMYK",
                        _ => "RGB",
                    };
                    self.depth = format!("{mode}, {} bits por canal", body[0]);
                    if kind == 0xc2 {
                        self.tag("Gravação", "Progressiva");
                    }
                }
                _ => {}
            }
            at += 2 + long;
        }
    }
    fn density(&mut self, x: f64, y: f64, unit: f64) {
        let dpi = [x * unit, y * unit];
        if dpi.iter().all(|v| (1.0..=100_000.).contains(v)) {
            self.dpi = Some(dpi);
        }
    }
    fn png(&mut self, data: &[u8]) -> Option<()> {
        let mut at = 8;
        loop {
            let long = u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize;
            let kind = data.get(at + 4..at + 8)?;
            let body = data.get(at + 8..(at + 8).checked_add(long)?)?;
            match kind {
                b"IHDR" => {
                    let mode = match body.get(9)? {
                        0 => "Tons de cinza",
                        3 => "Cores indexadas",
                        4 => "Tons de cinza com transparência",
                        6 => "RGB com transparência",
                        _ => "RGB",
                    };
                    self.depth = format!("{mode}, {} bits por canal", body[8]);
                    if body.get(12) == Some(&1) {
                        self.tag("Gravação", "Entrelaçada");
                    }
                }
                b"pHYs" if body.len() >= 9 && body[8] == 1 => {
                    let [x, y] = [0, 4].map(|i| {
                        f64::from(u32::from_be_bytes([
                            body[i],
                            body[i + 1],
                            body[i + 2],
                            body[i + 3],
                        ]))
                    });
                    self.density(x, y, 0.0254);
                }
                b"iCCP" => {
                    let name = body.split(|b| *b == 0).next()?;
                    self.tag("Perfil de cor", String::from_utf8_lossy(name));
                }
                b"sRGB" => self.tag("Perfil de cor", "sRGB"),
                b"tEXt" => {
                    let cut = body.iter().position(|b| *b == 0)?;
                    let latin = |b: &[u8]| b.iter().map(|&c| char::from(c)).collect::<String>();
                    self.tag(&text_name(&latin(&body[..cut])), latin(&body[cut + 1..]));
                }
                b"iTXt" => {
                    let mut parts = body.splitn(2, |b| *b == 0);
                    let name = String::from_utf8_lossy(parts.next()?).into_owned();
                    // Compactação, método, idioma e nome traduzido vêm antes do texto.
                    let rest = parts.next()?;
                    let mut text = rest.get(2..)?.splitn(3, |b| *b == 0);
                    if rest.first() == Some(&0)
                        && !name.starts_with("XML:")
                        && let Some(text) = text.nth(2)
                    {
                        self.tag(&text_name(&name), String::from_utf8_lossy(text));
                    }
                }
                b"tIME" if body.len() >= 7 => {
                    let year = u16::from_be_bytes([body[0], body[1]]);
                    self.tag(
                        "Última mudança",
                        format!(
                            "{:02}/{:02}/{year} {:02}:{:02}",
                            body[3], body[2], body[4], body[5]
                        ),
                    );
                }
                b"eXIf" => {
                    let _ = self.exif(body);
                }
                b"IEND" => return Some(()),
                _ => {}
            }
            at += 12 + long;
        }
    }
    fn webp(&mut self, data: &[u8]) -> Option<()> {
        self.depth = "RGB, 8 bits por canal".into();
        let mut at = 12;
        loop {
            let kind = data.get(at..at + 4)?;
            let long = u32::from_le_bytes(data.get(at + 4..at + 8)?.try_into().ok()?) as usize;
            let body = data.get(at + 8..(at + 8).checked_add(long)?)?;
            match kind {
                b"EXIF" => {
                    let _ = self.exif(body.strip_prefix(b"Exif\0\0").unwrap_or(body));
                }
                b"ICCP" => self.profile(body),
                b"VP8X" if body.first()? & 0x10 != 0 => {
                    self.depth = "RGB com transparência, 8 bits por canal".into();
                }
                _ => {}
            }
            at += 8 + long + long % 2;
        }
    }
    fn bmp(&mut self, data: &[u8]) -> Option<()> {
        let word = |i: usize| Some(i32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?));
        let bits = u16::from_le_bytes(data.get(28..30)?.try_into().ok()?);
        self.depth = format!("{bits} bits por ponto");
        self.density(word(38)?.into(), word(42)?.into(), 0.0254);
        Some(())
    }
    /// Nome do perfil de cor, que o arquivo guarda no campo `desc`.
    fn profile(&mut self, icc: &[u8]) {
        let find = || {
            let word =
                |i: usize| Some(u32::from_be_bytes(icc.get(i..i + 4)?.try_into().ok()?) as usize);
            let count = word(128)?.min(100);
            let row = (0..count)
                .map(|i| 132 + 12 * i)
                .find(|&i| icc.get(i..i + 4) == Some(b"desc"))?;
            let at = word(row + 4)?;
            let body = icc.get(at..at.checked_add(word(row + 8)?)?)?;
            if body.starts_with(b"desc") {
                let long = u32::from_be_bytes(body.get(8..12)?.try_into().ok()?) as usize;
                let text = body.get(12..12usize.checked_add(long)?)?;
                return Some(String::from_utf8_lossy(text).into_owned());
            }
            let long = u32::from_be_bytes(body.get(20..24)?.try_into().ok()?) as usize;
            let from = u32::from_be_bytes(body.get(24..28)?.try_into().ok()?) as usize;
            let text = body.get(from..from.checked_add(long)?)?;
            let wide: Vec<u16> = (text.as_chunks::<2>().0.iter())
                .map(|b| u16::from_be_bytes(*b))
                .collect();
            Some(String::from_utf16_lossy(&wide))
        };
        if let Some(name) = find() {
            self.tag("Perfil de cor", name);
        }
    }
    fn exif(&mut self, data: &[u8]) -> Option<()> {
        let little = match data.get(..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let tiff = Tiff { data, little };
        let first = tiff.list(tiff.long(4)?);
        let mut inner = vec![];
        let mut place = vec![];
        for f in &first {
            match f.id {
                0x8769 => inner = tiff.list(f.value as usize),
                0x8825 => place = tiff.list(f.value as usize),
                _ => {}
            }
        }
        let unit = first.iter().find(|f| f.id == 0x0128);
        let unit = if unit.is_some_and(|f| tiff.numbers(f).first() == Some(&3.)) {
            2.54
        } else {
            1.
        };
        let number = |list: &[Field], id| {
            let f = list.iter().find(|f| f.id == id)?;
            tiff.numbers(f).first().copied()
        };
        if self.dpi.is_none()
            && let (Some(x), Some(y)) = (number(&first, 0x011a), number(&first, 0x011b))
        {
            self.density(x, y, unit);
        }
        if self.format == "TIFF"
            && let Some(bits) = number(&first, 0x0102)
        {
            self.depth = format!("{bits} bits por canal");
        }
        for f in first.iter().chain(&inner) {
            if let Some((name, value)) = tiff.shown(f) {
                self.tag(name, value);
            }
        }
        let side = |id: u16, mark: u16| {
            let v = place.iter().find(|f| f.id == id).map(|f| tiff.numbers(f))?;
            let [d, m, s] = v.get(..3)?.try_into().ok()?;
            let sign = place
                .iter()
                .find(|f| f.id == mark)
                .and_then(|f| tiff.text(f));
            let sign = if sign.is_some_and(|s| s.starts_with(['S', 'W'])) {
                -1.
            } else {
                1.
            };
            Some(sign * (d + m / 60. + s / 3600.))
        };
        if let (Some(lat), Some(lon)) = (side(2, 1), side(4, 3))
            && lat.abs() <= 90.
            && lon.abs() <= 180.
            && (lat, lon) != (0., 0.)
        {
            self.place = Some(format!("{lat:.6}, {lon:.6}"));
        }
        Some(())
    }
}
fn text_name(name: &str) -> String {
    match name {
        "Title" => "Título",
        "Author" => "Autor",
        "Description" => "Descrição",
        "Copyright" => "Direitos autorais",
        "Creation Time" | "date:create" => "Criada em",
        "date:modify" => "Última mudança",
        "Software" => "Programa",
        "Comment" => "Comentário",
        "Source" => "Origem",
        other => other,
    }
    .into()
}
struct Tiff<'a> {
    data: &'a [u8],
    little: bool,
}
struct Field {
    id: u16,
    kind: u16,
    count: usize,
    /// O valor, ou onde ele está.
    value: u32,
    at: usize,
}
impl Tiff<'_> {
    fn short(&self, i: usize) -> Option<u16> {
        let b = self.data.get(i..i.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }
    fn long(&self, i: usize) -> Option<usize> {
        let b = self.data.get(i..i.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        } as usize)
    }
    fn list(&self, at: usize) -> Vec<Field> {
        let count = usize::from(self.short(at).unwrap_or(0)).min(500);
        (0..count)
            .map_while(|i| {
                let row = at + 2 + 12 * i;
                let (id, kind) = (self.short(row)?, self.short(row + 2)?);
                let count = self.long(row + 4)?;
                let size = match kind {
                    1 | 2 | 6 | 7 => 1,
                    3 | 8 => 2,
                    4 | 9 | 11 => 4,
                    _ => 8,
                };
                let value = self.long(row + 8)?;
                let near = count.checked_mul(size)? <= 4;
                Some(Field {
                    id,
                    kind,
                    count,
                    value: value as u32,
                    at: if near { row + 8 } else { value },
                })
            })
            .collect()
    }
    fn text(&self, f: &Field) -> Option<String> {
        let raw = self.data.get(f.at..f.at.checked_add(f.count)?)?;
        let raw = raw.split(|b| *b == 0).next()?;
        Some(String::from_utf8_lossy(raw).trim().to_owned())
    }
    fn numbers(&self, f: &Field) -> Vec<f64> {
        (0..f.count.min(8))
            .map_while(|i| {
                let signed = |v: usize| f64::from(v as u32 as i32);
                Some(match f.kind {
                    3 => f64::from(self.short(f.at.checked_add(2 * i)?)?),
                    4 => self.long(f.at.checked_add(4 * i)?)? as f64,
                    9 => signed(self.long(f.at.checked_add(4 * i)?)?),
                    5 | 10 => {
                        let at = f.at.checked_add(8 * i)?;
                        let (a, b) = (self.long(at)?, self.long(at + 4)?);
                        let (a, b) = if f.kind == 5 {
                            (a as f64, b as f64)
                        } else {
                            (signed(a), signed(b))
                        };
                        if b == 0. {
                            return None;
                        }
                        a / b
                    }
                    11 => f64::from(f32::from_bits(self.long(f.at.checked_add(4 * i)?)? as u32)),
                    12 => {
                        let at = f.at.checked_add(8 * i)?;
                        let (a, b) = (self.long(at)? as u64, self.long(at + 4)? as u64);
                        let v = f64::from_bits(if self.little {
                            a | b << 32
                        } else {
                            a << 32 | b
                        });
                        if !v.is_finite() {
                            return None;
                        }
                        v
                    }
                    1 | 7 => f64::from(*self.data.get(f.at.checked_add(i)?)?),
                    _ => return None,
                })
            })
            .collect()
    }
    /// Nome e valor em português dos campos que ajudam quem usa a foto.
    fn shown(&self, f: &Field) -> Option<(&'static str, String)> {
        let text = || self.text(f);
        let n = self.numbers(f).first().copied();
        let short = |v: f64| {
            let s = format!("{v:.2}");
            s.trim_end_matches('0')
                .trim_end_matches('.')
                .replace('.', ",")
        };
        // As datas vêm como 2026:12:27 21:19:00.
        let date = || {
            let t = text()?;
            let (day, hour) = t.split_once(' ')?;
            let mut d = day.split(':');
            let (y, m, d) = (d.next()?, d.next()?, d.next()?);
            (y != "0000").then(|| format!("{d}/{m}/{y} {hour}"))
        };
        let pick = |names: &[&str]| {
            let i = n? as usize;
            names.get(i).filter(|s| !s.is_empty()).map(|s| (*s).into())
        };
        Some(match f.id {
            0x010e => ("Descrição", text()?),
            0x010f => ("Marca da câmera", text()?),
            0x0110 => ("Modelo da câmera", text()?),
            0x0131 => ("Programa", text()?),
            0x013b => ("Autor", text()?),
            0x8298 => ("Direitos autorais", text()?),
            0x0132 => ("Última mudança", date()?),
            0x9003 => ("Tirada em", date()?),
            0xa434 => ("Lente", text()?),
            0x0112 => (
                "Orientação",
                pick(&[
                    "",
                    "Normal",
                    "Espelhada",
                    "Virada 180°",
                    "Virada 180° e espelhada",
                    "Virada 90° e espelhada",
                    "Virada 90° à direita",
                    "Virada 90° à esquerda e espelhada",
                    "Virada 90° à esquerda",
                ])?,
            ),
            0x829a => {
                let v = n.filter(|v| *v > 0.)?;
                let v = if v < 0.4 {
                    format!("1/{} s", (1. / v).round())
                } else {
                    format!("{} s", short(v))
                };
                ("Tempo de exposição", v)
            }
            0x829d => ("Abertura", format!("f/{}", short(n?))),
            0x8827 => ("ISO", short(n?)),
            0x9204 => ("Compensação de exposição", format!("{} EV", short(n?))),
            0x920a => ("Distância focal", format!("{} mm", short(n?))),
            0xa405 => (
                "Distância focal em 35 mm",
                format!("{} mm", short(n.filter(|v| *v > 0.)?)),
            ),
            0x9209 => (
                "Flash",
                if n? as u32 & 1 == 1 {
                    "Disparou"
                } else {
                    "Não disparou"
                }
                .into(),
            ),
            0xa403 => ("Balanço de branco", pick(&["Automático", "Manual"])?),
            0x8822 => (
                "Modo de exposição",
                pick(&[
                    "",
                    "Manual",
                    "Automático",
                    "Prioridade de abertura",
                    "Prioridade de velocidade",
                    "Criativo",
                    "Ação",
                    "Retrato",
                    "Paisagem",
                ])?,
            ),
            0x9207 => (
                "Medição de luz",
                pick(&[
                    "",
                    "Média",
                    "Média com peso no centro",
                    "Ponto",
                    "Vários pontos",
                    "Matriz",
                    "Parcial",
                ])?,
            ),
            0xa001 => (
                "Espaço de cor",
                if n? == 1. { "sRGB" } else { "Outro" }.into(),
            ),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Um bloco de metadados como o das câmeras, nas duas ordens de bytes.
    fn camera(little: bool) -> Vec<u8> {
        let s = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let l = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let mut heap: Vec<u8> = vec![];
        let base = 400u32;
        let mut put = |b: Vec<u8>| {
            let at = base + heap.len() as u32;
            heap.extend(b);
            at
        };
        let ratio = |list: &[(u32, u32)]| {
            list.iter()
                .flat_map(|(a, b)| [l(*a), l(*b)].concat())
                .collect::<Vec<u8>>()
        };
        let maker = put(b"Marca Boa\0".to_vec());
        let when = put(b"2026:12:24 18:05:09\0".to_vec());
        // Alguns programas gravam o número inteiro em vez da fração.
        let time = put(if little {
            0.004f64.to_le_bytes().to_vec()
        } else {
            ratio(&[(1, 250)])
        });
        let stop = put(ratio(&[(28, 10)]));
        let res = put(ratio(&[(240, 1)]));
        let lat = put(ratio(&[(23, 1), (30, 1), (0, 1)]));
        let lon = put(ratio(&[(46, 1), (0, 1), (36, 1)]));
        let list = |rows: &[(u16, u16, u32, [u8; 4])]| {
            let mut out = s(rows.len() as u16).to_vec();
            for (id, kind, count, value) in rows {
                out.extend([&s(*id)[..], &s(*kind), &l(*count), value].concat());
            }
            out.extend(l(0));
            out
        };
        let small = |v: u16| {
            let b = s(v);
            [b[0], b[1], 0, 0]
        };
        let mut data = if little {
            b"II".to_vec()
        } else {
            b"MM".to_vec()
        };
        data.extend([&s(42)[..], &l(8)].concat());
        data.extend(list(&[
            (0x010f, 2, 10, l(maker)),
            (0x0112, 3, 1, small(6)),
            (0x011a, 5, 1, l(res)),
            (0x011b, 5, 1, l(res)),
            (0x8769, 4, 1, l(200)),
            (0x8825, 4, 1, l(300)),
        ]));
        data.resize(200, 0);
        data.extend(list(&[
            (0x829a, if little { 12 } else { 5 }, 1, l(time)),
            (0x829d, 5, 1, l(stop)),
            (0x8827, 3, 1, small(400)),
            (0x9003, 2, 20, l(when)),
        ]));
        data.resize(300, 0);
        data.extend(list(&[
            (1, 2, 2, *b"S\0\0\0"),
            (2, 5, 3, l(lat)),
            (3, 2, 2, *b"W\0\0\0"),
            (4, 5, 3, l(lon)),
        ]));
        data.resize(base as usize, 0);
        data.extend(heap);
        data
    }
    fn photo(exif: &[u8]) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(40, 20, image::Rgb([200, 30, 30]));
        let mut out = std::io::Cursor::new(vec![]);
        img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
        let jpeg = out.into_inner();
        let mut all = jpeg[..2].to_vec();
        all.extend([0xff, 0xe1]);
        all.extend((exif.len() as u16 + 8).to_be_bytes());
        all.extend(b"Exif\0\0");
        all.extend(exif);
        all.extend(&jpeg[2..]);
        all
    }
    #[test]
    fn camera_data_is_read_in_both_byte_orders() {
        for little in [true, false] {
            let data = photo(&camera(little));
            let o = Origin::read(&data, "festa.jpg");
            let get = |name: &str| {
                let found = o.tags.iter().find(|(n, _)| n == name);
                found.map(|(_, v)| v.as_str()).unwrap_or("")
            };
            assert_eq!((o.format.as_str(), o.size), ("JPEG", [20, 40]));
            assert_eq!(o.bytes, data.len() as u64);
            assert_eq!(o.depth, "RGB, 8 bits por canal");
            assert_eq!(get("Marca da câmera"), "Marca Boa");
            assert_eq!(get("Tirada em"), "24/12/2026 18:05:09");
            assert_eq!(get("Tempo de exposição"), "1/250 s");
            assert_eq!(get("Abertura"), "f/2,8");
            assert_eq!(get("ISO"), "400");
            assert_eq!(get("Orientação"), "Virada 90° à direita");
            assert_eq!(o.place.as_deref(), Some("-23.500000, -46.010000"));
            // O lugar não vai junto com o projeto.
            let saved = serde_json::to_string(&o).unwrap();
            assert!(!saved.contains("23.5") && saved.contains("Marca Boa"));
            let back: Origin = serde_json::from_str(&saved).unwrap();
            assert_eq!((back.place, back.tags), (None, o.tags.clone()));
        }
    }
    #[test]
    fn png_text_and_density_are_read() {
        let img = image::RgbaImage::from_pixel(8, 9, image::Rgba([1, 2, 3, 100]));
        let mut out = std::io::Cursor::new(vec![]);
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        let png = out.into_inner();
        let mut all = png[..33].to_vec();
        let mut chunk = |kind: &[u8; 4], body: &[u8]| {
            all.extend((body.len() as u32).to_be_bytes());
            all.extend(kind);
            all.extend(body);
            all.extend([0; 4]);
        };
        let meter = 11811u32.to_be_bytes();
        chunk(b"pHYs", &[&meter[..], &meter, &[1]].concat());
        chunk(b"tEXt", b"Author\0Rosa");
        chunk(b"iTXt", "Title\0\0\0\0\0Convite é".as_bytes());
        all.extend(&png[33..]);
        let mut o = Origin::default();
        o.png(&all);
        assert!((o.dpi.unwrap()[0] - 300.).abs() < 0.01);
        assert_eq!(o.depth, "RGB com transparência, 8 bits por canal");
        let tags = [("Autor", "Rosa"), ("Título", "Convite é")];
        assert_eq!(o.tags, tags.map(|(a, b)| (a.to_owned(), b.to_owned())));
    }
    #[test]
    fn broken_files_never_stop_the_program() {
        let good = photo(&camera(true));
        let mut seed = 7u32;
        for n in 0..4000 {
            let mut bad = good.clone();
            for _ in 0..6 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let i = seed as usize % 700.min(bad.len());
                bad[i] = (seed >> 24) as u8;
            }
            bad.truncate(if n % 3 == 0 {
                n % good.len()
            } else {
                good.len()
            });
            let mut o = Origin::default();
            let _ = (
                o.jpeg(&bad),
                o.png(&bad),
                o.webp(&bad),
                o.bmp(&bad),
                o.exif(&bad),
            );
            o.profile(&bad);
            let tail = camera(false);
            let at = seed as usize % tail.len();
            let _ = o.exif(&tail[..at]);
        }
    }
}
