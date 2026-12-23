//! A LADSPA plug-in as an insert of the engine.
use super::*;

/// What the effect needs from a plug-in instance (so the channel layouts can be tested without
/// loading a library).
pub(super) trait Runner: Send {
    /// The number of audio inputs and outputs.
    fn counts(&self) -> (usize, usize);
    fn run(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]]);
    fn set_control(&mut self, port: usize, value: f32);
    fn control(&self, port: usize) -> Option<f32>;
    fn reset(&mut self);
}

impl Runner for Instance {
    fn counts(&self) -> (usize, usize) {
        self.audio_port_counts()
    }
    fn run(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]]) {
        // A refused block (the wrong number of ports) leaves the outputs as they were.
        let _ = self.process(inputs, outputs);
    }
    fn set_control(&mut self, port: usize, value: f32) {
        let _ = Instance::set_control(self, port, value);
    }
    fn control(&self, port: usize) -> Option<f32> {
        Instance::control(self, port)
    }
    fn reset(&mut self) {
        Instance::reset(self);
    }
}

/// One plug-in instance and the buffers its outputs are written to.
pub(super) struct Voice {
    run: Box<dyn Runner>,
    outs: [[f32; PLUGIN_BLOCK]; MAX_AUDIO_PORTS],
}

/// A LADSPA effect in an Audio FX slot. A mono plug-in (one audio in, one out) gets two
/// instances, one for each side, so a stereo track stays stereo; any other gets one.
pub(super) struct LadspaEffect {
    voices: Vec<Voice>,
    ins: usize,
    outs: usize,
    mono: [f32; PLUGIN_BLOCK],
    zero: [f32; PLUGIN_BLOCK],
    controls: Vec<ControlInfo>,
    latency_port: Option<usize>,
    latency: usize,
}

impl LadspaEffect {
    pub(super) fn new(runners: Vec<Box<dyn Runner>>, info: &PluginInfo) -> Option<Self> {
        let (ins, outs) = runners.first()?.counts();
        if outs == 0 || ins > MAX_AUDIO_PORTS || outs > MAX_AUDIO_PORTS {
            return None;
        }
        Some(Self {
            voices: runners
                .into_iter()
                .map(|run| Voice {
                    run,
                    outs: [[0.0; PLUGIN_BLOCK]; MAX_AUDIO_PORTS],
                })
                .collect(),
            ins,
            outs,
            mono: [0.0; PLUGIN_BLOCK],
            zero: [0.0; PLUGIN_BLOCK],
            controls: info.controls.clone(),
            latency_port: info.latency_port,
            latency: 0,
        })
    }
}

/// Runs `voice` on `inputs`, its outputs going to `voice.outs` (no allocation: the slices live
/// on the stack).
pub(super) fn run_voice(voice: &mut Voice, inputs: &[&[f32]], outs: usize, frames: usize) {
    let [o0, o1, o2, o3] = &mut voice.outs;
    let mut slices: [&mut [f32]; MAX_AUDIO_PORTS] = [
        &mut o0[..frames],
        &mut o1[..frames],
        &mut o2[..frames],
        &mut o3[..frames],
    ];
    voice.run.run(inputs, &mut slices[..outs]);
}

impl BlockEffect for LadspaEffect {
    fn set_param(&mut self, index: usize, norm: f32) {
        let Some(c) = self.controls.get(index) else {
            return;
        };
        let value = c.at_norm(norm);
        for v in &mut self.voices {
            v.run.set_control(c.port, value);
        }
    }

    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let frames = in_l
            .len()
            .min(in_r.len())
            .min(out_l.len())
            .min(out_r.len())
            .min(PLUGIN_BLOCK);
        let (ins, outs) = (self.ins, self.outs);
        if let [left, right] = self.voices.as_mut_slice() {
            // One instance for each side.
            run_voice(left, &[&in_l[..frames]], 1, frames);
            run_voice(right, &[&in_r[..frames]], 1, frames);
            out_l[..frames].copy_from_slice(&left.outs[0][..frames]);
            out_r[..frames].copy_from_slice(&right.outs[0][..frames]);
        } else if let Some(v) = self.voices.first_mut() {
            if ins == 1 {
                for n in 0..frames {
                    self.mono[n] = 0.5 * (in_l[n] + in_r[n]);
                }
            }
            let zero = &self.zero[..frames];
            let stereo: [&[f32]; MAX_AUDIO_PORTS] = [&in_l[..frames], &in_r[..frames], zero, zero];
            let mono: [&[f32]; 1] = [&self.mono[..frames]];
            let inputs: &[&[f32]] = if ins == 1 { &mono } else { &stereo[..ins] };
            run_voice(v, inputs, outs, frames);
            match outs {
                1 => {
                    out_l[..frames].copy_from_slice(&v.outs[0][..frames]);
                    out_r[..frames].copy_from_slice(&v.outs[0][..frames]);
                }
                _ => {
                    out_l[..frames].copy_from_slice(&v.outs[0][..frames]);
                    out_r[..frames].copy_from_slice(&v.outs[1][..frames]);
                }
            }
        }
        if let Some(port) = self.latency_port {
            let reported = self
                .voices
                .first()
                .and_then(|v| v.run.control(port))
                .unwrap_or(0.0);
            // A bad value is no latency.
            self.latency = if reported.is_finite() && reported > 0.0 && reported < 1.0e6 {
                reported as usize
            } else {
                0
            };
        }
    }

    fn latency_samples(&self) -> usize {
        self.latency
    }

    fn reset(&mut self) {
        for v in &mut self.voices {
            v.run.reset();
        }
    }
}

/// Starts the effect `id` for the engine (off the audio thread). Remembers the delay it
/// reports. A plug-in that is missing, will not start or has no audio output is an error.
pub fn load_effect(id: PluginId, sample_rate: f32) -> Result<Box<dyn BlockEffect>, String> {
    let reference = lookup(id).ok_or("unknown plug-in")?;
    let path = resolve_library(&reference)
        .ok_or_else(|| format!("{} was not found", reference.library.display()))?;
    let library = Library::load(&path).map_err(|e| e.to_string())?;
    let info = infos_of(&library, &path)
        .into_iter()
        .find(|i| i.label == reference.label)
        .ok_or_else(|| format!("the library has no plug-in `{}`", reference.label))?;
    if !info.is_effect() {
        return Err("it has no usable audio output".into());
    }
    let rate = sample_rate.round().max(1.0) as u32;
    let mut runners: Vec<Box<dyn Runner>> = vec![Box::new(
        library
            .instantiate(info.index, rate)
            .map_err(|e| e.to_string())?,
    )];
    if info.audio_in == 1 && info.audio_out == 1 {
        runners.push(Box::new(
            library
                .instantiate(info.index, rate)
                .map_err(|e| e.to_string())?,
        ));
    }
    let mut effect = LadspaEffect::new(runners, &info).ok_or("it cannot be used as an effect")?;
    // One silent block, so a plug-in that reports its delay while it runs has done so.
    let silence = [0.0f32; PLUGIN_BLOCK];
    let (mut out_l, mut out_r) = ([0.0f32; PLUGIN_BLOCK], [0.0f32; PLUGIN_BLOCK]);
    effect.process(&silence, &silence, &mut out_l, &mut out_r);
    effect.reset();
    state().latency.insert(id.0, effect.latency_samples());
    Ok(Box::new(effect))
}
