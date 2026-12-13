use macroquad::prelude::*;
use std::collections::{HashMap, HashSet};

use crate::diplo::{at_war, pending_since};
use crate::game::*;
use crate::royale::{eliminate, PLAYERS};
use crate::world::*;

// ---- the border between two nations: a set of one side's tiles that touch the other ----
#[derive(Default)]
pub struct BSet {
    pub v: Vec<u32>,
    pos: HashMap<u32, u32>,
}

impl BSet {
    fn add(&mut self, c: u32) -> bool {
        if self.pos.contains_key(&c) {
            return false;
        }
        self.pos.insert(c, self.v.len() as u32);
        self.v.push(c);
        true
    }
    fn remove(&mut self, c: u32) -> bool {
        match self.pos.remove(&c) {
            Some(i) => {
                let i = i as usize;
                self.v.swap_remove(i);
                if i < self.v.len() {
                    let moved = self.v[i];
                    self.pos.insert(moved, i as u32);
                }
                true
            }
            None => false,
        }
    }
    pub fn pick(&self) -> Option<u32> {
        if self.v.is_empty() {
            None
        } else {
            Some(self.v[rand::gen_range(0, self.v.len())])
        }
    }
}

// ---- troops standing on one border (owner's side) ----
#[derive(Clone, Copy, Default)]
pub struct Front {
    pub cnt: [u16; 2],
    pub hp: [f32; 2],
    pub lent: Option<u16>, // "ghost": these troops are away defending the frontline against this nation
}

impl Front {
    pub fn power(&self) -> f32 {
        (0..2).map(|k| self.hp[k] * ATK[k]).sum()
    }
    pub fn defense(&self) -> f32 {
        (0..2).map(|k| self.hp[k] * DEF[k]).sum()
    }
    pub fn total(&self) -> u32 {
        self.cnt.iter().map(|&c| c as u32).sum()
    }
    // spread damage over the troops; those that run out of hit points die
    pub fn hit(&mut self, dmg: f32) {
        let tot: f32 = self.hp.iter().sum();
        if tot <= 0.0 {
            return;
        }
        for k in 0..2 {
            self.hp[k] = (self.hp[k] - dmg * self.hp[k] / tot).max(0.0);
            self.cnt[k] = if self.hp[k] < 0.5 { 0 } else { (self.hp[k] / HP[k]).ceil() as u16 };
            if self.cnt[k] == 0 {
                self.hp[k] = 0.0;
            }
        }
    }
}

fn nation(o: u16) -> Option<usize> {
    if (o as usize) < PLAYERS {
        Some(o as usize)
    } else {
        None
    }
}

fn bs_add(g: &mut Game, a: usize, b: usize, c: usize) {
    let e = g.roy.borders.entry((a as u16, b as u16)).or_default();
    let was_empty = e.v.is_empty();
    if e.add(c as u32) && was_empty {
        if !g.roy.nbrs[a].contains(&(b as u16)) {
            g.roy.nbrs[a].push(b as u16);
        }
        if !g.roy.nbrs[b].contains(&(a as u16)) {
            g.roy.nbrs[b].push(a as u16);
        }
    }
}

fn bs_remove(g: &mut Game, a: usize, b: usize, c: usize) {
    let mut gone = false;
    if let Some(e) = g.roy.borders.get_mut(&(a as u16, b as u16)) {
        if e.remove(c as u32) && e.v.is_empty() {
            gone = true;
        }
    }
    if gone {
        g.roy.borders.remove(&(a as u16, b as u16));
        let other = g.roy.borders.get(&(b as u16, a as u16)).map_or(true, |s| s.v.is_empty());
        if other {
            g.roy.borders.remove(&(b as u16, a as u16));
            g.roy.nbrs[a].retain(|&x| x as usize != b);
            g.roy.nbrs[b].retain(|&x| x as usize != a);
        }
    }
}

fn has_nbr(g: &Game, n: usize, who: u16) -> bool {
    (0..4).any(|d| g.cells.nbr(n, d).map_or(false, |m| g.cells.own[m] == who))
}

// ---- building slots: who is in them ----
pub fn slot_nations(g: &Game, s: usize) -> Vec<u16> {
    let mut v: Vec<u16> = Vec::new();
    for &c in &g.cells.slot_cells[s] {
        let o = g.cells.own[c as usize];
        if nation(o).is_some() && !v.contains(&o) {
            v.push(o);
        }
    }
    v
}

// the nation holding most of a slot's tiles (NEUTRAL if nobody)
pub fn slot_owner(g: &Game, s: usize) -> usize {
    let mut best = (NEUTRAL, 0usize);
    let mut counts: Vec<(u16, usize)> = Vec::new();
    for &c in &g.cells.slot_cells[s] {
        let o = g.cells.own[c as usize];
        if nation(o).is_none() {
            continue;
        }
        match counts.iter_mut().find(|x| x.0 == o) {
            Some(x) => x.1 += 1,
            None => counts.push((o, 1)),
        }
    }
    for (o, n) in counts {
        if n > best.1 {
            best = (o as usize, n);
        }
    }
    best.0
}

// change the owner of one small tile and keep every list, border and picture up to date
pub fn set_owner(g: &mut Game, c: usize, new: usize) {
    let old = g.cells.own[c];
    let new16 = new as u16;
    if old == new16 {
        return;
    }
    if let Some(o) = nation(old) {
        let i = g.roy.oslot[c] as usize;
        g.roy.owned[o].swap_remove(i);
        if i < g.roy.owned[o].len() {
            let moved = g.roy.owned[o][i] as usize;
            g.roy.oslot[moved] = i as u32;
        }
        g.roy.players[o].land -= 1;
    }
    if let Some(n) = nation(new16) {
        g.roy.oslot[c] = g.roy.owned[n].len() as u32;
        g.roy.owned[n].push(c as u32);
        g.roy.players[n].land += 1;
    }
    let ns: Vec<(usize, u16)> = (0..4).filter_map(|d| g.cells.nbr(c, d)).map(|n| (n, g.cells.own[n])).collect();
    if let Some(o) = nation(old) {
        for &(_, z) in &ns {
            if let Some(z) = nation(z) {
                if z != o {
                    bs_remove(g, o, z, c);
                }
            }
        }
    }
    g.cells.own[c] = new16;
    if let Some(o) = nation(old) {
        for &(n, z) in &ns {
            if let Some(z) = nation(z) {
                if z != o && !has_nbr(g, n, old) {
                    bs_remove(g, z, o, n);
                }
            }
        }
    }
    if let Some(nw) = nation(new16) {
        for &(n, z) in &ns {
            if let Some(z) = nation(z) {
                if z != nw {
                    bs_add(g, nw, z, c);
                    bs_add(g, z, nw, n);
                }
            }
        }
    }
    g.repaint_around(c);
    for &(n, _) in &ns {
        g.paint_cell(n);
    }
    // a building goes to whoever now holds most of its slot
    let s = g.cells.slot[c] as usize;
    if s < g.provs.len() && g.bld[s] != 0 {
        let m = slot_owner(g, s);
        let cur = g.bld_owner[s] as usize;
        if m < PLAYERS && m != cur {
            if g.bld[s] == 1 {
                crate::trade::factory_lost(g, s);
            }
            if cur < PLAYERS {
                match g.bld[s] {
                    1 => g.roy.players[cur].civ = g.roy.players[cur].civ.saturating_sub(1),
                    2 => g.roy.players[cur].mil = g.roy.players[cur].mil.saturating_sub(1),
                    _ => {}
                }
            }
            match g.bld[s] {
                1 => g.roy.players[m].civ += 1,
                2 => g.roy.players[m].mil += 1,
                _ => {}
            }
            g.bld_owner[s] = m as u16;
        }
    }
}

// a nation takes a tile from another
pub fn capture(g: &mut Game, c: usize, att: usize) {
    let old = g.cells.own[c];
    set_owner(g, c, att);
    if let Some(o) = nation(old) {
        if g.roy.players[o].land == 0 && g.roy.players[o].alive {
            eliminate(g, o);
        }
    }
}

// all the free land tiles of a building slot become the nation's
pub fn claim_slot(g: &mut Game, s: usize, who: usize) {
    for k in 0..g.cells.slot_cells[s].len() {
        let c = g.cells.slot_cells[s][k] as usize;
        if g.cells.own[c] == NONE16 && g.cells.land[c] != 0 {
            set_owner(g, c, who);
        }
    }
}

pub fn add_troop(g: &mut Game, owner: usize, enemy: usize, kind: usize) {
    let f = g.roy.fronts.entry((owner as u16, enemy as u16)).or_default();
    f.cnt[kind] += 1;
    f.hp[kind] += HP[kind];
}

pub fn troops_of(g: &Game, owner: usize) -> u32 {
    let on_fronts: u32 = g.roy.nbrs[owner]
        .iter()
        .map(|&e| g.roy.fronts.get(&(owner as u16, e)).map_or(0, |f| f.total()))
        .sum();
    on_fronts + g.roy.reserve[owner].total()
}

// add troops of one kind (with their total hit points) to a nation's frontline
fn give(g: &mut Game, o: usize, e: usize, kind: usize, n: u16, hp: f32) {
    let f = g.roy.fronts.entry((o as u16, e as u16)).or_default();
    f.cnt[kind] += n;
    f.hp[kind] += hp;
}

// An army that has no frontline to stand on (its war is over, or the border is gone) is never thrown away:
// it is divided evenly among all the nation's other frontlines, or waits in reserve until there is one.
pub fn redistribute(g: &mut Game, o: usize, army: Front, skip: Option<u16>) {
    if army.total() == 0 {
        return;
    }
    let mut targets: Vec<u16> = g.roy.nbrs[o].iter().copied().filter(|&e| Some(e) != skip).collect();
    if targets.is_empty() {
        let r = &mut g.roy.reserve[o];
        for k in 0..2 {
            r.cnt[k] += army.cnt[k];
            r.hp[k] += army.hp[k];
        }
        return;
    }
    targets.sort_by_key(|&e| g.roy.fronts.get(&(o as u16, e)).map_or(0, |f| f.total())); // the thinnest frontlines first
    let mut i = 0;
    for k in 0..2 {
        let n = army.cnt[k];
        if n == 0 {
            continue;
        }
        let unit = army.hp[k] / n as f32;
        for _ in 0..n {
            give(g, o, targets[i % targets.len()] as usize, k, 1, unit);
            i += 1;
        }
    }
    if o == 0 {
        g.say("Your army was divided among your frontlines");
    }
}

fn do_captures(g: &mut Game, att: usize, def: usize, rate: f32) {
    let mut n = rate.floor() as i32;
    if rand::gen_range(0.0f32, 1.0) < rate - rate.floor() {
        n += 1;
    }
    for _ in 0..n {
        let c = match g.roy.borders.get(&(def as u16, att as u16)).and_then(|b| b.pick()) {
            Some(c) => c as usize,
            None => break,
        };
        capture(g, c, att);
    }
}

// the fronts whose troops fight at o's frontline against e: its own troops there, plus ghosts lent from idle frontlines
fn side_keys(g: &Game, o: usize, e: usize) -> Vec<(u16, u16)> {
    let mut v = Vec::new();
    if g.roy.fronts.get(&(o as u16, e as u16)).map_or(false, |f| f.lent.is_none()) {
        v.push((o as u16, e as u16));
    }
    for &h in &g.roy.nbrs[o] {
        if g.roy.fronts.get(&(o as u16, h)).map_or(false, |f| f.lent == Some(e as u16)) {
            v.push((o as u16, h));
        }
    }
    v
}

fn side_sum(g: &Game, keys: &[(u16, u16)]) -> (f32, f32) {
    keys.iter().filter_map(|k| g.roy.fronts.get(k)).fold((0.0, 0.0), |a, f| (a.0 + f.power(), a.1 + f.defense()))
}

// damage is shared out among all the troops that fight at a frontline, the lent ones included
fn apply_damage(g: &mut Game, keys: &[(u16, u16)], dmg: f32) {
    let tot: f32 = keys.iter().filter_map(|k| g.roy.fronts.get(k)).map(|f| f.hp.iter().sum::<f32>()).sum();
    if tot <= 0.0 {
        return;
    }
    for k in keys {
        if let Some(fr) = g.roy.fronts.get_mut(k) {
            let h: f32 = fr.hp.iter().sum();
            fr.hit(dmg * h / tot);
        }
    }
}

// what a frontline shows: its troops (with the guests that defend there) and whether they are away
pub struct FrontView {
    pub cnt: [u32; 2],
    pub lent: Option<u16>,
    pub guests: u32,
}

pub fn view(g: &Game, o: usize, e: usize) -> FrontView {
    let own = g.roy.fronts.get(&(o as u16, e as u16)).copied().unwrap_or_default();
    let mut v = FrontView { cnt: [own.cnt[0] as u32, own.cnt[1] as u32], lent: own.lent, guests: 0 };
    for &h in &g.roy.nbrs[o] {
        if let Some(f) = g.roy.fronts.get(&(o as u16, h)) {
            if f.lent == Some(e as u16) {
                for k in 0..2 {
                    v.cnt[k] += f.cnt[k] as u32;
                }
                v.guests += f.total();
            }
        }
    }
    v
}

// Troops on a frontline that is not at war are idle: when their nation is attacked on another frontline they
// go there to defend (they show as ghosts at home). When war is declared on their own frontline they come back.
pub fn reassign(g: &mut Game, o: usize) {
    let nb = g.roy.nbrs[o].clone();
    let mut worst: Option<(f32, u16)> = None; // the frontline under the heaviest attack
    for &e in &nb {
        if at_war(g, o, e as usize) {
            let ep = g.roy.fronts.get(&(e, o as u16)).map_or(0.0, |f| f.power());
            if ep > 0.0 {
                let own = side_sum(g, &side_keys(g, o, e as usize)).0;
                if worst.map_or(true, |w| ep - own > w.0) {
                    worst = Some((ep - own, e));
                }
            }
        }
    }
    for &h in &nb {
        let active = at_war(g, o, h as usize) || pending_since(g, o, h as usize).is_some();
        if let Some(f) = g.roy.fronts.get_mut(&(o as u16, h)) {
            f.lent = if !active && f.total() > 0 { worst.map(|w| w.1) } else { None };
        }
    }
}

// one tick of the frontlines: nations at war push each other back along their borders
pub fn step(g: &mut Game) {
    if g.roy.tick % 5 == 0 {
        for o in 0..PLAYERS {
            if g.roy.players[o].alive {
                if g.roy.reserve[o].total() > 0 && !g.roy.nbrs[o].is_empty() {
                    let army = std::mem::take(&mut g.roy.reserve[o]); // a frontline exists again: the reserve goes there
                    redistribute(g, o, army, None);
                }
                reassign(g, o);
            }
        }
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for a in 0..PLAYERS {
        if !g.roy.players[a].alive {
            continue;
        }
        for &b in &g.roy.war_with[a] {
            if a < b as usize {
                pairs.push((a, b as usize));
            }
        }
    }
    for (a, b) in pairs {
        if !g.roy.players[a].alive || !g.roy.players[b].alive || !at_war(g, a, b) {
            continue;
        }
        let (ka, kb) = (side_keys(g, a, b), side_keys(g, b, a));
        let ((pa, da), (pb, db)) = (side_sum(g, &ka), side_sum(g, &kb));
        // the side with troops pushes forward; defenders slow it down
        let cap_a = ((pa - 0.5 * db) * 0.008).clamp(0.0, 3.0);
        let cap_b = ((pb - 0.5 * da) * 0.008).clamp(0.0, 3.0);
        if cap_a > 0.0 {
            do_captures(g, a, b, cap_a);
        }
        if cap_b > 0.0 {
            do_captures(g, b, a, cap_b);
        }
        // both sides bleed
        let (ha, hb) = (pa * 0.012 * rand::gen_range(0.7f32, 1.3), pb * 0.012 * rand::gen_range(0.7f32, 1.3));
        if ha > 0.0 {
            apply_damage(g, &kb, ha);
        }
        if hb > 0.0 {
            apply_damage(g, &ka, hb);
        }
    }
    // troops whose border has disappeared are divided among the other frontlines
    if g.roy.tick % 20 == 0 {
        let stranded: Vec<(u16, u16)> = g
            .roy
            .fronts
            .iter()
            .filter(|(&(a, b), f)| f.total() > 0 && !g.roy.borders.contains_key(&(a, b)))
            .map(|(&k, _)| k)
            .collect();
        for (a, b) in stranded {
            if let Some(army) = g.roy.fronts.remove(&(a, b)) {
                redistribute(g, a as usize, army, Some(b));
            }
        }
    }
}

// your frontline: your border tiles and the two rows behind them (three tiles thick)
pub fn compute_band(g: &mut Game) {
    let mut seen: HashSet<u32> = HashSet::new();
    let mut out: Vec<(u32, u16)> = Vec::new();
    for &b in &g.roy.nbrs[0] {
        let mut layer: Vec<u32> = match g.roy.borders.get(&(0, b)) {
            Some(s) => s.v.clone(),
            None => continue,
        };
        for depth in 0..3 {
            let mut next: Vec<u32> = Vec::new();
            for &c in &layer {
                if !seen.insert(c) {
                    continue;
                }
                out.push((c, b));
                if depth < 2 {
                    for d in 0..4 {
                        if let Some(n) = g.cells.nbr(c as usize, d) {
                            if g.cells.own[n] == 0 && !seen.contains(&(n as u32)) {
                                next.push(n as u32);
                            }
                        }
                    }
                }
            }
            layer = next;
        }
    }
    g.band = out;
}
