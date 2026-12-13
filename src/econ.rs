use crate::diplo::{allied, at_war, break_alliance, declare_war, pending_since, propose_alliance, propose_peace, secs_left, WAR_DELAY};
use crate::front::{slot_nations, slot_owner};
use crate::resources::{LEVEL_NAMES, RES_NAMES};
use crate::trade::PRODUCTS;
use crate::game::*;
use crate::world::*;

// Keep tapping a troop in the training box and the troops you get per tap grow: x2, then x5. The price stays the same.
pub const STREAK_GAP: f64 = 1.0; // seconds you may pause between taps before the run is over
pub const STREAK_2X: f64 = 3.0; // seconds of non-stop tapping for x2
pub const STREAK_5X: f64 = 7.0; // ... and for x5

pub fn streak_mult(secs: f64) -> u32 {
    if secs >= STREAK_5X {
        5
    } else if secs >= STREAK_2X {
        2
    } else {
        1
    }
}

pub struct Item {
    pub title: String,
    pub line2: String,
    pub line3: String,
    pub ok: bool,
}

// what a menu shows: a header line and 0-3 buttons
pub struct MenuInfo {
    pub header: String,
    pub items: Vec<Item>,
    pub action: u8, // what the buttons do: 0 build, 2 train ships, 3 diplomacy
}

fn secs(ticks: u32, speed: f32) -> String {
    format!("{:.0}s", ticks as f32 * 0.2 / speed)
}

impl Game {
    // building and training both need you to still hold your capital slot
    pub fn has_capital(&self, o: usize) -> bool {
        let c = self.roy.players[o].capital;
        c != usize::MAX && slot_owner(self, c) == o
    }

    pub fn ships_at(&self, p: usize, owner: usize) -> usize {
        self.armies.iter().filter(|a| a.prov == p && a.owner == owner).count()
    }

    // a factory needs a building slot that only your tiles are on
    pub fn start_build(&mut self, owner: usize, s: usize, kind: usize) -> Result<(), &'static str> {
        if !self.has_capital(owner) {
            return Err("Capital lost - you can't build");
        }
        if self.provs[s].sea {
            return Err("Not a building slot");
        }
        let nations = slot_nations(self, s);
        if nations.len() > 1 {
            return Err("Contested: another nation has tiles in this slot");
        }
        if nations.first().map_or(true, |&n| n as usize != owner) {
            return Err("You hold no tiles in this slot");
        }
        if self.bld[s] != 0 {
            return Err("Something is already built here");
        }
        if kind == 2 && !self.provs[s].coast {
            return Err("A dockyard needs a coastline slot");
        }
        if self.roy.players[owner].stars < BUILD_COST[kind] {
            return Err("Not enough stars");
        }
        self.roy.players[owner].stars -= BUILD_COST[kind];
        self.bld[s] = kind as u8 + 1;
        self.bld_done[s] = self.roy.tick + BUILD_TIME[kind];
        self.bld_owner[s] = owner as u16;
        self.bslots.push(s as u32);
        match kind {
            0 => self.roy.players[owner].civ += 1,
            1 => self.roy.players[owner].mil += 1,
            _ => {}
        }
        Ok(())
    }

    // a ship appears in free water next to a finished dockyard
    pub fn recruit_ship(&mut self, owner: usize, s: usize, kind: usize) -> Result<(), &'static str> {
        if !self.has_capital(owner) {
            return Err("Capital lost - you can't train");
        }
        if self.bld_owner[s] as usize != owner || self.bld[s] != 3 || self.bld_done[s] > self.roy.tick {
            return Err("Needs a finished dockyard");
        }
        let at = match self.provs[s].nadj.iter().copied().find(|&w| self.ships_at(w, owner) < MAX_STACK) {
            Some(w) => w,
            None => return Err("No free water next to the dockyard"),
        };
        if self.roy.players[owner].stars < STAR_COST[kind] {
            return Err("Not enough stars");
        }
        self.roy.players[owner].stars -= STAR_COST[kind];
        self.spawn(owner, at, HP[kind], kind);
        Ok(())
    }

    // the "+" beside a frontline's troops: train a troop that joins that frontline when it is done
    pub fn train_start(&mut self, kind: usize, enemy: usize, n: u32) -> Result<(), &'static str> {
        if !self.has_capital(0) {
            return Err("Capital lost - you can't train");
        }
        if self.roy.players[0].mil_done == 0 {
            return Err("Finish a Military Factory first");
        }
        if !self.roy.borders.contains_key(&(0, enemy as u16)) {
            return Err("No frontline there");
        }
        if self.cards.len() >= MAX_CARDS {
            return Err("The training queue is full");
        }
        if self.roy.players[0].stars < STAR_COST[kind] {
            return Err("Not enough stars");
        }
        self.roy.players[0].stars -= STAR_COST[kind];
        self.cards.push(Card { kind, enemy: enemy as u16, left: TRAIN_TIME[kind], n: n as u16 });
        Ok(())
    }

    // one tap on a troop in the training box: the longer you keep tapping, the more troops each tap makes
    pub fn tap_train(&mut self, kind: usize, enemy: usize, now: f64) -> Result<u32, &'static str> {
        let start = if now - self.streak_last > STREAK_GAP { now } else { self.streak_start };
        let mult = streak_mult(now - start);
        self.train_start(kind, enemy, mult)?;
        self.streak_start = start;
        self.streak_last = now;
        Ok(mult)
    }

    // the current training multiplier and how far it is to the next one (0 to 1)
    pub fn streak_state(&self, now: f64) -> (u32, f32) {
        if now - self.streak_last > STREAK_GAP {
            return (1, 0.0);
        }
        let t = now - self.streak_start;
        let p = if t >= STREAK_5X {
            1.0
        } else if t >= STREAK_2X {
            (t - STREAK_2X) / (STREAK_5X - STREAK_2X)
        } else {
            t / STREAK_2X
        };
        (streak_mult(t), p as f32)
    }

    // what a civilian factory in this slot converts: the resource of the ground and what it becomes
    pub fn ground_text(&self, s: usize) -> String {
        let (k, l) = self.trade.slot_res[s];
        if k > 2 {
            "no resources".to_string()
        } else {
            format!("{} > {} ({})", RES_NAMES[k as usize], PRODUCTS[k as usize], LEVEL_NAMES[l as usize])
        }
    }

    pub fn menu_content(&self, m: &MenuT) -> MenuInfo {
        let speed = SPEEDS[self.speed_i];
        let stars = self.roy.players[0].stars;
        let s = m.slot;
        let mk = |header: String| MenuInfo { header, items: vec![], action: 0 };
        if m.nation != 0 {
            // another nation: diplomacy
            let other = m.nation;
            let (war, ally) = (at_war(self, 0, other), allied(self, 0, other));
            let pend = pending_since(self, 0, other);
            let delay_txt = format!("begins in {}s", (WAR_DELAY as f32 * 0.2 / speed).round() as i32);
            let status = if war {
                "AT WAR".to_string()
            } else if let Some(t0) = pend {
                format!("WAR IN {}s", secs_left(self, t0))
            } else if ally {
                "ALLIED".to_string()
            } else {
                "at peace".to_string()
            };
            let it = |t: &str, l2: &str, ok: bool| Item { title: t.to_string(), line2: l2.to_string(), line3: String::new(), ok };
            return MenuInfo {
                header: format!("Bot {} ({} tiles) - {}", other, self.roy.players[other].land, status),
                items: vec![
                    it("Declare War", if ally { "betray the ally" } else { delay_txt.as_str() }, !war && pend.is_none()),
                    it(if ally { "Break Alliance" } else { "Propose Alliance" }, if ally { "back to peace" } else { "no fighting" }, !war && pend.is_none()),
                    it("Propose Peace", "end the war", war),
                ],
                action: 3,
            };
        }
        let cap = if self.roy.players[0].capital == s { "CAPITAL - " } else { "" };
        if !self.has_capital(0) {
            return mk("Capital lost - you can't build or train".to_string());
        }
        if slot_nations(self, s).len() > 1 {
            return mk(format!("{}Contested slot - tiles of two nations, can't build", cap));
        }
        match self.bld[s] {
            0 => MenuInfo {
                header: format!("{}Build here ({:.0} stars)", cap, stars),
                items: (0..if self.provs[s].coast { 3 } else { 2 })
                    .map(|k| Item {
                        title: BUILD_NAMES[k].to_string(),
                        line2: format!("{} stars", BUILD_COST[k] as i32),
                        line3: match k {
                            0 => self.ground_text(s),
                            1 => "trains troops".to_string(),
                            _ => "trains ships".to_string(),
                        },
                        ok: stars >= BUILD_COST[k],
                    })
                    .collect(),
                action: 0,
            },
            b => {
                let name = BUILD_NAMES[b as usize - 1];
                if self.bld_done[s] > self.roy.tick {
                    return mk(format!("{}{}: ready in {}", cap, name, secs(self.bld_done[s] - self.roy.tick, speed)));
                }
                if b == 1 {
                    return mk(format!("{}{}: {}, {} railway(s) - each trade pays 1 star", cap, name, self.ground_text(s), self.trade.adj[s].len()));
                }
                if b == 2 {
                    return mk(format!("{}{}: troops train faster - press + below", cap, name));
                }
                if !self.provs[s].nadj.iter().any(|&w| self.ships_at(w, 0) < MAX_STACK) {
                    return mk(format!("{}{}: no free water next to it", cap, name));
                }
                MenuInfo {
                    header: format!("{}{} - build ships ({:.0} stars)", cap, name, stars),
                    items: (2..5)
                        .map(|k| Item {
                            title: KIND_NAMES[k].to_string(),
                            line2: format!("{} stars", STAR_COST[k] as i32),
                            line3: ["balanced", "tough, slow", "strong attack"][k - 2].to_string(),
                            ok: stars >= STAR_COST[k],
                        })
                        .collect(),
                    action: 2,
                }
            }
        }
    }

    pub fn menu_pick(&mut self, slot: usize, nation: usize, idx: usize) -> Result<String, &'static str> {
        if nation != 0 {
            let d = nation;
            return match idx {
                0 => {
                    if at_war(self, 0, d) {
                        return Err("Already at war");
                    }
                    if pending_since(self, 0, d).is_some() {
                        return Err("War is already declared");
                    }
                    declare_war(self, 0, d);
                    Ok(format!("War declared on Bot {} - it begins in {}s", d, secs_left(self, self.roy.tick)))
                }
                1 => {
                    if allied(self, 0, d) {
                        break_alliance(self, 0, d);
                        return Ok(format!("Alliance with Bot {} ended", d));
                    }
                    if at_war(self, 0, d) {
                        return Err("Make peace first");
                    }
                    if pending_since(self, 0, d).is_some() {
                        return Err("War is about to begin");
                    }
                    if propose_alliance(self, 0, d) {
                        Ok(format!("Bot {} accepted your alliance", d))
                    } else {
                        Ok(format!("Bot {} refused the alliance", d))
                    }
                }
                _ => {
                    if !at_war(self, 0, d) {
                        return Err("You are not at war");
                    }
                    if propose_peace(self, 0, d) {
                        Ok(format!("Bot {} accepted peace", d))
                    } else {
                        Ok(format!("Bot {} refused peace", d))
                    }
                }
            };
        }
        let m = MenuT { slot, nation: 0, anchor: macroquad::prelude::vec2(0.0, 0.0) };
        match self.menu_content(&m).action {
            2 => {
                self.recruit_ship(0, slot, idx + 2)?;
                Ok(format!("{} trained", KIND_NAMES[idx + 2]))
            }
            _ => {
                self.start_build(0, slot, idx)?;
                Ok(format!("{} started", BUILD_NAMES[idx]))
            }
        }
    }
}
