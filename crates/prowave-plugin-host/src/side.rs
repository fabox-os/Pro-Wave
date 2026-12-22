//! The side chain's signal on the audio thread, waiting for the block it belongs to.

/// Buffers for the next block's side chain, made with the plug-in (only for one that has the
/// input), so that filling them never allocates.
pub(crate) struct SideBuffer {
    channels: [Vec<f32>; 2],
    /// Frames given for the next block (0: none).
    frames: usize,
}

impl SideBuffer {
    pub(crate) fn new(block: usize) -> Self {
        Self {
            channels: [vec![0.0; block], vec![0.0; block]],
            frames: 0,
        }
    }

    /// The signal for the next block; past the size the buffers were made for it is cut.
    pub(crate) fn set(&mut self, left: &[f32], right: &[f32]) {
        let [l, r] = &mut self.channels;
        let frames = left.len().min(right.len()).min(l.len());
        l[..frames].copy_from_slice(&left[..frames]);
        r[..frames].copy_from_slice(&right[..frames]);
        self.frames = frames;
    }

    /// The signal of a block of `frames` frames, if it was given whole. It is used once: the
    /// next block needs its own.
    pub(crate) fn take(&mut self, frames: usize) -> Option<[&[f32]; 2]> {
        let given = std::mem::take(&mut self.frames);
        let [l, r] = &self.channels;
        (frames > 0 && given >= frames).then(|| [&l[..frames], &r[..frames]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signal_is_used_for_one_block() {
        let mut side = SideBuffer::new(4);
        assert!(side.take(2).is_none());
        side.set(&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]);
        assert_eq!(side.take(3), Some([&[1.0, 2.0, 3.0][..], &[4.0, 5.0, 6.0]]));
        assert!(side.take(3).is_none());
        // A block longer than what was given hears nothing rather than old sound.
        side.set(&[7.0], &[7.0]);
        assert!(side.take(2).is_none());
    }
}
