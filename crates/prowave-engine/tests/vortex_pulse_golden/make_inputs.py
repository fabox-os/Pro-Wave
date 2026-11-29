#!/usr/bin/env python3
"""Writes the golden inputs (mono, raw 32-bit float, 0.6 s at 48 kHz) next to this script:
a plucked string, two strummed notes of different loudness, a sweep, noise bursts with gaps
(to hear the release), and a signal over full scale."""
import numpy as np, os
HERE = os.path.dirname(os.path.abspath(__file__))
SR = 48000
n = int(0.6 * SR); t = np.arange(n) / SR; rng = np.random.default_rng(7)

def pluck(f0, amp, decay, start=0.0):
    tt = np.clip(t - start, 0, None)
    env = np.where(t >= start, amp * np.exp(-decay * tt), 0.0)
    return env * sum(np.sin(2 * np.pi * f0 * h * tt + h) / h for h in range(1, 7)) / 2.2

pl = pluck(196.0, 0.8, 5.0) + 1e-4 * rng.standard_normal(n)
strum = pluck(196.0, 0.9, 6.0) + pluck(247.0, 0.18, 6.0, 0.3)
f1, f2 = 40.0, 9000.0
k = np.log(f2 / f1) / t[-1]
sweep = 0.35 * np.sin(2 * np.pi * f1 * (np.exp(k * t) - 1) / k)
bursts = np.zeros(n)
for s in (0.0, 0.2, 0.4):
    a, b = int(s * SR), int((s + 0.06) * SR)
    bursts[a:b] = 0.5 * rng.standard_normal(b - a).clip(-3, 3) / 2
hot = 1.8 * np.sin(2 * np.pi * 220 * t) * np.minimum(1.0, t / 0.05)
for name, x in [("in_pluck", pl), ("in_strum", strum), ("in_sweep", sweep), ("in_bursts", bursts), ("in_hot", hot)]:
    x.astype("<f4").tofile(os.path.join(HERE, name + ".f32"))
