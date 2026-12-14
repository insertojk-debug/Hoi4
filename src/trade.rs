use macroquad::prelude::*;
use std::collections::{HashMap, VecDeque};

use crate::game::*;
use crate::resources::{LEVEL_NAMES, RES_NAMES};
use crate::royale::PLAYERS;
use crate::world::*;

pub const PRODUCTS: [&str; 3] = ["Food", "Steel", "Fuel"]; // what Raw, Iron and Gas are refined into
pub const PRODUCT_LETTERS: [&str; 3] = ["Fd", "St", "Fu"];

// A Civilian Investment grows into a small chain, each step taking time (ticks at normal speed):
// the Local Government, then the Extractor, the Refinery and the Transportation Station one after another.
pub const GOV_TICKS: u32 = 30;
pub const EXTRACTOR_TICKS: u32 = 20;
pub const REFINERY_TICKS: u32 = 20;
pub const STATION_TICKS: u32 = 20;
pub const ROAD_TICKS_PER_TILE: f32 = 3.0; // the Extractor builds a road to the Refinery, the Refinery one to the Station
pub const RAIL_TICKS_PER_TILE: f32 = 5.0; // the Station builds railways to the Stations of other investments
pub const CARGO_SPEED: f32 = 0.4; // tiles per tick on a road
pub const TRAIN_SPEED: f32 = 0.15; // tiles per tick on a railway
pub const EXTRACT_TICKS: [f32; 3] = [24.0, 16.0, 10.0]; // one extraction at stat 1.0 on poor, medium and rich ground
pub const REFINE_TICKS: f32 = 12.0;
pub const LOAD_TICKS: f32 = 8.0;
pub const ACTION_STARS: f32 = 0.1; // each extraction, each transformation and each transport pays this
pub const STAT_GAIN: f32 = 0.1; // goods that arrive improve the Extractor, Refinery and Station of the investment by this
pub const STAT_MAX: f32 = 3.0;
const BUF_CAP: u32 = 4; // goods waiting at one step before the step before it stops
const LINKS: usize = 2; // a new Station builds railways to this many other investments
const MAX_BFS: usize = 6000;

pub struct Rail {
    pub a: u16, // the two investment slots it joins
    pub b: u16,
    pub owner: u16,
    pub path: Vec<u32>, // the tiles of the track, from the Station of a to the Station of b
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

// a road inside an investment; it is built from tick `start` on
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
    pub fn len(&self) -> f32 {
        (self.path.len().max(1) - 1) as f32
    }
}

pub struct Cargo {
    pub road: u8, // 0: Extractor to Refinery (raw material), 1: Refinery to Station (goods)
    pub pos: f32,
}

pub struct Invest {
    pub cells: [u32; 4], // the tiles of the Local Government, Extractor, Refinery and Transportation Station
    pub done: [u32; 4],  // the tick each of them is finished
    pub road: [Road; 2],
    pub lv: [f32; 3], // stats of the Extractor, the Refinery and the Station
    pub work: [f32; 3], // progress of the current extraction, transformation and loading
    pub refi_q: u32,  // raw material waiting at the Refinery
    pub ts_q: u32,    // goods waiting at the Station
    pub cargo: Vec<Cargo>,
    pub planned: bool, // the Station has planned its railways
}

pub struct Trade {
    pub rails: HashMap<u32, Rail>,
    next: u32,
    pub adj: Vec<Vec<u32>>, // per slot: the railways that end there
    pub trains: Vec<Train>,
    pub inv: Vec<Option<Invest>>, // per slot: its Civilian Investment once it is built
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
            trains: vec![],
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
        self.trains.clear();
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

// a finished Civilian Investment: choose where the other buildings stand and when each will be ready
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
        work: [0.0; 3],
        refi_q: 0,
        ts_q: 0,
        cargo: vec![],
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
    for &(_, b, to) in cands.iter().take(6) {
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
            g.trade.rails.insert(id, Rail { a: s as u16, b: b as u16, owner: o, path, built: 0.0, need });
            g.trade.adj[s].push(id);
            g.trade.adj[b].push(id);
            made += 1;
        }
    }
}

// an investment changed hands: its railways are gone (its buildings stay and work for the new owner)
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
        inv.cargo.clear();
        inv.refi_q = 0;
        inv.ts_q = 0;
        inv.work = [0.0; 3];
    }
}

fn pay(g: &mut Game, o: usize, x: f32) {
    if x > 0.0 {
        let p = &mut g.roy.players[o];
        p.stars += x;
        p.earned += x;
    }
}

// a finished railway from this slot to a running Station of the same nation, if there is one
fn pick_dest(g: &Game, s: usize, t: u32) -> Option<(u32, bool)> {
    let o = g.bld_owner[s];
    let mut opts: Vec<(u32, bool)> = Vec::new();
    for id in &g.trade.adj[s] {
        if let Some(r) = g.trade.rails.get(id) {
            if !r.done() {
                continue;
            }
            let (other, fwd) = if r.a as usize == s { (r.b as usize, true) } else { (r.a as usize, false) };
            let ok = g.bld[other] == 1 && g.bld_owner[other] == o && g.trade.inv[other].as_ref().map_or(false, |i| t >= i.done[3]);
            if ok {
                opts.push((*id, fwd));
            }
        }
    }
    if opts.is_empty() {
        None
    } else {
        Some(opts[rand::gen_range(0, opts.len())])
    }
}

// one tick of one investment: extract, carry along the road, refine, carry along the road, load a train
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
    if kind <= 2 && inv.road[0].done(t) && inv.road[1].done(t) {
        let (len0, len1) = (inv.road[0].len(), inv.road[1].len());
        let (mut a0, mut a1) = (0u32, 0u32);
        inv.cargo.retain_mut(|c| {
            c.pos += CARGO_SPEED;
            if c.pos >= if c.road == 0 { len0 } else { len1 } {
                if c.road == 0 {
                    a0 += 1;
                } else {
                    a1 += 1;
                }
                false
            } else {
                true
            }
        });
        inv.refi_q += a0;
        inv.ts_q += a1;
        let fly = |inv: &Invest, r: u8| inv.cargo.iter().filter(|c| c.road == r).count() as u32;
        let mut stars = 0.0;
        // the Extractor takes the resource out of the ground
        if inv.refi_q + fly(&inv, 0) < BUF_CAP {
            inv.work[0] += inv.lv[0];
            if inv.work[0] >= EXTRACT_TICKS[lvl as usize] {
                inv.work[0] = 0.0;
                stars += ACTION_STARS;
                inv.cargo.push(Cargo { road: 0, pos: 0.0 });
            }
        }
        // the Refinery turns it into goods
        if inv.refi_q > 0 && inv.ts_q + fly(&inv, 1) < BUF_CAP {
            inv.work[1] += inv.lv[1];
            if inv.work[1] >= REFINE_TICKS {
                inv.work[1] = 0.0;
                inv.refi_q -= 1;
                stars += ACTION_STARS;
                inv.cargo.push(Cargo { road: 1, pos: 0.0 });
            }
        }
        // the Station loads a train when a railway leads somewhere
        if inv.ts_q > 0 {
            if let Some((rail, fwd)) = pick_dest(g, s, t) {
                inv.work[2] += inv.lv[2];
                if inv.work[2] >= LOAD_TICKS {
                    inv.work[2] = 0.0;
                    inv.ts_q -= 1;
                    g.trade.trains.push(Train { rail, fwd, pos: 0.0, kind, owner: o as u16 });
                }
            }
        }
        pay(g, o, stars);
    }
    g.trade.inv[s] = Some(inv);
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
    for r in g.trade.rails.values_mut() {
        if r.built < r.need {
            r.built += 1.0;
        }
    }
    // trains run; a delivery pays for the transport and the goods are consumed to improve the receiving investment
    let mut arrived: Vec<(u16, u8, usize)> = Vec::new();
    {
        let rails = &g.trade.rails;
        g.trade.trains.retain_mut(|tr| match rails.get(&tr.rail) {
            None => false,
            Some(r) => {
                tr.pos += TRAIN_SPEED;
                if tr.pos >= (r.path.len().max(2) - 1) as f32 {
                    arrived.push((tr.owner, tr.kind, if tr.fwd { r.b } else { r.a } as usize));
                    false
                } else {
                    true
                }
            }
        });
    }
    for (o, kind, dest) in arrived {
        pay(g, o as usize, ACTION_STARS);
        if let Some(inv) = g.trade.inv[dest].as_mut() {
            for k in 0..3 {
                inv.lv[k] = (inv.lv[k] + STAT_GAIN).min(STAT_MAX);
            }
        }
        let p = &mut g.roy.players[o as usize];
        match kind {
            0 => p.food += 1,
            1 => p.steel += 1,
            _ => p.fuel += 1,
        }
        g.trade.trades += 1;
    }
}

// what a menu says about the investment in a slot: the step it is at, or how it is doing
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
        "{} > {} ({}) | Ext {:.1} Ref {:.1} Stn {:.1} | {} rail(s)",
        RES_NAMES[k as usize],
        PRODUCTS[k as usize],
        LEVEL_NAMES[l as usize],
        inv.lv[0],
        inv.lv[1],
        inv.lv[2],
        g.trade.adj[s].len()
    )
}
