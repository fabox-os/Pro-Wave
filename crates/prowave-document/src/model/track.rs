//! A track: what kind it is, what plays on it and how its header shows it.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrackKind {
    Instrument,
    Audio,
    Drummer,
    /// Aria: a sung line. Its regions hold notes and words; the voice (Cantor) sings them, and
    /// the sound it makes plays in place of the notes (see `aria_track.rs`).
    Aria,
    Bus,
    Output,
    /// Auxiliary channel strip: gets its sound from a bus, so it has no regions.
    Aux,
    /// Folder (track stack): holds the tracks nested under it and makes no sound itself.
    Folder,
    /// VCA: a fader with Mute and Solo that moves the level of the tracks assigned to it. It
    /// has no sound or regions of its own.
    Vca,
    /// External MIDI: its regions play on a MIDI port and channel (a synthesizer outside the
    /// app) instead of on a software instrument.
    ExternalMidi,
}

impl TrackKind {
    /// Whether tracks of this kind hold regions (Aux and Folder tracks do not).
    pub fn has_regions(self) -> bool {
        matches!(
            self,
            Self::Instrument | Self::Audio | Self::Drummer | Self::ExternalMidi | Self::Aria
        )
    }
}

/// Logic Pro Track Inspector values for instrument tracks.
#[derive(Clone, Copy, PartialEq)]
pub struct TrackParams {
    pub transpose: i8,
    pub velocity: i8,
    /// Lowest/highest MIDI note that plays (Key Limit).
    pub key_limit: (u8, u8),
    /// Lowest/highest velocity that plays (Vel Limit).
    pub vel_limit: (u8, u8),
    /// The Groove Track: the one whose timing the following tracks take (see `groove.rs`).
    pub groove: bool,
    /// Plays with the Groove Track's timing.
    pub follow_groove: bool,
    /// The MIDI channel (1..=16) live notes must come on to play this track (0: all).
    pub midi_in_channel: u8,
    /// Delay: the track's MIDI plays this many milliseconds later, or earlier.
    pub delay_ms: i16,
    /// The Flex mode new Flex edits on this track start with (none: chosen by the region).
    pub flex_mode: Option<prowave_engine::FlexMode>,
    /// Where the track is in the Dolby Atmos room.
    pub spatial: prowave_engine::spatial::Placement,
}

impl Default for TrackParams {
    fn default() -> Self {
        Self {
            transpose: 0,
            velocity: 0,
            key_limit: (0, 127),
            vel_limit: (1, 127),
            groove: false,
            follow_groove: false,
            midi_in_channel: 0,
            delay_ms: 0,
            flex_mode: None,
            spatial: Default::default(),
        }
    }
}

#[derive(Clone)]
pub struct Track {
    pub name: String,
    pub kind: TrackKind,
    pub color: Rgb,
    pub mute: bool,
    pub solo: bool,
    pub rec: bool,
    /// Input monitoring ("I" button, audio tracks only).
    pub monitor: bool,
    /// The input an audio track records.
    pub input: prowave_engine::InputSource,
    /// The bus the strip plays into; 0 is Stereo Out (the mixer's Output slot).
    pub output: u16,
    /// For an Aux strip made to listen to one bus (Logic makes one when a send goes to a bus
    /// nothing listens to): that bus. 0 for the others, which listen to the bus of their rank
    /// (the first Aux to Bus 1, and so on).
    pub aux_bus: u16,
    pub volume_db: f32,
    pub pan: f32,
    pub inserts: Vec<Insert>,
    pub instrument: Option<&'static str>,
    /// No Instrument was chosen in the Instrument slot: the track's synth patch is silent.
    pub no_instrument: bool,
    pub regions: Vec<Region>,
    /// The loops of the track's row in Live Loops, by scene.
    pub live: crate::live::Cells,
    pub params: TrackParams,
    /// Sends to buses, in slot order (up to [`MAX_SENDS`]; an emptied slot is removed).
    pub sends: Vec<SendSlot>,
    pub auto: Automation,
    /// The mix group (index into `Project::groups`) the track belongs to.
    pub group: Option<usize>,
    /// Library category of the loaded patch (drives the track icon), if any.
    pub category: Option<&'static str>,
    /// Individual track height as a factor of the global track zoom (Logic: drag the lower
    /// edge of a track). 1.0 = the zoom slider's height.
    pub height: f32,
    /// Folder nesting level, 0 at the top. A track belongs to the closest `Folder` track above
    /// it with a lower level.
    pub indent: u8,
    /// A `Folder` track whose tracks are hidden in the Tracks area.
    pub folded: bool,
    /// The `Vca` track (its index in the project) that moves this track's level, if any.
    pub vca: Option<usize>,
    /// External MIDI tracks: the MIDI output port (by name) and the channel, 1-16.
    pub midi_port: Option<String>,
    /// The MIDI port live notes must come from to play this track (none: any).
    pub midi_in_port: Option<String>,
    pub midi_channel: u8,
    /// The pan knob is in Stereo Pan mode with this width (-1..=1, negative: swapped); `None`
    /// is the Balance knob.
    pub stereo_width: Option<f32>,
    /// External MIDI tracks: the program (sound) and bank sent when the track is routed; `None`
    /// leaves the device as it is.
    pub midi_program: Option<u8>,
    pub midi_bank: Option<u16>,
    /// MIDI FX: effects that change the notes the track plays (see `midi_fx.rs`).
    pub midi_fx: Vec<crate::midi_fx::FxSlot>,
    /// A SoundFont (`.sf2`) instrument the track plays instead of its synth patch.
    pub soundfont: Option<SoundFontUse>,
    /// The Sampler the track plays instead of its synth patch or SoundFont (it wins over a
    /// SoundFont): an SFZ or EXS instrument, or one audio file across the keyboard.
    pub sampler: Option<SamplerUse>,
    /// The physically modelled Electric Piano the track plays instead of its synth patch or
    /// SoundFont (it wins over a SoundFont).
    pub epiano: Option<EPianoUse>,
    /// Deepwater, the sub bass the track plays (it wins over a Sampler, an Electric Piano and a
    /// SoundFont).
    pub deepwater: Option<DeepwaterUse>,
    /// A software instrument of `prowave-instruments` (ES2, Vintage B3, Alchemy…); every other
    /// instrument above and below wins over it.
    pub synth: Option<crate::synth_use::SynthUse>,
    /// The Drum Machine the track plays: 48 pads on the keys 36 to 83 (it wins over the
    /// Sampler and a SoundFont).
    pub drums: Option<crate::drum_kit::DrumsUse>,
    /// The pad of the Drum Machine above that this subtrack plays (see `drum_tracks.rs`).
    pub pad: Option<u8>,
    /// The Drum Kit Designer's acoustic kit, when the track plays one.
    pub acoustic: Option<prowave_engine::drumkit::KitSettings>,
    /// The instrument plug-in the track plays (its number in `crate::hosted_plugins`), or 0;
    /// it wins over every other instrument.
    pub hosted_instrument: u32,
    /// The bus each further output pair of that plug-in plays into (0: not heard).
    pub hosted_outputs: Vec<u16>,
    /// The icon the user picked (Track > Assign Track Icon); `None` is the automatic one.
    pub icon: Option<crate::track_icons::IconKind>,
    /// The parent of a Summing Stack (Track > Create Track Stack > Summing Stack): an Aux strip
    /// that listens to the bus its children send their output to. Its children are the tracks
    /// indented under it, as in a folder stack.
    pub summing_stack: bool,
    /// The Smart Controls mapping the user made (see `smart_targets`); none: the automatic one.
    pub smart: Option<Box<crate::smart_layout::Layout>>,
    pub extra: TrackExtra,
}

/// The Sampler on a track: where its sounds come from, its dials (see
/// `prowave_engine::sampler::dial`), its filter and modulation, and the edited zones if the
/// zone editor changed them.
#[derive(Clone, Debug, PartialEq)]
pub struct SamplerUse {
    pub source: crate::sampler_load::SamplerSource,
    pub params: [f32; prowave_engine::sampler::PARAMS],
    pub settings: prowave_engine::sampler::SamplerSettings,
    /// Groups and zones as edited; `None` plays what `source` describes.
    pub edit: Option<std::sync::Arc<crate::instruments::mapping::Mapping>>,
}

impl SamplerUse {
    /// A Sampler for `source` with the dials at their start values.
    pub fn new(source: crate::sampler_load::SamplerSource) -> Self {
        Self {
            source,
            params: prowave_engine::sampler::defaults(),
            settings: Default::default(),
            edit: None,
        }
    }
}

/// Deepwater on a track: the one-shot it plays (none: the synthesized voice) and its dials (see
/// `prowave_engine::deepwater::DEEPWATER_PARAMS`).
#[derive(Clone, Debug, PartialEq)]
pub struct DeepwaterUse {
    pub sample: Option<String>,
    pub params: [f32; prowave_engine::deepwater::PARAMS],
}

impl Default for DeepwaterUse {
    fn default() -> Self {
        Self {
            sample: None,
            params: prowave_engine::deepwater::defaults(),
        }
    }
}

/// The Electric Piano on a track: its dials (see `prowave_engine::epiano::dial`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EPianoUse {
    pub params: [f32; prowave_engine::epiano::PARAMS],
}

impl Default for EPianoUse {
    fn default() -> Self {
        Self {
            params: prowave_engine::epiano::defaults(),
        }
    }
}

/// The colour of a track stack's parent row (purple, as Logic draws stacks).
pub const STACK_COLOR: Rgb = Rgb(0x8f, 0x78, 0xb8);

/// A SoundFont instrument on a track: the `.sf2` file and the preset played from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundFontUse {
    /// The file's path, as the user picked it.
    pub path: String,
    /// The preset's bank (128 for drum kits) and program number.
    pub bank: u16,
    pub program: u8,
}

impl Track {
    /// Smallest and largest individual height factor.
    pub const MIN_HEIGHT: f32 = 0.5;
    pub const MAX_HEIGHT: f32 = 6.0;

    /// A new track of `kind` with default settings and no regions. A software instrument names
    /// no instrument until one is chosen: it plays the built-in synth patch until then. Every
    /// kind has its own colour.
    pub fn new(name: impl Into<String>, kind: TrackKind) -> Self {
        let (color, instrument) = match kind {
            TrackKind::Instrument => (Rgb(0x4e, 0xb0, 0x4a), None),
            TrackKind::Drummer => (Rgb(0xd9, 0xaa, 0x2a), Some("Drum Kit")),
            TrackKind::Audio => (Rgb(0x3f, 0x5f, 0xc0), None),
            TrackKind::Aux => (Rgb(0x2a, 0xa8, 0xa8), None),
            TrackKind::Folder => (Rgb(0x88, 0x8c, 0x98), None),
            TrackKind::Vca => (Rgb(0x9a, 0x6c, 0xd0), None),
            TrackKind::ExternalMidi => (Rgb(0xd0, 0x84, 0x3c), None),
            TrackKind::Aria => (Rgb(0xd0, 0x5a, 0x8a), None),
            TrackKind::Bus | TrackKind::Output => (Rgb(0x7a, 0x4f, 0xc0), None),
        };
        Self {
            name: name.into(),
            kind,
            color,
            mute: false,
            solo: false,
            rec: false,
            monitor: false,
            input: prowave_engine::InputSource::Mono(0),
            output: 0,
            aux_bus: 0,
            volume_db: 0.0,
            pan: 0.0,
            inserts: vec![],
            instrument,
            no_instrument: false,
            regions: vec![],
            live: Vec::new(),
            params: TrackParams::default(),
            sends: Vec::new(),
            auto: Automation::default(),
            group: None,
            category: None,
            height: 1.0,
            indent: 0,
            folded: false,
            vca: None,
            midi_port: None,
            midi_in_port: None,
            soundfont: None,
            sampler: None,
            epiano: None,
            deepwater: None,
            synth: None,
            drums: None,
            pad: None,
            acoustic: None,
            hosted_instrument: 0,
            hosted_outputs: Vec::new(),
            icon: None,
            midi_channel: 1,
            stereo_width: None,
            midi_program: None,
            midi_bank: None,
            midi_fx: Vec::new(),
            summing_stack: false,
            smart: None,
            extra: Default::default(),
        }
    }

    /// Whether this track is the parent of a track stack: a folder stack (a `Folder` track) or a
    /// Summing Stack (an Aux strip). The tracks indented under it are its children.
    pub fn is_stack_parent(&self) -> bool {
        self.kind == TrackKind::Folder || self.summing_stack
    }
}

/// Colours offered for markers, in the order new markers take them.
/// The parts of a track header Track > Configure Track Header can hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderPart {
    /// The track number.
    Number,
    /// The track's icon.
    Icon,
    /// The track's name.
    Name,
    /// The M, S, R and I buttons.
    Buttons,
    /// The volume slider and its meter.
    Volume,
    /// The pan knob.
    Pan,
}

impl HeaderPart {
    pub const ALL: [HeaderPart; 6] = [
        HeaderPart::Number,
        HeaderPart::Icon,
        HeaderPart::Name,
        HeaderPart::Buttons,
        HeaderPart::Volume,
        HeaderPart::Pan,
    ];

    /// The name the project file stores this part under.
    pub fn name(self) -> &'static str {
        match self {
            HeaderPart::Number => "number",
            HeaderPart::Icon => "icon",
            HeaderPart::Name => "name",
            HeaderPart::Buttons => "buttons",
            HeaderPart::Volume => "volume",
            HeaderPart::Pan => "pan",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }
}
