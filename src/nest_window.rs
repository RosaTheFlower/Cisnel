// SPDX-License-Identifier: GPL-3.0-or-later
//! Janela do Encaixe de Peças, em Extensões.
use super::*;
use crate::boards::Sheet;
use crate::nest::{self, Ask, Found, Turns};
use crate::shell::edit_sections::{amount, choice, push, share, title};
use crate::theme::{self, CLARO, t};
use crate::ui::{Check, note, primary, rgb};
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, Ui, vec2};
use geo::{BooleanOps, Buffer, LineString, MultiPolygon, TriangulateEarcut};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

const LABEL: &str = "Encaixando as peças";

pub(crate) struct Nesting {
    pub open: bool,
    gap: f64,
    margin: f64,
    turns: Turns,
    copies: usize,
    holes: bool,
    /// Desenhos que se tocam são uma peça só, como o texto em cima de uma etiqueta.
    together: bool,
    more: bool,
    /// Segundos de procura.
    time: u64,
    job: Option<Job>,
    done: Option<Plan>,
    /// A folha como está, para ver antes de procurar.
    now: Option<Plan>,
}
impl Default for Nesting {
    fn default() -> Self {
        Self {
            open: false,
            gap: 2.,
            margin: 5.,
            turns: Turns::Quarter,
            copies: 1,
            holes: false,
            together: true,
            more: true,
            time: 5,
            job: None,
            done: None,
            now: None,
        }
    }
}
struct Job {
    stop: Arc<AtomicBool>,
    best: Arc<Mutex<Option<Found>>>,
    since: Instant,
    plan: Plan,
}
/// O pedido como foi feito, para a prévia e para aplicar depois.
#[derive(Clone)]
struct Plan {
    /// Desenho do projeto quando a procura começou. Se ele mudar, o resultado não vale mais.
    from: Vec<Shape>,
    page: Pt,
    /// Peças de cada unidade, pelos números delas na prancheta.
    units: Vec<Vec<usize>>,
    /// Unidade de cada peça encaixada. As cópias repetem o número.
    owner: Vec<usize>,
    faces: Arc<Vec<Face>>,
    taken: Arc<Vec<Face>>,
    before: f64,
    found: Found,
}
/// Uma peça pronta para a prévia: triângulos e contornos em mm.
struct Face {
    area: MultiPolygon<f64>,
    points: Vec<Pt>,
    triangles: Vec<u32>,
    color: Color32,
}
impl Face {
    fn new(area: MultiPolygon<f64>, color: Color) -> Self {
        let (mut points, mut triangles) = (vec![], vec![]);
        for poly in &area {
            let raw = poly.earcut_triangles_raw();
            let base = points.len() as u32;
            points.extend(raw.vertices.as_chunks::<2>().0);
            triangles.extend(raw.triangle_indices.iter().map(|&i| base + i as u32));
        }
        // Uma peça branca sumiria no papel.
        let [r, g, b] = color;
        let light = r.min(g).min(b) > 225;
        Self {
            area,
            points,
            triangles,
            color: if light {
                Color32::from_rgb(0xC8, 0xC8, 0xD0)
            } else {
                rgb(color)
            },
        }
    }
    fn paint(&self, p: &egui::Painter, at: impl Fn(Pt) -> egui::Pos2) {
        let mut mesh = egui::Mesh::default();
        for &q in &self.points {
            mesh.colored_vertex(at(q), self.color);
        }
        mesh.indices.clone_from(&self.triangles);
        p.add(egui::Shape::mesh(mesh));
    }
}
/// Área que a peça ocupa no material. Linhas abertas contam com uma espessura mínima.
fn footprint(s: &Shape) -> MultiPolygon<f64> {
    let mut area = s.polygons();
    for path in s.art_paths().iter().filter(|p| !closed(p)) {
        area = area.union(&LineString::from(path.clone()).buffer(0.2));
    }
    area
}

impl App {
    pub(crate) fn open_nesting(&mut self) {
        self.close_studio();
        self.desktop.home = false;
        self.workspace.library = false;
        self.nesting.open = true;
        self.nesting.done = None;
        self.nesting.now = None;
    }
    /// As peças escolhidas, ou todas da prancheta quando nada foi escolhido.
    fn nest_picks(&self) -> Vec<usize> {
        let free = |&i: &usize| {
            let s = &self.doc.shapes[i];
            !s.hidden && !s.locked && !s.paths.is_empty()
        };
        let mut picks: Vec<usize> = if self.sel.is_empty() {
            (0..self.doc.shapes.len()).filter(free).collect()
        } else {
            self.sel.iter().copied().filter(free).collect()
        };
        // Um grupo anda inteiro, mesmo com só uma parte escolhida.
        let groups: std::collections::BTreeSet<u32> = (picks.iter())
            .map(|&i| self.doc.shapes[i].group)
            .filter(|&g| g != 0)
            .collect();
        picks.extend((0..self.doc.shapes.len()).filter(free).filter(|&i| {
            let g = self.doc.shapes[i].group;
            g != 0 && groups.contains(&g)
        }));
        picks.sort_unstable();
        picks.dedup();
        picks
    }
    /// Junta as unidades que se encostam ou ficam uma dentro da outra.
    fn touching(&self, units: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        use geo::Intersects;
        let mut list: Vec<(Bounds, MultiPolygon<f64>, Vec<usize>)> = vec![];
        for ids in units {
            let mut area = MultiPolygon(vec![]);
            for &i in &ids {
                let s = &self.doc.shapes[i];
                // O furo conta: o que está nele faz parte da mesma arte.
                for p in &footprint(s) {
                    area = area.union(&geo::Polygon::new(p.exterior().clone(), vec![]));
                }
            }
            let Some(b) = bounds(ids.iter().map(|&i| &self.doc.shapes[i])) else {
                continue;
            };
            let mut new = (b, area, ids);
            let mut n = 0;
            while n < list.len() {
                let (c, other, _) = &list[n];
                let near = (0..2).all(|k| c.min[k] <= new.0.max[k] && c.max[k] >= new.0.min[k]);
                if near && other.intersects(&new.1) {
                    let old = list.remove(n);
                    new.0 = new.0.with(old.0.min).with(old.0.max);
                    new.1 = new.1.union(&old.1);
                    new.2.extend(old.2);
                    n = 0;
                } else {
                    n += 1;
                }
            }
            new.2.sort_unstable();
            list.push(new);
        }
        list.sort_by_key(|u| u.2[0]);
        list.into_iter().map(|u| u.2).collect()
    }
    fn nest_ask(&self) -> Result<(Ask, Plan)> {
        let set = &self.nesting;
        let picks = self.nest_picks();
        ensure!(
            !picks.is_empty(),
            "Desenhe ou abra as peças antes de encaixar"
        );
        let mut units: Vec<(u32, Vec<usize>)> = vec![];
        for &i in &picks {
            let group = self.doc.shapes[i].group;
            match units.iter_mut().find(|u| group != 0 && u.0 == group) {
                Some(u) => u.1.push(i),
                None => units.push((group, vec![i])),
            }
        }
        let mut units: Vec<Vec<usize>> = units.into_iter().map(|u| u.1).collect();
        if set.together {
            units = self.touching(units);
        }
        ensure!(
            units.len() * set.copies <= 600,
            "Encaixe até 600 peças por vez"
        );
        let faces: Vec<Face> = (units.iter())
            .map(|ids| {
                let mut area = MultiPolygon(vec![]);
                for &i in ids {
                    area = area.union(&footprint(&self.doc.shapes[i]));
                }
                Face::new(area, self.doc.shapes[ids[0]].drawn().color)
            })
            .collect();
        ensure!(
            faces.iter().all(|f| !f.area.0.is_empty()),
            "Há uma peça sem área na seleção"
        );
        let size = self.doc.size;
        let mut inside = Bounds {
            min: [set.margin; 2],
            max: size.map(|v| v - set.margin),
        };
        let mut blocked = MultiPolygon(vec![]);
        let ring =
            |b: Bounds| MultiPolygon(vec![geo::Polygon::new(LineString::from(b.rect()), vec![])]);
        if self.doc.marks && self.doc.registration_valid() {
            // A máquina só corta dentro das marcas.
            let frame = self.doc.registration_bounds();
            for i in 0..2 {
                inside.min[i] = inside.min[i].max(frame.min[i]);
                inside.max[i] = inside.max[i].min(frame.max[i]);
            }
            for zone in self.doc.registration_zones() {
                blocked = blocked.union(&ring(zone));
            }
        }
        ensure!(
            (0..2).all(|i| inside.max[i] - inside.min[i] > 1.),
            "A margem não deixa espaço na folha"
        );
        blocked = blocked.union(&nest::outside(size, inside));
        let mut taken = vec![];
        for (i, s) in self.doc.shapes.iter().enumerate() {
            if !s.hidden && picks.binary_search(&i).is_err() {
                taken.push(Face::new(footprint(s), s.drawn().color));
            }
        }
        let around = taken
            .iter()
            .fold(MultiPolygon(vec![]), |all, f| all.union(&f.area));
        let owner: Vec<usize> = (0..set.copies).flat_map(|_| 0..units.len()).collect();
        let before = bounds(picks.iter().map(|&i| &self.doc.shapes[i])).map_or(0., |b| b.max[1]);
        let ask = Ask {
            areas: owner.iter().map(|&u| faces[u].area.clone()).collect(),
            kinds: owner.clone(),
            size,
            gap: set.gap,
            turns: set.turns,
            holes: set.holes,
            blocked,
            taken: if set.gap > 0. {
                around.buffer(set.gap)
            } else {
                around
            },
            sheets: if set.more { 40 } else { 1 },
            time: Duration::from_secs(set.time),
        };
        let plan = Plan {
            from: self.doc.shapes.clone(),
            page: size,
            units,
            owner,
            faces: Arc::new(faces),
            taken: Arc::new(taken),
            before,
            found: Found::default(),
        };
        Ok((ask, plan))
    }
    fn nest_start(&mut self) -> Result<()> {
        // Procurar de novo parte do desenho de antes do encaixe.
        self.live_cancel("encaixe");
        let (ask, plan) = self.nest_ask()?;
        let stop = Arc::new(AtomicBool::new(false));
        let best = Arc::new(Mutex::new(None));
        self.nesting.done = None;
        self.nesting.job = Some(Job {
            stop: stop.clone(),
            best: best.clone(),
            since: Instant::now(),
            plan: plan.clone(),
        });
        self.work(LABEL, move || {
            let found = nest::search(&ask, &stop, &|f| {
                if let Ok(mut b) = best.lock() {
                    *b = Some(f.clone());
                }
            });
            Ok(Box::new(move |a: &mut App| {
                a.nesting.job = None;
                let plan = Plan { found, ..plan };
                if a.nesting.open && plan.found.missing() == 0 {
                    // O encaixe entra na hora. Cancelar traz o desenho de volta.
                    a.live("encaixe", true, |a| a.nest_apply(&plan));
                }
                a.nesting.done = Some(plan);
                Ok(())
            }))
        })
    }
    /// Põe as peças no lugar achado, em um só passo do histórico.
    fn nest_apply(&mut self, plan: &Plan) -> Result<()> {
        ensure!(
            plan.from == self.doc.shapes && plan.page == self.doc.size,
            "O desenho mudou depois da procura. Procure de novo."
        );
        self.checkpoint();
        let mut sheets: Vec<Vec<Shape>> = vec![vec![]; plan.found.used.len().max(1)];
        let mut ids = self.available_groups();
        let first = plan.units.len();
        for (n, (&unit, spot)) in plan.owner.iter().zip(&plan.found.spots).enumerate() {
            let Some(spot) = spot else {
                continue;
            };
            let center = nest::pivot(&plan.faces[unit].area);
            // A primeira cópia é a própria peça. As outras ganham um grupo só delas.
            let group = (n >= first && plan.units[unit].len() > 1)
                .then(|| ids.next())
                .flatten();
            for &i in &plan.units[unit] {
                let mut s = self.doc.shapes[i].clone();
                if spot.angle != 0. {
                    s.rotate(center, spot.angle);
                }
                s.translate(spot.shift);
                if let Some(g) = group {
                    s.group = g;
                }
                sheets[spot.sheet].push(s);
            }
        }
        let gone: std::collections::BTreeSet<usize> =
            plan.units.iter().flatten().copied().collect();
        let mut index = 0;
        self.doc.shapes.retain(|_| {
            index += 1;
            !gone.contains(&(index - 1))
        });
        let mut rest = sheets.into_iter();
        let start = self.doc.shapes.len();
        self.doc.shapes.extend(rest.next().unwrap_or_default());
        self.sel = (start..self.doc.shapes.len()).collect();
        let base = Sheet {
            shapes: vec![],
            art: None,
            ..self.doc.board_sheet(self.doc.board())
        };
        let mut made = 0;
        for shapes in rest {
            made += 1;
            let sheet = Sheet {
                shapes,
                ..base.clone()
            };
            self.doc.add_board(sheet, format!("Encaixe {}", made + 1))?;
        }
        if made > 0 {
            self.pages.show_all = true;
        }
        self.message = if made > 0 {
            format!("Peças encaixadas em {} pranchetas", made + 1)
        } else {
            "Peças encaixadas".into()
        };
        Ok(())
    }
    pub(crate) fn nesting_window(&mut self, ctx: &egui::Context) {
        if !self.nesting.open {
            return;
        }
        let screen = ctx.screen_rect().size();
        let width = (screen.x - 80.).min(820.);
        let open = dialog::show(ctx, "Encaixe de Peças", width, |ui| {
            let high = (screen.y - 120.).clamp(150., 660.);
            egui::ScrollArea::vertical()
                .max_height(high)
                .min_scrolled_height(high)
                .show(ui, |ui| {
                    // A bolinha dos deslizantes passa um pouco da linha e precisa de folga.
                    let slack = egui::Margin::symmetric(8, 0);
                    egui::Frame::new().inner_margin(slack).show(ui, |ui| {
                        crate::shell::chrome(ui);
                        self.nesting_body(ui);
                        theme::follow_focus(ui);
                    });
                });
        });
        if !open && let Some(job) = &self.nesting.job {
            job.stop.store(true, Ordering::Relaxed);
        }
        self.nesting.open = open;
    }
    fn nesting_body(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(8., 6.);
        let picks = self.nest_picks().len();
        let what = match (picks, self.sel.is_empty()) {
            (0, _) => "Nenhuma peça na folha. Desenhe ou abra as peças antes.".to_owned(),
            (1, _) => "Uma peça vai ser encaixada.".to_owned(),
            (n, true) => {
                format!("Os {n} desenhos da folha vão ser encaixados. Grupos andam juntos.")
            }
            (n, false) => format!("{n} desenhos escolhidos. O resto da folha fica onde está."),
        };
        note(ui, &what);
        if ui.available_width() < 640. {
            self.nesting_options(ui);
            ui.add_space(4.);
            return self.nesting_result(ui, picks);
        }
        let room = ui.available_width();
        ui.horizontal_top(|ui| {
            for (n, width) in [340., room - 340. - 24.].into_iter().enumerate() {
                if n == 1 {
                    ui.add_space(16.);
                }
                ui.allocate_ui(vec2(width, 10.), |ui| {
                    ui.set_width(width);
                    ui.vertical(|ui| {
                        if n == 0 {
                            self.nesting_options(ui)
                        } else {
                            self.nesting_result(ui, picks)
                        }
                    });
                });
            }
        });
    }
    fn nesting_options(&mut self, ui: &mut Ui) {
        let busy = self.nesting.job.is_some();
        let before = {
            let s = &self.nesting;
            (
                s.gap, s.margin, s.turns, s.copies, s.holes, s.together, s.more,
            )
        };
        ui.add_enabled_ui(!busy, |ui| {
            let set = &mut self.nesting;
            amount(
                ui,
                "Espaço entre as peças",
                &mut set.gap,
                0. ..=30.,
                "mm",
                1,
            );
            amount(ui, "Margem da folha", &mut set.margin, 0. ..=60., "mm", 1);
            amount(
                ui,
                "Cópias de cada peça",
                &mut set.copies,
                1. ..=100.,
                "",
                0,
            );
            title(ui, "Girar as peças");
            choice(
                ui,
                &mut set.turns,
                &[
                    (Turns::None, "Não girar"),
                    (Turns::Half, "180°"),
                    (Turns::Quarter, "90°"),
                    (Turns::Free, "Livre"),
                ],
            );
            title(ui, "Quanto procurar");
            choice(
                ui,
                &mut set.time,
                &[(2, "Rápido"), (5, "Normal"), (20, "Caprichado")],
            );
            ui.add_space(2.);
            ui.check(&mut set.holes, "Usar os furos das peças grandes")
                .on_hover_text("Peças pequenas podem ir para dentro dos furos das maiores.");
            ui.check(&mut set.together, "Manter juntos os desenhos que se tocam")
                .on_hover_text("O texto sobre uma etiqueta vai com ela.");
            ui.check(&mut set.more, "Usar mais pranchetas quando não couber");
        });
        let after = {
            let s = &self.nesting;
            (
                s.gap, s.margin, s.turns, s.copies, s.holes, s.together, s.more,
            )
        };
        if before != after {
            self.nesting.done = None;
        }
    }
    /// Lado da direita: a folha como está ou como vai ficar, e o botão do momento.
    fn nesting_result(&mut self, ui: &mut Ui, picks: usize) {
        ui.add_space(4.);
        if let Some(job) = &self.nesting.job {
            let share_done = (job.since.elapsed().as_secs_f32() / self.nesting.time as f32).min(1.);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), Sense::hover());
            let c = t(ui);
            ui.painter().rect_filled(r, 4., c.elevado);
            let mut full = r;
            full.set_width((r.width() * share_done).max(8.));
            ui.painter().rect_filled(full, 4., c.primaria);
            let best = job.best.lock().ok().and_then(|b| b.clone());
            if let Some(found) = best {
                let plan = Plan {
                    found,
                    ..job.plan.clone()
                };
                result(ui, &plan);
            }
            let size = vec2(ui.available_width(), 32.);
            if push(ui, "Parar e usar o melhor até aqui", true, size).clicked() {
                job.stop.store(true, Ordering::Relaxed);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(60));
            return;
        }
        let Some(plan) = self.nesting.done.clone() else {
            note(
                ui,
                "O programa testa várias arrumações e fica com a que usa menos folha. O resultado entra na folha na hora, e Cancelar traz tudo de volta.",
            );
            ui.add_space(4.);
            let old = self.nesting.now.as_ref();
            if picks > 0 && old.is_none_or(|p| p.from != self.doc.shapes || p.page != self.doc.size)
            {
                self.nesting.now = self.nest_ask().ok().map(|(_, plan)| {
                    let still = nest::Spot {
                        sheet: 0,
                        angle: 0.,
                        shift: [0.; 2],
                    };
                    let found = Found {
                        spots: vec![Some(still); plan.units.len()],
                        used: vec![plan.before],
                        tries: 0,
                    };
                    Plan { found, ..plan }
                });
            }
            if let Some(plan) = &self.nesting.now {
                sheets(ui, plan);
                ui.add_space(4.);
            }
            ui.add_enabled_ui(picks > 0, |ui| {
                if primary(ui, "Procurar o melhor encaixe") {
                    self.run(App::nest_start);
                }
            });
            return;
        };
        result(ui, &plan);
        let fits = plan.found.missing() == 0;
        if !fits {
            let n = plan.found.missing();
            let c = t(ui).aviso;
            let text = if n == 1 {
                "Uma peça não coube. ".to_owned()
            } else {
                format!("{n} peças não couberam. ")
            };
            let way = if self.nesting.more {
                "Ela é maior que a área útil: diminua a margem ou aumente a folha."
            } else {
                "Diminua o espaço, libere o giro ou use mais pranchetas."
            };
            ui.colored_label(c, text + way);
        }
        let mut back = false;
        let mut again = false;
        ui.horizontal(|ui| {
            let size = share(ui, 2, 34.);
            again = push(ui, "Procurar de novo", true, size).clicked();
            let on = self.live_on("encaixe");
            back = push(ui, "Cancelar", on, size)
                .on_hover_text("Volta à arrumação de antes")
                .clicked();
        });
        if again {
            self.run(App::nest_start);
        } else if back {
            self.live_cancel("encaixe");
            self.nesting.done = None;
        }
    }
}
/// Números do resultado e as folhas em miniatura.
fn result(ui: &mut Ui, plan: &Plan) {
    use geo::Area;
    let found = &plan.found;
    let c = t(ui);
    let spent: f64 = found.used.iter().map(|h| h * plan.page[0]).sum();
    let filled: f64 = (plan.owner.iter().zip(&found.spots))
        .filter(|(_, s)| s.is_some())
        .map(|(&u, _)| plan.faces[u].area.unsigned_area())
        .sum();
    let full = (filled / spent.max(1e-9) * 100.).min(100.);
    let first = found.used.first().copied().unwrap_or(0.);
    let text = if found.used.len() > 1 {
        format!(
            "{} folhas • {full:.0}% da área usada vira peça",
            found.used.len()
        )
    } else if plan.before - first > 1. && plan.owner.len() == plan.units.len() {
        format!(
            "Usa {first:.0} mm de altura, contra {:.0} mm antes • {full:.0}% da área usada vira peça",
            plan.before
        )
    } else {
        format!("Usa {first:.0} mm de altura • {full:.0}% da área usada vira peça")
    };
    ui.label(egui::RichText::new(text).color(c.tinta));
    sheets(ui, plan);
}
fn sheets(ui: &mut Ui, plan: &Plan) {
    let found = &plan.found;
    let c = t(ui);
    let [w, h] = plan.page.map(|v| v as f32);
    let count = found.used.len().max(1);
    let shown = count.min(6);
    let gap = 10.;
    let room = (ui.available_width() - gap * (shown - 1) as f32) / shown as f32;
    let k = (room / w).min(if shown > 1 { 230. } else { 300. } / h);
    let size = vec2(ui.available_width(), h * k);
    let (all, _) = ui.allocate_exact_size(size, Sense::hover());
    let wide = shown as f32 * w * k + gap * (shown - 1) as f32;
    let left = all.center().x - wide / 2.;
    for n in 0..shown {
        let min = egui::pos2(left + n as f32 * (w * k + gap), all.top());
        let page = Rect::from_min_size(min, vec2(w, h) * k);
        let p = ui.painter_at(page);
        p.rect_filled(page, 3., CLARO.painel);
        let at = |[x, y]: Pt| page.min + vec2(x as f32, y as f32) * k;
        if n == 0 {
            for f in plan.taken.iter() {
                f.paint(&p.with_clip_rect(page), at);
            }
            p.rect_filled(page, 3., Color32::from_white_alpha(150));
        }
        for (&unit, spot) in plan.owner.iter().zip(&found.spots) {
            let Some(spot) = spot.filter(|s| s.sheet == n) else {
                continue;
            };
            let face = &plan.faces[unit];
            let [cx, cy] = nest::pivot(&face.area);
            let (sin, cos) = spot.angle.to_radians().sin_cos();
            let seat = |[x, y]: Pt| {
                let (x, y) = (x - cx, y - cy);
                at([
                    cx + x * cos - y * sin + spot.shift[0],
                    cy + x * sin + y * cos + spot.shift[1],
                ])
            };
            face.paint(&p, seat);
        }
        let edge = Stroke::new(1_f32, c.contorno);
        ui.painter()
            .rect_stroke(page, 3., edge, StrokeKind::Outside);
    }
    if count > shown {
        note(ui, &format!("E mais {} folhas.", count - shown));
    }
}

#[test]
fn nesting_moves_the_pieces_once_and_undo_brings_them_back() -> Result<()> {
    let mut app = App::default();
    let l = vec![
        [0., 0.],
        [40., 0.],
        [40., 10.],
        [10., 10.],
        [10., 40.],
        [0., 40.],
        [0., 0.],
    ];
    app.doc.size = [100., 200.];
    app.doc.shapes = (0..4)
        .map(|i| {
            let mut s = Shape::new("L", vec![l.clone()], INK);
            s.translate([20., 45. * f64::from(i)]);
            s
        })
        .collect();
    // Duas peças em grupo andam juntas.
    for s in &mut app.doc.shapes[..2] {
        s.group = 3;
    }
    let old = app.doc.clone();
    app.nesting.time = 1;
    app.nesting.open = true;
    app.nest_start()?;
    let plan = app.nesting.done.clone().context("sem resultado")?;
    assert_eq!(plan.units.len(), 3);
    assert!(plan.found.missing() == 0 && plan.found.used[0] < plan.before);
    // O resultado já está na folha, e procurar de novo parte do desenho de antes.
    assert!(app.live_on("encaixe") && app.undo.len() == 1);
    app.nest_start()?;
    assert!(
        app.nesting
            .done
            .as_ref()
            .is_some_and(|p| p.from == old.shapes)
    );
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.doc.shapes.len(), 4);
    let all = bounds(&app.doc.shapes).unwrap();
    assert!(all.min.iter().all(|v| *v >= 5.) && all.max[0] <= 95.);
    let areas: Vec<_> = app.doc.shapes.iter().map(Shape::polygons).collect();
    use geo::Area;
    for (i, a) in areas.iter().enumerate() {
        for b in &areas[..i] {
            assert!(a.intersection(b).unsigned_area() < 1e-6);
        }
    }
    let gap = |d: &Doc| {
        let c = |i: usize| d.shapes[i].bbox().center();
        distance(c(0), c(1))
    };
    let kept = |d: &Doc| d.shapes.iter().filter(|s| s.group == 3).count();
    assert_eq!(kept(&app.doc), 2);
    let pair: Vec<_> = (0..4).filter(|&i| app.doc.shapes[i].group == 3).collect();
    let c = |i: usize| app.doc.shapes[i].bbox().center();
    assert!((distance(c(pair[0]), c(pair[1])) - gap(&old)).abs() < 1e-6);
    // Um resultado velho não estraga um desenho novo.
    assert!(app.nest_apply(&plan).is_err());
    app.command(0);
    assert_eq!(app.doc, old);
    // Um desenho dentro do outro não se separa, a não ser que a pessoa queira.
    let dot = Bounds::between([102., 2.], [104., 4.]).rect();
    app.doc.shapes = vec![
        Shape::new(
            "Etiqueta",
            vec![Bounds::between([100., 0.], [120., 20.]).rect()],
            INK,
        ),
        Shape::new("Ponto", vec![dot], INK),
    ];
    assert_eq!(app.nest_ask()?.1.units, [[0, 1]]);
    app.nesting.together = false;
    assert_eq!(app.nest_ask()?.1.units.len(), 2);
    app.nesting.together = true;
    app.doc = old.clone();
    // Sem espaço, as cópias vão para outras pranchetas.
    app.nesting.copies = 6;
    app.sel.clear();
    app.nest_start()?;
    assert!(app.doc.board_count() > 1);
    let total: usize = (0..app.doc.board_count())
        .map(|i| app.doc.board_shapes(i).len())
        .sum();
    assert_eq!(total, 24);
    app.doc.validate()
}
