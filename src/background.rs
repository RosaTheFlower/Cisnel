// SPDX-License-Identifier: GPL-3.0-or-later
//! Remover fundo: ferramenta própria do Cisnel para recortar a figura de uma foto.
//!
//! Este arquivo cuida da janela, das tarefas em segundo plano e do resultado na página.
//! A tela fica em `background_panel.rs` e `background_canvas.rs`. O cálculo fica em
//! `background_mask.rs` (automático), `background_matte.rs` (beiradas) e
//! `background_recipe.rs` (soma dos métodos e acabamento).
#[path = "background_canvas.rs"]
mod canvas;
#[path = "background_color.rs"]
mod color;
#[path = "background_flat.rs"]
mod flat;
#[path = "background_flow.rs"]
mod flow;
#[path = "background_mask.rs"]
mod mask;
#[path = "background_matte.rs"]
mod matte;
#[cfg(feature = "rede-neural")]
#[path = "background_net.rs"]
mod net;
/// Sem a rede neural, todo recorte automático parte das cores da moldura.
#[cfg(not(feature = "rede-neural"))]
mod net {
    pub const READY: bool = false;
    #[derive(Clone)]
    pub struct Prior;
    impl Prior {
        pub fn at(&self, _: (u32, u32), w: usize, h: usize) -> Vec<f32> {
            vec![1.; w * h]
        }
    }
    pub fn find(
        _: &image::RgbaImage,
        _: Option<[f32; 4]>,
        _: &super::mask::Watch,
    ) -> Option<Option<Prior>> {
        Some(None)
    }
}
#[path = "background_panel.rs"]
mod panel;
#[path = "background_recipe.rs"]
mod recipe;
#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;
#[path = "background_view.rs"]
mod view;

use super::*;
use egui::{Rect, TextureHandle, pos2, vec2};
use image::RgbaImage;
use mask::{Stroke, Watch};
use recipe::{Edit, Engine, Output, Picked, Recipe, Wand};
use std::thread::JoinHandle;
use view::{Backdrop, Camera, Scene};

/// Acima disso a memória não dá conta com folga.
const MAX_PIXELS: u64 = 120_000_000;

#[derive(Default)]
pub struct State {
    session: Option<Box<Session>>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Tab {
    #[default]
    Automatic,
    Color,
    Wand,
    Brush,
    Finish,
    Outline,
}
impl Tab {
    const ALL: [Self; 6] = [
        Self::Automatic,
        Self::Color,
        Self::Wand,
        Self::Brush,
        Self::Finish,
        Self::Outline,
    ];
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "Automático",
            Self::Color => "Tirar cores",
            Self::Wand => "Varinha",
            Self::Brush => "Pincel",
            Self::Finish => "Acabamento",
            Self::Outline => "Contorno de corte",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    Keep,
    Erase,
    Area,
}
struct Brush {
    size: f32,
    hardness: f32,
    mark: Mark,
}
/// Peça da página que recebe o resultado.
#[derive(Clone)]
struct Target {
    index: usize,
    raster: Arc<crate::picture::Picture>,
    shape: Shape,
}
struct Picture {
    /// A foto e as cópias reduzidas à metade, para a prévia.
    sizes: Arc<Vec<RgbaImage>>,
    /// Desenho ou logotipo em fundo liso.
    art: bool,
}
type Loaded = Result<Picture>;
struct Render {
    recipe: Recipe,
    watch: Arc<Watch>,
    worker: JoinHandle<(Engine, Option<Output>)>,
}
#[derive(Clone, Debug, PartialEq)]
enum Finish {
    Replace,
    Copy,
    Save(PathBuf),
    Outline,
}
struct Done {
    raster: Option<Arc<crate::picture::Picture>>,
    outline: Option<Shape>,
}
struct Session {
    name: String,
    target: Option<Target>,
    loading: Option<JoinHandle<Loaded>>,
    photo: Option<Arc<Vec<RgbaImage>>>,
    engine: Option<Engine>,
    render: Option<Render>,
    finish: Option<(Finish, JoinHandle<Result<Done>>)>,
    recipe: Recipe,
    /// Receita com que a imagem abriu.
    first: Recipe,
    /// Receita do resultado que está na tela.
    shown: Option<Recipe>,
    output: Option<Arc<Output>>,
    undo: Vec<Recipe>,
    redo: Vec<Recipe>,
    /// Um arrasto de controle vale por um só passo de desfazer.
    adjusting: bool,
    /// Botão desfazer (`true`) ou refazer apertado neste quadro.
    step: Option<bool>,
    tab: Tab,
    brush: Brush,
    wand: Wand,
    manual: Color,
    camera: Option<Camera>,
    backdrop: Backdrop,
    backdrop_color: Color,
    compare: Option<f32>,
    sliding: bool,
    stroke: Option<Stroke>,
    area: Option<[egui::Pos2; 2]>,
    texture: Option<(ViewKey, TextureHandle)>,
    version: u64,
    offset: f64,
    outer: bool,
    with_cut: bool,
    leaving: bool,
    /// Painel recolhido, para a foto ocupar a janela toda.
    folded: bool,
    error: Option<String>,
}
#[derive(PartialEq)]
struct ViewKey {
    version: u64,
    camera: Camera,
    size: Vec2,
    density: f32,
    backdrop: (Backdrop, Color, Option<Color>),
    compare: Option<f32>,
    strokes: Vec<Stroke>,
    hints: Vec<Stroke>,
    around: Color,
}

fn load(bytes: Vec<u8>) -> Loaded {
    use image::ImageDecoder;
    let reader = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format()?;
    let (w, h) = reader.into_dimensions().context("Imagem inválida")?;
    ensure!(
        u64::from(w) * u64::from(h) <= MAX_PIXELS,
        "Imagem grande demais: {w} × {h}. O limite é de 120 milhões de pixels."
    );
    ensure!(w >= 4 && h >= 4, "Imagem pequena demais");
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()?
        .into_decoder()?;
    // Foto de celular guarda o giro à parte.
    let turn = decoder.orientation()?;
    let mut picture = image::DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(turn);
    let photo = picture.into_rgba8();
    let art = mask::flat_art(&photo);
    Ok(Picture {
        sizes: Arc::new(recipe::halves(photo)),
        art,
    })
}

impl Session {
    fn new(name: String) -> Self {
        Self {
            name,
            target: None,
            loading: None,
            photo: None,
            engine: None,
            render: None,
            finish: None,
            recipe: Recipe::default(),
            first: Recipe::default(),
            folded: false,
            shown: None,
            output: None,
            undo: vec![],
            redo: vec![],
            adjusting: false,
            step: None,
            tab: Tab::Automatic,
            brush: Brush {
                size: 40.,
                hardness: 80.,
                mark: Mark::Keep,
            },
            wand: Wand {
                at: [0; 2],
                tolerance: 12.,
                linked: true,
                keep: false,
            },
            manual: [255; 3],
            camera: None,
            backdrop: Backdrop::Checker,
            backdrop_color: [166, 63, 126],
            compare: None,
            sliding: false,
            stroke: None,
            area: None,
            texture: None,
            version: 0,
            offset: 2.,
            outer: true,
            with_cut: true,
            leaving: false,
            error: None,
        }
    }
    fn start_loading(
        &mut self,
        ctx: Option<&egui::Context>,
        read: impl FnOnce() -> Result<Vec<u8>> + Send + 'static,
    ) {
        let ctx = ctx.cloned();
        self.loading = Some(std::thread::spawn(move || {
            let result = read().and_then(load);
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
            result
        }));
    }
    fn load_file(&mut self, ctx: Option<&egui::Context>, path: PathBuf) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let old = std::mem::replace(self, Self::new(name.to_string()));
        old.stop();
        self.start_loading(ctx, move || {
            ensure!(fs::metadata(&path)?.len() < 300_000_000, "Limite de 300 MB");
            Ok(fs::read(&path)?)
        });
    }
    fn load_pixels(&mut self, ctx: &egui::Context, image: &image::RgbaImage) -> Result<()> {
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png)?;
        let old = std::mem::replace(self, Self::new("Imagem colada".into()));
        old.stop();
        self.start_loading(Some(ctx), move || Ok(png.into_inner()));
        Ok(())
    }
    fn size(&self) -> [usize; 2] {
        self.photo
            .as_ref()
            .map_or([1; 2], |p| [p[0].width() as usize, p[0].height() as usize])
    }
    /// Quantos pixels da imagem valem um passo dos controles de tamanho.
    fn unit(&self) -> f32 {
        let [w, h] = self.size();
        (w.max(h) as f32 / 1000.).max(0.25)
    }
    fn stop(&self) {
        if let Some(r) = &self.render {
            r.watch
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
    /// O resultado na tela corresponde às escolhas atuais.
    fn current(&self) -> bool {
        self.shown.as_ref() == Some(&self.recipe.cutting())
    }
    fn busy(&self) -> bool {
        self.loading.is_some() || self.render.is_some() || self.finish.is_some()
    }
    /// Recebe o que terminou e começa o próximo cálculo.
    fn advance(&mut self, ctx: &egui::Context) {
        if self.loading.as_ref().is_some_and(|t| t.is_finished()) {
            match self.loading.take().unwrap().join() {
                Ok(Ok(Picture { sizes: photo, art })) => {
                    self.recipe.hints.art = art && net::READY;
                    if art {
                        // Em um logotipo a mancha pequena é um ponto do i ou um acento.
                        self.recipe.islands = 0.;
                    }
                    self.first = self.recipe.clone();
                    // O recorte que roda sozinho ao abrir também é um passo: desfazer volta
                    // para a imagem inteira.
                    self.undo = vec![Recipe {
                        automatic: false,
                        ..self.recipe.clone()
                    }];
                    self.engine = Some(Engine::new(Arc::new(photo[0].clone())));
                    if mask::already_clear(&photo[0]) {
                        self.recipe.automatic = false;
                        self.undo.clear();
                        self.error =
                            Some("Esta imagem já tem fundo transparente. Use as cores ou os pincéis para tirar mais.".into());
                    }
                    self.photo = Some(photo);
                    self.version += 1;
                }
                Ok(Err(e)) => self.error = Some(crate::plain::explain(&e)),
                Err(_) => self.error = Some("Não foi possível abrir a imagem.".into()),
            }
        }
        // Com o controle na mão, um resultado um pouco atrasado ainda ajuda a ver.
        let live = ctx.input(|i| i.pointer.any_down());
        let wanted = self.recipe.cutting();
        if self.render.as_ref().is_some_and(|r| r.worker.is_finished()) {
            let r = self.render.take().unwrap();
            match r.worker.join() {
                Ok((engine, output)) => {
                    self.engine = Some(engine);
                    if let Some(output) = output
                        && (r.recipe == wanted || live)
                    {
                        self.output = Some(Arc::new(output));
                        self.shown = Some(r.recipe);
                        self.version += 1;
                    }
                }
                Err(_) => {
                    self.error =
                        Some("O cálculo falhou. O recorte voltou ao passo anterior.".into());
                    self.engine = self
                        .photo
                        .as_ref()
                        .map(|p| Engine::new(Arc::new(p[0].clone())));
                    self.recipe = self.shown.clone().unwrap_or(Recipe {
                        automatic: false,
                        ..Default::default()
                    });
                }
            }
        }
        if let Some(r) = &self.render
            && !live
            && !r.recipe.same_automatic(&wanted)
        {
            self.stop();
        }
        if self.render.is_none()
            && self.finish.is_none()
            && !self.current()
            && let Some(mut engine) = self.engine.take()
        {
            let recipe = self.recipe.cutting();
            let watch = Arc::new(Watch::default());
            let (job, flag, ctx) = (recipe.clone(), watch.clone(), ctx.clone());
            self.render = Some(Render {
                recipe,
                watch,
                worker: std::thread::spawn(move || {
                    let output = engine.render(&job, &flag);
                    ctx.request_repaint();
                    (engine, output)
                }),
            });
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }
    /// Desiste do cálculo e volta ao último recorte pronto.
    fn give_up(&mut self) {
        self.stop();
        let next = self.shown.clone().unwrap_or(Recipe {
            automatic: false,
            ..self.recipe.clone()
        });
        self.recipe = Recipe {
            fill: self.recipe.fill,
            ..next
        };
    }
    /// Guarda `old` se as escolhas mudaram.
    fn record(&mut self, old: Recipe, held: bool) {
        if old != self.recipe {
            if !self.adjusting {
                self.undo.push(old);
                if self.undo.len() > 200 {
                    self.undo.remove(0);
                }
            }
            self.redo.clear();
            self.adjusting = held;
            self.leaving = false;
        }
        if !held {
            self.adjusting = false;
        }
    }
    fn history(&mut self, back: bool) {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        if let Some(next) = from.pop() {
            to.push(std::mem::replace(&mut self.recipe, next));
        }
        self.stroke = None;
        self.adjusting = false;
        self.leaving = false;
    }
    /// Calcula o arquivo final fora da tela.
    fn finish(&mut self, ctx: Option<&egui::Context>, what: Finish, page: Pt, color: Color) {
        let (Some(photo), Some(output)) = (self.photo.clone(), self.output.clone()) else {
            return;
        };
        let (frame, fill, ctx) = (self.frame(page), self.recipe.fill, ctx.cloned());
        let (offset, outer) = (self.offset, self.outer);
        let draw = what != Finish::Outline || self.with_cut || self.target.is_none();
        let kind = what.clone();
        let worker = std::thread::spawn(move || {
            let work = || -> Result<Done> {
                let outline = if kind == Finish::Outline {
                    let size = [photo[0].width() as usize, photo[0].height() as usize];
                    Some(recipe::outline(
                        &output.mask,
                        size,
                        &frame,
                        offset,
                        outer,
                        color,
                    )?)
                } else {
                    ensure!(
                        output.mask.iter().any(|v| *v > 0),
                        "O recorte tirou a imagem inteira. Mantenha uma parte dela."
                    );
                    None
                };
                let encode = || -> Result<Arc<crate::picture::Picture>> {
                    let Some(fill) = fill else {
                        return images::encode_pixels(&output.cut[0]);
                    };
                    let mut cut = output.cut[0].clone();
                    recipe::fill_removed(&photo[0], &mut cut, fill);
                    images::encode_pixels(&cut)
                };
                let raster = if let Finish::Save(path) = &kind {
                    let mut cut = output.cut[0].clone();
                    if let Some(fill) = fill {
                        recipe::fill_removed(&photo[0], &mut cut, fill);
                    }
                    let mut png = std::io::Cursor::new(vec![]);
                    cut.write_to(&mut png, image::ImageFormat::Png)?;
                    write_atomic(path, png.get_ref())?;
                    None
                } else if draw {
                    Some(encode()?)
                } else {
                    None
                };
                Ok(Done { raster, outline })
            };
            let result = work();
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
            result
        });
        self.finish = Some((what, worker));
    }
    /// Quadro da imagem na página. Foto de arquivo entra centralizada.
    fn frame(&self, page: Pt) -> model::Path {
        if let Some(t) = &self.target {
            return t.shape.paths[0].clone();
        }
        let [w, h] = self.size().map(|v| v as f64);
        let k = (page[0] * 0.65 / w).min(page[1] * 0.65 / h);
        let (w, h) = (w * k, h * k);
        let min = [(page[0] - w) / 2., (page[1] - h) / 2.];
        Bounds {
            min,
            max: [min[0] + w, min[1] + h],
        }
        .rect()
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

impl App {
    /// Abre a ferramenta na imagem selecionada, ou vazia para escolher um arquivo.
    pub fn open_background_remover(&mut self) {
        let index = self
            .sel
            .iter()
            .copied()
            .find(|&i| self.doc.shapes.get(i).is_some_and(|s| s.raster.is_some()));
        let mut session = Session::new(String::new());
        if let Some(index) = index {
            let shape = self.doc.shapes[index].clone();
            let raster = shape.raster.clone().unwrap();
            session.name = shape.name.clone();
            let data = raster.clone();
            session.target = Some(Target {
                index,
                raster,
                shape,
            });
            session.start_loading(None, move || {
                use base64::{Engine, engine::general_purpose::STANDARD};
                Ok(STANDARD.decode(data.as_bytes())?)
            });
        }
        self.gesture = None;
        self.background.session = Some(Box::new(session));
    }
    pub fn background_open(&self) -> bool {
        self.background.session.is_some()
    }
    /// Imagem copiada em outro programa, com a ferramenta aberta.
    pub(crate) fn background_paste(
        &mut self,
        ctx: &egui::Context,
        image: &image::RgbaImage,
    ) -> Result<()> {
        match &mut self.background.session {
            Some(session) if session.finish.is_none() => session.load_pixels(ctx, image),
            _ => Ok(()),
        }
    }
    /// Arquivos soltos na janela. Com a ferramenta aberta, a imagem vai para ela.
    pub fn background_drop(&mut self, ctx: &egui::Context) -> Vec<egui::DroppedFile> {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        let Some(session) = &mut self.background.session else {
            return files;
        };
        if session.finish.is_none()
            && let Some(path) = files.into_iter().find_map(|f| f.path)
        {
            session.load_file(Some(ctx), path);
        }
        vec![]
    }
    pub fn background_window(&mut self, ctx: &egui::Context) {
        let Some(mut session) = self.background.session.take() else {
            return;
        };
        if session.finish.as_ref().is_some_and(|f| f.1.is_finished()) {
            let (what, worker) = session.finish.take().unwrap();
            let result = worker
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Não foi possível gerar a imagem.")));
            match result {
                Ok(done) => {
                    if !self.place_background(&mut session, &what, done) {
                        return;
                    }
                }
                Err(e) => session.error = Some(crate::plain::explain(&e)),
            }
        }
        session.advance(ctx);
        match session.show(ctx) {
            Some(panel::Command::Close) => return,
            Some(panel::Command::Pick) => {
                let file = rfd::FileDialog::new()
                    .add_filter(
                        "Imagens",
                        &["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"],
                    )
                    .pick_file();
                if let Some(path) = file {
                    session.load_file(Some(ctx), path);
                }
            }
            Some(panel::Command::Finish(what)) => {
                session.finish(Some(ctx), what, self.doc.size, self.color);
            }
            None => {}
        }
        self.background.session = Some(session);
    }
    /// Leva o resultado à página. Devolve `true` se a ferramenta continua aberta.
    fn place_background(&mut self, session: &mut Session, what: &Finish, done: Done) -> bool {
        if let Finish::Save(path) = what {
            session.error = Some(format!("Salvo em {}", path.display()));
            return true;
        }
        let page = self.doc.size;
        // A peça pode ter mudado de lugar na lista; a imagem dela identifica.
        let index = session.target.as_ref().and_then(|t| {
            let same = |s: &Shape| s.raster.as_ref().is_some_and(|r| Arc::ptr_eq(r, &t.raster));
            if self.doc.shapes.get(t.index).is_some_and(same) {
                return Some(t.index);
            }
            self.doc.shapes.iter().position(same)
        });
        let mut base = session.target.as_ref().map_or_else(
            || {
                let mut s = Shape::new(&session.name, vec![session.frame(page)], INK);
                s.action = Action::Print;
                s.layer = self.layer;
                s
            },
            |t| t.shape.clone(),
        );
        self.checkpoint();
        let mut at = index;
        if let Some(raster) = done.raster {
            match index {
                Some(i) if *what != Finish::Copy => self.doc.shapes[i].raster = Some(raster),
                _ => {
                    base.raster = Some(raster);
                    base.locked = false;
                    base.hidden = false;
                    if *what == Finish::Copy && index.is_some() {
                        base.name = format!("{} • sem fundo", base.name);
                        base.group = 0;
                        base.subgroups.clear();
                        base.translate([5.; 2]);
                    }
                    let i = index.map_or(self.doc.shapes.len(), |i| i + 1);
                    self.doc.shapes.insert(i, base.clone());
                    at = Some(i);
                }
            }
            self.images.calibration = None;
        }
        if let Some(mut line) = done.outline {
            line.layer = at.map_or(self.layer, |i| self.doc.shapes[i].layer);
            let i = at.map_or(self.doc.shapes.len(), |i| i + 1);
            self.doc.shapes.insert(i, line);
            at = Some(i);
        }
        self.sel = at.into_iter().collect();
        self.tool = Tool::Select;
        self.util.magnet = None;
        self.message = match what {
            Finish::Outline => "Contorno de corte criado",
            Finish::Copy => "Cópia sem fundo inserida",
            _ => "Fundo removido",
        }
        .into();
        false
    }
}
/// Chance de cada ponto ser da figura principal, de 0 a 1. Usada pela seleção do Avançado.
pub(crate) fn subject(photo: &image::RgbaImage) -> Option<Vec<f32>> {
    let (w, h) = photo.dimensions();
    let found = net::find(photo, None, &Watch::default())??;
    Some(found.at((w, h), w as usize, h as usize))
}
