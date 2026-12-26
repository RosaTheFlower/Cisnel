// SPDX-License-Identifier: GPL-3.0-or-later
//! Aparência do programa: as cores dos dois temas, medidas e letras.
//! Sobre o papel vale sempre [`CLARO`], porque a folha é branca em todos.
use crate::motion;
use eframe::egui::{
    self, Color32, FontFamily, FontId, Stroke, Theme, Ui, Visuals,
    style::{HandleShape, WidgetVisuals},
    vec2,
};
use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tema {
    /// O tema vermelho das versões até a 0.6 abre como este.
    #[default]
    #[serde(alias = "Palco")]
    Carbono,
    Pluma,
}
pub const TEMAS: [(Tema, &str); 2] = [(Tema::Carbono, "Preto"), (Tema::Pluma, "Branco")];
impl Tema {
    #[cfg(test)]
    pub fn cores(self) -> &'static Cores {
        match self {
            Self::Carbono => &ESCURO,
            Self::Pluma => &CLARO,
        }
    }
    fn step(self) -> usize {
        match self {
            Self::Carbono => 0,
            Self::Pluma => STEPS,
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Carbono => Self::Pluma,
            Self::Pluma => Self::Carbono,
        }
    }
}
thread_local! {
    static NOW: Cell<Tema> = const { Cell::new(Tema::Carbono) };
    static VIDRO: Cell<bool> = const { Cell::new(false) };
    /// Onde a tela está entre o Preto, 0, e o Branco, `STEPS`.
    static STEP: Cell<usize> = const { Cell::new(0) };
    static MOVING: Cell<bool> = const { Cell::new(false) };
}
/// Passos da passagem de um tema para o outro, e quanto ela dura em segundos.
const STEPS: usize = 18;
const PASSAGE: f64 = 0.3;

pub struct Cores {
    /// Fundo das faixas.
    pub janela: Color32,
    /// Inspetor, janelas e menus.
    pub painel: Color32,
    /// Campos e cabeçalhos.
    pub elevado: Color32,
    pub borda: Color32,
    /// Contorno discreto de botão e campo, que já se destacam pelo fundo.
    pub contorno: Color32,
    /// Contorno de caixa de marcar e do que não tem outro sinal.
    pub borda_forte: Color32,
    pub tinta: Color32,
    /// Texto secundário.
    pub apoio: Color32,
    pub primaria: Color32,
    pub sobre_primaria: Color32,
    /// Fundo do item ativo e o texto sobre ele.
    pub tinta_ativa: Color32,
    pub ativo: Color32,
    /// Fundo da área de desenho.
    pub area: Color32,
    pub base: Color32,
    pub base_tinta: Color32,
    pub suporte1: Color32,
    pub suporte2: Color32,
    /// Laços e ganchos.
    pub giro: Color32,
    pub erro: Color32,
    pub aviso: Color32,
    pub ok: Color32,
    /// Faixas e painéis sobre o fundo.
    pub vidro: Color32,
    /// Janelas e menus, por cima do desenho desfocado.
    pub solta: Color32,
    /// Bico, luz e sombra da marca.
    pub marca: [Color32; 3],
}
impl Cores {
    /// Cada cor no caminho entre as duas, na parte `k`.
    fn toward(&self, to: &Self, k: f32) -> Self {
        let mix = |a: Color32, b: Color32| a.lerp_to_gamma(b, k);
        Self {
            janela: mix(self.janela, to.janela),
            painel: mix(self.painel, to.painel),
            elevado: mix(self.elevado, to.elevado),
            borda: mix(self.borda, to.borda),
            contorno: mix(self.contorno, to.contorno),
            borda_forte: mix(self.borda_forte, to.borda_forte),
            tinta: mix(self.tinta, to.tinta),
            apoio: mix(self.apoio, to.apoio),
            primaria: mix(self.primaria, to.primaria),
            sobre_primaria: mix(self.sobre_primaria, to.sobre_primaria),
            tinta_ativa: mix(self.tinta_ativa, to.tinta_ativa),
            ativo: mix(self.ativo, to.ativo),
            area: mix(self.area, to.area),
            base: mix(self.base, to.base),
            base_tinta: mix(self.base_tinta, to.base_tinta),
            suporte1: mix(self.suporte1, to.suporte1),
            suporte2: mix(self.suporte2, to.suporte2),
            giro: mix(self.giro, to.giro),
            erro: mix(self.erro, to.erro),
            aviso: mix(self.aviso, to.aviso),
            ok: mix(self.ok, to.ok),
            vidro: mix(self.vidro, to.vidro),
            solta: mix(self.solta, to.solta),
            marca: std::array::from_fn(|i| mix(self.marca[i], to.marca[i])),
        }
    }
}
const fn cor(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
/// Cor com transparência, já no formato do egui.
const fn veu(rgb: u32, alpha: u8) -> Color32 {
    const fn part(v: u32, alpha: u8) -> u8 {
        ((v & 0xff) * alpha as u32 / 255) as u8
    }
    Color32::from_rgba_premultiplied(
        part(rgb >> 16, alpha),
        part(rgb >> 8, alpha),
        part(rgb, alpha),
        alpha,
    )
}
/// Branco, com o vermelho só nos botões.
pub static CLARO: Cores = Cores {
    janela: cor(0xF3F3F4),
    painel: cor(0xFFFFFF),
    elevado: cor(0xF8F8F9),
    borda: cor(0xDEDEE1),
    contorno: cor(0xCBCBD0),
    borda_forte: cor(0x84848B),
    tinta: cor(0x161618),
    apoio: cor(0x5A5A61),
    primaria: cor(0xA8120F),
    sobre_primaria: cor(0xFFFFFF),
    tinta_ativa: cor(0xF6E3E2),
    ativo: cor(0x980F0E),
    area: cor(0xECECEE),
    base: cor(0xD6D6DA),
    base_tinta: cor(0x4C4C52),
    suporte1: cor(0xC0260F),
    suporte2: cor(0x4338A0),
    giro: cor(0x2E7D32),
    erro: cor(0xB3261E),
    aviso: cor(0x8A5300),
    ok: cor(0x1E6B3A),
    vidro: veu(0xFFFFFF, 150),
    solta: veu(0xFFFFFF, 205),
    marca: [cor(0xE8794A), cor(0xA8120F), cor(0x7E0D10)],
};
/// Preto, com o vermelho só nos botões. É o tema de fábrica.
pub static ESCURO: Cores = Cores {
    janela: cor(0x151517),
    painel: cor(0x1A1A1D),
    elevado: cor(0x26262A),
    borda: cor(0x2F2F34),
    contorno: cor(0x3D3D43),
    borda_forte: cor(0x85858C),
    tinta: cor(0xF5F5F6),
    apoio: cor(0xA8A8AE),
    primaria: cor(0xD01418),
    sobre_primaria: cor(0xFFFFFF),
    tinta_ativa: cor(0x58171A),
    ativo: cor(0xFFFFFF),
    area: cor(0x0B0B0D),
    base: cor(0x1A1A1D),
    base_tinta: cor(0xA8A8AE),
    suporte1: cor(0xFF8A7D),
    suporte2: cor(0xA9A2FF),
    giro: cor(0x7FD79B),
    erro: cor(0xFF9C92),
    aviso: cor(0xF0B85A),
    ok: cor(0x7FD79B),
    vidro: veu(0x1C1C1F, 134),
    solta: veu(0x202023, 214),
    marca: [cor(0xE01B1F), cor(0xFFFFFF), cor(0xC6C6CC)],
};
/// Seleção e manipulação sobre a página, em todos os temas.
pub const SELECAO: Color32 = cor(0x26262A);
/// Encaixe em outras peças.
pub const ENCAIXE: Color32 = cor(0xE22696);
pub const GUIA: Color32 = cor(0x5B5BD6);
pub const GUIA_ATIVA: Color32 = cor(0x8A5300);
/// Resultado que ainda não foi aplicado.
pub const PREVIA: [u8; 3] = [67, 56, 160];
/// Raio de botões e campos, e de janelas soltas e menus.
pub const RAIO: u8 = 10;
pub const RAIO_JANELA: u8 = 18;

pub fn of(ctx: &egui::Context) -> &'static Cores {
    pick(ctx.theme() == Theme::Dark)
}
/// Cores do tema em uso.
pub fn t(ui: &Ui) -> &'static Cores {
    pick(ui.visuals().dark_mode)
}
fn pick(dark: bool) -> &'static Cores {
    match dark {
        _ if MOVING.get() => current(),
        true => &ESCURO,
        false => &CLARO,
    }
}
/// As cores deste quadro. No meio da troca de tema elas são uma mistura dos dois.
fn current() -> &'static Cores {
    static BETWEEN: std::sync::OnceLock<Vec<Cores>> = std::sync::OnceLock::new();
    match STEP.get() {
        0 => &ESCURO,
        STEPS => &CLARO,
        n => &BETWEEN.get_or_init(|| {
            (0..=STEPS)
                .map(|n| ESCURO.toward(&CLARO, n as f32 / STEPS as f32))
                .collect()
        })[n.min(STEPS)],
    }
}
/// Fundo das faixas e dos painéis presos à borda.
pub fn faixa() -> Color32 {
    let c = current();
    if VIDRO.get() { c.vidro } else { c.janela }
}
/// Fundo de janela solta e de menu.
pub fn solta() -> Color32 {
    let c = current();
    if VIDRO.get() { c.solta } else { c.painel }
}
/// Fundo da área de desenho, que com o vidro é o próprio fundo da janela.
pub fn area() -> Color32 {
    if VIDRO.get() {
        Color32::TRANSPARENT
    } else {
        current().area
    }
}
pub fn vidro() -> bool {
    VIDRO.get()
}
/// O fundo da janela inteira, liso.
pub fn backdrop(ctx: &egui::Context) {
    let p = ctx.layer_painter(egui::LayerId::background());
    p.rect_filled(ctx.screen_rect(), 0., of(ctx).area);
}
const REGULAR: &[u8] = include_bytes!("../fontes/InstrumentSans-Regular.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../fontes/InstrumentSans-SemiBold.ttf");
/// Letra dos títulos.
pub fn titulo(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("titulo".into()))
}

fn visuals(tema: Tema) -> Visuals {
    let c = current();
    let dark = tema != Tema::Pluma;
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let line = |color| Stroke::new(1_f32, color);
    let state = |fill, border| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: line(border),
        corner_radius: RAIO.into(),
        fg_stroke: Stroke::new(1.5_f32, c.tinta),
        expansion: 0.,
    };
    v.widgets.noninteractive = state(c.painel, c.borda);
    v.widgets.noninteractive.fg_stroke = line(c.tinta);
    v.widgets.inactive = state(c.elevado, c.contorno);
    v.widgets.hovered = state(c.tinta_ativa, c.primaria);
    v.widgets.active = state(c.tinta_ativa, c.primaria);
    v.widgets.open = state(c.tinta_ativa, c.contorno);
    // O egui usa esta cor na barra de título das janelas, que aqui não tem faixa.
    v.widgets.open.weak_bg_fill = Color32::TRANSPARENT;
    // Também é o fundo do trecho marcado em um campo, então o texto comum tem de aparecer nele.
    v.selection.bg_fill = c.tinta_ativa;
    v.selection.stroke = line(c.ativo);
    v.text_cursor.stroke = Stroke::new(2_f32, c.primaria);
    v.panel_fill = c.painel;
    v.window_fill = solta();
    v.window_stroke = line(c.borda);
    v.window_corner_radius = RAIO_JANELA.into();
    v.menu_corner_radius = RAIO_JANELA.into();
    v.extreme_bg_color = c.elevado;
    v.faint_bg_color = c.elevado;
    v.code_bg_color = c.elevado;
    v.hyperlink_color = c.ativo;
    v.warn_fg_color = c.aviso;
    v.error_fg_color = c.erro;
    v.slider_trailing_fill = true;
    v.handle_shape = HandleShape::Circle;
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 130 } else { 45 }),
    };
    v.window_shadow = v.popup_shadow;
    v
}
/// Letras, medidas e cores. O tema em uso é escolhido com [`apply`].
pub fn style(ctx: &egui::Context) {
    // Clique devagar, ou com a mão tremendo um pouco, continua sendo clique.
    ctx.options_mut(|o| {
        o.input_options.max_click_duration = 10.;
        o.input_options.max_click_dist = 8.;
    });
    let mut fonts = egui::FontDefinitions::default();
    let mut load = |name: &str, data: Option<egui::FontData>| {
        data.map(|data| fonts.font_data.insert(name.into(), data.into()))
            .is_some()
    };
    load("texto", Some(egui::FontData::from_static(REGULAR)));
    load("titulo", Some(egui::FontData::from_static(SEMIBOLD)));
    // A Segoe cobre os sinais que a letra do programa não tem.
    let segoe = std::fs::read("C:/Windows/Fonts/segoeui.ttf").ok();
    let segoe = load("segoe", segoe.map(egui::FontData::from_owned));
    let mut text = fonts.families[&FontFamily::Proportional].clone();
    if segoe {
        text.insert(0, "segoe".into());
    }
    for (family, name) in [
        (FontFamily::Name("titulo".into()), "titulo"),
        (FontFamily::Proportional, "texto"),
    ] {
        let mut list = text.clone();
        list.insert(0, name.into());
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        style
            .text_styles
            .insert(egui::TextStyle::Heading, titulo(17.));
        style.spacing.window_margin = egui::Margin::same(16);
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.button_padding = vec2(8., 4.);
        style.spacing.interact_size.y = 28.;
        style.spacing.icon_width = 18.;
        style.spacing.icon_width_inner = 10.;
        style.spacing.menu_margin = egui::Margin::same(8);
        // Quem liga o movimento é a janela de verdade, em `motion::apply`.
        style.animation_time = 0.;
    });
    STEP.set(Tema::default().step());
    MOVING.set(false);
    dress(ctx, Tema::default(), false);
}
/// Escolhe o tema e se os painéis são de vidro. Trocar de tema passa de um para o outro aos
/// poucos, a não ser que as animações estejam desligadas.
pub fn apply(ctx: &egui::Context, tema: Tema, glass: bool) {
    let (key, way) = (
        egui::Id::new("tema vestido"),
        egui::Id::new("troca de tema"),
    );
    let last = ctx.data(|d| d.get_temp::<(Tema, bool)>(key));
    let end = tema.step();
    let now = ctx.input(|i| i.time);
    if last != Some((tema, glass)) || NOW.get() != tema {
        ctx.data_mut(|d| d.insert_temp(key, (tema, glass)));
        // Na abertura do programa não há de onde partir.
        let from = STEP.get();
        if last.is_some_and(|l| l.0 != tema) && from != end && motion::on(ctx) {
            ctx.data_mut(|d| d.insert_temp(way, (from, now)));
            MOVING.set(true);
        } else {
            MOVING.set(false);
            ctx.data_mut(|d| d.remove::<(usize, f64)>(way));
            STEP.set(end);
        }
        dress(ctx, tema, glass);
        ctx.request_repaint();
    }
    if let Some((from, start)) = ctx.data(|d| d.get_temp::<(usize, f64)>(way)) {
        let k = ((now - start) / PASSAGE).clamp(0., 1.);
        let k = egui::emath::easing::cubic_in_out(k as f32);
        let step = from as f32 + (end as f32 - from as f32) * k;
        let step = step.round() as usize;
        if step != STEP.get() {
            STEP.set(step);
            dress(ctx, tema, glass);
        }
        if k >= 1. {
            MOVING.set(false);
            ctx.data_mut(|d| d.remove::<(usize, f64)>(way));
        }
        ctx.request_repaint();
    }
}
fn dress(ctx: &egui::Context, tema: Tema, glass: bool) {
    NOW.set(tema);
    VIDRO.set(glass);
    let theme = if tema == Tema::Pluma {
        Theme::Light
    } else {
        Theme::Dark
    };
    ctx.set_visuals_of(theme, visuals(tema));
    ctx.set_theme(theme);
}
/// Contorno do controle que recebe o teclado.
/// Rola a área até o controle que o Tab alcançou fora da vista.
pub fn follow_focus(ui: &Ui) {
    let Some(id) = ui.memory(|m| m.focused()) else {
        return;
    };
    let slot = egui::Id::new("foco acompanhado");
    let Some(r) = ui.ctx().read_response(id) else {
        return;
    };
    // Só quando o foco muda, para a roda do mouse continuar livre depois.
    let inside = ui.max_rect().x_range().contains(r.rect.center().x)
        && r.rect.center().y >= ui.max_rect().top();
    if r.layer_id != ui.layer_id() || !inside {
        return;
    }
    // O conteúdo pode mudar de altura logo depois, então vale por alguns quadros.
    let pass = ui.ctx().cumulative_pass_nr();
    let since = ui.data_mut(|d| {
        let (last, since) = d.get_temp_mut_or(slot, (id, pass));
        if *last != id {
            (*last, *since) = (id, pass);
        }
        *since
    });
    if pass - since > 4 {
        return;
    }
    if !r.interact_rect.expand(0.5).contains_rect(r.rect) {
        ui.scroll_to_rect(r.rect.expand(10.), None);
    }
}

pub fn focus_ring(ctx: &egui::Context) {
    let Some(id) = ctx.memory(|m| m.focused()) else {
        return;
    };
    // O texto digitado na página já tem a própria moldura.
    if id == egui::Id::new("inline_text") {
        return;
    }
    if let Some(r) = ctx.read_response(id)
        && r.interact_rect.is_positive()
    {
        ctx.layer_painter(r.layer_id).rect_stroke(
            r.interact_rect.expand(2.),
            RAIO + 1,
            Stroke::new(2_f32, of(ctx).primaria),
            egui::StrokeKind::Outside,
        );
    }
}

/// Fundo de um botão de ícone conforme o estado. Devolve a cor do desenho.
pub fn face(ui: &Ui, r: egui::Rect, active: bool, hovered: bool, enabled: bool) -> Color32 {
    let c = t(ui);
    let p = ui.painter();
    let id = motion::spot(ui, r);
    let on = motion::fade(ui.ctx(), id.with("ativo"), active);
    let hot = motion::fade(ui.ctx(), id.with("ponteiro"), hovered && enabled && !active);
    if hot > 0. {
        p.rect(
            r,
            RAIO,
            c.elevado.gamma_multiply(hot),
            Stroke::new(1_f32, c.borda.gamma_multiply(hot)),
            egui::StrokeKind::Inside,
        );
    }
    if on > 0. {
        // O fundo cresce do centro.
        let r = r.shrink(3. * (1. - on));
        p.rect_filled(r, RAIO, c.tinta_ativa.gamma_multiply(on));
    }
    if !enabled && ui.is_enabled() {
        // Numa área desativada o egui já esmaece tudo; aqui só o que está apagado sozinho.
        c.painel.lerp_to_gamma(c.tinta, 0.45)
    } else {
        c.tinta.lerp_to_gamma(c.ativo, on)
    }
}
/// Número do suporte em um quadrado da cor dele.
pub fn holder_badge(ui: &Ui, center: egui::Pos2, holder: u8, enabled: bool) {
    let c = t(ui);
    let fill = if holder == 2 { c.suporte2 } else { c.suporte1 };
    let fill = if enabled {
        fill
    } else {
        c.painel.lerp_to_gamma(fill, 0.55)
    };
    let r = egui::Rect::from_center_size(center, vec2(16., 16.));
    ui.painter().rect_filled(r, 5., fill);
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        holder,
        FontId::proportional(11.5),
        c.painel,
    );
}
/// Cartão que se destaca do fundo sob o ponteiro. `hot` vai de 0 a 1.
pub fn lifted(ui: &Ui, r: egui::Rect, hot: f32) {
    let c = t(ui);
    if hot > 0. {
        let shadow = egui::epaint::Shadow {
            offset: [0, (3. * hot) as i8],
            blur: (14. * hot) as u8,
            spread: 0,
            color: Color32::from_black_alpha(if ui.visuals().dark_mode { 120 } else { 40 })
                .gamma_multiply(hot),
        };
        ui.painter().add(shadow.as_shape(r, RAIO_JANELA));
    }
    ui.painter().rect(
        r,
        RAIO_JANELA,
        c.elevado.lerp_to_gamma(c.tinta_ativa, hot),
        Stroke::new(1. + hot, c.borda.lerp_to_gamma(c.primaria, hot)),
        egui::StrokeKind::Inside,
    );
}
/// Marcador da opção escolhida em uma fila de segmentos. Ele desliza de uma para outra.
pub fn thumb(ui: &Ui, id: egui::Id, area: egui::Rect, cell: egui::Rect) -> egui::Rect {
    let r = motion::slide(ui.ctx(), id, area, cell);
    ui.painter().rect_filled(r, RAIO - 2, t(ui).primaria);
    r
}
/// Cor do texto conforme o marcador cobre a opção.
pub fn covered(ui: &Ui, thumb: Option<egui::Rect>, cell: egui::Rect) -> Color32 {
    let c = t(ui);
    let over = thumb.map_or(0., |r| {
        let both = r.intersect(cell);
        if both.is_positive() {
            (both.area() / cell.area()).clamp(0., 1.)
        } else {
            0.
        }
    });
    c.tinta.lerp_to_gamma(c.sobre_primaria, over)
}
/// Seta que gira para baixo quando `open` vai de 0 a 1.
pub fn arrow(p: &egui::Painter, at: egui::Pos2, open: f32, ink: Color32) {
    let turn = egui::emath::Rot2::from_angle(open * std::f32::consts::FRAC_PI_2);
    let point = |x, y| at + turn * vec2(x, y);
    p.line(
        vec![point(-2., -4.), point(2., 0.), point(-2., 4.)],
        Stroke::new(1.6_f32, ink),
    );
}
/// Texto curto sobre a área de desenho, legível em cima do papel e da base.
pub fn tag(
    p: &egui::Painter,
    pos: egui::Pos2,
    align: egui::Align2,
    text: impl ToString,
    font: FontId,
) {
    let c = of(p.ctx());
    let galley = p.layout_no_wrap(text.to_string(), font, c.tinta);
    let r = align.anchor_size(pos, galley.size());
    p.rect(
        r.expand2(vec2(4., 1.)),
        RAIO,
        c.painel.gamma_multiply(0.92),
        Stroke::new(1_f32, c.borda),
        egui::StrokeKind::Outside,
    );
    p.galley(r.min, galley, c.tinta);
}

#[test]
fn theme_has_readable_contrast() {
    let light = |c: Color32| {
        let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| {
            let v = f64::from(v) / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let ratio = |a, b| {
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        if a > b { a / b } else { b / a }
    };
    assert!((ratio(Color32::WHITE, Color32::BLACK) - 21.).abs() < 0.01);
    for (tema, name) in TEMAS {
        let c = tema.cores();
        for (what, ink, back, min) in [
            ("tinta", c.tinta, c.painel, 4.5),
            ("apoio", c.apoio, c.painel, 4.5),
            ("erro", c.erro, c.painel, 4.5),
            ("aviso", c.aviso, c.painel, 4.5),
            ("ok", c.ok, c.painel, 4.5),
            ("suporte1", c.suporte1, c.painel, 4.5),
            ("suporte2", c.suporte2, c.painel, 4.5),
            ("sobre_primaria", c.sobre_primaria, c.primaria, 4.5),
            ("base_tinta", c.base_tinta, c.base, 4.5),
            ("borda_forte", c.borda_forte, c.painel, 3.),
            // Combinações que a interface usa além das pedidas.
            ("texto do item ativo", c.ativo, c.tinta_ativa, 4.5),
            ("moldura do teclado", c.primaria, c.painel, 3.),
            ("moldura do teclado nas faixas", c.primaria, c.janela, 3.),
            ("tinta nas faixas", c.tinta, c.janela, 4.5),
            ("apoio nas faixas", c.apoio, c.janela, 4.5),
            ("tinta em campos", c.tinta, c.elevado, 4.5),
            ("tinta em botão sob o ponteiro", c.tinta, c.tinta_ativa, 4.5),
        ] {
            let value = ratio(ink, back);
            assert!(value >= min, "{name} · {what}: {value:.2}");
        }
    }
}
#[test]
fn every_sign_in_the_texts_has_a_drawing() {
    let ctx = egui::Context::default();
    style(&ctx);
    let _ = ctx.run(Default::default(), |_| {});
    for file in std::fs::read_dir("src").unwrap().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".rs") {
            continue;
        }
        let text = std::fs::read_to_string(file.path()).unwrap();
        for (n, line) in text.lines().enumerate() {
            let line = line.split("//").next().unwrap();
            // O sinal de troca só aparece ao limpar arquivos exportados.
            for c in line.chars().filter(|c| !c.is_ascii() && *c != '\u{fffd}') {
                let ok = ctx.fonts(|f| f.has_glyph(&FontId::proportional(13.), c));
                assert!(ok, "{name}:{} usa {c:?}, que vira um quadradinho", n + 1);
            }
        }
    }
}

#[test]
fn the_theme_changes_little_by_little_and_at_once_without_motion() {
    let ctx = egui::Context::default();
    style(&ctx);
    let frame = |time: f64, tema| {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut seen = Color32::TRANSPARENT;
        let _ = ctx.run(input, |ctx| {
            apply(ctx, tema, false);
            seen = of(ctx).painel;
        });
        seen
    };
    motion::apply(&ctx, true);
    assert_eq!(frame(1., Tema::Carbono), ESCURO.painel);
    let light: Vec<u8> = (0..=6)
        .map(|i| frame(2. + f64::from(i) * PASSAGE / 6., Tema::Pluma).r())
        .collect();
    assert!(
        light.is_sorted() && light[3] > 60 && light[3] < 200,
        "{light:?}"
    );
    assert_eq!(frame(3., Tema::Pluma), CLARO.painel);
    motion::apply(&ctx, false);
    assert_eq!(frame(4., Tema::Carbono), ESCURO.painel);
}
