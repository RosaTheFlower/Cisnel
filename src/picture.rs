// SPDX-License-Identifier: GPL-3.0-or-later
//! Imagem de uma peça. O projeto guarda um PNG em texto, mas ele só é feito na hora de gravar:
//! quem acabou de abrir ou pintar uma imagem trabalha direto com os pontos.
use crate::arte::objects::{self, Piece};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::RgbaImage;
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeStruct};
use std::sync::{Arc, Mutex, OnceLock};

type Make = Box<dyn FnOnce() -> Option<RgbaImage> + Send>;
#[derive(Default)]
enum Source {
    /// Os pontos saem do texto.
    #[default]
    Code,
    Pixels(Arc<RgbaImage>),
    /// Conta que ainda vai produzir os pontos, na primeira vez que alguém pedir.
    Make(Make, bool),
}
#[derive(Default)]
pub struct Picture {
    code: OnceLock<String>,
    source: Mutex<Source>,
    /// Onde a imagem tem tinta. Veja `silhouette.rs`.
    outline: OnceLock<crate::silhouette::Outline>,
    /// O texto já foi conferido.
    sound: OnceLock<bool>,
    /// Camadas do Avançado que deram nesta imagem.
    piece: Option<Arc<Piece>>,
}
impl Picture {
    pub fn from_code(code: String) -> Self {
        let p = Self::default();
        let _ = p.code.set(code);
        p
    }
    pub fn from_png(png: &[u8]) -> Self {
        Self::from_code(STANDARD.encode(png))
    }
    pub fn from_pixels(img: RgbaImage) -> Self {
        Self {
            source: Mutex::new(Source::Pixels(Arc::new(img))),
            ..Self::default()
        }
    }
    /// Os pontos saem de `make`, quando forem precisos. `heavy` avisa que isso demora.
    pub fn later(heavy: bool, make: impl FnOnce() -> Option<RgbaImage> + Send + 'static) -> Self {
        Self {
            source: Mutex::new(Source::Make(Box::new(make), heavy)),
            ..Self::default()
        }
    }
    pub fn with_piece(mut self, piece: Piece) -> Self {
        self.piece = Some(Arc::new(piece));
        self
    }
    pub fn piece(&self) -> Option<&Arc<Piece>> {
        self.piece.as_ref()
    }
    /// Largura e altura, sem abrir a imagem quando dá.
    pub fn size(&self) -> Option<[u32; 2]> {
        if let Some(p) = &self.piece {
            let [x0, y0, x1, y1] = p.area;
            return Some([x1 - x0, y1 - y0].map(|v| v.max(0) as u32));
        }
        if let Some(code) = self.code.get() {
            // Largura e altura ficam nos primeiros 24 bytes do PNG.
            let head = STANDARD.decode(code.get(..32)?).ok()?;
            let at = |i: usize| Some(u32::from_be_bytes(head.get(i..i + 4)?.try_into().ok()?));
            return Some([at(16)?, at(20)?]);
        }
        let img = self.image().ok()?;
        Some([img.width(), img.height()])
    }
    /// Lê um arquivo de imagem, com a rotação da câmera já aplicada. Um PNG é guardado como veio.
    pub fn read(data: &[u8]) -> Result<Self> {
        use image::{ImageDecoder, metadata::Orientation};
        let reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?;
        let png = reader.format() == Some(image::ImageFormat::Png);
        let mut decoder = reader.into_decoder()?;
        let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        let mut img = image::DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(turn);
        ensure!(img.width() > 0 && img.height() > 0, "Imagem vazia");
        let p = Self::from_pixels(img.into_rgba8());
        // Um PNG com dados da câmera pode trazer o lugar da foto. Ele é regravado só com os pontos.
        let private = [&b"eXIf"[..], b"XML:com.adobe.xmp"];
        let private = (private.iter()).any(|k| data.windows(k.len()).any(|w| w == *k));
        if png && !private && turn == Orientation::NoTransforms {
            let _ = p.code.set(STANDARD.encode(data));
        }
        Ok(p)
    }
    /// O PNG em texto. Faz agora, se ainda não existir.
    pub fn code(&self) -> &str {
        self.code
            .get_or_init(|| self.image().and_then(|i| encode(&i)).unwrap_or_default())
    }
    pub fn image(&self) -> Result<Arc<RgbaImage>> {
        let mut source = self.source.lock().ok().context("Imagem indisponível")?;
        match std::mem::take(&mut *source) {
            Source::Code => {}
            Source::Pixels(img) => {
                *source = Source::Pixels(img.clone());
                return Ok(img);
            }
            Source::Make(make, _) => {
                let img = Arc::new(make().unwrap_or_else(|| RgbaImage::new(1, 1)));
                *source = Source::Pixels(img.clone());
                return Ok(img);
            }
        }
        drop(source);
        let png = STANDARD.decode(self.code())?;
        let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png)?;
        Ok(Arc::new(img.into_rgba8()))
    }
    /// Contorno do que a imagem mostra. Faz agora, se ainda não existir.
    pub fn outline(&self) -> &crate::silhouette::Outline {
        use crate::silhouette::Outline;
        self.outline.get_or_init(|| match self.image() {
            Ok(img) => Outline::of(&img),
            Err(_) => Outline::of(&RgbaImage::new(1, 1)),
        })
    }
    /// O contorno, sem fazer a janela esperar por uma imagem pesada.
    pub fn outline_ready(&self) -> Option<&crate::silhouette::Outline> {
        if self.outline.get().is_none() && self.heavy() {
            return None;
        }
        Some(self.outline())
    }
    /// Deixa o texto pronto e solta os pontos, que voltam dele quando alguém pedir.
    pub fn settle(&self) {
        if !self.code().is_empty()
            && let Ok(mut source) = self.source.lock()
        {
            *source = Source::Code;
        }
    }
    /// Abrir esta imagem leva tempo que se note?
    pub fn heavy(&self) -> bool {
        match self.source.try_lock().as_deref() {
            Ok(Source::Pixels(img)) => img.len() > 32_000_000,
            Ok(Source::Make(_, heavy)) => *heavy,
            Ok(Source::Code) => self.code.get().is_some_and(|c| c.len() > 400_000),
            Err(_) => true,
        }
    }
    pub fn valid(&self) -> bool {
        self.code.get().is_none_or(|code| {
            *self.sound.get_or_init(|| {
                code.len() < 180_000_000
                    && (code.bytes()).all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c))
            })
        })
    }
}
fn encode(img: &RgbaImage) -> Result<String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut png = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive);
    img.write_with_encoder(encoder)?;
    Ok(STANDARD.encode(png))
}
impl std::ops::Deref for Picture {
    type Target = str;
    fn deref(&self) -> &str {
        self.code()
    }
}
impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let size = self.code.get().map(String::len);
        write!(f, "Picture({size:?})")
    }
}
impl PartialEq for Picture {
    fn eq(&self, o: &Self) -> bool {
        if std::ptr::eq(self, o) {
            return true;
        }
        match (&self.piece, &o.piece) {
            (Some(a), Some(b)) => return Arc::ptr_eq(a, b) || a == b,
            (None, None) => {}
            _ => return false,
        }
        match (self.code.get(), o.code.get()) {
            (Some(a), Some(b)) => a == b,
            _ => match (self.image(), o.image()) {
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            },
        }
    }
}
// Com `Eq`, comparar dois `Arc` iguais não olha os pontos.
impl Eq for Picture {}
impl std::hash::Hash for Picture {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.code().hash(state);
    }
}
impl PartialOrd for Picture {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Picture {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.code().cmp(o.code())
    }
}
/// Uma imagem comum é só o texto. Com camadas dentro, vai o texto e elas.
#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    Plain(String),
    Layered { png: String, camadas: Piece },
}
impl Serialize for Picture {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let code = self.code();
        if code.is_empty() {
            return Err(serde::ser::Error::custom("Imagem vazia"));
        }
        let Some(piece) = &self.piece else {
            return out.serialize_str(code);
        };
        let mut both = out.serialize_struct("Imagem", 2)?;
        both.serialize_field("png", code)?;
        both.serialize_field("camadas", &**piece)?;
        both.end()
    }
}
impl<'de> Deserialize<'de> for Picture {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        Ok(match Stored::deserialize(input)? {
            Stored::Plain(code) => Self::from_code(code),
            Stored::Layered { png, camadas } => {
                objects::check(&camadas).map_err(serde::de::Error::custom)?;
                Self::from_code(png).with_piece(camadas)
            }
        })
    }
}

#[test]
fn pictures_are_only_encoded_when_someone_saves() -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let img = RgbaImage::from_fn(40, 30, |x, y| image::Rgba([x as u8, y as u8, 7, 200]));
    let a = Picture::from_pixels(img.clone());
    assert!(a.valid() && !a.heavy() && a.code.get().is_none());
    let made = Arc::new(AtomicUsize::new(0));
    let (count, copy) = (made.clone(), img.clone());
    let b = Picture::later(true, move || {
        count.fetch_add(1, Relaxed);
        Some(copy)
    });
    assert!(b.heavy() && made.load(Relaxed) == 0);
    assert_eq!(a, b);
    assert_eq!(b.image()?.as_ref(), &img);
    assert!(!b.heavy() && made.load(Relaxed) == 1);
    let back: Picture = serde_json::from_str(&serde_json::to_string(&b)?)?;
    assert_eq!(back.image()?.as_ref(), &img);
    assert_eq!(back, a);
    b.settle();
    assert_eq!(b.image()?.as_ref(), &img);
    // Um PNG aberto é guardado como veio.
    let png = STANDARD.decode(a.code())?;
    assert_eq!(Picture::read(&png)?.code(), a.code());
    let mut spied = png[..33].to_vec();
    spied.extend([&[0, 0, 0, 4][..], b"eXIfMM\0*", &[0x19, 0xb1, 0x58, 0x8a]].concat());
    spied.extend(&png[33..]);
    let clean = Picture::read(&spied)?;
    assert_eq!(clean.image()?, a.image()?);
    assert!(
        !STANDARD
            .decode(clean.code())?
            .windows(4)
            .any(|w| w == b"eXIf")
    );
    assert!(!Picture::from_code("não é".into()).valid());
    Ok(())
}
