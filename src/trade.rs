use macroquad::prelude::*;
use std::collections::{HashMap, VecDeque};

use crate::game::*;
use crate::resources::{LEVEL_NAMES, RES_NAMES};
use crate::royale::PLAYERS;
use crate::world::*;

pub const PRODUCTS: [&str; 3] = ["Food", "Steel", "Fuel"]; // what Raw, Iron and Gas are refined into
pub const PRODUCT_LETTERS: [&str; 3] = ["Fd", "St", "Fu"];

// A Civilian Industry grows into a small chain, each step taking time (ticks):
// the Local Government, then the Extractor, the Refinery and the Transportation Station one after another.
pub const GOV_TICKS: u32 = 30;
pub const EXTRACTOR_TICKS: u32 = 20;
pub const REFINERY_TICKS: u32 = 20;
pub const STATION_TICKS: u32 = 20;
pub const ROAD_TICKS_PER_TILE: f32 = 3.0; // the Extractor builds a road to the Refinery, the Refinery one to the Station
pub const RAIL_TICKS_PER_TILE: f32 = 5.0; // the Station builds railways to the Stations of other industries

// Once it is built an industry is not simulated unit by unit. It just has a timer ("seconds"; one second is
// SEC ticks, what the clock shows at the starting x2 speed). A round takes a random time:
//   extracting 1-2 s (poor ground), 2-3 s (medium) or 3-4 s (rich) + refining 3 s  = 4-7 s together,
//   + 3-5 s for the transport inside the industry                                   = 7-12 s,
// then the goods ride Station to Station, which takes as long as the distance between the two industries.
pub const SEC: f32 = 10.0;
pub const EXTRACT_SECS: [(f32, f32); 3] = [(1.0, 2.0), (2.0, 3.0), (3.0, 4.0)];
pub const REFINE_SECS: f32 = 3.0;
pub const INNER_SECS: (f32, f32) = (3.0, 5.0);
pub const TRIP_TICKS_PER_TILE: f32 = 4.0;
pub const ACTION_STARS: f32 = 0.1; // each extraction, each transformation and each transport pays this
pub const STAT_GAIN: f32 = 0.1; // each time a Station sends goods off, it uses them to improve its industry's Extractor, Refinery and Station by this
pub const STAT_MAX: f32 = 3.0;
// the moving trains and cargo on the map are only a picture: they are slow and do not depend on any timer
pub const ANIM_TRAIN: f32 = 0.08; // tiles per tick
pub const ANIM_CARGO: f32 = 0.08;
const BUF_CAP: u32 = 4; // finished goods that may wait for a railway before the industry pauses
const LINKS: usize = 2; // a new Station builds railways to this many other industries
const MAX_BFS: usize = 2500;
const NONE: u32 = u32::MAX;

pub struct Rail {
    pub a: u16, // the two investment slots it joins
    pub b: u16,
    pub owner: u16,
    pub path: Vec<u32>, // the tiles of the track, from the Station of a to the Station of b
    pub start: u32,
    pub need: f32,
}

impl Rail {
    pub fn built(&self, t: u32) -> f32 {
        t.saturating_sub(self.start) as f32
    }
    pub fn done(&self, t: u32) -> bool {
        self.built(t) >= self.need
    }
}

// a road inside an industry; it is built from tick `start` on
pub struct Road {
    pub path: Vec<u32>,
    pub start: u32,
    pub need: f32,
}

impl Road {
    pub fn built(&self, t: u32) -> f32 {
        t.saturating_sub(self.start) as f32
    }
    pub fn done(&self, t: u32) -> bool {
        self.built(t) >= self.need
    }
}

pub struct Invest {
    pub cells: [u32; 4], // the tiles of the Local Government, Extractor, Refinery and Transportation Station
    pub done: [u32; 4],  // the tick each of them is finished
    pub road: [Road; 2],
    pub lv: [f32; 3],   // stats of the Extractor, the Refinery and the Station
    pub cycle_end: u32, // when the current round inside the industry ends (NONE: no round running)
    pub stock: u32,     // finished goods waiting at the Station for a railway
    pub ships: VecDeque<(u32, u16)>, // goods on their way: arrival tick and destination slot
    pub planned: bool,  // the Station has planned its railways
}

pub struct Trade {
    pub rails: HashMap<u32, Rail>,
    next: u32,
    pub adj: Vec<Vec<u32>>, // per slot: the railways that end there
    pub inv: Vec<Option<Invest>>, // per slot: its Civilian Industry once it is built
    pub slot_res: Vec<(u8, u8)>,  // per slot: the resource of its ground and how rich it is
    stamp: Vec<u32>,
    prev: Vec<u32>,
    gen: u32,
    pub trades: u32, // deliveries so far
}

impl Trade {
    pub fn new(slot_res: Vec<(u8, u8)>) -> Trade {
        let n = slot_res.len();
        Trade {
            rails: HashMap::new(),
            next: 1,
            adj: vec![vec![]; n],
            inv: (0..n).map(|_| None).collect(),
            slot_res,
            stamp: vec![0; SW * SH],
            prev: vec![0; SW * SH],
            gen: 0,
            trades: 0,
        }
    }

    pub fn reset(&mut self) {
        self.rails.clear();
        for a in self.adj.iter_mut() {
            a.clear();
        }
        for i in self.inv.iter_mut() {
            *i = None;
        }
        self.trades = 0;
    }
}

// the shortest track from one of the start tiles to the goal tile, through land that belongs to one nation
fn find_path(cells: &Cells, tr: &mut Trade, starts: &[u32], goal: usize, o: u16, max: usize) -> Option<Vec<u32>> {
    if starts.contains(&(goal as u32)) {
        return Some(vec![goal as u32]);
    }
    tr.gen += 1;
    let gen = tr.gen;
    let mut q: VecDeque<u32> = VecDeque::new();
    for &c in starts {
        tr.stamp[c as usize] = gen;
        tr.prev[c as usize] = u32::MAX;
        q.push_back(c);
    }
    let mut seen = 0;
    while let Some(c) = q.pop_front() {
        seen += 1;
        if seen > max {
            return None;
        }
        for d in 0..4 {
            if let Some(n) = cells.nbr(c as usize, d) {
                if tr.stamp[n] != gen && cells.own[n] == o {
                    tr.stamp[n] = gen;
                    tr.prev[n] = c;
                    if n == goal {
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

// a road between two tiles of one slot (a straight link if the tiles can't be joined over land)
fn road(g: &mut Game, o: u16, a: u32, b: u32, start: u32) -> Road {
    let found = {
        let cells = &g.cells;
        let tr = &mut g.trade;
        find_path(cells, tr, &[a], b as usize, o, 300)
    };
    let path = found.unwrap_or_else(|| if a == b { vec![a] } else { vec![a, b] });
    let need = (path.len().max(1) - 1) as f32 * ROAD_TICKS_PER_TILE;
    Road { path, start, need }
}

// a finished Civilian Industry: choose where the other buildings stand and when each will be ready
fn make_invest(g: &mut Game, s: usize) -> Invest {
    let o = g.bld_owner[s];
    let center = g.provs[s].pos;
    let land = |g: &Game, c: u32| g.cells.land[c as usize] != 0;
    let mut mine: Vec<u32> = g.cells.slot_cells[s].iter().copied().filter(|&c| g.cells.own[c as usize] == o && land(g, c)).collect();
    if mine.is_empty() {
        mine = g.cells.slot_cells[s].iter().copied().filter(|&c| land(g, c)).collect();
    }
    if mine.is_empty() {
        mine.push(g.cells.slot_cells[s][0]);
    }
    mine.sort_by(|&a, &b| {
        let (da, db) = (g.cells.pos(a as usize).distance(center), g.cells.pos(b as usize).distance(center));
        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
    });
    let gov = mine[0];
    let mut rest: Vec<u32> = mine[1..].to_vec();
    let gp = g.cells.pos(gov as usize);
    rest.sort_by(|&a, &b| {
        let (da, db) = (g.cells.pos(a as usize).distance(gp), g.cells.pos(b as usize).distance(gp));
        db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal) // the farthest first
    });
    let pick = |i: usize| if rest.is_empty() { gov } else { rest[i % rest.len()] };
    let (ext, ts) = (pick(0), pick(1));
    let refi = pick(if rest.len() >= 4 { rest.len() / 2 } else { 2 });
    let b0 = g.bld_done[s];
    let d0 = b0 + GOV_TICKS;
    let d1 = d0 + EXTRACTOR_TICKS;
    let d2 = d1 + REFINERY_TICKS;
    let d3 = d2 + STATION_TICKS;
    let r0 = road(g, o, ext, refi, d2); // built once the Refinery stands
    let r1 = road(g, o, refi, ts, d3); // built once the Station stands
    Invest {
        cells: [gov, ext, refi, ts],
        done: [d0, d1, d2, d3],
        road: [r0, r1],
        lv: [1.0; 3],
        cycle_end: NONE,
        stock: 0,
        ships: VecDeque::new(),
        planned: false,
    }
}

// the Station of a running investment builds railways to the Stations of the nearest other investments of its nation
fn plan_rails(g: &mut Game, s: usize, from: u32) {
    let o = g.bld_owner[s];
    let t = g.roy.tick;
    let ps = g.provs[s].pos;
    let mut cands: Vec<(f32, usize, u32)> = Vec::new();
    for &b in &g.bslots {
        let b = b as usize;
        if b == s || g.bld[b] != 1 || g.bld_owner[b] != o {
            continue;
        }
        let inv = match &g.trade.inv[b] {
            Some(i) if t >= i.done[3] => i,
            _ => continue,
        };
        let linked = g.trade.adj[s].iter().any(|id| g.trade.rails.get(id).map_or(false, |r| r.a as usize == b || r.b as usize == b));
        if !linked {
            cands.push((g.provs[b].pos.distance_squared(ps), b, inv.cells[3]));
        }
    }
    cands.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let have = g.trade.adj[s].len();
    let mut made = 0;
    for &(_, b, to) in cands.iter().take(4) {
        if have + made >= LINKS {
            break;
        }
        let path = {
            let cells = &g.cells;
            let tr = &mut g.trade;
            find_path(cells, tr, &[from], to as usize, o, MAX_BFS)
        };
        if let Some(path) = path {
            let need = path.len() as f32 * RAIL_TICKS_PER_TILE;
            let id = g.trade.next;
            g.trade.next += 1;
            g.trade.rails.insert(id, Rail { a: s as u16, b: b as u16, owner: o, path, start: t, need });
            g.trade.adj[s].push(id);
            g.trade.adj[b].push(id);
            made += 1;
        }
    }
}

// an industry changed hands: its railways are gone (its buildings stay and work for the new owner)
pub fn factory_lost(g: &mut Game, s: usize) {
    let ids: Vec<u32> = g.trade.adj[s].clone();
    for id in ids {
        if let Some(r) = g.trade.rails.remove(&id) {
            let other = if r.a as usize == s { r.b } else { r.a } as usize;
            g.trade.adj[other].retain(|&x| x != id);
        }
    }
    g.trade.adj[s].clear();
    if let Some(inv) = g.trade.inv[s].as_mut() {
        inv.planned = false;
        inv.ships.clear();
        inv.stock = 0;
        inv.cycle_end = NONE;
    }
}

fn pay(g: &mut Game, o: usize, x: f32) {
    if x > 0.0 {
        let p = &mut g.roy.players[o];
        p.stars += x;
        p.earned += x;
    }
}

// a finished railway from this slot to a running Station of the same nation, if there is one: its length and where it leads
fn pick_dest(g: &Game, s: usize, t: u32) -> Option<(f32, u16)> {
    let o = g.bld_owner[s];
    let mut opts: Vec<(f32, u16)> = Vec::new();
    for id in &g.trade.adj[s] {
        if let Some(r) = g.trade.rails.get(id) {
            if !r.done(t) {
                continue;
            }
            let other = if r.a as usize == s { r.b } else { r.a };
            let ok = g.bld[other as usize] == 1 && g.bld_owner[other as usize] == o && g.trade.inv[other as usize].as_ref().map_or(false, |i| t >= i.done[3]);
            if ok {
                opts.push((r.path.len() as f32, other));
            }
        }
    }
    if opts.is_empty() {
        None
    } else {
        Some(opts[rand::gen_range(0, opts.len())])
    }
}

// how long the next round inside the industry takes: a random time by how rich the ground is, sped up by the stats
pub fn round_ticks(inv: &Invest, lvl: u8) -> u32 {
    let (lo, hi) = EXTRACT_SECS[(lvl as usize).min(2)];
    let secs = rand::gen_range(lo, hi) / inv.lv[0] + REFINE_SECS / inv.lv[1] + rand::gen_range(INNER_SECS.0, INNER_SECS.1) / inv.lv[2];
    (secs * SEC).round().max(1.0) as u32
}

// goods arrive at another Station: the transport pays a star (the goods were already used up when they were sent)
fn deliver(g: &mut Game, o: usize, dest: usize) {
    if g.bld[dest] != 1 || g.bld_owner[dest] as usize != o || g.trade.inv[dest].is_none() {
        return;
    }
    pay(g, o, ACTION_STARS);
    g.trade.trades += 1;
}

// one tick of one industry: only timers are checked
fn run_invest(g: &mut Game, s: usize, o: usize, t: u32) {
    let mut inv = g.trade.inv[s].take().unwrap();
    let (kind, lvl) = g.trade.slot_res[s];
    if t >= inv.done[3] {
        if !inv.planned {
            inv.planned = true;
            plan_rails(g, s, inv.cells[3]);
        } else if g.trade.adj[s].is_empty() && (t as usize + s) % 100 == 0 {
            plan_rails(g, s, inv.cells[3]); // not connected yet: look again now and then
        }
    }
    let mut arrived: Vec<u16> = Vec::new();
    if kind <= 2 && inv.road[0].done(t) && inv.road[1].done(t) {
        inv.ships.retain(|&(at, dest)| {
            if t >= at {
                arrived.push(dest);
                false
            } else {
                true
            }
        });
        // a round of extracting, refining and moving inside the industry ends
        let mut stars = 0.0;
        if inv.cycle_end != NONE && t >= inv.cycle_end {
            inv.cycle_end = NONE;
            inv.stock += 1;
            stars += 2.0 * ACTION_STARS; // the extraction and the transformation
        }
        if inv.cycle_end == NONE && inv.stock < BUF_CAP {
            inv.cycle_end = t + round_ticks(&inv, lvl);
        }
        // finished goods set off towards another industry; the trip takes as long as the distance
        while inv.stock > 0 {
            match pick_dest(g, s, t) {
                Some((len, dest)) => {
                    inv.stock -= 1;
                    // each time it hauls goods to another Station, the industry uses them up to improve its own stats
                    for k in 0..3 {
                        inv.lv[k] = (inv.lv[k] + STAT_GAIN).min(STAT_MAX);
                    }
                    let p = &mut g.roy.players[o];
                    match kind {
                        0 => p.food += 1,
                        1 => p.steel += 1,
                        _ => p.fuel += 1,
                    }
                    let trip = (len * TRIP_TICKS_PER_TILE / inv.lv[2]).max(1.0) as u32;
                    inv.ships.push_back((t + trip, dest));
                }
                None => break,
            }
        }
        pay(g, o, stars);
    }
    g.trade.inv[s] = Some(inv);
    for dest in arrived {
        deliver(g, o, dest as usize);
    }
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
        if g.trade.inv[s].is_none() {
            let inv = make_invest(g, s);
            g.trade.inv[s] = Some(inv);
        } else {
            run_invest(g, s, o, t);
        }
    }
}

// the seconds shown on a running industry: how long until its current round is done
pub fn label(g: &Game, s: usize) -> Option<String> {
    let inv = g.trade.inv[s].as_ref()?;
    let t = g.roy.tick;
    if g.trade.slot_res[s].0 > 2 || !(inv.road[0].done(t) && inv.road[1].done(t)) {
        return None;
    }
    if inv.cycle_end == NONE {
        return Some("wait".to_string()); // goods are piling up: no railway to send them on
    }
    let secs = (inv.cycle_end.saturating_sub(t) as f32 * 0.2 / SPEEDS[g.speed_i]).ceil() as i32;
    Some(format!("{}s", secs))
}

// what a menu says about the industry in a slot: the step it is at, or how it is doing
pub fn stage_text(g: &Game, s: usize) -> String {
    let t = g.roy.tick;
    let speed = SPEEDS[g.speed_i];
    let secs = |at: u32| (at.saturating_sub(t) as f32 * 0.2 / speed).ceil() as i32;
    let inv = match &g.trade.inv[s] {
        Some(i) => i,
        None => return "starting up".to_string(),
    };
    let steps = ["the Local Government", "the Extractor", "the Refinery", "the Transportation Station"];
    for k in 0..4 {
        if t < inv.done[k] {
            return format!("building {}, {}s", steps[k], secs(inv.done[k]));
        }
    }
    if !(inv.road[0].done(t) && inv.road[1].done(t)) {
        let at = (inv.road[0].start + inv.road[0].need as u32).max(inv.road[1].start + inv.road[1].need as u32);
        return format!("building the roads, {}s", secs(at));
    }
    let (k, l) = g.trade.slot_res[s];
    if k > 2 {
        return "no resources here".to_string();
    }
    format!(
        "{} > {} ({}) | Ext {:.1} Ref {:.1} Stn {:.1} | {} rail(s) | {}",
        RES_NAMES[k as usize],
        PRODUCTS[k as usize],
        LEVEL_NAMES[l as usize],
        inv.lv[0],
        inv.lv[1],
        inv.lv[2],
        g.trade.adj[s].len(),
        label(g, s).unwrap_or_default()
    )
}
