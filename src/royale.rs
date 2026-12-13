use macroquad::prelude::*;
use std::collections::HashMap;

use crate::front::{add_troop, claim_slot, redistribute, set_owner, troops_of, BSet, Front};
use crate::game::*;
use crate::world::*;

pub const PLAYERS: usize = 501; // you + 500 bots
const EXPAND_P: i32 = 12; // % chance per action that a nation grows by one tile (slow natural spread)

pub struct Player {
    pub stars: f32,
    pub land: u32, // small tiles held
    pub alive: bool,
    pub aggr: f32,
    pub color: Color,
    pub kind: usize,    // the troop type a bot likes to train
    pub capital: usize, // the first slot: holding it lets you build and train
    pub civ: u32,
    pub mil: u32,
    pub mil_done: u32, // finished military factories
    pub food: u32,     // goods delivered by trains: Food, Steel and Fuel
    pub steel: u32,
    pub fuel: u32,
    pub earned: f32, // stars from trades since the last leaderboard update
    pub rate: f32,   // stars per tick lately (smoothed)
}

pub struct Royale {
    pub players: Vec<Player>,
    pub owned: Vec<Vec<u32>>, // tiles per nation
    pub oslot: Vec<u32>,      // position of each tile in its owner's list
    pub borders: HashMap<(u16, u16), BSet>,
    pub nbrs: Vec<Vec<u16>>, // nations sharing a border
    pub fronts: HashMap<(u16, u16), Front>,
    pub reserve: Vec<Front>, // armies that have no frontline right now

    pub started: bool,
    pub over: Option<bool>,
    pub focus: Option<usize>, // tile your natural growth is steered toward
    pub alive: usize,
    pub tick: u32,
    pub boards: Vec<Vec<(usize, f32)>>, // the leaderboard pages: stars per tick, land, troops (top five each)
    pub my_rank: [usize; 3],
    pub my_val: [f32; 3],
    pub rank: usize,
    pub place: usize,
    pub total_land: u32,
    pub war_with: Vec<Vec<u16>>,
    pub ally_with: Vec<Vec<u16>>,
    pub pending: Vec<(u16, u16, u32)>, // declared wars waiting to begin: attacker, defender, tick it was declared
}

impl Royale {
    pub fn new() -> Royale {
        Royale {
            players: vec![],
            owned: vec![],
            oslot: vec![],
            borders: HashMap::new(),
            nbrs: vec![],
            fronts: HashMap::new(),
            reserve: vec![],
            started: false,
            over: None,
            focus: None,
            alive: 0,
            tick: 0,
            boards: vec![vec![]; 3],
            my_rank: [0; 3],
            my_val: [0.0; 3],
            rank: 0,
            place: 0,
            total_land: 1,
            war_with: vec![],
            ally_with: vec![],
            pending: vec![],
        }
    }
}

fn hsv(h: f32, s: f32, v: f32) -> Color {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    let (r, g, b) = match (i as i32) % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color::new(r, g, b, 1.0)
}

pub fn owner_color(g: &Game, owner: usize) -> Color {
    if owner < g.roy.players.len() {
        g.roy.players[owner].color
    } else {
        Color::new(0.30, 0.31, 0.34, 1.0)
    }
}

// how likely a spot is to get a bot: crowded in Europe, Asia and the Middle East, thin elsewhere
fn region_weight(lon: f32, lat: f32) -> f32 {
    let mut w = 1.0f32;
    if lat > 60.0 && lon < -20.0 {
        w = 0.3; // Greenland and the Canadian Arctic
    }
    if (-11.0..=45.0).contains(&lon) && (35.0..=72.0).contains(&lat) {
        w = w.max(4.0); // Europe
    }
    if (25.0..=65.0).contains(&lon) && (12.0..=42.0).contains(&lat) {
        w = w.max(4.0); // Middle East
    }
    if (60.0..=150.0).contains(&lon) && (-10.0..=55.0).contains(&lat) {
        w = w.max(3.5); // South, East and South-East Asia
    }
    w
}

// start a fresh game on the existing world: all land is free, 500 bots pick their first slot
pub fn init(g: &mut Game) {
    g.eco = false;
    g.streak_last = -100.0;
    g.trade.reset();
    g.armies.clear();
    g.cards.clear();
    g.band.clear();
    g.panel = None;
    g.sel_army = None;
    g.menu = None;
    g.paused = false;
    g.speed_i = 1;
    g.acc = 0.0;
    for b in g.bld.iter_mut() {
        *b = 0;
    }
    for b in g.bld_done.iter_mut() {
        *b = 0;
    }
    for b in g.bld_owner.iter_mut() {
        *b = NONE16;
    }
    g.bslots.clear();
    for o in g.cells.own.iter_mut() {
        *o = NONE16;
    }
    let mut r = Royale::new();
    r.total_land = g.cells.land_list.len() as u32;
    r.owned = vec![vec![]; PLAYERS];
    r.oslot = vec![0; SW * SH];
    r.nbrs = vec![vec![]; PLAYERS];
    r.reserve = vec![Front::default(); PLAYERS];
    r.war_with = vec![vec![]; PLAYERS];
    r.ally_with = vec![vec![]; PLAYERS];
    for i in 0..PLAYERS {
        let color = if i == 0 {
            Color::new(1.0, 0.95, 0.2, 1.0)
        } else {
            let mut h = (i as f32 * 0.618034) % 1.0;
            if h > 0.10 && h < 0.20 {
                h += 0.12; // keep yellow for the player
            }
            hsv(h, 0.45 + 0.45 * rand::gen_range(0.0f32, 1.0), 0.55 + 0.35 * rand::gen_range(0.0f32, 1.0))
        };
        let roll = rand::gen_range(0, 100);
        let kind = if roll < 70 { 0 } else { 1 };
        r.players.push(Player {
            stars: START_STARS,
            land: 0,
            alive: i != 0,
            aggr: rand::gen_range(0.2f32, 1.0),
            color,
            kind,
            capital: usize::MAX,
            civ: 0,
            mil: 0,
            mil_done: 0,
            food: 0,
            steel: 0,
            fuel: 0,
            earned: 0.0,
            rate: 0.0,
        });
    }
    r.alive = PLAYERS - 1;
    // land slots (with a few land tiles) the bots can start in
    let slots: Vec<usize> = (0..g.provs.len())
        .filter(|&s| !g.provs[s].sea && g.cells.slot_cells[s].iter().filter(|&&c| g.cells.land[c as usize] != 0).count() >= 3)
        .collect();
    g.roy = r;
    // weighted sampling without replacement
    let mut keyed: Vec<(f32, usize)> = slots
        .iter()
        .map(|&s| {
            let pos = g.provs[s].pos;
            let w = region_weight(pos.x / MW as f32 * 350.0 - 170.0, 84.0 - pos.y / MH as f32 * 142.0);
            let u = rand::gen_range(0.0001f32, 1.0);
            (u.ln() / w, s)
        })
        .collect();
    keyed.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    for b in 0..(PLAYERS - 1) {
        let s = keyed[b].1;
        claim_slot(g, s, b + 1);
        g.roy.players[b + 1].capital = s;
    }
    stats(g);
    g.recolor_all();
}

// stars earned lately: a smoothed rate from the trades finished since the last update
fn update_rates(g: &mut Game, window: f32) {
    for p in g.roy.players.iter_mut() {
        p.rate = p.rate * 0.85 + 0.15 * (p.earned / window);
        p.earned = 0.0;
    }
}

fn stats(g: &mut Game) {
    let alive: Vec<usize> = (0..g.roy.players.len()).filter(|&i| g.roy.players[i].alive).collect();
    for k in 0..3 {
        let mut v: Vec<(usize, f32)> = alive
            .iter()
            .map(|&i| {
                let val = match k {
                    0 => g.roy.players[i].rate,
                    1 => g.roy.players[i].land as f32,
                    _ => troops_of(g, i) as f32,
                };
                (i, val)
            })
            .collect();
        v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0)));
        let me = v.iter().position(|x| x.0 == 0);
        g.roy.my_rank[k] = me.map_or(0, |p| p + 1);
        g.roy.my_val[k] = me.map_or(0.0, |p| v[p].1);
        if k == 1 {
            g.roy.rank = g.roy.my_rank[1];
        }
        v.truncate(5);
        g.roy.boards[k] = v;
    }
}

// tapping a tile. The first tap picks where you start; later taps open menus or steer your growth.
// Returns the map position to look at when the game has just started.
pub fn tap(g: &mut Game, c: usize, anchor: Vec2) -> Option<Vec2> {
    if g.roy.over.is_some() {
        return None;
    }
    if !g.roy.started {
        let s = g.cells.slot[c] as usize;
        if g.cells.land[c] == 0 || g.cells.own[c] != NONE16 || g.provs[s].sea {
            g.say("Pick free land");
            return None;
        }
        claim_slot(g, s, 0);
        g.roy.players[0].capital = s;
        g.roy.players[0].alive = true;
        g.roy.alive += 1;
        g.roy.started = true;
        stats(g);
        g.flush();
        return Some(g.provs[s].pos);
    }
    g.menu = None;
    g.panel = None;
    if g.sel_army.is_some() {
        let s = g.cells.slot[c] as usize;
        g.tap_ship(s);
        return None;
    }
    if g.cells.land[c] == 0 {
        return None;
    }
    let s = g.cells.slot[c] as usize;
    let o = g.cells.own[c];
    if o == 0 {
        if g.provs[s].sea {
            g.say("Nothing can be built here");
        } else {
            g.menu = Some(MenuT { slot: s, nation: 0, anchor });
        }
    } else if (o as usize) < PLAYERS {
        g.menu = Some(MenuT { slot: s, nation: o as usize, anchor }); // another nation: diplomacy
    } else if o == NONE16 {
        g.roy.focus = if g.roy.focus == Some(c) { None } else { Some(c) }; // free land: steer your growth
    }
    None
}

pub fn eliminate(g: &mut Game, d: usize) {
    g.roy.players[d].alive = false;
    g.roy.alive -= 1;
    g.armies.retain(|a| a.owner != d);
    // the armies of other nations that stood against it are not deleted: they are divided among their other frontlines
    let facing: Vec<u16> = g.roy.fronts.keys().filter(|&&(a, b)| b as usize == d && a as usize != d).map(|&(a, _)| a).collect();
    for a in facing {
        if let Some(army) = g.roy.fronts.remove(&(a, d as u16)) {
            if g.roy.players[a as usize].alive {
                redistribute(g, a as usize, army, Some(d as u16));
            }
        }
    }
    g.roy.fronts.retain(|&(a, b), _| a as usize != d && b as usize != d);
    g.roy.reserve[d] = Front::default();
    crate::diplo::clear(g, d);
    if d == 0 {
        g.cards.clear();
        g.roy.place = g.roy.alive + 1;
        g.roy.over = Some(false);
    }
}

// natural spread: slowly onto free land next to your own (taking land from others needs troops)
fn expand(g: &mut Game, i: usize) {
    let n = g.roy.owned[i].len();
    if n == 0 {
        return;
    }
    let acts = (1 + n / 200).min(8);
    let focus = if i == 0 { g.roy.focus } else { None };
    for _ in 0..acts {
        if rand::gen_range(0, 100) >= EXPAND_P {
            continue;
        }
        let n = g.roy.owned[i].len();
        let tries = if focus.is_some() { 12 } else { 6 };
        let mut cands: Vec<usize> = Vec::new();
        for _ in 0..tries {
            let c = g.roy.owned[i][rand::gen_range(0, n)] as usize;
            for d in 0..4 {
                if let Some(nb) = g.cells.nbr(c, d) {
                    if g.cells.own[nb] == NONE16 {
                        cands.push(nb);
                    }
                }
            }
        }
        if cands.is_empty() && rand::gen_range(0, 100) < 12 {
            // hop across a narrow strait to a nearby island
            let c = g.roy.owned[i][rand::gen_range(0, n)] as usize;
            let (cx, cy) = ((c % SW) as i32, (c / SW) as i32);
            for dy in -3..=3i32 {
                for dx in -3..=3i32 {
                    let (x, y) = (cx + dx, cy + dy);
                    if x < 0 || y < 0 || x >= SW as i32 || y >= SH as i32 {
                        continue;
                    }
                    let t = y as usize * SW + x as usize;
                    if g.cells.land[t] != 0 && g.cells.own[t] == NONE16 {
                        cands.push(t);
                    }
                }
            }
        }
        if cands.is_empty() {
            continue;
        }
        let pick = match focus {
            Some(f) => {
                let fp = g.cells.pos(f);
                *cands
                    .iter()
                    .min_by(|&&a, &&b| {
                        let (da, db) = (g.cells.pos(a).distance(fp), g.cells.pos(b).distance(fp));
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .unwrap()
            }
            None => cands[rand::gen_range(0, cands.len())],
        };
        set_owner(g, pick, i);
    }
}

pub fn step(g: &mut Game) {
    g.roy.tick += 1;
    let t = g.roy.tick;
    for i in 0..PLAYERS {
        if g.roy.players[i].alive {
            expand(g, i);
        }
    }
    // count finished military factories (stars now come from trade: trains between civilian factories)
    if t % CYCLE == 0 {
        for p in g.roy.players.iter_mut() {
            p.mil_done = 0;
        }
        for k in 0..g.bslots.len() {
            let s = g.bslots[k] as usize;
            let o = g.bld_owner[s] as usize;
            if g.bld_done[s] > t || o >= PLAYERS || !g.roy.players[o].alive {
                continue;
            }
            match g.bld[s] {
                2 => g.roy.players[o].mil_done += 1,
                _ => {}
            }
        }
    }
    crate::trade::step(g);
    crate::ai::step(g);
    crate::diplo::step_pending(g);
    crate::diplo::ai_step(g);
    crate::front::step(g);
    crate::units::step(g);
    // your troops in training
    let speed = 1.0 + 0.5 * g.roy.players[0].mil_done.saturating_sub(1) as f32;
    let mut done: Vec<usize> = Vec::new();
    for (i, c) in g.cards.iter_mut().enumerate() {
        c.left = (c.left - speed).max(0.0);
        if c.left <= 0.0 {
            done.push(i);
        }
    }
    // a trained troop joins its frontline by itself
    for i in done.into_iter().rev() {
        let c = g.cards.remove(i);
        if g.roy.borders.contains_key(&(0, c.enemy)) {
            for _ in 0..c.n {
                add_troop(g, 0, c.enemy as usize, c.kind);
            }
        } else {
            // its frontline has gone while it trained: the troops go to the other frontlines
            let mut army = Front::default();
            army.cnt[c.kind] = c.n;
            army.hp[c.kind] = HP[c.kind] * c.n as f32;
            redistribute(g, 0, army, Some(c.enemy));
        }
    }
    if g.roy.started && t % 5 == 0 {
        crate::front::compute_band(g);
        update_rates(g, 5.0);
        stats(g);
    }
    if g.roy.over.is_none() && g.roy.alive <= 1 {
        g.roy.over = Some(g.roy.players[0].alive);
    }
}

pub fn draw(g: &Game, fs: f32, top: f32, sw: f32, sh: f32, page: usize) {
    let r = &g.roy;
    draw_rectangle(0.0, 0.0, sw, top, Color::new(0.1, 0.1, 0.14, 1.0));
    let txt = if !r.started {
        "Tap free land to choose where you start".to_string()
    } else {
        let me = &r.players[0];
        format!(
            "Alive {}/{}   Land {:.1}%   Stars {:.0}   Troops {}   Rank {}",
            r.alive,
            PLAYERS,
            me.land as f32 / r.total_land as f32 * 100.0,
            me.stars,
            troops_of(g, 0) + g.cards.iter().map(|c| c.n as u32).sum::<u32>(),
            r.rank
        )
    };
    draw_text(&txt, fs * 0.6, top * 0.68, fs, WHITE);
    if r.started {
        let me = &r.players[0];
        let badge = format!("At war with {}   Allied with {}   Food {}  Steel {}  Fuel {}", r.war_with[0].len(), r.ally_with[0].len(), me.food, me.steel, me.fuel);
        let bw = measure_text(&badge, None, (fs * 0.8) as u16, 1.0).width + fs * 0.8;
        draw_rectangle(0.0, top, bw, fs * 1.1, Color::new(0.05, 0.06, 0.1, 0.7));
        draw_text(&badge, fs * 0.4, top + fs * 0.8, fs * 0.8, Color::new(0.9, 0.85, 0.6, 1.0));
        // declared wars that involve you, with the time left before they begin
        let mut ny = top + fs * 1.2;
        for &(a, d, t0) in r.pending.iter().filter(|p| p.0 == 0 || p.1 == 0) {
            let left = crate::diplo::secs_left(g, t0);
            let (msg, col) = if d == 0 {
                (format!("Bot {} declared war on you - it begins in {}s - prepare!", a, left), Color::new(1.0, 0.45, 0.4, 1.0))
            } else {
                (format!("You declared war on Bot {} - it begins in {}s", d, left), Color::new(1.0, 0.75, 0.3, 1.0))
            };
            let w = measure_text(&msg, None, (fs * 0.8) as u16, 1.0).width + fs * 0.8;
            draw_rectangle(0.0, ny, w, fs * 1.0, Color::new(0.1, 0.03, 0.03, 0.85));
            draw_text(&msg, fs * 0.4, ny + fs * 0.75, fs * 0.8, col);
            ny += fs * 1.05;
        }
        draw_board(g, fs, top, sw, page);
    }
    if let Some(win) = r.over {
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.7));
        let big = if win { "VICTORY".to_string() } else { "ELIMINATED".to_string() };
        let (dx, dy) = (sw / 2.0, sh / 2.0);
        let d = measure_text(&big, None, (fs * 3.0) as u16, 1.0);
        draw_text(&big, dx - d.width / 2.0, dy - fs, fs * 3.0, WHITE);
        let sub = if win { "Last one standing!".to_string() } else { format!("You placed #{} of {}", r.place, PLAYERS) };
        let d = measure_text(&sub, None, (fs * 1.2) as u16, 1.0);
        draw_text(&sub, dx - d.width / 2.0, dy + fs, fs * 1.2, YELLOW);
        let d = measure_text("Tap for menu", None, fs as u16, 1.0);
        draw_text("Tap for menu", dx - d.width / 2.0, dy + fs * 2.6, fs, GRAY);
    }
}

// where the leaderboard sits: a header, five rows and a row for you (it can be swiped sideways to change page)
pub fn lb_rect(fs: f32, top: f32, sw: f32) -> Rect {
    let w = fs * 9.5;
    Rect::new(sw - w - 8.0, top + 8.0, w, fs * 7.0 + 10.0)
}

const BOARD_TITLES: [&str; 3] = ["Stars / second", "Land (tiles)", "Troops"];

fn draw_board(g: &Game, fs: f32, top: f32, sw: f32, page: usize) {
    let r = &g.roy;
    let (b, rh) = (lb_rect(fs, top, sw), fs);
    draw_rectangle(b.x, b.y, b.w, b.h, Color::new(0.05, 0.06, 0.1, 0.78));
    draw_text(BOARD_TITLES[page % 3], b.x + 8.0, b.y + rh * 0.85, fs * 0.8, Color::new(1.0, 0.9, 0.5, 1.0));
    for d in 0..3 {
        let (cx, cy) = (b.x + b.w - 12.0 - (2 - d) as f32 * fs * 0.5, b.y + rh * 0.55);
        if d == page % 3 {
            draw_circle(cx, cy, fs * 0.16, WHITE);
        } else {
            draw_circle_lines(cx, cy, fs * 0.16, 1.5, GRAY);
        }
    }
    let speed = SPEEDS[g.speed_i];
    let show = |v: f32| -> String {
        if page % 3 == 0 {
            format!("{:.1}/s", v * speed / 0.2)
        } else {
            format!("{}", v as u32)
        }
    };
    let row = |k: usize, who: usize, rank: usize, v: f32, y: f32| {
        draw_rectangle(b.x + 8.0, y + rh * 0.12, rh * 0.62, rh * 0.62, r.players[who].color);
        let name = if who == 0 { "YOU".to_string() } else { format!("Bot {}", who) };
        draw_text(&format!("{} {}", if k < 5 { rank.to_string() } else { format!("#{}", rank) }, name), b.x + 8.0 + rh * 0.8, y + rh * 0.68, fs * 0.8, WHITE);
        let val = show(v);
        let tw = measure_text(&val, None, (fs * 0.8) as u16, 1.0).width;
        draw_text(&val, b.x + b.w - tw - 8.0, y + rh * 0.68, fs * 0.8, Color::new(0.85, 0.95, 0.7, 1.0));
    };
    let listed: Vec<&(usize, f32)> = r.boards[page % 3].iter().filter(|x| x.1 > 0.0001).collect();
    for (k, &&(i, v)) in listed.iter().enumerate() {
        row(k, i, k + 1, v, b.y + 5.0 + rh * (k as f32 + 1.0));
    }
    if listed.is_empty() {
        draw_text("nobody yet", b.x + 10.0, b.y + 5.0 + rh * 1.7, fs * 0.8, GRAY);
    }
    if r.my_rank[page % 3] > 0 {
        let y = b.y + 5.0 + rh * 6.0;
        draw_line(b.x + 6.0, y, b.x + b.w - 6.0, y, 1.0, Color::new(0.5, 0.55, 0.7, 1.0));
        row(5, 0, r.my_rank[page % 3], r.my_val[page % 3], y);
    }
}
