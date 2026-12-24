// SPDX-License-Identifier: GPL-3.0-or-later
use super::{Path, Shape, closed};
use std::collections::HashSet;

type Vertex = [u64; 2];

// Keep the first toolpath intact. The canonical order is only for comparison.
pub(super) fn retain_unique(paths: &mut Vec<(&Shape, &Path)>) {
    let mut seen = HashSet::with_capacity(paths.len());
    paths.retain(|(_, path)| seen.insert(key(path)));
}

fn key(path: &Path) -> (bool, Vec<Vertex>) {
    let ring = closed(path);
    let points = &path[..path.len() - usize::from(ring)];
    // Treat -0 and +0 alike, without rounding nearby cuts onto one another.
    let mut forward: Vec<_> = points
        .iter()
        .map(|p| p.map(|x| if x == 0. { 0 } else { x.to_bits() }))
        .collect();
    if ring {
        rotate_to_minimum(&mut forward);
        let mut reverse = forward.clone();
        reverse.reverse();
        rotate_to_minimum(&mut reverse);
        (true, forward.min(reverse))
    } else {
        if forward.iter().rev().lt(forward.iter()) {
            forward.reverse();
        }
        (false, forward)
    }
}

// Compare cyclic starts in linear time, even when the least vertex repeats.
// A mismatch after k equal vertices also rules out the next k starts on
// the losing side, since each has the same smaller counterpart.
fn rotate_to_minimum(points: &mut [Vertex]) {
    let n = points.len();
    let (mut a, mut b, mut k) = (0, 1, 0);
    while a < n && b < n && k < n {
        let x = points[(a + k) % n];
        let y = points[(b + k) % n];
        if x == y {
            k += 1;
            continue;
        }
        if x > y {
            a += k + 1;
            if a == b {
                a += 1;
            }
        } else {
            b += k + 1;
            if a == b {
                b += 1;
            }
        }
        k = 0;
    }
    points.rotate_left(a.min(b));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coincidence_requires_all_vertices_in_order() {
        let (a, b, c, d) = ([0., 0.], [5., 0.], [5., 5.], [0., 5.]);
        let ring = key(&vec![a, b, c, d, a]);
        assert_eq!(ring, key(&vec![c, d, a, b, c]));
        assert_eq!(ring, key(&vec![b, [-0., 0.], d, c, b]));
        assert_ne!(ring, key(&vec![a, c, b, d, a]));
        assert_ne!(ring, key(&vec![a, b, c, d]));
        assert_ne!(ring, key(&vec![a, [5.000001, 0.], c, d, a]));
        assert_eq!(key(&vec![a, b, c]), key(&vec![c, b, a]));
        assert_ne!(key(&vec![a, b, c]), key(&vec![b, c, a]));
    }

    #[test]
    fn repeated_vertices_and_periodic_rings() {
        let (a, b, c) = ([1., 1.], [2., 1.], [1., 2.]);
        let mut path = vec![a, b, a, c, a, b, a, c];
        let expected = key(&[path.as_slice(), &[a]].concat());
        for _ in 0..path.len() {
            path.rotate_left(1);
            path.push(path[0]);
            assert_eq!(expected, key(&path));
            path.reverse();
            assert_eq!(expected, key(&path));
            path.reverse();
            path.pop();
        }
    }
}
