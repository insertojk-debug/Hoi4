use macroquad::prelude::*;

use crate::diplo::{appetite, pending_foes};
use crate::front::{add_troop, slot_nations, troops_of};
use crate::game::*;
use crate::world::*;

// bots: build factories on slots that are only theirs, train troops, and put them on a frontline
pub fn step(g: &mut Game) {
    let tick = g.roy.tick;
    for i in 1..g.roy.players.len() {
        if !g.roy.players[i].alive || (tick as usize + i) % 10 != 0 || !g.has_capital(i) {
            continue;
        }
        let (land, civ, mil, kind, aggr) = {
            let p = &g.roy.players[i];
            (p.land, p.civ, p.mil, p.kind, p.aggr)
        };
        let m = g.roy.owned[i].len();
        if m == 0 {
            continue;
        }
        // economy first: more civilian factories, plus a few military ones
        let want_civ = civ < 2 + land / 40 && civ <= mil * 3 + 1;
        let want_mil = mil < 1 + land / 100;
        let build = if want_civ { Some(0) } else if want_mil { Some(1) } else { None };
        if let Some(k) = build {
            if g.roy.players[i].stars >= BUILD_COST[k] {
                for _ in 0..6 {
                    let c = g.roy.owned[i][rand::gen_range(0, m)] as usize;
                    let s = g.cells.slot[c] as usize;
                    if !g.provs[s].sea && g.bld[s] == 0 && slot_nations(g, s) == vec![i as u16] && g.start_build(i, s, k).is_ok() {
                        break;
                    }
                }
            }
        }
        // then troops, sent to a frontline: the enemy at war first, otherwise any neighbour.
        // A declared war that has not begun yet makes a bot rush troops to that frontline.
        let foes = pending_foes(g, i);
        let preparing = !foes.is_empty();
        let mut enemies: Vec<usize> = g.roy.war_with[i].iter().map(|&e| e as usize).collect();
        enemies.extend(foes);
        enemies.retain(|&e| g.roy.nbrs[i].contains(&(e as u16)));
        let wants = !enemies.is_empty() || rand::gen_range(0.0f32, 1.0) < appetite(g) * 0.3;
        let cap = (4 + land / 12) * if preparing { 2 } else { 1 };
        for _ in 0..if preparing { 4 } else { 1 } {
            if wants
                && g.roy.players[i].mil_done > 0
                && troops_of(g, i) < cap
                && (preparing || rand::gen_range(0.0f32, 1.0) < aggr)
                && g.roy.players[i].stars >= STAR_COST[kind]
            {
                let target = if !enemies.is_empty() {
                    Some(enemies[rand::gen_range(0, enemies.len())])
                } else {
                    let n = &g.roy.nbrs[i];
                    if n.is_empty() { None } else { Some(n[rand::gen_range(0, n.len())] as usize) }
                };
                if let Some(e) = target {
                    g.roy.players[i].stars -= STAR_COST[kind];
                    add_troop(g, i, e, kind);
                }
            }
        }
    }
}
