// SPDX-License-Identifier: GPL-3.0-or-later
//! Inspetor das seções: ao lado do desenho, por cima dele em janela estreita, ou solto.
//! Abrir, fechar ou mover nunca muda o zoom nem a posição guardados.
use super::*;
use crate::icons::{self, Icon};
use crate::motion;
use crate::sections::Section;
use crate::theme::RAIO_JANELA;
use egui::{Align2, CursorIcon, FontId, Id, Rect, Sense, UiBuilder, pos2};

pub(crate) const HEADER: f32 = 30.;
const MIN_HEIGHT: f32 = 96.;
/// Largura normal, menor e maior do inspetor.
const WIDTH: f32 = 304.;
const LEAST: f32 = 280.;
const MOST: f32 = 420.;
const BESIDE: &str = "inspetor ao lado";

fn fit_panel(bounds: Rect, preferred: Vec2, saved: Option<[f32; 4]>) -> Rect {
    let [x, y, w, h] = saved
        .filter(|values| values.iter().all(|v| v.is_finite()))
        .unwrap_or([
            bounds.right() - preferred.x - GAP,
            bounds.top() + GAP,
            preferred.x,
            preferred.y,
        ]);
    // Altura zero: o usuário só moveu o painel e a altura continua automática.
    let h = if h < 1. { preferred.y } else { h };
    let size = vec2(w, h).max(vec2(LEAST, MIN_HEIGHT)).min(bounds.size());
    let origin = pos2(x, y).min(bounds.max - size).max(bounds.min);
    Rect::from_min_size(origin, size)
}

/// Distância em que a janela solta gruda na borda, e a folga que ela deixa.
const PULL: f32 = 14.;
const GAP: f32 = 8.;
/// A janela gruda de leve nos lados e nos cantos da área.
pub(crate) fn magnet(bounds: Rect, r: Rect) -> Rect {
    let room = bounds.shrink(GAP);
    let pull = |low: f32, high: f32, least: f32, most: f32| {
        if (low - least).abs() < PULL {
            least - low
        } else if (high - most).abs() < PULL {
            most - high
        } else {
            0.
        }
    };
    r.translate(vec2(
        pull(r.left(), r.right(), room.left(), room.right()),
        pull(r.top(), r.bottom(), room.top(), room.bottom()),
    ))
}
fn head_button(ui: &Ui, r: Rect, icon: Icon, tip: &str) -> egui::Response {
    let res = ui.interact(r, ui.id().with(tip), Sense::click());
    crate::help::info(&res, || {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip)
    });
    let ink = theme::face(ui, r, false, res.hovered(), true);
    let size = if icon == Icon::Close { 14. } else { 17. };
    icons::paint(ui.painter(), r.center(), size, icon, ink);
    res.on_hover_text(tip)
}
/// Desenha o painel com a barra de título. Devolve as respostas de mover,
/// recolher e fechar.
pub(crate) fn panel_face(
    ui: &Ui,
    id: Id,
    panel: Rect,
    title: &str,
    collapsed: bool,
) -> [egui::Response; 3] {
    let c = t(ui);
    let shadow = ui.visuals().window_shadow;
    ui.painter().add(shadow.as_shape(panel, RAIO_JANELA));
    ui.painter().rect_filled(panel, RAIO_JANELA, theme::solta());
    let mut header = panel;
    header.set_height(HEADER);
    let radius = if collapsed {
        egui::CornerRadius::same(RAIO_JANELA)
    } else {
        egui::CornerRadius {
            nw: RAIO_JANELA,
            ne: RAIO_JANELA,
            ..Default::default()
        }
    };
    let ink = c.tinta;
    ui.painter()
        .rect_filled(header, radius, c.elevado.gamma_multiply(0.5));
    if !collapsed {
        ui.painter().hline(
            header.x_range(),
            header.bottom(),
            Stroke::new(1_f32, c.borda),
        );
    }
    ui.painter().rect_stroke(
        panel,
        RAIO_JANELA,
        Stroke::new(1_f32, c.borda),
        egui::StrokeKind::Outside,
    );
    let fold = Rect::from_min_size(panel.min, vec2(22., HEADER));
    let close = Rect::from_min_size(header.right_top() - vec2(28., 0.), vec2(28., HEADER));
    let handle = Rect::from_min_max(fold.right_top(), close.left_bottom());
    let drag = ui
        .interact(handle, id.with("move"), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::Grab);
    let toggle = ui
        .interact(fold, id.with("collapse"), Sense::click())
        .on_hover_text(if collapsed {
            "Expandir painel"
        } else {
            "Recolher painel"
        });
    let dismiss = ui
        .interact(close, id.with("close"), Sense::click())
        .on_hover_text("Fechar painel");
    let p = ui.painter();
    p.text(
        handle.left_center(),
        Align2::LEFT_CENTER,
        title,
        theme::titulo(13.),
        ink,
    );
    let look = |res: &egui::Response| if res.hovered() { c.ativo } else { ink };
    let turn = motion::fade(ui.ctx(), id.with("seta"), !collapsed);
    theme::arrow(p, fold.center(), turn, look(&toggle));
    icons::paint(p, close.center(), 14., Icon::Close, look(&dismiss));
    [drag, toggle, dismiss]
}

impl App {
    /// Quanto do inspetor está à vista, de 0 a 1.
    pub(super) fn inspector_open(&self, ctx: &egui::Context) -> f32 {
        let on = self.desktop.inspector && self.section().is_some();
        motion::open(ctx, Id::new("inspetor à vista"), on)
    }
    pub(super) fn inspector(&mut self, ctx: &egui::Context, area: Rect, shown: f32) {
        let Some(open) = self.section() else {
            return;
        };
        if self.settings.inspector_loose {
            if self.desktop.inspector {
                self.inspector_window(ctx, area, open);
            }
            return;
        }
        // Estreita: o inspetor passa por cima do desenho, colado ao índice.
        let width = self.inspector_width();
        let size = vec2(width.min(area.width()), area.height());
        let left = area.right() - size.x * shown;
        let panel = Rect::from_min_size(pos2(left, area.top()), size);
        egui::Area::new(Id::new("inspetor por cima"))
            .fixed_pos(panel.min)
            .default_size(size)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_min_size(size);
                ui.set_max_size(size);
                ui.set_clip_rect(area);
                let c = t(ui);
                let shadow = ui.visuals().popup_shadow;
                ui.painter().add(shadow.as_shape(panel, 0));
                ui.painter().rect_filled(panel, 0., c.painel);
                ui.painter()
                    .vline(panel.left(), panel.y_range(), Stroke::new(1_f32, c.borda));
                ui.interact(panel, ui.id().with("fundo"), Sense::click_and_drag());
                self.docked(ui, open);
            });
    }
    pub(crate) fn inspector_width(&self) -> f32 {
        let asked = self.settings.inspector_width.unwrap_or(WIDTH);
        if asked.is_finite() {
            asked.clamp(LEAST, MOST)
        } else {
            WIDTH
        }
    }
    /// Acoplado em janela larga: o desenho encolhe ao lado dele.
    pub(super) fn inspector_beside(&mut self, ctx: &egui::Context, k: f32) -> bool {
        let wide = ctx.screen_rect().width() >= 1000.;
        let Some(open) = self
            .section()
            .filter(|_| wide && !self.settings.inspector_loose)
        else {
            return false;
        };
        let width = self.inspector_width();
        let frame = Frame::new().fill(theme::faixa());
        // O conteúdo tem endereço próprio, para guardar a rolagem ao abrir e fechar.
        let inside = |ui: &mut Ui| {
            let whole = ui.max_rect();
            let wide = if k < 1. { width } else { whole.width() };
            let place = Rect::from_min_size(whole.min, vec2(wide, whole.height()));
            let builder = UiBuilder::new().max_rect(place).layer_id(ui.layer_id());
            let mut body = Ui::new(ctx.clone(), Id::new("conteúdo do inspetor"), builder);
            body.set_clip_rect(whole.intersect(ui.clip_rect()));
            self.docked(&mut body, open);
            ui.set_min_size(whole.size());
        };
        if k < 1. {
            egui::SidePanel::right("inspetor em movimento")
                .exact_width((width * k).max(1.))
                .resizable(false)
                .frame(frame)
                .show(ctx, inside);
            return true;
        }
        let shown = egui::SidePanel::right(BESIDE)
            .default_width(width)
            .width_range(LEAST..=MOST)
            .resizable(true)
            .frame(frame)
            .show(ctx, inside);
        let now = shown.response.rect.width().round();
        if (now - width).abs() >= 1. {
            self.settings.inspector_width = Some(now);
        }
        true
    }
    pub(crate) fn reset_inspector(&mut self, ctx: &egui::Context) {
        self.settings.inspector_width = None;
        self.settings.panels.clear();
        ctx.data_mut(|d| d.remove::<egui::containers::panel::PanelState>(Id::new(BESIDE)));
    }
    /// Cabeçalho do grupo e as seções dele.
    fn docked(&mut self, ui: &mut Ui, open: &'static Section) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let c = t(ui);
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
        crate::ui::marca(ui, "inspetor", ui.max_rect());
        ui.painter().text(
            head.left_center() + vec2(12., 0.),
            Align2::LEFT_CENTER,
            open.group,
            theme::titulo(14.),
            c.tinta,
        );
        let at = |k: f32| {
            let middle = head.right_center() - vec2(20. + 30. * k, 0.);
            Rect::from_center_size(middle, Vec2::splat(26.))
        };
        if head_button(ui, at(0.), Icon::Close, "Fechar").clicked() {
            self.desktop.inspector = false;
        }
        let loose = at(1.);
        crate::ui::marca(ui, "inspetor.soltar", loose);
        if head_button(ui, loose, Icon::Float, "Soltar em uma janela").clicked() {
            self.settings.inspector_loose = true;
        }
        self.accordion(ui, open);
    }
    /// Todas as seções do grupo, com uma aberta. Devolve a altura do conteúdo.
    fn accordion(&mut self, ui: &mut Ui, open: &'static Section) -> f32 {
        let c = t(ui);
        let seen = Id::new("seção vista no inspetor");
        let folded = Id::new("seção recolhida");
        let fresh = ui.data(|d| d.get_temp::<&'static str>(seen)) != Some(open.id);
        if fresh {
            ui.data_mut(|d| {
                d.insert_temp(seen, open.id);
                d.insert_temp(folded, false);
            });
        }
        let hidden = ui.data(|d| d.get_temp(folded)).unwrap_or(false);
        let mut next = None;
        let shown = egui::ScrollArea::vertical()
            .id_salt(("seções", open.group))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for s in SECTIONS.iter().filter(|s| s.group == open.group) {
                    let on = s.id == open.id;
                    let expanded = on && !hidden;
                    let (r, res) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 33.), Sense::click());
                    crate::help::info(&res, || {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::CollapsingHeader,
                            true,
                            expanded,
                            s.name,
                        )
                    });
                    let hot = motion::fade(ui.ctx(), res.id.with("ponteiro"), res.hovered());
                    let turn = motion::open(ui.ctx(), res.id.with("seta"), expanded);
                    let p = ui.painter();
                    let face = r.shrink2(vec2(6., 1.5));
                    let fill = c.tinta_ativa.gamma_multiply(turn.max(hot * 0.5));
                    p.rect_filled(face, theme::RAIO, fill);
                    let ink = if on { c.ativo } else { c.tinta };
                    theme::arrow(p, r.left_center() + vec2(18., 0.), turn, c.apoio);
                    icons::paint(p, r.left_center() + vec2(37., 0.), 16., s.icon, ink);
                    p.text(
                        r.left_center() + vec2(53., 0.),
                        Align2::LEFT_CENTER,
                        s.name,
                        FontId::proportional(13.),
                        ink,
                    );
                    if on && fresh {
                        // Sem animação: o que a pessoa vai clicar não foge do cursor.
                        let still = egui::style::ScrollAnimation::none();
                        ui.scroll_to_rect_animation(r, Some(Align::Min), still);
                    }
                    if res.clicked() {
                        if on {
                            ui.data_mut(|d| d.insert_temp(folded, !hidden));
                        } else {
                            next = Some(s);
                        }
                    }
                    motion::reveal(ui, s.id, expanded, |ui| {
                        Frame::new().inner_margin(12).show(ui, |ui| {
                            chrome(ui);
                            ui.set_width(ui.available_width());
                            ui.push_id(s.id, |ui| self.inspector_body(ui));
                        });
                    });
                }
                // Por último: uma lista interna que rola ficaria com o pedido.
                crate::theme::follow_focus(ui);
            });
        if let Some(s) = next {
            self.open_section(s);
        }
        shown.content_size.y
    }
    fn inspector_window(&mut self, ctx: &egui::Context, bounds: Rect, open: &'static Section) {
        const KEY: &str = "inspetor";
        // A altura segue o conteúdo medido no quadro anterior.
        let measure = Id::new(("altura do inspetor", open.id));
        let measured = ctx.data(|d| d.get_temp::<f32>(measure));
        let preferred = vec2(WIDTH, measured.unwrap_or(575.));
        let id = Id::new(KEY);
        let collapsed = ctx.data(|d| d.get_temp::<bool>(id.with("fold")).unwrap_or_default());
        let saved = self.settings.panels.get(KEY).copied();
        let full = fit_panel(bounds, preferred, saved);
        let mut panel = full;
        if collapsed {
            panel.set_height(HEADER);
        }
        egui::Area::new(id)
            .default_size(panel.size())
            .fixed_pos(panel.min)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_min_size(panel.size());
                ui.set_max_size(panel.size());
                crate::ui::marca(ui, KEY, panel);
                let [drag, toggle, dismiss] = panel_face(ui, id, panel, open.group, collapsed);
                let dock =
                    Rect::from_center_size(dismiss.rect.center() - vec2(27., 0.), Vec2::splat(24.));
                crate::ui::marca(ui, "inspetor.acoplar", dock);
                if head_button(ui, dock, Icon::Dock, "Acoplar à borda").clicked() {
                    self.settings.inspector_loose = false;
                }
                if dismiss.clicked() {
                    self.desktop.inspector = false;
                }
                if toggle.clicked() || drag.double_clicked() {
                    ctx.data_mut(|data| data.insert_temp(id.with("fold"), !collapsed));
                    ctx.request_repaint();
                }
                let mut next = full;
                // A posição da mão é guardada à parte. Sem isso, um passo pequeno nunca sairia
                // da borda em que a janela grudou.
                let hand = id.with("mão");
                if drag.drag_started() {
                    ctx.data_mut(|d| d.insert_temp(hand, full.min));
                }
                if drag.dragged() {
                    let from = ctx.data(|d| d.get_temp::<egui::Pos2>(hand));
                    let at = from.unwrap_or(full.min) + drag.drag_delta();
                    ctx.data_mut(|d| d.insert_temp(hand, at));
                    next = Rect::from_min_size(at, full.size());
                    if self.settings.panel_magnet.unwrap_or(true) {
                        // As réguas ficam por cima, no alto e à direita.
                        let mut room = bounds;
                        if self.desktop.rulers {
                            room.min.y += 17.;
                            room.max.x -= 20.;
                        }
                        let face = Rect::from_min_size(at, panel.size());
                        next = next.translate(magnet(room, face).min - at);
                    }
                }
                if !collapsed {
                    let body =
                        Rect::from_min_max(panel.min + vec2(0., HEADER), panel.max - vec2(0., 8.));
                    let mut inner =
                        ui.new_child(UiBuilder::new().max_rect(body).id_salt("contents"));
                    inner.set_clip_rect(body);
                    inner.spacing_mut().item_spacing = Vec2::ZERO;
                    let wanted = (self.accordion(&mut inner, open) + HEADER + 9.).round();
                    if measured != Some(wanted) {
                        ctx.data_mut(|d| d.insert_temp(measure, wanted));
                        ctx.request_repaint();
                    }
                    let grip = Rect::from_min_size(panel.max - Vec2::splat(12.), Vec2::splat(12.));
                    let resize = ui
                        .interact(grip, id.with("resize"), Sense::drag())
                        .on_hover_cursor(CursorIcon::ResizeNwSe);
                    let ink = if resize.hovered() {
                        t(ui).primaria
                    } else {
                        t(ui).borda_forte
                    };
                    for d in [5., 9.] {
                        let corner = panel.max - Vec2::splat(3.);
                        ui.painter().line_segment(
                            [corner - vec2(d, 0.), corner - vec2(0., d)],
                            Stroke::new(1_f32, ink),
                        );
                    }
                    if resize.dragged() {
                        next.max += resize.drag_delta();
                    }
                }
                if next != full {
                    let r = fit_panel(
                        bounds,
                        preferred,
                        Some([next.min.x, next.min.y, next.width(), next.height()]),
                    );
                    let sized = next.size() != full.size() || saved.is_some_and(|r| r[3] >= 1.);
                    let height = if sized { r.height() } else { 0. };
                    self.settings
                        .panels
                        .insert(KEY.to_owned(), [r.min.x, r.min.y, r.width(), height]);
                    ctx.request_repaint();
                }
            });
    }

    fn inspector_body(&mut self, ui: &mut Ui) {
        match self.panel {
            Panel::Page | Panel::Grid | Panel::Marks => self.page_setup(ui),
            Panel::Text => self.text_panel(ui),
            Panel::Image if self.desktop.section == Some(sections::TRACO) => self.sketch_panel(ui),
            Panel::Image => self.image_panel(ui),
            Panel::Paint if self.desktop.section.is_none() => self.fill_panel(ui),
            Panel::Paint if self.desktop.section == Some(sections::POR_COR) => self.color_panel(ui),
            Panel::Paint if self.desktop.section == Some(sections::PAPEL) => self.paper_panel(ui),
            Panel::Paint => self.stroke_panel(ui),
            Panel::Design => match self.desktop.section {
                Some(sections::FORMAS) => self.figures_panel(ui),
                Some(sections::COMBINAR) => self.modify_panel(ui),
                Some(sections::PARALELA) => self.offset_panel(ui),
                _ => self.transform_panel(ui),
            },
            Panel::Paths if self.desktop.section == Some(sections::FERRAMENTA) => {
                self.tool_panel(ui)
            }
            Panel::Paths => self.nodes_panel(ui),
            Panel::Media => self.media_panel(ui),
            Panel::Layers => self.layers(ui),
            Panel::Effects => self.effects(ui),
            Panel::Replicate => self.replicate_panel(ui),
            Panel::Pro | Panel::Warp | Panel::Rhinestones => self.pro(ui),
            Panel::Tiles | Panel::Data => self.panel_exports(ui),
            Panel::Utility => self.utilities(ui),
            Panel::Cut => {}
        }
    }
}

#[test]
fn inspector_reaches_smaller_window_without_overwriting_preference() {
    let preferred = vec2(290., 600.);
    let large = Rect::from_min_max(pos2(54., 127.), pos2(3322., 1401.));
    let small = Rect::from_min_max(pos2(54., 105.), pos2(1296., 752.));
    let saved = Some([3000., 240., 410., 880.]);
    let docked = fit_panel(large, preferred, None);
    assert_eq!(docked.right_top(), large.right_top() + vec2(-GAP, GAP));
    assert_eq!(docked.size(), preferred);
    assert!(small.contains_rect(fit_panel(small, preferred, saved)));
    assert_eq!(fit_panel(large, preferred, saved).size(), vec2(410., 880.));
}

#[test]
fn panel_mouse_workflow_preserves_camera_and_geometry() -> Result<()> {
    use crate::ui::marcado;
    use egui::{Event, PointerButton, Pos2, RawInput};
    for (width, height) in [(780., 480.), (1366., 768.), (1920., 1080.), (3392., 1417.)] {
        let mut app = App::default();
        app.new_design();
        assert!(app.panel == Panel::Page && app.desktop.inspector);
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
        app.pan = vec2(39., -48.);
        app.zoom = 1.8;
        let camera = (app.pan, app.zoom);
        let frame = |app: &mut App, events| {
            let _ = ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| app.render(ctx),
            );
        };
        let gesture = |app: &mut App, a: Pos2, b: Pos2| {
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(app, vec![Event::PointerMoved(a)]);
            frame(app, vec![button(a, true)]);
            if a != b {
                frame(app, vec![Event::PointerMoved(b)]);
            }
            frame(app, vec![button(b, false)]);
            for _ in 0..3 {
                frame(app, vec![]);
            }
        };
        let place = |name| marcado(&ctx, name).with_context(|| format!("{name} ausente"));
        let click = |app: &mut App, name| -> Result<()> {
            let at = place(name)?.center();
            gesture(app, at, at);
            Ok(())
        };
        for _ in 0..3 {
            frame(&mut app, vec![]);
        }
        let docked = place("inspetor")?;
        let area = place("área")?;
        assert_eq!(docked.width().round(), WIDTH, "{width}");
        // Ao lado em janela larga, por cima em janela estreita.
        assert_eq!(docked.left() >= area.right(), width >= 1000.);
        assert!(screen.contains_rect(docked));
        // Cada seção do índice abre com um clique, e a ativa fecha.
        for s in SECTIONS.iter().filter(|s| s.on_rail) {
            app.desktop.inspector = false;
            frame(&mut app, vec![]);
            click(&mut app, s.id)?;
            assert!(app.desktop.inspector, "{} {width}", s.id);
            assert_eq!(app.section().unwrap().id, s.id);
        }
        click(&mut app, "mais")?;
        assert!(!app.desktop.inspector);
        click(&mut app, "folha")?;
        click(&mut app, "inspetor.soltar")?;
        assert!(app.settings.inspector_loose);
        let loose = place("inspetor")?;
        assert!(place("área")?.contains_rect(loose), "{loose:?}");
        let fold = loose.min + vec2(11., 15.);
        gesture(&mut app, fold, fold);
        assert_eq!(place("inspetor")?.height(), HEADER);
        gesture(&mut app, fold, fold);
        assert_eq!(place("inspetor")?, loose);
        let grab = loose.min + vec2(92., 15.);
        gesture(&mut app, grab, grab - vec2(124., 0.));
        let moved = place("inspetor")?;
        assert_eq!(moved, loose.translate(vec2(-124., 0.)));
        let grip = moved.max - Vec2::splat(5.);
        gesture(&mut app, grip, grip + vec2(58., -80.));
        let resized = place("inspetor")?;
        assert_eq!(resized.size(), moved.size() + vec2(58., -80.));
        let close = resized.right_top() + vec2(-14., 15.);
        gesture(&mut app, close, close);
        assert!(!app.desktop.inspector);
        // A posição volta depois de fechar o programa e vale para qualquer seção.
        let saved = serde_json::to_vec(&app.settings)?;
        app.settings = serde_json::from_slice(&saved)?;
        app.show_panel(Panel::Layers, None);
        for _ in 0..3 {
            frame(&mut app, vec![]);
        }
        assert_eq!(place("inspetor")?, resized);
        click(&mut app, "inspetor.acoplar")?;
        assert!(!app.settings.inspector_loose);
        assert_eq!(place("inspetor")?.right(), docked.right());
        // Um arraste que começa no desenho e termina sobre o inspetor continua sendo dele.
        app.select_tool(Tool::Rect);
        app.show_panel(Panel::Layers, None);
        frame(&mut app, vec![]);
        let start = place("área")?.left_center() + vec2(60., 0.);
        gesture(&mut app, start, place("inspetor")?.center());
        assert_eq!(app.doc.shapes.len(), 1);
        app.history(true);
        assert_eq!(camera, (app.pan, app.zoom));
        assert!(app.doc.shapes.is_empty());
    }
    Ok(())
}

#[cfg(test)]
mod inspector_input {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};

    fn frame(ctx: &egui::Context, app: &mut App, events: Vec<Event>) -> egui::FullOutput {
        ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.))),
                ..Default::default()
            },
            |ctx| app.render(ctx),
        )
    }

    fn setup(panel: Panel) -> (egui::Context, App) {
        let mut app = App::default();
        app.new_design();
        app.doc.size = [200., 200.];
        app.fleet.setup.mat = "no_mat".into();
        app.settings.unit = settings::Unit::Mm;
        let mut rectangle = Shape::new(
            "Retângulo",
            vec![Bounds::between([70., 80.], [130., 120.]).rect()],
            TEAL,
        );
        rectangle.appearance.edge = Some(INK);
        rectangle.appearance.stroke_opacity = 73;
        rectangle.appearance.width = 1.25;
        app.doc.shapes.push(rectangle);
        app.doc.shapes.push(Shape::new(
            "Sem seleção",
            vec![Bounds::between([10., 10.], [25., 30.]).rect()],
            INK,
        ));
        app.panel_to(panel);
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![]);
        (ctx, app)
    }

    fn place(ctx: &egui::Context, name: &str) -> Rect {
        crate::ui::marcado(ctx, name).unwrap_or_else(|| panic!("{name} ausente"))
    }
    fn gesture(ctx: &egui::Context, app: &mut App, start: Pos2, moves: &[Pos2]) {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(ctx, app, vec![Event::PointerMoved(start)]);
        frame(ctx, app, vec![button(start, true)]);
        for &pos in moves {
            frame(ctx, app, vec![Event::PointerMoved(pos)]);
        }
        frame(
            ctx,
            app,
            vec![button(*moves.last().unwrap_or(&start), false)],
        );
        frame(ctx, app, vec![]);
    }

    fn undo(ctx: &egui::Context, app: &mut App) {
        let key = |pressed| Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::CTRL,
        };
        frame(ctx, app, vec![key(true), key(false)]);
    }

    #[test]
    fn swatch_and_opacity_drag_preserve_stroke_and_undo() {
        let (ctx, mut app) = setup(Panel::Paint);
        let before = app.doc.clone();
        let paper = place(&ctx, "papel").center();
        gesture(&ctx, &mut app, paper, &[]);
        assert_eq!(app.sel, [0]);
        assert_eq!(app.doc, before);
        assert!(app.undo.is_empty());

        // Primeira e oitava cores da linha mais forte.
        let mut red = before.clone();
        red.shapes[0].color = [200, 30, 60];
        let at = place(&ctx, "cor 12").center();
        gesture(&ctx, &mut app, at, &[]);
        assert_eq!(app.doc, red);
        let mut blue = red.clone();
        blue.shapes[0].color = [40, 110, 190];
        // As cores usadas entram acima e empurram a paleta.
        let at = place(&ctx, "cor 19").center();
        gesture(&ctx, &mut app, at, &[]);
        assert_eq!(app.doc, blue);
        assert_eq!(
            &app.settings.recent_fills[..2],
            &[blue.shapes[0].color, red.shapes[0].color]
        );

        // O valor guardado é o mesmo que a tela mostra: 100% é opaco.
        let rail = place(&ctx, "Opacidade trilho").shrink2(vec2(3., 0.));
        let track = |k: f32| rail.left_center() + vec2(rail.width() * k, 0.);
        gesture(
            &ctx,
            &mut app,
            track(1.),
            &[track(0.8), track(0.5), track(0.33)],
        );
        let mut faded = blue.clone();
        faded.shapes[0].appearance.fill_opacity = 33;
        assert_eq!(app.doc, faded);
        assert_eq!(app.sel, [0]);
        assert_eq!(app.undo.len(), 3);

        for expected in [blue, red, before] {
            undo(&ctx, &mut app);
            assert_eq!(app.doc, expected);
        }
        assert!(app.undo.is_empty());
    }
    #[test]
    fn shadow_opacity_is_the_opposite_of_the_saved_transparency() {
        let (ctx, mut app) = setup(Panel::Effects);
        app.fx.shadow_tab_for_test();
        app.sel = vec![0];
        app.doc.shapes[0].appearance.shadow = Some(crate::shadow::Shadow {
            transparency: 30,
            ..Default::default()
        });
        for _ in 0..2 {
            frame(&ctx, &mut app, vec![]);
        }
        let more = place(&ctx, "Opacidade Aumentar").center();
        gesture(&ctx, &mut app, more, &[]);
        let shadow = app.doc.shapes[0].appearance.shadow.unwrap();
        assert_eq!(shadow.transparency, 29);
        let rail = place(&ctx, "Opacidade trilho").shrink2(vec2(3., 0.));
        let at = rail.left_center() + vec2(rail.width() * 0.25, 0.);
        gesture(&ctx, &mut app, at, &[]);
        let shadow = app.doc.shapes[0].appearance.shadow.unwrap();
        assert_eq!(shadow.transparency, 75);
        assert_eq!(app.undo.len(), 2);
    }

    #[test]
    fn media_field_increment_is_one_mm_and_undoable() {
        let (ctx, mut app) = setup(Panel::Page);
        let original = app.doc.clone();
        for (axis, name) in ["Largura da folha Aumentar", "Altura da folha Aumentar"]
            .into_iter()
            .enumerate()
        {
            let up = crate::ui::marcado(&ctx, name).unwrap().center();
            gesture(&ctx, &mut app, up, &[]);
            let mut expected = original.clone();
            expected.size[axis] += 1.;
            assert_eq!(app.doc, expected);
            assert_eq!(app.undo.len(), 1);
            undo(&ctx, &mut app);
            assert_eq!(app.doc, original);
            assert!(app.undo.is_empty());
        }
    }
}
#[test]
fn inspector_slides_and_the_drawing_follows() {
    use crate::ui::marcado;
    let mut app = App::default();
    app.new_design();
    app.desktop.inspector = false;
    let ctx = egui::Context::default();
    crate::ui::style(&ctx);
    motion::apply(&ctx, true);
    let camera = (app.pan, app.zoom);
    let mut now = 0.;
    let mut frame = |app: &mut App| {
        now += 1. / 60.;
        let input = egui::RawInput {
            time: Some(now),
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1366., 768.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.render(ctx));
        marcado(&ctx, "área").unwrap().width()
    };
    let mut wide = 0.;
    for _ in 0..5 {
        wide = frame(&mut app);
    }
    let mut widths = vec![];
    for on in [true, false] {
        app.desktop.inspector = on;
        let run: Vec<_> = (0..30).map(|_| frame(&mut app)).collect();
        // Vai em um sentido só, com quadros no meio do caminho.
        let order = |p: &[f32]| if on { p[0] >= p[1] } else { p[0] <= p[1] };
        assert!(run.windows(2).all(order), "{run:?}");
        let middle = |w: &&f32| **w < wide - 5. && **w > wide - WIDTH + 5.;
        assert!(run.iter().filter(middle).count() >= 3, "{run:?}");
        widths.push(run[29].round());
    }
    assert_eq!(widths, [(wide - WIDTH).round(), wide.round()]);
    assert_eq!((app.pan, app.zoom), camera);
}

#[test]
fn a_loose_window_sticks_to_every_side_and_lets_go() {
    let room = Rect::from_min_max(pos2(100., 50.), pos2(900., 650.));
    let at = |x: f32, y: f32| magnet(room, Rect::from_min_size(pos2(x, y), vec2(300., 200.))).min;
    // Os quatro cantos, vindo de dentro e de fora da folga.
    for (from, to) in [
        ([119., 47.], [108., 58.]),
        ([601., 61.], [592., 58.]),
        ([96., 430.], [108., 442.]),
        ([580., 452.], [592., 442.]),
    ] {
        assert_eq!(at(from[0], from[1]), pos2(to[0], to[1]));
    }
    // Um lado só, e o meio da área livre.
    assert_eq!(at(300., 60.), pos2(300., 58.));
    assert_eq!(at(123., 200.), pos2(123., 200.));
}
