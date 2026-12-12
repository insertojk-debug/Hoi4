use macroquad::prelude::*;
use std::collections::{HashMap, VecDeque};

use crate::game::*;
use crate::royale::PLAYERS;
use crate::world::*;

pub const PRODUCTS: [&str; 3] = ["Food", "Steel", "Fuel"]; // what Raw, Iron and Gas are converted into
pub const PRODUCT_LETTERS: [&str; 3] = ["Fd", "St", "Fu"];
pub const CONVERT_TICKS: [f32; 3] = [30.0, 20.0, 12.0]; // conversion time on low / medium / high ground
pub const RAIL_TICKS_PER_TILE: f32 = 5.0; // building a railway takes this long for each tile of track
pub const TRAIN_SPEED: f32 = 0.15; // tiles per tick
pub const TRADE_STARS: f32 = 1.0; // stars a finished trade pays
const LINKS: usize = 2; // a new factory builds railways to this many other factories
const MAX_BFS: usize = 6000;

pub struct Rail {
    pub a: u16, // the two factory slots it joins
    pub b: u16,
    pub owner: u16,
    pub path: Vec<u32>, // the tiles of the track, from a to b
    pub built: f32,
    pub need: f32,
}

impl Rail {
    pub fn done(&self) -> bool {
        self.built >= self.need
    }
}

pub struct Train {
    pub rail: u32,
    pub fwd: bool, // going from a to b
    pub pos: f32,  // tiles travelled
    pub kind: u8,  // 0 Food, 1 Steel, 2 Fuel
    pub owner: u16,
}

pub struct Trade {
    pub rails: HashMap<u32, Rail>,
    next: u32,
    pub adj: Vec<Vec<u32>>, // per slot: the railways that end there
    pub trains: Vec<Train>,
    pub ready: Vec<bool>, // per slot: a finished civilian factory that is running
    pub conv: Vec<f32>,   // per slot: conversion progress
    pub slot_res: Vec<(u8, u8)>, // per slot: the resource of its ground and how rich it is
    stamp: Vec<u32>,
    prev: Vec<u32>,
    gen: u32,
    pub trades: u32, // trades finished so far
}

impl Trade {
    pub fn new(slot_res: Vec<(u8, u8)>) -> Trade {
        let n = slot_res.len();
        Trade {
            rails: HashMap::new(),
            next: 1,
            adj: vec![vec![]; n],
            trains: vec![],
            ready: vec![false; n],
            conv: vec![0.0; n],
            slot_res,
            stamp: vec![0; SW * SH],
            prev: vec![0; SW * SH],
            gen: 0,
            trades: 0,
        }
    }

    pub fn reset(&mut self) {
        self.rails.clear();
        self.trains.clear();
        for a in self.adj.iter_mut() {
            a.clear();
        }
        for r in self.ready.iter_mut() {
            *r = false;
        }
        for c in self.conv.iter_mut() {
            *c = 0.0;
        }
        self.trades = 0;
    }
}

// the shortest track between two factory slots through land that belongs to one nation
fn find_path(cells: &Cells, tr: &mut Trade, s: usize, t: usize, o: u16) -> Option<Vec<u32>> {
    tr.gen += 1;
    let gen = tr.gen;
    let mut q: VecDeque<u32> = VecDeque::new();
    for &c in &cells.slot_cells[s] {
        if cells.own[c as usize] == o && cells.land[c as usize] != 0 {
            tr.stamp[c as usize] = gen;
            tr.prev[c as usize] = u32::MAX;
            q.push_back(c);
        }
    }
    let mut seen = 0;
    while let Some(c) = q.pop_front() {
        seen += 1;
        if seen > MAX_BFS {
            return None;
        }
        for d in 0..4 {
            if let Some(n) = cells.nbr(c as usize, d) {
                if tr.stamp[n] != gen && cells.own[n] == o {
                    tr.stamp[n] = gen;
                    tr.prev[n] = c;
                    if cells.slot[n] as usize == t {
                        let mut path = vec![n as u32];
                        let mut cur = c;
                        loop {
                            path.push(cur);
                            let p = tr.prev[cur as usize];
                            if p == u32::MAX {
                                break;
                            }
                            cur = p;
                        }
                        path.reverse();
                        return Some(path);
                    }
                    q.push_back(n as u32);
                }
            }
        }
    }
    None
}

// a factory that has just started running builds railways to the nearest other factories of its nation
fn plan_rails(g: &mut Game, s: usize) {
    let o = g.bld_owner[s];
    let ps = g.provs[s].pos;
    let mut cands: Vec<(f32, usize)> = Vec::new();
    for &t in &g.bslots {
        let t = t as usize;
        if t == s || g.bld[t] != 1 || !g.trade.ready[t] || g.bld_owner[t] != o {
            continue;
        }
        let linked = g.trade.adj[s].iter().any(|id| g.trade.rails.get(id).map_or(false, |r| r.a as usize == t || r.b as usize == t));
        if !linked {
            cands.push((g.provs[t].pos.distance_squared(ps), t));
        }
    }
    cands.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let have = g.trade.adj[s].len();
    let mut made = 0;
    for &(_, t) in cands.iter().take(6) {
        if have + made >= LINKS {
            break;
        }
        let path = {
            let cells = &g.cells;
            let tr = &mut g.trade;
            find_path(cells, tr, s, t, o)
        };
        if let Some(path) = path {
            let need = path.len() as f32 * RAIL_TICKS_PER_TILE;
            let id = g.trade.next;
            g.trade.next += 1;
            g.trade.rails.insert(id, Rail { a: s as u16, b: t as u16, owner: o, path, built: 0.0, need });
            g.trade.adj[s].push(id);
            g.trade.adj[t].push(id);
            made += 1;
        }
    }
}

// a factory changed hands: its railways are gone and it starts again for its new owner
pub fn factory_lost(g: &mut Game, s: usize) {
    let ids: Vec<u32> = g.trade.adj[s].clone();
    for id in ids {
        if let Some(r) = g.trade.rails.remove(&id) {
            let other = if r.a as usize == s { r.b } else { r.a } as usize;
            g.trade.adj[other].retain(|&x| x != id);
        }
    }
    g.trade.adj[s].clear();
    g.trade.ready[s] = false;
    g.trade.conv[s] = 0.0;
}

// send the converted goods along a finished railway to another running factory of the same nation
fn try_ship(g: &mut Game, s: usize) -> bool {
    let o = g.bld_owner[s];
    let kind = g.trade.slot_res[s].0;
    if kind > 2 {
        return false;
    }
    let mut opts: Vec<(u32, bool)> = Vec::new();
    for id in &g.trade.adj[s] {
        if let Some(r) = g.trade.rails.get(id) {
            if !r.done() {
                continue;
            }
            let (other, fwd) = if r.a as usize == s { (r.b as usize, true) } else { (r.a as usize, false) };
            if g.trade.ready[other] && g.bld[other] == 1 && g.bld_owner[other] == o {
                opts.push((*id, fwd));
            }
        }
    }
    if opts.is_empty() {
        return false;
    }
    let (id, fwd) = opts[rand::gen_range(0, opts.len())];
    g.trade.trains.push(Train { rail: id, fwd, pos: 0.0, kind, owner: o });
    true
}

pub fn step(g: &mut Game) {
    let t = g.roy.tick;
    for k in 0..g.bslots.len() {
        let s = g.bslots[k] as usize;
        if g.bld[s] != 1 || g.bld_done[s] > t {
            continue;
        }
        let o = g.bld_owner[s] as usize;
        if o >= PLAYERS || !g.roy.players[o].alive {
            continue;
        }
        if !g.trade.ready[s] {
            g.trade.ready[s] = true;
            g.trade.conv[s] = 0.0;
            plan_rails(g, s);
            continue;
        }
        if g.trade.adj[s].is_empty() && (t as usize + s) % 100 == 0 {
            plan_rails(g, s); // not connected yet: look again now and then
        }
        let (kind, lvl) = g.trade.slot_res[s];
        if kind > 2 {
            continue;
        }
        let need = CONVERT_TICKS[lvl as usize];
        if g.trade.conv[s] < need {
            g.trade.conv[s] += 1.0;
        }
        if g.trade.conv[s] >= need && try_ship(g, s) {
            g.trade.conv[s] = 0.0;
        }
    }
    for r in g.trade.rails.values_mut() {
        if r.built < r.need {
            r.built += 1.0;
        }
    }
    // trains run; one that arrives is a finished trade and pays a star
    let mut arrived: Vec<(u16, u8)> = Vec::new();
    {
        let rails = &g.trade.rails;
        g.trade.trains.retain_mut(|tr| match rails.get(&tr.rail) {
            None => false,
            Some(r) => {
                tr.pos += TRAIN_SPEED;
                if tr.pos >= (r.path.len().max(2) - 1) as f32 {
                    arrived.push((tr.owner, tr.kind));
                    false
                } else {
                    true
                }
            }
        });
    }
    for (o, kind) in arrived {
        let p = &mut g.roy.players[o as usize];
        p.stars += TRADE_STARS;
        p.earned += TRADE_STARS;
        match kind {
            0 => p.food += 1,
            1 => p.steel += 1,
            _ => p.fuel += 1,
        }
        g.trade.trades += 1;
    }
}
