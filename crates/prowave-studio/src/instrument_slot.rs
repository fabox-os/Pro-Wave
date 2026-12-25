//! The instrument slot of a software instrument strip (Logic: the green Instrument slot). Its
//! menu lists only instruments Pro Wave really plays, the installed instrument plug-ins and
//! "No Instrument", which silences the track.
use crate::hosted_plugins;
use crate::hosted_plugins::PluginInfo;
use crate::native_popup::Item;
use prowave_instruments::Kind;

use crate::i18n::tr;
use crate::instruments::quick::QuickDef;
use crate::model::DeepwaterUse;
use crate::model::EPianoUse;
use crate::model::SamplerUse;
use crate::model::Track;
use crate::sampler_load::SamplerSource;
use crate::synth_use::SynthUse;
/// One line of the instrument menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    /// The track plays nothing.
    None,
    /// The built-in synth patch a new track plays.
    Synth,
    ElectricPiano,
    Deepwater,
    DrumMachine,
    /// A pad of the Drum Machine above: the track of its stack (see `drum_tracks.rs`).
    Pad,
    /// The synthesized acoustic kits.
    DrumKit,
    Sampler,
    QuickSampler,
    /// A SoundFont, loaded from the Inspector.
    SoundFont,
    /// One of the software instruments of `prowave_instruments`.
    Plugin(Kind),
    /// The instrument plug-in the track plays (its number in `crate::hosted_plugins`).
    Hosted(u32),
    /// Not the instrument in the slot: the menu line of an installed instrument plug-in.
    Installed(&'static PluginInfo),
    /// Not an instrument: the menu line that opens the window of the one in the slot.
    Window,
}

impl Instrument {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => tr("No Instrument"),
            Self::Synth => tr("Synth"),
            Self::ElectricPiano => tr("Electric Piano"),
            Self::Deepwater => "Deepwater",
            Self::DrumMachine => tr("Drum Machine"),
            Self::DrumKit => tr("Drum Kit Designer"),
            Self::Sampler => tr("Sampler"),
            Self::QuickSampler => tr("Quick Sampler"),
            Self::SoundFont => "SoundFont",
            // Instrument names are not translated, as in Logic.
            Self::Plugin(kind) => kind.name(),
            Self::Hosted(plugin) => hosted_plugins::name(plugin),
            Self::Installed(info) => &info.name,
            Self::Window => tr("Open Instrument Window"),
            Self::Pad => tr("Drum Pad"),
        }
    }
}

/// What the track plays, in the order the engine gives the instruments.
pub fn current(t: &Track) -> Instrument {
    if t.hosted_instrument != 0 {
        Instrument::Hosted(t.hosted_instrument)
    } else if t.acoustic.is_some() {
        Instrument::DrumKit
    } else if t.drums.is_some() {
        Instrument::DrumMachine
    } else if t.deepwater.is_some() {
        Instrument::Deepwater
    } else if let Some(sampler) = &t.sampler {
        match sampler.source {
            SamplerSource::Quick(_) => Instrument::QuickSampler,
            _ => Instrument::Sampler,
        }
    } else if t.epiano.is_some() {
        Instrument::ElectricPiano
    } else if t.soundfont.is_some() {
        Instrument::SoundFont
    } else if let Some(synth) = &t.synth {
        Instrument::Plugin(synth.kind)
    } else if t.pad.is_some() {
        Instrument::Pad
    } else if t.no_instrument {
        Instrument::None
    } else {
        Instrument::Synth
    }
}

/// The name the slot shows; `None` for an empty slot. A track with a named built-in sound (a
/// drum kit) shows that name.
pub fn label(t: &Track) -> Option<&'static str> {
    match current(t) {
        Instrument::None => None,
        Instrument::Synth => Some(t.instrument.unwrap_or_else(|| Instrument::Synth.name())),
        other => Some(other.name()),
    }
}

/// The menu's lines. The SoundFont needs a file, so it is only listed while the track has
/// one.
pub fn items(current: Instrument) -> Vec<Item<Instrument>> {
    let line = |i: Instrument| Item::checked(i.name(), current == i, i);
    let mut items = Vec::new();
    if has_window(current) {
        // First, where a long menu cannot hide it.
        items.push(Item::action(Instrument::Window.name(), Instrument::Window));
        items.push(Item::Separator);
    }
    items.extend([line(Instrument::None), Item::Separator]);
    items.extend(
        [
            Instrument::Synth,
            Instrument::ElectricPiano,
            Instrument::Deepwater,
            Instrument::DrumMachine,
            Instrument::DrumKit,
            Instrument::Sampler,
            Instrument::QuickSampler,
        ]
        .map(line),
    );
    if current == Instrument::SoundFont {
        items.push(line(current));
    }
    items.push(Item::Separator);
    items.extend(Kind::ALL.map(Instrument::Plugin).map(line));
    items.extend(plugin_lines(current, &hosted_plugins::instruments()));
    items
}

/// The installed instrument plug-ins in a submenu for each manufacturer (Logic: AU
/// Instruments), after the track's own when it is not among them.
pub fn plugin_lines(current: Instrument, installed: &[PluginInfo]) -> Vec<Item<Instrument>> {
    let playing = match current {
        Instrument::Hosted(plugin) => hosted_plugins::info(plugin),
        _ => None,
    };
    let same = |a: &PluginInfo, b: &PluginInfo| a.format == b.format && a.id == b.id;
    let mut lines = Vec::new();
    if let Some(info) = &playing {
        if !installed.iter().any(|i| same(i, info)) {
            lines.push(Item::checked(&info.name, true, current));
        }
    }
    if !installed.is_empty() {
        // The catalog is sorted by manufacturer, so each one's instruments are together.
        let vendors = installed
            .chunk_by(|a, b| a.vendor.eq_ignore_ascii_case(&b.vendor))
            .map(|group| {
                let vendor = match group[0].vendor.as_str() {
                    "" => "—",
                    vendor => vendor,
                };
                let instruments = group
                    .iter()
                    .map(|info| {
                        let checked = playing.as_ref().is_some_and(|p| same(p, info));
                        let name = format!("{} ({})", info.name, info.format.name());
                        let line = Instrument::Installed(hosted_plugins::keep(info));
                        Item::checked(name, checked, line)
                    })
                    .collect();
                Item::sub(vendor, instruments)
            })
            .collect();
        lines.push(Item::sub(tr("Plug-in Instruments"), vendors));
    }
    if !lines.is_empty() {
        lines.insert(0, Item::Separator);
    }
    lines
}

/// Whether `instrument` has a window of its own (`synth_window.rs`).
pub fn has_window(instrument: Instrument) -> bool {
    matches!(
        instrument,
        Instrument::Plugin(_)
            | Instrument::Hosted(_)
            | Instrument::ElectricPiano
            | Instrument::QuickSampler
            | Instrument::Pad
    )
}

/// Makes the track play `pick`, taking away the instrument it played before.
pub fn pick(t: &mut Track, pick: Instrument) {
    if current(t) == pick || pick == Instrument::Window {
        return;
    }
    // The plug-in the track plays already keeps its settings.
    if let (Instrument::Hosted(plugin), Instrument::Installed(info)) = (current(t), pick) {
        if hosted_plugins::info(plugin).is_some_and(|i| i.format == info.format && i.id == info.id)
        {
            return;
        }
    }
    // The old plug-in's own window goes with it.
    crate::synth_window::close_editor(t.hosted_instrument);
    crate::instruments::clear(t);
    t.no_instrument = pick == Instrument::None;
    match pick {
        Instrument::ElectricPiano => t.epiano = Some(EPianoUse::default()),
        Instrument::Deepwater => t.deepwater = Some(DeepwaterUse::default()),
        Instrument::DrumMachine => t.drums = Some(crate::drum_kit::DrumsUse::new()),
        Instrument::Plugin(kind) => t.synth = Some(SynthUse::new(kind)),
        Instrument::DrumKit => t.acoustic = Some(Default::default()),
        Instrument::Sampler => {
            t.sampler = Some(SamplerUse::new(SamplerSource::Custom("Sampler".into())));
        }
        Instrument::QuickSampler => {
            let empty = SamplerSource::Quick(Box::new(QuickDef::new("")));
            t.sampler = Some(SamplerUse::new(empty));
        }
        Instrument::Installed(info) => t.hosted_instrument = hosted_plugins::add(info, None),
        Instrument::None
        | Instrument::Synth
        | Instrument::SoundFont
        | Instrument::Hosted(_)
        | Instrument::Pad
        | Instrument::Window => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    fn keys() -> Track {
        Track::new("Keys", TrackKind::Instrument)
    }

    #[test]
    fn a_new_track_plays_the_synth() {
        let t = keys();
        assert_eq!(current(&t), Instrument::Synth);
        assert_eq!(label(&t), Some("Synth"));
    }

    #[test]
    fn no_instrument_empties_the_slot_and_picking_again_brings_sound_back() {
        let mut t = keys();
        pick(&mut t, Instrument::None);
        assert!(t.no_instrument);
        assert_eq!(label(&t), None);
        pick(&mut t, Instrument::Synth);
        assert!(!t.no_instrument);
    }

    #[test]
    fn one_instrument_replaces_the_other() {
        let mut t = keys();
        pick(&mut t, Instrument::ElectricPiano);
        assert!(t.epiano.is_some());
        pick(&mut t, Instrument::DrumMachine);
        assert!(t.drums.is_some() && t.epiano.is_none());
        pick(&mut t, Instrument::Deepwater);
        assert!(t.deepwater.is_some() && t.drums.is_none());
        for i in [
            Instrument::DrumKit,
            Instrument::Sampler,
            Instrument::QuickSampler,
        ] {
            pick(&mut t, i);
            assert_eq!(current(&t), i);
            assert!(t.deepwater.is_none() && label(&t).is_some());
        }
        pick(&mut t, Instrument::DrumMachine);
        assert!(t.acoustic.is_none() && t.sampler.is_none());
    }

    #[test]
    fn every_software_instrument_can_be_chosen_and_offers_its_window() {
        let mut t = keys();
        for kind in Kind::ALL {
            pick(&mut t, Instrument::Plugin(kind));
            assert_eq!(current(&t), Instrument::Plugin(kind));
            assert_eq!(label(&t), Some(kind.name()));
            let listed = |a: Instrument| {
                items(current(&t))
                    .iter()
                    .any(|i| matches!(i, Item::Action { action, .. } if *action == a))
            };
            assert!(listed(Instrument::Plugin(kind)) && listed(Instrument::Window));
        }
        pick(&mut t, Instrument::Window);
        assert!(t.synth.is_some(), "opening the window changes nothing");
        pick(&mut t, Instrument::ElectricPiano);
        assert!(t.synth.is_none() && t.epiano.is_some());
    }

    fn installed(name: &str) -> &'static PluginInfo {
        hosted_plugins::keep(&PluginInfo {
            format: hosted_plugins::Format::Clap,
            id: format!("org.test.slot.{name}"),
            name: name.to_string(),
            vendor: "Test".to_string(),
            path: "/nonexistent/slot.clap".into(),
            instrument: true,
        })
    }

    #[test]
    fn an_installed_instrument_plug_in_is_picked_kept_and_replaced() {
        let mut t = keys();
        let info = installed("One");
        pick(&mut t, Instrument::Installed(info));
        let plugin = t.hosted_instrument;
        assert_eq!(current(&t), Instrument::Hosted(plugin));
        assert_eq!(label(&t), Some("One"));
        assert!(has_window(current(&t)));
        // Picking it again keeps the one that is there, with its settings.
        pick(&mut t, Instrument::Installed(info));
        assert_eq!(t.hosted_instrument, plugin);
        pick(&mut t, Instrument::Installed(installed("Two")));
        assert_ne!(t.hosted_instrument, plugin);
        pick(&mut t, Instrument::ElectricPiano);
        assert_eq!(
            (t.hosted_instrument, current(&t)),
            (0, Instrument::ElectricPiano)
        );
    }

    #[test]
    fn the_menu_lists_instrument_plug_ins_by_manufacturer() {
        let mut t = keys();
        let info = installed("Listed");
        let lines = plugin_lines(current(&t), std::slice::from_ref(info));
        assert!(matches!(
            lines.as_slice(),
            [Item::Separator, Item::Sub { items, .. }]
                if matches!(items.as_slice(), [Item::Sub { text, .. }] if text == "Test")
        ));
        assert!(plugin_lines(current(&t), &[]).is_empty());
        // One that is in the slot but no longer installed is still listed, checked.
        pick(&mut t, Instrument::Installed(info));
        let lines = plugin_lines(current(&t), &[]);
        assert!(matches!(
            lines.as_slice(),
            [Item::Separator, Item::Action { checked: true, text, .. }] if text == "Listed"
        ));
    }

    #[test]
    fn a_loaded_file_instrument_is_listed_and_kept_when_picked_again() {
        let mut t = keys();
        t.soundfont = Some(crate::model::SoundFontUse {
            path: "GM.sf2".into(),
            bank: 0,
            program: 0,
        });
        let now = current(&t);
        assert_eq!(now, Instrument::SoundFont);
        assert!(items(now).iter().any(|i| matches!(
            i,
            Item::Action {
                checked: true,
                action: Instrument::SoundFont,
                ..
            }
        )));
        pick(&mut t, Instrument::SoundFont);
        assert!(t.soundfont.is_some());
    }

    /// An Instrument track with the starting Drum Machine kit.
    fn drum_project() -> (crate::model::Project, usize) {
        let mut p = crate::model::Project::empty();
        let i = p.add_track(TrackKind::Instrument);
        p.tracks[i].drums = Some(crate::drum_kit::DrumsUse::new());
        assert!(p.sync_pad_tracks());
        (p, i)
    }

    #[test]
    fn a_pads_track_given_an_instrument_plays_that_and_leaves_the_pad_empty() {
        let (mut p, i) = drum_project();
        let kick = p.pad_track(i, 0).expect("kick");
        assert_eq!(current(&p.tracks[kick]), Instrument::Pad);
        pick(&mut p.tracks[kick], Instrument::ElectricPiano);
        assert!(p.sync_pad_tracks());
        assert_eq!(p.tracks[kick].pad, None);
        assert!(p.tracks[kick].epiano.is_some());
        let kit = p.tracks[i].drums.as_ref().expect("a kit");
        assert_eq!(
            kit.pads[0].settings.kind,
            prowave_engine::drum_machine::PadKind::Empty
        );
        assert_eq!(p.pad_track(i, 0), None);
    }
}
