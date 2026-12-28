// SPDX-License-Identifier: GPL-3.0-or-later
//! Aba Avançado: estado, ferramentas, teclado e ações sobre a prancheta.
use super::brush::Brush;
use super::effects::Kind;
use super::pixels::{Area, Pixels};
use super::select::{Mode, Selection};
use super::stage::Stage;
use super::trial::What;
use super::turn::Turn;
use super::view::Gesture;
use super::{Art, DPI, Layer, Mask, compose, fill, objects};
use crate::clip::{Edit, Outside};
use crate::icons::Icon;
use crate::model::{Doc, Pt, Shape};
use crate::rails::{self, Grid};
use crate::shell::command_bar::{command_icon, divider, row, strip};
use crate::theme::{self, t};
use crate::ui::Check;
use crate::{App, board_map, import, output};
use anyhow::{Context, Result, ensure};
use eframe::egui::{self, Frame, Key, Rect, Sense, Stroke, Ui, Vec2, vec2};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    Move,
    Rect,
    Oval,
    Lasso,
    Poly,
    Magnet,
    Wand,
    Quick,
    Crop,
    Dropper,
    Brush,
    Past,
    Eraser,
    Magic,
    Match,
    Bucket,
    Gradient,
    Spot,
    Heal,
    RedEye,
    Stamp,
    Smudge,
    Liquify,
    Blur,
    Sharpen,
    Dodge,
    Burn,
    Sponge,
    Text,
    Shape,
}
/// Ferramenta, desenho, nome e tecla.
type Item = (Tool, Icon, &'static str, Option<Key>);
/// Casas da barra. Cada uma guarda as variações de uma ferramenta.
#[rustfmt::skip]
pub(super) const GROUPS: [&[Item]; 16] = [
    &[(Tool::Move, Icon::Move, "Mover camada", Some(Key::V))],
    &[
        (Tool::Rect, Icon::Marquee, "Seleção retangular", Some(Key::M)),
        (Tool::Oval, Icon::MarqueeOval, "Seleção oval", Some(Key::O)),
    ],
    &[
        (Tool::Lasso, Icon::Lasso, "Laço", Some(Key::L)),
        (Tool::Poly, Icon::PolyLasso, "Laço de pontos", None),
        (Tool::Magnet, Icon::MagnetLasso, "Laço magnético", None),
    ],
    &[
        (Tool::Wand, Icon::Wand, "Varinha mágica", Some(Key::W)),
        (Tool::Quick, Icon::QuickSelect, "Pincel de seleção", Some(Key::Q)),
    ],
    &[(Tool::Crop, Icon::Crop, "Recortar a prancheta", Some(Key::N))],
    &[(Tool::Dropper, Icon::Dropper, "Conta-gotas", Some(Key::I))],
    &[
        (Tool::Brush, Icon::Brush, "Pincel", Some(Key::B)),
        (Tool::Past, Icon::PastBrush, "Pincel do histórico", Some(Key::Y)),
    ],
    &[
        (Tool::Eraser, Icon::Eraser, "Borracha", Some(Key::E)),
        (Tool::Magic, Icon::MagicEraser, "Borracha mágica", None),
        (Tool::Match, Icon::ColorEraser, "Borracha de cor", None),
    ],
    &[
        (Tool::Bucket, Icon::Bucket, "Balde de tinta", Some(Key::G)),
        (Tool::Gradient, Icon::Gradient, "Degradê", Some(Key::D)),
    ],
    &[
        (Tool::Spot, Icon::Heal, "Corretor automático", Some(Key::J)),
        (Tool::Heal, Icon::HealFrom, "Corretor com origem", None),
        (Tool::RedEye, Icon::RedEye, "Tirar olho vermelho", None),
    ],
    &[(Tool::Stamp, Icon::Stamp, "Carimbo", Some(Key::S))],
    &[
        (Tool::Smudge, Icon::Smudge, "Borrar com o dedo", Some(Key::R)),
        (Tool::Liquify, Icon::Liquify, "Empurrar a pintura", Some(Key::H)),
    ],
    &[
        (Tool::Blur, Icon::Blur, "Desfocar", Some(Key::F)),
        (Tool::Sharpen, Icon::Sharpen, "Dar nitidez", None),
    ],
    &[
        (Tool::Dodge, Icon::Light, "Clarear", Some(Key::C)),
        (Tool::Burn, Icon::Burn, "Escurecer", Some(Key::K)),
        (Tool::Sponge, Icon::Sponge, "Esponja de cor", Some(Key::P)),
    ],
    &[(Tool::Text, Icon::Text, "Texto", Some(Key::T))],
    &[(Tool::Shape, Icon::Combine, "Formas", Some(Key::U))],
];
fn items() -> impl Iterator<Item = &'static Item> {
    GROUPS.into_iter().flatten()
}
/// Teclas da aba, para a janela de atalhos.
pub(crate) fn shortcuts() -> Vec<(&'static str, String)> {
    let mut out: Vec<_> = items()
        .filter_map(|t| Some((t.2, t.3?.name().to_owned())))
        .collect();
    out.extend(
        [
            ("Diminuir o pincel", "["),
            ("Aumentar o pincel", "]"),
            ("Diminuir a dureza", "Shift+["),
            ("Aumentar a dureza", "Shift+]"),
            ("Trocar as duas cores", "X"),
            ("Pegar cor com o pincel", "Alt+clique"),
            ("Marcar a origem do carimbo e do corretor", "Alt+clique"),
            ("Fechar o laço de pontos", "Enter ou clique duplo"),
            ("Outra variação da mesma ferramenta", "Shift+tecla"),
            ("Somar ou tirar da seleção", "Shift ou Alt"),
            ("Limpar a seleção", "Ctrl+D"),
            ("Inverter a seleção", "Ctrl+Shift+I"),
            ("Transformar a camada", "Ctrl+T"),
            ("Camada nova", "Ctrl+Shift+N"),
            ("Duplicar camada ou seleção", "Ctrl+J"),
            ("Juntar camadas", "Ctrl+E"),
            ("Preencher pelo contexto", "Shift+Del"),
            ("Curvas", "Ctrl+M"),
            ("Níveis", "Ctrl+L"),
            ("Matiz", "Ctrl+U"),
            (
                "Transformar solto, do centro ou torto",
                "Shift, Alt ou Ctrl e arraste",
            ),
            ("Repetir o último filtro", "Ctrl+F"),
            ("Agrupar camadas", "Ctrl+G"),
            ("Separar camadas", "Ctrl+Shift+G"),
        ]
        .map(|(n, k)| (n, k.to_owned())),
    );
    out
}
impl Tool {
    /// Posição da ponta desta ferramenta em `Studio::tips`.
    fn tip(self) -> Option<usize> {
        use Tool::*;
        [
            Brush, Eraser, Stamp, Smudge, Blur, Dodge, Burn, Past, Match, Spot, Heal, Liquify,
            Sharpen, Sponge, Quick, RedEye,
        ]
        .iter()
        .position(|t| *t == self)
    }
    pub(super) fn selects(self) -> bool {
        matches!(
            self,
            Tool::Rect
                | Tool::Oval
                | Tool::Lasso
                | Tool::Poly
                | Tool::Magnet
                | Tool::Wand
                | Tool::Quick
        )
    }
}
pub(crate) struct Studio {
    /// A aba Avançado está em uso.
    pub open: bool,
    pub stage: Stage,
    pub(super) tool: Tool,
    tips: [Brush; 16],
    /// Variação mostrada em cada casa da barra.
    last: [usize; 16],
    /// Cor da frente e a de trás, em RGBA.
    pub(super) ink: [u8; 4],
    pub(super) back: [u8; 4],
    pub(super) recent: Vec<[u8; 4]>,
    /// Matiz, saturação e brilho da cor da frente, para o matiz não sumir no cinza.
    pub(super) hsv: ([u8; 4], [f32; 3]),
    pub(super) sel: Option<Arc<Selection>>,
    pub(super) border: Arc<Vec<[[i32; 2]; 2]>>,
    pub(super) mode: Mode,
    pub(super) tolerance: u8,
    pub(super) near: bool,
    /// Varinha e balde olham todas as camadas.
    pub(super) all_layers: bool,
    pub(super) way: fill::Way,
    /// 0 frente e trás, 1 frente até sumir, 2 as paradas de `ramp`.
    pub(super) paint: usize,
    pub(super) ramp: Vec<(f32, [u8; 4])>,
    /// Qual cor do degradê está com a paleta aberta.
    pub(super) ramp_open: Option<usize>,
    pub(super) reverse: bool,
    /// Esponja: aviva ou apaga a cor.
    pub(super) more: bool,
    /// Empurrar, inchar, encolher ou torcer.
    pub(super) bend: usize,
    /// Simetria: 0 nenhuma, 1 lados, 2 cima e baixo, 3 quatro, 4 mandala.
    pub(super) mirrored: usize,
    pub(super) slices: u32,
    pub(super) crop: Option<[f32; 4]>,
    pub(super) trial: Option<super::trial::Trial>,
    pub(super) last_filter: Option<super::trial::What>,
    /// Seleções guardadas com nome.
    pub(super) saved: Vec<(String, Arc<Selection>)>,
    pub(super) range: Option<super::trial::Range>,
    pub(crate) history: bool,
    /// Momento de onde o Pincel do histórico copia.
    pub(super) past: Option<Arc<Doc>>,
    pub(super) steps: super::history::Steps,
    pub(super) histogram: super::history::Histogram,
    pub(super) guides: bool,
    pub(super) style: Option<super::actions::Style>,
    /// Formas viram peças do Desenhar, com traço, em vez de pintura.
    pub(super) as_object: bool,
    pub(super) sides: u32,
    /// Tamanho da tela desta aba.
    pub(super) room: Vec2,
    /// 0 retângulo, 1 oval, 2 linha.
    pub(super) form: usize,
    pub(super) line: f32,
    pub(super) pick_layer: bool,
    pub(super) gesture: Option<Gesture>,
    pub(super) turn: Option<Turn>,
    pub(super) source: Option<[f32; 2]>,
    /// Camadas marcadas na lista, além da ativa.
    pub(super) picks: Vec<u32>,
    pub(super) on_mask: bool,
    pub(super) folded: std::collections::HashSet<u32>,
    pub(super) rename: Option<(u32, String)>,
    pub(super) drag: Option<u32>,
    /// Última aparência da aba, mostrada até as imagens das peças ficarem prontas.
    glow: Option<(u32, Arc<Art>, Doc)>,
    /// Contas de mistura das peças do Desenhar.
    pub(super) mixes: Vec<super::mixing::Mix>,
    pub(super) papers: bool,
    pub(super) grow: f32,
    /// Em janela baixa, cor e camadas dividem o painel.
    pub(super) shown: usize,
    pub(super) thumbs: std::collections::HashMap<u32, (u64, egui::TextureHandle)>,
    blank: Option<(Pt, Arc<Art>)>,
    /// Vista que não está em uso: a do Desenhar com a aba aberta, a daqui com ela fechada.
    other: (f32, Vec2),
    clip: Option<(image::RgbaImage, [i32; 2])>,
    #[cfg(not(windows))]
    system: Option<arboard::Clipboard>,
}
impl Default for Studio {
    fn default() -> Self {
        let soft = Brush {
            hard: 0.2,
            opacity: 0.5,
            size: 60.,
            ..Brush::default()
        };
        Self {
            open: false,
            stage: Stage::default(),
            tool: Tool::Brush,
            last: [0; 16],
            tips: [
                Brush::default(),
                Brush {
                    size: 50.,
                    ..Brush::default()
                },
                Brush {
                    hard: 0.5,
                    size: 60.,
                    ..Brush::default()
                },
                Brush {
                    opacity: 0.7,
                    spacing: 0.05,
                    smooth: 0.,
                    ..soft
                },
                Brush {
                    spacing: 0.25,
                    smooth: 0.,
                    ..soft
                },
                soft,
                soft,
                Brush::default(),
                Brush {
                    size: 60.,
                    ..Brush::default()
                },
                Brush {
                    size: 40.,
                    hard: 1.,
                    smooth: 0.,
                    ..Brush::default()
                },
                Brush {
                    size: 50.,
                    hard: 0.6,
                    ..Brush::default()
                },
                Brush {
                    size: 120.,
                    opacity: 0.6,
                    spacing: 0.06,
                    smooth: 0.,
                    ..Brush::default()
                },
                Brush {
                    spacing: 0.25,
                    opacity: 0.4,
                    smooth: 0.,
                    ..soft
                },
                soft,
                Brush {
                    size: 40.,
                    hard: 1.,
                    ..Brush::default()
                },
                Brush {
                    size: 60.,
                    hard: 1.,
                    ..Brush::default()
                },
            ],
            ink: [20, 20, 24, 255],
            back: [255; 4],
            recent: vec![],
            hsv: ([0; 4], [0.; 3]),
            sel: None,
            border: Arc::default(),
            mode: Mode::New,
            tolerance: 32,
            near: true,
            all_layers: true,
            way: fill::Way::Straight,
            paint: 0,
            ramp_open: None,
            ramp: vec![
                (0., [208, 20, 24, 255]),
                (0.5, [255, 196, 0, 255]),
                (1., [32, 120, 220, 255]),
            ],
            reverse: false,
            more: true,
            bend: 0,
            mirrored: 0,
            slices: 8,
            crop: None,
            trial: None,
            last_filter: None,
            saved: vec![],
            range: None,
            history: false,
            past: None,
            steps: Default::default(),
            histogram: Default::default(),
            guides: true,
            style: None,
            as_object: false,
            sides: 6,
            room: Vec2::splat(400.),
            form: 0,
            line: 6.,
            pick_layer: false,
            gesture: None,
            turn: None,
            source: None,
            picks: vec![],
            on_mask: false,
            folded: Default::default(),
            rename: None,
            drag: None,
            glow: None,
            mixes: vec![],
            papers: false,
            grow: 4.,
            shown: 1,
            thumbs: Default::default(),
            blank: None,
            other: (1., Vec2::ZERO),
            clip: None,
            #[cfg(not(windows))]
            system: None,
        }
    }
}
impl Studio {
    /// Esquece o que só vale para a prancheta em uso.
    pub(crate) fn leave_board(&mut self) {
        self.gesture = None;
        self.turn = None;
        self.source = None;
        self.crop = None;
        self.trial = None;
        self.range = None;
        self.past = None;
        self.saved.clear();
        self.picks.clear();
        self.on_mask = false;
        self.rename = None;
        self.drag = None;
        self.thumbs.clear();
        self.set_selection(None);
    }
    pub(super) fn set_selection(&mut self, sel: Option<Selection>) {
        let sel = sel.filter(|s| !s.is_empty());
        self.border = Arc::new(sel.as_ref().map(Selection::border).unwrap_or_default());
        self.sel = sel.map(Arc::new);
    }
    pub(super) fn tip(&mut self) -> Option<&mut Brush> {
        self.tool.tip().map(|i| &mut self.tips[i])
    }
    pub(super) fn keep_color(&mut self) {
        let c = self.ink;
        self.recent.retain(|r| *r != c);
        self.recent.insert(0, c);
        self.recent.truncate(16);
    }
}
/// Menu de uma lista comprida: em janela baixa ela rola em vez de passar da tela.
pub(super) fn menu(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) -> egui::Response {
    ui.menu_button(name, |ui| {
        let tall = (ui.ctx().screen_rect().height() - 150.).max(160.);
        egui::ScrollArea::vertical()
            .max_height(tall)
            .min_scrolled_height(tall)
            .show(ui, add);
    })
    .response
}
impl App {
    // ---- Abrir e fechar ----
    pub(crate) fn studio_on(&self) -> bool {
        self.settings.studio.unwrap_or(true)
    }
    /// Liga ou desliga a aba. As camadas não se perdem: ficam no Desenhar como peças.
    pub(crate) fn switch_studio(&mut self, on: bool) {
        self.settings.studio = Some(on);
        if !on {
            self.close_studio();
            self.arte.stage = Stage::default();
            self.arte.glow = None;
        }
        self.message = if on {
            "Avançado ligado"
        } else {
            "Avançado desligado"
        }
        .into();
    }
    pub(crate) fn open_studio(&mut self) {
        // Quem chega aqui pela busca de funções quer usar a aba.
        if !self.studio_on() {
            self.switch_studio(true);
        }
        if self.arte.open {
            self.desktop.home = false;
            self.workspace.library = false;
            return;
        }
        if self.ask_board(board_map::Ask::Paint) {
            return;
        }
        self.enter_studio();
    }
    fn enter_studio(&mut self) {
        if self.inline.is_some() {
            self.finish_inline(false);
        }
        // Uma foto grande é aberta fora da tela, e a aba espera por ela.
        let heavy = |s: &Shape| s.raster.as_ref().is_some_and(|r| r.heavy());
        if self.doc.art.is_none() && self.doc.shapes.iter().any(heavy) {
            const LABEL: &str = "Abrindo as camadas";
            if self.work.doing(LABEL) {
                return;
            }
            let (page, tab) = (self.doc.board_doc(self.doc.board()), self.tab_token.clone());
            self.run(|a| {
                a.work(LABEL, move || {
                    let art = Arc::new(objects::lift(&page));
                    Ok(Box::new(move |a: &mut App| {
                        let now = a.doc.board_doc(a.doc.board());
                        let same = Arc::ptr_eq(&tab, &a.tab_token) && now == page;
                        a.show_studio(same.then_some(art));
                        Ok(())
                    }))
                })
            });
            return;
        }
        self.show_studio(None);
    }
    fn show_studio(&mut self, art: Option<Arc<Art>>) {
        self.select_tool(crate::Tool::Select);
        self.close_studio();
        let picked = self
            .sel
            .last()
            .and_then(|&i| self.doc.shapes.get(i))
            .cloned();
        self.sel.clear();
        self.gesture = None;
        self.desktop.home = false;
        self.workspace.library = false;
        if matches!(self.panel, crate::Panel::Cut | crate::Panel::Media) {
            self.panel = crate::Panel::Page;
            self.media.split = false;
        }
        self.arte.open = true;
        self.arte.glow = None;
        self.load_layers(art);
        // Quem tinha uma peça escolhida continua nela.
        if let Some(s) = picked
            && let Some(art) = &mut self.doc.art
        {
            let art = Arc::make_mut(art);
            let own = |l: &&Layer| {
                l.object.as_ref().is_some_and(|o| o.contains(&s))
                    || l.origin.shape().is_some_and(|o| o.raster == s.raster)
            };
            if let Some(id) = art.layers.iter().find(own).map(|l| l.id) {
                art.active = id;
            }
        }
        self.arte.other = (self.zoom, self.pan);
        self.fit();
    }
    pub(crate) fn close_studio(&mut self) {
        if !std::mem::take(&mut self.arte.open) {
            return;
        }
        self.cancel_trial();
        self.finish_turn(true);
        self.arte.gesture = None;
        self.arte.crop = None;
        let last = self.doc.art.clone();
        self.settle_layers();
        self.arte.glow = last.map(|a| (self.doc.board_id(self.doc.board()), a, self.doc.clone()));
        (self.zoom, self.pan) = self.arte.other;
        self.glide.jump(self.pan, self.zoom);
    }
    /// Troca as peças da prancheta por camadas, sem que isso conte como alteração.
    fn load_layers(&mut self, ready: Option<Arc<Art>>) {
        if self.doc.art.is_some() && self.doc.shapes.is_empty() {
            return;
        }
        let clean = self.doc == self.saved;
        // Nos projetos da versão 0.7 havia arte e peças ao mesmo tempo.
        if self.doc.art.is_some() {
            self.doc = self.doc.settled().into_owned();
        }
        if self.doc.shapes.is_empty() {
            return;
        }
        let art = ready.unwrap_or_else(|| Arc::new(objects::lift(&self.doc)));
        self.doc.art = Some(art);
        self.doc.shapes.clear();
        if clean {
            self.saved = self.doc.clone();
        }
    }
    /// A volta: cada camada vira uma peça do Desenhar.
    fn settle_layers(&mut self) {
        let old = |d: &Doc| {
            d.art.is_some()
                || (d.boards.list.iter()).any(|b| b.sheet.as_ref().is_some_and(|s| s.art.is_some()))
        };
        if !old(&self.doc) {
            return;
        }
        let clean = self.doc == self.saved;
        if self.doc.art.is_some() {
            let layer = self.layer;
            let mut doc = self.doc.settled().into_owned();
            // As imagens novas entram na camada de corte em uso.
            for s in &mut doc.shapes {
                if s.layer == 0 {
                    s.layer = layer;
                }
            }
            self.doc = doc;
            self.sel.clear();
        }
        self.doc.settle_boards();
        if clean {
            self.saved = self.doc.clone();
        }
    }
    /// Desfazer, abrir um projeto antigo ou trocar de prancheta pode deixar o documento no
    /// jeito da outra aba. Aqui ele volta ao desta, uma vez por quadro.
    pub(crate) fn sync_studio(&mut self) {
        if self.arte.open {
            self.load_layers(None);
            if let Some(art) = &mut self.doc.art
                && art
                    .layers
                    .iter()
                    .any(|l| l.object.is_some() && l.pixels.is_empty())
            {
                Arc::make_mut(art).redraw_objects();
            }
        } else {
            self.settle_layers();
        }
    }
    /// Enquanto as imagens novas não chegam à tela, a aparência da aba continua ali.
    pub(crate) fn afterglow(&mut self) -> Option<Arc<Art>> {
        let (board, art, doc) = self.arte.glow.as_ref()?;
        let wait = |s: &Shape| {
            !s.hidden
                && (s.mixes() && !self.arte.mixes.iter().any(|m| m.shown(s).is_some())
                    || s.raster.as_ref().is_some_and(|r| self.images.is_loading(r)))
        };
        if *board == self.doc.board_id(self.doc.board())
            && doc.shapes.len() == self.doc.shapes.len()
            && self.doc.shapes.iter().any(wait)
            && doc.shapes == self.doc.shapes
        {
            return Some(art.clone());
        }
        self.arte.glow = None;
        None
    }
    /// Faz algo que mexe na vista do Desenhar e volta para cá.
    pub(crate) fn outside_studio(&mut self, f: impl FnOnce(&mut Self)) {
        let was = self.arte.open;
        self.close_studio();
        f(self);
        if was {
            self.show_studio(None);
        }
    }
    // ---- Arte da prancheta ----
    /// A arte, ou uma em branco que só entra no projeto quando for usada.
    pub(super) fn art_now(&mut self) -> Arc<Art> {
        if let Some(a) = &self.doc.art {
            return a.clone();
        }
        let size = self.doc.size;
        match &self.arte.blank {
            Some((s, a)) if *s == size => a.clone(),
            _ => {
                let a = Arc::new(Art::new(Art::fitting(size, DPI)));
                self.arte.blank = Some((size, a.clone()));
                a
            }
        }
    }
    pub(super) fn canvas_size(&mut self) -> [i32; 2] {
        let size = self.doc.size;
        self.art_now().canvas(size)
    }
    /// Muda a arte sem criar um passo no histórico.
    pub(super) fn art_mut(&mut self) -> &mut Art {
        if self.doc.art.is_none() {
            self.doc.art = Some(self.art_now());
        }
        Arc::make_mut(self.doc.art.get_or_insert_with(|| Arc::new(Art::new(DPI))))
    }
    pub(super) fn edit_art<R>(&mut self, f: impl FnOnce(&mut Art) -> R) -> R {
        self.checkpoint();
        f(self.art_mut())
    }
    pub(super) fn use_layer(&mut self, id: u32) {
        if self.art_now().active != id {
            self.arte.on_mask = false;
            self.art_mut().active = id;
        }
    }
    /// Com a camada em uso vazia, filtros e consertos vão para a pintura mais próxima embaixo.
    pub(super) fn find_paint(&mut self) {
        let art = self.art_now();
        let empty = |l: &Layer| !l.group && !l.adjust && l.object.is_none() && l.pixels.is_empty();
        let Some(i) = art.at(art.active).filter(|&i| empty(&art.layers[i])) else {
            return;
        };
        let good = |l: &&Layer| {
            !l.group
                && l.object.is_none()
                && !l.pixels.is_empty()
                && !art.is_hidden(l.id)
                && !art.is_locked(l.id)
        };
        if let Some(l) = art.layers[..i].iter().rev().find(good) {
            self.use_layer(l.id);
        }
    }
    /// Camada em que dá para pintar agora, ou o motivo de não dar.
    pub(super) fn paintable(&mut self) -> Result<u32> {
        let art = self.art_now();
        let l = art.get(art.active).context("Escolha uma camada")?;
        ensure!(!art.is_locked(l.id), "A camada “{}” está travada", l.name);
        ensure!(!art.is_hidden(l.id), "A camada “{}” está oculta", l.name);
        if self.arte.on_mask && l.mask.is_some() {
            return Ok(l.id);
        }
        ensure!(!l.group, "Isto é um grupo. Escolha uma camada dentro dele");
        ensure!(
            !l.adjust,
            "Isto é um ajuste. Pinte na máscara dele ou escolha outra camada"
        );
        ensure!(
            l.object.is_none(),
            "“{}” é uma peça do Desenhar. Escolha outra camada ou use “Transformar em pintura”",
            l.name
        );
        Ok(l.id)
    }
    /// Pontos em que as ferramentas mexem: a pintura ou a máscara da camada.
    pub(super) fn target(&mut self, id: u32) -> Option<&mut Pixels> {
        let on_mask = self.arte.on_mask;
        let l = self.art_mut().get_mut(id)?;
        match &mut l.mask {
            Some(m) if on_mask => Some(&mut m.pixels),
            _ => Some(&mut l.pixels),
        }
    }
    /// Avisa na faixa de baixo em vez de abrir uma janela no meio do traço.
    pub(super) fn try_art(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) {
        if let Err(e) = f(self) {
            self.message = crate::plain::explain(&e);
        }
    }
    pub(super) fn chosen_layers(&mut self) -> Vec<u32> {
        let art = self.art_now();
        let mut out: Vec<_> = self
            .arte
            .picks
            .iter()
            .copied()
            .filter(|&id| art.get(id).is_some())
            .collect();
        if !out.contains(&art.active) {
            out = vec![art.active];
        }
        out
    }
    // ---- Ações ----
    pub(super) fn add_layer(&mut self, layer: Layer) -> u32 {
        self.arte.picks.clear();
        self.arte.on_mask = false;
        self.edit_art(|a| a.insert(layer))
    }
    pub(super) fn new_layer(&mut self) {
        let n = self.art_now().layers.iter().filter(|l| !l.group).count() + 1;
        self.add_layer(Layer::new(0, format!("Camada {n}")));
    }
    pub(super) fn remove_layers(&mut self) {
        let ids = self.chosen_layers();
        self.try_art(|a| {
            let art = a.art_now();
            ensure!(
                !ids.iter().any(|&i| art.is_locked(i)),
                "Destrave a camada para excluir"
            );
            a.edit_art(|x| {
                ids.iter().for_each(|&i| x.remove(i));
                if x.layers.is_empty() {
                    x.layers.push(Layer::new(1, "Camada 1"));
                    x.active = 1;
                }
            });
            a.arte.picks.clear();
            a.arte.on_mask = false;
            Ok(())
        });
    }
    /// Uma imagem vira camada, no centro, reduzida se passar da prancheta.
    pub(crate) fn picture_layer(
        &mut self,
        img: &image::RgbaImage,
        name: &str,
        at: Option<[i32; 2]>,
    ) {
        let [w, h] = self.canvas_size();
        let (iw, ih) = (img.width() as i32, img.height() as i32);
        let k = (f64::from(w) / f64::from(iw)).min(f64::from(h) / f64::from(ih));
        let small;
        let img = if k < 1. {
            let to = |v: i32| (f64::from(v) * k).round().max(1.) as u32;
            let filter = image::imageops::FilterType::CatmullRom;
            small = image::imageops::resize(img, to(iw), to(ih), filter);
            &small
        } else {
            img
        };
        let (iw, ih) = (img.width() as i32, img.height() as i32);
        let mut l = Layer::new(0, name);
        l.pixels = Pixels::from_image(img, [0; 2]);
        l.offset = at
            .filter(|_| k >= 1.)
            .unwrap_or([(w - iw) / 2, (h - ih) / 2]);
        self.add_layer(l);
        self.use_tool(Tool::Move);
    }
    pub(crate) fn picture_file(&mut self, path: &std::path::Path) -> Result<()> {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let img = image::ImageReader::open(path)?
            .with_guessed_format()?
            .decode()
            .with_context(|| format!("{} não abriu como imagem", path.display()))?;
        self.picture_layer(&img.into_rgba8(), &name, None);
        Ok(())
    }
    /// Arquivos soltos aqui: imagens viram camadas. Os outros seguem o caminho de sempre.
    pub(crate) fn studio_drop(&mut self, path: &std::path::Path) -> bool {
        let photo = path.extension().is_some_and(|e| {
            let e = e.to_string_lossy().to_lowercase();
            ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"].contains(&e.as_str())
        });
        if self.arte.open && !self.desktop.home && !self.workspace.library && photo {
            self.run(|a| a.picture_file(path));
            return true;
        }
        false
    }
    /// Uma peça do Desenhar vira pontos, para pintar nela. Deixa de ser cortada.
    pub(super) fn paint_object(&mut self) {
        let ids = self.chosen_layers();
        self.try_art(|a| {
            let art = a.art_now();
            let list: Vec<u32> = (ids.iter().flat_map(|&i| art.family(i)))
                .filter(|&i| art.get(i).is_some_and(|l| l.object.is_some()))
                .collect();
            ensure!(!list.is_empty(), "Esta camada já é pintura");
            ensure!(
                !list.iter().any(|&i| art.is_locked(i)),
                "A camada está travada"
            );
            a.edit_art(|x| {
                for i in list {
                    if let Some(l) = x.get_mut(i) {
                        (l.object, l.link) = (None, 0);
                    }
                }
            });
            a.message = "A peça virou pintura".into();
            Ok(())
        });
    }
    /// Fecha a aba com a peça desta camada escolhida no Desenhar.
    pub(super) fn show_object(&mut self) {
        let art = self.art_now();
        let id = art.active;
        self.close_studio();
        // A mesma ordem dos dois lados: acha a peça pela posição.
        let mut one = (*art).clone();
        one.layers
            .iter_mut()
            .for_each(|l| l.locked = l.id != id && !l.group);
        let page = Doc {
            size: self.doc.size,
            art: Some(Arc::new(one)),
            ..Doc::default()
        };
        self.sel = (page
            .settled()
            .shapes
            .iter()
            .zip(&self.doc.shapes)
            .enumerate())
        .filter(|(_, (a, b))| !a.locked && !b.locked && !b.hidden)
        .map(|(i, _)| i)
        .collect();
    }
    /// Efeitos, máscara e mistura precisam de pintura.
    pub(super) fn painted(&mut self, id: u32) -> Result<()> {
        let art = self.art_now();
        let l = art.get(id).context("Escolha uma camada")?;
        ensure!(
            l.object.is_none(),
            "“{}” é uma peça do Desenhar. Use “Transformar em pintura” ou agrupe-a antes",
            l.name
        );
        Ok(())
    }
    /// Muda a resolução. As imagens que vieram de fora são refeitas a partir das originais.
    pub(super) fn change_dpi(&mut self, dpi: u32) {
        self.finish_turn(true);
        self.checkpoint();
        let mut page = self.doc.settled().into_owned();
        page.art_dpi = Some(dpi);
        let art = objects::lift(&page);
        self.doc.art = Some(Arc::new(art));
        self.doc.shapes.clear();
        self.doc.art_dpi = Some(dpi);
        self.arte.leave_board();
    }
    pub(super) fn add_mask(&mut self) {
        self.try_art(|a| {
            let art = a.art_now();
            a.painted(art.active)?;
            let l = art.get(art.active).context("Escolha uma camada")?;
            ensure!(!art.is_locked(l.id), "A camada “{}” está travada", l.name);
            if l.mask.is_some() {
                a.edit_art(|x| {
                    if let Some(l) = x.get_mut(art.active) {
                        l.mask = None;
                    }
                });
                a.arte.on_mask = false;
                return Ok(());
            }
            let canvas = art.canvas(a.doc.size);
            let whole = Area::new(0, 0, canvas[0], canvas[1]);
            let sel = a.arte.sel.clone();
            let offset = l.offset;
            let mut pixels = Pixels::default();
            if sel.is_some() {
                fill::cover(
                    &mut pixels,
                    offset,
                    canvas,
                    sel.as_deref(),
                    false,
                    |_, _| [0, 0, 0, 255],
                );
            } else {
                // Cobre também o que a pintura tem fora da prancheta.
                let all = art.extent(l.id).map_or(whole, |e| e.union(whole));
                pixels.fill(all.shift(offset.map(|v| -v)), [0, 0, 0, 255]);
            }
            a.edit_art(|x| {
                if let Some(l) = x.get_mut(art.active) {
                    l.mask = Some(Mask { pixels, on: true });
                }
            });
            a.arte.set_selection(None);
            a.arte.on_mask = true;
            a.message = "Máscara: o Pincel mostra e a Borracha esconde".into();
            Ok(())
        });
    }
    pub(super) fn merge_layers(&mut self) {
        let ids = self.chosen_layers();
        self.try_art(|a| {
            let art = a.art_now();
            let canvas = art.canvas(a.doc.size);
            let mut ids = ids;
            if let [one] = ids[..]
                && let Some(l) = art.get(one).filter(|l| !l.group)
            {
                let below = art.children(l.parent).take_while(|s| s.id != one).last();
                ids.push(below.context("Não há camada embaixo para juntar")?.id);
            }
            ensure!(
                !ids.iter().any(|&i| art.is_locked(i)),
                "Há uma camada travada"
            );
            a.edit_art(|x| x.flatten(&ids, canvas));
            a.arte.picks.clear();
            Ok(())
        });
    }
    /// Fixa os efeitos na pintura, sem mudar a aparência.
    pub(super) fn bake(&mut self) {
        self.try_art(|a| {
            let art = a.art_now();
            let l = art.get(art.active).context("Escolha uma camada")?;
            ensure!(!l.group, "Para um grupo, use Juntar");
            let (id, area) = (l.id, art.reach(l.id).context("A camada está vazia")?);
            let mut one = (*art).clone();
            one.layers.retain(|x| x.id == id);
            let x = &mut one.layers[0];
            (x.parent, x.opacity, x.hidden, x.clip) = (0, 100, false, false);
            x.blend = Default::default();
            let pixels = Pixels::from_rgba(&compose::render(&one, area), area);
            a.edit_art(|x| {
                if let Some(l) = x.get_mut(id) {
                    (l.pixels, l.offset, l.mask, l.fill) = (pixels, [0; 2], None, 100);
                    l.effects.clear();
                }
            });
            a.arte.on_mask = false;
            Ok(())
        });
    }
    pub(super) fn clear_picked(&mut self) {
        let Some(sel) = self.arte.sel.clone() else {
            return self.remove_layers();
        };
        self.try_art(|a| {
            let id = a.paintable()?;
            a.checkpoint();
            let offset = a.art_now().get(id).map_or([0; 2], |l| l.offset);
            if let Some(px) = a.target(id) {
                fill::clear(px, offset, &sel);
            }
            Ok(())
        });
    }
    pub(super) fn pour(&mut self, color: [u8; 4]) {
        let sel = self.arte.sel.clone();
        self.cover_with(sel.as_deref(), |_, _| color);
    }
    pub(super) fn cover_with(&mut self, sel: Option<&Selection>, at: impl Fn(i32, i32) -> [u8; 4]) {
        self.try_art(|a| {
            let id = a.paintable()?;
            let canvas = a.canvas_size();
            let art = a.art_now();
            let l = art.get(id).context("Escolha uma camada")?;
            let (offset, keep) = (l.offset, l.keep_alpha && !a.arte.on_mask);
            a.checkpoint();
            if let Some(px) = a.target(id) {
                fill::cover(px, offset, canvas, sel, keep, at);
            }
            Ok(())
        });
    }
    fn select_change(&mut self, f: impl FnOnce(&mut Selection)) {
        if let Some(s) = &self.arte.sel {
            let mut s = (**s).clone();
            f(&mut s);
            self.arte.set_selection(Some(s));
        }
    }
    // ---- Área de transferência ----
    pub(super) fn copy_pixels(&mut self, cut: bool) -> Result<()> {
        let art = self.art_now();
        let l = art.get(art.active).context("Escolha uma camada")?;
        let mut one = (*art).clone();
        let family = art.family(l.id);
        one.layers.retain(|x| family.contains(&x.id));
        if let Some(x) = one.get_mut(l.id) {
            (x.parent, x.hidden, x.clip) = (0, false, false);
        }
        let area = art.reach(l.id).context("A camada está vazia")?;
        let mut px = Pixels::from_rgba(&compose::render(&one, area), area);
        if let Some(sel) = &self.arte.sel {
            px = fill::lift(&px, [0; 2], sel);
        }
        let area = px.extent().context("Não há pintura na seleção")?;
        let img = px.image(area).context("Não há pintura na seleção")?;
        self.send_picture(&img);
        self.arte.clip = Some((img, [area.x0, area.y0]));
        if cut {
            self.clear_picked();
        }
        self.message = if cut { "Recortado" } else { "Copiado" }.into();
        Ok(())
    }
    fn send_picture(&mut self, img: &image::RgbaImage) {
        let data = arboard::ImageData {
            width: img.width() as usize,
            height: img.height() as usize,
            bytes: img.as_raw().into(),
        };
        // Sem área de transferência no sistema, a cópia continua valendo aqui dentro.
        if let Ok(mut c) = arboard::Clipboard::new() {
            let _ = c.set_image(data);
            // Fora do Windows, a cópia some junto com quem a fez.
            #[cfg(not(windows))]
            {
                self.arte.system = Some(c);
            }
        }
    }
    pub(crate) fn studio_paste(&mut self, outside: Outside) -> Result<()> {
        if let Some(p) = outside.files.iter().find(|p| p.is_file()) {
            let ext = p
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            ensure!(
                import::supported(&ext),
                "O arquivo copiado não é uma imagem"
            );
            return self.picture_file(&p.clone());
        }
        let own = self.arte.clip.clone();
        let Some(img) = outside.image else {
            let (img, at) = own.context("Nada para colar. Copie uma imagem.")?;
            self.picture_layer(&img, "Colada", Some(at));
            return Ok(());
        };
        // A cópia feita aqui volta para o mesmo lugar.
        let at = own
            .filter(|(o, _)| o.dimensions() == img.dimensions())
            .map(|(_, at)| at);
        self.picture_layer(&img, "Colada", at);
        Ok(())
    }
    pub(crate) fn studio_clip(&mut self, request: Edit) {
        self.finish_turn(true);
        match request {
            Edit::Paste => self.try_art(|a| a.studio_paste(Outside::read())),
            Edit::Copy => self.try_art(|a| a.copy_pixels(false)),
            Edit::Cut => self.try_art(|a| a.copy_pixels(true)),
        }
    }
    /// Os comandos do menu Editar, quando esta aba está aberta.
    pub(crate) fn studio_command(&mut self, cmd: usize) -> bool {
        match cmd {
            0 | 1 if self.arte.turn.is_some() => self.finish_turn(false),
            2 => self.studio_clip(Edit::Cut),
            3 => self.studio_clip(Edit::Copy),
            4 | 15 => self.studio_clip(Edit::Paste),
            5 => {
                let size = self.canvas_size();
                self.arte.set_selection(Some(Selection::all(size)));
            }
            6 => self.clear_picked(),
            7 => self.copy_layer(),
            8 => {
                let ids = self.chosen_layers();
                self.edit_art(|a| a.group(&ids));
                self.arte.picks.clear();
            }
            9 => {
                self.edit_art(|a| a.ungroup(a.active));
            }
            16 => self.arte.set_selection(None),
            17 => self.use_tool(Tool::Lasso),
            18 => self.use_tool(Tool::Dropper),
            _ => return false,
        }
        true
    }
    pub(super) fn copy_layer(&mut self) {
        // Com seleção, só o pedaço escolhido vai para a camada nova.
        if let Some(sel) = self.arte.sel.clone() {
            self.try_art(|a| {
                let art = a.art_now();
                let l = art
                    .get(art.active)
                    .filter(|l| !l.group)
                    .context("Escolha uma camada")?;
                let mut new = Layer::new(0, format!("{} (parte)", l.name));
                new.offset = l.offset;
                new.pixels = fill::lift(&l.pixels, l.offset, &sel);
                ensure!(!new.pixels.is_empty(), "Não há pintura na seleção");
                a.add_layer(new);
                a.arte.set_selection(None);
                Ok(())
            });
            return;
        }
        self.edit_art(|a| a.duplicate(a.active));
        self.arte.picks.clear();
    }
    // ---- Teclado ----
    pub(crate) fn studio_key(&mut self, key: Key, m: egui::Modifiers) {
        let ctrl = m.ctrl || m.command;
        if self.arte.trial.is_some() {
            match key {
                Key::Enter => return self.finish_trial(),
                Key::Escape => return self.cancel_trial(),
                Key::Z if ctrl => return self.cancel_trial(),
                _ => return,
            }
        }
        if let (Some(Gesture::Poly(..)), Key::Enter) = (&self.arte.gesture, key) {
            let canvas = self.canvas_size();
            return self.close_poly(canvas);
        }
        if self.arte.crop.is_some() {
            match key {
                Key::Enter => return self.apply_crop(),
                Key::Escape => return self.arte.crop = None,
                _ => {}
            }
        }
        if self.arte.turn.is_some() {
            match key {
                Key::Enter => return self.finish_turn(true),
                Key::Escape => return self.finish_turn(false),
                Key::Z if ctrl => return self.finish_turn(false),
                _ => {}
            }
        }
        if ctrl {
            match (key, m.shift) {
                (Key::Z, back) => self.history(!back),
                (Key::Y, _) => self.history(false),
                (Key::A, false) => _ = self.studio_command(5),
                (Key::A, true) | (Key::D, false) => self.arte.set_selection(None),
                (Key::I, true) => self.select_change(Selection::invert),
                (Key::J, _) => self.copy_layer(),
                (Key::G, false) => _ = self.studio_command(8),
                (Key::G, true) => _ = self.studio_command(9),
                (Key::E, _) => self.merge_layers(),
                (Key::M, false) => self.start_trial(What::Effect(Kind::Curves)),
                (Key::L, false) => self.start_trial(What::Effect(Kind::Levels)),
                (Key::U, false) => self.start_trial(What::Effect(Kind::Hue)),
                (Key::B, false) => self.start_trial(What::Effect(Kind::Balance)),
                (Key::I, false) => self.start_trial(What::Effect(Kind::Invert)),
                (Key::F, false) => match self.arte.last_filter {
                    Some(w) => self.start_trial(w),
                    None => self.message = "Ainda não há filtro para repetir".into(),
                },
                (Key::T, _) => self.start_turn(),
                (Key::N, true) => self.new_layer(),
                (Key::N, false) => self.new_design(),
                (Key::W, _) => self.close_tab(),
                (Key::S, ask) => self.run(|a| a.save(output::PROJECT_EXT, ask)),
                (Key::O, ask) => self.run(|a| a.pick(ask)),
                (Key::P, _) => self.run(App::print_sheet),
                _ => _ = self.extra_shortcut(key, m),
            }
            return;
        }
        match key {
            Key::Escape => {
                if self.arte.gesture.take().is_none() {
                    self.arte.set_selection(None);
                }
            }
            Key::Delete | Key::Backspace if m.shift => self.fill_context(),
            Key::Delete | Key::Backspace => self.clear_picked(),
            Key::X => {
                let a = &mut self.arte;
                std::mem::swap(&mut a.ink, &mut a.back);
            }
            Key::Num0 => self.fit(),
            Key::OpenBracket | Key::CloseBracket => {
                let up = key == Key::CloseBracket;
                if let Some(b) = self.arte.tip() {
                    if m.shift {
                        b.hard = (b.hard + if up { 0.1 } else { -0.1 }).clamp(0., 1.);
                    } else {
                        let step = (b.size * 0.15).max(1.);
                        b.size = (b.size + if up { step } else { -step }).clamp(1., 1000.);
                    }
                }
            }
            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => {
                let d = if m.shift { 10 } else { 1 };
                let by = match key {
                    Key::ArrowLeft => [-d, 0],
                    Key::ArrowRight => [d, 0],
                    Key::ArrowUp => [0, -d],
                    _ => [0, d],
                };
                self.nudge_layers(by);
            }
            _ if !m.alt => {
                let Some((g, i)) = GROUPS.iter().enumerate().find_map(|(g, list)| {
                    let i = list.iter().position(|t| t.3 == Some(key))?;
                    Some((g, i))
                }) else {
                    return;
                };
                // Com Shift, passa para a próxima da mesma casa.
                let i = if m.shift {
                    (self.arte.last[g] + 1) % GROUPS[g].len()
                } else {
                    i
                };
                self.use_tool(GROUPS[g][i].0);
            }
            _ => {}
        }
    }
    fn nudge_layers(&mut self, by: [i32; 2]) {
        let ids = self.chosen_layers();
        self.try_art(|a| {
            let art = a.art_now();
            ensure!(
                !ids.iter().any(|&i| art.is_locked(i)),
                "A camada está travada"
            );
            a.edit_art(|x| ids.iter().for_each(|&i| x.shift(i, by)));
            Ok(())
        });
    }
    // ---- Tela ----
    pub(crate) fn studio(&mut self, ctx: &egui::Context) {
        let pass = ctx.cumulative_pass_nr();
        self.arte.stage.sweep(pass);
        self.studio_bars(ctx);
        self.studio_tools(ctx);
        self.studio_side(ctx);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::area()))
            .show(ctx, |ui| self.studio_canvas(ui));
        self.layers_window(ctx);
        self.trial_window(ctx);
        self.history_window(ctx);
        self.histogram_window(ctx);
    }
    pub(super) fn use_tool(&mut self, tool: Tool) {
        self.finish_turn(true);
        if tool != Tool::Crop {
            self.arte.crop = None;
        }
        if !matches!(self.arte.gesture, Some(Gesture::Pan(..))) {
            self.arte.gesture = None;
        }
        self.arte.tool = tool;
        for (g, list) in GROUPS.iter().enumerate() {
            if let Some(i) = list.iter().position(|t| t.0 == tool) {
                self.arte.last[g] = i;
            }
        }
    }
    fn studio_tools(&mut self, ctx: &egui::Context) {
        let height = ctx.available_rect().height() - 60.;
        let grid = Grid::fit(GROUPS.len(), None, height, rails::limit(ctx), false);
        egui::SidePanel::left("arte.ferramentas")
            .exact_width(grid.width)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::faixa()).inner_margin(0))
            .show(ctx, |ui| {
                rails::marker(ui, true);
                let bar = ui.max_rect();
                for (g, list) in GROUPS.iter().enumerate() {
                    self.tool_cell(ui, grid.rect(bar.min + vec2(0., 4.), g), g, list);
                }
                self.color_chips(ui, egui::pos2(bar.center().x, bar.bottom() - 30.));
            });
    }
    /// Uma casa da barra: o primeiro clique usa, o segundo mostra as variações.
    fn tool_cell(&mut self, ui: &mut Ui, r: Rect, g: usize, list: &'static [Item]) {
        let (tool, icon, name, key) = list[self.arte.last[g].min(list.len() - 1)];
        for t in list {
            crate::ui::marca(ui, t.2, r);
        }
        let on = self.arte.tool == tool && self.arte.turn.is_none();
        let mut res = ui.interact(r, ui.id().with(("casa", g)), Sense::click());
        crate::help::info(&res, || {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name)
        });
        let ink = rails::face(ui, r, true, on, res.hovered());
        let size = 23_f32.min(r.height() - 14.);
        crate::icons::paint(ui.painter(), r.center(), size, icon, ink);
        let many = list.len() > 1;
        if many {
            // O canto cheio avisa que há variações.
            let side = (r.width().min(r.height()) - 6.) / 2.;
            let at = r.center() + Vec2::splat(side - 5.);
            let tip = vec![at, at - vec2(5., 0.), at - vec2(0., 5.)];
            ui.painter()
                .add(egui::Shape::convex_polygon(tip, ink, Stroke::NONE));
        }
        let popup = res.id.with("variações");
        if res.secondary_clicked() && many || res.clicked() && on && many {
            ui.memory_mut(|m| m.toggle_popup(popup));
        } else if res.clicked() {
            self.use_tool(tool);
        }
        let label = match (key, many) {
            (Some(k), true) => {
                format!("{name} • {} • segundo clique mostra as variações", k.name())
            }
            (Some(k), false) => format!("{name} • {}", k.name()),
            _ => format!("{name} • segundo clique mostra as variações"),
        };
        res = res.on_hover_text(crate::keys::tip(&label));
        if !many {
            return;
        }
        res.rect = Rect::from_min_size(r.right_top(), vec2(250., 0.));
        egui::popup_below_widget(
            ui,
            popup,
            &res,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(230.);
                for &(tool, icon, name, key) in list {
                    let on = tool == self.arte.tool;
                    let size = vec2(ui.available_width(), 32.);
                    let (r, res) = ui.allocate_exact_size(size, Sense::click());
                    crate::help::info(&res, || {
                        egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name)
                    });
                    let ink = theme::face(ui, r, on, res.hovered(), true);
                    let p = ui.painter();
                    crate::icons::paint(p, r.left_center() + vec2(18., 0.), 20., icon, ink);
                    let font = egui::FontId::proportional(13.);
                    let at = r.left_center() + vec2(38., 0.);
                    p.text(at, egui::Align2::LEFT_CENTER, name, font.clone(), ink);
                    if let Some(k) = key {
                        let at = r.right_center() - vec2(8., 0.);
                        let ink = t(ui).apoio;
                        p.text(at, egui::Align2::RIGHT_CENTER, k.name(), font, ink);
                    }
                    if res.clicked() {
                        self.use_tool(tool);
                    }
                }
            },
        );
    }
    /// Comandos gerais e, ao lado ou embaixo, as opções da ferramenta.
    fn studio_bars(&mut self, ctx: &egui::Context) {
        let [_, _, first, second, _] = crate::shell::command_bar::heights(ctx);
        let together = ctx.screen_rect().width() >= 1560.;
        strip("comandos do avançado", first).show(ctx, |ui| {
            row(ui, |ui| {
                for (cmd, icon, tip, on) in [
                    (0, Icon::Undo, "Desfazer • Ctrl+Z", !self.undo.is_empty()),
                    (1, Icon::Redo, "Refazer • Ctrl+Y", !self.redo.is_empty()),
                ] {
                    if command_icon(ui, icon, tip, false, on).clicked() {
                        self.command(cmd);
                    }
                }
                if command_icon(ui, Icon::Save, "Salvar • Ctrl+S", false, true).clicked() {
                    self.run(|a| a.save(output::PROJECT_EXT, false));
                }
                divider(ui);
                self.board_menu(ui);
                self.image_menu(ui);
                self.layer_menu_button(ui);
                self.select_menu(ui);
                self.adjust_menu(ui);
                self.filter_menu(ui);
                self.view_options(ui);
                if together {
                    divider(ui);
                    self.tool_options(ui);
                }
            });
        });
        if !together {
            strip("opções do avançado", second).show(ctx, |ui| row(ui, |ui| self.tool_options(ui)));
        }
    }
    fn board_menu(&mut self, ui: &mut Ui) {
        let art = self.art_now();
        let [w, h] = art.canvas(self.doc.size);
        let name = self.doc.board_name(self.doc.board());
        let mut go = None;
        let mut dpi = None;
        ui.menu_button(name, |ui| {
            ui.set_min_width(230.);
            crate::ui::note(ui, &format!("{w} × {h} pontos • {} dpi", art.dpi));
            for i in 0..self.doc.board_count() {
                let on = i == self.doc.board();
                if ui.selectable_label(on, self.doc.board_name(i)).clicked() {
                    go = Some(i);
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("Mapa de Pranchetas…").clicked() {
                self.pages.map = true;
                ui.close_menu();
            }
            ui.menu_button("Resolução", |ui| {
                for d in [72, 100, 150, 200, 300, 600] {
                    let ok = Art::fitting(self.doc.size, d) == d;
                    let label = egui::SelectableLabel::new(art.dpi == d, format!("{d} dpi"));
                    let res = ui.add_enabled(ok, label);
                    if res
                        .on_disabled_hover_text("Grande demais para esta folha")
                        .clicked()
                    {
                        dpi = Some(d);
                        ui.close_menu();
                    }
                }
            });
        })
        .response
        .on_hover_text("Prancheta em uso e resolução");
        if let Some(i) = go.filter(|&i| i != self.doc.board()) {
            self.outside_studio(|a| a.go_board(i));
        }
        if let Some(d) = dpi.filter(|&d| d != art.dpi) {
            self.change_dpi(d);
        }
    }
    fn select_menu(&mut self, ui: &mut Ui) {
        let some = self.arte.sel.is_some();
        menu(ui, "Seleção", |ui| {
            ui.set_min_width(240.);
            let line = |ui: &mut Ui, name: &str, keys: &str, on: bool| {
                let hit = ui
                    .add_enabled(
                        on,
                        egui::Button::new(name).shortcut_text(crate::keys::shown(keys)),
                    )
                    .clicked();
                if hit {
                    ui.close_menu();
                }
                hit
            };
            if line(ui, "Tudo", "Ctrl+A", true) {
                self.studio_command(5);
            }
            if line(ui, "Nada", "Ctrl+D", some) {
                self.arte.set_selection(None);
            }
            if line(ui, "Inverter", "Ctrl+Shift+I", some) {
                self.select_change(Selection::invert);
            }
            if line(ui, "Por cor…", "", true) {
                let r = super::trial::Range {
                    color: self.arte.ink,
                    reach: 60.,
                };
                self.color_range(&r);
                self.arte.range = Some(r);
            }
            if line(ui, "Figura principal", "", true) {
                self.select_subject();
            }
            if line(ui, "Pela pintura da camada", "", true) {
                self.select_layer_pixels();
            }
            ui.separator();
            ui.add(
                egui::DragValue::new(&mut self.arte.grow)
                    .range(1. ..=200.)
                    .prefix("Medida: ")
                    .suffix(" px"),
            );
            let by = self.arte.grow;
            ui.menu_button("Modificar", |ui| {
                if line(ui, "Aumentar", "", some) {
                    self.select_change(|s| s.grow(by));
                }
                if line(ui, "Diminuir", "", some) {
                    self.select_change(|s| s.grow(-by));
                }
                if line(ui, "Amaciar a borda", "", some) {
                    self.select_change(|s| s.feather(by));
                }
                if line(ui, "Alisar o contorno", "", some) {
                    self.select_change(|s| s.smooth(by));
                }
                if line(ui, "Só uma moldura", "", some) {
                    self.select_change(|s| s.frame(by));
                }
            });
            ui.separator();
            if line(ui, "Preencher com a cor da frente", "", true) {
                self.pour(self.arte.ink);
            }
            if line(ui, "Pintar uma linha em volta", "", some) {
                self.stroke_selection(by);
            }
            if line(ui, "Preencher pelo contexto", "Shift+Del", some) {
                self.fill_context();
            }
            if line(ui, "Contorno como corte", "", some) {
                self.selection_to_cut();
            }
            if line(ui, "Apagar o que está dentro", "Del", some) {
                self.clear_picked();
            }
            if line(ui, "Copiar para uma camada nova", "Ctrl+J", some) {
                self.copy_layer();
            }
            ui.separator();
            if line(ui, "Guardar esta seleção", "", some)
                && let Some(s) = self.arte.sel.clone()
            {
                let name = format!("Seleção {}", self.arte.saved.len() + 1);
                self.arte.saved.push((name, s));
            }
            let mut gone = None;
            for i in 0..self.arte.saved.len() {
                ui.horizontal(|ui| {
                    let (name, s) = self.arte.saved[i].clone();
                    if ui.button(name).on_hover_text("Usar de novo").clicked() {
                        self.arte.set_selection(Some((*s).clone()));
                        ui.close_menu();
                    }
                    if ui.small_button("×").on_hover_text("Esquecer").clicked() {
                        gone = Some(i);
                    }
                });
            }
            if let Some(i) = gone {
                self.arte.saved.remove(i);
            }
        });
    }
    fn select_layer_pixels(&mut self) {
        let size = self.canvas_size();
        let art = self.art_now();
        if let Some(l) = art.get(art.active).filter(|l| !l.group) {
            let mut s = Selection::empty(size);
            let area = s.canvas();
            l.pixels
                .rows(area.shift(l.offset.map(|v| -v)), |x, y, row| {
                    let i = area.index(x + l.offset[0], y + l.offset[1]);
                    for (o, p) in s.px[i..].iter_mut().zip(row.chunks_exact(4)) {
                        *o = p[3];
                    }
                });
            self.arte.set_selection(Some(s));
        }
    }
    pub(super) fn turn_rows(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.);
        let free = egui::Button::new("Transformar…").shortcut_text(crate::keys::shown("Ctrl+T"));
        if ui.add(free).clicked() {
            self.start_turn();
            ui.close_menu();
        }
        for (name, scale, angle) in [
            ("Virar na horizontal", [-1., 1.], 0.),
            ("Virar na vertical", [1., -1.], 0.),
            ("Girar 90° à direita", [1., 1.], 90.),
            ("Girar 90° à esquerda", [1., 1.], -90.),
        ] {
            if ui.button(name).clicked() {
                self.quick_turn(scale, angle);
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.button("Transformar em pintura").clicked() {
            self.paint_object();
            ui.close_menu();
        }
        if ui.button("Ver no Desenhar").clicked() {
            self.show_object();
            ui.close_menu();
        }
    }
    fn tool_options(&mut self, ui: &mut Ui) {
        egui::ScrollArea::horizontal()
            .id_salt("opções da ferramenta")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    if self.arte.turn.is_some() {
                        self.turn_options(ui);
                        return;
                    }
                    self.own_options(ui);
                    theme::follow_focus(ui);
                });
            });
    }
    fn own_options(&mut self, ui: &mut Ui) {
        let on_mask = self.arte.on_mask;
        let a = &mut self.arte;
        let tool = a.tool;
        if on_mask {
            ui.colored_label(t(ui).aviso, "Na máscara")
                .on_hover_text("O Pincel mostra e a Borracha esconde");
        }
        if let Some(b) = a.tip() {
            field(ui, "Tamanho", &mut b.size, 1. ..=1000., "px", 1.);
            let pct = |ui: &mut Ui, name, v: &mut f32, low: f32| {
                let mut now = *v * 100.;
                if field(ui, name, &mut now, low..=100., "%", 0.5) {
                    *v = now / 100.;
                }
            };
            if !matches!(tool, Tool::Quick | Tool::RedEye | Tool::Liquify) {
                pct(ui, "Dureza", &mut b.hard, 0.);
            }
            let force = matches!(
                tool,
                Tool::Brush | Tool::Eraser | Tool::Stamp | Tool::Past | Tool::Match
            );
            if !matches!(tool, Tool::Quick | Tool::RedEye | Tool::Spot | Tool::Heal) {
                pct(
                    ui,
                    if force { "Opacidade" } else { "Força" },
                    &mut b.opacity,
                    1.,
                );
            }
            if force {
                pct(ui, "Tinta", &mut b.flow, 1.);
                pct(ui, "Firmar a mão", &mut b.smooth, 0.);
            }
            if matches!(tool, Tool::Brush | Tool::Eraser | Tool::Stamp | Tool::Past) {
                self.brush_menu(ui);
            }
            let a = &mut self.arte;
            match tool {
                Tool::Stamp | Tool::Heal => {
                    ui.label(if a.source.is_some() {
                        "Origem marcada"
                    } else {
                        "Alt+clique marca a origem"
                    });
                }
                Tool::Sponge => {
                    for (more, name) in [(true, "Avivar"), (false, "Apagar a cor")] {
                        if ui.selectable_label(a.more == more, name).clicked() {
                            a.more = more;
                        }
                    }
                }
                Tool::Liquify => {
                    for (i, name) in ["Empurrar", "Inchar", "Encolher", "Torcer"]
                        .into_iter()
                        .enumerate()
                    {
                        if ui.selectable_label(a.bend == i, name).clicked() {
                            a.bend = i;
                        }
                    }
                }
                Tool::Spot => {
                    ui.label("Passe sobre o defeito e solte");
                }
                Tool::RedEye => {
                    ui.label("Clique no meio do olho");
                }
                Tool::Past => {
                    a.history |= ui.button("Escolher o momento…").clicked();
                }
                _ => {}
            }
        }
        let a = &mut self.arte;
        if tool.selects() {
            for (mode, icon, tip) in [
                (Mode::New, Icon::Marquee, "Seleção nova"),
                (Mode::Add, Icon::Union, "Somar • Shift"),
                (Mode::Subtract, Icon::Subtract, "Tirar • Alt"),
                (
                    Mode::Cross,
                    Icon::Intersect,
                    "Só onde se cruzam • Shift+Alt",
                ),
            ] {
                if command_icon(ui, icon, tip, a.mode == mode, true).clicked() {
                    a.mode = mode;
                }
            }
        }
        let a = &mut self.arte;
        if matches!(tool, Tool::Quick | Tool::Match) {
            let mut v = f32::from(a.tolerance);
            if field(ui, "Tolerância", &mut v, 0. ..=255., "", 0.5) {
                a.tolerance = v as u8;
            }
        }
        if matches!(tool, Tool::Wand | Tool::Bucket | Tool::Magic) {
            let mut v = f32::from(a.tolerance);
            if field(ui, "Tolerância", &mut v, 0. ..=255., "", 0.5) {
                a.tolerance = v as u8;
            }
            ui.check(&mut a.near, "Só vizinhos");
            ui.check(&mut a.all_layers, "Todas as camadas");
        }
        match tool {
            Tool::Gradient => {
                egui::ComboBox::from_id_salt("desenho do degradê")
                    .selected_text((fill::WAYS.iter().find(|w| w.0 == a.way)).map_or("", |w| w.1))
                    .width(96.)
                    .show_ui(ui, |ui| {
                        for (way, name) in fill::WAYS {
                            ui.selectable_value(&mut a.way, way, name);
                        }
                    });
                a.ramp_options(ui);
            }
            Tool::Shape => {
                egui::ComboBox::from_id_salt("forma")
                    .selected_text(super::actions::FORMS[a.form])
                    .width(130.)
                    .show_ui(ui, |ui| {
                        for (i, name) in super::actions::FORMS.into_iter().enumerate() {
                            ui.selectable_value(&mut a.form, i, name);
                        }
                    });
                if matches!(a.form, 2 | 3) {
                    let name = if a.form == 2 { "Largura" } else { "Raio" };
                    field(ui, name, &mut a.line, 1. ..=300., "px", 0.5);
                }
                if matches!(a.form, 4 | 5) {
                    let mut n = a.sides as f32;
                    if field(ui, "Pontas", &mut n, 3. ..=30., "", 0.1) {
                        a.sides = n as u32;
                    }
                }
                ui.check(&mut a.as_object, "Como peça do Desenhar")
                    .on_hover_text("Fica com traços, e pode ser cortada na máquina.");
            }
            Tool::Text => self.text_options(ui),
            Tool::Crop => self.crop_options(ui),
            Tool::Poly => {
                ui.label("Clique em cada ponto. Enter fecha, botão direito volta um.");
            }
            Tool::Magnet => {
                ui.label("Contorne de perto: a linha gruda na borda.");
            }
            Tool::Move => {
                ui.check(&mut a.pick_layer, "Escolher a camada pelo clique")
                    .on_hover_text("Segure Ctrl para o contrário");
                if ui.button("Transformar…").on_hover_text("Ctrl+T").clicked() {
                    self.start_turn();
                }
            }
            Tool::Dropper => {
                ui.label("Clique para pegar a cor. Com o Pincel, segure Alt.");
            }
            _ => {}
        }
    }
    /// Cor da frente e a de trás, no pé da barra.
    fn color_chips(&mut self, ui: &mut Ui, at: egui::Pos2) {
        let c = t(ui);
        let size = Vec2::splat(20.);
        let chip = |ui: &mut Ui, center, color: [u8; 4], tip: &str| {
            let r = Rect::from_center_size(center, size);
            let res = ui.interact(r, ui.id().with(tip), Sense::click());
            crate::help::info(&res, || {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip)
            });
            super::color::swatch(ui.painter(), r, color);
            let edge = Stroke::new(1.5_f32, c.painel);
            ui.painter()
                .rect_stroke(r, 4., edge, egui::StrokeKind::Outside);
            let edge = Stroke::new(1_f32, c.borda_forte);
            ui.painter()
                .rect_stroke(r.expand(1.5), 5., edge, egui::StrokeKind::Outside);
            res.on_hover_text(tip).clicked()
        };
        let (ink, back) = (self.arte.ink, self.arte.back);
        let swap = "Cor de trás • X troca as duas";
        let turned = chip(ui, at + vec2(6., 8.), back, swap);
        let front = chip(ui, at - vec2(6., 4.), ink, "Cor da frente");
        if turned {
            std::mem::swap(&mut self.arte.ink, &mut self.arte.back);
        }
        if front {
            self.arte.shown = 0;
        }
    }
}
/// Nome e valor na mesma linha. Arrastar muda, clicar digita.
pub(crate) fn field(
    ui: &mut Ui,
    name: &str,
    v: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    unit: &str,
    speed: f64,
) -> bool {
    ui.spacing_mut().item_spacing.x = 4.;
    ui.label(name);
    let suffix = if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    };
    let drag = egui::DragValue::new(v)
        .range(range)
        .speed(speed)
        .max_decimals(0)
        .suffix(suffix);
    let changed = ui.add(drag).changed();
    ui.add_space(6.);
    changed
}
