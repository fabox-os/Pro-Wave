//! The rows of a channel strip, and which of them the Mixer shows (Logic: View > Configure
//! Channel Strip Components).

use egui::Ui;

use super::MAX_SENDS;
use crate::i18n::tr;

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

/// The mixer's View > Channel Strip Components menu.
pub(super) fn menu(ui: &mut Ui, hidden: &mut Hidden) {
    ui.menu_button(tr("Channel Strip Components"), |ui| {
        for part in Part::ALL {
            if ui
                .selectable_label(!hidden.has(part), tr(part.name()))
                .clicked()
            {
                hidden.toggle(part);
            }
        }
        ui.separator();
        if ui.button(tr("Show All")).clicked() {
            *hidden = Hidden::default();
            ui.close();
        }
    });
}

/// Where a hidden row is put: far above the window, where nothing is drawn or clicked.
const OFF: f32 = -100_000.0;

/// Vertical positions of the strip rows (shared by every strip so rows line up).
pub struct Rows {
    pub(super) setting: f32,
    pub(super) gain_red: f32,
    pub(super) eq: f32,
    pub(super) midi_fx: f32,
    pub(super) input: f32,
    pub(super) fx: f32,
    pub(super) fx_rows: usize,
    pub(super) sends: f32,
    pub(super) send_rows: usize,
    pub(super) output: f32,
    pub(super) group: f32,
    pub(super) automation: f32,
    /// The track icon's row (24 points), or None when the strips have no icon (the Inspector).
    pub(super) icon: Option<f32>,
    pub(super) pan: f32,
    pub(super) db: f32,
    pub(super) fader_top: f32,
}

/// The rows of a strip from `top` down, all of them (the Inspector's strips). `icon` gives the
/// track icon row between Automation and Pan (the Mixer has it; Logic's Inspector strip does
/// not).
pub fn rows(top: f32, fx_rows: usize, send_rows: usize, icon: bool) -> Rows {
    rows_without(top, fx_rows, send_rows, icon, Hidden::default())
}

/// The rows of a strip from `top` down, leaving out the `hidden` ones.
pub fn rows_without(
    top: f32,
    fx_rows: usize,
    send_rows: usize,
    icon: bool,
    hidden: Hidden,
) -> Rows {
    let fx_rows = fx_rows.max(2);
    let send_rows = send_rows.clamp(1, MAX_SENDS);
    let mut y = top + 6.0;
    let mut place = |part: Part, height: f32| {
        if hidden.has(part) {
            return OFF;
        }
        let at = y;
        y += height;
        at
    };
    let setting = place(Part::Setting, 20.0);
    let gain_red = place(Part::GainReduction, 12.0);
    let eq = place(Part::Eq, 28.0);
    let midi_fx = place(Part::MidiFx, 22.0);
    let input = place(Part::Input, 22.0);
    let fx = place(Part::AudioFx, fx_rows as f32 * 17.0 + 4.0);
    let sends = place(Part::Sends, send_rows as f32 * 17.0 + 3.0);
    let output = place(Part::Output, 20.0);
    let group = place(Part::Group, 20.0);
    let automation = place(Part::Automation, 22.0);
    let icon = (icon && !hidden.has(Part::Icon)).then(|| place(Part::Icon, 30.0));
    let pan = place(Part::Pan, 30.0);
    let db = y;
    Rows {
        setting,
        gain_red,
        eq,
        midi_fx,
        input,
        fx,
        fx_rows,
        sends,
        send_rows,
        output,
        group,
        automation,
        icon,
        pan,
        db,
        fader_top: db + 18.0,
    }
}
