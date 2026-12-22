//! The outputs of an instrument plug-in beyond its main one (Logic: a multi-output
//! instrument's outputs 3-4, 5-6...). Each pair plays into a bus, where an Aux strip is its
//! channel strip; a pair given no bus is not heard. Like the pads of a Drum Machine they
//! leave before the instrument's own strip.

use crate::plugin::PLUGIN_BLOCK;
use crate::plugin_instrument::BlockInstrument;

/// The most pairs that are played.
const MOST: usize = 16;

struct Pair {
    /// The bus the block being played goes to, or 0.
    bus: u16,
    left: [f32; PLUGIN_BLOCK],
    right: [f32; PLUGIN_BLOCK],
    /// The frame rendered last and its bus (the block read next may go elsewhere).
    now: (u16, f32, f32),
}

/// Made off the audio thread, with the plug-in.
pub(crate) struct Outputs(Box<[Pair]>);

impl Outputs {
    pub(crate) fn new(plugin: Option<&dyn BlockInstrument>) -> Self {
        let count = plugin.map_or(0, BlockInstrument::extra_outputs).min(MOST);
        let pair = || Pair {
            bus: 0,
            left: [0.0; PLUGIN_BLOCK],
            right: [0.0; PLUGIN_BLOCK],
            now: (0, 0.0, 0.0),
        };
        Self((0..count).map(|_| pair()).collect())
    }

    /// Takes frame `at` of the block being played.
    #[inline]
    pub(crate) fn step(&mut self, at: usize) {
        for pair in &mut self.0 {
            pair.now = (pair.bus, pair.left[at], pair.right[at]);
        }
    }

    /// Reads the block `plugin` just rendered.
    pub(crate) fn take(&mut self, plugin: &mut dyn BlockInstrument) {
        for (n, pair) in self.0.iter_mut().enumerate() {
            pair.bus = plugin.extra_bus(n);
            pair.left.fill(0.0);
            pair.right.fill(0.0);
            if pair.bus > 0 {
                plugin.extra_output(n, &mut pair.left, &mut pair.right);
            }
        }
    }

    /// The frame rendered last of every pair that has a bus: `(bus, left, right)`.
    pub(crate) fn frames(&self) -> impl Iterator<Item = (u16, f32, f32)> + '_ {
        self.0.iter().map(|pair| pair.now).filter(|now| now.0 > 0)
    }
}
