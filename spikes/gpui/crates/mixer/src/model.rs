//! Mixer state, no UI: the view only reads it and sends edits through these methods.

use prowave_gpui_kit::fader_law::frac_to_db;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AutoMode {
    Off,
    Read,
    Touch,
    Latch,
    Write,
}

impl AutoMode {
    pub const ALL: [AutoMode; 5] = [Self::Off, Self::Read, Self::Touch, Self::Latch, Self::Write];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Read => "Read",
            Self::Touch => "Touch",
            Self::Latch => "Latch",
            Self::Write => "Write",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|m| *m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Instrument,
    Audio,
    Bus,
    Master,
}

#[derive(Clone, Debug)]
pub struct Insert {
    pub name: &'static str,
    pub on: bool,
}

#[derive(Clone, Debug)]
pub struct Send {
    pub bus: &'static str,
    pub level_db: f32,
}

pub const INSERT_SLOTS: usize = 4;
pub const SEND_SLOTS: usize = 1;
pub const FADER_MAX_DB: f32 = 6.0;
pub const SEND_MIN_DB: f32 = -60.0;
pub const FADER_FLOOR_DB: f32 = -90.0;

#[derive(Clone, Debug)]
pub struct Strip {
    pub name: &'static str,
    pub kind: Kind,
    pub color: u32,
    pub eq: bool,
    pub source: Option<&'static str>,
    pub inserts: [Option<Insert>; INSERT_SLOTS],
    pub sends: [Option<Send>; SEND_SLOTS],
    pub output: &'static str,
    pub auto: AutoMode,
    pub pan: f32,
    pub db: f32,
    pub mute: bool,
    pub solo: bool,
    pub rec: bool,
    pub level_db: [f32; 2],
    pub peak_db: f32,
    pub vca: Option<&'static str>,
}

impl Strip {
    pub fn set_db(&mut self, db: f32) {
        self.db = db.clamp(FADER_FLOOR_DB, FADER_MAX_DB);
    }

    /// Travel 0..1 on the Logic scale. The bottom of the travel is silence (-inf), not -60 dB.
    pub fn set_fader_frac(&mut self, frac: f32) {
        self.set_db(if frac <= 0.001 {
            FADER_FLOOR_DB
        } else {
            frac_to_db(frac)
        });
    }

    /// Pan stays in -1..1 and snaps to the centre detent within 2 %.
    pub fn set_pan(&mut self, pan: f32) {
        let p = pan.clamp(-1.0, 1.0);
        self.pan = if p.abs() < 0.02 { 0.0 } else { p };
    }

    pub fn set_send_db(&mut self, slot: usize, db: f32) {
        if let Some(Some(s)) = self.sends.get_mut(slot) {
            s.level_db = db.clamp(SEND_MIN_DB, 0.0);
        }
    }

    pub fn toggle_insert(&mut self, slot: usize) {
        if let Some(Some(i)) = self.inserts.get_mut(slot) {
            i.on = !i.on;
        }
    }

    pub fn db_text(&self) -> String {
        if self.db <= -60.0 {
            "-inf".into()
        } else {
            format!("{:.1}", self.db)
        }
    }

    pub fn pan_text(&self) -> String {
        match (self.pan * 64.0).round() as i32 {
            0 => "C".into(),
            n if n < 0 => format!("L{}", -n),
            n => format!("R{n}"),
        }
    }
}

pub struct Mixer {
    pub strips: Vec<Strip>,
    pub selected: usize,
}

impl Mixer {
    pub fn any_solo(&self) -> bool {
        self.strips.iter().any(|s| s.solo)
    }

    /// A strip is audible unless it is muted, or another strip is soloed and it is not.
    pub fn audible(&self, i: usize) -> bool {
        let s = &self.strips[i];
        !s.mute && (!self.any_solo() || s.solo || s.kind == Kind::Master)
    }

    pub fn select(&mut self, i: usize) {
        if i < self.strips.len() {
            self.selected = i;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::demo_mixer;

    #[test]
    fn pan_snaps_to_centre_and_clamps() {
        let mut s = demo_mixer().strips.remove(0);
        s.set_pan(0.01);
        assert_eq!(s.pan, 0.0);
        s.set_pan(3.0);
        assert_eq!(s.pan, 1.0);
        s.set_pan(-0.5);
        assert_eq!(s.pan_text(), "L32");
    }

    #[test]
    fn fader_follows_the_logic_scale() {
        let mut s = demo_mixer().strips.remove(0);
        s.set_fader_frac(0.743);
        assert!(
            (s.db - 0.0).abs() < 0.05,
            "0 dB sits at 74.3 % travel, got {}",
            s.db
        );
        s.set_fader_frac(0.0);
        assert_eq!(s.db_text(), "-inf");
        assert_eq!(s.db, FADER_FLOOR_DB);
        s.set_fader_frac(1.0);
        assert_eq!(s.db, FADER_MAX_DB);
    }

    #[test]
    fn solo_silences_the_others_but_not_the_master() {
        let mut m = demo_mixer();
        m.strips[1].solo = true;
        assert!(m.audible(1));
        assert!(!m.audible(0));
        let master = m.strips.len() - 1;
        assert!(m.audible(master));
        m.strips[1].mute = true;
        assert!(!m.audible(1));
    }

    #[test]
    fn send_level_and_insert_bypass_ignore_empty_slots() {
        let mut s = demo_mixer().strips.remove(0);
        s.set_send_db(0, 5.0);
        assert_eq!(s.sends[0].as_ref().map(|x| x.level_db), Some(0.0));
        s.set_send_db(1, -3.0);
        assert!(s.sends.get(1).is_none());
        s.toggle_insert(3);
        assert!(s.inserts[3].is_none());
        s.toggle_insert(0);
        assert_eq!(s.inserts[0].as_ref().map(|i| i.on), Some(false));
    }

    #[test]
    fn automation_cycles_through_every_mode() {
        let mut m = AutoMode::Off;
        for _ in 0..AutoMode::ALL.len() {
            m = m.next();
        }
        assert_eq!(m, AutoMode::Off);
    }
}
