// SPDX-License-Identifier: GPL-3.0-or-later
//! Copiar, recortar e colar, também de outros programas.
//! A cópia vai para o sistema como SVG. De fora entram imagens, arquivos de arte e SVG.
use crate::model::{Bounds, Doc, Shape, bounds};
use crate::{App, import, output};
use anyhow::{Context, Result};
use eframe::egui::{self, Event, Key};
use std::path::PathBuf;

/// Acima disso o sistema recebe só um aviso, e a cópia continua valendo aqui dentro.
const TEXT_LIMIT: usize = 4_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Edit {
    Cut,
    Copy,
    Paste,
}
/// Situação da área de transferência deste programa.
#[derive(Default)]
pub(crate) struct Clip {
    /// Texto que saiu daqui. Se ele ainda estiver no sistema, vale a cópia interna.
    sent: String,
    /// O texto ainda não foi entregue ao sistema.
    fresh: bool,
    /// Quantas vezes a mesma cópia já foi colada.
    times: u32,
    /// Colar já atendido, à espera de a tecla subir.
    pasted: bool,
    /// Teclas de colar que chegaram como teclas comuns.
    plain: bool,
}
/// O que veio de fora.
#[derive(Default)]
pub(crate) struct Outside {
    pub text: Option<String>,
    pub image: Option<image::RgbaImage>,
    pub files: Vec<PathBuf>,
}
impl Outside {
    pub(crate) fn read() -> Self {
        let Ok(mut system) = arboard::Clipboard::new() else {
            return Self::default();
        };
        let text = system.get_text().ok().filter(|t| !t.is_empty());
        let image = system.get_image().ok().and_then(|i| {
            image::RgbaImage::from_raw(i.width as u32, i.height as u32, i.bytes.into_owned())
        });
        let files = system.get().file_list().unwrap_or_default();
        Self { text, image, files }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.lines().eq(b.lines())
}

impl Clip {
    /// Pedidos de edição deste quadro. O sistema de janelas engole a tecla de colar
    /// quando não há texto, como em uma imagem copiada. Nesse caso ela só aparece ao subir.
    pub(crate) fn requests(&mut self, ctx: &egui::Context) -> Vec<Edit> {
        let mut out = vec![];
        ctx.input(|input| {
            for event in &input.events {
                match event {
                    Event::Cut => out.push(Edit::Cut),
                    Event::Copy => out.push(Edit::Copy),
                    Event::Paste(_) => {
                        // Segurar a tecla não cola várias vezes.
                        if !self.pasted {
                            out.push(Edit::Paste);
                        }
                        self.pasted = true;
                    }
                    Event::Key {
                        key: key @ (Key::V | Key::Paste | Key::Insert),
                        pressed,
                        modifiers,
                        ..
                    } => {
                        if *pressed {
                            self.plain = true;
                            continue;
                        }
                        let (pasted, plain) = (
                            std::mem::take(&mut self.pasted),
                            std::mem::take(&mut self.plain),
                        );
                        if !pasted && !plain && (*key != Key::Insert || modifiers.shift) {
                            out.push(Edit::Paste);
                        }
                    }
                    Event::WindowFocused(false) => {
                        (self.pasted, self.plain) = (false, false);
                    }
                    _ => {}
                }
            }
        });
        out
    }
}

impl App {
    pub(crate) fn clip_requests(&mut self, ctx: &egui::Context) {
        let requests = self.clip.requests(ctx);
        if requests.is_empty() || self.finder.open {
            return;
        }
        if self.background_open() {
            if requests.contains(&Edit::Paste)
                && !ctx.wants_keyboard_input()
                && let Some(image) = Outside::read().image
            {
                self.run(|a| a.background_paste(ctx, &image));
            }
            return;
        }
        if ctx.wants_keyboard_input() || self.inline.is_some() {
            return;
        }
        let editing = !self.workspace.library && !self.desktop.home;
        for request in requests {
            if self.arte.open && editing {
                self.studio_clip(request);
                continue;
            }
            match request {
                Edit::Paste => self.paste_any(),
                Edit::Copy if editing => self.copy(false),
                Edit::Cut if editing => self.copy(true),
                _ => {}
            }
        }
    }
    pub(crate) fn copy(&mut self, cut: bool) {
        let chosen = self.chosen();
        if chosen.is_empty() {
            return;
        }
        let doc = Doc {
            size: self.doc.size,
            shapes: chosen.clone(),
            ..Doc::default()
        };
        let mut text = output::svg(&doc);
        if text.len() > TEXT_LIMIT {
            text = format!(
                "Cisnel • {}",
                crate::ui::count(chosen.len(), "peça copiada", "peças copiadas")
            );
        }
        self.clip.sent = text;
        self.clip.fresh = true;
        self.clip.times = 0;
        self.clipboard = chosen;
        if cut {
            self.delete()
        }
    }
    /// Entrega ao sistema a cópia feita neste quadro.
    pub(crate) fn publish_copy(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.clip.fresh) {
            ctx.copy_text(self.clip.sent.clone());
        }
    }
    /// Cola o que foi copiado por último, aqui ou em outro programa.
    pub(crate) fn paste_any(&mut self) {
        let outside = Outside::read();
        self.run(|a| a.paste_from(outside));
    }
    fn paste_from(&mut self, outside: Outside) -> Result<()> {
        let editing = !self.workspace.library && !self.desktop.home;
        let own = outside
            .text
            .as_ref()
            .is_some_and(|text| same(text, &self.clip.sent));
        if own && !self.clipboard.is_empty() {
            if editing {
                self.paste_again();
            }
            return Ok(());
        }
        let art: Vec<_> = outside
            .files
            .into_iter()
            .filter(|p| {
                p.extension()
                    .is_some_and(|e| import::supported(&e.to_string_lossy()))
            })
            .collect();
        if !art.is_empty() {
            self.leave_home();
            for path in art {
                self.load_later(path, true)?;
            }
            return Ok(());
        }
        if let Some(image) = outside.image {
            self.leave_home();
            return self.paste_picture(&image);
        }
        if let Some(text) = &outside.text
            && let Some(start) = text.find("<svg")
            && (start == 0 || text.trim_start().starts_with('<'))
        {
            let mut names = Default::default();
            let mut items = import::svg_layers(text.as_bytes(), &self.fonts, &mut names)
                .context("O SVG copiado não abriu")?;
            self.leave_home();
            self.settle(&mut items);
            self.add(items, false);
            return Ok(());
        }
        if !editing {
            return Ok(());
        }
        if self.clipboard.is_empty() {
            self.message = "Nada para colar. Copie uma peça, uma imagem ou um SVG.".into();
        } else {
            self.paste_again();
        }
        Ok(())
    }
    /// Cada colagem sai um pouco adiante, para as cópias não se esconderem.
    fn paste_again(&mut self) {
        let mut items = self.clipboard.clone();
        let step = 5. * f64::from(self.clip.times % 20);
        items.iter_mut().for_each(|s| s.translate([step; 2]));
        self.clip.times += 1;
        self.paste(items);
    }
    fn leave_home(&mut self) {
        if self.desktop.home || self.workspace.library {
            self.desktop.home = false;
            self.workspace.library = false;
        }
    }
    fn paste_picture(&mut self, image: &image::RgbaImage) -> Result<()> {
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png)?;
        // Tamanho de tela, 96 pontos por polegada.
        let width = f64::from(image.width()) * 25.4 / 96.;
        let mut items = vec![crate::images::bitmap(
            png.get_ref(),
            width,
            "Imagem colada",
        )?];
        self.settle(&mut items);
        self.add(items, false);
        self.message = "Imagem colada no centro da página".into();
        Ok(())
    }
    /// Reduz ao que cabe na página e põe no centro, sem cobrir uma cópia igual.
    fn settle(&self, items: &mut [Shape]) {
        let Some(b) = bounds(&*items) else {
            return;
        };
        let [w, h] = b.size();
        let [pw, ph] = self.doc.size;
        let k = (pw * 0.9 / w.max(1e-6)).min(ph * 0.9 / h.max(1e-6)).min(1.);
        let c = b.center();
        let mut to = [pw / 2., ph / 2.];
        let taken = |to: [f64; 2]| {
            self.doc.shapes.iter().any(|s| {
                let o: Bounds = s.bbox();
                let (a, z) = (o.center(), o.size());
                (a[0] - to[0]).abs() < 0.1
                    && (a[1] - to[1]).abs() < 0.1
                    && (z[0] - w * k).abs() < 0.1
                    && (z[1] - h * k).abs() < 0.1
            })
        };
        for _ in 0..100 {
            if !taken(to) {
                break;
            }
            to = to.map(|v| v + 5.);
        }
        for s in items {
            s.transform(|p| std::array::from_fn(|i| (p[i] - c[i]) * k + to[i]));
            if k < 1. {
                s.appearance.width *= k as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, pressed: bool, modifiers: egui::Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }
    fn asks(clip: &mut Clip, events: Vec<Event>) -> Vec<Edit> {
        let ctx = egui::Context::default();
        let mut out = vec![];
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| out = clip.requests(ctx));
        out
    }
    fn app() -> App {
        let mut a = App::default();
        a.desktop.home = false;
        a
    }

    #[test]
    fn a_picture_arrives_only_when_the_key_goes_up() {
        let (ctrl, none) = (egui::Modifiers::CTRL, egui::Modifiers::NONE);
        let mut clip = Clip::default();
        // Com imagem, só a subida da tecla chega. O Ctrl pode já ter sido solto.
        assert_eq!(
            asks(&mut clip, vec![key(Key::V, false, none)]),
            [Edit::Paste]
        );
        // Com texto, chega o evento próprio e a subida não cola de novo.
        let events = vec![Event::Paste("a".into()), Event::Paste("a".into())];
        assert_eq!(asks(&mut clip, events), [Edit::Paste]);
        assert!(asks(&mut clip, vec![key(Key::V, false, ctrl)]).is_empty());
        // V sozinho escolhe a seta e não cola.
        let events = vec![key(Key::V, true, none), key(Key::V, false, none)];
        assert!(asks(&mut clip, events).is_empty());
        assert_eq!(
            asks(&mut clip, vec![Event::Cut, Event::Copy]),
            [Edit::Cut, Edit::Copy]
        );
    }

    #[test]
    fn the_last_copy_wins() -> Result<()> {
        let mut a = app();
        a.doc.shapes = vec![Shape::new(
            "R",
            vec![Bounds::between([10., 10.], [30., 20.]).rect()],
            crate::model::INK,
        )];
        a.sel = vec![0];
        a.copy(false);
        assert!(a.clip.fresh && a.clip.sent.contains("<svg"));
        let sent = a.clip.sent.replace('\n', "\r\n");
        a.paste_from(Outside {
            text: Some(sent),
            ..Default::default()
        })?;
        assert_eq!(a.doc.shapes.len(), 2);
        assert!(a.doc.shapes[1].raster.is_none());
        // Depois uma imagem é copiada em outro programa.
        let photo = image::RgbaImage::from_pixel(960, 480, image::Rgba([200, 10, 10, 255]));
        for n in 3..5 {
            a.paste_from(Outside {
                image: Some(photo.clone()),
                ..Default::default()
            })?;
            assert_eq!(a.doc.shapes.len(), n);
        }
        let [first, second] = [&a.doc.shapes[2], &a.doc.shapes[3]];
        assert!(first.raster.is_some());
        let size = first.bbox().size();
        assert!((size[0] - 254.).abs() < 0.01 && (size[1] - 127.).abs() < 0.01);
        let page = a.doc.size;
        assert!((first.bbox().center()[0] - page[0] / 2.).abs() < 0.01);
        assert!((second.bbox().center()[0] - page[0] / 2. - 5.).abs() < 0.01);
        a.history(true);
        assert_eq!(a.doc.shapes.len(), 3);
        // Sem nada novo no sistema, vale a cópia interna.
        a.paste_from(Outside::default())?;
        assert_eq!(a.doc.shapes.len(), 4);
        assert!(a.doc.shapes[3].raster.is_none());
        // A segunda cópia da mesma peça não cobre a primeira.
        let [one, two] = [1, 3].map(|i| a.doc.shapes[i].bbox().min[0]);
        assert!((two - one - 5.).abs() < 0.01);
        Ok(())
    }

    #[test]
    fn svg_text_and_large_pictures_fit_the_page() -> Result<()> {
        let mut a = app();
        let text = r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="20mm" viewBox="0 0 50 20"><path d="M0 0H50V20H0Z"/></svg>"#;
        a.paste_from(Outside {
            text: Some(text.into()),
            ..Default::default()
        })?;
        assert_eq!(a.doc.shapes.len(), 1);
        assert!((a.doc.shapes[0].bbox().size()[0] - 50.).abs() < 0.1);
        let photo = image::RgbaImage::from_pixel(4000, 2000, image::Rgba([1, 2, 3, 255]));
        a.desktop.home = true;
        a.paste_from(Outside {
            image: Some(photo),
            ..Default::default()
        })?;
        assert!(!a.desktop.home);
        let page = Bounds::between([0., 0.], a.doc.size);
        let b = a.doc.shapes[1].bbox();
        assert!(page.contains(b.min) && page.contains(b.max));
        Ok(())
    }

    #[test]
    fn copied_art_files_are_inserted() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("foto.png");
        image::RgbaImage::from_pixel(20, 10, image::Rgba([9, 9, 9, 255])).save(&file)?;
        let mut a = app();
        a.paste_from(Outside {
            files: vec![dir.path().join("lista.txt"), file],
            ..Default::default()
        })?;
        assert_eq!(a.doc.shapes.len(), 1);
        assert!(a.doc.shapes[0].raster.is_some());
        Ok(())
    }
}
