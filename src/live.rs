// SPDX-License-Identifier: GPL-3.0-or-later
//! Mudanças na hora: mexeu no controle, o desenho muda. Enquanto a mesma seleção continua,
//! cada valor novo parte do desenho de antes, e tudo vale um passo só do histórico.
use super::*;
use crate::picture::Picture;
use crate::shell::edit_sections::bar;

/// Lado da cópia pequena usada durante o arraste.
const SMALL: u32 = 900;
/// Acima disso, uma conta sem imagem espera o botão do mouse subir.
const SLOW: f32 = 0.12;

#[derive(Default)]
pub(crate) struct Live {
    now: Option<Session>,
    /// A conta em curso não abre passos no histórico.
    running: bool,
}
struct Session {
    key: &'static str,
    tab: Arc<()>,
    base: Arc<Doc>,
    base_sel: Vec<usize>,
    /// O que a última conta deixou. Se o desenho mudou desde então, a sessão recomeça.
    made: Doc,
    sel: Vec<usize>,
    /// O desenho de partida com as imagens grandes reduzidas.
    light: Option<Doc>,
    /// Falta refazer com as imagens inteiras.
    pending: bool,
    cost: f32,
    error: Option<String>,
}
fn small(data: &Arc<Picture>) -> Option<Arc<Picture>> {
    let img = data.image().ok()?;
    let most = img.width().max(img.height());
    if most <= SMALL {
        return None;
    }
    let side = |v: u32| (v * SMALL / most).max(1);
    let out = image::imageops::thumbnail(&*img, side(img.width()), side(img.height()));
    Some(Arc::new(Picture::from_pixels(out)))
}
/// A peça com a imagem reduzida, para uma conta que se repete durante o arraste.
pub(crate) fn lighter(s: &Shape) -> Shape {
    let mut s = s.clone();
    for data in [&mut s.raster, &mut s.undyed].into_iter().flatten() {
        if let Some(less) = small(data) {
            *data = less;
        }
    }
    s
}
impl Live {
    pub fn running(&self) -> bool {
        self.running
    }
    /// Outra mudança entrou no desenho.
    pub fn end(&mut self) {
        self.now = None;
    }
}
impl App {
    /// A última mudança do desenho é deste painel, e a seleção é a mesma.
    pub(crate) fn live_on(&self, key: &str) -> bool {
        self.live.now.as_ref().is_some_and(|l| {
            l.key == key && l.sel == self.sel && Arc::ptr_eq(&l.tab, &self.tab_token)
        })
    }
    /// Refaz a mudança quando `moved`. `run` sempre recebe o desenho de antes dela.
    pub(crate) fn live(
        &mut self,
        key: &'static str,
        moved: bool,
        run: impl FnOnce(&mut App) -> Result<()>,
    ) {
        let on = self.live_on(key);
        let due = on && self.live.now.as_ref().is_some_and(|l| l.pending) && !self.pressing;
        if !moved && !due {
            return;
        }
        let valid = on && self.live.now.as_ref().is_some_and(|l| l.made == self.doc);
        if !valid {
            self.checkpoint();
            self.live.now = Some(Session {
                key,
                tab: self.tab_token.clone(),
                base: Arc::new(self.doc.clone()),
                base_sel: self.sel.clone(),
                made: self.doc.clone(),
                sel: self.sel.clone(),
                light: None,
                pending: false,
                cost: 0.,
                error: None,
            });
        }
        let Some(mut l) = self.live.now.take() else {
            return;
        };
        if self.pressing && l.light.is_none() {
            let mut doc = (*l.base).clone();
            let mut any = false;
            for &i in &l.base_sel {
                let s = &mut doc.shapes[i];
                for data in [&mut s.raster, &mut s.undyed].into_iter().flatten() {
                    if let Some(less) = small(data) {
                        *data = less;
                        any = true;
                    }
                }
            }
            l.light = any.then_some(doc);
        }
        let light = l.light.as_ref().filter(|_| self.pressing).cloned();
        if self.pressing && light.is_none() && l.cost > SLOW {
            l.pending = true;
            self.live.now = Some(l);
            return;
        }
        let reduced = light.is_some();
        let before = std::mem::replace(&mut self.doc, light.unwrap_or_else(|| (*l.base).clone()));
        self.sel.clone_from(&l.base_sel);
        self.live.running = true;
        let start = std::time::Instant::now();
        let done = run(self);
        self.live.running = false;
        if !reduced {
            l.cost = start.elapsed().as_secs_f32();
        }
        l.error = done.err().map(|e| crate::plain::explain(&e));
        if l.error.is_some() {
            self.doc = (*l.base).clone();
            self.sel.clone_from(&l.base_sel);
        } else if l.pending && !reduced && before.shapes.len() == self.doc.shapes.len() {
            // A imagem inteira leva um instante para chegar à tela. Até lá fica a reduzida.
            for (old, new) in before.shapes.iter().zip(&self.doc.shapes) {
                if let (Some(old), Some(new)) = (&old.raster, &new.raster)
                    && !Arc::ptr_eq(old, new)
                {
                    self.images.stand_in(new, old);
                }
            }
        }
        l.pending = reduced;
        l.made = self.doc.clone();
        l.sel.clone_from(&self.sel);
        self.live.now = Some(l);
    }
    /// As peças de antes da mudança, ou a seleção quando não há mudança em curso.
    pub(crate) fn live_source(&self, key: &str) -> Vec<Shape> {
        match self.live.now.as_ref().filter(|_| self.live_on(key)) {
            Some(l) => (l.base_sel.iter())
                .map(|&i| l.base.shapes[i].clone())
                .collect(),
            None => self.chosen(),
        }
    }
    /// Volta ao desenho de antes. Devolve se havia o que desfazer.
    pub(crate) fn live_cancel(&mut self, key: &str) -> bool {
        if !self.live_on(key) {
            return false;
        }
        let Some(l) = self.live.now.take() else {
            return false;
        };
        self.undo.pop_if(|last| **last == *l.base);
        self.doc = Arc::unwrap_or_clone(l.base);
        self.sel = l.base_sel;
        self.held = false;
        true
    }
    /// Um botão que cria algo. Depois do clique, mexer nos controles refaz o que foi criado.
    pub(crate) fn go_live(
        &mut self,
        ui: &mut egui::Ui,
        key: &'static str,
        label: &str,
        enabled: bool,
        moved: bool,
        run: impl FnOnce(&mut App) -> Result<()>,
    ) {
        let on = self.live_on(key);
        let start = bar(ui, label, enabled).clicked();
        if start {
            self.live.end();
        }
        self.live(key, start || on && moved, run);
        if self.live_on(key) {
            self.live_foot(ui, key);
        }
    }
    /// O erro da última conta e o botão de voltar atrás. Devolve se a pessoa cancelou.
    pub(crate) fn live_foot(&mut self, ui: &mut egui::Ui, key: &str) -> bool {
        let on = self.live_on(key);
        if on && let Some(e) = self.live.now.as_ref().and_then(|l| l.error.as_ref()) {
            ui.colored_label(theme::t(ui).erro, e);
        }
        ui.add_space(2.);
        bar(ui, "Cancelar", on)
            .on_hover_text("Volta ao desenho de antes desta mudança")
            .clicked()
            && self.live_cancel(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::default();
        for x in [10., 60.] {
            let b = Bounds::between([x, 10.], [x + 20., 30.]);
            app.doc.shapes.push(Shape::new("Q", vec![b.rect()], INK));
        }
        app.sel = vec![0];
        app
    }
    fn wide(app: &mut App, k: f64) -> Result<()> {
        ensure!(k > 0., "Largura inválida");
        app.change(|s| s.transform(|p| [10. + (p[0] - 10.) * k, p[1]]));
        Ok(())
    }
    #[test]
    fn every_value_starts_from_the_same_drawing_and_is_one_step() {
        let mut app = app();
        let before = app.doc.clone();
        for k in [2., 3., 1.5] {
            app.live("largura", true, |a| wide(a, k));
            assert_eq!(app.doc.shapes[0].bbox().size()[0], 20. * k);
            assert_eq!(app.undo.len(), 1);
        }
        app.live("largura", false, |_| panic!("nada mudou"));
        // Um valor impossível volta ao começo e avisa, sem encerrar.
        app.live("largura", true, |a| wide(a, -1.));
        assert!(app.doc == before && app.live_on("largura"));
        app.live("largura", true, |a| wide(a, 2.));
        app.history(true);
        assert!(app.doc == before && !app.live_on("largura"));
    }
    #[test]
    fn cancel_returns_and_other_changes_end_the_session() {
        let mut app = app();
        let before = app.doc.clone();
        app.live("largura", true, |a| wide(a, 2.));
        assert!(app.live_cancel("largura"));
        assert!(app.doc == before && app.undo.is_empty() && app.sel == [0]);
        app.live("largura", true, |a| wide(a, 2.));
        app.change(|s| s.translate([5., 0.]));
        assert!(!app.live_on("largura") && !app.live_cancel("largura"));
        app.live("largura", true, |a| wide(a, 2.));
        assert_eq!(app.undo.len(), 3);
        // Outra seleção começa do zero.
        app.sel = vec![1];
        assert!(!app.live_on("largura"));
    }
    #[test]
    fn a_big_picture_is_reduced_only_while_dragging() -> Result<()> {
        let mut app = app();
        let img = image::RgbaImage::from_pixel(1800, 900, image::Rgba([9, 8, 7, 255]));
        let frame = Bounds::between([0.; 2], [180., 90.]);
        app.doc.shapes[0] = crate::images::raster_shape(&app.doc.shapes[0], &img, frame)?;
        let size = |a: &App| a.doc.shapes[0].raster.as_ref().unwrap().size();
        let gray = |a: &mut App| {
            let effect = crate::image_effects::Effect {
                kind: 4,
                values: [100., 0., 0.],
            };
            let s = effect.apply(&a.doc.shapes[0])?;
            a.replace(vec![s]);
            Ok(())
        };
        app.pressing = true;
        app.live("efeito", true, gray);
        assert_eq!(size(&app), Some([900, 450]));
        app.live("efeito", false, |_| panic!("ainda arrastando"));
        app.pressing = false;
        app.live("efeito", false, gray);
        assert_eq!(size(&app), Some([1800, 900]));
        assert_eq!(app.undo.len(), 1);
        app.live("efeito", false, |_| panic!("já está inteira"));
        Ok(())
    }
}
