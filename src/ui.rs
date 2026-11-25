use macroquad::prelude::*;

use crate::diplo::{allied, at_war};
use crate::game::*;
use crate::world::*;

// bottom bar: PLAY/PAUSE, SPEED, ZOOM+, ZOOM-
pub const BW: [f32; 4] = [1.4, 1.4, 0.8, 0.8];

pub struct Lay {
    pub fs: f32,
    pub top: f32,
    pub bar: f32,
    pub tray: f32, // the strip with the "+" square and the troop cards
    pub base: f32,
    pub avail_h: f32,
}

pub fn layout() -> Lay {
    let sw = screen_width();
    let sh = screen_height();
    let fs = (sh / 24.0).clamp(14.0, 48.0);
    let top = fs * 1.8;
    let bar = fs * 3.2;
    let tray = fs * 3.6;
    let avail_h = (sh - top - bar - tray).max(1.0);
    let base = (sw / MW as f32).min(avail_h / MH as f32);
    Lay { fs, top, bar, tray, base, avail_h }
}

pub fn ctext(t: &str, cx: f32, cy: f32, fs: f32, col: Color) {
    let d = measure_text(t, None, fs as u16, 1.0);
    draw_text(t, cx - d.width / 2.0, cy + d.height / 2.0, fs, col);
}

pub fn button_x(sw: f32, i: usize) -> (f32, f32) {
    let total: f32 = BW.iter().sum();
    let x: f32 = BW[..i].iter().sum::<f32>() / total * sw;
    (x, BW[i] / total * sw)
}

pub fn tray_y(l: &Lay, sh: f32) -> f32 {
    sh - l.bar - l.tray
}

// the "+" square and the cards, left to right
pub fn tray_rects(l: &Lay, sh: f32, n: usize) -> (Rect, Vec<Rect>) {
    let s = l.tray - 8.0;
    let y = tray_y(l, sh) + 4.0;
    let plus = Rect::new(8.0, y, s, s);
    let cards = (0..n).map(|i| Rect::new(8.0 + (i as f32 + 1.0) * (s + 6.0), y, s, s)).collect();
    (plus, cards)
}

// the three troops you can choose after pressing "+"
pub fn plus_menu(l: &Lay, sw: f32, sh: f32) -> (Rect, Vec<Rect>) {
    let bw = (l.fs * 5.6).min((sw - 40.0) / 3.3);
    let bh = l.fs * 3.2;
    let gap = l.fs * 0.35;
    let pw = 3.0 * bw + 2.0 * gap + 2.0 * gap;
    let ph = bh + gap * 2.0 + l.fs * 1.2;
    let x0 = 8.0;
    let y0 = tray_y(l, sh) - ph - 6.0;
    let panel = Rect::new(x0, y0, pw, ph);
    let items = (0..3).map(|k| Rect::new(x0 + gap * 2.0 + k as f32 * (bw + gap), y0 + l.fs * 1.2, bw, bh)).collect();
    (panel, items)
}

fn kind_color(kind: usize) -> Color {
    match kind {
        0 => Color::new(0.30, 0.45, 0.75, 1.0),
        1 => Color::new(0.75, 0.45, 0.25, 1.0),
        _ => Color::new(0.35, 0.65, 0.40, 1.0),
    }
}

// a troop card: a coloured square with the troop letter; a number when several are together
pub fn draw_card(r: Rect, kind: usize, progress: Option<f32>, ready: bool, count: u32) {
    let mut col = kind_color(kind);
    if progress.is_some() {
        col = Color::new(col.r * 0.55, col.g * 0.55, col.b * 0.55, 1.0);
    }
    draw_rectangle(r.x, r.y, r.w, r.h, col);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, if ready { 4.0 } else { 2.0 }, if ready { YELLOW } else { WHITE });
    ctext(KIND_LETTER[kind], r.x + r.w / 2.0, r.y + r.h * 0.42, r.h * 0.55, WHITE);
    if let Some(p) = progress {
        draw_rectangle(r.x + 4.0, r.y + r.h - 12.0, (r.w - 8.0) * p.clamp(0.0, 1.0), 7.0, YELLOW);
        draw_rectangle_lines(r.x + 4.0, r.y + r.h - 12.0, r.w - 8.0, 7.0, 1.0, WHITE);
    } else if ready {
        ctext("READY", r.x + r.w / 2.0, r.y + r.h - 10.0, r.h * 0.2, YELLOW);
    }
    if count > 1 {
        let (bx, by, br) = (r.x + r.w - r.h * 0.2, r.y + r.h * 0.2, r.h * 0.2);
        draw_circle(bx, by, br, Color::new(0.1, 0.1, 0.15, 1.0));
        draw_circle_lines(bx, by, br, 2.0, WHITE);
        ctext(&format!("{}", count), bx, by, br * 1.4, WHITE);
    }
}

// the build / diplomacy menu: a panel with a header and up to three buttons, placed next to a spot
pub fn menu_layout(l: &Lay, sw: f32, sh: f32, anchor: Vec2, n: usize, header_w: f32) -> (Rect, Vec<Rect>) {
    let bw = (l.fs * 6.6).min((sw - 40.0) / 3.3);
    let bh = l.fs * 3.6;
    let gap = l.fs * 0.35;
    let hh = l.fs * 1.5;
    let items_w = if n > 0 { n as f32 * bw + (n as f32 - 1.0) * gap } else { 0.0 };
    let pw = (items_w.max(header_w) + gap * 2.0).min(sw - 8.0);
    let ph = hh + if n > 0 { bh + gap } else { 0.0 } + gap * 0.5;
    let x0 = (anchor.x - pw / 2.0).clamp(4.0, (sw - pw - 4.0).max(4.0));
    let mut y0 = anchor.y - ph - l.fs * 1.2;
    if y0 < l.top + 4.0 {
        y0 = anchor.y + l.fs * 1.2;
    }
    let ymax = (sh - l.bar - l.tray - ph - 4.0).max(l.top + 4.0);
    y0 = y0.clamp(l.top + 4.0, ymax);
    let panel = Rect::new(x0, y0, pw, ph);
    let start = x0 + (pw - items_w) / 2.0;
    let items = (0..n).map(|k| Rect::new(start + k as f32 * (bw + gap), y0 + hh, bw, bh)).collect();
    (panel, items)
}

// ships: where each ship's box is drawn (up to three side by side on a water slot)
pub fn ship_rects(g: &Game, to_screen: &dyn Fn(Vec2) -> Vec2, scale: f32, fs: f32, sw: f32, sh: f32, top: f32) -> Vec<(usize, Rect)> {
    let mut n_at = vec![0u8; g.provs.len()];
    for a in &g.armies {
        n_at[a.prov] = n_at[a.prov].saturating_add(1);
    }
    let mut k_at = vec![0u8; g.provs.len()];
    let mut out = Vec::new();
    for (i, a) in g.armies.iter().enumerate() {
        let k = k_at[a.prov] as usize;
        k_at[a.prov] = k_at[a.prov].saturating_add(1);
        if k >= 6 {
            continue;
        }
        let cell = g.provs[a.prov].sp * scale;
        let bw = (cell * 0.6).clamp(fs * 0.9, fs * 2.2);
        let bh = bw * 0.75;
        let c = to_screen(g.provs[a.prov].pos);
        if c.x < -bw * 4.0 || c.x > sw + bw * 4.0 || c.y < top - bh || c.y > sh + bh {
            continue;
        }
        let n = n_at[a.prov].min(6) as f32;
        let total = n * bw + (n - 1.0) * 3.0;
        out.push((i, Rect::new(c.x - total / 2.0 + k as f32 * (bw + 3.0), c.y + cell * 0.08, bw, bh)));
    }
    out
}

// the frontline panel: your troops and the enemy's, as cards side by side
pub fn draw_front_panel(g: &Game, l: &Lay, sw: f32, sh: f32, enemy: usize, at: Vec2) {
    let status = if at_war(g, 0, enemy) { "AT WAR" } else if allied(g, 0, enemy) { "ALLIED" } else { "at peace" };
    let cs = l.fs * 2.4;
    let ph = l.fs * 1.6 + (cs + l.fs * 1.3) * 2.0 + l.fs * 0.5;
    let pw = (l.fs * 22.0).min(sw - 8.0);
    let x0 = (at.x - pw / 2.0).clamp(4.0, (sw - pw - 4.0).max(4.0));
    let y0 = (at.y - ph - l.fs).clamp(l.top + 4.0, (sh - l.bar - l.tray - ph - 4.0).max(l.top + 4.0));
    draw_rectangle(x0, y0, pw, ph, Color::new(0.05, 0.06, 0.1, 0.94));
    draw_rectangle_lines(x0, y0, pw, ph, 2.0, Color::new(0.6, 0.65, 0.8, 1.0));
    ctext(&format!("Frontline against Bot {} - {}", enemy, status), x0 + pw / 2.0, y0 + l.fs * 0.8, l.fs * 0.9, WHITE);
    for (row, (label, key)) in [("You", (0u16, enemy as u16)), ("Enemy", (enemy as u16, 0u16))].iter().enumerate() {
        let y = y0 + l.fs * 1.6 + row as f32 * (cs + l.fs * 1.3);
        draw_text(label, x0 + 10.0, y + cs * 0.55, l.fs * 0.85, Color::new(0.9, 0.85, 0.6, 1.0));
        let f = g.roy.fronts.get(key).copied().unwrap_or_default();
        let mut x = x0 + l.fs * 4.2;
        let mut any = false;
        for k in 0..3 {
            if f.cnt[k] > 0 {
                any = true;
                draw_card(Rect::new(x, y, cs, cs), k, None, false, f.cnt[k] as u32);
                x += cs + 8.0;
            }
        }
        if !any {
            draw_text("no troops", x, y + cs * 0.55, l.fs * 0.8, GRAY);
        }
    }
}

// the build / diplomacy menu next to a spot on the map
pub fn draw_menu(g: &Game, l: &Lay, sw: f32, sh: f32, anchor: Vec2) {
    let m = match &g.menu {
        Some(m) => m,
        None => return,
    };
    let info = g.menu_content(m);
    let hw = measure_text(&info.header, None, (l.fs * 0.9) as u16, 1.0).width + l.fs;
    let (panel, items) = menu_layout(l, sw, sh, anchor, info.items.len(), hw);
    draw_rectangle(panel.x, panel.y, panel.w, panel.h, Color::new(0.05, 0.06, 0.1, 0.94));
    draw_rectangle_lines(panel.x, panel.y, panel.w, panel.h, 2.0, Color::new(0.6, 0.65, 0.8, 1.0));
    ctext(&info.header, panel.x + panel.w / 2.0, panel.y + l.fs * 0.75, l.fs * 0.9, WHITE);
    for (k, r) in items.iter().enumerate() {
        let it = &info.items[k];
        let bg = if it.ok { Color::new(0.22, 0.30, 0.45, 1.0) } else { Color::new(0.20, 0.20, 0.22, 1.0) };
        let fg = if it.ok { WHITE } else { Color::new(0.55, 0.55, 0.58, 1.0) };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(0.75, 0.8, 0.95, 0.8));
        ctext(&it.title, r.x + r.w / 2.0, r.y + r.h * 0.28, l.fs * 0.8, fg);
        ctext(&it.line2, r.x + r.w / 2.0, r.y + r.h * 0.58, l.fs * 0.75, fg);
        ctext(&it.line3, r.x + r.w / 2.0, r.y + r.h * 0.82, l.fs * 0.6, Color::new(0.8, 0.85, 0.6, if it.ok { 1.0 } else { 0.5 }));
    }
}

// the tray: "+" to train a troop, and the cards of troops in training
pub fn draw_tray(g: &Game, l: &Lay, sw: f32, sh: f32, drag: Option<usize>, plus_open: bool) {
    let ty = tray_y(l, sh);
    draw_rectangle(0.0, ty, sw, l.tray, Color::new(0.07, 0.08, 0.12, 0.96));
    let (plus_r, card_r) = tray_rects(l, sh, g.cards.len());
    let can_train = g.roy.started && g.roy.players[0].mil_done > 0;
    draw_rectangle(plus_r.x, plus_r.y, plus_r.w, plus_r.h, if can_train { Color::new(0.22, 0.32, 0.5, 1.0) } else { Color::new(0.2, 0.2, 0.23, 1.0) });
    draw_rectangle_lines(plus_r.x, plus_r.y, plus_r.w, plus_r.h, 2.0, WHITE);
    ctext("+", plus_r.x + plus_r.w / 2.0, plus_r.y + plus_r.h / 2.0, plus_r.h * 0.8, WHITE);
    for (i, r) in card_r.iter().enumerate() {
        if drag == Some(i) {
            continue;
        }
        let c = &g.cards[i];
        let p = 1.0 - c.left / TRAIN_TIME[c.kind];
        draw_card(*r, c.kind, if c.left > 0.0 { Some(p) } else { None }, c.left <= 0.0, 1);
    }
    if g.roy.started && !can_train && g.cards.is_empty() {
        draw_text("Build a Military Factory, then press + to train troops", plus_r.x + plus_r.w + 14.0, plus_r.y + plus_r.h * 0.58, l.fs * 0.8, GRAY);
    } else if g.cards.iter().any(|c| c.left <= 0.0) && drag.is_none() {
        draw_text("Drag a ready card onto a frontline", card_r.last().map_or(0.0, |r| r.x + r.w) + 14.0, plus_r.y + plus_r.h * 0.58, l.fs * 0.8, YELLOW);
    }
    if plus_open {
        let (panel, items) = plus_menu(l, sw, sh);
        draw_rectangle(panel.x, panel.y, panel.w, panel.h, Color::new(0.05, 0.06, 0.1, 0.95));
        draw_rectangle_lines(panel.x, panel.y, panel.w, panel.h, 2.0, Color::new(0.6, 0.65, 0.8, 1.0));
        ctext(&format!("Train a troop ({:.0} stars)", g.roy.players[0].stars), panel.x + panel.w / 2.0, panel.y + l.fs * 0.65, l.fs * 0.85, WHITE);
        for (k, r) in items.iter().enumerate() {
            let ok = g.roy.players[0].stars >= STAR_COST[k];
            draw_rectangle(r.x, r.y, r.w, r.h, if ok { Color::new(0.22, 0.30, 0.45, 1.0) } else { Color::new(0.2, 0.2, 0.22, 1.0) });
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(0.75, 0.8, 0.95, 0.8));
            let fg = if ok { WHITE } else { Color::new(0.55, 0.55, 0.58, 1.0) };
            ctext(KIND_NAMES[k], r.x + r.w / 2.0, r.y + r.h * 0.35, l.fs * 0.85, fg);
            ctext(&format!("{} stars", STAR_COST[k] as i32), r.x + r.w / 2.0, r.y + r.h * 0.7, l.fs * 0.75, fg);
        }
    }
}
