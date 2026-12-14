use macroquad::prelude::*;

use crate::game::*;
use crate::resources::{res_color, LEVEL_NAMES, RES_NAMES};
use crate::royale::owner_color;
use crate::trade::{PRODUCTS, TRAIN_SPEED};
use crate::ui::{ctext, Lay};
use crate::world::*;

// ---- the Economy button: a circle on the right side of the screen ----
pub fn eco_btn(l: &Lay, sw: f32) -> (Vec2, f32) {
    let r = l.fs * 1.5;
    (vec2(sw - r - 10.0, l.top + l.avail_h * 0.88), r)
}

pub fn draw_eco(g: &Game, l: &Lay, sw: f32) {
    let (c, r) = eco_btn(l, sw);
    let on = g.eco;
    draw_circle(c.x, c.y, r, if on { Color::new(0.95, 0.7, 0.15, 1.0) } else { Color::new(0.15, 0.2, 0.32, 0.95) });
    draw_circle_lines(c.x, c.y, r, 3.0, WHITE);
    ctext("ECO", c.x, c.y, r * 0.62, if on { BLACK } else { WHITE });
    if !on {
        return;
    }
    // what the colours mean: three shades for each resource, from low to high
    let (w, rh) = (l.fs * 13.5, l.fs * 0.95);
    let h = rh * 4.0 + 8.0;
    let (x0, y0) = (sw - w - 10.0, c.y - r - 8.0 - h);
    draw_rectangle(x0, y0, w, h, Color::new(0.05, 0.06, 0.1, 0.9));
    draw_rectangle_lines(x0, y0, w, h, 2.0, Color::new(0.6, 0.65, 0.8, 1.0));
    draw_text("Natural resources", x0 + 8.0, y0 + rh * 0.8, l.fs * 0.75, WHITE);
    for k in 0..3 {
        let y = y0 + 4.0 + rh * (k as f32 + 1.0);
        draw_text(&format!("{} > {}", RES_NAMES[k], PRODUCTS[k]), x0 + 8.0, y + rh * 0.75, l.fs * 0.8, WHITE);
        let (bx, bw) = (x0 + l.fs * 6.0, w - l.fs * 6.0 - 8.0);
        for s in 0..3 {
            let col = res_color(k as u8, s as u8);
            let sx = bx + bw / 3.0 * s as f32;
            draw_rectangle(sx, y + 3.0, bw / 3.0, rh - 6.0, col);
            let dark = col.r * 0.3 + col.g * 0.59 + col.b * 0.11 < 0.58;
            ctext(LEVEL_NAMES[s], sx + bw / 6.0, y + rh / 2.0, l.fs * 0.5, if dark { WHITE } else { BLACK });
        }
        draw_rectangle_lines(bx, y + 3.0, bw, rh - 6.0, 1.5, WHITE);
    }
}

// ---- railways and trains ----

// the tracks between civilian factories; one under construction is drawn only as far as it has got
pub fn draw_rails(g: &Game, l: &Lay, sw: f32, ty: f32, to_screen: &dyn Fn(Vec2) -> Vec2, scale: f32) {
    let tile = S as f32 * scale;
    let all = tile >= 2.5; // other nations' railways only when zoomed in
    let w = (tile * 0.7).clamp(1.5, 6.0);
    let m = 250.0;
    for r in g.trade.rails.values() {
        if r.owner != 0 && !all {
            continue;
        }
        let pa = to_screen(g.provs[r.a as usize].pos);
        let pb = to_screen(g.provs[r.b as usize].pos);
        if pa.x.max(pb.x) < -m || pa.x.min(pb.x) > sw + m || pa.y.max(pb.y) < l.top - m || pa.y.min(pb.y) > ty + m {
            continue;
        }
        let n = r.path.len();
        if n < 2 {
            continue;
        }
        let built = ((r.built / r.need).min(1.0) * (n - 1) as f32) as usize;
        let mut prev = to_screen(g.cells.pos(r.path[0] as usize));
        for i in 1..n {
            let p = to_screen(g.cells.pos(r.path[i] as usize));
            if i <= built {
                draw_line(prev.x, prev.y, p.x, p.y, w, Color::new(0.2, 0.13, 0.08, 1.0));
                draw_line(prev.x, prev.y, p.x, p.y, w * 0.4, Color::new(0.95, 0.9, 0.75, 1.0));
            } else {
                draw_line(prev.x, prev.y, p.x, p.y, (w * 0.5).max(1.0), Color::new(0.95, 0.9, 0.75, 0.35));
            }
            prev = p;
        }
    }
}

// the trains: a coloured wagon for the goods it carries and, for yours, the seconds until it arrives
pub fn draw_trains(g: &Game, l: &Lay, sw: f32, ty: f32, to_screen: &dyn Fn(Vec2) -> Vec2, scale: f32) {
    let tile = S as f32 * scale;
    let all = tile >= 2.5;
    let size = (tile * 1.5).clamp(6.0, 14.0);
    for t in &g.trade.trains {
        if t.owner != 0 && !all {
            continue;
        }
        let r = match g.trade.rails.get(&t.rail) {
            Some(r) => r,
            None => continue,
        };
        let n = r.path.len();
        if n < 2 {
            continue;
        }
        let last = (n - 1) as f32;
        let p = (if t.fwd { t.pos } else { last - t.pos }).clamp(0.0, last - 0.001);
        let i = p.floor() as usize;
        let f = p - i as f32;
        let a = to_screen(g.cells.pos(r.path[i] as usize));
        let b = to_screen(g.cells.pos(r.path[i + 1] as usize));
        let c = a + (b - a) * f;
        if c.x < -size || c.x > sw + size || c.y < l.top - size || c.y > ty + size {
            continue;
        }
        let col = res_color(t.kind, 2);
        draw_rectangle(c.x - size / 2.0, c.y - size * 0.35, size, size * 0.7, col);
        draw_rectangle_lines(c.x - size / 2.0, c.y - size * 0.35, size, size * 0.7, 2.0, WHITE);
        if t.owner == 0 {
            let secs = ((last - t.pos).max(0.0) / TRAIN_SPEED * 0.2 / SPEEDS[g.speed_i]).ceil() as i32;
            let txt = format!("{}s", secs);
            draw_text(&txt, c.x - size * 0.45 + 1.0, c.y - size * 0.55 + 1.0, l.fs * 0.6, BLACK);
            draw_text(&txt, c.x - size * 0.45, c.y - size * 0.55, l.fs * 0.6, WHITE);
        }
    }
}

// the buildings of each Civilian Investment (Local Government, Extractor, Refinery, Station) and the roads between them
pub fn draw_invest(g: &Game, l: &Lay, sw: f32, ty: f32, to_screen: &dyn Fn(Vec2) -> Vec2, scale: f32) {
    let tile = S as f32 * scale;
    if tile < 4.0 {
        return; // too far away to see them
    }
    let t = g.roy.tick;
    let size = (tile * 1.5).clamp(6.0, 18.0);
    let w = (tile * 0.5).clamp(1.5, 5.0);
    const COLS: [[f32; 3]; 4] = [[0.92, 0.92, 0.96], [0.55, 0.38, 0.22], [0.85, 0.40, 0.15], [0.30, 0.50, 0.85]];
    const LET: [&str; 4] = ["G", "E", "R", "T"];
    for (s, inv) in g.trade.inv.iter().enumerate() {
        let inv = match inv {
            Some(i) => i,
            None => continue,
        };
        let p0 = to_screen(g.cells.pos(inv.cells[0] as usize));
        if p0.x < -150.0 || p0.x > sw + 150.0 || p0.y < l.top - 150.0 || p0.y > ty + 150.0 {
            continue;
        }
        let at = |c: u32| to_screen(g.cells.pos(c as usize));
        for r in inv.road.iter() {
            let n = r.path.len();
            if n < 2 {
                continue;
            }
            let built = if r.need <= 0.0 { n - 1 } else { ((r.built(t) / r.need).clamp(0.0, 1.0) * (n - 1) as f32) as usize };
            let started = t >= r.start;
            let mut prev = at(r.path[0]);
            for i in 1..n {
                let p = at(r.path[i]);
                if started && i <= built {
                    draw_line(prev.x, prev.y, p.x, p.y, w, Color::new(0.62, 0.58, 0.52, 1.0));
                } else {
                    draw_line(prev.x, prev.y, p.x, p.y, w * 0.6, Color::new(0.62, 0.58, 0.52, 0.3));
                }
                prev = p;
            }
        }
        let kind = g.trade.slot_res[s].0.min(2);
        for c in &inv.cargo {
            let r = &inv.road[c.road as usize];
            let n = r.path.len();
            if n < 2 {
                continue;
            }
            let p = c.pos.clamp(0.0, (n - 1) as f32 - 0.001);
            let i = p.floor() as usize;
            let (a, b) = (at(r.path[i]), at(r.path[i + 1]));
            let pt = a + (b - a) * (p - i as f32);
            // raw material is pale, finished goods are strong
            draw_circle(pt.x, pt.y, (tile * 0.55).clamp(2.0, 5.0), res_color(kind, if c.road == 0 { 0 } else { 2 }));
            draw_circle_lines(pt.x, pt.y, (tile * 0.55).clamp(2.0, 5.0), 1.0, WHITE);
        }
        let out = owner_color(g, g.bld_owner[s] as usize);
        for b in 0..4 {
            let c = at(inv.cells[b]);
            let r = Rect::new(c.x - size / 2.0, c.y - size / 2.0, size, size);
            if t >= inv.done[b] {
                let k = COLS[b];
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(k[0], k[1], k[2], 1.0));
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, out);
                let dark = b == 0;
                ctext(LET[b], c.x, c.y, size * 0.75, if dark { BLACK } else { WHITE });
            } else {
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.5, Color::new(1.0, 1.0, 1.0, 0.35)); // not built yet
            }
        }
    }
}
