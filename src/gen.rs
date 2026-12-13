use macroquad::prelude::*;
use std::collections::HashSet;

use crate::game::*;
use crate::geo;
use crate::royale::Royale;
use crate::world::*;

// which building slots touch which, and which are coast: water slots get their water and land neighbours
fn build_adj(provs: &mut Vec<Prov>, tile: &[u16]) {
    for p in provs.iter_mut() {
        p.nadj.clear();
        p.ladj.clear();
        p.coast = false;
    }
    for y in 0..MH {
        for x in 0..MW {
            let a = tile[y * MW + x] as usize;
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx < MW && ny < MH {
                    let b = tile[ny * MW + nx] as usize;
                    if a == b {
                        continue;
                    }
                    if provs[a].sea != provs[b].sea {
                        provs[a].coast = true;
                        provs[b].coast = true;
                        let (land, sea) = if provs[a].sea { (b, a) } else { (a, b) };
                        if !provs[land].nadj.contains(&sea) {
                            provs[land].nadj.push(sea);
                            provs[sea].ladj.push(land);
                        }
                    } else if provs[a].sea && !provs[a].nadj.contains(&b) {
                        provs[a].nadj.push(b);
                        provs[b].nadj.push(a);
                    }
                }
            }
        }
    }
}

impl Game {
    pub fn new() -> Game {
        rand::srand(11);
        let mut provs: Vec<Prov> = Vec::new();
        let (cw, ch) = (MW as f32 / COLS as f32, MH as f32 / ROWS as f32);
        let boxes: Vec<(Vec2, Vec2, f32)> = DETAIL
            .iter()
            .map(|&(lo0, la0, lo1, la1, f)| (proj(lo0, la1), proj(lo1, la0), f))
            .collect();
        let new_prov = |pos: Vec2, sp: f32| Prov { pos, sea: true, coast: false, sp, nadj: vec![], ladj: vec![] };
        // building slots: a jittered grid, finer inside the detail boxes
        for r in 0..ROWS {
            for c in 0..COLS {
                let x = (c as f32 + 0.5 + rand::gen_range(-0.3f32, 0.3f32)) * cw;
                let y = (r as f32 + 0.5 + rand::gen_range(-0.3f32, 0.3f32)) * ch;
                let p = vec2(x, y);
                if boxes.iter().any(|b| p.x >= b.0.x && p.x <= b.1.x && p.y >= b.0.y && p.y <= b.1.y) {
                    continue;
                }
                provs.push(new_prov(p, cw));
            }
        }
        for &(lo, hi, f) in &boxes {
            let s = cw * f;
            let (nx, ny) = (((hi.x - lo.x) / s).ceil() as usize, ((hi.y - lo.y) / s).ceil() as usize);
            for r in 0..ny {
                for c in 0..nx {
                    let x = (lo.x + (c as f32 + 0.5 + rand::gen_range(-0.3f32, 0.3f32)) * s).clamp(lo.x, hi.x);
                    let y = (lo.y + (r as f32 + 0.5 + rand::gen_range(-0.3f32, 0.3f32)) * s).clamp(lo.y, hi.y);
                    provs.push(new_prov(vec2(x, y), s));
                }
            }
        }
        assert!(provs.len() < 65000, "too many slots for u16 tiles");
        // a slot is land when its surroundings are mostly real land (nine samples)
        let world = geo::build();
        for p in provs.iter_mut() {
            let o = p.sp * 0.32;
            let mut n = 0;
            for k in 0..9 {
                let off = if k == 0 { vec2(0.0, 0.0) } else { let a = k as f32 * std::f32::consts::FRAC_PI_4; vec2(a.cos() * o, a.sin() * o) };
                if world.at(p.pos + off).0 {
                    n += 1;
                }
            }
            if n >= 4 {
                p.sea = false;
            }
        }
        // pixel -> slot lookup using buckets of seeds
        const B: f32 = 12.0;
        let (bnx, bny) = ((MW as f32 / B) as usize + 1, (MH as f32 / B) as usize + 1);
        let mut bucket: Vec<Vec<u32>> = vec![vec![]; bnx * bny];
        for (i, p) in provs.iter().enumerate() {
            bucket[(p.pos.y / B) as usize * bnx + (p.pos.x / B) as usize].push(i as u32);
        }
        let mut tile = vec![0u16; MW * MH];
        for y in 0..MH {
            let by = (y as f32 / B) as i32;
            for x in 0..MW {
                let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                let bx = (x as f32 / B) as i32;
                let mut best = 0usize;
                let mut rad = 1i32;
                loop {
                    let mut bd = f32::MAX;
                    for dy in -rad..=rad {
                        for dx in -rad..=rad {
                            let (cx, cy) = (bx + dx, by + dy);
                            if cx < 0 || cy < 0 || cx >= bnx as i32 || cy >= bny as i32 {
                                continue;
                            }
                            for &i in &bucket[cy as usize * bnx + cx as usize] {
                                let d = provs[i as usize].pos.distance_squared(p);
                                if d < bd {
                                    bd = d;
                                    best = i as usize;
                                }
                            }
                        }
                    }
                    if bd <= (B * rad as f32) * (B * rad as f32) || rad >= 4 {
                        break;
                    }
                    rad += 1;
                }
                tile[y * MW + x] = best as u16;
            }
        }
        build_adj(&mut provs, &tile);

        // the small tiles
        let n = SW * SH;
        let (mut slot, mut land, mut reg, mut grp) = (vec![0u16; n], vec![0u8; n], vec![0u16; n], vec![0u8; n]);
        let mut slot_cells: Vec<Vec<u32>> = vec![vec![]; provs.len()];
        let mut land_list: Vec<u32> = Vec::new();
        for cy in 0..SH {
            for cx in 0..SW {
                let c = cy * SW + cx;
                let (px, py) = ((cx * S + S / 2).min(MW - 1), (cy * S + S / 2).min(MH - 1));
                slot[c] = tile[py * MW + px];
                let (is_land, r) = world.at(vec2(px as f32, py as f32));
                land[c] = is_land as u8;
                reg[c] = r;
                grp[c] = world.group(r);
                slot_cells[slot[c] as usize].push(c as u32);
                if is_land {
                    land_list.push(c as u32);
                }
            }
        }
        // narrow straits inside one landmass: tiles across them are not linked
        let mut cut: HashSet<u64> = HashSet::new();
        for &(a, b) in STRAITS {
            let (s0, s1) = (proj(a.0, a.1), proj(b.0, b.1));
            let (x0, x1) = ((s0.x.min(s1.x) as usize / S).saturating_sub(2), (s0.x.max(s1.x) as usize / S + 2).min(SW - 1));
            let (y0, y1) = ((s0.y.min(s1.y) as usize / S).saturating_sub(2), (s0.y.max(s1.y) as usize / S + 2).min(SH - 1));
            for cy in y0..=y1 {
                for cx in x0..=x1 {
                    let c = cy * SW + cx;
                    if land[c] == 0 {
                        continue;
                    }
                    for (dx, dy) in [(1i32, 0i32), (0, 1)] {
                        let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
                        if nx >= SW as i32 || ny >= SH as i32 {
                            continue;
                        }
                        let nb = ny as usize * SW + nx as usize;
                        if land[nb] == 0 {
                            continue;
                        }
                        let pc = vec2((cx * S + S / 2) as f32, (cy * S + S / 2) as f32);
                        let pn = vec2((nx as usize * S + S / 2) as f32, (ny as usize * S + S / 2) as f32);
                        if seg_cross(pc, pn, s0, s1) {
                            cut.insert((c as u64) << 32 | nb as u64);
                            cut.insert((nb as u64) << 32 | c as u64);
                        }
                    }
                }
            }
        }
        let mut cells = Cells { own: vec![NONE16; n], slot, land, reg, grp, cut, slot_cells, land_list, res_kind: vec![255u8; n], res_u: vec![0u8; n] };
        crate::resources::build(&mut cells);
        let img = Image::gen_image_color(MW as u16, MH as u16, BLACK);
        let tex = Texture2D::from_image(&img);
        tex.set_filter(FilterMode::Nearest);
        let np = provs.len();
        let slot_res = crate::resources::slot_summary(&cells, np);
        Game {
            provs,
            cells,
            armies: vec![],
            next_id: 1,
            sel_army: None,
            menu: None,
            bld: vec![0u8; np],
            bld_done: vec![0u32; np],
            bld_owner: vec![NONE16; np],
            bslots: vec![],
            cards: vec![],
            band: vec![],
            panel: None,
            img,
            tex,
            dchunk: vec![false; NCX * ((MH + 127) / 128)],
            dirty: false,
            paused: false,
            speed_i: 0,
            acc: 0.0,
            toast: String::new(),
            toast_t: 0.0,
            roy: Royale::new(),
            flush_t: 0.0,
            eco: false,
            streak_start: 0.0,
            streak_last: -100.0,
            trade: crate::trade::Trade::new(slot_res),
        }
    }
}
