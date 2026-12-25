//! The strips, effects and instruments of the engine kept in step with the project's.
use super::*;

impl EngineSync {
    /// Effects, sends and automation. Each is sent only when it differs from what the engine
    /// has; a rejected command is tried again next frame.
    pub(super) fn sync_strips(&mut self, p: &Project) {
        let sr = self.engine.sample_rate() as f32;
        let n = p.tracks.len().min(MAX_TRACKS).max(self.fx.len());
        self.fx.resize_with(n, Vec::new);
        self.routes.resize(n, Route::default());
        self.stereo.resize(n, None);
        let revision = crate::hosted_plugins::revision();
        // A plug-in that was missing and is installed now is only in the engine once the chains
        // that use it are built again: those are rebuilt although their kinds did not change.
        let relinked = revision != self.plugin_rev;
        let low = crate::low_latency::plan(p, sr);
        if !self.sync_master_fx(&low.master_inserts(&p.master_inserts), sr, relinked) {
            return;
        }
        for i in 0..n {
            let inserts = p
                .tracks
                .get(i)
                .filter(|_| i < MAX_TRACKS)
                .map_or(&[][..], |t| &t.inserts);
            let want = low.inserts(i, inserts);
            let want: &[Insert] = &want;
            let rebuild = relinked && want.iter().any(|x| x.hosted != 0);
            let same_kinds = !rebuild
                && self.fx[i].len() == want.len()
                && self.fx[i]
                    .iter()
                    .zip(want)
                    .all(|(a, b)| a.same_processor(b));
            if !same_kinds {
                let chain = chain_of(want, sr);
                if !self.send(Command::SetInserts {
                    track: i as u16,
                    chain,
                }) {
                    return;
                }
                self.fx[i] = want.to_vec();
                self.irs.retain(|(t, _), _| *t != i);
                self.queue_file_irs(i, want);
            } else {
                for (slot, (have, w)) in self.fx[i].iter_mut().zip(want).enumerate() {
                    if have == w {
                        continue;
                    }
                    let cmd = Command::SetFx {
                        track: i as u16,
                        slot: slot as u8,
                        params: w.params,
                        bypass: w.bypass,
                    };
                    if !self.engine.send(cmd) {
                        self.retry = true;
                        return;
                    }
                    if have.bank != w.bank && !self.engine.send(bank_command(i as u16, slot, w)) {
                        self.retry = true;
                        return;
                    }
                    if w.kind == prowave_engine::FxKind::Reverb && ir_key(have) != ir_key(w) {
                        let job = self.irs.entry((i, slot)).or_insert(IrJob {
                            running: None,
                            next: None,
                            ready: None,
                        });
                        job.next = Some((w.params, w.ir_file));
                    }
                    *have = *w;
                }
            }
            let route = route_of(p, i);
            if self.routes[i] != route {
                if !self.send(Command::SetRoute {
                    track: i as u16,
                    route,
                }) {
                    return;
                }
                self.routes[i] = route;
            }
            let width = p.tracks.get(i).and_then(|t| t.stereo_width);
            if self.stereo[i] != width {
                if !self.send(Command::SetStereoPan {
                    track: i as u16,
                    width,
                }) {
                    return;
                }
                self.stereo[i] = width;
            }
        }
        // Delay compensation follows the effects (a limiter looks ahead).
        let plan = pdc_plan(p, sr);
        self.pdc.resize(n, PdcSent::default());
        // Tracks that are gone have no compensation either.
        let mut wanted = plan.strips.into_iter().zip(plan.sends);
        for i in 0..n {
            let want = wanted.next().unwrap_or_default();
            if self.pdc[i] != want {
                let ((before, after), ref sends) = want;
                let cmd = Command::SetPdc {
                    track: i as u16,
                    pdc: Box::new(Pdc::new(before, after).with_sends(sends)),
                };
                if !self.send(cmd) {
                    return;
                }
                self.pdc[i] = want;
            }
        }
        self.run_ir_jobs(sr);
        if !automation_unchanged(p, &self.automation) {
            let lanes = automation_lanes(p);
            if self.send(Command::SetAutomation(lanes.clone())) {
                self.automation = lanes;
            }
        }
        self.plugin_rev = revision;
    }

    /// The effects of the Stereo Out strip, sent like a track's: a new chain when the kinds
    /// change (or a hosted plug-in was found again, see `sync_strips`), else the changed
    /// settings. Returns false when the engine's queue was full.
    pub(super) fn sync_master_fx(&mut self, want: &[Insert], sr: f32, relinked: bool) -> bool {
        let rebuild = relinked && want.iter().any(|x| x.hosted != 0);
        let same_kinds = !rebuild
            && self.master_fx.len() == want.len()
            && self
                .master_fx
                .iter()
                .zip(want)
                .all(|(a, b)| a.same_processor(b));
        if !same_kinds {
            if !self.send(Command::SetMasterInserts(chain_of(want, sr))) {
                return false;
            }
            self.master_fx = want.to_vec();
            self.irs.retain(|(t, _), _| *t != MASTER_KEY);
            self.queue_file_irs(MASTER_KEY, want);
            return true;
        }
        for (slot, (have, w)) in self.master_fx.iter_mut().zip(want).enumerate() {
            if have == w {
                continue;
            }
            let cmd = Command::SetFx {
                track: prowave_engine::MASTER_TRACK,
                slot: slot as u8,
                params: w.params,
                bypass: w.bypass,
            };
            if !self.engine.send(cmd) {
                self.retry = true;
                return false;
            }
            if have.bank != w.bank
                && !self
                    .engine
                    .send(bank_command(prowave_engine::MASTER_TRACK, slot, w))
            {
                self.retry = true;
                return false;
            }
            if w.kind == prowave_engine::FxKind::Reverb && ir_key(have) != ir_key(w) {
                let job = self.irs.entry((MASTER_KEY, slot)).or_insert(IrJob {
                    running: None,
                    next: None,
                    ready: None,
                });
                job.next = Some((w.params, w.ir_file));
            }
            *have = *w;
        }
        true
    }

    /// Drops what is remembered of track `i`'s Deepwater (it was taken away, or another
    /// instrument took its place). Returns whether the engine had one.
    pub(super) fn forget_deepwater(&mut self, i: usize) -> bool {
        self.deepwater_jobs.remove(&i);
        self.deepwaters
            .get_mut(i)
            .is_some_and(|d| d.take().is_some())
    }

    /// Keeps track `i`'s Deepwater in step with `want`: moves its dials when only they changed,
    /// else builds it in the background and swaps it in when it is ready. Returns false when
    /// the engine's queue was full.
    pub(super) fn sync_deepwater(&mut self, i: usize, want: &crate::model::DeepwaterUse) -> bool {
        if self.deepwaters.len() <= i {
            self.deepwaters.resize(i + 1, None);
        }
        if let Some(sent) = self.deepwaters[i].clone() {
            if sent.sample == want.sample {
                self.deepwater_jobs.remove(&i);
                for (k, (a, b)) in sent.params.iter().zip(&want.params).enumerate() {
                    if a == b {
                        continue;
                    }
                    let cmd = Command::SetDeepwaterParam {
                        track: i as u16,
                        index: k as u16,
                        value: *b,
                    };
                    if !self.send(cmd) {
                        return false;
                    }
                    if let Some(s) = self.deepwaters[i].as_mut() {
                        s.params[k] = *b;
                    }
                }
                return true;
            }
        }
        if !self.deepwater_jobs.get(&i).is_some_and(|j| j.want == *want) {
            let (tx, rx) = std::sync::mpsc::channel();
            let spec = prowave_engine::deepwater::DeepwaterSpec {
                sample: want.sample.clone().unwrap_or_default(),
                root_hz: 0.0,
                params: prowave_engine::deepwater::params_from(&want.params),
            };
            let rate = self.engine.sample_rate();
            let spawned = crate::host::Builder::new()
                .name("deepwater-build".into())
                .spawn(move || {
                    let (voice, problems) = prowave_engine::deepwater::Deepwater::new(&spec, rate);
                    for p in problems {
                        tracing::warn!("Deepwater: {p}");
                    }
                    let _ = tx.send(voice);
                });
            self.deepwater_jobs.insert(
                i,
                DeepwaterJob {
                    want: want.clone(),
                    rx: spawned.is_ok().then_some(rx),
                },
            );
        }
        let Some(job) = self.deepwater_jobs.get_mut(&i) else {
            return true;
        };
        let voice = match job.rx.as_ref().map(std::sync::mpsc::Receiver::try_recv) {
            Some(Ok(voice)) => Some(voice),
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                self.retry = true;
                None
            }
            _ => None,
        };
        if let Some(voice) = voice {
            let made = job.want.clone();
            let cmd = Command::SetTrackSoundFont {
                track: i as u16,
                player: Some(Box::new(SfPlayer::deepwater(voice))),
            };
            // A rejected command drops the built voice with it; the next frame builds it again.
            if !self.send(cmd) {
                self.deepwater_jobs.remove(&i);
                return false;
            }
            self.deepwaters[i] = Some(made);
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = None;
            self.deepwater_jobs.remove(&i);
        }
        true
    }

    /// Keeps track `i`'s Sampler in step with `want`: moves its dials when only they changed,
    /// else loads the new instrument in the background and swaps it in when it is ready (the
    /// old instrument plays until then; one that cannot be loaded is logged and the old one
    /// stays). Returns false when the engine's queue was full.
    pub(super) fn sync_sampler(&mut self, i: usize, want: &SamplerUse) -> bool {
        if self.samplers.len() <= i {
            self.samplers.resize(i + 1, None);
        }
        if let Some(sent) = &self.samplers[i] {
            if sent.source == want.source && sent.edit == want.edit {
                self.sampler_jobs.remove(&i);
                let (params, settings) = (sent.params, sent.settings);
                if params != want.params {
                    let cmd = Command::SetSamplerParams {
                        track: i as u16,
                        params: want.params,
                    };
                    if !self.send(cmd) {
                        return false;
                    }
                }
                if settings != want.settings {
                    let cmd = Command::SetSamplerSettings {
                        track: i as u16,
                        settings: want.settings,
                    };
                    if !self.send(cmd) {
                        return false;
                    }
                }
                self.samplers[i] = Some(want.clone());
                return true;
            }
        }
        // A load still running is waited for before the next one starts (an edit in progress
        // would otherwise start one at every frame).
        if !self
            .sampler_jobs
            .get(&i)
            .is_some_and(|j| j.rx.is_some() || (j.source == want.source && j.edit == want.edit))
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let (source, edit, params) = (want.source.clone(), want.edit.clone(), want.params);
            let settings = want.settings;
            let sr = self.engine.sample_rate() as f32;
            let spawned = crate::host::Builder::new()
                .name("sampler-load".into())
                .spawn(move || {
                    let loaded =
                        crate::sampler_load::build_edited(&source, edit.as_deref()).map(|zones| {
                            let mut sampler =
                                prowave_engine::sampler::Sampler::new(zones, sr, params);
                            sampler.set_settings(settings);
                            sampler
                        });
                    let _ = tx.send(loaded);
                });
            self.sampler_jobs.insert(
                i,
                SamplerJob {
                    source: want.source.clone(),
                    edit: want.edit.clone(),
                    params: want.params,
                    rx: spawned.is_ok().then_some(rx),
                    ready: None,
                    failed: spawned.is_err(),
                },
            );
        }
        let Some(job) = self.sampler_jobs.get_mut(&i) else {
            return true;
        };
        if job.failed {
            // Not tried again until the source changes (the old instrument keeps playing).
            return true;
        }
        if let Some(rx) = &job.rx {
            match rx.try_recv() {
                Ok(Ok(sampler)) => {
                    job.ready = Some(sampler);
                    job.rx = None;
                }
                Ok(Err(e)) => {
                    tracing::warn!("Sampler of track {}: {e}", i + 1);
                    job.rx = None;
                    job.failed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.retry = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    job.rx = None;
                    job.failed = true;
                }
            }
        }
        let Some(job) = self.sampler_jobs.get_mut(&i) else {
            return true;
        };
        if let Some(mut sampler) = job.ready.take() {
            let (source, edit, params) = (job.source.clone(), job.edit.clone(), job.params);
            // The settings and dials may have moved while it loaded.
            sampler.set_params(want.params);
            sampler.set_settings(want.settings);
            let settings = want.settings;
            let params = if edit == want.edit && source == want.source {
                want.params
            } else {
                params
            };
            let cmd = Command::SetTrackSoundFont {
                track: i as u16,
                player: Some(Box::new(SfPlayer::sampler(sampler))),
            };
            // A rejected command drops the loaded instrument with it; the next frame loads it
            // again (the queue is only ever full for a moment).
            if !self.send(cmd) {
                self.sampler_jobs.remove(&i);
                return false;
            }
            self.samplers[i] = Some(SamplerUse {
                source,
                edit,
                params,
                settings,
            });
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = None;
            self.sampler_jobs.remove(&i);
        }
        true
    }

    /// A new chain's Space Designers start with a built-in response; the ones that play an
    /// impulse-response file get a job that reads it and swaps its response in.
    pub(super) fn queue_file_irs(&mut self, key: usize, inserts: &[Insert]) {
        for (slot, ins) in inserts.iter().enumerate() {
            let file = ins.ir_file.filter(|_| {
                ins.kind == prowave_engine::FxKind::Reverb
                    && ins.params[prowave_engine::sd::IR_TYPE].round() as i32 == 2
            });
            if let Some(file) = file {
                self.irs.insert(
                    (key, slot),
                    IrJob {
                        running: None,
                        next: Some((ins.params, Some(file))),
                        ready: None,
                    },
                );
            }
        }
    }

    /// Starts the response for the newest Space Designer settings, hands finished ones to the
    /// engine, and keeps the screen redrawing while any is being made.
    pub(super) fn run_ir_jobs(&mut self, sr: f32) {
        let keys: Vec<(usize, usize)> = self.irs.keys().copied().collect();
        for key in keys {
            let strip = if key.0 == MASTER_KEY {
                Some(&self.master_fx)
            } else {
                self.fx.get(key.0)
            };
            let still_there = strip
                .and_then(|f| f.get(key.1))
                .is_some_and(|i| i.kind == prowave_engine::FxKind::Reverb);
            let Some(job) = self.irs.get_mut(&key) else {
                continue;
            };
            if !still_there {
                self.irs.remove(&key);
                continue;
            }
            if let Some(rx) = &job.running {
                match rx.try_recv() {
                    Ok(conv) => {
                        job.running = None;
                        job.ready = Some(conv);
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => job.running = None,
                }
            }
            if let Some(conv) = job.ready.take() {
                let cmd = Command::SetConvolver {
                    track: if key.0 == MASTER_KEY {
                        prowave_engine::MASTER_TRACK
                    } else {
                        key.0 as u16
                    },
                    slot: key.1 as u8,
                    conv,
                };
                // A rejected command is dropped with its response: the next one replaces it.
                if !self.engine.send(cmd) {
                    self.retry = true;
                }
            }
            let Some(job) = self.irs.get_mut(&key) else {
                continue;
            };
            if job.running.is_none() {
                if let Some((params, file)) = job.next.take() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let spawned = crate::host::Builder::new()
                        .name("space-designer-ir".into())
                        .spawn(move || {
                            // An impulse-response file is read and resampled here, off the UI
                            // and audio threads; one that cannot be read plays the built-in
                            // response chosen by IR.
                            let frames = file
                                .and_then(|id| crate::ir_files::resampled(id, sr.round() as u32));
                            let conv = prowave_engine::Convolver::for_params_with(
                                &params,
                                sr,
                                frames.as_ref().map(|f| f.as_slice()),
                            );
                            let _ = tx.send(Box::new(conv));
                        });
                    job.running = spawned.is_ok().then_some(rx);
                }
            }
            if job.running.is_some() || job.next.is_some() {
                self.retry = true;
            }
        }
        self.irs
            .retain(|_, j| j.running.is_some() || j.next.is_some() || j.ready.is_some());
    }
}
