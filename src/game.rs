use macroquad::prelude::*;
use std::collections::{HashSet, VecDeque};

use crate::royale::Royale;
use crate::world::*;

// a building slot (the big tile)
pub struct Prov {
    pub pos: Vec2,
    pub sea: bool,
    pub coast: bool,
    pub sp: f32,          // width of the slot in map tiles
    pub nadj: Vec<usize>, // neighbouring water slots (ships)
    pub ladj: Vec<usize>, // for water slots: neighbouring land slots
}

// ships (troops live in frontlines instead)
pub struct Army {
    pub id: u32,
    pub owner: usize,
    pub kind: usize,
    pub size: f32,
    pub prov: usize,
    pub path: VecDeque<usize>,
    pub prog: f32,
}

// a troop being trained at the bottom of the screen
pub struct Card {
    pub kind: usize,
    pub enemy: u16, // the frontline it will join when it is trained
    pub left: f32,  // ticks left
    pub n: u16,     // how many troops it makes (more when you keep tapping)
}

// the small tiles
pub struct Cells {
    pub own: Vec<u16>,  // owner nation, NONE16 nobody
    pub slot: Vec<u16>, // which building slot the tile belongs to
    pub land: Vec<u8>,
    pub reg: Vec<u16>, // landmass id
    pub grp: Vec<u8>,  // island group (0 none)
    pub cut: HashSet<u64>,
    pub slot_cells: Vec<Vec<u32>>,
    pub land_list: Vec<u32>,
    pub res_kind: Vec<u8>, // natural resource of the tile: 0 Raw, 1 Iron, 2 Gas (255 none)
    pub res_u: Vec<u8>,    // how rich it is: 0 low, 1 medium, 2 high
}

impl Cells {
    // the neighbour of tile c in direction d, if one can be reached by land
    pub fn nbr(&self, c: usize, d: usize) -> Option<usize> {
        let (x, y) = (c % SW, c / SW);
        let n = match d {
            0 if x + 1 < SW => c + 1,
            1 if x > 0 => c - 1,
            2 if y + 1 < SH => c + SW,
            3 if y > 0 => c - SW,
            _ => return None,
        };
        if self.land[n] == 0 {
            return None;
        }
        if self.reg[c] != self.reg[n] && !(self.grp[c] > 0 && self.grp[c] == self.grp[n]) {
            return None; // different landmass
        }
        if !self.cut.is_empty() && self.cut.contains(&((c as u64) << 32 | n as u64)) {
            return None; // a strait
        }
        Some(n)
    }

    pub fn pos(&self, c: usize) -> Vec2 {
        vec2((c % SW * S + S / 2) as f32, (c / SW * S + S / 2) as f32)
    }
}

// what the menu is about: a building slot, or another nation
pub struct MenuT {
    pub slot: usize,
    pub nation: usize,
    pub anchor: Vec2, // map position
}

pub struct Game {
    pub provs: Vec<Prov>,
    pub cells: Cells,
    pub armies: Vec<Army>,
    pub next_id: u32,
    pub sel_army: Option<u32>,
    pub menu: Option<MenuT>,
    pub bld: Vec<u8>,       // per slot: 0 nothing, 1 civilian factory, 2 military factory, 3 dockyard
    pub bld_done: Vec<u32>, // tick at which the building is finished
    pub bld_owner: Vec<u16>,
    pub bslots: Vec<u32>, // slots that have a building
    pub cards: Vec<Card>,
    pub band: Vec<(u32, u16)>,      // your frontline tiles and the nation across the border
    pub panel: Option<(u16, Vec2)>, // the selected frontline (the enemy across it)
    pub img: Image,
    pub tex: Texture2D,
    pub dchunk: Vec<bool>,
    pub dirty: bool,
    pub paused: bool,
    pub speed_i: usize,
    pub acc: f32,
    pub toast: String,
    pub toast_t: f32,
    pub roy: Royale,
    pub flush_t: f32,
    pub eco: bool, // the Economy view: the map shows natural resources
    pub streak_start: f64, // when the current run of training taps began (real seconds)
    pub streak_last: f64,  // when the last training tap was
    pub trade: crate::trade::Trade, // railways, trains and the goods they carry
}

const CH: usize = 128; // texture upload chunk size in pixels
pub const NCX: usize = (MW + CH - 1) / CH;

impl Game {
    pub fn spawn(&mut self, owner: usize, prov: usize, size: f32, kind: usize) {
        let id = self.next_id;
        self.next_id += 1;
        self.armies.push(Army { id, owner, kind, size, prov, path: VecDeque::new(), prog: 0.0 });
    }

    fn mark(&mut self, x: usize, y: usize) {
        let k = (y / CH) * NCX + x / CH;
        self.dchunk[k] = true;
        self.dirty = true;
    }

    // paint one small tile (S x S pixels), with darker edges on slot and nation borders
    pub fn paint_cell(&mut self, c: usize) {
        let (cx, cy) = (c % SW, c / SW);
        let sea_col = Color::new(0.08, 0.14, 0.28, 1.0);
        let land = self.cells.land[c] != 0;
        let o = self.cells.own[c];
        let base = if !land {
            sea_col
        } else if self.eco && self.cells.res_kind[c] < 3 {
            crate::resources::res_color(self.cells.res_kind[c], self.cells.res_u[c])
        } else if o == NONE16 {
            Color::new(0.30, 0.31, 0.34, 1.0)
        } else {
            self.roy.players[o as usize].color
        };
        let edge = |me: &Game, n: usize| -> Color {
            if !land || me.cells.land[n] == 0 {
                return base;
            }
            let k = if me.cells.own[n] != o {
                0.38
            } else if !me.eco && me.cells.slot[n] != me.cells.slot[c] {
                0.62
            } else {
                1.0
            };
            Color::new(base.r * k, base.g * k, base.b * k, 1.0)
        };
        let right = if cx + 1 < SW { edge(self, c + 1) } else { base };
        let down = if cy + 1 < SH { edge(self, c + SW) } else { base };
        for dy in 0..S {
            for dx in 0..S {
                let col = if dx == S - 1 { right } else if dy == S - 1 { down } else { base };
                self.img.set_pixel((cx * S + dx) as u32, (cy * S + dy) as u32, col);
            }
        }
        self.mark(cx * S, cy * S);
    }

    // switch the Economy view on or off
    pub fn set_eco(&mut self, on: bool) {
        self.eco = on;
        self.recolor_all();
    }

    // a tile changed: repaint it and the tiles whose edges depend on it
    pub fn repaint_around(&mut self, c: usize) {
        self.paint_cell(c);
        if c % SW > 0 {
            self.paint_cell(c - 1);
        }
        if c >= SW {
            self.paint_cell(c - SW);
        }
    }

    pub fn recolor_all(&mut self) {
        for c in 0..SW * SH {
            self.paint_cell(c);
        }
        self.tex.update(&self.img);
        for d in self.dchunk.iter_mut() {
            *d = false;
        }
        self.dirty = false;
    }

    pub fn flush(&mut self) {
        self.dirty = false;
        let n = self.dchunk.iter().filter(|&&d| d).count();
        if n == 0 {
            return;
        }
        if n > 120 {
            self.tex.update(&self.img);
        } else {
            for k in 0..self.dchunk.len() {
                if !self.dchunk[k] {
                    continue;
                }
                let (x0, y0) = ((k % NCX) * CH, (k / NCX) * CH);
                let (w, h) = (CH.min(MW - x0), CH.min(MH - y0));
                let sub = self.img.sub_image(Rect::new(x0 as f32, y0 as f32, w as f32, h as f32));
                self.tex.update_part(&sub, x0 as i32, y0 as i32, w as i32, h as i32);
            }
        }
        for d in self.dchunk.iter_mut() {
            *d = false;
        }
    }

    // route over water for ships
    pub fn bfs_sea(&self, from: usize, goal: impl Fn(usize) -> bool) -> Option<VecDeque<usize>> {
        let n = self.provs.len();
        let mut prev = vec![usize::MAX; n];
        let mut seen = vec![false; n];
        let mut q = VecDeque::new();
        q.push_back(from);
        seen[from] = true;
        while let Some(u) = q.pop_front() {
            if u != from && goal(u) {
                let mut path = VecDeque::new();
                let mut c = u;
                while c != from {
                    path.push_front(c);
                    c = prev[c];
                }
                return Some(path);
            }
            for &v in &self.provs[u].nadj {
                if !seen[v] && self.provs[v].sea {
                    seen[v] = true;
                    prev[v] = u;
                    q.push_back(v);
                }
            }
        }
        None
    }

    pub fn say(&mut self, s: &str) {
        self.toast = s.to_string();
        self.toast_t = 2.0;
    }

    // a ship is selected: send it to the tapped water slot
    pub fn tap_ship(&mut self, p: usize) -> bool {
        let id = match self.sel_army {
            Some(id) => id,
            None => return false,
        };
        let from = self.armies.iter().find(|a| a.id == id).map(|a| a.prov);
        let f = match from {
            Some(f) => f,
            None => {
                self.sel_army = None;
                return true;
            }
        };
        if f == p {
            self.sel_army = None;
            return true;
        }
        if !self.provs[p].sea {
            self.say("Ships can only sail on water");
            return true;
        }
        match self.bfs_sea(f, |q| q == p) {
            Some(path) => {
                if let Some(a) = self.armies.iter_mut().find(|a| a.id == id) {
                    a.path = path;
                    a.prog = 0.0;
                }
                self.sel_army = None;
            }
            None => self.say("Unreachable"),
        }
        true
    }
}
