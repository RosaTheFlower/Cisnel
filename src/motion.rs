// SPDX-License-Identifier: GPL-3.0-or-later
//! Movimento da interface: transições curtas, que nunca atrasam um comando.
//! Desligado, todo valor chega ao destino no mesmo quadro.
use eframe::egui::{Context, Id, Rect, Ui, UiBuilder, emath, layers::ShapeIdx, pos2, vec2};
use std::hash::Hash;

/// Realces e botões, em segundos.
const FAST: f32 = 0.11;
/// Painéis e seções.
const CALM: f32 = 0.17;

/// O Windows tem um ajuste para quem prefere a tela parada.
pub fn system_allows() -> bool {
    #[cfg(windows)]
    {
        const CLIENT_AREA_ANIMATION: u32 = 0x1042;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(action: u32, size: u32, out: *mut i32, flags: u32) -> i32;
        }
        let mut on = 1_i32;
        // SAFETY: esta consulta escreve um BOOL no endereço dado e não guarda o ponteiro.
        if unsafe { SystemParametersInfoW(CLIENT_AREA_ANIMATION, 0, &mut on, 0) } != 0 {
            return on != 0;
        }
    }
    true
}
/// Vale também para os menus e janelas do egui.
pub fn apply(ctx: &Context, on: bool) {
    let time = if on { FAST } else { 0. };
    if ctx.style().animation_time != time {
        ctx.all_styles_mut(|style| style.animation_time = time);
    }
}
pub fn on(ctx: &Context) -> bool {
    ctx.style().animation_time > 0.
}

fn toward(ctx: &Context, id: Id, on: bool, time: f32) -> f32 {
    if !self::on(ctx) {
        return f32::from(u8::from(on));
    }
    ctx.animate_bool_with_time_and_easing(id, on, time, emath::easing::cubic_out)
}
/// De 0 a 1 enquanto `on` valer, para realces.
pub fn fade(ctx: &Context, id: Id, on: bool) -> f32 {
    toward(ctx, id, on, FAST)
}
/// O mesmo, no tempo dos painéis.
pub fn open(ctx: &Context, id: Id, on: bool) -> f32 {
    toward(ctx, id, on, CALM)
}
/// Endereço de um controle desenhado à mão. Vale enquanto ele não muda de lugar na área.
pub fn spot(ui: &Ui, r: Rect) -> Id {
    let at = (r.min - ui.max_rect().min).round();
    // Duas linhas de botões têm o mesmo `id` e só se distinguem pelo número único.
    ui.unique_id().with(("realce", at.x as i32, at.y as i32))
}
/// Desliza até `target`. A posição é contada a partir de `origin`, para a rolagem não animar.
pub fn slide(ctx: &Context, id: Id, origin: Rect, target: Rect) -> Rect {
    if !on(ctx) {
        return target;
    }
    let go = |k: &str, v: f32| ctx.animate_value_with_time(id.with(k), v, CALM);
    let from = origin.min.to_vec2();
    let a = target.min - from;
    let b = target.max - from;
    Rect::from_min_max(
        pos2(go("x", a.x), go("y", a.y)) + from,
        pos2(go("u", b.x), go("v", b.y)) + from,
    )
}
/// Abre e fecha um conteúdo empurrando o que vem depois.
pub fn reveal(ui: &mut Ui, salt: impl Hash + Copy, on: bool, add: impl FnOnce(&mut Ui)) {
    let k = open(ui.ctx(), ui.id().with((salt, "abertura")), on);
    if k <= 0. || !on {
        return;
    }
    let area = ui.available_rect_before_wrap();
    let mut inner = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(area));
    let height = ui.id().with((salt, "altura"));
    if k < 1. {
        // A altura final vem do quadro anterior. No primeiro ainda não se sabe.
        let known = ui.data(|d| d.get_temp(height)).unwrap_or(0_f32);
        let mut clip = area.intersect(ui.clip_rect());
        clip.max.y = clip.max.y.min(area.top() + known * k);
        inner.set_clip_rect(clip);
        inner.multiply_opacity(k);
    }
    add(&mut inner);
    let full = inner.min_rect();
    ui.data_mut(|d| d.insert_temp(height, full.height()));
    let size = vec2(full.width(), full.height() * k);
    ui.advance_cursor_after_rect(Rect::from_min_size(full.min, size));
}

/// Brilho de 1 a 0 depois que `text` muda.
pub fn flash(ctx: &Context, id: Id, text: &str) -> f32 {
    const TIME: f64 = 1.4;
    let (id, now) = (id.with("brilho"), ctx.input(|i| i.time));
    let last: Option<(String, f64)> = ctx.data(|d| d.get_temp(id));
    let since = match last {
        Some((old, at)) if old == text => at,
        // Na abertura do programa nada mudou ainda.
        last => {
            let at = if last.is_some() { now } else { now - TIME };
            ctx.data_mut(|d| d.insert_temp(id, (text.to_owned(), at)));
            at
        }
    };
    let k = 1. - (now - since) / TIME;
    if k <= 0. || !on(ctx) {
        return 0.;
    }
    ctx.request_repaint();
    emath::easing::cubic_in(k as f32).min(1.)
}
/// Guarda qual tela está aberta. Ao trocar, a nova surge aos poucos.
pub fn screen(ctx: &Context, key: impl Hash) {
    let k = enter(ctx, Id::new("tela"), key);
    ctx.data_mut(|d| d.insert_temp(Id::new("tela à vista"), k));
}
/// Conteúdo que sobe e surge quando a tela abre. `order` diz a vez dele na fila.
pub fn rise<R>(ui: &mut Ui, order: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    const TIME: f32 = 0.34;
    const STEP: f32 = 0.035;
    let ctx = ui.ctx().clone();
    let k = if on(&ctx) {
        let key = Id::new("tela").with("chegada");
        let turn: Option<(u64, u32)> = ctx.data(|d| d.get_temp(Id::new("tela")));
        let now = ctx.input(|i| i.time);
        // Cada troca de tela conta o tempo de novo.
        let since = match ctx.data(|d| d.get_temp::<(Option<(u64, u32)>, f64)>(key)) {
            Some((last, at)) if last == turn => (now - at) as f32,
            _ => {
                ctx.data_mut(|d| d.insert_temp(key, (turn, now)));
                0.
            }
        };
        ((since - STEP * order as f32) / TIME).clamp(0., 1.)
    } else {
        1.
    };
    if k >= 1. {
        return add(ui);
    }
    ctx.request_repaint();
    let k = emath::easing::cubic_out(k);
    let layer = ui.layer_id();
    let next = || ctx.graphics_mut(|g| g.entry(layer).next_idx());
    let from = next();
    let before = ui.opacity();
    ui.set_opacity(before * k);
    let out = add(ui);
    ui.set_opacity(before);
    let to = next();
    let down = vec2(0., 22. * (1. - k));
    ctx.graphics_mut(|g| {
        for i in from.0..to.0 {
            g.entry(layer)
                .mutate_shape(ShapeIdx(i), |s| s.shape.translate(down));
        }
    });
    out
}
/// Aplica o surgimento da tela atual a este conteúdo.
pub fn appear(ui: &mut Ui) {
    let k: f32 = ui
        .data(|d| d.get_temp(Id::new("tela à vista")))
        .unwrap_or(1.);
    if k < 1. {
        ui.multiply_opacity(k);
    }
}
fn enter(ctx: &Context, id: Id, key: impl Hash) -> f32 {
    let key = Id::new(key).value();
    let turn: (u64, u32) = ctx.data(|d| d.get_temp(id)).unwrap_or((key, 0));
    let turn = if turn.0 == key {
        turn
    } else {
        (key, turn.1 + 1)
    };
    ctx.data_mut(|d| d.insert_temp(id, turn));
    let at = id.with(turn.1);
    // O primeiro quadro começa em zero, para depois ir a um.
    if turn.1 > 0 && ctx.data(|d| d.get_temp::<bool>(at)).is_none() {
        ctx.data_mut(|d| d.insert_temp(at, true));
        ctx.request_repaint();
        return open(ctx, at, false);
    }
    open(ctx, at, true)
}

#[test]
fn motion_arrives_and_can_be_turned_off() {
    let ctx = Context::default();
    let (id, place) = (Id::new("a"), |x| {
        Rect::from_min_size(pos2(x, 0.), vec2(10., 10.))
    });
    let mut now = 0.;
    let mut step = |on, x| {
        now += 0.05;
        let input = eframe::egui::RawInput {
            time: Some(now),
            ..Default::default()
        };
        let mut seen = (0., 0.);
        let _ = ctx.run(input, |ctx| {
            seen = (
                fade(ctx, id, on),
                slide(ctx, id, place(0.), place(x)).left(),
            );
        });
        seen
    };
    apply(&ctx, false);
    assert_eq!(step(true, 90.), (1., 90.));
    apply(&ctx, true);
    step(false, 0.);
    for _ in 0..8 {
        step(false, 0.);
    }
    let (k, x) = step(true, 90.);
    assert!(k < 1. && x < 90.);
    let mut last = (k, x);
    for _ in 0..8 {
        let next = step(true, 90.);
        assert!(next.0 >= last.0 && next.1 >= last.1);
        last = next;
    }
    assert_eq!(last, (1., 90.));
}
