//! The rows of a channel strip, and which of them the Mixer shows (Logic: View > Configure
//! Channel Strip Components).

/// A row of the channel strip that can be hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Setting,
    GainReduction,
    Eq,
    MidiFx,
    Input,
    AudioFx,
    Sends,
    Output,
    Group,
    Automation,
    Icon,
    Pan,
}

impl Part {
    pub const ALL: [Part; 12] = [
        Part::Setting,
        Part::GainReduction,
        Part::Eq,
        Part::MidiFx,
        Part::Input,
        Part::AudioFx,
        Part::Sends,
        Part::Output,
        Part::Group,
        Part::Automation,
        Part::Icon,
        Part::Pan,
    ];

    /// The name of the row, as the row labels give it.
    pub fn name(self) -> &'static str {
        match self {
            Part::Setting => "Setting",
            Part::GainReduction => "Gain Reduction",
            Part::Eq => "EQ",
            Part::MidiFx => "MIDI FX",
            Part::Input => "Input",
            Part::AudioFx => "Audio FX",
            Part::Sends => "Sends",
            Part::Output => "Output",
            Part::Group => "Group",
            Part::Automation => "Automation",
            Part::Icon => "Track Icon",
            Part::Pan => "Pan",
        }
    }
}

/// The rows the Mixer leaves out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hidden(u16);

impl Hidden {
    pub fn has(self, part: Part) -> bool {
        self.0 & (1 << part as u16) != 0
    }

    pub fn toggle(&mut self, part: Part) {
        self.0 ^= 1 << part as u16;
    }
}
