//! The settings of the factory patches that load an instrument, by patch name. All values are
//! Pro Wave's own.
use super::factory::Voice;
use prowave_instruments::Kind;

const B3: Kind = Kind::Organ;

pub(super) fn piano(name: &str) -> Voice {
    let p = |tr, rate, bark, tone, decay| Voice::Piano([tr, rate, bark, tone, decay]);
    match name {
        "Bright Tine Piano" => p(0.0, 5.0, 0.4, 0.85, 1.0),
        "Classic Tine Piano" => p(0.0, 5.0, 0.35, 0.55, 1.0),
        "Dark Tine Ballad" => p(0.15, 3.5, 0.2, 0.2, 1.4),
        "Glassy Reed Piano" => p(0.0, 5.0, 0.1, 0.9, 0.8),
        "Phased Tines" => p(0.25, 2.0, 0.3, 0.6, 1.2),
        "Stage Suitcase" => p(0.55, 5.5, 0.45, 0.55, 1.1),
        "Velvet Reed Piano" => p(0.1, 4.0, 0.15, 0.3, 1.3),
        "Wide Tine Stereo" => p(0.65, 3.0, 0.25, 0.65, 1.2),
        "Mellow Reed Piano" => p(0.0, 5.0, 0.2, 0.25, 1.0),
        _ => p(0.7, 5.8, 0.4, 0.5, 1.0), // Suitcase Tremolo
    }
}

pub(super) fn organ(name: &str) -> Voice {
    let v = |sets, bars| Voice::Plugin(B3, sets, Some(bars));
    match name {
        "Classic Rock Organ" => v(
            &[
                ("Percussion", "Percussion", 0.0),
                ("Organ", "Distortion", 0.55),
                ("Organ", "Vibrato / Chorus", 5.0),
                ("Leslie", "Rotor Speed", 2.0),
            ],
            [8, 8, 8, 6, 0, 0, 0, 0, 6],
        ),
        "Gospel Drawbars" => v(
            &[
                ("Percussion", "Percussion", 0.0),
                ("Organ", "Vibrato / Chorus", 6.0),
                ("Organ", "Distortion", 0.3),
                ("Leslie", "Rotor Speed", 1.0),
            ],
            [8, 8, 8, 8, 8, 8, 8, 8, 8],
        ),
        "Jazz Combo Organ" => v(
            &[
                ("Percussion", "Percussion", 1.0),
                ("Percussion", "Harmonic", 1.0),
                ("Percussion", "Decay", 0.0),
                ("Percussion", "Level", 1.0),
                ("Organ", "Vibrato / Chorus", 6.0),
                ("Organ", "Distortion", 0.05),
                ("Leslie", "Rotor Speed", 1.0),
            ],
            [8, 8, 8, 0, 0, 0, 0, 0, 0],
        ),
        _ => v(
            &[
                ("Percussion", "Percussion", 0.0),
                ("Organ", "Key Click", 0.1),
                ("Organ", "Distortion", 0.0),
                ("Organ", "Vibrato / Chorus", 3.0),
                ("Leslie", "Rotor Speed", 1.0),
            ],
            [8, 0, 6, 0, 0, 0, 0, 0, 0],
        ),
    }
}

pub(super) fn clav(name: &str) -> Voice {
    let v = |sets| Voice::Plugin(Kind::Clav, sets, None);
    match name {
        "Funky Clav" => v(&[
            ("Pickups", "Pickup", 3.0),
            ("Tone", "Brilliant", 1.0),
            ("Tone", "Treble", 1.0),
            ("String", "Hardness", 0.8),
            ("Output", "Distortion", 0.2),
        ]),
        "Muted Clav" => v(&[
            ("Pickups", "Pickup", 2.0),
            ("String", "Mute", 0.7),
            ("String", "Decay", 1.2),
            ("Tone", "Soft", 1.0),
        ]),
        _ => v(&[
            ("Pickups", "Pickup", 0.0),
            ("Tone", "Medium", 1.0),
            ("Output", "Distortion", 0.45),
        ]),
    }
}

/// ES2, Retro Synth and Alchemy patches of the synthesizer-like categories.
pub(super) fn synth(name: &str) -> Voice {
    let es2 = |s| Voice::Plugin(Kind::Es2, s, None);
    let retro = |s| Voice::Plugin(Kind::RetroSynth, s, None);
    let alchemy = |s| Voice::Plugin(Kind::Alchemy, s, None);
    match name {
        "Airy Glass Pad" => es2(&[
            ("Oscillator 1", "Waveform", 3.0),
            ("Oscillator 2", "Waveform", 2.0),
            ("Oscillator 2", "Semitones", 12.0),
            ("Filter 1", "Cutoff", 6_000.0),
            ("Envelope 3 (Amp)", "Attack", 0.7),
            ("Envelope 3 (Amp)", "Release", 2.0),
        ]),
        "Analog Drift Pad" => es2(&[
            ("Oscillator 2", "Waveform", 0.0),
            ("Oscillator 1", "Fine Tune", -12.0),
            ("Oscillator 2", "Fine Tune", 14.0),
            ("Filter 1", "Cutoff", 1_400.0),
            ("Envelope 3 (Amp)", "Attack", 0.5),
            ("Envelope 3 (Amp)", "Release", 1.6),
            ("LFO 1", "Rate", 0.3),
        ]),
        "Bright Saw Lead" => es2(&[
            ("Filter 1", "Cutoff", 9_000.0),
            ("Filter 1", "Resonance", 0.25),
            ("Output", "Voice Mode", 2.0),
            ("Output", "Glide", 0.05),
            ("Envelope 3 (Amp)", "Attack", 0.004),
        ]),
        "Classic Analog Pad" => es2(&[
            ("Oscillator 2", "Fine Tune", 9.0),
            ("Filter 1", "Cutoff", 2_200.0),
            ("Envelope 3 (Amp)", "Attack", 0.35),
            ("Envelope 3 (Amp)", "Release", 1.0),
        ]),
        "Detuned Supersaw" => retro(&[
            ("Analog Engine", "Oscillator 2 Shape", 0.0),
            ("Global", "Unison Voices", 5.0),
            ("Global", "Unison Detune", 28.0),
            ("Filter", "Cutoff", 8_000.0),
            ("Amp Envelope", "Release", 0.6),
        ]),
        "Evolving Motion Pad" => alchemy(&[
            ("Source A", "Unison Voices", 5.0),
            ("MSEG", "Destination", 4.0),
            ("MSEG", "Amount", 0.8),
            ("MSEG", "Loop", 1.0),
            ("Morph", "Morph", 1.0),
            ("Amp Envelope", "Attack", 0.8),
            ("Amp Envelope", "Release", 2.0),
        ]),
        "Fat Mono Bass" => es2(&[
            ("Output", "Voice Mode", 1.0),
            ("Oscillator 3", "Level", 0.8),
            ("Filter 1", "Cutoff", 500.0),
            ("Filter 1", "Drive", 0.4),
            ("Envelope 3 (Amp)", "Sustain", 0.9),
        ]),
        "Hollow Pulse Lead" => es2(&[
            ("Oscillator 1", "Waveform", 1.0),
            ("Oscillator 1", "Pulse Width", 0.25),
            ("Output", "Voice Mode", 2.0),
            ("Filter 1", "Cutoff", 3_500.0),
        ]),
        "Lush Poly Strings" => es2(&[
            ("Oscillator 2", "Waveform", 0.0),
            ("Oscillator 2", "Fine Tune", 11.0),
            ("Filter 1", "Cutoff", 3_000.0),
            ("Envelope 3 (Amp)", "Attack", 0.25),
            ("Envelope 3 (Amp)", "Release", 0.9),
        ]),
        "Night Drive Arp" => alchemy(&[
            ("Arpeggiator", "Arpeggiator", 1.0),
            ("Arpeggiator", "Mode", 2.0),
            ("Arpeggiator", "Rate", 3.0),
            ("Arpeggiator", "Octaves", 2.0),
            ("Filter", "Cutoff", 1_800.0),
            ("Amp Envelope", "Release", 0.3),
        ]),
        "Soft Brass Synth" => es2(&[
            ("Filter 1", "Cutoff", 900.0),
            ("Filter 1", "Envelope Amount", 0.6),
            ("Envelope 2", "Attack", 0.12),
            ("Envelope 3 (Amp)", "Attack", 0.06),
        ]),
        "Warm Juno-style Pad" => retro(&[
            ("Analog Engine", "Oscillator 2 Shape", 1.0),
            ("Filter", "Cutoff", 1_500.0),
            ("Global", "Chorus", 0.7),
            ("Amp Envelope", "Attack", 0.4),
            ("Amp Envelope", "Release", 1.2),
        ]),
        "Sub Synth Bass" => retro(&[
            ("Analog Engine", "Oscillator 1 Shape", 2.0),
            ("Analog Engine", "Semitones", -12.0),
            ("Filter", "Cutoff", 350.0),
            ("Amp Envelope", "Sustain", 0.9),
        ]),
        "Bouncing Arp" => alchemy(&[
            ("Arpeggiator", "Arpeggiator", 1.0),
            ("Arpeggiator", "Mode", 0.0),
            ("Arpeggiator", "Rate", 3.0),
            ("Arpeggiator", "Gate", 0.3),
            ("Amp Envelope", "Release", 0.15),
        ]),
        "Gated Pluck Arp" => alchemy(&[
            ("Arpeggiator", "Arpeggiator", 1.0),
            ("Arpeggiator", "Mode", 3.0),
            ("Arpeggiator", "Rate", 5.0),
            ("Arpeggiator", "Gate", 0.2),
            ("Filter", "Cutoff", 4_000.0),
            ("Amp Envelope", "Decay", 0.15),
            ("Amp Envelope", "Sustain", 0.0),
        ]),
        "Rising Sequence" => alchemy(&[
            ("Arpeggiator", "Arpeggiator", 1.0),
            ("Arpeggiator", "Mode", 0.0),
            ("Arpeggiator", "Rate", 2.0),
            ("Arpeggiator", "Octaves", 4.0),
        ]),
        "Dark Atmosphere" => alchemy(&[
            ("Source B", "Mode", 1.0),
            ("Source A", "Semitones", -12.0),
            ("Filter", "Cutoff", 700.0),
            ("Amp Envelope", "Attack", 2.0),
            ("Amp Envelope", "Release", 4.0),
        ]),
        "Epic Riser" => alchemy(&[
            ("MSEG", "Destination", 2.0),
            ("MSEG", "Amount", 1.0),
            ("Source A", "Unison Voices", 7.0),
            ("Amp Envelope", "Attack", 3.0),
            ("Amp Envelope", "Release", 2.0),
        ]),
        "Tension Drone" => alchemy(&[
            ("Source A", "Unison Detune", 35.0),
            ("LFO", "Destination", 1.0),
            ("LFO", "Rate", 0.2),
            ("LFO", "Amount", 0.5),
            ("Filter", "Resonance", 0.6),
            ("Amp Envelope", "Attack", 1.5),
            ("Amp Envelope", "Release", 3.0),
        ]),
        "Analog Brass" => retro(&[
            ("Filter", "Cutoff", 900.0),
            ("Filter", "Envelope Amount", 0.7),
            ("Filter Envelope", "Attack", 0.1),
            ("Amp Envelope", "Attack", 0.05),
        ]),
        "Classic Pluck" => retro(&[
            ("Filter", "Cutoff", 1_200.0),
            ("Filter Envelope", "Decay", 0.18),
            ("Amp Envelope", "Decay", 0.4),
            ("Amp Envelope", "Sustain", 0.0),
        ]),
        "Retro Lead" => retro(&[
            ("Engine", "Engine", 1.0),
            ("Global", "Glide", 0.08),
            ("LFO", "Vibrato", 0.3),
        ]),
        _ => Voice::Synth,
    }
}

pub(super) fn strings(name: &str) -> Voice {
    let v = |s| Voice::Plugin(Kind::Strings, s, None);
    match name {
        "Cello Section" => v(&[("Ensemble", "Section", 3.0)]),
        "Violin Section" => v(&[("Ensemble", "Section", 1.0)]),
        "Full Strings Legato" => v(&[("Articulation", "Articulation", 1.0)]),
        "Strings Spiccato" => v(&[("Articulation", "Articulation", 3.0)]),
        "Pizzicato Section" => v(&[("Articulation", "Articulation", 4.0)]),
        "Chamber Ensemble" => v(&[("Ensemble", "Players", 2.0)]),
        "Film Score Tutti" => v(&[
            ("Ensemble", "Players", 8.0),
            ("Expression", "Brightness", 0.75),
        ]),
        _ => Voice::Synth,
    }
}

pub(super) fn horns(name: &str) -> Voice {
    let v = |s| Voice::Plugin(Kind::Horns, s, None);
    match name {
        "Brass Section" => v(&[("Ensemble", "Section", 0.0)]),
        "Soft Flugelhorn" => v(&[
            ("Ensemble", "Section", 1.0),
            ("Ensemble", "Players", 1.0),
            ("Expression", "Brightness", 0.2),
        ]),
        "French Horn Solo" => v(&[("Ensemble", "Section", 2.0), ("Ensemble", "Players", 1.0)]),
        "Trombone Section" => v(&[("Ensemble", "Section", 3.0)]),
        _ => Voice::Synth,
    }
}
