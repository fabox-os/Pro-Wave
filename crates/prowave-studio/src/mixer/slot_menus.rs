//! The menus of a channel strip's other slots (Setting, Input, Output, Group) and what their
//! entries do.
use super::{bus_pages, CopiedStrip, MixerView};
use crate::audio_rec::InputChoice;
use crate::i18n::{tr, trf};
use crate::model::{Project, TrackKind};
use crate::native_popup::Item;
use prowave_engine::InputSource;

/// The Aux strips and the bus each listens to, as (bus, name) for the send menus' "Bus N › name"
/// lines. An Aux past the last bus listens to none and is left out.
pub fn aux_bus_names(p: &Project) -> Vec<(u16, String)> {
    p.tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Aux)
        .map(|(i, t)| (p.aux_bus_of(i), t.name.clone()))
        .filter(|(bus, _)| *bus != 0)
        .collect()
}

/// The buses a track's sends go to.
pub fn send_buses(p: &Project, i: usize) -> Vec<Option<u16>> {
    p.tracks
        .get(i)
        .map_or_else(Vec::new, |t| t.sends.iter().map(|s| s.bus).collect())
}

/// A send that was just pointed at a bus nothing listens to gets its Aux strip, as in Logic.
/// Only a change made now does: a project that came with such a send keeps it as it is.
/// `before` is [`send_buses`] before the change.
pub fn add_auxes_for_new_sends(p: &mut Project, i: usize, before: &[Option<u16>]) {
    let after = send_buses(p, i);
    if after != before {
        for bus in after.into_iter().flatten() {
            p.add_aux_for_bus(bus);
        }
    }
}

/// Stereo Out (0), then the buses as the send menu lists them: 32, then submenus of 32.
pub fn output_items(current: u16) -> Vec<Item<u16>> {
    let mut items = vec![Item::checked(tr("Stereo Out"), current == 0, 0u16)];
    items.extend(bus_pages(|b| {
        Item::checked(trf("Bus {}", &[&b]), current == b, b)
    }));
    items
}

/// The lines of an audio track's Input menu that say what it records (not the device): No
/// Input, the mono inputs, the stereo pairs as Logic names them ("Input 1 + 2"), then the Bus
/// submenu. `make` is what picking a line means.
pub fn source_items<A: Clone>(
    current: InputSource,
    channels: u16,
    make: impl Fn(InputSource) -> A,
) -> Vec<Item<A>> {
    let line = |s: InputSource, text: String| Item::checked(text, current == s, make(s));
    let mut items = vec![line(InputSource::None, tr("No Input").to_string())];
    if channels > 0 {
        items.push(Item::Separator);
        items.extend(
            (0..channels).map(|c| line(InputSource::Mono(c), trf("Input {}", &[&(c + 1)]))),
        );
    }
    let pairs: Vec<u16> = (0..channels.saturating_sub(1)).step_by(2).collect();
    if !pairs.is_empty() {
        items.push(Item::Separator);
        items.extend(pairs.into_iter().map(|c| {
            line(
                InputSource::Stereo(c),
                trf("Input {}", &[&format!("{} + {}", c + 1, c + 2)]),
            )
        }));
    }
    items.push(Item::Separator);
    items.push(Item::sub(
        tr("Bus"),
        bus_pages(|b| {
            Item::checked(
                trf("Bus {}", &[&b]),
                current == InputSource::Bus(b),
                make(InputSource::Bus(b)),
            )
        }),
    ));
    items
}

/// A line of an audio strip's Input menu: an input of the track, or the device itself (`None`:
/// the system's default).
#[derive(Clone, PartialEq, Debug)]
pub enum InputPick {
    Source(InputSource),
    Device(Option<String>),
}

/// An audio strip's Input menu: what the track records and the device the inputs come from.
pub fn input_items(source: InputSource, inputs: &InputChoice) -> Vec<Item<InputPick>> {
    let mut items = source_items(source, inputs.channels(), InputPick::Source);
    items.push(Item::Separator);
    let mut devices = vec![Item::checked(
        tr("System Default"),
        inputs.device.is_none(),
        InputPick::Device(None),
    )];
    for d in &inputs.devices {
        let on = inputs.device.as_deref() == Some(d.id.as_str());
        devices.push(Item::checked(
            d.name.clone(),
            on,
            InputPick::Device(Some(d.id.clone())),
        ));
    }
    if inputs.devices.is_empty() {
        devices.push(Item::Label(tr("No audio input found").to_string()));
    }
    items.push(Item::sub(tr("Input Device"), devices));
    items
}

/// Carries out a choice of the Input menu for the audio track `i`.
pub fn apply_input(p: &mut Project, inputs: &mut InputChoice, i: usize, pick: InputPick) {
    match pick {
        InputPick::Source(source) => {
            if let Some(t) = p.tracks.get_mut(i) {
                t.input = source;
            }
        }
        InputPick::Device(device) => inputs.pick(device),
    }
}

/// The lines of an Aux strip's Input menu: the Bus submenu only (an Aux takes a bus, never a
/// device input), with the bus it listens to checked.
pub fn aux_bus_items(current: u16) -> Vec<Item<u16>> {
    vec![Item::sub(
        tr("Bus"),
        bus_pages(|b| Item::checked(trf("Bus {}", &[&b]), current == b, b)),
    )]
}

/// The lines of an External MIDI strip's port menu: No Port, then the MIDI output ports the
/// system has. A port that is gone stays on the list, checked, so that its name is not lost.
pub fn port_items<A: Clone>(
    current: Option<&str>,
    ports: &[String],
    make: impl Fn(Option<String>) -> A,
) -> Vec<Item<A>> {
    let mut items = vec![Item::checked(tr("No Port"), current.is_none(), make(None))];
    if let Some(name) = current {
        if !ports.iter().any(|p| p == name) {
            items.push(Item::checked(name, true, make(Some(name.to_string()))));
        }
    }
    items.extend(ports.iter().map(|name| {
        Item::checked(
            name.clone(),
            current == Some(name.as_str()),
            make(Some(name.clone())),
        )
    }));
    items
}

/// A line of the Group menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupPick {
    Group(Option<usize>),
    NewGroup,
    /// One of the things a group moves together: volume, pan, mute, solo (0 to 3).
    Link(u8),
    Delete(usize),
    Vca(Option<usize>),
}

/// The mix group of track `i`, if it has one that exists.
pub fn group_of(p: &Project, i: usize) -> Option<usize> {
    p.tracks
        .get(i)
        .and_then(|t| t.group)
        .filter(|g| *g < p.groups.len())
}

/// What the Group slot of track `i` reads: its mix group, else the VCA track that moves its
/// level, else nothing.
pub fn group_name(p: &Project, i: usize) -> String {
    match group_of(p, i) {
        Some(g) => p.groups[g].name.clone(),
        None => p.vca_of(i).map(|v| v.name.clone()).unwrap_or_default(),
    }
}

/// The menu of the Group slot: pick a mix group, make a new one, change what the group moves
/// together, or pick one of the project's VCA tracks.
pub fn group_items(p: &Project, i: usize) -> Vec<Item<GroupPick>> {
    let group = group_of(p, i);
    let mut items = vec![Item::checked(
        tr("No Group"),
        group.is_none(),
        GroupPick::Group(None),
    )];
    for (k, g) in p.groups.iter().enumerate() {
        items.push(Item::checked(
            g.name.clone(),
            group == Some(k),
            GroupPick::Group(Some(k)),
        ));
    }
    items.push(Item::action(tr("New Group"), GroupPick::NewGroup));
    if let Some(k) = group {
        let g = &p.groups[k];
        let settings = ["Volume", "Pan", "Mute", "Solo"]
            .into_iter()
            .zip([g.volume, g.pan, g.mute, g.solo])
            .enumerate()
            .map(|(n, (name, on))| Item::checked(tr(name), on, GroupPick::Link(n as u8)))
            .collect();
        items.push(Item::sub(tr("Group Settings"), settings));
        items.push(Item::action(tr("Delete Group"), GroupPick::Delete(k)));
    }
    let current = p.tracks.get(i).and_then(|t| t.vca);
    let mut vcas = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Vca)
        .peekable();
    if vcas.peek().is_some() {
        items.push(Item::Separator);
        items.push(Item::checked(
            tr("No VCA"),
            current.is_none(),
            GroupPick::Vca(None),
        ));
        for (j, t) in vcas {
            items.push(Item::checked(
                t.name.clone(),
                current == Some(j),
                GroupPick::Vca(Some(j)),
            ));
        }
    }
    items
}

/// A new mix group for track `i`.
pub fn new_group(p: &mut Project, i: usize) {
    let n = p.groups.len() + 1;
    if let Some(k) = p.add_group(&format!("Group {n}")) {
        p.assign_group(i, Some(k));
    }
}

/// Carries out a choice of the Group menu of track `i`.
pub fn apply_group(p: &mut Project, i: usize, pick: GroupPick) {
    match pick {
        GroupPick::Group(group) => {
            p.assign_group(i, group);
        }
        GroupPick::NewGroup => new_group(p, i),
        GroupPick::Link(n) => {
            if let Some(g) = group_of(p, i).and_then(|k| p.groups.get_mut(k)) {
                let flag = match n {
                    0 => &mut g.volume,
                    1 => &mut g.pan,
                    2 => &mut g.mute,
                    _ => &mut g.solo,
                };
                *flag = !*flag;
            }
        }
        GroupPick::Delete(k) => {
            p.delete_group(k);
        }
        GroupPick::Vca(vca) => {
            p.assign_vca(i, vca);
        }
    }
}

/// What the Setting slot's menu does with the strip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingPick {
    Copy,
    Paste,
    Reset,
}

/// The menu of a strip's Setting slot: copy, paste or clear what is on the strip.
pub fn setting_items(can_paste: bool) -> Vec<Item<SettingPick>> {
    vec![
        Item::action(tr("Copy Channel Strip"), SettingPick::Copy),
        Item::action(tr("Paste Channel Strip"), SettingPick::Paste).enabled(can_paste),
        Item::Separator,
        Item::action(tr("Reset Channel Strip"), SettingPick::Reset),
    ]
}

/// Carries out a choice of the Setting menu of track `i`.
pub fn apply_setting(p: &mut Project, v: &mut MixerView, i: usize, pick: SettingPick) {
    let Some(t) = p.tracks.get_mut(i) else {
        return;
    };
    match pick {
        SettingPick::Copy => v.copied = Some(CopiedStrip::of(t)),
        SettingPick::Paste => {
            if let Some(c) = &v.copied {
                c.paste(t);
            }
        }
        SettingPick::Reset => {
            t.inserts.clear();
            t.sends.clear();
            t.volume_db = 0.0;
            t.pan = 0.0;
        }
    }
}

/// Selects every audio track's strip.
pub fn select_audio_strips(p: &mut Project, extra: &mut Vec<usize>) {
    let mut audio = (0..p.tracks.len()).filter(|&i| p.tracks[i].kind == TrackKind::Audio);
    if let Some(first) = audio.next() {
        *extra = audio.collect();
        p.selected_track = first;
    }
}

/// Every selected strip takes the copied settings, as in Logic.
pub fn paste_strips(p: &mut Project, c: &CopiedStrip, onto: &[usize]) {
    for &i in onto {
        if let Some(t) = p.tracks.get_mut(i) {
            c.paste(t);
        }
    }
}
