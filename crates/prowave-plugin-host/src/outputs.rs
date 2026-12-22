//! The outputs of an instrument beyond its main one (Logic: a multi-output instrument's
//! outputs 3-4, 5-6...): where the plug-in writes them, and reading them back after a block.

/// The most output pairs beyond the main one that are read from a plug-in.
pub const MAX_EXTRA_OUTPUTS: usize = 16;

struct Pair {
    channels: [Vec<f32>; 2],
    /// The port has one channel: it is heard on both sides.
    mono: bool,
}

/// Made with the plug-in, so that nothing is allocated while it plays.
pub(crate) struct ExtraOutputs(Vec<Pair>);

impl ExtraOutputs {
    /// For ports of `channels` channels each (the plug-in's output ports after its first),
    /// played in blocks of up to `block` frames.
    pub(crate) fn new(channels: &[u32], block: usize) -> Self {
        let pairs = channels.iter().take(MAX_EXTRA_OUTPUTS).map(|&n| Pair {
            channels: [vec![0.0; block], vec![0.0; block]],
            mono: n == 1,
        });
        Self(pairs.collect())
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// Where the plug-in writes channel `channel` of extra pair `pair`, when it is read.
    pub(crate) fn pointer(&mut self, pair: usize, channel: usize) -> Option<*mut f32> {
        Some(
            self.0
                .get_mut(pair)?
                .channels
                .get_mut(channel)?
                .as_mut_ptr(),
        )
    }

    /// The last block of pair `pair`; silence for a pair there is none of.
    pub(crate) fn copy(&self, pair: usize, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
        let Some(pair) = self.0.get(pair) else {
            return;
        };
        let [l, r] = &pair.channels;
        let r = if pair.mono { l } else { r };
        for (out, from) in [(left, l), (right, r)] {
            let frames = out.len().min(from.len());
            out[..frames].copy_from_slice(&from[..frames]);
        }
    }

    /// The plug-in failed a block: what it left is not sound.
    pub(crate) fn clear(&mut self) {
        for pair in &mut self.0 {
            pair.channels.iter_mut().for_each(|c| c.fill(0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mono_port_is_heard_on_both_sides_and_a_missing_one_is_silent() {
        let mut extra = ExtraOutputs::new(&[1, 2], 4);
        assert_eq!(extra.len(), 2);
        for (pair, channel, value) in [(0, 0, 1.0), (1, 0, 2.0), (1, 1, 3.0)] {
            let Some(at) = extra.pointer(pair, channel) else {
                panic!("pair {pair} channel {channel} is read")
            };
            // SAFETY: the buffer holds 4 samples.
            unsafe { *at = value };
        }
        assert!(extra.pointer(2, 0).is_none() && extra.pointer(0, 2).is_none());
        let (mut l, mut r) = ([9.0; 2], [9.0; 2]);
        extra.copy(0, &mut l, &mut r);
        assert_eq!((l, r), ([1.0, 0.0], [1.0, 0.0]));
        extra.copy(1, &mut l, &mut r);
        assert_eq!((l[0], r[0]), (2.0, 3.0));
        extra.copy(5, &mut l, &mut r);
        assert_eq!((l, r), ([0.0; 2], [0.0; 2]));
        assert_eq!(ExtraOutputs::new(&[2; 40], 1).len(), MAX_EXTRA_OUTPUTS);
    }
}
