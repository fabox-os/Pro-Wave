//! The sections of an SFZ file and how their settings are inherited.

use crate::modulation::Modulation;
use crate::values::{
    check_sample_path, parse_filter_type, parse_frame, parse_key, parse_level, parse_number,
    parse_seconds,
};
use crate::{
    AmpEnvelope, Error, Filter, FilterKind, LoopMode, Region, MAX_LABEL, MAX_OPCODES, MAX_REGIONS,
};

/// The settings a section starts from. Every value is concrete: a section begins with its
/// parent's values and each opcode overwrites one, which is how SFZ inheritance works.
#[derive(Clone, Debug)]
pub(crate) struct Settings {
    key_low: u8,
    key_high: u8,
    vel_low: u8,
    vel_high: u8,
    root_key: u8,
    /// Whether `pitch_keycenter` was given, so a later `key` must not overwrite the root.
    root_explicit: bool,
    transpose: i8,
    tune_cents: f32,
    volume_db: f32,
    pan_percent: f32,
    loop_mode: LoopMode,
    loop_start: Option<u32>,
    loop_end: Option<u32>,
    amp: AmpEnvelope,
    seq_length: u8,
    seq_position: u8,
    group: u32,
    off_by: u32,
    header: u32,
    label: Option<String>,
    cutoff_hz: Option<f32>,
    resonance_db: f32,
    filter_kind: FilterKind,
    poles: u8,
    modulation: Modulation,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            key_low: 0,
            key_high: 127,
            vel_low: 0,
            vel_high: 127,
            // SFZ's default pitch key centre.
            root_key: 60,
            root_explicit: false,
            transpose: 0,
            tune_cents: 0.0,
            volume_db: 0.0,
            pan_percent: 0.0,
            loop_mode: LoopMode::NoLoop,
            loop_start: None,
            loop_end: None,
            amp: AmpEnvelope::default(),
            seq_length: 1,
            seq_position: 1,
            group: 0,
            off_by: 0,
            header: 0,
            label: None,
            cutoff_hz: None,
            resonance_db: 0.0,
            // SFZ's default filter is a two-pole low pass.
            filter_kind: FilterKind::LowPass,
            poles: 2,
            modulation: Modulation::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Control,
    Global,
    Master,
    Group,
    Region,
    Unknown,
}

#[derive(Default)]
pub(crate) struct Parser {
    /// `<control> default_path`, the directory sample names are relative to.
    default_path: Option<String>,
    global: Settings,
    master: Settings,
    group: Settings,
    current: Settings,
    section: Option<Section>,
    /// The current `<region>`'s sample, before `default_path` is applied.
    sample: Option<String>,
    pub(crate) regions: Vec<Region>,
    opcodes: usize,
    /// `<group>` headers seen so far.
    headers: u32,
}

impl Parser {
    /// Starts a new section: the previous one is committed (a region emitted, a parent
    /// captured) and the new one inherits from the right parent.
    pub(crate) fn begin(&mut self, name: &str) -> Result<(), Error> {
        self.finish()?;
        let section = match name.to_ascii_lowercase().as_str() {
            "control" => Section::Control,
            "global" => Section::Global,
            "master" => Section::Master,
            "group" => Section::Group,
            "region" => Section::Region,
            _ => Section::Unknown,
        };
        self.current = match section {
            Section::Global => {
                // A new <global> starts a new instrument-wide scope: the master and group
                // settings of the previous one must not leak into the regions after it.
                self.master = Settings::default();
                self.group = Settings::default();
                Settings::default()
            }
            Section::Master => self.global.clone(),
            Section::Group => {
                self.headers = self.headers.saturating_add(1);
                Settings {
                    header: self.headers,
                    label: None,
                    ..self.master.clone()
                }
            }
            Section::Region => {
                self.sample = None;
                self.group.clone()
            }
            Section::Control | Section::Unknown => Settings::default(),
        };
        self.section = Some(section);
        Ok(())
    }

    /// Commits the current section: `<global>`/`<master>`/`<group>` become the parent of the
    /// next section, and a `<region>` is resolved into a [`Region`].
    pub(crate) fn finish(&mut self) -> Result<(), Error> {
        match self.section {
            // A header's settings reach the sections under it even when the levels between
            // are left out.
            Some(Section::Global) => {
                self.global = self.current.clone();
                self.master = self.current.clone();
                self.group = self.current.clone();
            }
            Some(Section::Master) => {
                self.master = self.current.clone();
                self.group = self.current.clone();
            }
            Some(Section::Group) => self.group = self.current.clone(),
            Some(Section::Region) => {
                let Some(raw) = self.sample.take() else {
                    // A region without a sample plays nothing; SFZ files use empty regions as
                    // holders for settings that the next sections inherit.
                    return Ok(());
                };
                let sample = self.resolve_sample(&raw)?;
                let mut settings = self.current.clone();
                if settings.key_low > settings.key_high {
                    std::mem::swap(&mut settings.key_low, &mut settings.key_high);
                }
                if settings.vel_low > settings.vel_high {
                    std::mem::swap(&mut settings.vel_low, &mut settings.vel_high);
                }
                self.regions.push(Region {
                    sample,
                    key_low: settings.key_low,
                    key_high: settings.key_high,
                    vel_low: settings.vel_low,
                    vel_high: settings.vel_high,
                    root_key: settings.root_key,
                    transpose: settings.transpose,
                    tune_cents: settings.tune_cents,
                    volume_db: settings.volume_db,
                    pan_percent: settings.pan_percent,
                    loop_mode: settings.loop_mode,
                    loop_start: settings.loop_start,
                    loop_end: settings.loop_end,
                    amp: settings.amp,
                    pitch_eg: settings.modulation.pitch_eg(),
                    filter_eg: settings.modulation.filter_eg(),
                    pitch_lfo: settings.modulation.pitch_lfo(),
                    amp_lfo: settings.modulation.amp_lfo(),
                    filter_lfo: settings.modulation.filter_lfo(),
                    seq_length: settings.seq_length,
                    seq_position: settings.seq_position,
                    group: settings.group,
                    off_by: settings.off_by,
                    header: settings.header,
                    label: settings.label,
                    filter: settings.cutoff_hz.map(|cutoff_hz| Filter {
                        kind: settings.filter_kind,
                        poles: settings.poles,
                        cutoff_hz,
                        resonance_db: settings.resonance_db,
                    }),
                });
                if self.regions.len() > MAX_REGIONS {
                    return Err(Error::TooManyRegions { limit: MAX_REGIONS });
                }
            }
            Some(Section::Control | Section::Unknown) | None => {}
        }
        Ok(())
    }

    pub(crate) fn opcode(&mut self, key: &str, value: &str) -> Result<(), Error> {
        self.opcodes += 1;
        if self.opcodes > MAX_OPCODES {
            return Err(Error::TooManyOpcodes { limit: MAX_OPCODES });
        }
        let key = key.trim().to_ascii_lowercase();
        match self.section {
            Some(Section::Region) if key == "sample" => {
                self.sample = Some(value.trim().to_string());
            }
            Some(Section::Control) => {
                if key == "default_path" {
                    self.default_path = Some(value.trim().to_string());
                }
            }
            Some(Section::Global | Section::Master | Section::Group | Section::Region) => {
                self.apply(&key, value.trim());
            }
            Some(Section::Unknown) | None => {}
        }
        Ok(())
    }

    fn apply(&mut self, key: &str, value: &str) {
        let s = &mut self.current;
        match key {
            "key" => {
                if let Some(k) = parse_key(value) {
                    s.key_low = k;
                    s.key_high = k;
                    if !s.root_explicit {
                        s.root_key = k;
                    }
                }
            }
            "lokey" => {
                if let Some(k) = parse_key(value) {
                    s.key_low = k;
                }
            }
            "hikey" => {
                if let Some(k) = parse_key(value) {
                    s.key_high = k;
                }
            }
            "lovel" => {
                if let Some(v) = parse_level(value) {
                    s.vel_low = v;
                }
            }
            "hivel" => {
                if let Some(v) = parse_level(value) {
                    s.vel_high = v;
                }
            }
            "pitch_keycenter" => {
                if let Some(k) = parse_key(value) {
                    s.root_key = k;
                    s.root_explicit = true;
                }
            }
            "transpose" => {
                if let Some(v) = parse_number(value) {
                    s.transpose = v.round().clamp(-127.0, 127.0) as i8;
                }
            }
            "tune" => {
                if let Some(v) = parse_number(value) {
                    s.tune_cents = v.clamp(-100.0, 100.0);
                }
            }
            "volume" => {
                if let Some(v) = parse_number(value) {
                    s.volume_db = v.clamp(-144.6, 6.0);
                }
            }
            "pan" => {
                if let Some(v) = parse_number(value) {
                    s.pan_percent = v.clamp(-100.0, 100.0);
                }
            }
            "loop_mode" => match value.to_ascii_lowercase().as_str() {
                "no_loop" => s.loop_mode = LoopMode::NoLoop,
                "one_shot" => s.loop_mode = LoopMode::OneShot,
                "loop_continuous" => s.loop_mode = LoopMode::Continuous,
                "loop_sustain" => s.loop_mode = LoopMode::Sustain,
                _ => {}
            },
            "seq_length" => {
                if let Some(v) = parse_number(value) {
                    s.seq_length = v.round().clamp(1.0, 100.0) as u8;
                }
            }
            "seq_position" => {
                if let Some(v) = parse_number(value) {
                    s.seq_position = v.round().clamp(1.0, 100.0) as u8;
                }
            }
            "group" => {
                if let Some(v) = parse_number(value) {
                    s.group = v.round().clamp(0.0, 1_000_000.0) as u32;
                }
            }
            "off_by" => {
                if let Some(v) = parse_number(value) {
                    s.off_by = v.round().clamp(0.0, 1_000_000.0) as u32;
                }
            }
            "group_label" => {
                s.label = Some(value.trim().chars().take(MAX_LABEL).collect());
            }
            "cutoff" => {
                if let Some(v) = parse_number(value) {
                    s.cutoff_hz = Some(v.clamp(10.0, 24_000.0));
                }
            }
            "resonance" => {
                if let Some(v) = parse_number(value) {
                    s.resonance_db = v.clamp(0.0, 40.0);
                }
            }
            "fil_type" => {
                if let Some((kind, poles)) = parse_filter_type(value) {
                    (s.filter_kind, s.poles) = (kind, poles);
                }
            }
            "loop_start" => {
                if let Some(v) = parse_frame(value) {
                    s.loop_start = Some(v);
                }
            }
            "loop_end" => {
                if let Some(v) = parse_frame(value) {
                    s.loop_end = Some(v);
                }
            }
            "ampeg_attack" => {
                if let Some(v) = parse_seconds(value) {
                    s.amp.attack = v;
                }
            }
            "ampeg_hold" => {
                if let Some(v) = parse_seconds(value) {
                    s.amp.hold = v;
                }
            }
            "ampeg_decay" => {
                if let Some(v) = parse_seconds(value) {
                    s.amp.decay = v;
                }
            }
            "ampeg_sustain" => {
                if let Some(v) = parse_number(value) {
                    s.amp.sustain = (v / 100.0).clamp(0.0, 1.0);
                }
            }
            "ampeg_release" => {
                if let Some(v) = parse_seconds(value) {
                    s.amp.release = v;
                }
            }
            _ => s.modulation.apply(key, value),
        }
    }

    /// Applies `<control> default_path` and checks that the sample stays inside the instrument.
    fn resolve_sample(&self, raw: &str) -> Result<String, Error> {
        if raw.starts_with('*') {
            // A built-in generator, not a file: nothing to resolve or check.
            return Ok(raw.to_string());
        }
        check_sample_path(raw)?;
        let resolved = match self.default_path.as_deref() {
            Some(prefix) if !prefix.trim().is_empty() => {
                let prefix = prefix.trim().trim_end_matches(['/', '\\']);
                if prefix.is_empty() {
                    raw.to_string()
                } else {
                    format!("{prefix}/{raw}")
                }
            }
            _ => raw.to_string(),
        };
        check_sample_path(&resolved)?;
        Ok(resolved)
    }
}
