// SPDX-License-Identifier: GPL-3.0-or-later
//! Barras laterais com largura ajustável. Os ícones se reorganizam em colunas e nenhum sai da tela.
use super::*;
use egui::{CursorIcon, Id, Rect, Sense, Ui};

/// Largura das barras esquerda e direita, em uma coluna.
pub(super) const DEFAULT: [f32; 2] = [54., 46.];
const MIN_W: f32 = 40.;
const MIN_H: f32 = 28.;
pub(super) const MAX_WIDTH: f32 = 330.;
const HANDLE: f32 = 6.;

/// Distribuição dos ícones de uma barra em uma área.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Grid {
    pub cols: usize,
    pub width: f32,
    pub cell: Vec2,
    pub labels: bool,
}

impl Grid {
    /// `asked` é a largura escolhida, `base` a de uma coluna e `label` a altura de célula que
    /// comporta o nome do ícone.
    pub fn fit(
        count: usize,
        asked: Option<f32>,
        base: f32,
        height: f32,
        max: f32,
        label: Option<f32>,
    ) -> Self {
        let count = count.max(1);
        let max = max.clamp(base, MAX_WIDTH);
        let asked = asked
            .filter(|w| w.is_finite())
            .unwrap_or(base)
            .clamp(base, max);
        let limit = ((max / MIN_W) as usize).clamp(1, count);
        let mut cols = ((asked / MIN_W) as usize).clamp(1, limit);
        // A janela baixa ganha colunas até tudo caber.
        while cols < limit && count.div_ceil(cols) as f32 * MIN_H > height {
            cols += 1;
        }
        let width = asked.max(if cols == 1 { base } else { cols as f32 * MIN_W });
        let rows = count.div_ceil(cols) as f32;
        let w = width / cols as f32;
        let labels = label.is_some_and(|h| w >= base && rows * h <= height);
        let h = if labels {
            label.unwrap_or(base)
        } else {
            (height / rows).clamp(MIN_H, base)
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

/// Fundo de uma célula: a ativa ganha uma barra na borda de fora. Devolve a cor do desenho.
pub(super) fn face(ui: &Ui, cell: Rect, left: bool, active: bool, hovered: bool) -> egui::Color32 {
    let c = crate::theme::t(ui);
    if active {
        let r = cell.shrink2(Vec2::new(5., 3.));
        ui.data_mut(|d| d.insert_temp(Id::new(("ativo na barra", left)), r));
    }
    let id = crate::motion::spot(ui, cell).with(("barra", left));
    let on = crate::motion::fade(ui.ctx(), id, active);
    let hot = crate::motion::fade(ui.ctx(), id.with("ponteiro"), hovered && !active);
    if hot > 0. {
        let r = cell.shrink2(Vec2::new(5., 3.));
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
fn icons_always_fit_and_follow_the_width() {
    for (count, base) in [(9, DEFAULT[0]), (20, DEFAULT[1])] {
        for height in [300., 420., 560., 686., 900., 1400.] {
            for asked in [
                None,
                Some(20.),
                Some(54.),
                Some(120.),
                Some(220.),
                Some(f32::NAN),
            ] {
                let g = Grid::fit(count, asked, base, height, 330., Some(62.));
                assert!(
                    g.height(count) <= height + 0.01,
                    "{count} {height} {asked:?} {g:?}"
                );
                assert!(g.cell.x >= 40. && g.cell.y >= MIN_H);
                let last = g.rect(egui::Pos2::ZERO, count - 1);
                assert!(last.right() <= g.width + 0.01 && last.bottom() <= height + 0.01);
            }
        }
    }
    // Mais largura vira mais colunas, sem voltar atrás no caminho.
    let mut cols = 0;
    for w in 46..330 {
        let g = Grid::fit(20, Some(w as f32), DEFAULT[1], 2000., 330., None);
        assert!(g.cols >= cols && g.width >= w as f32);
        cols = g.cols;
    }
    assert_eq!(cols, 8);
    assert_eq!(Grid::fit(20, None, DEFAULT[1], 580., 330., None).cols, 1);
}
