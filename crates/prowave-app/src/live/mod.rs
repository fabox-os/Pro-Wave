//! The interface of [`prowave_studio::live`].
pub(crate) use prowave_studio::live::*;

mod pads;
pub(crate) mod window;
#[cfg(test)]
pub(crate) use feed::drive;

#[cfg(test)]
mod tests;
