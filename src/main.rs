use macroquad::prelude::*;

mod ai;
mod diplo;
mod econ;
mod front;
mod game;
mod maplay;
mod gen;
mod geo;
mod resources;
mod royale;
mod trade;
mod ui;
mod units;
mod world;

use diplo::{allied, at_war};
use game::*;
use maplay::*;
use ui::*;
use world::*;

fn conf() -> Conf {
    Conf {
        window_title: "World Conquest".to_string(),
        window_width: 1280,
        window_height: 720,
        ..Default::default()
    }
}

#[macroquad::main(conf)]
async fn main() {
    // show a message first: building the world takes a moment
    clear_background(Color::new(0.05, 0.05, 0.08, 1.0));
    ctext("Generating the world...", screen_width() / 2.0, screen_height() / 2.0, (screen_height() / 14.0).clamp(18.0, 60.0), WHITE);
    next_frame().await;
    let mut g = Game::new();
    royale::init(&mut g);
    let mut screen = 0u8; // 0 = title, 1 = playing
    let mut cam = vec2(MW as f32 / 2.0, MH as f32 / 2.0);
    let mut zoom = 1.0f32;
    let mut press: Option<(Vec2, Vec2)> = None;
    let mut moved = false;
    let mut pinch_prev: Option<f32> = None;
    let mut tray_scroll = 0.0f32; // the frontline squares can be scrolled sideways
    let mut tray_press: Option<(f32, f32, bool)> = None; // finger start x, scroll at start, moved
    let mut plus_open = false; // the troop choice after pressing a frontline's +
    let mut plus_ax = 0.0f32; // where that box opened, so it stays put while you tap
    let mut lb_page = 0usize; // the leaderboard page: stars per second, land or troops
    let mut lb_press: Option<f32> = None; // where a finger went down on the leaderboard
    loop {
        let l = layout();
        let sw = screen_width();
        let sh = screen_height();
        let dt = get_frame_time();
        let mid_y = l.top + l.avail_h / 2.0;
        let (mx, my) = mouse_position();
        let mouse = vec2(mx, my);
        let ty = tray_y(&l, sh);

        // ---- title screen ----
        if screen == 0 {
            if title_screen(&g, &l, sw, sh, mouse) {
                royale::init(&mut g);
                cam = vec2(MW as f32 / 2.0, MH as f32 / 2.0);
                zoom = 1.0;
                press = None;
                tray_press = None;
                tray_scroll = 0.0;
                plus_open = false;
                screen = 1;
            }
            next_frame().await;
            continue;
        }

        let scale = l.base * zoom;
        let to_screen = move |p: Vec2| vec2(sw / 2.0 + (p.x - cam.x) * scale, mid_y + (p.y - cam.y) * scale);
        // the nearest piece of your frontline to a screen position
        let near_band = |g: &Game, at: Vec2, max: f32| -> Option<(usize, u16)> {
            let mut best: Option<(f32, usize, u16)> = None;
            for &(c, b) in &g.band {
                let p = to_screen(g.cells.pos(c as usize));
                let d = p.distance(at);
                if d <= max && best.map_or(true, |x| d < x.0) {
                    best = Some((d, c as usize, b));
                }
            }
            best.map(|x| (x.1, x.2))
        };

        // ---- input ----
        let (_, wy) = mouse_wheel();
        if wy != 0.0 {
            zoom = (zoom * (1.0 + 0.1 * wy.signum())).clamp(1.0, 24.0);
        }
        let ts = touches();
        if ts.len() >= 2 {
            let d = ts[0].position.distance(ts[1].position);
            if let Some(pd) = pinch_prev {
                if pd > 1.0 {
                    zoom = (zoom * d / pd).clamp(1.0, 24.0);
                }
            }
            pinch_prev = Some(d);
            press = None;
        } else {
            pinch_prev = None;
            if is_mouse_button_pressed(MouseButton::Left) {
                let geo = g.panel.map(|(e, _)| panel_geo(&g, &l, sw, sh, e as usize));
                let pm = geo.as_ref().map(|gp| plus_popup(&l, sw, gp, plus_ax));
                let menu_geo = g.menu.as_ref().map(|m| {
                    let info = g.menu_content(m);
                    let hw = measure_text(&info.header, None, (l.fs * 0.9) as u16, 1.0).width + l.fs;
                    let (panel, items) = menu_layout(&l, sw, sh, to_screen(m.anchor), info.items.len(), hw);
                    (m.slot, m.nation, panel, items)
                });
                if g.roy.over.is_some() {
                    screen = 0;
                } else if mouse.distance(eco_btn(&l, sw).0) <= eco_btn(&l, sw).1 {
                    g.set_eco(!g.eco); // the Economy view on or off
                } else if plus_open && pm.as_ref().map_or(false, |p| p.popup.contains(mouse)) {
                    // the troop box stays open so you can keep tapping; only the X closes it
                    let p = pm.unwrap();
                    let enemy = g.panel.map_or(0, |p| p.0 as usize);
                    if p.close.contains(mouse) {
                        plus_open = false;
                    } else {
                        for (k, r) in p.items.iter().enumerate() {
                            if r.contains(mouse) {
                                match g.tap_train(k, enemy, get_time()) {
                                    Ok(mult) => g.say(&format!("Training {} x{}", KIND_NAMES[k], mult)),
                                    Err(e) => g.say(e),
                                }
                            }
                        }
                    }
                } else if menu_geo.as_ref().map_or(false, |m| m.2.contains(mouse)) {
                    let (slot, nation, _, items) = menu_geo.unwrap();
                    for (k, r) in items.iter().enumerate() {
                        if r.contains(mouse) {
                            match g.menu_pick(slot, nation, k) {
                                Ok(msg) => {
                                    g.say(&msg);
                                    g.menu = None;
                                }
                                Err(e) => g.say(e),
                            }
                        }
                    }
                } else if geo.as_ref().map_or(false, |gp| gp.panel.contains(mouse)) {
                    // inside the frontline panel: the "+" asks which troop to train
                    let gp = geo.unwrap();
                    if gp.plus.contains(mouse) {
                        plus_open = !plus_open;
                        plus_ax = gp.plus.x + gp.plus.w + 10.0;
                    }
                } else if my > ty && my < sh - l.bar {
                    g.menu = None;
                    plus_open = false;
                    tray_press = Some((mx, tray_scroll, false));
                } else if my > sh - l.bar {
                    g.menu = None;
                    plus_open = false;
                    let mut bi = 0;
                    for i in 0..4 {
                        let (x, w) = button_x(sw, i);
                        if mx >= x && mx < x + w {
                            bi = i;
                        }
                    }
                    match bi {
                        0 => g.paused = !g.paused,
                        1 => g.speed_i = (g.speed_i + 1) % SPEEDS.len(),
                        2 => zoom = (zoom * 1.4).clamp(1.0, 24.0),
                        _ => zoom = (zoom / 1.4).clamp(1.0, 24.0),
                    }
                } else if g.roy.started && royale::lb_rect(l.fs, l.top, sw).contains(mouse) {
                    lb_press = Some(mx); // swipe the leaderboard to change its page
                } else if my > l.top {
                    plus_open = false;
                    press = Some((mouse, cam));
                    moved = false;
                }
            }
            // the frontline squares: drag sideways to scroll, tap one to look at that frontline
            if let Some(sx) = lb_press {
                if is_mouse_button_released(MouseButton::Left) {
                    lb_press = None;
                    let dx = mx - sx;
                    if dx < -l.fs * 1.0 {
                        lb_page = (lb_page + 1) % 3; // swipe left: next page
                    } else if dx > l.fs * 1.0 {
                        lb_page = (lb_page + 2) % 3; // swipe right: previous page
                    } else {
                        lb_page = (lb_page + 1) % 3; // a tap also turns the page
                    }
                }
            } else if let Some((sx, s0, mv)) = tray_press {
                if is_mouse_button_down(MouseButton::Left) {
                    let dx = mx - sx;
                    let mv2 = mv || dx.abs() > l.fs * 0.4;
                    tray_press = Some((sx, s0, mv2));
                    if mv2 {
                        tray_scroll = (s0 - dx).clamp(0.0, tray_max_scroll(&l, sw, fronts_list(&g).len()));
                    }
                }
                if is_mouse_button_released(MouseButton::Left) {
                    let was_scroll = tray_press.map_or(false, |t| t.2);
                    tray_press = None;
                    if !was_scroll {
                        let fl = fronts_list(&g);
                        for (i, r) in tray_rects(&l, sh, fl.len(), tray_scroll).iter().enumerate() {
                            if r.contains(mouse) {
                                let e = fl[i];
                                plus_open = false;
                                if g.panel.map(|p| p.0) == Some(e) {
                                    g.panel = None;
                                } else {
                                    g.panel = Some((e, mouse));
                                    frame_front(&mut g, &l, e, sw, &mut cam, &mut zoom);
                                }
                            }
                        }
                    }
                }
            } else if let Some((start, cam0)) = press {
                if is_mouse_button_down(MouseButton::Left) {
                    let delta = mouse - start;
                    if delta.length() > l.fs * 0.4 {
                        moved = true;
                    }
                    if moved {
                        cam = cam0 - delta / scale;
                    }
                }
                if is_mouse_button_released(MouseButton::Left) {
                    if !moved && g.roy.over.is_none() {
                        // a tap on one of your ships selects it
                        let mut handled = false;
                        if g.roy.started {
                            let rects = ship_rects(&g, &to_screen, scale, l.fs, sw, sh, l.top);
                            let hit = rects.iter().rev().find(|(i, r)| g.armies[*i].owner == 0 && r.contains(mouse)).map(|(i, _)| g.armies[*i].id);
                            if let Some(id) = hit {
                                g.sel_army = if g.sel_army == Some(id) { None } else { Some(id) };
                                g.menu = None;
                                g.panel = None;
                                handled = true;
                            }
                        }
                        // a tap on your frontline shows who stands there
                        if !handled && g.roy.started && g.sel_army.is_none() {
                            if let Some((_, b)) = near_band(&g, mouse, (l.fs * 1.0).max(S as f32 * scale)) {
                                g.panel = Some((b, mouse));
                                plus_open = false;
                                g.menu = None;
                                handled = true;
                            }
                        }
                        if !handled {
                            let (px, py) = (((mx - sw / 2.0) / scale + cam.x).floor(), ((my - mid_y) / scale + cam.y).floor());
                            if px >= 0.0 && py >= 0.0 && (px as usize) < MW && (py as usize) < MH {
                                let c = (py as usize / S) * SW + px as usize / S;
                                g.panel = None;
                                let anchor = g.cells.pos(c);
                                if let Some(pos) = royale::tap(&mut g, c, anchor) {
                                    cam = pos; // jump to your capital
                                    zoom = 12.0;
                                }
                            }
                        }
                    }
                    press = None;
                }
            }
        }
        // keep the camera inside the map
        let scale = l.base * zoom;
        let hw = sw / 2.0 / scale;
        let hh = l.avail_h / 2.0 / scale;
        cam.x = if hw >= MW as f32 / 2.0 { MW as f32 / 2.0 } else { cam.x.clamp(hw, MW as f32 - hw) };
        cam.y = if hh >= MH as f32 / 2.0 { MH as f32 / 2.0 } else { cam.y.clamp(hh, MH as f32 - hh) };

        if let Some((e, _)) = g.panel {
            if !g.roy.nbrs[0].contains(&e) {
                g.panel = None;
                plus_open = false;
            }
        }

        // ---- simulation ----
        if g.roy.started && g.roy.over.is_none() && !g.paused {
            g.acc += dt * SPEEDS[g.speed_i];
            let mut n = 0;
            while g.acc >= 0.2 && n < 20 {
                g.acc -= 0.2;
                royale::step(&mut g);
                n += 1;
            }
            if n == 20 {
                g.acc = 0.0;
            }
        }
        // upload the changed parts of the map a few times a second
        g.flush_t += dt;
        if g.dirty && g.flush_t > 0.1 {
            g.flush();
            g.flush_t = 0.0;
        }
        if g.toast_t > 0.0 {
            g.toast_t -= dt;
        }

        // ---- draw ----
        let to_screen = move |p: Vec2| vec2(sw / 2.0 + (p.x - cam.x) * scale, mid_y + (p.y - cam.y) * scale);
        clear_background(Color::new(0.05, 0.05, 0.08, 1.0));
        draw_texture_ex(
            &g.tex,
            sw / 2.0 - cam.x * scale,
            mid_y - cam.y * scale,
            WHITE,
            DrawTextureParams { dest_size: Some(vec2(MW as f32 * scale, MH as f32 * scale)), ..Default::default() },
        );
        // where you are steering your growth
        if let Some(f) = g.roy.focus {
            let c = to_screen(g.cells.pos(f));
            draw_circle_lines(c.x, c.y, l.fs * 1.2, 3.0, YELLOW);
            draw_circle(c.x, c.y, l.fs * 0.2, YELLOW);
        }
        // your frontlines: a band three small tiles thick along each border
        let tile_px = S as f32 * scale;
        let sel = g.panel.map(|p| p.0);
        for &(c, b) in &g.band {
            let p = to_screen(g.cells.pos(c as usize));
            if p.x < -tile_px || p.x > sw + tile_px || p.y < l.top - tile_px || p.y > ty {
                continue;
            }
            let a = if sel == Some(b) { 0.75 } else if sel.is_some() { 0.2 } else { 0.4 };
            let col = if diplo::pending_since(&g, 0, b as usize).is_some() {
                Color::new(1.0, 0.6, 0.1, a)
            } else if at_war(&g, 0, b as usize) {
                Color::new(1.0, 0.15, 0.15, a)
            } else if allied(&g, 0, b as usize) {
                Color::new(0.2, 1.0, 0.3, a)
            } else {
                Color::new(0.85, 0.92, 1.0, a)
            };
            draw_rectangle(p.x - tile_px / 2.0, p.y - tile_px / 2.0, tile_px, tile_px, col);
        }
        // your capital
        if g.roy.started {
            let cp = g.roy.players[0].capital;
            let c = to_screen(g.provs[cp].pos);
            let col = if g.has_capital(0) { Color::new(1.0, 0.85, 0.2, 1.0) } else { RED };
            draw_circle_lines(c.x, c.y, (l.fs * 0.7).max(g.provs[cp].sp * scale * 0.6), 3.0, col);
        }
        draw_rails(&g, &l, sw, ty, &to_screen, scale);
        draw_invest(&g, &l, sw, ty, &to_screen, scale);
        // factories on the building slots
        for &su in &g.bslots {
            let s = su as usize;
            if tile_px >= 6.0 && g.bld[s] == 1 && g.trade.inv[s].is_some() {
                continue; // zoomed in: its own buildings are drawn instead of the one icon
            }
            let cl = g.provs[s].sp * scale;
            if cl < l.fs * 0.7 {
                continue;
            }
            let ic = (cl * 0.42).max(l.fs * 0.55);
            let c = to_screen(g.provs[s].pos);
            if c.x < -ic || c.x > sw + ic || c.y < l.top - ic || c.y > ty {
                continue;
            }
            let done = g.bld_done[s] <= g.roy.tick;
            let (col, label) = match (g.bld[s], done) {
                (1, true) => {
                    let k = g.trade.slot_res[s].0;
                    if k < 3 { (resources::res_color(k, 2), trade::PRODUCT_LETTERS[k as usize]) } else { (Color::new(0.95, 0.8, 0.2, 1.0), "$") }
                }
                (3, true) => (Color::new(0.35, 0.6, 0.95, 1.0), "D"),
                (_, true) => (Color::new(0.85, 0.3, 0.3, 1.0), "M"),
                _ => (Color::new(0.5, 0.5, 0.55, 1.0), ".."),
            };
            let r = Rect::new(c.x - ic / 2.0, c.y - ic / 2.0, ic, ic);
            draw_rectangle(r.x, r.y, r.w, r.h, col);
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 3.0, royale::owner_color(&g, g.bld_owner[s] as usize));
            let dark = col.r * 0.3 + col.g * 0.59 + col.b * 0.11 < 0.58;
            ctext(label, c.x, c.y, ic * 0.6, if dark { WHITE } else { BLACK });
        }
        draw_trains(&g, &l, sw, ty, &to_screen, scale);
        draw_industry_labels(&g, &l, sw, ty, &to_screen, scale);
        // path of the selected ship
        if let Some(id) = g.sel_army {
            if let Some(a) = g.armies.iter().find(|a| a.id == id) {
                let mut prev = to_screen(g.provs[a.prov].pos);
                for &q in &a.path {
                    let nx = to_screen(g.provs[q].pos);
                    draw_line(prev.x, prev.y, nx.x, nx.y, 3.0, YELLOW);
                    prev = nx;
                }
            }
        }
        // ships
        let rects = ship_rects(&g, &to_screen, scale, l.fs, sw, sh, l.top);
        for (i, r) in &rects {
            let a = &g.armies[*i];
            let col = royale::owner_color(&g, a.owner);
            let selected = g.sel_army == Some(a.id);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(col.r * 0.55, col.g * 0.55, col.b * 0.55, 1.0));
            draw_rectangle_lines(r.x, r.y, r.w, r.h, if selected { 5.0 } else if a.owner == 0 { 3.0 } else { 1.5 }, if selected { YELLOW } else { WHITE });
            ctext(&format!("{}{}", KIND_LETTER[a.kind], a.size.ceil() as i32), r.x + r.w / 2.0, r.y + r.h / 2.0, r.h * 0.8, WHITE);
        }

        // the build / diplomacy menu
        if let Some(mt) = &g.menu {
            draw_menu(&g, &l, sw, sh, to_screen(mt.anchor));
        }
        draw_tray(&g, &l, sw, sh, tray_scroll, g.panel.map(|p| p.0));
        if let Some((enemy, _)) = g.panel {
            draw_panel(&g, &l, sw, sh, enemy as usize);
            if plus_open {
                draw_plus_popup(&g, &l, sw, sh, enemy as usize, plus_ax);
            }
        }

        draw_eco(&g, &l, sw);

        // bottom bar
        draw_rectangle(0.0, sh - l.bar, sw, l.bar, Color::new(0.1, 0.1, 0.14, 1.0));
        let labels = [
            if g.paused { "> PLAY".to_string() } else { "|| PAUSE".to_string() },
            format!("SPEED x{}", SPEEDS[g.speed_i] as i32),
            "+".to_string(),
            "-".to_string(),
        ];
        for (i, t) in labels.iter().enumerate() {
            let (x, w) = button_x(sw, i);
            draw_rectangle(x + 3.0, sh - l.bar + 4.0, w - 6.0, l.bar - 8.0, Color::new(0.2, 0.22, 0.3, 1.0));
            ctext(t, x + w / 2.0, sh - l.bar / 2.0, l.fs * 0.85, WHITE);
        }
        if g.toast_t > 0.0 {
            ctext(&g.toast, sw / 2.0, ty - l.fs * 1.2, l.fs * 1.1, YELLOW);
        }
        royale::draw(&g, l.fs, l.top, sw, sh, lb_page);
        next_frame().await;
    }
}
