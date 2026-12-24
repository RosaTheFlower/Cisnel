// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[derive(Default, Clone, Debug, Copy, PartialEq, Eq)]
pub(super) enum Order {
    #[default]
    Row,
    Column,
    HorizontalSnake,
    VerticalSnake,
}

impl Order {
    pub(super) fn indices(self, count: usize, cols: usize) -> Vec<usize> {
        let cols = cols.max(1);
        let mut indices = Vec::with_capacity(count);
        match self {
            Self::Row | Self::HorizontalSnake => {
                for (row, start) in (0..count).step_by(cols).enumerate() {
                    let end = start.saturating_add(cols).min(count);
                    indices.extend(start..end);
                    if self == Self::HorizontalSnake && row % 2 == 1 {
                        indices[start..].reverse();
                    }
                }
            }
            Self::Column | Self::VerticalSnake => {
                for col in 0..cols.min(count) {
                    let start = indices.len();
                    indices.extend((col..count).step_by(cols));
                    if self == Self::VerticalSnake && col % 2 == 1 {
                        indices[start..].reverse();
                    }
                }
            }
        }
        indices
    }

    fn label(self) -> &'static str {
        match self {
            Self::Row => "Por linha",
            Self::Column => "Por coluna",
            Self::HorizontalSnake => "Serpentina horizontal",
            Self::VerticalSnake => "Serpentina vertical",
        }
    }

    pub(super) fn controls(&mut self, ui: &mut Ui) {
        egui::ComboBox::from_label("Ordem dos painéis")
            .selected_text(self.label())
            .show_ui(ui, |ui| {
                for order in [
                    Self::Row,
                    Self::Column,
                    Self::HorizontalSnake,
                    Self::VerticalSnake,
                ] {
                    ui.selectable_value(self, order, order.label());
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::Order;

    #[test]
    fn partial_last_row() {
        assert_eq!(Order::default().indices(8, 3), [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(Order::Column.indices(8, 3), [0, 3, 6, 1, 4, 7, 2, 5]);
        assert_eq!(
            Order::HorizontalSnake.indices(8, 3),
            [0, 1, 2, 5, 4, 3, 6, 7]
        );
        assert_eq!(Order::VerticalSnake.indices(8, 3), [0, 3, 6, 7, 4, 1, 2, 5]);
        assert_eq!(Order::HorizontalSnake.indices(6, 4), [0, 1, 2, 3, 5, 4]);
        assert_eq!(Order::VerticalSnake.indices(7, 3), [0, 3, 6, 4, 1, 2, 5]);
    }

    #[test]
    fn every_panel_exactly_once() {
        for order in [
            Order::Row,
            Order::Column,
            Order::HorizontalSnake,
            Order::VerticalSnake,
        ] {
            for count in 0..20 {
                for cols in 0..=21 {
                    let mut indices = order.indices(count, cols);
                    indices.sort_unstable();
                    assert_eq!(indices, (0..count).collect::<Vec<_>>());
                }
            }
        }
    }
}
