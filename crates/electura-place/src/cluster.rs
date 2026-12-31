//! A first arrangement: what is strongly connected goes into the same part of the board.
//!
//! Components are joined two by two, the most strongly connected first, into a tree. The tree is
//! then laid out on the board by cutting it in two again and again, each half in proportion to the
//! room its components need.

use crate::area::Box4;
use crate::num::{dist, Rng};
use crate::problem::Problem;

/// A group of components: what it consists of, and its two halves.
#[derive(Clone, Debug)]
pub struct Node {
    pub items: Vec<usize>,
    pub halves: Option<(usize, usize)>,
    area: f64,
}

/// The tree over the movable components, leaves first; the last node holds all of them.
pub fn tree(p: &Problem) -> Vec<Node> {
    let n = p.movable.len();
    let mut leaf = vec![usize::MAX; p.items.len()];
    let mut nodes: Vec<Node> = Vec::with_capacity(2 * n);
    for (k, &i) in p.movable.iter().enumerate() {
        let b = p.items[i].geo[0].bounds;
        let wide = p.items[i].halo.max(p.items[i].gap);
        leaf[i] = k;
        nodes.push(Node { items: vec![i], halves: None, area: (b[2] - b[0] + wide) * (b[3] - b[1] + wide) });
    }
    if n < 2 {
        return nodes;
    }

    // How strongly each two belong together. Rows and columns are reused for merged nodes.
    let mut pull = vec![0.0f64; n * n];
    let mut add = |a: usize, b: usize, v: f64| {
        if a != b && a != usize::MAX && b != usize::MAX {
            pull[a * n + b] += v;
            pull[b * n + a] += v;
        }
    };
    for net in p.nets.iter().filter(|net| !net.large) {
        let v = net.weight / (net.pins.len() - 1) as f64;
        for (k, &a) in net.pins.iter().enumerate() {
            for &b in &net.pins[k + 1..] {
                add(leaf[p.pins[a].item], leaf[p.pins[b].item], v);
            }
        }
    }
    for link in &p.links {
        add(leaf[link.cap], leaf[link.part], 5.0 * link.weight);
    }
    for g in 0..p.groups {
        let members: Vec<usize> = p.movable.iter().copied().filter(|&i| p.items[i].group == Some(g)).collect();
        for (k, &a) in members.iter().enumerate() {
            for &b in &members[k + 1..] {
                add(leaf[a], leaf[b], 0.3);
            }
        }
    }

    let mut node_at: Vec<usize> = (0..n).collect();
    let mut live: Vec<usize> = (0..n).collect();
    let score = |pull: &[f64], nodes: &[Node], node_at: &[usize], a: usize, b: usize| {
        let sizes = nodes[node_at[a]].items.len() + nodes[node_at[b]].items.len();
        // Even without a connection the small ones join first, so the tree stays balanced.
        (pull[a * n + b] + 1e-3) / sizes as f64
    };
    // The best partner of each row, looked up again only when it may have changed.
    let search = |pull: &[f64], nodes: &[Node], node_at: &[usize], live: &[usize], a: usize| {
        let mut best = (f64::NEG_INFINITY, a);
        for &b in live.iter().filter(|&&b| b != a) {
            let s = score(pull, nodes, node_at, a, b);
            if s > best.0 {
                best = (s, b);
            }
        }
        best
    };
    let mut partner: Vec<(f64, usize)> = (0..n).map(|a| search(&pull, &nodes, &node_at, &live, a)).collect();
    while live.len() > 1 {
        let mut a = live[0];
        for &k in &live {
            if partner[k].0 > partner[a].0 {
                a = k;
            }
        }
        let b = partner[a].1;
        let (na, nb) = (node_at[a], node_at[b]);
        let items = nodes[na].items.iter().chain(&nodes[nb].items).copied().collect();
        nodes.push(Node { items, halves: Some((na, nb)), area: nodes[na].area + nodes[nb].area });
        node_at[a] = nodes.len() - 1;
        live.retain(|&k| k != b);
        for &k in &live {
            if k != a {
                pull[a * n + k] += pull[b * n + k];
                pull[k * n + a] = pull[a * n + k];
            }
        }
        if live.len() < 2 {
            break;
        }
        partner[a] = search(&pull, &nodes, &node_at, &live, a);
        for &k in &live {
            if k != a && (partner[k].1 == a || partner[k].1 == b) {
                partner[k] = search(&pull, &nodes, &node_at, &live, k);
            } else if k != a {
                let s = score(&pull, &nodes, &node_at, k, a);
                if s > partner[k].0 {
                    partner[k] = (s, a);
                }
            }
        }
    }
    nodes
}

/// Lay the tree out on the board: the middle of every movable component, in the order of `movable`.
pub fn lay_out(p: &Problem, nodes: &[Node], rng: &mut Rng) -> Vec<(usize, [f64; 2])> {
    // Where the fixed ends of an item's nets are, on average.
    let anchor = |items: &[usize]| -> Option<[f64; 2]> {
        let (mut sum, mut n) = ([0.0, 0.0], 0.0);
        for &i in items {
            for &net in p.items[i].nets.iter().filter(|&&n| !p.nets[n].large) {
                for &pin in &p.nets[net].pins {
                    let other = &p.items[p.pins[pin].item];
                    if !other.movable {
                        let q = other.geo[0].pins[p.pins[pin].slot];
                        let w = p.nets[net].weight / p.nets[net].pins.len() as f64;
                        sum = [sum[0] + w * (q[0] + other.home[0]), sum[1] + w * (q[1] + other.home[1])];
                        n += w;
                    }
                }
            }
        }
        (n > 0.0).then(|| [sum[0] / n, sum[1] / n])
    };
    let mut out = Vec::with_capacity(p.movable.len());
    let mut todo: Vec<(usize, Box4)> = Vec::new();
    if !nodes.is_empty() {
        todo.push((nodes.len() - 1, p.region.bounds));
    }
    while let Some((node, b)) = todo.pop() {
        let Some((l, r)) = nodes[node].halves else {
            out.push((nodes[node].items[0], [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]));
            continue;
        };
        let cut = |share: f64| {
            if b[2] - b[0] >= b[3] - b[1] {
                let x = b[0] + (b[2] - b[0]) * share;
                ([b[0], b[1], x, b[3]], [x, b[1], b[2], b[3]])
            } else {
                let y = b[1] + (b[3] - b[1]) * share;
                ([b[0], b[1], b[2], y], [b[0], y, b[2], b[3]])
            }
        };
        let share = nodes[l].area / (nodes[l].area + nodes[r].area);
        // Each half goes to the side of the fixed components it is connected to; without any,
        // chance decides.
        let middle = |b: Box4| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let cost = |(bl, br): (Box4, Box4)| {
            let far = |node: usize, b: Box4| anchor(&nodes[node].items).map_or(0.0, |a| dist(a, middle(b)));
            far(l, bl) + far(r, br)
        };
        let straight = cut(share);
        let swapped = { let (first, second) = cut(1.0 - share); (second, first) };
        let (cs, cw) = (cost(straight), cost(swapped));
        let chance = rng.unit() < 0.5;
        let (bl, br) = if cs < cw || (cs == cw && chance) { straight } else { swapped };
        todo.push((l, bl));
        todo.push((r, br));
    }
    out.sort_by_key(|(i, _)| *i);
    out
}
