use macroquad::prelude::*;
use std::collections::{HashMap, VecDeque};

use crate::game::*;
use crate::world::*;

pub const RES_NAMES: [&str; 3] = ["Raw", "Iron", "Gas"];
// colour of the richest and of the poorest ground for each resource: orange (Raw), blue (Iron), dark grey (Gas)
const HIGH: [[f32; 3]; 3] = [[0.93, 0.42, 0.0], [0.05, 0.24, 0.85], [0.13, 0.13, 0.15]];
const LOW: [[f32; 3]; 3] = [[1.0, 0.86, 0.62], [0.72, 0.83, 1.0], [0.80, 0.80, 0.82]];
const LEVELS: f32 = 8.0; // the gradient is drawn in this many steps so the rings of rich -> poor ground are easy to see
const TILES_PER_SEED: usize = 1800; // roughly how much land one resource field covers

pub fn res_color(kind: u8, u: u8) -> Color {
    let k = (kind as usize).min(2);
    let t = (u as f32 / 255.0 * LEVELS).round() / LEVELS;
    let mix = |i: usize| LOW[k][i] + (HIGH[k][i] - LOW[k][i]) * t;
    Color::new(mix(0), mix(1), mix(2), 1.0)
}

// Every landmass gets fields of Raw, Iron and Gas. A field is richest at its centre and thins out towards its
// edge, where it meets the thin edge of the next field: high A, medium A, low A, low B, medium B, high B.
pub fn build(c: &mut Cells) {
    let mut by_reg: HashMap<u16, Vec<u32>> = HashMap::new();
    for &t in &c.land_list {
        by_reg.entry(c.reg[t as usize]).or_default().push(t);
    }
    let mut regs: Vec<u16> = by_reg.keys().copied().collect();
    regs.sort();
    let mut seed_cell: Vec<u32> = Vec::new();
    let mut seed_kind: Vec<u8> = Vec::new();
    let mut reg_kind: HashMap<u16, u8> = HashMap::new();
    for r in regs {
        let cells = &by_reg[&r];
        let area = cells.len();
        let mut n = (area / TILES_PER_SEED).clamp(1, 40);
        if area >= 700 {
            n = n.max(3); // a real landmass has all three resources
        }
        let mut kinds: Vec<u8> = (0..n).map(|i| (i % 3) as u8).collect();
        for i in (1..n).rev() {
            kinds.swap(i, rand::gen_range(0, i + 1));
        }
        if n < 3 {
            for k in kinds.iter_mut() {
                *k = rand::gen_range(0, 3) as u8;
            }
        }
        // spread the field centres out: of a few random candidates take the one farthest from the others
        let mut chosen: Vec<u32> = Vec::new();
        for _ in 0..n {
            let mut best = (0.0f32, cells[rand::gen_range(0, area)]);
            for _ in 0..10 {
                let cand = cells[rand::gen_range(0, area)];
                let (cx, cy) = ((cand as usize % SW) as f32, (cand as usize / SW) as f32);
                let md = chosen
                    .iter()
                    .map(|&o| {
                        let (ox, oy) = ((o as usize % SW) as f32, (o as usize / SW) as f32);
                        (cx - ox) * (cx - ox) + (cy - oy) * (cy - oy)
                    })
                    .fold(f32::MAX, f32::min);
                let md = if chosen.is_empty() { 1.0 } else { md };
                if md > best.0 {
                    best = (md, cand);
                }
            }
            chosen.push(best.1);
        }
        for (i, &cell) in chosen.iter().enumerate() {
            seed_cell.push(cell);
            seed_kind.push(kinds[i]);
        }
        reg_kind.insert(r, kinds[0]);
    }
    // distance to the nearest field centre and to the nearest one of a different field, over land
    let n = SW * SH;
    let none = u32::MAX;
    let (mut s1, mut s2) = (vec![none; n], vec![none; n]);
    let (mut d1, mut d2) = (vec![0u16; n], vec![0u16; n]);
    let mut q: VecDeque<(u32, u32, u16)> = VecDeque::new();
    for (id, &cell) in seed_cell.iter().enumerate() {
        s1[cell as usize] = id as u32;
        q.push_back((cell, id as u32, 0));
    }
    while let Some((cell, s, d)) = q.pop_front() {
        for dir in 0..4 {
            if let Some(nb) = c.nbr(cell as usize, dir) {
                if s1[nb] == none {
                    s1[nb] = s;
                    d1[nb] = d + 1;
                    q.push_back((nb as u32, s, d + 1));
                } else if s1[nb] != s && s2[nb] == none {
                    s2[nb] = s;
                    d2[nb] = d + 1;
                    q.push_back((nb as u32, s, d + 1));
                }
            }
        }
    }
    for &t in &c.land_list {
        let t = t as usize;
        if s1[t] == none {
            // a pocket of land that no field reaches (cut off by a strait): poor ground of its landmass's first field
            if let Some(&k) = reg_kind.get(&c.reg[t]) {
                c.res_kind[t] = k;
                c.res_u[t] = 20;
            }
            continue;
        }
        let a = d1[t] as f32;
        let b = if s2[t] == none { a + 28.0 } else { d2[t] as f32 };
        let u = (1.0 - 2.0 * a / (a + b)).clamp(0.0, 1.0); // 1 at the centre, 0 where the next field starts
        c.res_kind[t] = seed_kind[s1[t] as usize];
        c.res_u[t] = (u * 255.0) as u8;
    }
}
