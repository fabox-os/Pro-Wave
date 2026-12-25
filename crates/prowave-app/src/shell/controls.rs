//! What the value controls change. A drag is one undo step: nothing is recorded while the
//! control is held, and letting it go records what it did.

use gpui::{Context, Window};
use prowave_document::model::{Project, SigPart, SIGNATURE_DENOMINATORS};
use prowave_studio::atmos::panner as atmos;
use prowave_studio::inspector::number::{RegionNum, SoundNum, TrackNum};
use prowave_studio::keys::cmds::step_input;
use prowave_studio::midi_fx_fields::Figure;
use prowave_studio::mixer::edit;
use prowave_studio::piano_quantize::Slide;
use prowave_studio::piano_roll::content::Shown;
use prowave_studio::piano_roll::edit as piano_edit;
use prowave_studio::send_menu;
use prowave_studio::session::Session;
use prowave_studio::tracks_area::{MAX_ROW_H, MIN_ROW_H};
use prowave_studio::transform_fields::Field;
use prowave_studio::{smart_controls, smart_mapping};
use prowave_ui_kit::Edit;

use super::piano::{self, Surface};
use super::plugins;
use super::{score, Shell, StripKey};

/// The narrowest and widest bar of the Tracks area, in points, as in the egui app.
const BAR_W: (f32, f32) = (6.0, 600.0);

/// How big a track sounds in the room, how far apart its sides are and how much of it goes to
/// the LFE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Size,
    Spread,
    Lfe,
}

/// What a value control changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    Volume(StripKey),
    /// The volume slider of a track header: the track's own level, whatever the faders send.
    TrackVolume(usize),
    Pan(usize),
    /// The level of a send: the track and the slot.
    Send(usize, usize),
    /// Sends on Faders: the pan of the track's send to that bus.
    SendPan(usize),
    /// The stereo width of a track in Stereo Pan.
    Width(usize),
    /// A number of a region: the track, the region and which.
    Region(usize, usize, RegionNum),
    /// A number of a track's playback.
    TrackPlay(usize, TrackNum),
    /// A number of the sound a track makes or sends to.
    Sound(usize, SoundNum),
    /// A knob of Smart Controls.
    Smart(usize),
    /// The least and greatest of what a knob does to its `k`th control.
    SmartMin(usize, usize),
    SmartMax(usize, usize),
    /// An axis of a track's place in the Dolby Atmos room.
    Position(usize, usize),
    /// The shape of a track in the room.
    Shape(usize, Shape),
    MasterVolume,
    Tempo,
    /// Beats per bar, at the playhead.
    Beats,
    /// The note value of a beat, as its place in the values a signature takes.
    Unit,
    /// The vertical zoom of the Tracks area.
    RowHeight,
    /// The horizontal zoom.
    BarWidth,
    /// A zoom slider of the Piano Roll: of the keys' height when `true`, else along the song.
    PianoZoom(Surface, bool),
    /// The beat zoom slider of a score.
    ScoreZoom(Surface),
    /// The margins in File > Page Setup….
    PageMargin,
    /// A slider of the Piano Roll's Time Quantize.
    PianoQuantize(Surface, Slide),
    /// The velocity of the selected notes, or of new ones.
    PianoVelocity(Surface),
    /// The velocity and the octave of the Step Input Keyboard.
    StepVelocity,
    StepOctave,
    /// A parameter of the effect in a plug-in window: the window and the parameter.
    Effect(u32, usize),
    /// An end of the range of a field of MIDI Transform: the upper when `true`.
    TransformRange(Field, bool),
    /// A figure of the operation on a field of MIDI Transform.
    TransformFigure(Field, usize),
    /// A figure of a MIDI effect: the track, the slot and which.
    MidiFx(usize, usize, Figure),
}

/// Where a zoom slider stands, from 0 to 1.
pub(super) fn zoom_fraction(session: &Session, param: Param) -> f32 {
    let tracks = &session.ui.tracks;
    let fraction = match param {
        Param::RowHeight => (tracks.row_h - MIN_ROW_H) / (MAX_ROW_H - MIN_ROW_H),
        // A logarithmic scale.
        _ => (tracks.bar_w / BAR_W.0).ln() / (BAR_W.1 / BAR_W.0).ln(),
    };
    fraction.clamp(0.0, 1.0)
}

/// The beats in the bar at the playhead.
pub(super) fn beats(p: &Project) -> u8 {
    p.signature_of_bar(p.beats_to_bar(p.position_beats) as u32)
        .0
}

fn set(session: &mut Session, param: Param, value: f32) {
    if let Param::Effect(key, param) = param {
        return plugins::set_param(session, key, param, value);
    }
    let (p, s) = (&mut session.project, &mut session.ui);
    match param {
        Param::Volume(key) => edit::move_fader(p, &s.mixer, key, value),
        Param::TrackVolume(track) => edit::move_track_volume(p, track, value),
        Param::Pan(track) => edit::move_pan(p, track, value),
        Param::Send(track, slot) => {
            let send = p.tracks.get_mut(track).and_then(|t| t.sends.get_mut(slot));
            if let Some(send) = send {
                send.level = value.clamp(0.0, 1.0);
            }
        }
        Param::SendPan(track) => {
            let on_faders = s.mixer.sends_on_faders;
            let pan = p.tracks.get_mut(track);
            if let Some(pan) = pan.and_then(|t| send_menu::own_pan(t, on_faders)) {
                *pan = value.clamp(-1.0, 1.0);
            }
        }
        Param::Width(track) => {
            if let Some(t) = p.tracks.get_mut(track) {
                t.stereo_width = Some(value.clamp(-1.0, 1.0));
            }
        }
        Param::Region(t, r, num) => {
            if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                num.set(&mut region.params, value.round() as i32);
            }
        }
        Param::TrackPlay(track, num) => {
            if let Some(t) = p.tracks.get_mut(track) {
                num.set(&mut t.params, value.round() as i32);
            }
        }
        Param::Sound(track, num) => {
            if let Some(t) = p.tracks.get_mut(track) {
                num.set(t, value.round() as i32);
            }
        }
        Param::Smart(i) => {
            let scope = smart_controls::scope(p, s);
            let knob = smart_controls::knobs(p, scope)[i].clone();
            let value = value.clamp(0.0, 1.0);
            s.smart.drag = Some((i, value));
            smart_controls::turn(p, scope, &knob, value);
        }
        Param::SmartMin(i, k) | Param::SmartMax(i, k) => {
            let scope = smart_controls::scope(p, s);
            let low = matches!(param, Param::SmartMin(..));
            smart_mapping::edit(p, scope, i, |knob| {
                if let Some(m) = knob.maps.get_mut(k) {
                    let end = if low { &mut m.min } else { &mut m.max };
                    *end = (value / 100.0).clamp(0.0, 1.0);
                }
            });
        }
        Param::Position(track, axis) => {
            let beat = p.position_beats;
            if let Some(t) = p.tracks.get(track) {
                let mut to = atmos::position_at(t, beat);
                if let Some(v) = to.get_mut(axis) {
                    *v = value;
                }
                atmos::move_to(p, track, to);
            }
        }
        Param::Shape(track, shape) => {
            if let Some(t) = p.tracks.get_mut(track) {
                let spatial = &mut t.params.spatial;
                let v = value.clamp(0.0, 1.0);
                match shape {
                    Shape::Size => spatial.size = v,
                    Shape::Spread => spatial.spread = v,
                    Shape::Lfe => spatial.lfe = v,
                }
            }
        }
        Param::MasterVolume => p.master_vol = value.clamp(0.0, 1.0),
        Param::Tempo => p.set_tempo_at(p.position_beats, value),
        Param::Beats => {
            let bar = p.beats_to_bar(p.position_beats) as u32;
            let steps = value.round() as i32 - i32::from(beats(p));
            if steps != 0 {
                p.step_signature_at(bar, SigPart::Numerator, steps);
            }
        }
        Param::Unit => {
            let bar = p.beats_to_bar(p.position_beats) as u32;
            let unit = p.signature_of_bar(bar).1;
            if let Some(now) = SIGNATURE_DENOMINATORS.iter().position(|&d| d == unit) {
                let steps = value.round() as i32 - now as i32;
                if steps != 0 {
                    p.step_signature_at(bar, SigPart::Denominator, steps);
                }
            }
        }
        Param::RowHeight => {
            s.tracks.row_h = MIN_ROW_H + value.clamp(0.0, 1.0) * (MAX_ROW_H - MIN_ROW_H);
        }
        Param::BarWidth => {
            s.tracks.bar_w = BAR_W.0 * (BAR_W.1 / BAR_W.0).powf(value.clamp(0.0, 1.0));
        }
        Param::ScoreZoom(surface) => score::on_surface(s, surface, |s| {
            s.score.beat_px = prowave_studio::score::pointer::zoom_to(value);
        }),
        Param::PageMargin => {
            if let Some(setup) = &mut s.file_menu.page.dialog {
                setup.margin_mm = value;
            }
        }
        Param::PianoZoom(surface, vertical) => piano::on_surface(s, surface, |s| {
            if vertical {
                s.piano.set_vertical_zoom(value.clamp(0.0, 1.0));
            } else {
                s.piano.set_horizontal_zoom(value.clamp(0.0, 1.0));
            }
        }),
        Param::PianoQuantize(surface, slide) => piano::on_surface(s, surface, |s| {
            let v = &mut s.piano;
            slide.set(
                &mut v.quantize,
                &mut v.extras.flam_ticks,
                value.clamp(0.0, 1.0),
            );
        }),
        Param::PianoVelocity(surface) => {
            if let Shown::Notes(t, r) = piano::shown(p, s, surface) {
                let new = (value * 127.0).round().clamp(1.0, 127.0) as u8;
                piano::on_surface(s, surface, |s| {
                    let notes = &mut p.tracks[t].regions[r].notes;
                    piano_edit::set_velocity(&mut s.piano, notes, new);
                });
            }
        }
        Param::StepVelocity => {
            step_input::settings_of(s).velocity = value.round().clamp(1.0, 127.0) as u8;
        }
        Param::StepOctave => {
            step_input::settings_of(s).octave = value.round() as i8;
        }
        Param::Effect(..) => {}
        Param::TransformRange(field, upper) => field.set_range(&mut s.transform.t, upper, value),
        Param::TransformFigure(field, i) => field.set_figure(&mut s.transform.t, i, value),
        Param::MidiFx(track, slot, figure) => {
            let chain = p.tracks.get_mut(track).map(|t| &mut t.midi_fx);
            let slot = chain.and_then(|c| c.get_mut(slot));
            if slot.is_some_and(|s| figure.set(&mut s.fx, value)) {
                p.song_rev += 1;
            }
        }
    }
}

/// The control was let go: automation stops writing.
fn release(session: &mut Session, param: Param) {
    if let Param::Effect(key, param) = param {
        return plugins::release_param(session, key, param);
    }
    let (p, s) = (&mut session.project, &mut session.ui);
    match param {
        Param::Volume(key) => edit::release_fader(p, &s.mixer, key),
        Param::TrackVolume(track) => edit::release_track_volume(p, track),
        Param::Pan(track) => edit::release_pan(p, track),
        Param::Smart(i) => {
            s.smart.drag = None;
            let scope = smart_controls::scope(p, s);
            let knob = smart_controls::knobs(p, scope)[i].clone();
            smart_controls::release(p, scope, &knob);
        }
        Param::Position(track, _) => atmos::release(p, track),
        // The engine's song is built with these: once, when the field is let go.
        Param::Region(..) | Param::TrackPlay(..) => p.song_rev += 1,
        Param::PianoVelocity(surface) => {
            piano::on_surface(s, surface, |s| piano_edit::commit(p, &mut s.piano, false));
        }
        _ => {}
    }
}

impl Shell {
    /// Follows the gesture of a value control.
    pub(super) fn edit(
        &mut self,
        param: Param,
        gesture: Edit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match gesture {
            Edit::Begin => {
                self.driver.dragging = true;
                if let Param::Effect(key, _) = param {
                    self.plugin_grabbed(key);
                }
            }
            Edit::Change(value) => {
                set(&mut self.session, param, value);
                self.tick(window, cx);
            }
            Edit::End => {
                release(&mut self.session, param);
                self.driver.dragging = false;
                if matches!(param, Param::Effect(..)) {
                    self.plugin_released();
                }
                self.acted(window, cx);
            }
        }
    }
}
