//! The loaded plug-ins as the engine plays them: the Audio FX effect and the software
//! instrument, and which copy of a plug-in an engine gets.
//!
//! A loaded plug-in has one audio side, played by one engine at a time: the live one. An
//! offline render (a bounce) runs beside it on its own thread and must not share it, so
//! inside [`private_instances`] every effect and instrument loads a copy of its own, with the
//! settings of the live one, which ends with that engine.
use super::outputs::{routing, Routing};
use super::{rack, with_slot, Instance};
use prowave_engine::{BlockEffect, BlockInstrument, Fx, HostPosition, SfPlayer, PLUGIN_BLOCK};
use prowave_plugin_host as host;
use std::cell::Cell;
use std::sync::Arc;

thread_local! {
    static PRIVATE: Cell<bool> = const { Cell::new(false) };
}

/// While the guard lives, plug-ins handed to an engine on this thread are copies of their own.
pub struct PrivateInstances(bool);

pub fn private_instances() -> PrivateInstances {
    PrivateInstances(PRIVATE.replace(true))
}

impl Drop for PrivateInstances {
    fn drop(&mut self) {
        PRIVATE.set(self.0);
    }
}

fn song(pos: &HostPosition) -> host::SongPosition {
    host::SongPosition {
        playing: pos.playing,
        recording: pos.recording,
        beat: pos.beat,
        seconds: pos.seconds,
        tempo: pos.tempo,
        sig_num: pos.sig_num,
        sig_den: pos.sig_den,
        bar_start: pos.bar_start,
        bar_number: pos.bar_number,
        cycle: pos.cycle,
    }
}

/// A hosted plug-in as the engine's effect: the engine's trait on the host's processor.
struct Hosted(host::Processor);

impl BlockEffect for Hosted {
    fn set_param(&mut self, index: usize, norm: f32) {
        self.0.set_param_norm(index, norm);
    }

    fn sample_accurate(&self) -> bool {
        self.0.sample_accurate()
    }

    fn set_param_at(&mut self, offset: u32, index: usize, norm: f32) {
        self.0.set_param_at(offset, index, norm);
    }

    fn has_side_chain(&self) -> bool {
        self.0.has_side_chain()
    }

    fn set_side_chain(&mut self, left: &[f32], right: &[f32]) {
        self.0.set_side_chain(left, right);
    }

    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        // The plug-in works in place.
        out_l.copy_from_slice(in_l);
        out_r.copy_from_slice(in_r);
        self.0.process(out_l, out_r);
    }

    fn set_position(&mut self, pos: &HostPosition) {
        self.0.set_position(&song(pos));
    }

    fn latency_samples(&self) -> usize {
        self.0.latency_samples()
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    /// A hosted plug-in keeps its own settings; only automation moves them.
    fn takes_settings(&self) -> bool {
        false
    }

    fn boxed_clone(&self) -> Option<Box<dyn BlockEffect>> {
        Some(Box::new(Hosted(self.0.clone())))
    }

    fn set_offline(&mut self, offline: bool) {
        self.0.set_offline(offline);
    }
}

/// A hosted instrument plug-in as the engine plays it.
struct Playing(host::Processor, Arc<Routing>);

impl BlockInstrument for Playing {
    fn param(&mut self, offset: u32, index: usize, norm: f32) {
        self.0.set_param_at(offset, index, norm);
    }

    fn midi(&mut self, offset: u32, message: [u8; 3]) {
        self.0.send_midi(host::MidiEvent {
            offset,
            data: message,
        });
    }

    fn set_position(&mut self, pos: &HostPosition) {
        self.0.set_position(&song(pos));
    }

    fn extra_outputs(&self) -> usize {
        self.0.extra_outputs()
    }

    fn extra_bus(&self, pair: usize) -> u16 {
        self.1.bus(pair)
    }

    fn extra_output(&mut self, pair: usize, left: &mut [f32], right: &mut [f32]) {
        self.0.extra_output(pair, left, right);
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        // The buffers come in silent; a plug-in whose process is gone leaves them so.
        self.0.process(left, right);
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    fn set_offline(&mut self, offline: bool) {
        self.0.set_offline(offline);
    }
}

/// Loads a plug-in in a process of its own, started from this program (`main` hands such a
/// start to the host first thing), so that a plug-in that crashes while playing takes its
/// process with it and not Pro Wave. Tests have no app program to start: they load in-process.
fn load(info: &host::PluginInfo, sample_rate: f32) -> Result<Instance, host::Error> {
    let rate = f64::from(sample_rate);
    #[cfg(not(any(test, feature = "test-support")))]
    if let Ok(program) = std::env::current_exe() {
        return host::load_sandboxed(info, rate, PLUGIN_BLOCK, &program);
    }
    host::load(info, rate, PLUGIN_BLOCK)
}

/// A copy of plug-in `plugin` for an offline render, with the live one's settings.
fn private(plugin: u32, sample_rate: f32) -> Option<host::Processor> {
    let (info, live, saved, blocked) = {
        let rack = rack();
        let slot = rack.slots.get((plugin as usize).checked_sub(1)?)?;
        (
            slot.info.clone(),
            slot.instance.clone(),
            slot.saved.clone(),
            rack.lists.blocks(&slot.info),
        )
    };
    if blocked {
        return None;
    }
    let instance = load(&info, sample_rate)
        .map_err(|error| tracing::warn!(plugin = %info.name, %error, "plug-in not loaded"))
        .ok()?;
    if let Some(state) = live.and_then(|l| l.save_state()).or(saved) {
        instance.load_state(&state);
    }
    Some(instance.processor())
}

/// The audio side of plug-in `plugin` at `sample_rate`, loading it the first time (and again,
/// keeping its settings, when the sample rate changed). `None` when it cannot be loaded.
fn processor(plugin: u32, sample_rate: f32) -> Option<host::Processor> {
    if PRIVATE.get() {
        return private(plugin, sample_rate);
    }
    let blocked = {
        let info = super::info(plugin)?;
        rack().lists.blocks(&info)
    };
    with_slot(plugin, |slot| {
        if blocked {
            slot.instance = None;
            slot.error = Some(crate::i18n::tr("Blocked").to_string());
            return None;
        }
        if slot.instance.is_none() || slot.rate != sample_rate {
            let state = match &slot.instance {
                Some(old) => old.save_state(),
                None => slot.saved.clone(),
            };
            match load(&slot.info, sample_rate) {
                Ok(instance) => {
                    if let Some(state) = &state {
                        instance.load_state(state);
                    }
                    slot.instance = Some(instance);
                    slot.error = None;
                }
                Err(error) => {
                    tracing::warn!(plugin = %slot.info.name, %error, "plug-in not loaded");
                    slot.instance = None;
                    slot.saved = state;
                    slot.error = Some(error.to_string());
                }
            }
            slot.rate = sample_rate;
        }
        slot.instance.as_ref().map(Instance::processor)
    })
    .flatten()
}

/// Plug-in `plugin` as an effect the engine can run at `sample_rate`. A plug-in that cannot
/// be loaded gives an effect that passes the sound through.
pub fn fx(plugin: u32, bypass: bool, sample_rate: f32) -> Fx {
    let loaded = processor(plugin, sample_rate);
    let mut fx = Fx::new(
        prowave_engine::FxKind::Plugin,
        [0.0; prowave_engine::MAX_FX_PARAMS],
        bypass,
        sample_rate,
    );
    if let Some(processor) = loaded {
        fx.set_plugin(Box::new(Hosted(processor)));
    }
    fx
}

/// Plug-in `plugin` as a track's instrument. One that cannot be loaded gives a silent player.
pub fn instrument(plugin: u32, sample_rate: f32) -> SfPlayer {
    let playing = processor(plugin, sample_rate)
        .map(|p| Box::new(Playing(p, routing(plugin))) as Box<dyn BlockInstrument>);
    SfPlayer::hosted(playing)
}
