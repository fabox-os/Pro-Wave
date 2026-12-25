//! The zone map (Logic: the Zone view of Sampler): keys across, velocities up. A zone is
//! picked with a press; dragging its middle moves it, dragging an edge changes that limit.
//! Below it is a keyboard that plays the instrument.
use super::mapping::{Mapping, ZoneDef};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Middle,
    LowKey,
    HighKey,
    HighVelocity,
    LowVelocity,
}

/// A zone being dragged.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    pub zone: usize,
    pub part: Part,
    pub from: (i32, i32),
    /// The zone's low and high key, low and high velocity and root key when the drag began.
    pub was: [u8; 5],
}

/// The width of a key in points, and the height of the map and of the keyboard under it.
pub const KEY_W: f32 = 6.0;
pub const MAP_H: f32 = 160.0;
pub const KEYBOARD_H: f32 = 34.0;
/// How close, in points, a press has to be to an edge to drag it.
pub const EDGE: f32 = 4.0;

/// Where keys and velocities are on a map whose left edge is `left`, whose top is `top` and
/// that is `height` high.
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    pub left: f32,
    pub top: f32,
    pub height: f32,
}

impl Axis {
    pub fn x(&self, key: u8) -> f32 {
        self.left + f32::from(key) * KEY_W
    }

    pub fn y(&self, velocity: u8) -> f32 {
        self.top + self.height - f32::from(velocity) / 128.0 * self.height
    }

    /// The rectangle of a zone: left, top, right, bottom.
    pub fn zone(&self, z: &ZoneDef) -> [f32; 4] {
        [
            self.x(z.key_low),
            self.y(z.vel_high.saturating_add(1)),
            self.x(z.key_high.saturating_add(1)),
            self.y(z.vel_low),
        ]
    }

    /// The key and velocity at a place.
    pub fn at(&self, (x, y): (f32, f32)) -> (i32, i32) {
        let key = ((x - self.left) / KEY_W).floor() as i32;
        let velocity = ((self.top + self.height - y) / self.height * 128.0).floor() as i32;
        (key.clamp(0, 127), velocity.clamp(0, 127))
    }
}

/// Whether the place is in the rectangle (left, top, right, bottom).
pub fn inside(r: [f32; 4], (x, y): (f32, f32)) -> bool {
    x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]
}

/// Which part of a zone drawn in `r` (left, top, right, bottom) a press at `(x, y)` takes
/// hold of.
pub fn part_of(r: [f32; 4], (x, y): (f32, f32)) -> Part {
    let wide = r[2] - r[0] > 3.0 * EDGE;
    let tall = r[3] - r[1] > 3.0 * EDGE;
    if wide && x - r[0] < EDGE {
        Part::LowKey
    } else if wide && r[2] - x < EDGE {
        Part::HighKey
    } else if tall && y - r[1] < EDGE {
        Part::HighVelocity
    } else if tall && r[3] - y < EDGE {
        Part::LowVelocity
    } else {
        Part::Middle
    }
}

/// Moves the dragged zone to follow the pointer at key and velocity `to`.
pub fn apply(z: &mut ZoneDef, drag: &Drag, to: (i32, i32)) {
    let [low, high, soft, loud, root] = drag.was.map(i32::from);
    let (dk, dv) = (to.0 - drag.from.0, to.1 - drag.from.1);
    let key = |k: i32| k.clamp(0, 127) as u8;
    match drag.part {
        Part::Middle => {
            // The whole zone, with its root, stays on the keyboard and in range.
            let dk = dk.clamp(-low, 127 - high);
            let dv = dv.clamp(-soft, 127 - loud);
            (z.key_low, z.key_high) = (key(low + dk), key(high + dk));
            z.root_key = key(root + dk);
            (z.vel_low, z.vel_high) = (key(soft + dv), key(loud + dv));
        }
        Part::LowKey => z.key_low = key((low + dk).min(high)),
        Part::HighKey => z.key_high = key((high + dk).max(low)),
        Part::HighVelocity => z.vel_high = key((loud + dv).max(soft)),
        Part::LowVelocity => z.vel_low = key((soft + dv).min(loud)),
    }
}

/// A press on the map: picks the zone at `at` (the picked one first, then the group's, then
/// any) and returns the drag it starts.
pub fn press(
    mapping: &Mapping,
    group: usize,
    zone: &mut Option<usize>,
    axis: &Axis,
    at: (f32, f32),
) -> Option<Drag> {
    let hit = |i: &usize| inside(axis.zone(&mapping.zones[*i]), at);
    let in_group = |i: &usize| mapping.zones[*i].group == group;
    let all = 0..mapping.zones.len();
    let found = zone
        .filter(|i| *i < mapping.zones.len() && hit(i))
        .or_else(|| all.clone().rev().find(|i| hit(i) && in_group(i)))
        .or_else(|| all.clone().rev().find(hit));
    *zone = found;
    found.map(|i| {
        let z = &mapping.zones[i];
        Drag {
            zone: i,
            part: part_of(axis.zone(z), at),
            from: axis.at(at),
            was: [z.key_low, z.key_high, z.vel_low, z.vel_high, z.root_key],
        }
    })
}

/// Whether `key` is a black one.
pub fn black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
