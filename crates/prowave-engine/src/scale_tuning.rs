//! Scala scales (`.scl`): a tuning other than twelve equal steps for the built-in synth, the
//! SoundFont instruments and the native instruments that have a pitch to tune.
//!
//! A Scala file lists the steps of a scale in cents or as ratios, the last one being the
//! interval the scale repeats at (usually the octave, 2/1). Here the scale's first note, the
//! unison that is not listed, is middle C (MIDI key 60), which keeps the pitch it has in equal
//! temperament at the project's reference pitch; the scale then runs up and down the keys from
//! there, one step to a key, repeating at its period. A scale of seven steps puts seven keys
//! in an octave, and a scale of 19 puts 19 keys in it, so a keyboard plays it as it is laid out.
//!
//! A keyboard mapping (`.kbm`) says it differently: which keys are retuned, which key is the
//! scale's first note, a reference key with the frequency it sounds at, and a pattern that
//! puts the scale's notes on the keys (a key may be left out). With one, the pitch of the
//! reference key is the file's own, given for A4 = 440 Hz and moved with the project's
//! reference pitch (Project Settings > Tuning), and the keys outside its range, and the keys
//! it leaves out, keep equal temperament.
//!
//! What the engine takes from a scale is a table of 128 ratios: the pitch of each key against
//! the pitch it has in equal temperament. The table is made when the file is read, not on the
//! audio thread.

/// The most steps a scale may have. A file with more is refused.
pub const MAX_STEPS: usize = 1024;
/// The table's ratios are held to this many cents either way of equal temperament, so that a
/// scale of very small or very large steps cannot send a key out of hearing.
const MAX_CENTS_OFF: f64 = 4800.0;
/// The key whose pitch is the scale's unison.
pub const ROOT_KEY: i32 = 60;

/// The most keys a keyboard mapping's pattern may have.
pub const MAX_MAP_SIZE: usize = 1024;

/// A Scala keyboard mapping (`.kbm`).
#[derive(Clone, Debug, PartialEq)]
pub struct KeyMap {
    /// The file as it was read, so that the project can keep it.
    pub source: String,
    /// The keys the mapping retunes: from the first to the last, as MIDI key numbers.
    pub first: u8,
    pub last: u8,
    /// The key that gets the first note of the pattern.
    pub middle: u8,
    /// The key whose frequency is given, and that frequency in Hz (for A4 = 440 Hz).
    pub reference: u8,
    pub reference_hz: f64,
    /// The scale degree at which the pattern repeats (the formal octave).
    pub octave_degree: i64,
    /// The scale degree of each key of the pattern from the middle key up (`None`: left out).
    /// Empty: one degree to a key, as it comes.
    pub pattern: Vec<Option<i64>>,
}

impl KeyMap {
    /// Reads a Scala keyboard mapping file.
    pub fn parse(text: &str) -> Result<Self, String> {
        // Comments begin with `!`; each other line gives one value, then perhaps a remark.
        let mut values = text
            .lines()
            .filter(|l| !l.trim_start().starts_with('!'))
            .map(|l| l.split_whitespace().next().unwrap_or(""))
            .filter(|t| !t.is_empty());
        let mut next = |what: &str| values.next().ok_or_else(|| format!("{what} is missing"));
        let number = |t: &str, what: &str| -> Result<i64, String> {
            t.parse::<i64>()
                .map_err(|_| format!("\"{t}\" is not a number ({what})"))
        };
        let size = number(next("the size of the pattern")?, "the size of the pattern")?;
        let first = number(next("the first key")?, "the first key")?;
        let last = number(next("the last key")?, "the last key")?;
        let middle = number(next("the middle key")?, "the middle key")?;
        let reference = number(next("the reference key")?, "the reference key")?;
        let hz_text = next("the reference frequency")?;
        let reference_hz: f64 = hz_text
            .parse()
            .map_err(|_| format!("\"{hz_text}\" is not a frequency"))?;
        let octave_degree = number(next("the formal octave")?, "the formal octave")?;
        if !(0..=MAX_MAP_SIZE as i64).contains(&size) {
            return Err(format!(
                "the pattern has {size} keys (at most {MAX_MAP_SIZE})"
            ));
        }
        let key = |v: i64, what: &str| {
            u8::try_from(v)
                .ok()
                .filter(|k| *k <= 127)
                .ok_or_else(|| format!("{what} is {v}, not a key from 0 to 127"))
        };
        let (first, last) = (key(first, "the first key")?, key(last, "the last key")?);
        let (middle, reference) = (
            key(middle, "the middle key")?,
            key(reference, "the reference key")?,
        );
        if first > last {
            return Err("the first key is above the last".into());
        }
        if !(reference_hz.is_finite() && (1.0..=20_000.0).contains(&reference_hz)) {
            return Err(format!(
                "{reference_hz} Hz is not a frequency from 1 to 20000"
            ));
        }
        if size > 0 && octave_degree < 1 {
            return Err("the formal octave must be at least 1 degree".into());
        }
        let mut pattern = Vec::with_capacity(size as usize);
        for _ in 0..size {
            let t = values.next().ok_or_else(|| {
                format!("{size} keys are announced and {} are given", pattern.len())
            })?;
            pattern.push(if t.eq_ignore_ascii_case("x") {
                None
            } else {
                Some(number(t, "a key of the pattern")?)
            });
        }
        Ok(Self {
            source: text.to_string(),
            first,
            last,
            middle,
            reference,
            reference_hz,
            octave_degree,
            pattern,
        })
    }

    /// The scale degree `key` plays, or `None` when the pattern leaves it out.
    fn degree_of(&self, key: u8) -> Option<i64> {
        let from_middle = i64::from(key) - i64::from(self.middle);
        if self.pattern.is_empty() {
            return Some(from_middle);
        }
        let size = self.pattern.len() as i64;
        let repeat = from_middle.div_euclid(size);
        let at = from_middle.rem_euclid(size) as usize;
        self.pattern[at].map(|d| d + repeat * self.octave_degree)
    }

    /// The table for the scale of `degrees` that repeats at `period` cents.
    fn ratios(&self, degrees: &[f64], period: f64) -> Result<[f32; 128], String> {
        let cents_of = |d: i64| {
            let n = degrees.len() as i64;
            (d.div_euclid(n) as f64) * period + degrees[d.rem_euclid(n) as usize]
        };
        let reference = self
            .degree_of(self.reference)
            .ok_or("the reference key is left out of the pattern")?;
        let reference_cents = cents_of(reference);
        let mut ratios = [1.0f32; 128];
        for key in self.first..=self.last {
            let Some(degree) = self.degree_of(key) else {
                continue;
            };
            let above = cents_of(degree) - reference_cents;
            // Against the key's equal-temperament pitch at A4 = 440 Hz.
            let equal = 440.0 * (f64::from(i32::from(key) - 69) / 12.0).exp2();
            let target = self.reference_hz * (above / 1200.0).exp2();
            let off = (1200.0 * (target / equal).log2()).clamp(-MAX_CENTS_OFF, MAX_CENTS_OFF);
            ratios[usize::from(key)] = (off / 1200.0).exp2() as f32;
        }
        Ok(ratios)
    }
}

/// A scale and the table of its keys.
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleTuning {
    /// The description the file gives (it may be empty).
    pub description: String,
    /// Steps in the scale: its unison and the notes listed, not counting the repeat.
    pub steps: usize,
    /// The interval the scale repeats at, in cents.
    pub period_cents: f64,
    /// The file as it was read, so that the project can keep it.
    pub source: String,
    /// The keyboard mapping that puts the scale on the keys; `None`: the scale runs up from
    /// middle C one step to a key.
    pub keymap: Option<KeyMap>,
    /// The scale's notes in cents from its unison, which is the first.
    degrees: Vec<f64>,
    /// The pitch of each key against equal temperament (1.0: the same).
    ratios: [f32; 128],
}

impl ScaleTuning {
    /// Reads a Scala file.
    pub fn parse(text: &str) -> Result<Self, String> {
        // Lines that begin with `!` are comments; everything else counts, an empty
        // description line too.
        let mut lines = text.lines().filter(|l| !l.trim_start().starts_with('!'));
        let description = lines.next().ok_or("the file is empty")?.trim().to_string();
        let count: usize = lines
            .next()
            .and_then(|l| l.split_whitespace().next())
            .and_then(|t| t.parse().ok())
            .ok_or("the number of notes is missing")?;
        if count == 0 {
            return Err("the scale has no notes".into());
        }
        if count > MAX_STEPS {
            return Err(format!("more than {MAX_STEPS} notes"));
        }
        let mut listed = Vec::with_capacity(count);
        for line in lines.take(count) {
            listed.push(Self::cents_of(line)?);
        }
        if listed.len() < count {
            return Err(format!(
                "{count} notes are announced and {} are given",
                listed.len()
            ));
        }
        // The last note is where the scale starts over.
        let period_cents = listed.pop().unwrap_or(1200.0);
        if period_cents <= 0.0 || period_cents.is_nan() {
            return Err("the scale repeats at an interval that is not above the unison".into());
        }
        let mut degrees = Vec::with_capacity(count);
        degrees.push(0.0);
        degrees.extend(listed);
        let steps = degrees.len();
        let ratios = Self::linear_ratios(&degrees, period_cents);
        Ok(Self {
            description,
            steps,
            period_cents,
            source: text.to_string(),
            keymap: None,
            degrees,
            ratios,
        })
    }

    /// The table of a scale run up from middle C, one step to a key.
    fn linear_ratios(degrees: &[f64], period_cents: f64) -> [f32; 128] {
        let steps = degrees.len() as i32;
        let mut ratios = [1.0f32; 128];
        for (key, ratio) in ratios.iter_mut().enumerate() {
            let from_root = key as i32 - ROOT_KEY;
            let octave = from_root.div_euclid(steps);
            let degree = from_root.rem_euclid(steps) as usize;
            let cents = f64::from(octave) * period_cents + degrees[degree];
            let off = (cents - f64::from(from_root) * 100.0).clamp(-MAX_CENTS_OFF, MAX_CENTS_OFF);
            *ratio = (off / 1200.0).exp2() as f32;
        }
        ratios
    }

    /// This scale put on the keys as the keyboard mapping in `text` says.
    pub fn with_keymap(&self, text: &str) -> Result<Self, String> {
        let keymap = KeyMap::parse(text)?;
        let ratios = keymap.ratios(&self.degrees, self.period_cents)?;
        Ok(Self {
            keymap: Some(keymap),
            ratios,
            ..self.clone()
        })
    }

    /// This scale without a keyboard mapping.
    pub fn without_keymap(&self) -> Self {
        Self {
            keymap: None,
            ratios: Self::linear_ratios(&self.degrees, self.period_cents),
            ..self.clone()
        }
    }

    /// One note of a file in cents: a number with a point is cents, otherwise a ratio
    /// (`3/2`, or a whole number over 1). Whatever follows the number is a remark.
    fn cents_of(line: &str) -> Result<f64, String> {
        let token = line.split_whitespace().next().unwrap_or("");
        let bad = || format!("\"{}\" is not a note", line.trim());
        if token.contains('.') {
            let cents: f64 = token.parse().map_err(|_| bad())?;
            return if cents.is_finite() {
                Ok(cents)
            } else {
                Err(bad())
            };
        }
        let (num, den) = token.split_once('/').unwrap_or((token, "1"));
        let (n, d): (f64, f64) = (
            num.parse().map_err(|_| bad())?,
            den.parse().map_err(|_| bad())?,
        );
        if n > 0.0 && d > 0.0 && n.is_finite() && d.is_finite() {
            Ok(1200.0 * (n / d).log2())
        } else {
            Err(bad())
        }
    }

    /// The pitch of each key against equal temperament.
    pub fn ratios(&self) -> &[f32; 128] {
        &self.ratios
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const JUST_MAJOR: &str = "! just.scl\n!\nJust intonation major scale\n 7\n!\n 9/8\n 5/4\n 4/3\n 3/2\n 5/3\n 15/8\n 2/1\n";

    fn cents(r: f32) -> f64 {
        1200.0 * f64::from(r).log2()
    }

    #[test]
    fn twelve_equal_steps_leave_every_key_as_it_is() {
        let mut text = String::from("12 tone equal temperament\n 12\n");
        for i in 1..=12 {
            text.push_str(&format!(" {}.0\n", i * 100));
        }
        let s = ScaleTuning::parse(&text).unwrap();
        assert_eq!((s.steps, s.period_cents), (12, 1200.0));
        for r in s.ratios() {
            assert!((cents(*r)).abs() < 1.0e-3, "{r}");
        }
    }

    #[test]
    fn a_just_scale_puts_its_notes_on_consecutive_keys_and_repeats_each_octave() {
        let s = ScaleTuning::parse(JUST_MAJOR).unwrap();
        assert_eq!(s.description, "Just intonation major scale");
        assert_eq!(s.steps, 7);
        // Key 60 is the unison; key 64 is the fifth note's place: 4/3 would be key 63.
        let at = |key: usize| cents(s.ratios()[key]) + (key as f64 - 60.0) * 100.0;
        assert!(at(60).abs() < 1.0e-3);
        assert!((at(61) - 1200.0 * (9.0f64 / 8.0).log2()).abs() < 1.0e-3);
        assert!((at(64) - 1200.0 * 1.5f64.log2()).abs() < 1.0e-3);
        // One scale up it is an octave higher; below the root it counts down.
        assert!((at(67) - 1200.0).abs() < 1.0e-3);
        assert!((at(74) - 2400.0).abs() < 1.0e-3);
        assert!((at(59) - (1200.0 * (15.0f64 / 8.0).log2() - 1200.0)).abs() < 1.0e-3);
    }

    #[test]
    fn a_scale_need_not_repeat_at_the_octave() {
        // Bohlen-Pierce: 13 steps to a tritave (3/1), given in cents.
        let mut text = String::from("Bohlen-Pierce\n13\n");
        for i in 1..=13 {
            text.push_str(&format!("{:.3}\n", 1901.955 * f64::from(i) / 13.0));
        }
        let s = ScaleTuning::parse(&text).unwrap();
        assert_eq!(s.steps, 13);
        assert!((s.period_cents - 1901.955).abs() < 1.0e-6);
        let at = |key: usize| cents(s.ratios()[key]) + (key as f64 - 60.0) * 100.0;
        assert!((at(73) - 1901.955).abs() < 0.01);
    }

    /// The pitch of `key` in Hz at A4 = 440 Hz under `scale`.
    fn hz(scale: &ScaleTuning, key: usize) -> f64 {
        440.0 * ((key as f64 - 69.0) / 12.0).exp2() * f64::from(scale.ratios()[key])
    }

    const DEFAULT_KBM: &str = "! default\n0\n0\n127\n60\n69\n440.000000\n12\n";

    /// Seven notes on the white keys: C D E F G A B, with the black keys left out.
    const WHITE_KEYS_KBM: &str =
        "! white keys\n12\n0\n127\n60\n69\n440.0\n7\n0\nx\n1\nx\n2\n3\nx\n4\nx\n5\nx\n6\n";

    #[test]
    fn the_default_mapping_with_equal_steps_leaves_every_key_as_it_is() {
        let mut text = String::from("12 tone equal temperament\n 12\n");
        for i in 1..=12 {
            text.push_str(&format!(" {}.0\n", i * 100));
        }
        let s = ScaleTuning::parse(&text)
            .unwrap()
            .with_keymap(DEFAULT_KBM)
            .unwrap();
        for r in s.ratios() {
            assert!((cents(*r)).abs() < 1.0e-3, "{r}");
        }
        assert_eq!(s.keymap.as_ref().map(|k| (k.first, k.last)), Some((0, 127)));
    }

    #[test]
    fn a_mapping_pins_its_reference_key_to_its_frequency() {
        // The just scale, one degree to a key, with A4 (key 69) the reference at 440 Hz: A4 is
        // degree 9, so middle C is where that scale puts it below A4, not the equal C.
        let scale = ScaleTuning::parse(JUST_MAJOR).unwrap();
        let s = scale.with_keymap(DEFAULT_KBM).unwrap();
        assert!((hz(&s, 69) - 440.0).abs() < 1.0e-3);
        let degree9 = 1200.0 * (5.0f64 / 4.0).log2() + 1200.0;
        assert!((hz(&s, 60) - 440.0 * (-degree9 / 1200.0).exp2()).abs() < 1.0e-3);
        // Another reference pitch: key 60 at 256 Hz.
        let at_256 = scale.with_keymap("0\n0\n127\n60\n60\n256.0\n7\n").unwrap();
        assert!((hz(&at_256, 60) - 256.0).abs() < 1.0e-3);
        assert!(
            (hz(&at_256, 64) - 256.0 * 1.5).abs() < 1.0e-3,
            "{}",
            hz(&at_256, 64)
        );
    }

    #[test]
    fn a_pattern_puts_the_notes_on_the_keys_it_names_and_leaves_the_rest() {
        let scale = ScaleTuning::parse(JUST_MAJOR).unwrap();
        let s = scale.with_keymap(WHITE_KEYS_KBM).unwrap();
        // A4 is the sixth note (degree 5, 5/3) and sounds at 440 Hz.
        assert!((hz(&s, 69) - 440.0).abs() < 1.0e-3);
        let c4 = 440.0 / (5.0 / 3.0);
        assert!((hz(&s, 60) - c4).abs() < 1.0e-3);
        assert!((hz(&s, 62) - c4 * 9.0 / 8.0).abs() < 1.0e-3);
        assert!((hz(&s, 67) - c4 * 1.5).abs() < 1.0e-3);
        // The pattern repeats each octave, and below the middle key too.
        assert!((hz(&s, 72) - c4 * 2.0).abs() < 1.0e-3);
        assert!((hz(&s, 59) - c4 * 15.0 / 8.0 / 2.0).abs() < 1.0e-3);
        // A black key is left out: it keeps its equal pitch.
        assert_eq!(s.ratios()[61], 1.0);
        assert_eq!(s.ratios()[70], 1.0);
    }

    #[test]
    fn keys_outside_the_range_keep_their_equal_pitch_and_the_scale_can_be_taken_off() {
        let scale = ScaleTuning::parse(JUST_MAJOR).unwrap();
        let s = scale
            .with_keymap("0\n48\n72\n60\n60\n261.6256\n7\n")
            .unwrap();
        assert_eq!((s.ratios()[47], s.ratios()[73]), (1.0, 1.0));
        assert!((s.ratios()[64] - 1.0).abs() > 0.01);
        let back = s.without_keymap();
        assert_eq!(back, scale);
    }

    #[test]
    fn a_mapping_that_is_not_one_is_refused_with_a_reason() {
        let scale = ScaleTuning::parse(JUST_MAJOR).unwrap();
        for (text, wants) in [
            ("", "is missing"),
            ("0\n0\n127\n60\n69\n", "reference frequency is missing"),
            ("x\n0\n127\n60\n69\n440.0\n12\n", "not a number"),
            ("0\n0\n127\n60\n69\nloud\n12\n", "not a frequency"),
            ("0\n0\n127\n60\n69\n0.0\n12\n", "not a frequency"),
            ("0\n200\n127\n60\n69\n440.0\n12\n", "not a key"),
            ("0\n90\n20\n60\n69\n440.0\n12\n", "above the last"),
            ("5000\n0\n127\n60\n69\n440.0\n12\n", "at most"),
            ("2\n0\n127\n60\n69\n440.0\n12\n0\n", "announced"),
            ("2\n0\n127\n60\n69\n440.0\n0\n0\n1\n", "formal octave"),
            ("2\n0\n127\n60\n60\n440.0\n12\nx\n1\n", "left out"),
        ] {
            let e = scale.with_keymap(text).unwrap_err();
            assert!(e.contains(wants), "{text:?}: {e}");
        }
    }

    #[test]
    fn remarks_and_the_letter_x_in_either_case_are_read() {
        let scale = ScaleTuning::parse(JUST_MAJOR).unwrap();
        let text =
            "! a comment\n2 size\n0 first\n127 last\n60 middle\n60 ref\n261.0 hz\n2 octave\n0\nX\n";
        let s = scale.with_keymap(text).unwrap();
        assert_eq!(s.ratios()[61], 1.0);
        assert!((hz(&s, 60) - 261.0).abs() < 1.0e-3);
    }

    #[test]
    fn what_is_not_a_scale_is_refused_with_a_reason() {
        for (text, wants) in [
            ("", "empty"),
            ("only a description\n", "number of notes"),
            ("d\n0\n", "no notes"),
            ("d\n2\n100.0\n", "announced"),
            ("d\n1\nfoo\n", "not a note"),
            ("d\n1\n0/1\n", "not a note"),
            ("d\n1\n-100.0\n", "not above"),
            ("d\n99999\n", "more than"),
            ("d\n1\ninf.\n", "not a note"),
        ] {
            let e = ScaleTuning::parse(text).unwrap_err();
            assert!(e.contains(wants), "{text:?}: {e}");
        }
    }

    #[test]
    fn an_empty_description_is_a_description_and_remarks_after_a_note_are_ignored() {
        let s = ScaleTuning::parse("!comment\n\n2\n 700.0 fifth\n 1200.0 octave\n").unwrap();
        assert_eq!((s.description.as_str(), s.steps), ("", 2));
    }

    #[test]
    fn a_scale_of_tiny_steps_cannot_send_a_key_out_of_hearing() {
        let s = ScaleTuning::parse("tiny\n1\n1.0\n").unwrap();
        for r in s.ratios() {
            assert!(cents(*r).abs() <= 4800.0 + 1.0e-3 && r.is_finite() && *r > 0.0);
        }
    }
}
