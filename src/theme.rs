// SPDX-License-Identifier: GPL-3.0-or-later
//! Aparência do programa: as cores dos três temas, medidas e letras.
//! Sobre o papel vale sempre [`CLARO`], porque a folha é branca em todos.
use crate::motion;
use eframe::egui::{
    self, Color32, FontFamily, FontId, Stroke, Theme, Ui, Visuals, pos2,
    style::{HandleShape, WidgetVisuals},
    vec2,
};
use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tema {
    #[default]
    Carbono,
    Pluma,
    Palco,
}
pub const TEMAS: [(Tema, &str); 3] = [
    (Tema::Carbono, "Carbono"),
    (Tema::Pluma, "Pluma"),
    (Tema::Palco, "Palco"),
];
impl Tema {
    pub fn cores(self) -> &'static Cores {
        match self {
            Self::Carbono => &ESCURO,
            Self::Pluma => &CLARO,
            Self::Palco => &PALCO,
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Carbono => Self::Pluma,
            Self::Pluma => Self::Palco,
            Self::Palco => Self::Carbono,
        }
    }
}
thread_local! {
    /// O tema escuro em uso. O egui só distingue claro de escuro.
    static NOITE: Cell<Tema> = const { Cell::new(Tema::Carbono) };
    static NOW: Cell<Tema> = const { Cell::new(Tema::Carbono) };
    static VIDRO: Cell<bool> = const { Cell::new(false) };
}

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
    /// Faixas e painéis sobre as luzes do fundo.
    pub vidro: Color32,
    /// Janelas e menus, por cima do desenho desfocado.
    pub solta: Color32,
    pub luzes: [Color32; 3],
    /// Bico, luz e sombra da marca.
    pub marca: [Color32; 3],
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
/// Pluma: claro, com o vermelho nos botões.
pub static CLARO: Cores = Cores {
    janela: cor(0xF4F0F2),
    painel: cor(0xFFFFFF),
    elevado: cor(0xFAF8F9),
    borda: cor(0xE2DBDE),
    contorno: cor(0xD0C6CA),
    borda_forte: cor(0x8C7F83),
    tinta: cor(0x1C1314),
    apoio: cor(0x66575A),
    primaria: cor(0xA8120F),
    sobre_primaria: cor(0xFFFFFF),
    tinta_ativa: cor(0xF6E3E2),
    ativo: cor(0x980F0E),
    area: cor(0xEFEBED),
    base: cor(0xDAD3D6),
    base_tinta: cor(0x54474A),
    suporte1: cor(0xC0260F),
    suporte2: cor(0x4338A0),
    giro: cor(0x2E7D32),
    erro: cor(0xB3261E),
    aviso: cor(0x8A5300),
    ok: cor(0x1E6B3A),
    vidro: veu(0xFFFFFF, 150),
    solta: veu(0xFFFFFF, 205),
    luzes: [veu(0xC42212, 50), veu(0xE8794A, 64), veu(0xA8120F, 20)],
    marca: [cor(0xE8794A), cor(0xA8120F), cor(0x7E0D10)],
};
/// Carbono: preto com luzes suaves, vermelho e branco. É o tema de fábrica.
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
    luzes: [veu(0xFFFFFF, 36), veu(0xFFFFFF, 30), veu(0xFFFFFF, 22)],
    marca: [cor(0xE01B1F), cor(0xFFFFFF), cor(0xC6C6CC)],
};
/// Palco: vermelho profundo, com os botões brancos.
pub static PALCO: Cores = Cores {
    janela: cor(0x57090D),
    painel: cor(0x5E0F13),
    elevado: cor(0x6F1C21),
    borda: cor(0x7C2A2E),
    contorno: cor(0x8E4246),
    borda_forte: cor(0xD19A96),
    tinta: cor(0xFBF4F3),
    apoio: cor(0xE0BDB8),
    primaria: cor(0xF6F2F3),
    sobre_primaria: cor(0x7E0D10),
    tinta_ativa: cor(0x7F383C),
    ativo: cor(0xFFFFFF),
    area: cor(0x4A080D),
    base: cor(0x6B1013),
    base_tinta: cor(0xF0CFCB),
    suporte1: cor(0xFFB3A8),
    suporte2: cor(0xC9C4FF),
    giro: cor(0xA6EBC0),
    erro: cor(0xFFC2BB),
    aviso: cor(0xFFD58A),
    ok: cor(0xA6EBC0),
    vidro: veu(0x600E12, 148),
    solta: veu(0x621014, 222),
    luzes: [veu(0xC42812, 150), veu(0xAA2810, 130), veu(0x140305, 80)],
    marca: [cor(0xE8794A), cor(0xFFFFFF), cor(0xD6C6C8)],
};
/// Amarelo das miniaturas de formato.
pub const TRENA: Color32 = cor(0xE9A23B);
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
    if dark { NOITE.get().cores() } else { &CLARO }
}
/// Fundo das faixas e dos painéis presos à borda.
pub fn faixa() -> Color32 {
    let c = NOW.get().cores();
    if VIDRO.get() { c.vidro } else { c.janela }
}
/// Fundo de janela solta e de menu.
pub fn solta() -> Color32 {
    let c = NOW.get().cores();
    if VIDRO.get() { c.solta } else { c.painel }
}
/// Fundo da área de desenho, que com o vidro deixa ver as luzes.
pub fn area() -> Color32 {
    if VIDRO.get() {
        Color32::TRANSPARENT
    } else {
        NOW.get().cores().area
    }
}
pub fn vidro() -> bool {
    VIDRO.get()
}
/// Centro, em partes da janela, tamanho e luz de cada ponto claro do fundo.
const LUZES: [([f32; 2], [f32; 2], usize); 5] = [
    ([0.07, 0.], [0.72, 0.89], 0),
    ([0.97, 0.88], [0.69, 0.96], 1),
    ([0.88, -0.04], [0.63, 0.84], 2),
    ([0.38, 0.93], [0.5, 0.62], 2),
    ([0.57, 0.37], [0.36, 0.47], 2),
];
/// O fundo da janela inteira: a cor do tema com pontos de luz.
pub fn backdrop(ctx: &egui::Context) {
    let c = of(ctx);
    let p = ctx.layer_painter(egui::LayerId::background());
    let all = ctx.screen_rect();
    p.rect_filled(all, 0., c.area);
    if !VIDRO.get() {
        return;
    }
    // Do centro para a borda, a luz cai como uma lâmpada atrás de um vidro.
    const FALL: [(f32, f32); 6] = [
        (0., 1.),
        (0.2, 0.86),
        (0.4, 0.55),
        (0.6, 0.26),
        (0.8, 0.07),
        (1., 0.),
    ];
    const SIDES: u32 = 40;
    for ([x, y], [w, h], light) in LUZES {
        let center = all.min + vec2(x * all.width(), y * all.height());
        let half = vec2(w * all.width(), h * all.height()) / 2.;
        let mut mesh = egui::Mesh::default();
        for (far, part) in FALL {
            let ink = c.luzes[light].gamma_multiply(part);
            for i in 0..SIDES {
                let (s, k) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
                let at = center + vec2(k * half.x, s * half.y) * far;
                mesh.colored_vertex(pos2(at.x, at.y), ink);
            }
        }
        for ring in 0..FALL.len() as u32 - 1 {
            for i in 0..SIDES {
                let (a, b) = (ring * SIDES + i, ring * SIDES + (i + 1) % SIDES);
                mesh.add_triangle(a, b, a + SIDES);
                mesh.add_triangle(b, b + SIDES, a + SIDES);
            }
        }
        p.add(mesh);
    }
}
const REGULAR: &[u8] = include_bytes!("../fontes/InstrumentSans-Regular.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../fontes/InstrumentSans-SemiBold.ttf");
/// Letra dos títulos.
pub fn titulo(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("titulo".into()))
}

fn visuals(tema: Tema) -> Visuals {
    let c = tema.cores();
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
    dress(ctx, Tema::default(), false);
}
/// Escolhe o tema e se os painéis são de vidro.
pub fn apply(ctx: &egui::Context, tema: Tema, glass: bool) {
    let key = egui::Id::new("tema vestido");
    if ctx.data(|d| d.get_temp(key)) != Some((tema, glass)) || NOW.get() != tema {
        dress(ctx, tema, glass);
        ctx.data_mut(|d| d.insert_temp(key, (tema, glass)));
        ctx.request_repaint();
    }
}
fn dress(ctx: &egui::Context, tema: Tema, glass: bool) {
    NOW.set(tema);
    VIDRO.set(glass);
    let theme = if tema == Tema::Pluma {
        Theme::Light
    } else {
        NOITE.set(tema);
        Theme::Dark
    };
    ctx.set_visuals_of(theme, visuals(tema));
    ctx.set_theme(theme);
}
/// Contorno do controle que recebe o teclado.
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
