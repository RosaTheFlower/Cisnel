// SPDX-License-Identifier: GPL-3.0-or-later
//! Barras laterais com largura ajustável. Os ícones se reorganizam em colunas e nenhum sai da tela.
use super::*;
use egui::{CursorIcon, Id, Rect, Sense, Ui};

/// Largura das barras esquerda e direita, em uma coluna.
pub(super) const DEFAULT: [f32; 2] = [SIDE, SIDE];
/// Lado do quadrado de um ícone, quando há altura para ele.
pub(super) const SIDE: f32 = 50.;
/// O menor quadrado. Abaixo disso a barra ganha outra coluna.
const MIN: f32 = 38.;
/// Quadrado que comporta o nome do ícone.
pub(super) const LABEL: f32 = 62.;
pub(super) const MAX_WIDTH: f32 = 330.;
const HANDLE: f32 = 6.;

/// Distribuição dos ícones de uma barra em uma área. O desenho de cada um é um quadrado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Grid {
    pub cols: usize,
    pub width: f32,
    pub cell: Vec2,
    pub labels: bool,
}

impl Grid {
    /// `asked` é a largura escolhida e `named` diz se os ícones têm nome para mostrar.
    pub fn fit(count: usize, asked: Option<f32>, height: f32, max: f32, named: bool) -> Self {
        let count = count.max(1);
        let max = max.clamp(SIDE, MAX_WIDTH);
        let tall = named && count as f32 * LABEL <= height;
        let asked = asked
            .filter(|w| w.is_finite())
            .unwrap_or(if tall { LABEL } else { SIDE })
            .clamp(SIDE, max);
        let limit = ((max / MIN) as usize).clamp(1, count);
        let mut cols = ((asked / MIN) as usize).clamp(1, limit);
        // A janela baixa ganha colunas até tudo caber.
        while cols < limit && count.div_ceil(cols) as f32 * MIN > height {
            cols += 1;
        }
        let rows = count.div_ceil(cols) as f32;
        let side = (height / rows).clamp(MIN, 42.);
        let width = asked
            .max(if cols == 1 { SIDE } else { cols as f32 * side })
            .min(max.max(cols as f32 * MIN));
        let w = width / cols as f32;
        let labels = named && w >= LABEL - 2. && rows * LABEL <= height;
        let h = if labels {
            LABEL
        } else {
            (height / rows).min(w).min(SIDE)
        };
        Self {
            cols,
            width,
            cell: Vec2::new(w, h),
            labels,
        }
    }
    /// Célula do ícone de número `index`.
    pub fn rect(&self, origin: egui::Pos2, index: usize) -> Rect {
        let at = Vec2::new((index % self.cols) as f32, (index / self.cols) as f32);
        Rect::from_min_size(origin + at * self.cell, self.cell)
    }
    #[cfg(test)]
    pub fn height(&self, count: usize) -> f32 {
        count.div_ceil(self.cols) as f32 * self.cell.y
    }
}

/// Largura máxima de uma barra, para o desenho nunca sumir.
pub(super) fn limit(ctx: &egui::Context) -> f32 {
    (ctx.screen_rect().width() * 0.25).clamp(DEFAULT[0], MAX_WIDTH)
}

/// Quadrado que acende em volta do desenho, com a mesma folga dos quatro lados.
fn plate(cell: Rect) -> Rect {
    let side = (cell.width().min(cell.height()) - 6.).max(26.);
    Rect::from_center_size(cell.center(), Vec2::splat(side))
}
/// Fundo de uma célula: a ativa ganha o marcador. Devolve a cor do desenho.
pub(super) fn face(ui: &Ui, cell: Rect, left: bool, active: bool, hovered: bool) -> egui::Color32 {
    let c = crate::theme::t(ui);
    if active {
        let r = plate(cell);
        ui.data_mut(|d| d.insert_temp(Id::new(("ativo na barra", left)), r));
    }
    let id = crate::motion::spot(ui, cell).with(("barra", left));
    let on = crate::motion::fade(ui.ctx(), id, active);
    let hot = crate::motion::fade(ui.ctx(), id.with("ponteiro"), hovered && !active);
    if hot > 0. {
        let r = plate(cell);
        let fill = c.elevado.gamma_multiply(hot);
        ui.painter().rect_filled(r, crate::theme::RAIO, fill);
    }
    c.tinta
        .lerp_to_gamma(if left { c.sobre_primaria } else { c.ativo }, on)
}
/// Marcador do item ativo de uma barra. Desliza de um para outro, por baixo dos desenhos.
pub(super) fn marker(ui: &Ui, left: bool) {
    let id = Id::new(("ativo na barra", left));
    // Quem está ativo se anuncia ao ser desenhado, no quadro anterior.
    let now = ui.data_mut(|d| {
        let r = d.get_temp::<Rect>(id);
        d.remove::<Rect>(id);
        r
    });
    let last = id.with("último");
    if let Some(r) = now {
        ui.data_mut(|d| d.insert_temp(last, r));
    }
    let k = crate::motion::fade(ui.ctx(), id.with("à vista"), now.is_some());
    let Some(r) = ui.data(|d| d.get_temp::<Rect>(last)).filter(|_| k > 0.) else {
        return;
    };
    let r = crate::motion::slide(ui.ctx(), id.with("lugar"), ui.max_rect(), r);
    let c = crate::theme::t(ui);
    let fill = if left { c.primaria } else { c.tinta_ativa };
    let shrink = 4. * (1. - k);
    ui.painter().rect_filled(
        r.shrink(shrink),
        crate::theme::RAIO + 2,
        fill.gamma_multiply(k),
    );
}

/// Borda de arraste. Devolve a nova largura pedida, ou `None` dentro de `Some` para o padrão.
pub(super) fn handle(ui: &Ui, bar: Rect, left: bool, width: f32, base: f32) -> Option<Option<f32>> {
    let x = if left { bar.right() } else { bar.left() };
    let strip = if left {
        Rect::from_min_max(
            egui::pos2(x - HANDLE, bar.top()),
            egui::pos2(x, bar.bottom()),
        )
    } else {
        Rect::from_min_max(
            egui::pos2(x, bar.top()),
            egui::pos2(x + HANDLE, bar.bottom()),
        )
    };
    let response = ui
        .interact(
            strip,
            Id::new(("borda da barra", left)),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::ResizeHorizontal);
    let active = response.hovered() || response.dragged();
    let grip = strip.center();
    let ink = if active {
        crate::theme::t(ui).primaria
    } else {
        crate::theme::t(ui).borda_forte
    };
    if active {
        ui.painter().rect_filled(
            Rect::from_center_size(
                egui::pos2(if left { x - 1. } else { x + 1. }, bar.center().y),
                Vec2::new(2., bar.height()),
            ),
            0.,
            ink,
        );
    }
    for dy in [-6., 0., 6.] {
        ui.painter()
            .circle_filled(grip + Vec2::new(0., dy), 1.4, ink);
    }
    if response.double_clicked() {
        return Some(None);
    }
    let start = Id::new(("largura da barra", left));
    if response.drag_started() {
        // O cursor pode ter andado antes de o arraste ser reconhecido.
        let origin = ui.input(|i| i.pointer.press_origin()).map_or(x, |p| p.x);
        ui.data_mut(|d| d.insert_temp(start, (origin, width)));
    }
    if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
        && let Some((origin, from)) = ui.data(|d| d.get_temp::<(f32, f32)>(start))
    {
        let delta = if left {
            pointer.x - origin
        } else {
            origin - pointer.x
        };
        return Some(Some((from + delta).clamp(base, limit(ui.ctx()))));
    }
    response.on_hover_text("Arraste para mudar a largura • Clique duplo volta ao padrão");
    None
}

#[test]
fn icons_are_square_and_always_fit() {
    for (count, named) in [(9, false), (20, true), (26, false)] {
        for height in [330., 420., 560., 686., 900., 1400.] {
            for asked in [
                None,
                Some(20.),
                Some(54.),
                Some(120.),
                Some(220.),
                Some(f32::NAN),
            ] {
                let g = Grid::fit(count, asked, height, 330., named);
                assert!(
                    g.height(count) <= height + 0.01,
                    "{count} {height} {asked:?} {g:?}"
                );
                assert!(g.cell.x >= MIN - 0.01 && g.cell.y >= MIN.min(height / 9.) - 0.01);
                let last = g.rect(egui::Pos2::ZERO, count - 1);
                assert!(last.right() <= g.width + 0.01 && last.bottom() <= height + 0.01);
                let p = plate(last);
                assert!((p.width() - p.height()).abs() < 0.001 && last.contains_rect(p));
            }
        }
    }
    // Mais largura vira mais colunas, sem voltar atrás no caminho.
    let mut cols = 0;
    for w in 50..330 {
        let g = Grid::fit(20, Some(w as f32), 2000., 330., false);
        assert!(g.cols >= cols && g.width >= w as f32);
        cols = g.cols;
    }
    assert_eq!(cols, 8);
    // Janela alta mostra os nomes; a baixa ganha uma coluna.
    assert!(Grid::fit(20, None, 1300., 330., true).labels);
    assert_eq!(Grid::fit(20, None, 580., 330., true).cols, 2);
}
