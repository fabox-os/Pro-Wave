//! The pan control of a stereo channel strip (Logic: right-click the Pan knob for Balance or
//! Stereo Pan). In Stereo Pan the knob moves the middle of the stereo image and the ring round
//! it sets how wide the image is; a width below zero swaps left and right. Binaural Pan is not
//! offered.

#[derive(Clone, Copy)]
pub enum Mode {
    Balance,
    Stereo,
}
