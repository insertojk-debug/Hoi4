use macroquad::prelude::*;
use std::collections::{HashMap, VecDeque};

use crate::game::*;
use crate::world::*;

pub const RES_NAMES: [&str; 3] = ["Raw", "Iron", "Gas"];
// three shades for each resource, Low / Medium / High: orange (Raw), blue (Iron), dark grey (Gas)
pub const LEVEL_NAMES: [&str; 3] = ["Low", "Medium", "High"];
const SHADES: [[[f32; 3]; 3]; 3] = [
    [[1.0, 0.86, 0.62], [0.98, 0.62, 0.25], [0.88, 0.38, 0.0]],   // Raw
    [[0.72, 0.83, 1.0], [0.38, 0.60, 0.97], [0.05, 0.24, 0.85]],  // Iron
    [[0.80, 0.80, 0.82], [0.52, 0.52, 0.55], [0.13, 0.13, 0.15]], // Gas
];
const TILES_PER_SEED: usize = 600; // roughly how much land one resource field covers: many small fields per continent

// level: 0 low, 1 medium, 2 high
pub fn res_color(kind: u8, level: u8) -> Color {
    let s = SHADES[(kind as usize).min(2)][(level as usize).min(2)];
    Color::new(s[0], s[1], s[2], 1.0)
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
        let mut n = (area / TILES_PER_SEED).clamp(1, 150);
        if area >= 700 {
            n = n.max(3); // a real landmass has all three resources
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
        // pick each field's resource so that neighbouring fields differ: the first three are one of each,
        // then every new field takes the resource its nearest fields have least of
        let xy = |t: u32| ((t as usize % SW) as f32, (t as usize / SW) as f32);
        let mut kinds: Vec<u8> = Vec::new();
        let mut first = [0u8, 1, 2];
        for i in (1..3).rev() {
            first.swap(i, rand::gen_range(0, i + 1));
        }
        for i in 0..n {
            if i < 3 && n >= 3 {
                kinds.push(first[i]);
                continue;
            }
            let (px, py) = xy(chosen[i]);
            let mut near: Vec<(f32, u8)> = (0..i)
                .map(|j| {
                    let (qx, qy) = xy(chosen[j]);
                    ((px - qx) * (px - qx) + (py - qy) * (py - qy), kinds[j])
                })
                .collect();
            near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut count = [0u32; 3];
            for &(_, k) in near.iter().take(4) {
                count[k as usize] += 1;
            }
            let m = *count.iter().min().unwrap();
            let opts: Vec<u8> = (0..3u8).filter(|&k| count[k as usize] == m).collect();
            kinds.push(opts[rand::gen_range(0, opts.len())]);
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
                c.res_u[t] = 0;
            }
            continue;
        }
        let a = d1[t] as f32;
        let b = if s2[t] == none { a + 28.0 } else { d2[t] as f32 };
        let u = (1.0 - 2.0 * a / (a + b)).clamp(0.0, 1.0); // 1 at the centre, 0 where the next field starts
        c.res_kind[t] = seed_kind[s1[t] as usize];
        c.res_u[t] = if u >= 0.6 { 2 } else if u >= 0.3 { 1 } else { 0 }; // high near the centre, then medium, then low
    }
}

// the resource of a building slot: the kind with the most ground in it, and how rich that ground is
pub fn slot_summary(c: &Cells, nslots: usize) -> Vec<(u8, u8)> {
    let mut sum = vec![[0u32; 3]; nslots];
    let mut cnt = vec![[0u32; 3]; nslots];
    for &t in &c.land_list {
        let t = t as usize;
        let k = c.res_kind[t];
        if k < 3 {
            let s = c.slot[t] as usize;
            sum[s][k as usize] += c.res_u[t] as u32 + 1;
            cnt[s][k as usize] += 1;
        }
    }
    (0..nslots)
        .map(|s| {
            let mut best = 0;
            for k in 1..3 {
                if sum[s][k] > sum[s][best] {
                    best = k;
                }
            }
            if sum[s][best] == 0 {
                (255, 0)
            } else {
                let avg = (sum[s][best] - cnt[s][best]) as f32 / cnt[s][best] as f32;
                (best as u8, if avg >= 1.5 { 2 } else if avg >= 0.5 { 1 } else { 0 })
            }
        })
        .collect()
}
