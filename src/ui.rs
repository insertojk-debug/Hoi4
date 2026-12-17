use macroquad::prelude::*;

use crate::diplo::{allied, at_war, pending_since, secs_left};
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

fn kind_color(kind: usize) -> Color {
    match kind {
        0 => Color::new(0.30, 0.45, 0.75, 1.0),
        _ => Color::new(0.35, 0.65, 0.40, 1.0),
    }
}

// a troop card: a coloured square with the troop letter; a number when several are together
pub fn draw_card(r: Rect, kind: usize, progress: Option<f32>, ready: bool, count: u32, ghost: bool) {
    let mut col = kind_color(kind);
    if progress.is_some() {
        col = Color::new(col.r * 0.55, col.g * 0.55, col.b * 0.55, 1.0);
    }
    // a ghost card is faded: these troops are away on another frontline
    let (fa, wa) = if ghost { (0.28, 0.5) } else { (1.0, 1.0) };
    let white = Color::new(1.0, 1.0, 1.0, wa);
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(col.r, col.g, col.b, fa));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, if ready { 4.0 } else { 2.0 }, if ready { YELLOW } else { white });
    ctext(KIND_LETTER[kind], r.x + r.w / 2.0, r.y + r.h * 0.42, r.h * 0.55, white);
    if let Some(p) = progress {
        draw_rectangle(r.x + 4.0, r.y + r.h - 12.0, (r.w - 8.0) * p.clamp(0.0, 1.0), 7.0, YELLOW);
        draw_rectangle_lines(r.x + 4.0, r.y + r.h - 12.0, r.w - 8.0, 7.0, 1.0, WHITE);
    } else if ready {
        ctext("READY", r.x + r.w / 2.0, r.y + r.h - 10.0, r.h * 0.2, YELLOW);
    } else if ghost {
        ctext("away", r.x + r.w / 2.0, r.y + r.h - 10.0, r.h * 0.2, Color::new(1.0, 1.0, 1.0, 0.7));
    }
    if count > 1 {
        let (bx, by, br) = (r.x + r.w - r.h * 0.2, r.y + r.h * 0.2, r.h * 0.2);
        draw_circle(bx, by, br, Color::new(0.1, 0.1, 0.15, if ghost { 0.6 } else { 1.0 }));
        draw_circle_lines(bx, by, br, 2.0, white);
        ctext(&format!("{}", count), bx, by, br * 1.4, white);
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
    // a long header is drawn smaller so that it stays inside the panel and the screen
    let hf = l.fs * 0.9 * ((panel.w - l.fs) / (hw - l.fs).max(1.0)).min(1.0);
    ctext(&info.header, panel.x + panel.w / 2.0, panel.y + l.fs * 0.75, hf, WHITE);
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


// ---- the frontlines at the bottom of the screen ----

// your frontlines: one per nation you share a border with, in a steady order
pub fn fronts_list(g: &Game) -> Vec<u16> {
    let mut v = g.roy.nbrs[0].clone();
    v.sort();
    v
}

pub fn tray_rects(l: &Lay, sh: f32, n: usize, scroll: f32) -> Vec<Rect> {
    let s = l.tray - 8.0;
    let y = tray_y(l, sh) + 4.0;
    (0..n).map(|i| Rect::new(8.0 - scroll + i as f32 * (s + 6.0), y, s, s)).collect()
}

pub fn tray_max_scroll(l: &Lay, sw: f32, n: usize) -> f32 {
    let s = l.tray - 8.0;
    (n as f32 * (s + 6.0) + 8.0 - sw).max(0.0)
}

fn status_color(g: &Game, e: usize) -> Color {
    if pending_since(g, 0, e).is_some() {
        Color::new(1.0, 0.6, 0.1, 1.0)
    } else if at_war(g, 0, e) {
        Color::new(1.0, 0.25, 0.25, 1.0)
    } else if allied(g, 0, e) {
        Color::new(0.3, 1.0, 0.4, 1.0)
    } else {
        Color::new(0.85, 0.92, 1.0, 1.0)
    }
}

// the troops standing at a frontline right now (ghosts that are away do not count), as text
fn troops_on(g: &Game, a: usize, b: usize) -> String {
    let v = crate::front::view(g, a, b);
    if v.lent.is_some() {
        "away".to_string()
    } else {
        format!("{}", v.cnt[0] + v.cnt[1])
    }
}

// the tray: one square for each of your frontlines
pub fn draw_tray(g: &Game, l: &Lay, sw: f32, sh: f32, scroll: f32, selected: Option<u16>) {
    let ty = tray_y(l, sh);
    draw_rectangle(0.0, ty, sw, l.tray, Color::new(0.07, 0.08, 0.12, 0.96));
    let list = fronts_list(g);
    if list.is_empty() {
        let hint = if g.roy.started { "No frontlines yet: your land does not touch another nation" } else { "Choose where to start on the map" };
        draw_text(hint, 14.0, ty + l.tray * 0.58, l.fs * 0.85, GRAY);
        return;
    }
    for (i, r) in tray_rects(l, sh, list.len(), scroll).iter().enumerate() {
        if r.x + r.w < 0.0 || r.x > sw {
            continue;
        }
        let e = list[i] as usize;
        let sel = selected == Some(list[i]);
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.13, 0.15, 0.22, 1.0));
        draw_rectangle(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h * 0.14, crate::royale::owner_color(g, e));
        draw_rectangle_lines(r.x, r.y, r.w, r.h, if sel { 5.0 } else { 3.0 }, if sel { WHITE } else { status_color(g, e) });
        ctext(&format!("Bot {}", e), r.x + r.w / 2.0, r.y + r.h * 0.42, l.fs * 0.9, WHITE);
        ctext(&format!("{} vs {}", troops_on(g, 0, e), troops_on(g, e, 0)), r.x + r.w / 2.0, r.y + r.h * 0.74, l.fs * 0.75, Color::new(0.85, 0.9, 0.7, 1.0));
    }
}

const SHOWN_CARDS: usize = 6; // training cards drawn in the panel; the rest are counted

pub struct PanelGeo {
    pub panel: Rect,
    pub plus: Rect, // the "+" beside your troops: train a troop for this frontline
}

pub fn panel_geo(g: &Game, l: &Lay, sw: f32, sh: f32, enemy: usize) -> PanelGeo {
    let cs = l.fs * 2.0;
    let ph = l.fs * 1.6 + (cs + l.fs * 0.9) * 2.0 + l.fs * 0.3;
    let pw = (l.fs * 34.0).min(sw - 16.0);
    let (x0, y0) = (8.0, tray_y(l, sh) - ph - 6.0);
    let v = crate::front::view(g, 0, enemy);
    let n_cards = (0..2).filter(|&k| v.cnt[k] > 0).count() + g.cards.iter().filter(|c| c.enemy as usize == enemy).count().min(SHOWN_CARDS);
    let plus = Rect::new(x0 + l.fs * 4.0 + n_cards as f32 * (cs + 8.0), y0 + l.fs * 1.6, cs, cs);
    PanelGeo { panel: Rect::new(x0, y0, pw, ph), plus }
}

// the selected frontline: your troops (with training ones and a "+"), and the enemy's troops
pub fn draw_panel(g: &Game, l: &Lay, sw: f32, sh: f32, enemy: usize) {
    let gp = panel_geo(g, l, sw, sh, enemy);
    let (p, cs) = (gp.panel, l.fs * 2.0);
    let status = match pending_since(g, 0, enemy) {
        Some(t0) => format!("WAR IN {}s", secs_left(g, t0)),
        None if at_war(g, 0, enemy) => "AT WAR".to_string(),
        None if allied(g, 0, enemy) => "ALLIED".to_string(),
        None => "at peace".to_string(),
    };
    draw_rectangle(p.x, p.y, p.w, p.h, Color::new(0.05, 0.06, 0.1, 0.95));
    draw_rectangle_lines(p.x, p.y, p.w, p.h, 3.0, status_color(g, enemy));
    ctext(&format!("Frontline against Bot {} - {}      Stars {:.0}", enemy, status, g.roy.players[0].stars), p.x + p.w / 2.0, p.y + l.fs * 0.8, l.fs * 0.9, WHITE);
    // you
    let y = p.y + l.fs * 1.6;
    draw_text("You", p.x + 10.0, y + cs * 0.62, l.fs * 0.85, Color::new(0.9, 0.85, 0.6, 1.0));
    let v = crate::front::view(g, 0, enemy);
    let mut x = p.x + l.fs * 4.0;
    for k in 0..2 {
        if v.cnt[k] > 0 {
            draw_card(Rect::new(x, y, cs, cs), k, None, false, v.cnt[k], v.lent.is_some());
            x += cs + 8.0;
        }
    }
    let training: Vec<&Card> = g.cards.iter().filter(|c| c.enemy as usize == enemy).collect();
    for c in training.iter().take(SHOWN_CARDS) {
        draw_card(Rect::new(x, y, cs, cs), c.kind, Some(1.0 - c.left / TRAIN_TIME[c.kind]), false, c.n as u32, false);
        x += cs + 8.0;
    }
    if let Some(dest) = v.lent {
        let note = format!("away: defending vs Bot {}", dest);
        let tw = measure_text(&note, None, (l.fs * 0.75) as u16, 1.0).width;
        draw_text(&note, p.x + p.w - tw - 10.0, y + cs * 0.62, l.fs * 0.75, Color::new(0.9, 0.85, 0.5, 1.0));
    } else if v.guests > 0 {
        let note = format!("+{} from other frontlines", v.guests);
        let tw = measure_text(&note, None, (l.fs * 0.75) as u16, 1.0).width;
        draw_text(&note, p.x + p.w - tw - 10.0, y + cs * 0.62, l.fs * 0.75, Color::new(0.5, 0.95, 0.6, 1.0));
    }
    let can = g.roy.players[0].mil_done > 0;
    let r = gp.plus;
    if training.len() > SHOWN_CARDS {
        let more = format!("+{} more training", training.len() - SHOWN_CARDS);
        draw_text(&more, r.x + r.w + 12.0, r.y + r.h * 0.9, l.fs * 0.65, Color::new(0.8, 0.85, 0.6, 1.0));
    }
    draw_rectangle(r.x, r.y, r.w, r.h, if can { Color::new(0.22, 0.32, 0.5, 1.0) } else { Color::new(0.2, 0.2, 0.23, 1.0) });
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, WHITE);
    ctext("+", r.x + r.w / 2.0, r.y + r.h / 2.0, r.h * 0.85, WHITE);
    if !can {
        draw_text("needs a Military Factory", r.x + r.w + 12.0, r.y + r.h * 0.62, l.fs * 0.75, GRAY);
    }
    // the enemy
    let y2 = y + cs + l.fs * 0.9;
    draw_text("Enemy", p.x + 10.0, y2 + cs * 0.62, l.fs * 0.85, Color::new(0.9, 0.85, 0.6, 1.0));
    let fe = crate::front::view(g, enemy, 0);
    let mut x = p.x + l.fs * 4.0;
    let mut any = false;
    for k in 0..2 {
        if fe.cnt[k] > 0 {
            any = true;
            draw_card(Rect::new(x, y2, cs, cs), k, None, false, fe.cnt[k], fe.lent.is_some());
            x += cs + 8.0;
        }
    }
    if !any {
        draw_text("no troops", x, y2 + cs * 0.62, l.fs * 0.8, GRAY);
    }
}

// look at one of your frontlines: centre the camera on its band, in the map area above the panel
pub fn frame_front(g: &mut Game, l: &Lay, enemy: u16, sw: f32, cam: &mut Vec2, zoom: &mut f32) {
    crate::front::compute_band(g);
    let (mut lo, mut hi) = (vec2(f32::MAX, f32::MAX), vec2(f32::MIN, f32::MIN));
    let mut n = 0;
    for &(c, b) in &g.band {
        if b == enemy {
            let p = g.cells.pos(c as usize);
            lo = lo.min(p);
            hi = hi.max(p);
            n += 1;
        }
    }
    if n == 0 {
        return;
    }
    let panel_h = l.fs * 7.4 + 14.0;
    let view_h = (l.avail_h - panel_h).max(l.avail_h * 0.4);
    let (w, h) = ((hi.x - lo.x).max(60.0), (hi.y - lo.y).max(60.0));
    *zoom = ((sw * 0.8 / w).min(view_h * 0.8 / h) / l.base).clamp(3.0, MAX_ZOOM);
    let scale = l.base * *zoom;
    let center = (lo + hi) / 2.0;
    let vis_mid = l.top + view_h / 2.0;
    let mid = l.top + l.avail_h / 2.0;
    *cam = vec2(center.x, center.y - (vis_mid - mid) / scale);
}


// the title screen; returns true when PLAY was pressed
pub fn title_screen(g: &Game, l: &Lay, sw: f32, sh: f32, mouse: Vec2) -> bool {
    clear_background(Color::new(0.05, 0.05, 0.08, 1.0));
    let sc = (sw / MW as f32).min(sh / MH as f32);
    draw_texture_ex(
        &g.tex,
        sw / 2.0 - MW as f32 * sc / 2.0,
        sh / 2.0 - MH as f32 * sc / 2.0,
        Color::new(0.35, 0.35, 0.4, 1.0),
        DrawTextureParams { dest_size: Some(vec2(MW as f32 * sc, MH as f32 * sc)), ..Default::default() },
    );
    ctext("WORLD CONQUEST", sw / 2.0, sh * 0.2, l.fs * 2.6, WHITE);
    ctext("Pick your capital, build factories, train troops,", sw / 2.0, sh * 0.31, l.fs * 0.9, GRAY);
    ctext("hold your frontlines and outlast 500 rival nations.", sw / 2.0, sh * 0.31 + l.fs * 1.2, l.fs * 0.9, GRAY);
    let (bw, bh) = ((sw * 0.7).min(l.fs * 20.0), l.fs * 3.6);
    let (x, y) = (sw / 2.0 - bw / 2.0, sh * 0.55);
    draw_rectangle(x, y, bw, bh, Color::new(0.2, 0.28, 0.45, 0.95));
    draw_rectangle_lines(x, y, bw, bh, 3.0, Color::new(0.75, 0.8, 0.95, 1.0));
    ctext("PLAY", sw / 2.0, y + bh / 2.0, l.fs * 1.7, WHITE);
    is_mouse_button_pressed(MouseButton::Left) && mouse.x >= x && mouse.x <= x + bw && mouse.y >= y && mouse.y <= y + bh
}

// the box that opens to the right of a frontline's "+": pick a troop as often as you like, close it with the X
pub struct PopupGeo {
    pub popup: Rect,
    pub close: Rect,
    pub items: [Rect; 2],
}

pub fn plus_popup(l: &Lay, sw: f32, gp: &PanelGeo, ax: f32) -> PopupGeo {
    let pw = (l.fs * 13.5).min(sw - 16.0);
    let (tb, bh, gap) = (l.fs * 1.3, l.fs * 2.3, 6.0);
    let ph = tb + 2.0 * bh + 3.0 * gap;
    let x0 = ax.min(sw - pw - 4.0).max(4.0); // stays where it opened, so you can keep tapping the same spot
    let y0 = gp.panel.y + l.fs * 0.3;
    PopupGeo {
        popup: Rect::new(x0, y0, pw, ph),
        close: Rect::new(x0 + pw - tb, y0, tb, tb),
        items: [
            Rect::new(x0 + gap, y0 + tb + gap, pw - 2.0 * gap, bh),
            Rect::new(x0 + gap, y0 + tb + 2.0 * gap + bh, pw - 2.0 * gap, bh),
        ],
    }
}

pub fn draw_plus_popup(g: &Game, l: &Lay, sw: f32, sh: f32, enemy: usize, ax: f32) {
    let gp = panel_geo(g, l, sw, sh, enemy);
    let pg = plus_popup(l, sw, &gp, ax);
    let (mult, prog) = g.streak_state(get_time());
    let p = pg.popup;
    draw_rectangle(p.x, p.y, p.w, p.h, Color::new(0.05, 0.06, 0.1, 0.97));
    draw_rectangle_lines(p.x, p.y, p.w, p.h, 2.0, Color::new(0.6, 0.65, 0.8, 1.0));
    draw_text(&format!("Train   Stars {:.0}", g.roy.players[0].stars), p.x + 10.0, p.y + l.fs * 0.95, l.fs * 0.85, WHITE);
    let c = pg.close;
    // the tap streak: the multiplier and how far it is to the next one
    let mcol = match mult {
        5 => Color::new(1.0, 0.55, 0.1, 1.0),
        2 => YELLOW,
        _ => Color::new(0.75, 0.8, 0.9, 1.0),
    };
    let ml = format!("x{}", mult);
    let mw = measure_text(&ml, None, (l.fs * 0.95) as u16, 1.0).width;
    draw_text(&ml, c.x - mw - 8.0, p.y + l.fs * 0.98, l.fs * 0.95, mcol);
    draw_rectangle(p.x + 6.0, p.y + c.h - 6.0, c.x - p.x - 12.0, 4.0, Color::new(0.2, 0.22, 0.3, 1.0));
    draw_rectangle(p.x + 6.0, p.y + c.h - 6.0, (c.x - p.x - 12.0) * prog, 4.0, mcol);
    draw_rectangle(c.x, c.y, c.w, c.h, Color::new(0.6, 0.15, 0.15, 1.0));
    draw_rectangle_lines(c.x, c.y, c.w, c.h, 2.0, WHITE);
    ctext("X", c.x + c.w / 2.0, c.y + c.h / 2.0, c.h * 0.75, WHITE);
    for (k, r) in pg.items.iter().enumerate() {
        let ok = g.roy.players[0].stars >= STAR_COST[k];
        draw_rectangle(r.x, r.y, r.w, r.h, if ok { Color::new(0.22, 0.30, 0.45, 1.0) } else { Color::new(0.2, 0.2, 0.22, 1.0) });
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(0.75, 0.8, 0.95, 0.8));
        let fg = if ok { WHITE } else { Color::new(0.55, 0.55, 0.58, 1.0) };
        ctext(KIND_NAMES[k], r.x + r.w / 2.0, r.y + r.h * 0.34, l.fs * 0.85, fg);
        let cost = if mult > 1 { format!("{} stars = {} troops", STAR_COST[k] as i32, mult) } else { format!("{} stars", STAR_COST[k] as i32) };
        ctext(&cost, r.x + r.w / 2.0, r.y + r.h * 0.72, l.fs * 0.75, fg);
    }
}
