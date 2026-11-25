use macroquad::prelude::*;

pub const MW: usize = 4080;
pub const MH: usize = 1664;
pub const COLS: usize = 358; // building slots: a base grid, finer in island-rich regions (see DETAIL)
pub const ROWS: usize = 146;

// the small tiles nations actually grow on
pub const S: usize = 4; // size of a small tile in map pixels
pub const SW: usize = MW / S;
pub const SH: usize = MH / S;

// regions with finer building slots: (lon0, lat0, lon1, lat1, spacing factor)
pub const DETAIL: &[(f32, f32, f32, f32, f32)] = &[
    (116.5, 4.5, 127.5, 21.5, 0.38), // Philippines
    (129.5, 30.0, 146.0, 46.0, 0.5), // Japan
    (94.0, -11.5, 141.5, 8.0, 0.55), // Indonesia and Malaysia
    (-6.0, 34.0, 30.0, 46.0, 0.6),   // Mediterranean
    (-86.0, 17.0, -59.0, 27.0, 0.55), // Caribbean
    (-11.0, 49.0, 2.0, 61.0, 0.6),   // British Isles
];

pub const SPEEDS: [f32; 4] = [1.0, 2.0, 4.0, 8.0];

pub const NEUTRAL: usize = usize::MAX;
pub const DEAD: usize = usize::MAX - 1; // land swallowed by the storm
pub const NONE16: u16 = u16::MAX; // cell owner: nobody
pub const GONE16: u16 = u16::MAX - 1; // cell owner: swallowed by the storm

// ---- economy: stars are the money ----
pub const START_STARS: f32 = 25.0;
pub const INCOME: f32 = 2.0; // stars one civilian factory pays each cycle
pub const CYCLE: u32 = 10; // ticks per income cycle
pub const BUILD_NAMES: [&str; 3] = ["Civilian Factory", "Military Factory", "Dockyard"];
pub const BUILD_COST: [f32; 3] = [10.0, 15.0, 20.0]; // stars
pub const BUILD_TIME: [u32; 3] = [30, 60, 80]; // ticks to finish
pub const MAX_STACK: usize = 3; // ships of one player per water tile

// ---- units: 0 Infantry, 1 Artillery, 2 Tank (frontline troops), 3 Destroyer, 4 Carrier, 5 Submarine (ships) ----
pub const KIND_NAMES: [&str; 6] = ["Infantry", "Artillery", "Tank", "Destroyer", "Aircraft Carrier", "Submarine"];
pub const KIND_LETTER: [&str; 6] = ["I", "A", "T", "D", "C", "S"];
pub const STAR_COST: [f32; 6] = [5.0, 8.0, 12.0, 10.0, 18.0, 12.0];
pub const HP: [f32; 6] = [10.0, 10.0, 10.0, 14.0, 22.0, 12.0];
pub const ATK: [f32; 6] = [1.0, 1.6, 1.4, 1.2, 1.0, 1.8];
pub const DEF: [f32; 6] = [1.0, 0.6, 1.3, 1.1, 1.6, 0.6];
pub const SPD: [f32; 6] = [1.0, 0.8, 1.6, 1.4, 0.7, 1.0];
pub const TRAIN_TIME: [f32; 3] = [40.0, 60.0, 80.0]; // ticks to train a troop with one military factory
pub const MAX_CARDS: usize = 8;

// narrow straits inside one landmass (lon,lat segments): small tiles on opposite sides are not linked
pub const STRAITS: &[((f32, f32), (f32, f32))] = &[
    ((-9.0, 35.95), (-2.0, 35.95)), // Gibraltar
    ((42.0, 12.75), (44.5, 12.45)), // Bab-el-Mandeb
];

fn orient(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

pub fn seg_cross(p1: Vec2, p2: Vec2, q1: Vec2, q2: Vec2) -> bool {
    let (d1, d2) = (orient(q1, q2, p1), orient(q1, q2, p2));
    let (d3, d4) = (orient(p1, p2, q1), orient(p1, p2, q2));
    (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
}

pub fn proj(lon: f32, lat: f32) -> Vec2 {
    vec2((lon + 170.0) / 350.0 * MW as f32, (84.0 - lat) / 142.0 * MH as f32)
}
