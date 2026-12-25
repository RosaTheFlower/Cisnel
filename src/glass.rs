// SPDX-License-Identifier: GPL-3.0-or-later
//! Vidro fosco: desfoca o que já foi desenhado atrás das janelas e dos menus.
//!
//! O egui não sabe desfocar. Antes do fundo de cada janela entra um desenho nosso, que
//! copia a tela, reduz a cópia a um quarto, borra em duas passadas e devolve no lugar.
//! Onde a placa de vídeo não permite, a janela fica com o fundo opaco.
use crate::theme;
use eframe::egui::{self, Rect, Shape, layers::ShapeIdx};
use eframe::egui_glow::{self, CallbackFn, ShaderVersion};
use eframe::glow::{self, HasContext};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};

/// Alcance do borrão, em pontos.
const BLUR: f32 = 26.;
/// A cópia menor que se borra.
const PART: i32 = 4;
static BROKEN: AtomicBool = AtomicBool::new(false);

/// Falso depois que a placa de vídeo recusou o efeito.
pub(crate) fn works() -> bool {
    !BROKEN.load(Relaxed)
}

/// Põe o vidro atrás do fundo de todas as janelas, menus e dicas à vista.
pub(crate) fn behind_windows(ctx: &egui::Context) {
    if !theme::vidro() {
        return;
    }
    let mut layers = ctx.memory(|m| m.layer_ids().collect::<Vec<_>>());
    layers.retain(|l| l.order != egui::Order::Background && l.order != egui::Order::Debug);
    for layer in layers {
        ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            let found = list
                .all_entries()
                .enumerate()
                .find_map(|(i, s)| Some((i, face(&s.shape)?)));
            let Some((at, (rect, radius, opacity))) = found else {
                return;
            };
            // Abre um lugar antes do fundo, empurrando o resto uma posição.
            let mut rest: Vec<_> = list.all_entries().skip(at).cloned().collect();
            let clip = rest[0].clip_rect;
            let last = rest[rest.len() - 1].clone();
            list.add(last.clip_rect, last.shape);
            let glass = Shape::Callback(pane(rect, radius, opacity));
            rest.insert(
                0,
                egui::epaint::ClippedShape {
                    clip_rect: clip,
                    shape: glass,
                },
            );
            for (i, s) in rest.into_iter().enumerate() {
                list.set(ShapeIdx(at + i), s.clip_rect, s.shape);
            }
        });
    }
}
/// O fundo de uma janela: um retângulo com o raio das janelas. Enquanto ela surge, a
/// transparência dele diz quanto do vidro mostrar.
fn face(shape: &Shape) -> Option<(Rect, f32, f32)> {
    let find = |shape: &Shape| {
        let Shape::Rect(r) = shape else { return None };
        let full = f32::from(theme::solta().a());
        let window = egui::CornerRadius::same(theme::RAIO_JANELA);
        // A sombra vem antes, com o mesmo raio, mas borrada.
        (r.corner_radius == window && r.blur_width == 0. && r.fill.a() > 0).then(|| {
            let opacity = (f32::from(r.fill.a()) / full).min(1.);
            (r.rect, f32::from(theme::RAIO_JANELA), opacity)
        })
    };
    match shape {
        Shape::Vec(list) => list.iter().find_map(find),
        one => find(one),
    }
}

fn pane(rect: Rect, radius: f32, opacity: f32) -> egui::PaintCallback {
    egui::PaintCallback {
        rect,
        callback: Arc::new(CallbackFn::new(move |info, painter| {
            if BROKEN.load(Relaxed) {
                return;
            }
            let mut kit = KIT.lock().unwrap_or_else(|e| e.into_inner());
            if kit.is_none() {
                match Kit::new(painter.gl()) {
                    Ok(new) => *kit = Some(new),
                    Err(_) => return BROKEN.store(true, Relaxed),
                }
            }
            if let Some(kit) = kit.as_mut()
                && kit.paint(painter, &info, rect, radius, opacity).is_err()
            {
                BROKEN.store(true, Relaxed);
            }
        })),
    }
}

static KIT: Mutex<Option<Kit>> = Mutex::new(None);

/// Programas e telas auxiliares, criados uma vez.
struct Kit {
    blur: glow::Program,
    place: glow::Program,
    vao: glow::VertexArray,
    copy: glow::Texture,
    small: [(glow::Texture, glow::Framebuffer); 2],
    size: [i32; 2],
}

const VERTEX: &str = "out vec2 uv;
void main() {
    uv = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(uv * 2.0 - 1.0, 0.0, 1.0);
}";
/// Uma passada do borrão, na direção de `step_`.
const SMEAR: &str = "in vec2 uv;
out vec4 color;
uniform sampler2D source;
uniform vec2 step_;
void main() {
    vec4 sum = vec4(0.0);
    float weight = 0.0;
    for (int i = -12; i <= 12; i++) {
        float x = float(i) / 12.0;
        float w = exp(-4.5 * x * x);
        sum += texture(source, uv + step_ * x) * w;
        weight += w;
    }
    color = sum / weight;
}";
/// Devolve o borrão recortado no contorno da janela.
const PLACE: &str = "in vec2 uv;
out vec4 color;
uniform sampler2D source;
uniform vec2 half_;
uniform float radius;
uniform float opacity;
uniform vec4 part;
void main() {
    vec2 p = abs((uv - 0.5) * 2.0 * half_) - half_ + radius;
    float far = length(max(p, 0.0)) + min(max(p.x, p.y), 0.0) - radius;
    float inside = clamp(0.5 - far, 0.0, 1.0) * opacity;
    color = vec4(texture(source, part.xy + uv * part.zw).rgb * inside, inside);
}";

impl Kit {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let version = ShaderVersion::get(gl);
        if !version.is_new_shader_interface() {
            return Err("Placa de vídeo sem o recurso".into());
        }
        // SAFETY: chamadas comuns do OpenGL, no contexto ativo do egui e na linha dele.
        unsafe {
            let build = |body: &str| {
                let program = gl.create_program()?;
                let mut parts = Vec::new();
                for (kind, text) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, body)] {
                    let shader = gl.create_shader(kind)?;
                    let precision = if version.is_embedded() {
                        "precision highp float;"
                    } else {
                        ""
                    };
                    let head = version.version_declaration();
                    gl.shader_source(shader, &format!("{head}\n{precision}\n{text}"));
                    gl.compile_shader(shader);
                    if !gl.get_shader_compile_status(shader) {
                        return Err(gl.get_shader_info_log(shader));
                    }
                    gl.attach_shader(program, shader);
                    parts.push(shader);
                }
                gl.link_program(program);
                if !gl.get_program_link_status(program) {
                    return Err(gl.get_program_info_log(program));
                }
                for shader in parts {
                    gl.detach_shader(program, shader);
                    gl.delete_shader(shader);
                }
                Ok(program)
            };
            let texture = || {
                let t = gl.create_texture()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                for (key, value) in [
                    (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                    (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                    (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                    (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
                }
                Ok::<_, String>(t)
            };
            Ok(Self {
                blur: build(SMEAR)?,
                place: build(PLACE)?,
                vao: gl.create_vertex_array()?,
                copy: texture()?,
                small: [
                    (texture()?, gl.create_framebuffer()?),
                    (texture()?, gl.create_framebuffer()?),
                ],
                size: [0; 2],
            })
        }
    }
    /// Tela menor, refeita quando a janela do programa muda de tamanho.
    fn resize(&mut self, gl: &glow::Context, size: [i32; 2]) -> Result<(), String> {
        if self.size == size {
            return Ok(());
        }
        // SAFETY: como em `new`. As texturas pertencem a este conjunto.
        unsafe {
            for (texture, frame) in self.small {
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    size[0],
                    size[1],
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(texture),
                    0,
                );
                if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                    return Err("Tela auxiliar recusada".into());
                }
            }
        }
        self.size = size;
        Ok(())
    }
    fn paint(
        &mut self,
        painter: &egui_glow::Painter,
        info: &egui::PaintCallbackInfo,
        rect: Rect,
        radius: f32,
        opacity: f32,
    ) -> Result<(), String> {
        let gl = painter.gl();
        let px = info.pixels_per_point;
        let [w, h] = info.screen_size_px.map(|v| v as i32);
        if w < PART || h < PART {
            return Ok(());
        }
        let reach = BLUR * px;
        // SAFETY: como em `new`. O egui refaz o próprio estado depois de cada desenho nosso.
        unsafe {
            let screen = painter.intermediate_fbo();
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.active_texture(glow::TEXTURE0);
            self.resize(gl, [w / PART, h / PART])?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.copy));
            gl.copy_tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8, 0, 0, w, h, 0);
            gl.bind_vertex_array(Some(self.vao));
            gl.use_program(Some(self.blur));
            gl.uniform_1_i32(gl.get_uniform_location(self.blur, "source").as_ref(), 0);
            let step = gl.get_uniform_location(self.blur, "step_");
            gl.viewport(0, 0, w / PART, h / PART);
            // Só a região da janela e o alcance do borrão em volta dela.
            gl.enable(glow::SCISSOR_TEST);
            let side = |v: f32| (v / PART as f32) as i32;
            let around = rect.expand(BLUR * 2.);
            gl.scissor(
                side(around.left() * px),
                side(h as f32 - around.bottom() * px),
                side(around.width() * px) + 2,
                side(around.height() * px) + 2,
            );
            // Na segunda volta os degraus da redução somem.
            let turns = [
                (self.copy, 0, [reach / w as f32, 0.]),
                (self.small[0].0, 1, [0., reach / h as f32]),
                (self.small[1].0, 0, [reach * 0.4 / w as f32, 0.]),
                (self.small[0].0, 1, [0., reach * 0.4 / h as f32]),
            ];
            for (source, target, [x, y]) in turns {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.small[target].1));
                gl.bind_texture(glow::TEXTURE_2D, Some(source));
                gl.uniform_2_f32(step.as_ref(), x, y);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }

            gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
            let clip = info.clip_rect_in_pixels();
            gl.scissor(
                clip.left_px,
                clip.from_bottom_px,
                clip.width_px,
                clip.height_px,
            );
            gl.enable(glow::BLEND);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            let view = info.viewport_in_pixels();
            let [x, y] = [view.left_px, view.from_bottom_px].map(|v| v as f32);
            let [wide, tall] = [view.width_px, view.height_px].map(|v| v as f32);
            gl.viewport(
                view.left_px,
                view.from_bottom_px,
                view.width_px,
                view.height_px,
            );
            gl.use_program(Some(self.place));
            gl.bind_texture(glow::TEXTURE_2D, Some(self.small[1].0));
            let at = |name| gl.get_uniform_location(self.place, name);
            gl.uniform_1_i32(at("source").as_ref(), 0);
            gl.uniform_2_f32(at("half_").as_ref(), wide / 2., tall / 2.);
            gl.uniform_1_f32(at("radius").as_ref(), radius * px);
            gl.uniform_1_f32(at("opacity").as_ref(), opacity);
            let [w, h] = [w as f32, h as f32];
            gl.uniform_4_f32(at("part").as_ref(), x / w, y / h, wide / w, tall / h);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
        }
        Ok(())
    }
}

#[test]
fn glass_goes_right_under_the_window_and_keeps_the_order() {
    let ctx = egui::Context::default();
    theme::style(&ctx);
    let draw = |glass: bool| {
        let mut out = Default::default();
        // O tamanho da janela só se conhece no segundo quadro.
        for _ in 0..3 {
            out = ctx.run(Default::default(), |ctx| {
                theme::apply(ctx, theme::Tema::Carbono, glass);
                egui::Window::new("Vidro").show(ctx, |ui| ui.label("Texto"));
                behind_windows(ctx);
            });
        }
        out.shapes
    };
    let is_glass = |s: &egui::epaint::ClippedShape| matches!(s.shape, Shape::Callback(_));
    let plain = draw(false);
    assert!(!plain.iter().any(is_glass));
    let shapes = draw(true);
    let at = shapes.iter().position(is_glass).unwrap();
    assert_eq!(shapes.iter().filter(|s| is_glass(s)).count(), 1);
    let (rect, ..) = face(&shapes[at + 1].shape).unwrap();
    let Shape::Callback(pane) = &shapes[at].shape else {
        unreachable!()
    };
    assert_eq!(pane.rect, rect);
    assert_eq!(shapes.len(), plain.len() + 1);
    theme::apply(&ctx, theme::Tema::Carbono, false);
}
