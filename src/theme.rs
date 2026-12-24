// SPDX-License-Identifier: GPL-3.0-or-later
//! Aparência do programa: as cores dos dois temas, medidas e letras.
//! Sobre o papel vale sempre [`CLARO`], porque a folha é branca nos dois.
use crate::motion;
use eframe::egui::{
    self, Color32, FontFamily, FontId, Stroke, Theme, Ui, Visuals,
    style::{HandleShape, WidgetVisuals},
    vec2,
};

pub struct Cores {
    /// Fundo das faixas.
    pub janela: Color32,
    /// Inspetor, janelas e menus.
    pub painel: Color32,
    /// Campos e cabeçalhos.
    pub elevado: Color32,
    pub borda: Color32,
    /// Contorno de campo e caixa.
    pub borda_forte: Color32,
    pub tinta: Color32,
    /// Texto secundário.
    pub apoio: Color32,
    pub primaria: Color32,
    pub sobre_primaria: Color32,
    /// Fundo do item ativo.
    pub tinta_ativa: Color32,
    /// Detalhe da marca e alça de giro. Nunca texto.
    pub trena: Color32,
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
}
const fn cor(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
pub static CLARO: Cores = Cores {
    janela: cor(0xF1EEF3),
    painel: cor(0xFFFFFF),
    elevado: cor(0xF8F6F9),
    borda: cor(0xD3CCD9),
    borda_forte: cor(0x8C8295),
    tinta: cor(0x261F2B),
    apoio: cor(0x62586A),
    primaria: cor(0x7A2E5D),
    sobre_primaria: cor(0xFFFFFF),
    tinta_ativa: cor(0xF3E3EC),
    trena: TRENA,
    area: cor(0xD6D0DA),
    base: cor(0xC3BAC9),
    base_tinta: cor(0x4A4053),
    suporte1: cor(0xB34700),
    suporte2: cor(0x4338A0),
    giro: cor(0x2E7D32),
    erro: cor(0xB3261E),
    aviso: cor(0x8A5300),
    ok: cor(0x1E6B3A),
};
pub static ESCURO: Cores = Cores {
    janela: cor(0x1B171F),
    painel: cor(0x262129),
    elevado: cor(0x302A35),
    borda: cor(0x463E4D),
    borda_forte: cor(0x8E8498),
    tinta: cor(0xF3EFF6),
    apoio: cor(0xB9AFC2),
    primaria: cor(0xE7A3C8),
    sobre_primaria: cor(0x33101F),
    tinta_ativa: cor(0x4A2A3D),
    trena: TRENA,
    area: cor(0x131015),
    base: cor(0x39323F),
    base_tinta: cor(0xC9BFD1),
    suporte1: cor(0xFFA25C),
    suporte2: cor(0xA9A2FF),
    giro: cor(0x7FD79B),
    erro: cor(0xFF9C92),
    aviso: cor(0xF0B85A),
    ok: cor(0x7FD79B),
};
pub const TRENA: Color32 = cor(0xF2B705);
/// Seleção e manipulação sobre a página, nos dois temas.
pub const SELECAO: Color32 = cor(0xA63F7E);
/// Encaixe em outras peças.
pub const ENCAIXE: Color32 = cor(0xE22696);
pub const GUIA: Color32 = cor(0x5B5BD6);
pub const GUIA_ATIVA: Color32 = cor(0x8A5300);
/// Resultado que ainda não foi aplicado.
pub const PREVIA: [u8; 3] = [67, 56, 160];
/// Raio de botões e campos, e de janelas soltas e menus.
pub const RAIO: u8 = 8;
pub const RAIO_JANELA: u8 = 12;

pub fn of(ctx: &egui::Context) -> &'static Cores {
    pick(ctx.theme() == Theme::Dark)
}
/// Cores do tema em uso.
pub fn t(ui: &Ui) -> &'static Cores {
    pick(ui.visuals().dark_mode)
}
fn pick(dark: bool) -> &'static Cores {
    if dark { &ESCURO } else { &CLARO }
}
/// Letra dos títulos. Sem a Segoe Semibold, é a mesma do texto.
pub fn titulo(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("titulo".into()))
}

fn visuals(dark: bool) -> Visuals {
    let c = pick(dark);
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
    v.widgets.inactive = state(c.elevado, c.borda_forte);
    v.widgets.hovered = state(c.tinta_ativa, c.primaria);
    v.widgets.active = state(c.tinta_ativa, c.primaria);
    v.widgets.open = state(c.tinta_ativa, c.borda_forte);
    // Também é o fundo do trecho marcado em um campo, então o texto comum tem de aparecer nele.
    v.selection.bg_fill = c.tinta_ativa;
    v.selection.stroke = line(c.primaria);
    v.text_cursor.stroke = Stroke::new(2_f32, c.primaria);
    v.panel_fill = c.painel;
    v.window_fill = c.painel;
    v.window_stroke = line(c.borda);
    v.window_corner_radius = RAIO_JANELA.into();
    v.menu_corner_radius = RAIO_JANELA.into();
    v.extreme_bg_color = c.elevado;
    v.faint_bg_color = c.elevado;
    v.code_bg_color = c.elevado;
    v.hyperlink_color = c.primaria;
    v.warn_fg_color = c.aviso;
    v.error_fg_color = c.erro;
    v.slider_trailing_fill = true;
    v.handle_shape = HandleShape::Circle;
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 45 }),
    };
    v.window_shadow = v.popup_shadow;
    v
}
/// Letras, medidas e os dois temas. O tema em uso é escolhido com [`apply`].
pub fn style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut load = |name: &str, path: &str| match std::fs::read(path) {
        Ok(data) => {
            let data = egui::FontData::from_owned(data);
            fonts.font_data.insert(name.into(), data.into());
            true
        }
        Err(_) => false,
    };
    let segoe = load("segoe", "C:/Windows/Fonts/segoeui.ttf");
    let semibold = load("semibold", "C:/Windows/Fonts/seguisb.ttf");
    let mut text = fonts.families[&FontFamily::Proportional].clone();
    if segoe {
        text.insert(0, "segoe".into());
    }
    let with = |on: bool, name: &str| {
        let mut list = text.clone();
        if on {
            list.insert(0, name.into());
        }
        list
    };
    let list = with(semibold, "semibold");
    fonts
        .families
        .insert(FontFamily::Name("titulo".into()), list);
    fonts.families.insert(FontFamily::Proportional, text);
    ctx.set_fonts(fonts);
    for theme in [Theme::Light, Theme::Dark] {
        ctx.set_visuals_of(theme, visuals(theme == Theme::Dark));
    }
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.button_padding = vec2(8., 4.);
        style.spacing.interact_size.y = 28.;
        style.spacing.icon_width = 18.;
        style.spacing.icon_width_inner = 10.;
        style.spacing.menu_margin = egui::Margin::same(8);
        // Quem liga o movimento é a janela de verdade, em `motion::apply`.
        style.animation_time = 0.;
    });
    apply(ctx, false);
}
pub fn apply(ctx: &egui::Context, dark: bool) {
    let theme = if dark { Theme::Dark } else { Theme::Light };
    if ctx.theme() != theme {
        ctx.set_theme(theme);
        ctx.request_repaint();
    }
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
        c.tinta.lerp_to_gamma(c.primaria, on)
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
    for (name, c) in [("claro", &CLARO), ("escuro", &ESCURO)] {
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
            ("primaria no item ativo", c.primaria, c.tinta_ativa, 4.5),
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
