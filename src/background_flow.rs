// SPDX-License-Identifier: GPL-3.0-or-later
//! Corte mínimo em grade de oito vizinhos, pelo método de Boykov e Kolmogorov.
use std::collections::VecDeque;

const NONE: u8 = 0;
const SOURCE: u8 = 1;
const SINK: u8 = 2;
const ROOT: u8 = 8;
const ORPHAN: u8 = 9;

pub struct Flow {
    w: usize,
    width: usize,
    step: [isize; 8],
    /// Capacidade restante de cada ponto para o vizinho da direção.
    link: [Vec<f32>; 8],
    /// Positivo liga à figura, negativo ao fundo.
    end: Vec<f32>,
    tree: Vec<u8>,
    parent: Vec<u8>,
    stamp: Vec<u32>,
    dist: Vec<u32>,
    queued: Vec<bool>,
    active: VecDeque<u32>,
    orphans: VecDeque<u32>,
    time: u32,
}
impl Flow {
    /// Direções pares; a volta é sempre a direção ímpar seguinte.
    pub const FORWARD: [(isize, isize); 4] = [(1, 0), (0, 1), (1, 1), (-1, 1)];

    pub fn new(w: usize, h: usize) -> Self {
        // Uma volta de pontos vazios dispensa testar os limites da grade.
        let width = w + 2;
        let n = width * (h + 2);
        let mut step = [0; 8];
        for (i, (dx, dy)) in Self::FORWARD.into_iter().enumerate() {
            step[i * 2] = dy * width as isize + dx;
            step[i * 2 + 1] = -step[i * 2];
        }
        Self {
            w,
            width,
            step,
            link: std::array::from_fn(|_| vec![0.; n]),
            end: vec![0.; n],
            tree: vec![NONE; n],
            parent: vec![ROOT; n],
            stamp: vec![0; n],
            dist: vec![0; n],
            queued: vec![false; n],
            active: VecDeque::new(),
            orphans: VecDeque::new(),
            time: 0,
        }
    }
    fn node(&self, i: usize) -> usize {
        (i / self.w + 1) * self.width + i % self.w + 1
    }
    fn at(&self, i: usize, dir: usize) -> usize {
        (i as isize + self.step[dir]) as usize
    }
    pub fn terminal(&mut self, i: usize, v: f32) {
        let i = self.node(i);
        self.end[i] = v;
    }
    pub fn link(&mut self, i: usize, forward: usize, v: f32) {
        let i = self.node(i);
        let j = self.at(i, forward * 2);
        self.link[forward * 2][i] = v;
        self.link[forward * 2 + 1][j] = v;
    }
    pub fn source_side(&self, i: usize) -> bool {
        let i = self.node(i);
        self.tree[i] == SOURCE || self.tree[i] == NONE && self.end[i] > 0.
    }
    fn wake(&mut self, i: usize) {
        if !self.queued[i] {
            self.queued[i] = true;
            self.active.push_back(i as u32);
        }
    }
    /// Sobra de `i` para `j` no sentido em que a árvore cresce.
    fn room(&self, tree: u8, i: usize, j: usize, dir: usize) -> f32 {
        if tree == SOURCE {
            self.link[dir][i]
        } else {
            self.link[dir ^ 1][j]
        }
    }
    pub fn solve(&mut self) {
        for i in 0..self.end.len() {
            if self.end[i] != 0. {
                self.tree[i] = if self.end[i] > 0. { SOURCE } else { SINK };
                self.dist[i] = 1;
                self.wake(i);
            }
        }
        while let Some(&front) = self.active.front() {
            let i = front as usize;
            let tree = self.tree[i];
            let mut found = None;
            if tree != NONE {
                for dir in 0..8 {
                    let j = self.at(i, dir);
                    if self.room(tree, i, j, dir) <= 0. {
                        continue;
                    }
                    if self.tree[j] == NONE {
                        self.tree[j] = tree;
                        self.parent[j] = (dir ^ 1) as u8;
                        self.stamp[j] = self.stamp[i];
                        self.dist[j] = self.dist[i] + 1;
                        self.wake(j);
                    } else if self.tree[j] != tree {
                        found = Some(if tree == SOURCE {
                            (i, j, dir)
                        } else {
                            (j, i, dir ^ 1)
                        });
                        break;
                    } else if self.stamp[j] <= self.stamp[i] && self.dist[j] > self.dist[i] {
                        self.parent[j] = (dir ^ 1) as u8;
                        self.stamp[j] = self.stamp[i];
                        self.dist[j] = self.dist[i] + 1;
                    }
                }
            }
            match found {
                Some((a, b, dir)) => {
                    self.time += 1;
                    self.augment(a, b, dir);
                    while let Some(o) = self.orphans.pop_front() {
                        self.adopt(o as usize);
                    }
                }
                None => {
                    self.active.pop_front();
                    self.queued[i] = false;
                }
            }
        }
    }
    fn augment(&mut self, a: usize, b: usize, dir: usize) {
        let mut push = self.link[dir][a];
        for (start, tree) in [(a, SOURCE), (b, SINK)] {
            let mut x = start;
            while self.parent[x] != ROOT {
                let p = self.parent[x] as usize;
                let y = self.at(x, p);
                push = push.min(self.room(tree, y, x, p ^ 1));
                x = y;
            }
            push = push.min(self.end[x].abs());
        }
        self.link[dir][a] -= push;
        self.link[dir ^ 1][b] += push;
        for (start, tree) in [(a, SOURCE), (b, SINK)] {
            let mut x = start;
            while self.parent[x] != ROOT {
                let p = self.parent[x] as usize;
                let y = self.at(x, p);
                let (from, to, way) = if tree == SOURCE {
                    (y, x, p ^ 1)
                } else {
                    (x, y, p)
                };
                self.link[way][from] -= push;
                self.link[way ^ 1][to] += push;
                if self.link[way][from] <= 0. {
                    self.orphan(x);
                }
                x = y;
            }
            self.end[x] -= if tree == SOURCE { push } else { -push };
            if self.end[x] == 0. {
                self.orphan(x);
            }
        }
    }
    fn orphan(&mut self, i: usize) {
        self.parent[i] = ORPHAN;
        self.orphans.push_back(i as u32);
    }
    /// Passos até a raiz, ou `None` quando o ramo terminou solto.
    fn origin(&mut self, start: usize) -> Option<u32> {
        let mut x = start;
        let mut d = 0;
        loop {
            if self.stamp[x] == self.time {
                d += self.dist[x];
                break;
            }
            d += 1;
            match self.parent[x] {
                ROOT => {
                    self.stamp[x] = self.time;
                    self.dist[x] = 1;
                    break;
                }
                ORPHAN => return None,
                p => x = self.at(x, p as usize),
            }
        }
        let mut x = start;
        let mut left = d;
        while self.stamp[x] != self.time {
            self.stamp[x] = self.time;
            self.dist[x] = left;
            left -= 1;
            x = self.at(x, self.parent[x] as usize);
        }
        Some(d)
    }
    fn adopt(&mut self, i: usize) {
        let tree = self.tree[i];
        let mut best = (u32::MAX, 0);
        for dir in 0..8 {
            let j = self.at(i, dir);
            if self.tree[j] == tree
                && self.room(tree, j, i, dir ^ 1) > 0.
                && let Some(d) = self.origin(j)
                && d < best.0
            {
                best = (d, dir);
            }
        }
        if best.0 < u32::MAX {
            self.parent[i] = best.1 as u8;
            self.stamp[i] = self.time;
            self.dist[i] = best.0 + 1;
            return;
        }
        for dir in 0..8 {
            let j = self.at(i, dir);
            if self.tree[j] != tree {
                continue;
            }
            if self.room(tree, j, i, dir ^ 1) > 0. {
                self.wake(j);
            }
            if self.parent[j] < ROOT && self.parent[j] as usize == dir ^ 1 {
                self.orphan(j);
            }
        }
        self.tree[i] = NONE;
        self.parent[i] = ROOT;
    }
}

#[test]
fn minimum_cut_matches_brute_force() {
    // Grade 3 x 3: compara com as 512 divisões possíveis.
    let mut state = 7u32;
    let mut random = move || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 16) as f32 / 65536.
    };
    for _ in 0..60 {
        let ends: Vec<f32> = (0..9).map(|_| (random() - 0.5) * 8.).collect();
        let mut flow = Flow::new(3, 3);
        let mut links = Vec::new();
        for (i, v) in ends.iter().enumerate() {
            flow.terminal(i, *v);
            for (dir, (dx, dy)) in Flow::FORWARD.into_iter().enumerate() {
                let (x, y) = ((i % 3) as isize + dx, (i / 3) as isize + dy);
                if (0..3).contains(&x) && y < 3 {
                    let v = random() * 3.;
                    flow.link(i, dir, v);
                    links.push((i, (y * 3 + x) as usize, v));
                }
            }
        }
        let energy = |side: &dyn Fn(usize) -> bool| -> f32 {
            let own: f32 = (0..9)
                .map(|i| match side(i) {
                    true => (-ends[i]).max(0.),
                    false => ends[i].max(0.),
                })
                .sum();
            let cut: f32 = links
                .iter()
                .filter(|(a, b, _)| side(*a) != side(*b))
                .map(|l| l.2)
                .sum();
            own + cut
        };
        let best = (0..512)
            .map(|m| energy(&|i| m >> i & 1 == 1))
            .fold(f32::MAX, f32::min);
        flow.solve();
        let ours = energy(&|i| flow.source_side(i));
        assert!((ours - best).abs() < 1e-3, "{ours} contra {best}");
    }
}
