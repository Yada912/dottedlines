//! Finding ways across the grid.

use crate::grid::{Grid, NONE};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The cheapest ways from a set of starting cells to everywhere else.
pub struct Reach {
    /// The previous cell on the way from the start, or [`NONE`].
    pub back: Vec<u32>,
    pub cost: Vec<u32>,
    /// Cells in the order they were reached, nearest first.
    pub order: Vec<u32>,
}

impl Reach {
    /// The way from a starting cell to `to`, both included.
    pub fn path(&self, to: u32) -> Option<Vec<u32>> {
        if self.cost[to as usize] == u32::MAX {
            return None;
        }
        let mut path = vec![to];
        let mut at = to;
        while self.back[at as usize] != NONE {
            at = self.back[at as usize];
            path.push(at);
        }
        path.reverse();
        Some(path)
    }
}

/// Explores outwards from `from`. `cost` prices a step into a cell, with about
/// 100 for an ordinary one, and `None` blocks it. Stops when `done` says so.
pub fn explore(
    grid: &Grid,
    from: &[u32],
    cost: impl Fn(u32) -> Option<u32>,
    mut done: impl FnMut(u32) -> bool,
) -> Reach {
    let n = grid.len();
    let mut r = Reach {
        back: vec![NONE; n],
        cost: vec![u32::MAX; n],
        order: Vec::new(),
    };
    let mut queue = BinaryHeap::new();
    for &c in from {
        r.cost[c as usize] = 0;
        queue.push((Reverse(0), c));
    }
    while let Some((Reverse(d), c)) = queue.pop() {
        if d > r.cost[c as usize] {
            continue;
        }
        r.order.push(c);
        if done(c) {
            // Cells still waiting have not been settled, so forget them.
            for (_, m) in queue {
                if r.cost[m as usize] >= d && m != c {
                    r.cost[m as usize] = u32::MAX;
                    r.back[m as usize] = NONE;
                }
            }
            break;
        }
        for m in grid.near(c) {
            let Some(step) = cost(m) else { continue };
            // Real spacing keeps ways straight where a globe's cells vary.
            let gap = grid.pos[c as usize].distance(grid.pos[m as usize]) / grid.spacing;
            let e = d + (step as f32 * gap) as u32 + 1;
            if e < r.cost[m as usize] {
                r.cost[m as usize] = e;
                r.back[m as usize] = c;
                queue.push((Reverse(e), m));
            }
        }
    }
    r
}

/// The cheapest way between two cells.
pub fn find(
    grid: &Grid,
    from: u32,
    to: u32,
    cost: impl Fn(u32) -> Option<u32>,
) -> Option<Vec<u32>> {
    let cost = |c| if c == to { Some(100) } else { cost(c) };
    explore(grid, &[from], cost, |c| c == to).path(to)
}
