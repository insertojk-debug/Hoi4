use macroquad::prelude::*;
use std::collections::HashMap;

use crate::diplo::hostile;
use crate::game::*;
use crate::world::*;

pub fn occupancy(g: &Game) -> HashMap<usize, Vec<usize>> {
    let mut m: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, a) in g.armies.iter().enumerate() {
        m.entry(a.prov).or_default().push(i);
    }
    m
}

// one tick for every ship: sailing and fighting enemy ships in the same water slot
pub fn step(g: &mut Game) {
    if g.armies.is_empty() {
        return;
    }
    let mut cnt: HashMap<(usize, usize), usize> = HashMap::new();
    for a in &g.armies {
        *cnt.entry((a.owner, a.prov)).or_insert(0) += 1;
    }
    for i in 0..g.armies.len() {
        let (pv, o) = (g.armies[i].prov, g.armies[i].owner);
        let nx = match g.armies[i].path.front() {
            Some(&n) => n,
            None => continue,
        };
        g.armies[i].prog += 0.15 * SPD[g.armies[i].kind];
        if g.armies[i].prog >= 0.999 {
            if *cnt.get(&(o, nx)).unwrap_or(&0) >= MAX_STACK {
                g.armies[i].prog = 0.999; // the next water slot is full: wait for room
                continue;
            }
            g.armies[i].prog = 0.0;
            g.armies[i].path.pop_front();
            g.armies[i].prov = nx;
            *cnt.entry((o, pv)).or_insert(1) -= 1;
            *cnt.entry((o, nx)).or_insert(0) += 1;
        }
    }
    let occ = occupancy(g);
    let mut dmg = vec![0f32; g.armies.len()];
    for v in occ.values() {
        if v.len() < 2 {
            continue;
        }
        for &i in v {
            for &j in v {
                if hostile(g, g.armies[i].owner, g.armies[j].owner) {
                    let d = g.armies[i].size * 0.15 * ATK[g.armies[i].kind] * rand::gen_range(0.7f32, 1.3f32) / DEF[g.armies[j].kind];
                    dmg[j] += d;
                }
            }
        }
    }
    for i in 0..g.armies.len() {
        g.armies[i].size -= dmg[i];
    }
    g.armies.retain(|a| a.size >= 1.0);
    if let Some(id) = g.sel_army {
        if !g.armies.iter().any(|a| a.id == id) {
            g.sel_army = None;
        }
    }
}
