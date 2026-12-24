//! What a channel strip's controls do to the project: the Audio FX slots, the fader and the pan
//! knob with their groups and automation. Both interfaces draw the strips; this is what their
//! controls change.
use super::{MixerView, StripKey, MASTER_STRIP};
use crate::automation;
use crate::model::{AutoTarget, Insert, Project, SendSlot, TrackKind};
use crate::native_popup::Item;
use crate::plugin_picker::{self, Choice, Pick};
use crate::plugin_ui_prefs::PluginUiMode;
use crate::send_menu::set_send_level;
use prowave_document::fader::lin_to_db;

/// True when another track is soloed and `track` is not: it is silent until solo is released
/// (Logic plays only soloed tracks and greys the others' regions).
pub fn silenced_by_solo(p: &Project, track: usize) -> bool {
    p.tracks.get(track).is_some() && !p.is_soloed(track) && p.any_solo()
}

/// Whether the strip makes no sound: muted, or another track is soloed.
pub fn silent(p: &Project, track: usize) -> bool {
    p.is_muted(track) || silenced_by_solo(p, track)
}

/// What the user chose in an Audio FX slot's menu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum InsertAct {
    Add(Insert),
    Replace(Insert),
    Remove,
    Bypass,
    Open,
    /// A hosted plug-in as its sliders (Logic: View > Controls) instead of its own window.
    Controls,
    Move(isize),
}

/// The effects of strip `i` (a track, or [`MASTER_STRIP`]).
pub fn strip_inserts(p: &Project, i: usize) -> &[Insert] {
    if i == MASTER_STRIP {
        &p.master_inserts
    } else {
        p.tracks.get(i).map_or(&[], |t| &t.inserts)
    }
}

/// A new effect for a picker choice: one of Pro Wave's own, or a hosted plug-in, which joins
/// the session's rack (`crate::hosted_plugins`).
pub fn pick_insert(pick: Pick) -> Insert {
    match pick {
        Pick::Effect(kind) => Insert::new(kind),
        Pick::Plugin(id) => Insert::new_plugin(id),
        Pick::Hosted(info) => Insert::new_hosted(crate::hosted_plugins::add(&info, None)),
    }
}

/// What a choice in the plug-in menu of an Audio FX slot does: on a filled slot a plug-in
/// replaces the one there and "No Plug-in" removes it. The choice joins the recent ones.
pub fn plugin_choice(v: &mut MixerView, choice: Choice, filled: bool) -> InsertAct {
    match choice {
        Choice::NoPlugin => InsertAct::Remove,
        Choice::Pick(pick) => {
            plugin_picker::remember(&mut v.recent_picks, pick.clone());
            let insert = pick_insert(pick);
            if filled {
                InsertAct::Replace(insert)
            } else {
                InsertAct::Add(insert)
            }
        }
    }
}

/// The right-click menu of a filled Audio FX slot: the actions Logic's slot menu has no place
/// for.
pub fn slot_menu_items(fx: Insert, k: usize, count: usize) -> Vec<Item<InsertAct>> {
    let tr = crate::i18n::tr;
    let mut items = vec![Item::action(tr("Open"), InsertAct::Open)];
    if fx.hosted != 0 {
        items.push(Item::action(tr("Controls"), InsertAct::Controls));
    }
    items.push(Item::checked(tr("Bypass"), fx.bypass, InsertAct::Bypass));
    items.push(Item::action(tr("Move Up"), InsertAct::Move(-1)).enabled(k > 0));
    items.push(Item::action(tr("Move Down"), InsertAct::Move(1)).enabled(k + 1 < count));
    items.push(Item::Separator);
    items.push(Item::action(tr("Remove"), InsertAct::Remove));
    items
}

/// Carries out what the user chose in the menu of Audio FX slot `k` of track `i`. Choices that
/// do not fit (a slot that is not there) do nothing.
pub fn apply_insert(p: &mut Project, v: &mut MixerView, i: usize, k: usize, act: InsertAct) {
    // The Stereo Out strip has effects but no automation lanes.
    let (inserts, mut auto) = if i == MASTER_STRIP {
        (&mut p.master_inserts, None)
    } else {
        let Some(t) = p.tracks.get_mut(i) else {
            return;
        };
        (&mut t.inserts, Some(&mut t.auto))
    };
    let filled = k < inserts.len();
    match act {
        InsertAct::Add(insert) => {
            if inserts.len() < prowave_engine::MAX_INSERTS {
                inserts.push(insert);
                v.fx_window = Some((i, inserts.len() - 1));
            }
        }
        InsertAct::Replace(mut insert) if filled => {
            // The slot's window stays on the slot and shows the new plug-in.
            insert.id = inserts[k].id;
            inserts[k] = insert;
            if let Some(a) = auto.as_mut() {
                a.insert_replaced(k);
            }
        }
        InsertAct::Remove if filled => {
            inserts.remove(k);
            if let Some(a) = auto.as_mut() {
                a.insert_removed(k);
            }
            v.fx_window = match v.fx_window {
                Some((t, s)) if t == i && s == k => None,
                Some((t, s)) if t == i && s > k => Some((t, s - 1)),
                other => other,
            };
        }
        InsertAct::Bypass if filled => inserts[k].bypass = !inserts[k].bypass,
        InsertAct::Open if filled => {
            v.fx_window = Some((i, k));
            v.plugin_view_override = None;
            v.plugin_windows.ask(None);
        }
        InsertAct::Controls if filled => {
            v.fx_window = Some((i, k));
            v.plugin_view_override = Some(PluginUiMode::Sliders);
            v.plugin_windows.ask(Some(PluginUiMode::Sliders));
        }
        InsertAct::Move(d) if filled => {
            let to = k as isize + d;
            if to < 0 || to as usize >= inserts.len() {
                return;
            }
            let to = to as usize;
            inserts.swap(k, to);
            if let Some(a) = auto.as_mut() {
                a.insert_swapped(k, to);
            }
            if v.fx_window == Some((i, k)) {
                v.fx_window = Some((i, to));
            } else if v.fx_window == Some((i, to)) {
                v.fx_window = Some((i, k));
            }
        }
        _ => {}
    }
}

/// The bus whose send the strip's fader sets (Sends on Faders), instead of the strip's level.
pub fn fader_bus(p: &Project, v: &MixerView, key: StripKey) -> Option<u16> {
    match key {
        StripKey::Track(i)
            if p.tracks
                .get(i)
                .is_some_and(|t| !matches!(t.kind, TrackKind::Aux | TrackKind::Vca)) =>
        {
            v.sends_on_faders
        }
        _ => None,
    }
}

/// The level of the send to `bus`, in dB, as the fader shows it.
fn send_db(sends: &[SendSlot], bus: u16) -> f32 {
    let level = sends
        .iter()
        .find(|s| s.bus == Some(bus))
        .map_or(0.0, |s| s.level);
    lin_to_db(prowave_engine::send_gain(level)).max(-60.0)
}

/// Where the strip's fader stands, in dB.
pub fn fader_db(p: &Project, v: &MixerView, key: StripKey) -> f32 {
    match key {
        StripKey::Track(i) => match (p.tracks.get(i), fader_bus(p, v, key)) {
            (Some(t), Some(bus)) => send_db(&t.sends, bus),
            (Some(t), None) => automation::shown_value(t, AutoTarget::Volume, p.position_beats),
            (None, _) => 0.0,
        },
        StripKey::StereoOut => lin_to_db(p.master_vol).max(-60.0),
        StripKey::Master => 0.0,
    }
}

/// Whether the fader can be moved: not while the strip plays its automation, and the Master's
/// not yet.
pub fn fader_free(p: &Project, v: &MixerView, key: StripKey) -> bool {
    match key {
        StripKey::Track(i) => {
            fader_bus(p, v, key).is_some()
                || p.tracks
                    .get(i)
                    .is_some_and(|t| automation::editable(t, AutoTarget::Volume))
        }
        StripKey::StereoOut => true,
        StripKey::Master => false,
    }
}

/// The strip's fader moved to `db`. The tracks of its group move by as much.
pub fn move_fader(p: &mut Project, v: &MixerView, key: StripKey, db: f32) {
    match key {
        StripKey::Track(i) if i < p.tracks.len() => match fader_bus(p, v, key) {
            Some(bus) => set_send_level(&mut p.tracks[i].sends, bus, db),
            None => move_track_volume(p, i, db),
        },
        StripKey::StereoOut => p.master_vol = 10f32.powf(db / 20.0).min(2.0),
        _ => {}
    }
}

/// Sets the level of track `i`'s own fader, its group's faders going along, and writes it into
/// automation that records: what a track header's slider does.
pub fn move_track_volume(p: &mut Project, i: usize, db: f32) {
    let Some(track) = p.tracks.get(i) else {
        return;
    };
    let delta = db - track.volume_db;
    automation::moved(&mut p.tracks[i], AutoTarget::Volume, db);
    for j in p.group_mates(i, |g| g.volume) {
        let to = p.tracks[j].volume_db + delta;
        automation::moved(&mut p.tracks[j], AutoTarget::Volume, to);
    }
}

/// A track header's slider was let go.
pub fn release_track_volume(p: &mut Project, i: usize) {
    if i < p.tracks.len() {
        release(p, i, AutoTarget::Volume, |g| g.volume);
    }
}

/// The fader was let go: Touch automation stops writing, on the strip and its group.
pub fn release_fader(p: &mut Project, v: &MixerView, key: StripKey) {
    let StripKey::Track(i) = key else {
        return;
    };
    if fader_bus(p, v, key).is_none() {
        release_track_volume(p, i);
    }
}

/// Where the track's pan knob stands.
pub fn shown_pan(p: &Project, i: usize) -> f32 {
    p.tracks.get(i).map_or(0.0, |t| {
        automation::shown_value(t, AutoTarget::Pan, p.position_beats)
    })
}

/// Whether the track's pan knob can be moved: not while it plays its automation.
pub fn pan_free(p: &Project, i: usize) -> bool {
    p.tracks
        .get(i)
        .is_some_and(|t| automation::editable(t, AutoTarget::Pan))
}

/// The track's pan knob moved to `value`. The tracks of its group move by as much.
pub fn move_pan(p: &mut Project, i: usize, value: f32) {
    if i >= p.tracks.len() {
        return;
    }
    let delta = value - shown_pan(p, i);
    automation::moved(&mut p.tracks[i], AutoTarget::Pan, value);
    for j in p.group_mates(i, |g| g.pan) {
        let to = p.tracks[j].pan + delta;
        automation::moved(&mut p.tracks[j], AutoTarget::Pan, to);
    }
}

/// The pan knob was let go.
pub fn release_pan(p: &mut Project, i: usize) {
    if i < p.tracks.len() {
        release(p, i, AutoTarget::Pan, |g| g.pan);
    }
}

fn release(
    p: &mut Project,
    i: usize,
    target: AutoTarget,
    follows: impl Fn(&crate::model::MixGroup) -> bool,
) {
    let (beat, playing) = (p.position_beats, p.playing);
    for j in std::iter::once(i).chain(p.group_mates(i, follows)) {
        automation::released(&mut p.tracks[j], target, beat, playing);
    }
}
