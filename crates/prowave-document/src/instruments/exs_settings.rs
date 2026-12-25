//! The Sampler's settings from an EXS instrument's parameters: filter, second envelope, the
//! LFOs its matrix uses, the modulation matrix, polyphony and pitch-bend range.

use prowave_engine::sampler::{
    EnvSettings, FilterMode, LfoShape, ModDest, ModSlot, ModSource, SamplerSettings, SLOTS, VOICES,
};
use prowave_exs::params::{id, modulation as raw, Modulator};
use prowave_exs::units::{lfo_rate_hz, pitch_mod_cents};
use prowave_exs::{Instrument, Parameters};

use super::exs::envelope;

/// The Sampler's settings for `instrument`, or `None` when it has no parameters block. What
/// has no counterpart (other sources and destinations, inverted envelopes) is left out.
pub fn settings(instrument: &Instrument) -> Option<SamplerSettings> {
    let p = &instrument.parameters;
    if p.is_empty() {
        return None;
    }
    let mut s = SamplerSettings::default();
    filter(p, &mut s);
    s.voices = p.or(id::VOICES, 16).clamp(1, VOICES as i16) as u8;
    s.bend_range = p.or(id::PITCH_BEND_UP, 2).clamp(0, 24) as u8;
    if let Some(e) = envelope(p, 1) {
        s.env2 = EnvSettings {
            attack: e.attack,
            hold: e.hold,
            decay: e.decay,
            sustain: e.sustain,
            release: e.release,
        };
    }
    matrix(p, &mut s);
    Some(s.clamped())
}

fn filter(p: &Parameters, s: &mut SamplerSettings) {
    s.filter.on = p.or(id::FILTER_ON, 0) != 0;
    let kind = p.or(id::FILTER_TYPE, 0);
    s.filter.mode = match kind {
        4 => FilterMode::HighPass,
        5 => FilterMode::BandPass,
        _ => FilterMode::LowPass,
    };
    // 24 and 18 dB a octave use the four-pole filter; 12 and 6 dB the two-pole one.
    s.filter.four_pole = matches!(kind, 0 | 1);
    // 0 to 1000 across 20 Hz to 20 kHz, evenly in octaves.
    let cutoff = f32::from(p.or(id::FILTER_CUTOFF, 1000).clamp(0, 1000)) / 1000.0;
    s.filter.cutoff_hz = 20.0 * 1000f32.powf(cutoff);
    s.filter.resonance = f32::from(p.or(id::FILTER_RESONANCE, 0).clamp(0, 1000)) / 1000.0;
    s.filter.key_track = f32::from(p.or(id::FILTER_KEY_TRACK, 0).clamp(0, 1000)) / 1000.0;
}

fn source_of(number: i16) -> Option<ModSource> {
    Some(match number {
        raw::SOURCE_MOD_WHEEL => ModSource::ModWheel,
        raw::SOURCE_VELOCITY => ModSource::Velocity,
        raw::SOURCE_KEY => ModSource::Key,
        raw::SOURCE_LFO1 => ModSource::Lfo1,
        raw::SOURCE_LFO2 => ModSource::Lfo2,
        raw::SOURCE_LFO3 => ModSource::Lfo3,
        raw::SOURCE_ENV1 => ModSource::AmpEnv,
        raw::SOURCE_ENV2 => ModSource::Env2,
        _ => return None,
    })
}

fn destination_of(number: i16) -> Option<ModDest> {
    Some(match number {
        raw::DEST_PITCH => ModDest::Pitch,
        raw::DEST_CUTOFF => ModDest::Cutoff,
        raw::DEST_RESONANCE => ModDest::Resonance,
        raw::DEST_VOLUME => ModDest::Volume,
        raw::DEST_PAN => ModDest::Pan,
        raw::DEST_LFO3_RATE => ModDest::Lfo3Rate,
        raw::DEST_SAMPLE_START => ModDest::SampleStart,
        _ => return None,
    })
}

/// A raw amount (-1000 to 1000) as the matrix's (-1 to 1 of the destination's full range).
fn amount_of(dest: ModDest, value: i16) -> f32 {
    let value = value.clamp(-1000, 1000);
    let x = f32::from(value) / 1000.0;
    match dest {
        // The full amount sweeps the whole cutoff range (10 octaves; the matrix's is 6).
        ModDest::Cutoff => x * 10.0 / 6.0,
        // Cents, on a curve that is fine near zero; the matrix's range is ±24 semitones.
        ModDest::Pitch => pitch_mod_cents(value) / 2400.0,
        // The full amount is the whole sample; the matrix's range is half of it.
        ModDest::SampleStart => x * 2.0,
        _ => x,
    }
    .clamp(-1.0, 1.0)
}

fn bipolar(source: ModSource) -> bool {
    matches!(source, ModSource::Lfo1 | ModSource::Lfo2 | ModSource::Lfo3)
}

/// The rows as the matrix's slots: with a via, one slot for the amount at its lowest and one
/// that the via adds up to the amount at its highest.
fn matrix(p: &Parameters, s: &mut SamplerSettings) {
    let mut slots = Vec::new();
    let mut used = [false; 3];
    for m in p.modulators() {
        let (Some(source), Some(dest)) = (source_of(m.source), destination_of(m.destination))
        else {
            tracing::info!("exs: a modulation row has no counterpart: {m:?}");
            continue;
        };
        // Key to cutoff is the filter's key tracking.
        if source == ModSource::Key && dest == ModDest::Cutoff && m.via == raw::SOURCE_OFF {
            s.filter.key_track = (f32::from(m.low) / 1000.0).clamp(0.0, 1.0);
            continue;
        }
        let Some(sign) = sign(&m, source) else {
            tracing::info!("exs: an inverted source has no counterpart: {m:?}");
            continue;
        };
        let lfo = [ModSource::Lfo1, ModSource::Lfo2, ModSource::Lfo3]
            .iter()
            .position(|&l| l == source);
        let mut scale = sign;
        if let Some(i) = lfo {
            let Some(depth) = lfo_depth(p, i) else {
                continue;
            };
            used[i] = true;
            scale *= depth;
        }
        let via = source_of(m.via);
        let (low, high) = if m.via_inverted && via.is_some() {
            (m.high, m.low)
        } else {
            (m.low, m.high)
        };
        let low = amount_of(dest, low) * scale;
        let high = amount_of(dest, high) * scale;
        let mut push = |via, amount: f32| {
            if amount != 0.0 {
                slots.push(ModSlot {
                    source,
                    via,
                    dest,
                    amount: amount.clamp(-1.0, 1.0),
                });
            }
        };
        push(ModSource::None, low);
        if let Some(via) = via {
            push(via, high - low);
        }
    }
    if slots.len() > SLOTS {
        tracing::info!("exs: the matrix keeps {SLOTS} of {} slots", slots.len());
    }
    for (slot, m) in s.matrix.iter_mut().zip(slots) {
        *slot = m;
    }
    for (i, lfo) in s.lfos.iter_mut().enumerate().filter(|(i, _)| used[*i]) {
        lfo.rate_hz = lfo_rate_hz(p.or(id::LFO_RATE[i], 98)).unwrap_or(lfo.rate_hz);
        lfo.shape = shape(p.or(id::LFO_WAVE[i], 0)).0;
        lfo.delay = 0.0;
        // A negative fade is a fade out, which the Sampler's LFOs do not do.
        lfo.fade = f32::from(p.or(id::LFO_FADE[i], 0).clamp(0, 10_000)) / 1000.0;
        // Only the first LFO starts again with each note.
        lfo.key_sync = i == 0;
    }
}

/// The sign an inverted source gives the amount; `None` when inversion cannot be expressed
/// (an envelope or velocity turned upside down).
fn sign(m: &Modulator, source: ModSource) -> Option<f32> {
    match (m.source_inverted, bipolar(source)) {
        (false, _) => Some(1.0),
        (true, true) => Some(-1.0),
        (true, false) => None,
    }
}

/// EXS's wave number as a shape, and how much of the amount it uses (a unipolar wave half).
fn shape(wave: i16) -> (LfoShape, f32) {
    match wave {
        1 => (LfoShape::SawDown, 1.0),
        2 => (LfoShape::SawUp, 1.0),
        3 => (LfoShape::Square, 0.5),
        4 => (LfoShape::Square, 1.0),
        5 | 6 => (LfoShape::Random, 1.0),
        7 => (LfoShape::Sine, 1.0),
        _ => (LfoShape::Triangle, 1.0),
    }
}

/// How much of an amount LFO `i` uses, or `None` when it stands still.
fn lfo_depth(p: &Parameters, i: usize) -> Option<f32> {
    lfo_rate_hz(p.or(id::LFO_RATE[i], 98))?;
    Some(shape(p.or(id::LFO_WAVE[i], 0)).1)
}

#[cfg(test)]
#[path = "exs_settings_tests.rs"]
mod tests;
