//! The song and the mixes the engine is given for a project.
use super::*;

/// Play, or with Record and Count-in on, the bars of clicks set in Project Settings >
/// Recording first.
pub(super) fn start_command(p: &Project) -> Command {
    if !(p.recording && p.count_in) {
        return Command::Play;
    }
    let bar = p.beats_to_bar(p.position_beats).floor().max(0.0) as u32;
    let (clicks, unit) = p.signature_of_bar(bar);
    Command::CountIn {
        clicks: clicks.saturating_mul(p.count_in_bars.clamp(1, 4)),
        beats_per_click: 4.0 / f64::from(unit.max(1)),
    }
}

/// The audio tracks whose I button is on and whose input is a device channel (a track that
/// hears a bus gets it through its route instead, see [`route_of`]).
pub(super) fn monitors_of(p: &Project) -> Vec<MonitorTrack> {
    p.tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Audio && t.monitor)
        .filter_map(|(i, t)| {
            let (channel, stereo) = match t.input {
                InputSource::Mono(c) => (c, false),
                InputSource::Stereo(c) => (c, true),
                InputSource::None | InputSource::Bus(_) => return None,
            };
            Some(MonitorTrack {
                track: i.min(usize::from(u16::MAX)) as u16,
                channel,
                stereo,
            })
        })
        .take(MAX_MONITORS)
        .collect()
}

/// The new bank of the effect in `slot` of `track`.
pub(super) fn bank_command(track: u16, slot: usize, insert: &Insert) -> Command {
    Command::SetFxBank {
        track,
        slot: slot as u8,
        bank: crate::fx_banks::of(insert.kind, insert.bank).into_boxed_slice(),
    }
}

/// The effects as a chain the audio thread can run (made here, off that thread).
pub fn chain_of(inserts: &[Insert], sample_rate: f32) -> Box<Chain> {
    Box::new(Chain::new(
        inserts
            .iter()
            .map(|i| {
                if i.hosted != 0 {
                    let mut fx = crate::hosted_plugins::fx(i.hosted, i.bypass, sample_rate);
                    fx.set_side_bus(usize::from(i.side));
                    fx
                } else {
                    let mut fx = Fx::new(i.kind, i.params, i.bypass, sample_rate);
                    if i.bank.is_some() {
                        fx.set_bank(&crate::fx_banks::of(i.kind, i.bank));
                    }
                    // A LADSPA plug-in is started here, off the audio thread. One that cannot
                    // start leaves its slot passing the sound through (with the same delay).
                    if let Some(id) = i.plugin {
                        match crate::plugins::load_effect(id, sample_rate) {
                            Ok(plugin) => fx.set_plugin(plugin),
                            Err(e) => tracing::warn!("plug-in {}: {e}", crate::plugins::name(id)),
                        }
                    }
                    fx
                }
            })
            .collect(),
    ))
}

/// What is added to a lane's value: the VCA's level on a fader lane, and the offset of a Trim
/// pass.
pub fn lane_offset(p: &Project, i: usize, target: AutoTarget) -> f32 {
    let trim = crate::trim::offset(&p.tracks[i], target).map_or(0.0, |(offset, _)| offset);
    let vca = match target {
        AutoTarget::Volume => p.vca_of(i).map_or(0.0, |v| v.volume_db),
        _ => 0.0,
    };
    vca + trim
}

/// Engine track number for UI track `i`. Tracks past the engine's `MAX_TRACKS` have none:
/// they are left out of the song (silent) instead of being folded onto the last track.
pub(super) fn track_index(i: usize) -> Option<u16> {
    (i < MAX_TRACKS).then_some(i as u16)
}

/// The mix the engine plays track `i` with: its fader and its VCA's, Mute and Solo from the
/// track or its VCA.
pub(super) fn mix_of(p: &Project, i: usize) -> Mix {
    let (gain_db, mute, solo) = p.track_mix_of(i);
    Mix {
        gain_db,
        mute,
        solo,
        pan: p.tracks[i].pan,
    }
}

/// Every track's mix as an engine song carries it.
pub(super) fn track_mixes(p: &Project) -> Vec<TrackMix> {
    mixes(p)
        .into_iter()
        .map(|m| TrackMix {
            gain_db: m.gain_db,
            mute: m.mute,
            solo: m.solo,
            pan: m.pan,
        })
        .collect()
}

pub(super) fn mixes(p: &Project) -> Vec<Mix> {
    (0..p.tracks.len().min(MAX_TRACKS))
        .map(|i| mix_of(p, i))
        .collect()
}

/// Every unmuted region on an engine track, with its engine track number and start beat
/// (quarter notes, as the engine counts them).
pub(super) fn playing_regions(p: &Project) -> impl Iterator<Item = (u16, &Track, &Region, f64)> {
    p.tracks
        .iter()
        .enumerate()
        .filter_map(|(ti, t)| Some((ti, track_index(ti)?, t)))
        .flat_map(move |(ti, track, t)| {
            t.regions
                .iter()
                .enumerate()
                .filter(move |(ri, r)| crate::spotlight::heard(p, ti, *ri, r))
                .map(move |(_, r)| (track, t, r, p.region_start_beats(r)))
        })
}

/// The audio of the repeats of looped regions (Eddy): each repeat's engine track, track,
/// region, start beat and the part of the file it plays (a last repeat that the loop cuts short
/// plays less of it).
pub(super) fn audio_repeats(
    p: &Project,
) -> Vec<(u16, &Track, &Region, f64, prowave_engine::FileSpan)> {
    let map = p.tempo_map();
    let mut out = Vec::new();
    for (track, t, r, _) in playing_regions(p) {
        let Some(a) = r.audio.as_ref() else {
            continue;
        };
        let full = p.region_len_beats(r);
        for (origin, play) in p.loop_repeats(r) {
            let mut span = a.span();
            if play < full - 1e-6 {
                let secs = map.seconds_at(origin + play) - map.seconds_at(origin);
                let frames = (secs.max(0.0) * f64::from(a.file.sample_rate)).round() as u64;
                span.len = Some(span.len.map_or(frames, |l| l.min(frames)));
            }
            out.push((track, t, r, origin, span));
        }
    }
    out
}

/// The controller changes every track with MIDI regions gets (the sustain pedal among them), at
/// their place on the timeline.
pub(super) fn song_controls(p: &Project) -> Vec<ControlEvent> {
    p.tracks
        .iter()
        .enumerate()
        .filter_map(|(ti, t)| Some((ti, track_index(ti)?, t)))
        .filter(|(_, _, t)| t.kind != TrackKind::Audio)
        .flat_map(|(ti, track, t)| {
            let mut out = Vec::new();
            // Where any region names a channel, each region starts on channel 1 unless it says
            // otherwise, so that the song plays the same wherever it is started.
            let channels = t
                .regions
                .iter()
                .any(|r| r.controls.iter().any(|c| c.num == NOTE_CHANNEL));
            let (mut from, mut to) = (f64::MAX, 0.0f64);
            for (_, r) in t
                .regions
                .iter()
                .enumerate()
                .filter(|(ri, r)| crate::spotlight::heard(p, ti, *ri, r))
            {
                let origin = p.region_start_beats(r);
                from = from.min(origin);
                to = to.max(p.region_end_beats(r));
                if channels {
                    out.push(ControlEvent {
                        beat: origin,
                        track,
                        number: NOTE_CHANNEL,
                        value: 0,
                    });
                }
                crate::midi_setups::region_controls(r, origin, track, &mut out);
            }
            // Articulation IDs and MPE channels, ahead of the notes they are for.
            crate::midi_setups::note_setups(p, ti, track, t, &mut out);
            // A Modulator on the track sends its controller along all the regions.
            out.extend(
                crate::midi_fx::controls(&t.midi_fx, from, to)
                    .into_iter()
                    .map(|m| ControlEvent {
                        beat: m.beat,
                        track,
                        number: m.number,
                        value: u16::from(m.value),
                    }),
            );
            if let Some(delay) = Delay::of(p, t) {
                delay.controls(&mut out);
            }
            out
        })
        .collect()
}

#[cfg(any(test, feature = "test-support"))]
pub fn song_notes_for_test(p: &Project) -> Vec<NoteEvent> {
    song_notes(p)
}

pub(super) fn song_notes(p: &Project) -> Vec<NoteEvent> {
    // The Groove Track's timing, for the tracks that follow it.
    let groove = p
        .tracks
        .iter()
        .any(|t| t.params.follow_groove)
        .then(|| crate::groove::template(p))
        .flatten();
    p.tracks
        .iter()
        .enumerate()
        .filter_map(|(ti, t)| Some((ti, track_index(ti)?, t)))
        .flat_map(|(ti, track, t)| {
            let mut notes: Vec<NoteEvent> = t
                .regions
                .iter()
                .enumerate()
                .filter(|(ri, r)| crate::spotlight::heard(p, ti, *ri, r))
                .flat_map(|(_, r)| {
                    let mut notes =
                        region_notes(t, r, p.region_start_beats(r), track, &p.groove_templates);
                    clip_length(p, r, &mut notes);
                    // The repeats of a looped region; the last one stops where the loop ends.
                    for (origin, play) in p.loop_repeats(r) {
                        notes.extend(
                            region_notes(t, r, origin, track, &p.groove_templates)
                                .into_iter()
                                .filter(|n| n.start_beat < origin + play - 1e-9),
                        );
                    }
                    notes
                })
                .collect();
            if let Some(g) = groove
                .as_ref()
                .filter(|_| t.params.follow_groove && !t.params.groove)
            {
                crate::groove::apply(&mut notes, g);
            }
            // The track's MIDI FX change what it plays.
            if t.midi_fx.iter().any(|s| s.on) {
                notes = crate::midi_fx::apply(&t.midi_fx, notes);
            }
            if let Some(delay) = Delay::of(p, t) {
                delay.notes(&mut notes);
            }
            notes
        })
        .collect()
}

/// The edits of region `r` of track `t`: its own gain, fades and reverse, with the fades
/// lengthened where it crossfades with another region.
pub(super) fn clip_edit(p: &Project, t: &Track, r: &Region) -> prowave_engine::ClipEdit {
    let ti = p.tracks.iter().position(|x| std::ptr::eq(x, t));
    let ri = t.regions.iter().position(|x| std::ptr::eq(x, r));
    match (ti, ri) {
        (Some(ti), Some(ri)) => p.clip_edit_of(ti, ri),
        _ => r.params.clip_edit(),
    }
}

pub(super) fn audio_layout(p: &Project) -> AudioLayout {
    AudioLayout {
        tracks: p.tracks.len(),
        clips: playing_regions(p)
            .filter_map(|(track, t, r, origin)| {
                let a = r.audio.as_ref()?;
                // Gain, fades and reverse are set when a clip starts streaming.
                let edit = format!("{:?}", clip_edit(p, t, r));
                Some((
                    a.file.path.clone(),
                    track,
                    origin.to_bits(),
                    edit,
                    a.start_frame,
                    a.len_frames,
                ))
            })
            .chain(
                audio_repeats(p)
                    .into_iter()
                    .filter_map(|(track, t, r, origin, span)| {
                        let a = r.audio.as_ref()?;
                        let edit = format!("{:?}", clip_edit(p, t, r));
                        Some((
                            a.file.path.clone(),
                            track,
                            origin.to_bits(),
                            edit,
                            span.start,
                            span.len,
                        ))
                    }),
            )
            .collect(),
    }
}

pub(super) fn build_song(engine: &Engine, p: &Project) -> Song {
    // Every clip reads ahead as much as the whole song's prefetch memory allows.
    let repeats = audio_repeats(p);
    let streamed = playing_regions(p)
        .filter(|(_, _, r, _)| r.audio.is_some())
        .count()
        + repeats.len();
    let clips = playing_regions(p)
        .filter_map(|(track, t, r, origin)| {
            let a = r.audio.as_ref()?;
            Some(engine.stream_span_in(
                &a.file,
                track,
                origin,
                clip_edit(p, t, r),
                streamed,
                a.span(),
            ))
        })
        .chain(repeats.iter().filter_map(|(track, t, r, origin, span)| {
            let a = r.audio.as_ref()?;
            Some(engine.stream_span_in(
                &a.file,
                *track,
                *origin,
                clip_edit(p, t, r),
                streamed,
                *span,
            ))
        }))
        .collect();
    let notes = song_notes(p);
    let tracks = track_mixes(p);
    Song::new(notes, tracks).with_clips(clips)
}

/// The project's MIDI as an engine song, without audio regions (which need a running
/// `Engine` to stream). Used by the offline benchmark.
pub fn offline_song(p: &Project) -> Song {
    Song::new(song_notes(p), track_mixes(p))
}

/// The project's Tempo track and time signature as an engine tempo map.
pub(super) fn tempo_map(p: &Project) -> Command {
    Command::SetTempoMap(Box::new(p.tempo_map()))
}

pub(super) fn tempo_key(p: &Project) -> TempoKey {
    (p.tempo, p.tempo_points(), p.sig, p.sig_changes.clone())
}
