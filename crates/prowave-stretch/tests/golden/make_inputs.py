#!/usr/bin/env python3
"""Writes the golden inputs (raw 32-bit float, interleaved) next to this script.

0.4 s at 44.1 kHz of: a chord of harmonic notes over a faint noise floor (real recordings
always have one; a perfectly empty spectrum makes the formant estimate depend on FFT
rounding), white noise, and a buzzy voice-like pulse train, in mono and stereo."""
import numpy as np, os
HERE = os.path.dirname(os.path.abspath(__file__))
SR, SECS = 44100, 0.4
n = int(SR * SECS); t = np.arange(n) / SR; rng = np.random.default_rng(1)
chord = sum(0.15 / h * np.sin(2 * np.pi * f * h * t + h) for f in (220, 277.18, 329.63) for h in range(1, 6))
chord = chord + 1e-5 * rng.standard_normal(n)
noise = 0.3 * rng.standard_normal(n)
pulses = np.zeros(n); pulses[:: int(SR / 130)] = 1.0
voice = np.convolve(pulses, np.exp(-np.arange(200) / 25) * np.sin(np.arange(200) * 0.35))[:n] * 0.5
def stereo(x): return np.stack([x, np.roll(x, 37) * 0.8], 1).reshape(-1)
for name, x in [("in_chord_1", chord), ("in_chord_2", stereo(chord)), ("in_noise_2", stereo(noise)),
                ("in_voice_1", voice), ("in_voice_2", stereo(voice))]:
    x.astype("<f4").tofile(os.path.join(HERE, name + ".f32"))
