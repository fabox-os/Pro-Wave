//! The Atmos mix while it plays: each strip goes to the bed or to its objects, and the
//! monitoring hears both. Nothing here allocates once the [`Scene`] is made.

use crate::binaural::fold_down;
use crate::{stereo_gains, Binaural, Monitor, Placement, Role, BED_CHANNELS, MAX_OBJECTS};

/// One strip of a [`Setup`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StripSetup {
    pub placement: Placement,
    /// The first object channel of an object strip (the next one too for a stereo object).
    pub first_object: u8,
}

impl StripSetup {
    /// The role the strip can have: an object beyond the limit plays in the bed.
    fn role(&self) -> Role {
        let p = self.placement;
        if p.role == Role::Object && usize::from(self.first_object) + p.objects() > MAX_OBJECTS {
            Role::Surround
        } else {
            p.role
        }
    }
}

/// The project's Atmos settings, as the player takes them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setup {
    /// Off: the strips play in stereo as ever.
    pub active: bool,
    pub monitor: Monitor,
    /// By strip; the strips past the end are [`Role::Stereo`].
    pub strips: Vec<StripSetup>,
}

impl Setup {
    /// Object channels in use.
    pub fn objects(&self) -> usize {
        self.strips
            .iter()
            .filter(|s| s.role() == Role::Object)
            .map(|s| usize::from(s.first_object) + s.placement.objects())
            .max()
            .unwrap_or(0)
    }
}

/// The gains a placed strip plays with now and those it is moving to.
#[derive(Clone, Copy, Default)]
struct Voice {
    now: [[f32; BED_CHANNELS]; 2],
    aim: [[f32; BED_CHANNELS]; 2],
    /// The place or the settings changed: work `aim` out again.
    stale: bool,
    /// `now` holds the gains it last played with.
    live: bool,
    moving: bool,
}

/// One frame of what a master is made of.
#[derive(Clone, Copy)]
pub struct Frame {
    pub bed: [f32; BED_CHANNELS],
    pub objects: [f32; MAX_OBJECTS],
}

impl Frame {
    const SILENT: Self = Self {
        bed: [0.0; BED_CHANNELS],
        objects: [0.0; MAX_OBJECTS],
    };
}

pub struct Scene {
    setup: Box<Setup>,
    /// Automated positions, by strip and axis.
    moved: Vec<[Option<f32>; 3]>,
    voices: Vec<Voice>,
    /// The strip and side of each object channel.
    owners: [(u16, u8); MAX_OBJECTS],
    objects: usize,
    /// The most a gain moves in one sample.
    step: f32,
    building: Frame,
    /// The objects as the bed's speakers hear them, for the monitoring only.
    placed: [f32; BED_CHANNELS],
    built: Frame,
    binaural: Binaural,
}

impl Scene {
    /// A scene for `strips` strips at `sample_rate`.
    pub fn new(strips: usize, sample_rate: f32) -> Self {
        Self {
            setup: Box::default(),
            moved: vec![[None; 3]; strips],
            voices: vec![Voice::default(); strips],
            owners: [(0, 0); MAX_OBJECTS],
            objects: 0,
            // Across the whole range in 5 ms.
            step: (1.0 / (0.005 * sample_rate.max(8_000.0))).min(1.0),
            building: Frame::SILENT,
            placed: [0.0; BED_CHANNELS],
            built: Frame::SILENT,
            binaural: Binaural::new(sample_rate),
        }
    }

    /// Takes new settings and returns the old ones, to be freed elsewhere.
    pub fn set(&mut self, setup: Box<Setup>) -> Box<Setup> {
        let fresh = !self.setup.active;
        for (i, v) in self.voices.iter_mut().enumerate() {
            v.stale = true;
            let placed = setup
                .strips
                .get(i)
                .is_some_and(|s| s.role() != Role::Stereo);
            v.live &= placed && !fresh;
        }
        self.objects = setup.objects();
        self.owners = [(u16::MAX, 0); MAX_OBJECTS];
        for (i, s) in setup.strips.iter().enumerate().take(self.voices.len()) {
            if s.role() == Role::Object {
                for side in 0..s.placement.objects() {
                    self.owners[usize::from(s.first_object) + side] = (i as u16, side as u8);
                }
            }
        }
        std::mem::replace(&mut self.setup, setup)
    }

    pub fn active(&self) -> bool {
        self.setup.active
    }

    /// Object channels in use.
    pub fn objects(&self) -> usize {
        self.objects
    }

    /// Whether the strip's pan knob no longer places it.
    pub fn ignores_pan(&self, strip: usize) -> bool {
        self.setup.active
            && self
                .setup
                .strips
                .get(strip)
                .is_some_and(|s| s.role() != Role::Stereo)
    }

    /// Automation put axis `axis` of the strip's position at `value`.
    pub fn move_to(&mut self, strip: usize, axis: usize, value: f32) {
        let (lo, hi) = crate::axis_range(axis);
        let Some(slot) = self.moved.get_mut(strip).and_then(|m| m.get_mut(axis)) else {
            return;
        };
        let value = value.is_finite().then(|| value.clamp(lo, hi));
        if value.is_some() && *slot != value {
            *slot = value;
            self.voices[strip].stale = true;
        }
    }

    /// Forgets what automation did: the strips are back where they were put.
    pub fn forget_moves(&mut self) {
        self.moved.fill([None; 3]);
        self.voices.iter_mut().for_each(|v| v.stale = true);
    }

    fn position_of(&self, strip: usize) -> [f32; 3] {
        let Some(s) = self.setup.strips.get(strip) else {
            return Placement::default().position;
        };
        let mut p = s.placement.position;
        if let Some(moved) = self.moved.get(strip) {
            for (p, m) in p.iter_mut().zip(moved) {
                *p = m.unwrap_or(*p);
            }
        }
        p
    }

    /// Where object channel `channel` is now.
    pub fn object_position(&self, channel: usize) -> [f32; 3] {
        let (strip, side) = self.owners.get(channel).copied().unwrap_or((u16::MAX, 0));
        let strip = usize::from(strip);
        let at = self.position_of(strip);
        match self.setup.strips.get(strip) {
            Some(s) if s.placement.stereo => s.placement.side(at, usize::from(side)),
            _ => at,
        }
    }

    fn aim(&self, strip: usize) -> [[f32; BED_CHANNELS]; 2] {
        let p = self.setup.strips[strip].placement;
        let at = self.position_of(strip);
        if self.setup.strips[strip].role() == Role::Object && !p.stereo {
            // Both channels summed, at one place.
            let mut g = stereo_gains(at, at, p.size, 0.0);
            g.iter_mut().flatten().for_each(|g| *g *= 0.5);
            return g;
        }
        let lfe = if p.role == Role::Surround { p.lfe } else { 0.0 };
        stereo_gains(p.side(at, 0), p.side(at, 1), p.size, lfe)
    }

    /// Adds one sample of strip `strip`, after its fader, to the frame.
    #[inline]
    pub fn place(&mut self, strip: usize, l: f32, r: f32) {
        let role = self
            .setup
            .strips
            .get(strip)
            .map_or(Role::Stereo, StripSetup::role);
        if role == Role::Stereo || strip >= self.voices.len() {
            self.building.bed[0] += l;
            self.building.bed[1] += r;
            return;
        }
        if self.voices[strip].stale {
            let aim = self.aim(strip);
            let v = &mut self.voices[strip];
            v.aim = aim;
            v.stale = false;
            if !v.live {
                v.now = aim;
                v.live = true;
            }
            v.moving = v.now != v.aim;
        }
        let step = self.step;
        let v = &mut self.voices[strip];
        if v.moving {
            v.moving = false;
            for (now, aim) in v.now.iter_mut().flatten().zip(v.aim.iter().flatten()) {
                let d = aim - *now;
                if d.abs() > step {
                    *now += step.copysign(d);
                    v.moving = true;
                } else {
                    *now = *aim;
                }
            }
        }
        let bus = if role == Role::Object {
            &mut self.placed
        } else {
            &mut self.building.bed
        };
        for (i, bus) in bus.iter_mut().enumerate() {
            *bus += l * v.now[0][i] + r * v.now[1][i];
        }
        if role == Role::Object {
            let s = &self.setup.strips[strip];
            let first = usize::from(s.first_object);
            if s.placement.stereo {
                self.building.objects[first] += l;
                self.building.objects[first + 1] += r;
            } else {
                self.building.objects[first] += (l + r) * 0.5;
            }
        }
    }

    /// Ends the frame: what the monitoring plays of it, left and right.
    pub fn finish(&mut self) -> (f32, f32) {
        self.built = self.building;
        let mut heard = self.built.bed;
        for (h, p) in heard.iter_mut().zip(self.placed) {
            *h += p;
        }
        self.building.bed = [0.0; BED_CHANNELS];
        self.building.objects[..self.objects].fill(0.0);
        self.placed = [0.0; BED_CHANNELS];
        match self.setup.monitor {
            Monitor::Binaural => self.binaural.tick(&heard),
            Monitor::Stereo => fold_down(&heard),
        }
    }

    /// The frame [`Scene::finish`] ended: the bed without the objects, and each object.
    pub fn frame(&self) -> &Frame {
        &self.built
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(first: u8, stereo: bool, position: [f32; 3]) -> StripSetup {
        StripSetup {
            placement: Placement {
                role: Role::Object,
                position,
                stereo,
                ..Placement::default()
            },
            first_object: first,
        }
    }

    fn scene(strips: Vec<StripSetup>, monitor: Monitor) -> Scene {
        let mut s = Scene::new(8, 48_000.0);
        s.set(Box::new(Setup {
            active: true,
            monitor,
            strips,
        }));
        s
    }

    #[test]
    fn an_untouched_strip_is_heard_as_before_in_stereo() {
        let mut s = scene(Vec::new(), Monitor::Stereo);
        s.place(3, 0.5, -0.25);
        assert_eq!(s.finish(), (0.5, -0.25));
        assert_eq!(s.frame().bed[0..2], [0.5, -0.25]);
        assert!(!s.ignores_pan(3));
        assert_eq!(s.finish(), (0.0, 0.0));
    }

    #[test]
    fn an_object_is_kept_apart_from_the_bed_but_heard_at_its_place() {
        let mut s = scene(vec![object(0, false, [1.0, -1.0, 0.0])], Monitor::Stereo);
        assert_eq!((s.objects(), s.ignores_pan(0)), (1, true));
        s.place(0, 1.0, 0.0);
        let (l, r) = s.finish();
        assert!(l == 0.0 && r > 0.3, "{l} {r}");
        assert_eq!(s.frame().bed, [0.0; BED_CHANNELS]);
        assert_eq!(s.frame().objects[0], 0.5);
    }

    #[test]
    fn a_stereo_object_takes_two_channels_at_either_side() {
        let s = scene(vec![object(2, true, [0.0, 0.0, 0.5])], Monitor::Binaural);
        assert_eq!(s.objects(), 4);
        assert_eq!(s.object_position(2), [-1.0, 0.0, 0.5]);
        assert_eq!(s.object_position(3), [1.0, 0.0, 0.5]);
    }

    #[test]
    fn automation_moves_the_sound_without_a_jump() {
        let mut s = scene(vec![object(0, false, [-1.0, 1.0, 0.0])], Monitor::Stereo);
        let level = |s: &mut Scene| {
            s.place(0, 1.0, 1.0);
            s.finish()
        };
        assert_eq!(level(&mut s), (1.0, 0.0));
        s.move_to(0, 0, 1.0);
        assert_eq!(s.object_position(0), [1.0, 1.0, 0.0]);
        let mut last = (1.0, 0.0);
        for _ in 0..600 {
            let now = level(&mut s);
            assert!((now.0 - last.0).abs() < 0.02 && (now.1 - last.1).abs() < 0.02);
            last = now;
        }
        assert_eq!(last, (0.0, 1.0));
        s.forget_moves();
        assert_eq!(s.object_position(0), [-1.0, 1.0, 0.0]);
    }

    #[test]
    fn an_object_past_the_limit_plays_in_the_bed() {
        let over = object(MAX_OBJECTS as u8 - 1, true, [0.0, 1.0, 0.0]);
        let mut s = scene(vec![over], Monitor::Stereo);
        assert_eq!(s.objects(), 0);
        s.place(0, 1.0, 1.0);
        s.finish();
        assert!(s.frame().bed[0] > 0.9 && s.frame().bed[1] > 0.9);
    }
}
