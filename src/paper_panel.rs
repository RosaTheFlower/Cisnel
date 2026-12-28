// SPDX-License-Identifier: GPL-3.0-or-later
//! Padrões e papel de fundo no inspetor, e as alças para mexer no papel dentro do desenho.
use super::edit_sections::{amount, bar, choice, line_button, title};
use super::fill_panel::color_button;
use super::*;
use crate::image_effects::{PATTERNS, pattern, pattern_swatch};
use crate::paper::{LAYOUTS, Paper, takes};
use egui::{Sense, StrokeKind};

const KEY: &str = "papel de fundo";
/// Valores que os controles mostram.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    repeat: bool,
    width: f64,
    angle: f64,
    gap: f64,
    layout: u8,
    opacity: u8,
    /// Centro do papel em relação ao da forma.
    shift: Pt,
}
impl Look {
    fn of(paper: Option<&Paper>, b: Bounds) -> Self {
        let Some(p) = paper else {
            return Self {
                repeat: true,
                width: crate::paper::WIDTH,
                angle: 0.,
                gap: 0.,
                layout: 0,
                opacity: 100,
                shift: [0.; 2],
            };
        };
        let (c, m) = (p.center(), b.center());
        let round = |v: f64| (v * 1000.).round() / 1000.;
        Self {
            repeat: p.repeat,
            width: round(p.size()[0]),
            angle: round(p.angle()) % 360.,
            gap: p.gap,
            layout: p.layout,
            opacity: p.opacity,
            shift: [c[0] - m[0], c[1] - m[1]].map(round),
        }
    }
    /// Só o que mudou em relação a `was`, para não arredondar o resto.
    fn put(&self, was: &Self, p: &mut Paper, b: Bounds) {
        p.repeat = self.repeat;
        p.gap = self.gap;
        p.layout = self.layout;
        p.opacity = self.opacity;
        if was.repeat && !self.repeat {
            // Uma cópia só começa do tamanho da forma, não do quadradinho do padrão.
            p.cover(b);
        }
        if self.width != was.width {
            p.resize(self.width);
        }
        if self.angle != was.angle {
            p.rotate_to(self.angle);
        }
        for k in 0..2 {
            if self.shift[k] != was.shift[k] {
                let mut by = [0.; 2];
                by[k] = b.center()[k] + self.shift[k] - p.center()[k];
                p.shift(by);
            }
        }
    }
}

impl App {
    /// As formas da seleção que podem ter papel.
    fn papered(&self) -> Vec<usize> {
        let fits = |&i: &usize| {
            let s = &self.doc.shapes[i];
            takes(s) && !s.inside
        };
        self.sel.iter().copied().filter(fits).collect()
    }
    /// Muda o papel das formas `at`, na hora, em um passo só do histórico.
    fn repaper(&mut self, at: &[usize], edit: impl Fn(&Shape) -> Result<Option<Paper>>) {
        self.live(KEY, true, |a| {
            for &i in at {
                let s = &a.doc.shapes[i];
                let paper = edit(s)?;
                let s = &mut a.doc.shapes[i];
                s.fill |= paper.is_some();
                s.paper = paper.map(Arc::new);
            }
            Ok(())
        });
    }
    /// Um papel novo sempre começa em um passo próprio.
    fn new_paper(&mut self, at: &[usize], edit: impl Fn(&Shape) -> Result<Option<Paper>>) {
        self.live.end();
        self.repaper(at, edit);
    }
    /// Padrões prontos, com as duas cores, e a imagem da pessoa.
    fn pattern_choices(&mut self, ui: &mut Ui, at: &[usize]) {
        let on = !at.is_empty();
        let now = (at.first()).and_then(|&i| self.doc.shapes[i].paper.clone());
        let ready = now.as_ref().and_then(|p| p.ready);
        let mut inks = ready.map_or(self.util.inks, |(_, a, b)| (a, b));
        let mut tinted = false;
        ui.horizontal(|ui| {
            ui.label("Cores");
            tinted |= color_button(ui, &mut inks.0).changed();
            tinted |= color_button(ui, &mut inks.1).changed();
        });
        if inks != self.util.inks {
            self.util.inks = inks;
            self.util.swatches.clear();
        }
        if self.util.swatches.is_empty() {
            self.util.swatches = (0..PATTERNS.len())
                .map(|kind| {
                    let img = pattern_swatch(kind, inks.0, inks.1);
                    let size = [img.width() as usize, img.height() as usize];
                    let picture = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                    let look = egui::TextureOptions::LINEAR
                        .with_mipmap_mode(Some(egui::TextureFilter::Linear));
                    ui.ctx().load_texture("padrão", picture, look)
                })
                .collect();
        }
        let mut chosen = None;
        let gap = 5.;
        let cols = ((ui.available_width() + gap) / (40. + gap)).floor().max(4.);
        let side = ((ui.available_width() + gap) / cols - gap).floor();
        let rows = (PATTERNS.len() + 1).div_ceil(cols as usize);
        let step = side + gap;
        let size = vec2(ui.available_width(), rows as f32 * step - gap);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let c = t(ui);
        for k in 0..=PATTERNS.len() {
            let (row, col) = (k / cols as usize, k % cols as usize);
            let at = area.min + vec2(col as f32, row as f32) * step;
            let r = egui::Rect::from_min_size(at, egui::Vec2::splat(side));
            let name = if k == 0 { "Sem papel" } else { PATTERNS[k - 1] };
            let picked = if k == 0 {
                on && now.is_none()
            } else {
                ready.is_some_and(|r| usize::from(r.0) == k - 1)
            };
            let sense = if on { Sense::click() } else { Sense::hover() };
            let res = ui.interact(r, ui.id().with(("padrão", k)), sense);
            crate::help::info(&res, || {
                egui::WidgetInfo::selected(egui::WidgetType::Button, on, picked, name)
            });
            let p = ui.painter();
            if k == 0 {
                p.rect_filled(r, 4., c.elevado);
                p.line_segment(
                    [
                        r.left_bottom() + vec2(6., -6.),
                        r.right_top() + vec2(-6., 6.),
                    ],
                    egui::Stroke::new(2_f32, c.erro),
                );
            } else {
                let img = egui::Image::new((self.util.swatches[k - 1].id(), r.size()));
                let fade = if on { 1. } else { 0.4 };
                let tint = Color32::WHITE.gamma_multiply(fade);
                img.corner_radius(4.).tint(tint).paint_at(ui, r);
            }
            let edge = if picked || res.hovered() && on {
                egui::Stroke::new(2_f32, c.primaria)
            } else {
                egui::Stroke::new(1_f32, c.borda)
            };
            ui.painter().rect_stroke(r, 4., edge, StrokeKind::Inside);
            if res.on_hover_text(name).clicked() {
                chosen = Some(k.checked_sub(1));
            }
        }
        match chosen {
            Some(None) => self.new_paper(at, |_| Ok(None)),
            Some(Some(kind)) => self.new_paper(at, |s| {
                let mut new = Paper::pattern(kind, inks.0, inks.1, s.bbox())?;
                if let Some(old) = s.paper.as_ref().filter(|p| p.ready.is_some()) {
                    // Trocar de padrão não perde o tamanho nem o arranjo.
                    let look = Look::of(Some(old), s.bbox());
                    look.put(&Look::of(Some(&new), s.bbox()), &mut new, s.bbox());
                }
                Ok(Some(new))
            }),
            None if tinted && ready.is_some() => self.repaper(at, |s| {
                let mut p = s.paper.as_deref().cloned();
                if let Some((p, (kind, ..))) = p.as_mut().and_then(|p| p.ready.map(|r| (p, r))) {
                    let img = pattern(kind.into(), inks.0, inks.1);
                    p.art = crate::images::encode_pixels(&img)?;
                    p.ready = Some((kind, inks.0, inks.1));
                }
                Ok(p)
            }),
            None => {}
        }
        if bar(ui, "Escolher imagem…", on).clicked() {
            let list = at.to_vec();
            self.run(|a| {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        "Imagens",
                        &["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"],
                    )
                    .pick_file()
                else {
                    return Ok(());
                };
                ensure!(fs::metadata(&path)?.len() < 100_000_000, "Limite de 100 MB");
                let data = fs::read(&path)?;
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let photo = Arc::new(crate::origin::Origin::read(&data, &name));
                let img =
                    crate::picture::Picture::read(&data).context("Imagem do papel inválida")?;
                let img = img.image()?;
                a.new_paper(&list, |s| {
                    let mut paper = Paper::image(&img, s.bbox(), 60.)?;
                    paper.photo = Some(photo.clone());
                    Ok(Some(paper))
                });
                Ok(())
            });
        }
    }
    /// Medidas do papel. Sem papel os controles aparecem, mas não mexem em nada.
    fn paper_controls(&mut self, ui: &mut Ui, at: &[usize]) {
        let at: Vec<usize> = (at.iter().copied())
            .filter(|&i| self.doc.shapes[i].paper.is_some())
            .collect();
        let first = at.first().map(|&i| &self.doc.shapes[i]);
        let b = first.map_or(Bounds::between([0.; 2], [50.; 2]), Shape::bbox);
        let was = Look::of(first.and_then(|s| s.paper.as_deref()), b);
        let mut look = was;
        let (mut cover, mut center) = (false, false);
        ui.add_enabled_ui(!at.is_empty(), |ui| {
            choice(
                ui,
                &mut look.repeat,
                &[(false, "Uma imagem"), (true, "Padrão")],
            );
            amount(ui, "Tamanho", &mut look.width, 1. ..=300., "mm", 1);
            amount(ui, "Ângulo do papel", &mut look.angle, 0. ..=360., "°", 1);
            if look.repeat {
                amount(
                    ui,
                    "Espaço entre as cópias",
                    &mut look.gap,
                    0. ..=50.,
                    "mm",
                    1,
                );
                let list = [0, 1, 2].map(|i| (i as u8, LAYOUTS[i]));
                choice(ui, &mut look.layout, &list);
            }
            let room = b.size().map(|v| v.max(10.));
            for (k, name) in ["Mover em X", "Mover em Y"].into_iter().enumerate() {
                let far = room[k].max(was.shift[k].abs()).ceil();
                amount(ui, name, &mut look.shift[k], -far..=far, "mm", 1);
            }
            amount(
                ui,
                "Opacidade do papel",
                &mut look.opacity,
                0. ..=100.,
                "%",
                0,
            );
            ui.columns(2, |ui| {
                cover = bar(&mut ui[0], "Cobrir a forma", !at.is_empty()).clicked();
                center = bar(&mut ui[1], "Centralizar", !at.is_empty()).clicked();
            });
        });
        if cover || center {
            self.new_paper(&at, |s| {
                let mut p = s.paper.as_deref().cloned();
                if let Some(p) = &mut p {
                    let (m, c) = (s.bbox().center(), p.center());
                    if cover {
                        p.cover(s.bbox());
                    } else {
                        p.shift([m[0] - c[0], m[1] - c[1]]);
                    }
                }
                Ok(p)
            });
        } else if look != was {
            // A sessão parte sempre do papel de antes, e recebe o valor final do controle.
            self.repaper(&at, |s| {
                let mut p = s.paper.as_deref().cloned();
                if let Some(p) = &mut p {
                    look.put(&Look::of(Some(p), s.bbox()), p, s.bbox());
                }
                Ok(p)
            });
        }
    }
    /// Aba Textura do preenchimento e a ferramenta de mesmo nome.
    pub(crate) fn texture_ui(&mut self, ui: &mut Ui) {
        let at = self.papered();
        if at.is_empty() {
            note(ui, "Selecione uma forma fechada para receber o padrão.");
        }
        ui.add_enabled_ui(!at.is_empty(), |ui| self.pattern_choices(ui, &at));
        if at.iter().any(|&i| self.doc.shapes[i].paper.is_some()) {
            self.paper_controls(ui, &at);
        }
        self.live_foot(ui, KEY);
    }
    /// Seção Papel de fundo: sempre à vista, só mexe no que foi vinculado ou unido.
    pub(crate) fn paper_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        let host = self.host();
        let at: Vec<usize> = host.into_iter().collect();
        if host.is_none() {
            let key = crate::keys::shown("U");
            note(
                ui,
                &format!(
                    "Vincule ou una peças para mexer aqui. Arraste uma imagem ou um texto sobre uma forma, segure {key} e solte. Com as duas selecionadas, {key} também vincula."
                ),
            );
        }
        ui.add_enabled_ui(host.is_some(), |ui| self.pattern_choices(ui, &at));
        title(ui, "Papel");
        let papered = host.is_some_and(|i| self.doc.shapes[i].paper.is_some());
        ui.add_enabled_ui(papered, |ui| {
            ui.check(&mut self.util.paper, "Mexer no papel pelo desenho")
                .on_hover_text("Arraste o papel, as alças dele ou o ponto de giro. Esc termina.");
        });
        self.util.paper &= papered;
        self.paper_controls(ui, &at);
        self.live_foot(ui, KEY);
        let inside = host.map(|i| self.contents(i)).unwrap_or_default();
        if !inside.is_empty() {
            title(ui, "Dentro da forma");
            let mut pick = None;
            for &i in inside.iter().take(40) {
                let s = &self.doc.shapes[i];
                let icon = match (&s.text, &s.raster) {
                    (Some(_), _) => Icon::Lettering,
                    (_, Some(_)) => Icon::Photo,
                    _ => Icon::Combine,
                };
                let name = s.text.as_ref().map_or(&s.name, |t| &t.content);
                if line_button(ui, icon, name, "Mexer só nesta peça", true) {
                    pick = Some(i);
                }
            }
            if let Some(i) = pick {
                self.sel = vec![i];
            }
        }
        let own = self.sel.iter().any(|&i| self.doc.shapes[i].inside);
        let label = format!("Desvincular • {}", crate::keys::shown("Shift+U"));
        if bar(ui, &label, papered || !inside.is_empty() || own)
            .on_hover_text("Mantém as mudanças e separa as peças")
            .clicked()
        {
            self.unlink_selection();
        }
    }
}
