//! The one SPA "POD" PipeWire needs from us: the sample format of a stream. In C it is built
//! by inline functions of `spa/param/audio/format-utils.h`, so it is not in the library. A POD
//! is a size and a type (two 32-bit words), then a body padded to 8 bytes.

const TYPE_ID: u32 = 3;
const TYPE_INT: u32 = 4;
const TYPE_ARRAY: u32 = 13;
const TYPE_OBJECT: u32 = 15;

const OBJECT_FORMAT: u32 = 0x40003;
const PARAM_ENUM_FORMAT: u32 = 3;
const MEDIA_TYPE: u32 = 1;
const MEDIA_SUBTYPE: u32 = 2;
const AUDIO_FORMAT: u32 = 0x10001;
const AUDIO_RATE: u32 = 0x10003;
const AUDIO_CHANNELS: u32 = 0x10004;
const AUDIO_POSITION: u32 = 0x10005;
const MEDIA_AUDIO: u32 = 1;
const SUBTYPE_RAW: u32 = 1;
/// `SPA_AUDIO_FORMAT_F32_LE`.
const F32_LE: u32 = 283;
const FRONT_LEFT: u32 = 3;
const FRONT_RIGHT: u32 = 4;

/// The words of a POD, aligned to 8 bytes as PipeWire reads it.
#[repr(C, align(8))]
pub(super) struct Pod {
    words: [u32; 42],
}

impl Pod {
    pub(super) fn as_ptr(&self) -> *const u32 {
        self.words.as_ptr()
    }
}

/// A property of an object: its key, no flags, and a value of one word.
fn property(key: u32, kind: u32, value: u32) -> [u32; 6] {
    [key, 0, 4, kind, value, 0]
}

/// Interleaved 32-bit float at `rate` with `channels` channels. Two are front left and front
/// right; any other number has no positions, so that the stream's channel `n` is the device's
/// channel `n` (nothing is mixed up or down).
pub(super) fn f32_format(rate: u32, channels: u32) -> Pod {
    let mut words = [0u32; 42];
    let mut at = 0;
    let mut put = |part: &[u32]| {
        for &word in part {
            words[at] = word;
            at += 1;
        }
    };
    let positioned = channels == 2;
    // The object: the size of what follows these two words, its type and its id.
    let size = if positioned { 160 } else { 128 };
    put(&[size, TYPE_OBJECT, OBJECT_FORMAT, PARAM_ENUM_FORMAT]);
    put(&property(MEDIA_TYPE, TYPE_ID, MEDIA_AUDIO));
    put(&property(MEDIA_SUBTYPE, TYPE_ID, SUBTYPE_RAW));
    put(&property(AUDIO_FORMAT, TYPE_ID, F32_LE));
    put(&property(AUDIO_RATE, TYPE_INT, rate));
    put(&property(AUDIO_CHANNELS, TYPE_INT, channels));
    if positioned {
        // An array: the size and type of one element, then the elements.
        put(&[
            AUDIO_POSITION,
            0,
            16,
            TYPE_ARRAY,
            4,
            TYPE_ID,
            FRONT_LEFT,
            FRONT_RIGHT,
        ]);
    }
    Pod { words }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words `spa_format_audio_raw_build` of PipeWire 1.0.5 writes for the same formats.
    #[test]
    fn the_formats_are_built_as_the_spa_headers_build_them() {
        let stereo = [
            160, 15, 262147, 3, 1, 0, 4, 3, 1, 0, 2, 0, 4, 3, 1, 0, 65537, 0, 4, 3, 283, 0, 65539,
            0, 4, 4, 48000, 0, 65540, 0, 4, 4, 2, 0, 65541, 0, 16, 13, 4, 3, 3, 4,
        ];
        assert_eq!(f32_format(48_000, 2).words, stereo);
        // Four unpositioned channels: no positions.
        let four = [
            128, 15, 262147, 3, 1, 0, 4, 3, 1, 0, 2, 0, 4, 3, 1, 0, 65537, 0, 4, 3, 283, 0, 65539,
            0, 4, 4, 48000, 0, 65540, 0, 4, 4, 4, 0,
        ];
        assert_eq!(f32_format(48_000, 4).words[..34], four);
    }
}
