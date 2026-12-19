use macroquad::prelude::*;

use crate::diplo::{appetite, at_war, pending_foes, pending_since};
use crate::front::{add_troop, slot_nations, troops_of};
use crate::game::*;
use crate::world::*;

// How many industries and military factories a bot wants at its size: lots of industries,
// and at least 2 military factories (3 for the warlike ones), more as it grows.
fn goals(land: u32, aggr: f32) -> (u32, u32) {
    let civ = (4 + land / 12).min(60);
    let mil = ((if aggr > 0.6 { 3 } else { 2 }) + land / 150).min(8);
    (civ, mil)
}

// What a bot builds next: two industries, one military factory, then more industries,
// then military factories up to its goal, then industries up to their goal.
fn next_build(civ: u32, mil: u32, civ_goal: u32, mil_goal: u32) -> Option<usize> {
    if civ < 2 {
        Some(0)
    } else if mil < 1 {
        Some(1)
    } else if civ < 4 {
        Some(0)
    } else if mil < mil_goal {
        Some(1)
    } else if civ < civ_goal {
        Some(0)
    } else {
        None
    }
}

// How badly a frontline needs troops: the enemy troops facing us there (counted double in a war) minus our defence.
fn need(g: &Game, i: usize, e: usize) -> f32 {
    let theirs = g.roy.fronts.get(&(e as u16, i as u16)).map_or(0.0, |f| f.power());
    let mine = g.roy.fronts.get(&(i as u16, e as u16)).map_or(0.0, |f| f.defense());
    let war = at_war(g, i, e) || pending_since(g, i, e).is_some();
    theirs * if war { 2.0 } else { 1.0 } - mine + if war { 5.0 } else { 0.0 } + rand::gen_range(0.0f32, 0.01)
}

// economy: up to two builds each time, as many as the stars allow
fn build_step(g: &mut Game, i: usize, land: u32, aggr: f32, reserve: f32) {
    let m = g.roy.owned[i].len();
    let (civ_goal, mil_goal) = goals(land, aggr);
    for _ in 0..2 {
        let (civ, mil) = (g.roy.players[i].civ, g.roy.players[i].mil);
        let k = match next_build(civ, mil, civ_goal, mil_goal) {
            Some(k) => k,
            None => return,
        };
        if g.roy.players[i].stars < BUILD_COST[k] + reserve {
            return; // save up for it (and for the troop being saved for) rather than building something else
        }
        let mut built = false;
        for _ in 0..8 {
            let c = g.roy.owned[i][rand::gen_range(0, m)] as usize;
            let s = g.cells.slot[c] as usize;
            if !g.provs[s].sea && g.bld[s] == 0 && slot_nations(g, s) == vec![i as u16] && g.start_build(i, s, k).is_ok() {
                built = true;
                break;
            }
        }
        if !built {
            return;
        }
    }
}

// troops, sent to the frontline that needs them most
fn train_step(g: &mut Game, i: usize, land: u32, kind: usize, aggr: f32, enemies: &[usize], preparing: bool) {
    let fronts = g.roy.nbrs[i].len();
    let surrounded = fronts >= 3;
    let wants = !enemies.is_empty() || surrounded || rand::gen_range(0.0f32, 1.0) < appetite(g) * 0.3;
    // more frontlines need more troops
    let cap = ((4 + land / 12) as f32 * (1.0 + 0.3 * fronts.saturating_sub(1) as f32) * if preparing { 2.0 } else { 1.0 }) as u32;
    for _ in 0..if preparing { 4 } else if surrounded { 2 } else { 1 } {
        if wants
            && g.roy.players[i].mil_done > 0
            && troops_of(g, i) < cap
            && (preparing || surrounded || rand::gen_range(0.0f32, 1.0) < aggr)
            && g.roy.players[i].stars >= STAR_COST[kind]
        {
            let target = g.roy.nbrs[i].clone().into_iter().map(|e| e as usize).max_by(|&a, &b| need(g, i, a).partial_cmp(&need(g, i, b)).unwrap_or(std::cmp::Ordering::Equal));
            if let Some(e) = target {
                g.roy.players[i].stars -= STAR_COST[kind];
                add_troop(g, i, e, kind);
            }
        }
    }
}

// bots: build industries and military factories on slots that are only theirs, train troops, and put them where
// they are needed most. A bot with many frontlines is "surrounded": it keeps a garrison on every one of them,
// and trains those troops before it spends stars on more buildings.
pub fn step(g: &mut Game) {
    let tick = g.roy.tick;
    for i in 1..g.roy.players.len() {
        if !g.roy.players[i].alive || (tick as usize + i) % 10 != 0 || !g.has_capital(i) {
            continue;
        }
        let (land, kind, aggr, civ, mil) = {
            let p = &g.roy.players[i];
            (p.land, p.kind, p.aggr, p.civ, p.mil)
        };
        if g.roy.owned[i].is_empty() {
            continue;
        }
        // a declared war that has not begun yet makes a bot rush troops to that frontline
        let foes = pending_foes(g, i);
        let preparing = !foes.is_empty();
        let mut enemies: Vec<usize> = g.roy.war_with[i].iter().map(|&e| e as usize).collect();
        enemies.extend(foes);
        enemies.retain(|&e| g.roy.nbrs[i].contains(&(e as u16)));
        // one troop for every frontline, three for each frontline at war
        let fronts = g.roy.nbrs[i].len();
        let garrison_goal = (fronts + 2 * enemies.len()) as u32;
        // only once the economic base is built (its industries and its 2-3 military factories): the economy comes first
        let (civ_goal, mil_goal) = goals(land, aggr);
        let base_done = civ >= civ_goal.min(8) && mil >= mil_goal;
        let defend_first = base_done && (fronts >= 3 || !enemies.is_empty()) && troops_of(g, i) < garrison_goal;
        if defend_first {
            // the garrison comes first: build only what the stars allow on top of the next troop
            train_step(g, i, land, kind, aggr, &enemies, preparing);
            build_step(g, i, land, aggr, STAR_COST[kind]);
        } else {
            build_step(g, i, land, aggr, 0.0);
            train_step(g, i, land, kind, aggr, &enemies, preparing);
        }
    }
}
