//! Starting a Flex Pitch command and the work it does off the interface thread.
use super::*;

/// Starts a command on region `r` of track `t`.
pub fn start(p: &Project, s: &mut ViewState, t: usize, r: usize, command: Command) {
    let Some(a) = audio_of(p, t, r) else {
        s.status = Some(tr("Flex: this region has no recorded audio").into());
        return;
    };
    if s.flex.tasks.iter().any(|j| {
        (j.track, j.region, j.command) == (t, r, command)
            && (command != Command::FindNotes || j.path == recording_path(a))
    }) {
        return;
    }
    let file = recording_of(a).clone();
    let edit = if command == Command::FindNotes {
        None
    } else {
        a.flex.clone()
    };
    let path = file.path.clone();
    let map = p.tempo_map();
    let origin = file_origin(p, t, r);
    let fifths = crate::score::fifths(p.key);
    let groove = match command {
        Command::QuantizeGroove(Some(i)) => p.groove_templates.get(i).map(|g| g.template.clone()),
        Command::QuantizeGroove(None) | Command::FollowGroove(_) => crate::groove::template(p),
        _ => None,
    };
    if matches!(
        command,
        Command::QuantizeGroove(_) | Command::FollowGroove(_)
    ) && groove.is_none()
    {
        s.status = Some(tr("Flex: there is no groove to quantize to").into());
        return;
    }
    let (tx, result) = channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-flex".into())
        .spawn(move || {
            let found = work(&file, edit.as_ref(), &map, origin, fifths, groove, command);
            let _ = tx.send(found);
        });
    match spawned {
        Ok(_) => {
            s.flex.tasks.push(Task {
                track: t,
                region: r,
                path,
                command,
                result,
            });
            if command != Command::FindNotes {
                s.status = Some(tr("Flex: analysing…").into());
            }
        }
        Err(e) => {
            let message = format!("cannot start the Flex analysis: {e}");
            if command == Command::FindNotes {
                s.crest.set_notes(t, r, path, Err(message));
            } else {
                s.status = Some(message);
            }
        }
    }
}

pub(super) fn work(
    file: &AudioFile,
    edit: Option<&FlexEdit>,
    map: &TempoMap,
    origin: f64,
    fifths: i8,
    groove: Option<Template>,
    command: Command,
) -> Result<Outcome, String> {
    let found = file.analyze().map_err(|e| e.to_string())?;
    let place = |src: f64| edit.map_or(src, |e| e.place_of(src));
    let hits = match edit {
        Some(e) => e
            .transients
            .clone()
            .unwrap_or_else(|| prowave_engine::transients(&found.strength, e.sensitivity)),
        None => found.onsets.clone(),
    };
    match command {
        Command::QuantizeGroove(_) | Command::FollowGroove(_) => {
            let Some(groove) = groove else {
                return Err(tr("Flex: there is no groove to quantize to").into());
            };
            let s0 = map.seconds_at(origin);
            let markers = markers_from(hits.iter().map(|t| {
                let beat = groove.quantize(map.beat_at(s0 + t));
                (*t, map.seconds_at(beat.max(origin)) - s0)
            }));
            if markers.is_empty() && matches!(command, Command::QuantizeGroove(_)) {
                return Err(tr("no hits found to quantize").into());
            }
            let length = length_of(&markers, file.duration_secs());
            Ok(Outcome::Markers { markers, length })
        }
        Command::MakeGroove => {
            let s0 = map.seconds_at(origin);
            Ok(Outcome::Hits(
                hits.iter().map(|t| map.beat_at(s0 + place(*t))).collect(),
            ))
        }
        Command::Quantize { grid } => {
            let grid = if grid.is_finite() && grid > 0.0 {
                grid
            } else {
                0.25
            };
            let s0 = map.seconds_at(origin);
            let markers = markers_from(hits.iter().map(|t| {
                let beat = map.beat_at(s0 + t) - origin;
                let q = (beat / grid).round() * grid;
                (*t, map.seconds_at(origin + q.max(0.0)) - s0)
            }));
            let length = length_of(&markers, file.duration_secs());
            if markers.is_empty() {
                return Err(tr("no hits found to quantize").into());
            }
            Ok(Outcome::Markers { markers, length })
        }
        Command::FollowProjectTempo => {
            if found.beats.len() < 2 {
                return Err(tr("no steady beat found").into());
            }
            let (markers, length) = follow_tempo(&found.beats, file.duration_secs(), map, origin);
            Ok(Outcome::Markers { markers, length })
        }
        Command::CorrectPitch
        | Command::ScalePitch { .. }
        | Command::MidiFromPitch
        | Command::FindNotes => {
            let stereo = file.read_stereo().map_err(|e| e.to_string())?;
            let mono: Vec<f32> = stereo.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect();
            let notes = prowave_engine::detect_notes(&mono, file.sample_rate, &found.onsets);
            if command == Command::FindNotes {
                return Ok(Outcome::Heard(notes));
            }
            if notes.is_empty() {
                return Err(tr("no notes with a clear pitch found").into());
            }
            // Into the time of the result (after any Flex Time markers).
            let notes: Vec<_> = notes
                .into_iter()
                .map(|n| prowave_engine::DetectedNote {
                    start: place(n.start),
                    end: place(n.end),
                    ..n
                })
                .collect();
            if command == Command::MidiFromPitch {
                return Ok(Outcome::Notes(notes));
            }
            Ok(Outcome::Pitch(
                notes
                    .iter()
                    .filter_map(|n| {
                        let semitones = match command {
                            Command::ScalePitch {
                                root,
                                scale,
                                amount,
                            } => {
                                (scale.nearest(root, n.pitch) - n.pitch)
                                    * f32::from(amount.min(100))
                                    / 100.0
                            }
                            _ => nearest_in_key(n.pitch, fifths) - n.pitch,
                        };
                        (semitones.abs() > 0.05).then_some(PitchShift {
                            start: n.start,
                            end: n.end,
                            semitones,
                        })
                    })
                    .collect(),
            ))
        }
    }
}

/// The length of the sound `markers` make from a recording of `duration` seconds.
pub(super) fn length_of(markers: &[WarpPoint], duration: f64) -> f64 {
    match markers.last() {
        Some(m) => m.dst + (duration - m.src).max(0.0),
        None => duration,
    }
}
