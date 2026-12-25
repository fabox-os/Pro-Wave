//! A Windows command line from a program and its arguments, quoted so that the other process's
//! C runtime splits it back into the same pieces.

const SPACE: u16 = b' ' as u16;
const TAB: u16 = b'\t' as u16;
const QUOTE: u16 = b'"' as u16;
const BACKSLASH: u16 = b'\\' as u16;

/// Appends `arg` (UTF-16, without its NUL) to `line`, with a space before all but the first.
pub(super) fn push(line: &mut Vec<u16>, arg: &[u16]) {
    if !line.is_empty() {
        line.push(SPACE);
    }
    let plain = !arg.is_empty() && !arg.iter().any(|c| matches!(*c, SPACE | TAB | QUOTE));
    if plain {
        line.extend_from_slice(arg);
        return;
    }
    line.push(QUOTE);
    // Backslashes count only before a quote, where they are doubled.
    let mut backslashes = 0;
    for &c in arg {
        match c {
            BACKSLASH => backslashes += 1,
            QUOTE => {
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
        line.push(c);
    }
    line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
    line.push(QUOTE);
}

#[cfg(test)]
mod tests {
    use super::push;

    fn line(args: &[&str]) -> String {
        let mut line = Vec::new();
        for arg in args {
            push(&mut line, &arg.encode_utf16().collect::<Vec<_>>());
        }
        String::from_utf16_lossy(&line)
    }

    #[test]
    fn arguments_are_quoted_only_where_they_must_be() {
        assert_eq!(line(&["a", "b c", ""]), r#"a "b c" """#);
        assert_eq!(line(&[r"C:\a\b.exe"]), r"C:\a\b.exe");
        // A backslash at the end of a quoted argument must not escape the closing quote.
        assert_eq!(line(&[r"C:\my plug-ins\"]), r#""C:\my plug-ins\\""#);
        assert_eq!(line(&[r#"say "hi""#]), r#""say \"hi\"""#);
        assert_eq!(line(&[r#"a\"b"#]), r#""a\\\"b""#);
    }
}
