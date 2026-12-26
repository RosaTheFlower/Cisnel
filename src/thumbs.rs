// SPDX-License-Identifier: GPL-3.0-or-later
//! Miniaturas da tela de Início, feitas fora da janela para ela nunca esperar por um arquivo.
use crate::model::Doc;
use anyhow::{Context, Result, ensure};
use eframe::egui::{self, ColorImage, TextureHandle};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Lado maior, em pontos.
const SIDE: u32 = 420;
/// Trabalhos ao mesmo tempo.
const HANDS: usize = 2;

#[derive(Clone)]
pub struct Thumb {
    pub image: TextureHandle,
    /// Pede um fundo cinza, que mostra também o branco.
    pub clear: bool,
}
#[derive(Clone)]
enum State {
    Working,
    Ready(Thumb),
    Failed,
}
#[derive(Clone, Default)]
pub struct Thumbs(Arc<Mutex<HashMap<String, State>>>);
impl Thumbs {
    /// A miniatura, se já houver. Na primeira vez, põe para fazer.
    pub fn get(
        &self,
        ctx: &egui::Context,
        key: &str,
        make: impl FnOnce() -> Box<dyn FnOnce() -> Result<ColorImage> + Send>,
    ) -> Option<Thumb> {
        let mut list = self.0.lock().ok()?;
        match list.get(key) {
            Some(State::Ready(t)) => return Some(t.clone()),
            Some(_) => return None,
            None => {}
        }
        let busy = list
            .values()
            .filter(|s| matches!(s, State::Working))
            .count();
        if busy >= HANDS {
            return None;
        }
        list.insert(key.into(), State::Working);
        let (job, shared, key, ctx) = (make(), self.0.clone(), key.to_owned(), ctx.clone());
        std::thread::spawn(move || {
            // Um arquivo estragado fica sem miniatura e não derruba nada.
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            let state = match made {
                Ok(Ok(img)) => State::Ready(Thumb {
                    clear: needs_shade(&img),
                    image: ctx.load_texture("miniatura", img, egui::TextureOptions::LINEAR),
                }),
                _ => State::Failed,
            };
            if let Ok(mut list) = shared.lock() {
                list.insert(key, state);
            }
            ctx.request_repaint();
        });
        None
    }
    /// Solta as que ninguém mais mostra.
    pub fn keep(&self, wanted: impl Fn(&str) -> bool) {
        if let Ok(mut list) = self.0.lock() {
            list.retain(|k, s| wanted(k) || matches!(s, State::Working));
        }
    }
}
/// O branco sumiria no papel: um desenho vazado com partes claras pede fundo cinza.
fn needs_shade(img: &ColorImage) -> bool {
    if img.pixels.iter().all(|p| p.a() >= 250) {
        return false;
    }
    let seen = img.pixels.iter().filter(|p| p.a() > 128);
    let (mut all, mut light) = (0, 0);
    for p in seen {
        all += 1;
        light += usize::from(p.r().min(p.g()).min(p.b()) > 225);
    }
    light * 12 > all
}
fn small(img: &image::RgbaImage) -> ColorImage {
    let most = img.width().max(img.height()).max(1);
    let fit = |v: u32| (u64::from(v) * u64::from(SIDE) / u64::from(most)).max(1) as u32;
    let img = if most > SIDE {
        image::imageops::thumbnail(img, fit(img.width()), fit(img.height()))
    } else {
        img.clone()
    };
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}
/// A página sobre papel branco.
pub fn of_doc(doc: &Doc) -> Result<ColorImage> {
    let most = doc.size[0].max(doc.size[1]).max(1.);
    let dpi = (f64::from(SIDE) * 25.4 / most).ceil().clamp(10., 300.) as u32;
    let mut img = crate::output::pixels(doc, dpi)?;
    crate::convert::on_white(&mut img);
    Ok(small(&img))
}
pub fn of_file(path: &Path) -> Result<ColorImage> {
    ensure!(path.metadata()?.len() < 160_000_000, "Arquivo grande");
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    // Estes pedem um programa de fora, que demoraria e piscaria na tela.
    ensure!(!matches!(ext.as_str(), "eps" | "cdr"), "Sem prévia");
    if ext == "studio3"
        && let Ok(s) = crate::images::studio_preview(&std::fs::read(path)?, 100.)
        && let Some(data) = &s.raster
    {
        return Ok(small(&*data.image()?));
    }
    crate::convert::first_page(path, |page| match page {
        crate::convert::Page::Art(doc) => of_doc(&doc),
        crate::convert::Page::Photo(img, _) => {
            // PDF sem fundo é papel. SVG e PNG mostram a transparência.
            let mut img = img;
            if matches!(ext.as_str(), "pdf" | "ai") {
                crate::convert::on_white(&mut img);
            }
            Ok(small(&img))
        }
    })
}
/// Chave de um arquivo: muda quando ele é gravado de novo.
pub fn key(path: &Path) -> String {
    let when = path
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    format!("{when} {}", path.display())
}
pub fn job(path: PathBuf) -> Box<dyn FnOnce() -> Result<ColorImage> + Send> {
    Box::new(move || of_file(&path).with_context(|| path.display().to_string()))
}

#[test]
fn every_common_file_gets_a_picture() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let at = |name: &str| dir.path().join(name);
    let doc = Doc {
        size: [100., 50.],
        shapes: vec![crate::model::Shape::new(
            "Quadro",
            vec![crate::model::Bounds::between([10.; 2], [40.; 2]).rect()],
            [200, 0, 0],
        )],
        ..Doc::default()
    };
    for ext in ["cisnel", "svg", "pdf", "png", "dxf"] {
        std::fs::write(
            at(&format!("a.{ext}")),
            crate::output::encode(&doc, ext, 150)?,
        )?;
        let img = of_file(&at(&format!("a.{ext}")))?;
        assert!(
            img.size[0] > 40 && img.size[0] <= 420,
            "{ext} {:?}",
            img.size
        );
        let clear = img.pixels.iter().any(|p| p.a() < 250);
        assert_eq!(clear, matches!(ext, "svg" | "png"), "{ext}");
        assert!(!needs_shade(&img), "um quadro vermelho aparece no papel");
    }
    std::fs::write(at("ruim.png"), "nada")?;
    assert!(of_file(&at("ruim.png")).is_err());
    // A janela nunca espera: a primeira pergunta volta vazia e a miniatura aparece depois.
    let (ctx, list) = (egui::Context::default(), Thumbs::default());
    let file = at("a.png");
    assert!(list.get(&ctx, &key(&file), || job(file.clone())).is_none());
    for _ in 0..500 {
        if list.get(&ctx, &key(&file), || job(file.clone())).is_some() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    anyhow::bail!("a miniatura não chegou")
}
