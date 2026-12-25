//! Reading one SFZ line and one value: comments, tokens, keys, numbers and sample paths.

use crate::{Error, FilterKind, MAX_SAMPLE_PATH};

/// `lpf_2p`, `hpf_4p`, `bpf_2p` and the like.
pub(crate) fn parse_filter_type(value: &str) -> Option<(FilterKind, u8)> {
    let (kind, poles) = value.trim().split_once('_')?;
    let kind = match kind.to_ascii_lowercase().as_str() {
        "lpf" => FilterKind::LowPass,
        "hpf" => FilterKind::HighPass,
        "bpf" => FilterKind::BandPass,
        _ => return None,
    };
    let poles = poles.to_ascii_lowercase().strip_suffix('p')?.parse().ok()?;
    matches!(poles, 1 | 2 | 4 | 6).then_some((kind, poles))
}

/// The sample path is relative to the instrument and may not leave it.
pub(crate) fn check_sample_path(path: &str) -> Result<(), Error> {
    let bad = || Error::BadSamplePath {
        sample: path.chars().take(120).collect(),
    };
    if path.is_empty() || path.len() > MAX_SAMPLE_PATH || path.contains('\0') {
        return Err(bad());
    }
    if path.starts_with('/') || path.starts_with('\\') {
        return Err(bad());
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        // A Windows drive-relative or absolute path.
        return Err(bad());
    }
    if path.split(['/', '\\']).any(|part| part == "..") {
        return Err(bad());
    }
    Ok(())
}

/// Removes a `//` comment, leaving `//` inside a quoted value alone.
pub(crate) fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut quoted = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => quoted = !quoted,
            b'/' if !quoted && i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                return &line[..i];
            }
            _ => {}
        }
        i += 1;
    }
    line
}

/// Splits a line into whitespace-separated tokens, keeping quoted values (which may contain
/// spaces) in one token and dropping the quotes.
pub(crate) fn tokenize(line: &str) -> Result<Vec<String>, Error> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !token.is_empty() {
                    tokens.push(std::mem::take(&mut token));
                }
            }
            c => token.push(c),
        }
    }
    if quoted {
        return Err(Error::UnterminatedQuote);
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    Ok(tokens)
}

/// A key number, an SFZ note name (`C4` is middle C, `C#4`, `Db4`, `C-1`) or a negative number.
pub(crate) fn parse_key(value: &str) -> Option<u8> {
    if let Some(midi) = note_name(value) {
        return Some(midi);
    }
    let v = parse_number(value)?;
    Some(v.round().clamp(0.0, 127.0) as u8)
}

pub(crate) fn note_name(value: &str) -> Option<u8> {
    let mut chars = value.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let mut semitone: i32 = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let mut rest = chars.as_str();
    if let Some(accidental) = rest.chars().next() {
        if accidental == '#' || accidental == 'b' || accidental == 'B' {
            semitone += if accidental == '#' { 1 } else { -1 };
            rest = &rest[1..];
        }
    }
    // Saturating, so a huge octave in an untrusted file cannot overflow (a panic in debug builds).
    let octave = rest.parse::<i32>().ok()?;
    let midi = octave
        .saturating_add(1)
        .saturating_mul(12)
        .saturating_add(semitone);
    Some(midi.clamp(0, 127) as u8)
}

pub(crate) fn parse_level(value: &str) -> Option<u8> {
    let v = parse_number(value)?;
    Some(v.round().clamp(0.0, 127.0) as u8)
}

pub(crate) fn parse_number(value: &str) -> Option<f32> {
    let v = value.parse::<f32>().ok()?;
    v.is_finite().then_some(v)
}

pub(crate) fn parse_frame(value: &str) -> Option<u32> {
    let v = parse_number(value)?;
    if v < 0.0 {
        None
    } else {
        Some(v.min(u32::MAX as f32) as u32)
    }
}

pub(crate) fn parse_seconds(value: &str) -> Option<f32> {
    Some(parse_number(value)?.clamp(0.0, 60.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_names_cover_the_midi_range() {
        assert_eq!(note_name("C4"), Some(60));
        assert_eq!(note_name("A4"), Some(69));
        assert_eq!(note_name("C-1"), Some(0));
        assert_eq!(note_name("G9"), Some(127));
        assert_eq!(note_name("Cb4"), Some(59));
        assert_eq!(note_name("B#3"), Some(60));
        assert_eq!(note_name("nope"), None);
    }

    #[test]
    fn a_huge_octave_does_not_overflow() {
        assert_eq!(note_name("C2147483647"), Some(127));
        assert_eq!(note_name("C-2147483648"), Some(0));
    }

    #[test]
    fn sample_paths_are_relative() {
        assert!(check_sample_path("Kit/kick.wav").is_ok());
        assert!(check_sample_path("../kick.wav").is_err());
        assert!(check_sample_path("/kick.wav").is_err());
        assert!(check_sample_path("C:\\kick.wav").is_err());
        assert!(check_sample_path("Kit\\..\\kick.wav").is_err());
    }
}
