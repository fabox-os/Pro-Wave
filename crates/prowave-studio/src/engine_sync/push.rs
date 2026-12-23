//! What has changed in the project, sent to the engine.
use super::*;

impl EngineSync {
    /// Sends every change the engine has not accepted yet. Returns `false` while a playhead
    /// move is still pending.
    pub(super) fn push(&mut self, p: &Project) -> bool {
        self.retry = false;
        // Tracks or regions changed. Re-streaming audio reopens every file and briefly drops
        // it out, so swap only the notes unless the audio layout itself changed.
        if self.song_rev != Some(p.song_rev) {
            let layout = audio_layout(p);
            let sent = if self.layout.as_ref() == Some(&layout) {
                self.send(Command::set_notes(song_notes(p)))
            } else {
                let song = build_song(&self.engine, p);
                let sent = self.send(Command::SetSong(Box::new(song)));
                if sent {
                    self.mixes = mixes(p);
                    self.layout = Some(layout);
                    // The new song has no controllers yet: they follow below.
                    self.controls.clear();
                }
                sent
            };
            if sent {
                self.song_rev = Some(p.song_rev);
            }
        }
        let controls = song_controls(p);
        if self.song_rev == Some(p.song_rev)
            && controls != self.controls
            && self.send(Command::set_controls(controls.clone()))
        {
            self.controls = controls;
        }
        // The user moved the playhead (ruler drag, rewind buttons, menu).
        let seek_done = match self.position {
            Some(q) if (p.position_beats - q).abs() <= 1e-9 => true,
            _ => self.send(Command::SetPosition {
                beat: p.position_beats,
            }),
        };
        let monitors = monitors_of(p);
        if monitors != self.monitors {
            let mut tracks = [MonitorTrack::default(); MAX_MONITORS];
            tracks[..monitors.len()].copy_from_slice(&monitors);
            let count = monitors.len() as u8;
            if self.send(Command::SetMonitors { tracks, count }) {
                self.monitors = monitors;
            }
        }
        if p.playing != self.playing
            && self.send(if p.playing {
                start_command(p)
            } else {
                Command::Pause
            })
        {
            self.playing = p.playing;
        }
        let key = tempo_key(p);
        if self.tempo.as_ref() != Some(&key) && self.send(tempo_map(p)) {
            self.tempo = Some(key);
        }
        let mtc = (p.mtc_out.is_some(), p.smpte_rate, p.smpte_offset_frames());
        if self.mtc != Some(mtc)
            && self.send(Command::SetMtc {
                on: mtc.0,
                rate: mtc.1,
                offset_frames: mtc.2,
            })
        {
            self.mtc = Some(mtc);
        }
        if p.metronome != self.metronome && self.send(Command::SetMetronome { on: p.metronome }) {
            self.metronome = p.metronome;
        }
        let click = (p.click_volume_db, p.click_accent);
        if self.click != Some(click)
            && self.send(Command::SetClick {
                gain_db: click.0,
                accent: click.1,
            })
        {
            self.click = Some(click);
        }
        if self.tuning != Some(p.tuning_hz) && self.send(Command::SetTuning { a4_hz: p.tuning_hz })
        {
            self.tuning = Some(p.tuning_hz);
        }
        let cycle = (p.cycle, p.cycle_start, p.cycle_end);
        if cycle != self.cycle
            && self.send(Command::SetCycle {
                on: p.cycle,
                start_beat: p.cycle_start,
                end_beat: p.cycle_end,
            })
        {
            self.cycle = cycle;
        }
        if self.master != Some(p.master_vol)
            && self.send(Command::SetMasterGain {
                linear: p.master_vol,
            })
        {
            self.master = Some(p.master_vol);
        }
        // Library patches: send each track's synth patch whenever it changes. Stop at the
        // first rejection so `patches` stays indexed by track; the rest go next frame.
        for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
            let patch = synth_patch(t);
            if self.patches.get(i) == Some(&patch) {
                continue;
            }
            let track = i as u16;
            if !self.send(Command::SetTrackPatch { track, patch }) {
                break;
            }
            if i < self.patches.len() {
                self.patches[i] = patch;
            } else {
                self.patches.push(patch);
            }
        }
        // SoundFont instruments: a track's player is made again whenever its file or preset
        // changes. A file that cannot be played is logged and the track plays its synth patch.
        let sample_rate = self.engine.sample_rate() as f32;
        for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
            let external = t.kind == TrackKind::ExternalMidi;
            // An instrument plug-in wins over everything.
            if t.hosted_instrument != 0 && !external {
                if !self.sync_hosted(i, t.hosted_instrument, &t.hosted_outputs) {
                    break;
                }
                self.forget_others(i, Playing::Hosted);
                continue;
            }
            let synth = t.synth.as_ref().filter(|_| !external);
            if let Some(synth) = synth.filter(|_| !crate::synth_use::overridden(t)) {
                if !self
                    .synths
                    .sync(&mut self.engine, i, synth, &mut self.retry)
                {
                    break;
                }
                self.forget_others(i, Playing::Synth);
                continue;
            }
            // An acoustic kit wins over everything; then a Drum Machine wins over a Sampler, an
            // Electric Piano and a SoundFont. Its sample pads are read in the background, and
            // its pad settings move while it plays.
            if let Some(acoustic) = t.acoustic.as_ref().filter(|_| !external) {
                if !self.sync_kit(i, acoustic) {
                    break;
                }
                self.forget_others(i, Playing::Kit);
                continue;
            }
            if let Some(drums) = t.drums.as_ref().filter(|_| !external) {
                if !self.sync_drums(i, drums) {
                    break;
                }
                self.forget_others(i, Playing::Drums);
                continue;
            }
            // A Sampler wins over an Electric Piano and a SoundFont: it is loaded in the
            // background and handed over when ready; its dials move while it plays.
            if let Some(deep) = t.deepwater.as_ref().filter(|_| !external) {
                if !self.sync_deepwater(i, deep) {
                    break;
                }
                self.forget_others(i, Playing::Deepwater);
                continue;
            }
            if let Some(sampler) = t.sampler.as_ref().filter(|_| !external) {
                if !self.sync_sampler(i, sampler) {
                    break;
                }
                self.forget_others(i, Playing::Sampler);
                continue;
            }
            // The Sampler was taken away: the engine still plays it, so what the track should
            // play now (a piano, a SoundFont, or its synth patch) is sent even if it did not
            // change.
            let drums_were = self
                .drum_kits
                .get_mut(i)
                .is_some_and(|d| d.take().is_some());
            self.drum_jobs.remove(&i);
            let deep_were = self.forget_deepwater(i);
            let synth_were = self.synths.forget(i);
            let kit_were = self.kits.forget(i);
            let hosted_were = self.hosted.forget(i);
            let force = self.samplers.get_mut(i).is_some_and(|s| s.take().is_some())
                || drums_were
                || deep_were
                || synth_were
                || kit_were
                || hosted_were;
            self.sampler_jobs.remove(&i);
            let want = if external { None } else { t.soundfont.as_ref() };
            let want_piano = if external {
                None
            } else {
                t.epiano.map(|e| prowave_engine::epiano::clamp(e.params))
            };
            let sent_piano = self.pianos.get(i).copied().flatten();
            let same_sound = match self.soundfonts.get(i) {
                Some(sent) => sent.as_ref() == want,
                None => want.is_none(),
            } && sent_piano.is_some() == want_piano.is_some();
            if same_sound && !force {
                // Only the Electric Piano's dials moved: they change while the notes ring.
                if let (Some(dials), true) = (want_piano, sent_piano != want_piano) {
                    if !self.send(Command::SetPianoParams {
                        track: i as u16,
                        params: dials,
                    }) {
                        break;
                    }
                    self.pianos[i] = Some(dials);
                }
                continue;
            }
            // An Electric Piano wins over a SoundFont; a SoundFont that cannot be played is
            // logged and the track plays its synth patch.
            let player = if let Some(dials) = want_piano {
                Some(Box::new(SfPlayer::electric_piano(dials, sample_rate)))
            } else {
                match want {
                    Some(sf) => match soundfont_player(sf, sample_rate) {
                        Ok(player) => Some(player),
                        Err(e) => {
                            tracing::warn!("SoundFont of track {}: {e}", t.name);
                            None
                        }
                    },
                    None => None,
                }
            };
            if !self.send(Command::SetTrackSoundFont {
                track: i as u16,
                player,
            }) {
                break;
            }
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = want.cloned();
            if self.pianos.len() <= i {
                self.pianos.resize(i + 1, None);
            }
            self.pianos[i] = want_piano;
        }
        // External MIDI tracks: their notes go out as MIDI instead of sounding here.
        for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
            let external = t.kind == TrackKind::ExternalMidi;
            if self.externals.get(i).copied().unwrap_or(false) == external {
                continue;
            }
            if !self.send(Command::SetTrackExternal {
                track: i as u16,
                external,
            }) {
                break;
            }
            self.externals
                .resize(self.externals.len().max(i + 1), false);
            self.externals[i] = external;
        }
        self.sync_drum_channels(p);
        self.sync_strips(p);
        self.sync_spatial(p);
        // Mixer moves. Until a song is accepted, its `SetSong` carries the mix instead.
        if self.layout.is_some() {
            for i in 0..p.tracks.len().min(MAX_TRACKS) {
                let m = mix_of(p, i);
                if self.mixes.get(i) == Some(&m) {
                    continue;
                }
                let mix = TrackMix {
                    gain_db: m.gain_db,
                    mute: m.mute,
                    solo: m.solo,
                    pan: m.pan,
                };
                if !self.send(Command::SetTrackMix {
                    track: i as u16,
                    mix,
                }) {
                    break;
                }
                if let Some(slot) = self.mixes.get_mut(i) {
                    *slot = m;
                }
            }
        }
        seek_done
    }
}
