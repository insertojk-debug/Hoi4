use macroquad::prelude::*;

use crate::game::*;
use crate::world::SPEEDS;
use crate::royale::PLAYERS;

const WAR_START: u32 = 2200; // bots declare no wars before this tick
const PLAYER_GRACE: u32 = 4000; // ...and none against you before this one
pub const WAR_DELAY: u32 = 200; // a declared war begins after this many ticks: 20 seconds at the starting speed (x2)

pub fn at_war(g: &Game, a: usize, b: usize) -> bool {
    a != b && a < PLAYERS && b < PLAYERS && g.roy.war_with[a].contains(&(b as u16))
}

pub fn allied(g: &Game, a: usize, b: usize) -> bool {
    a != b && a < PLAYERS && b < PLAYERS && g.roy.ally_with[a].contains(&(b as u16))
}

// soldiers only fight, and only capture land, when their players are at war
pub fn hostile(g: &Game, a: usize, b: usize) -> bool {
    at_war(g, a, b)
}

fn add(v: &mut Vec<u16>, x: usize) {
    if !v.contains(&(x as u16)) {
        v.push(x as u16);
    }
}

fn del(v: &mut Vec<u16>, x: usize) {
    v.retain(|&y| y as usize != x);
}

// how much the bots want war: high while many are alive, low as their numbers shrink
pub fn appetite(g: &Game) -> f32 {
    ((g.roy.alive as f32 - 40.0) / 460.0).clamp(0.05, 1.0)
}

// seconds (at the current game speed) until a war declared at tick t0 begins
pub fn secs_left(g: &Game, t0: u32) -> u32 {
    let left = (t0 + WAR_DELAY).saturating_sub(g.roy.tick);
    (left as f32 * 0.2 / SPEEDS[g.speed_i]).ceil() as u32
}

// a war that has been declared but has not begun yet: when it was declared, if there is one
pub fn pending_since(g: &Game, a: usize, b: usize) -> Option<u32> {
    g.roy.pending.iter().find(|p| (p.0 as usize == a && p.1 as usize == b) || (p.0 as usize == b && p.1 as usize == a)).map(|p| p.2)
}

// the nations that are about to go to war with i (either side of a declaration)
pub fn pending_foes(g: &Game, i: usize) -> Vec<usize> {
    g.roy
        .pending
        .iter()
        .filter_map(|p| if p.0 as usize == i { Some(p.1 as usize) } else if p.1 as usize == i { Some(p.0 as usize) } else { None })
        .collect()
}

// declaring war does not start it: both sides get 20 seconds to prepare first
pub fn declare_war(g: &mut Game, a: usize, b: usize) {
    if at_war(g, a, b) || pending_since(g, a, b).is_some() {
        return;
    }
    del(&mut g.roy.ally_with[a], b); // attacking an ally breaks the alliance at once
    del(&mut g.roy.ally_with[b], a);
    let t = g.roy.tick;
    g.roy.pending.push((a as u16, b as u16, t));
    crate::front::reassign(g, a); // troops lent to other frontlines come back to this one
    crate::front::reassign(g, b);
    let secs = secs_left(g, t);
    if b == 0 {
        g.say(&format!("Bot {} declared war on you! It begins in {}s - prepare!", a, secs));
    } else if a == 0 {
        g.say(&format!("War declared on Bot {} - it begins in {}s", b, secs));
    }
}

fn start_war(g: &mut Game, a: usize, b: usize) {
    add(&mut g.roy.war_with[a], b);
    add(&mut g.roy.war_with[b], a);
    if a == 0 || b == 0 {
        let other = if a == 0 { b } else { a };
        g.say(&format!("The war with Bot {} has begun!", other));
    }
}

// every tick: declared wars whose time is up now begin
pub fn step_pending(g: &mut Game) {
    if g.roy.pending.is_empty() {
        return;
    }
    let t = g.roy.tick;
    let due: Vec<(u16, u16, u32)> = g.roy.pending.iter().copied().filter(|p| t >= p.2 + WAR_DELAY).collect();
    g.roy.pending.retain(|p| t < p.2 + WAR_DELAY);
    for (a, b, _) in due {
        let (a, b) = (a as usize, b as usize);
        if g.roy.players[a].alive && g.roy.players[b].alive && !at_war(g, a, b) {
            start_war(g, a, b);
        }
    }
}

pub fn make_peace(g: &mut Game, a: usize, b: usize) {
    del(&mut g.roy.war_with[a], b);
    del(&mut g.roy.war_with[b], a);
    crate::front::reassign(g, a);
    crate::front::reassign(g, b);
}

pub fn break_alliance(g: &mut Game, a: usize, b: usize) {
    del(&mut g.roy.ally_with[a], b);
    del(&mut g.roy.ally_with[b], a);
}

// asking for an alliance: the other side decides
pub fn propose_alliance(g: &mut Game, from: usize, to: usize) -> bool {
    if at_war(g, from, to) || allied(g, from, to) || pending_since(g, from, to).is_some() {
        return false;
    }
    let mut p = 0.25 + 0.6 * (1.0 - appetite(g));
    if g.roy.war_with[from].iter().any(|e| g.roy.war_with[to].contains(e)) {
        p += 0.3; // a common enemy makes friends
    }
    let ok = rand::gen_range(0.0f32, 1.0) < p.min(0.95);
    if ok {
        add(&mut g.roy.ally_with[from], to);
        add(&mut g.roy.ally_with[to], from);
    }
    ok
}

// asking to end a war: more likely when the world is calm or when the other side is the smaller one
pub fn propose_peace(g: &mut Game, from: usize, to: usize) -> bool {
    if !at_war(g, from, to) {
        return false;
    }
    let mut p = 0.15 + 0.65 * (1.0 - appetite(g));
    if g.roy.players[to].land < g.roy.players[from].land {
        p += 0.2;
    }
    let ok = rand::gen_range(0.0f32, 1.0) < p.min(0.95);
    if ok {
        make_peace(g, from, to);
    }
    ok
}

// a player has been eliminated: drop all their wars and alliances
pub fn clear(g: &mut Game, d: usize) {
    for e in g.roy.war_with[d].clone() {
        del(&mut g.roy.war_with[e as usize], d);
    }
    for e in g.roy.ally_with[d].clone() {
        del(&mut g.roy.ally_with[e as usize], d);
    }
    g.roy.war_with[d].clear();
    g.roy.ally_with[d].clear();
    g.roy.pending.retain(|p| p.0 as usize != d && p.1 as usize != d);
}

// a random nation sharing a border with i
fn neighbour_owner(g: &Game, i: usize) -> Option<usize> {
    let n = &g.roy.nbrs[i];
    if n.is_empty() {
        None
    } else {
        Some(n[rand::gen_range(0, n.len())] as usize)
    }
}

// the bots' diplomacy: eager for war while many are alive, then more and more peaceful
pub fn ai_step(g: &mut Game) {
    let tick = g.roy.tick;
    if tick < WAR_START {
        return;
    }
    let w = appetite(g);
    for i in 1..PLAYERS {
        if !g.roy.players[i].alive || (tick as usize + i * 3) % 20 != 0 {
            continue;
        }
        let aggr = g.roy.players[i].aggr;
        let wars = g.roy.war_with[i].len();
        // A bot with many frontlines is surrounded: it thinks of defence. It rarely starts a fight, and is keener on peace and friends.
        let frontlines = g.roy.nbrs[i].len();
        let calm = ((frontlines as f32 - 1.0) / 4.0).clamp(0.0, 1.0); // 0 with one frontline, 1 with five or more
        // end a war
        if wars > 0 && rand::gen_range(0.0f32, 1.0) < (1.0 - w) * 0.2 * (1.0 + 2.0 * calm) {
            let e = g.roy.war_with[i][rand::gen_range(0, wars)] as usize;
            if propose_peace(g, i, e) && e == 0 {
                g.say(&format!("Bot {} made peace with you", i));
            }
        }
        // make a friend (bots do not ask the player)
        if rand::gen_range(0.0f32, 1.0) < (1.0 - w) * 0.1 * (1.0 + 3.0 * calm) {
            if let Some(n) = neighbour_owner(g, i) {
                if n != 0 && !at_war(g, i, n) {
                    propose_alliance(g, i, n);
                }
            }
        }
        // pick a fight with a neighbour
        let max_wars = if frontlines >= 3 { 1 } else if aggr > 0.7 { 3 } else { 2 };
        let declared = g.roy.pending.iter().filter(|p| p.0 as usize == i).count();
        if g.roy.war_with[i].len() + declared < max_wars && rand::gen_range(0.0f32, 1.0) < w * (0.3 + aggr) * 0.35 * (1.0 - calm) {
            if let Some(n) = neighbour_owner(g, i) {
                // give a human player a few minutes before bots turn on them
                let grace = n == 0 && tick < PLAYER_GRACE;
                if !at_war(g, i, n) && !allied(g, i, n) && !grace {
                    declare_war(g, i, n);
                }
            }
        }
    }
}
