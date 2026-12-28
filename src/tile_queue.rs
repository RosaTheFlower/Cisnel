// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

impl Fleet {
    pub(crate) fn queue_tiles(&mut self, pages: Vec<(String, Doc)>) -> Result<usize> {
        let mut pending = Vec::new();
        for (name, page) in pages {
            page.validate().with_context(|| format!("Painel {name}"))?;
            let doc =
                crate::send_actions::outlined_document(std::borrow::Cow::Owned(page)).into_owned();
            if output::cut_paths(&doc).is_empty() {
                continue;
            }
            let [w, h] = crate::canvas::mat_size(&self.setup.mat, doc.size);
            let max_width = match self.setup.model.as_str() {
                "Cameo4_Pro" | "Cameo_Pro_MK-II" => 609.6,
                model if model.ends_with("_Plus") => 381.,
                "Portrait4" => 215.9,
                model if model.starts_with("Portrait") => 203.2,
                _ => 304.8,
            };
            ensure!(
                w <= max_width,
                "Painel {name}: a base ou a folha é mais larga que a máquina."
            );
            ensure!(
                doc.size[0] <= w && doc.size[1] <= h,
                "Painel {name}: a folha é maior que a base."
            );
            job(&doc, &self.setup, true).with_context(|| format!("Painel {name}"))?;
            pending.push(Batch {
                name,
                doc,
                setup: self.setup.clone(),
            });
        }
        let count = pending.len();
        self.batches.extend(pending);
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(name: &str) -> (String, Doc) {
        let rect = Bounds::between([5., 5.], [20., 20.]).rect();
        let mut shape = Shape::new("Recorte", vec![rect], INK);
        shape.send_outline = true;
        (
            name.into(),
            Doc {
                size: [100., 100.],
                marks: false,
                shapes: vec![shape],
                ..Default::default()
            },
        )
    }

    #[test]
    fn queue_outlined_tiles_in_order_without_print_only_pages() -> Result<()> {
        let mut fleet = Fleet::default();
        fleet.setup.mirror_x = true;
        let mut print = tile("B");
        print.1.shapes[0].action = Action::Print;
        assert_eq!(fleet.queue_tiles(vec![tile("A"), print, tile("C")])?, 2);
        assert_eq!(fleet.batches[0].name, "A");
        assert_eq!(fleet.batches[1].name, "C");
        assert!(
            fleet
                .batches
                .iter()
                .all(|b| b.setup.mirror_x && !b.doc.shapes[0].send_outline)
        );
        Ok(())
    }

    #[test]
    fn invalid_tile_never_appends_earlier_pages() -> Result<()> {
        let mut fleet = Fleet::default();
        fleet.queue_tiles(vec![tile("Original")])?;
        let mut oversized = tile("Base");
        oversized.1.size[0] = 400.;
        let mut outside = tile("Limite");
        outside.1.size[1] = 15.;
        for bad in [oversized, outside] {
            assert!(fleet.queue_tiles(vec![tile("A"), bad]).is_err());
            assert_eq!(fleet.batches.len(), 1);
            assert_eq!(fleet.batches[0].name, "Original");
        }
        Ok(())
    }
}
