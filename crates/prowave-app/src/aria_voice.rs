//! Aria's voice: a phrase of notes and words sung by Cantor (`prowave-cantor`), the physical
//! model of a throat from the lungs to the lips. Nothing is recorded: a note's pitch and a
//! word's sounds become gestures of the vocal folds, tongue and lips, and the voice is rendered
//! from them, at [`RATE`], in the background thread that makes the region's sound.
//!
//! Words go through Cantor's own front ends: English through the CMU Pronouncing Dictionary
//! (without it, its letter-to-sound rules), Korean (Hangul), Russian (Cyrillic), pinyin with tone
//! numbers, and Chinese characters through the Mandarin readings that come with the engine.
//!
//! A region's words are written as one line of text. The words go to the notes in time order,
//! one each. A word the note count does not fit is sung over more notes by the marks `+` (the
//! word's next syllable) and `-` (the vowel held); a note without a word sings [`DEFAULT_LYRIC`].
use prowave_cantor::anatomy::human::{ArticKey, ArticPatch, BodyMix};
use prowave_cantor::phonetics::english::EnglishG2P;
use prowave_cantor::phonetics::mandarin::MandarinLexicon;
use prowave_cantor::phonetics::sing::{midi_to_hz, plan_song, SongOptions, SungNote};
use prowave_cantor::phonetics::syllables::lyrics_to_syllables_with;
use prowave_cantor::phonetics::Syllable;
use prowave_cantor::voice::human_voice::{oversample_for, HumanVoice, SourcePatch};
use std::sync::OnceLock;

/// The voice's output rate (it simulates at twice this inside).
pub const RATE: u32 = 48_000;
/// Sound kept after a phrase's planned end (the last consonant and the breath out).
const TAIL: f64 = 0.4;
/// A gap between notes no longer than this (seconds) is no gap: the notes are one utterance.
const JOIN: f64 = 1e-4;
/// The lung pressure (cmH2O) and vocal-fold tension a sung phrase starts from.
const PRESSURE: f64 = 9.0;
const TENSION: f64 = 0.55;
/// The most characters of words a region keeps (a saved file asking for more is cut).
pub const MAX_LYRIC_CHARS: usize = 20_000;
/// What a note sings when it has no word.
pub const DEFAULT_LYRIC: &str = "la";

/// How Aria sings, in the units shown (percent, cents, Hz).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AriaVoice {
    /// The body: 0..100 toward the female anatomy, and 0..100 toward the child's (the adult
    /// male's is what is left: at 0 and 0 the body is his).
    pub female: f32,
    pub child: f32,
    /// Vibrato on held vowels: depth in cents and rate in Hz.
    pub vibrato_depth: f32,
    pub vibrato_rate: f32,
    /// 0..100 each.
    pub breathiness: f32,
    pub brightness: f32,
    /// The singer's ring: a narrowing just above the vocal folds.
    pub ring: f32,
}

impl Default for AriaVoice {
    fn default() -> Self {
        Self {
            female: 0.0,
            child: 0.0,
            vibrato_depth: 25.0,
            vibrato_rate: 5.5,
            breathiness: 15.0,
            brightness: 25.0,
            ring: 0.0,
        }
    }
}

impl AriaVoice {
    /// The same voice with every setting put into its range (not a number: its default).
    pub fn clamped(&self) -> Self {
        let d = Self::default();
        let f =
            |x: f32, lo: f32, hi: f32, or: f32| if x.is_finite() { x.clamp(lo, hi) } else { or };
        Self {
            female: f(self.female, 0.0, 100.0, d.female),
            child: f(self.child, 0.0, 100.0, d.child),
            vibrato_depth: f(self.vibrato_depth, 0.0, 100.0, d.vibrato_depth),
            vibrato_rate: f(self.vibrato_rate, 3.0, 9.0, d.vibrato_rate),
            breathiness: f(self.breathiness, 0.0, 100.0, d.breathiness),
            brightness: f(self.brightness, 0.0, 100.0, d.brightness),
            ring: f(self.ring, 0.0, 100.0, d.ring),
        }
    }

    fn body(&self) -> BodyMix {
        BodyMix::new(
            f64::from(self.female) / 100.0,
            f64::from(self.child) / 100.0,
        )
    }
}

/// What a region of an Aria track keeps besides its notes: the words and the voice, and which
/// sound was made for them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AriaPart {
    pub lyrics: String,
    pub voice: AriaVoice,
    /// The [`fingerprint`] of the notes, words and voice the region's sound was made for (0:
    /// not made yet).
    pub rendered: u64,
}

/// A note as the voice gets it: seconds from the phrase's start.
#[derive(Clone, Debug, PartialEq)]
pub struct AriaNote {
    pub start: f64,
    pub dur: f64,
    pub pitch: u8,
    pub lyric: String,
}

/// The word of each of `count` notes taken from `lyrics`: its words in order, and
/// [`DEFAULT_LYRIC`] for the notes after the last.
pub fn words_for(lyrics: &str, count: usize) -> Vec<String> {
    let mut words = lyrics.split_whitespace();
    (0..count)
        .map(|_| words.next().unwrap_or(DEFAULT_LYRIC).to_string())
        .collect()
}

/// Names a phrase's sound: the notes (their time, length and pitch), the words and the voice.
/// Equal for the same song, so a sound once made is found again; different when anything that
/// changes it changes.
pub fn fingerprint(notes: &[AriaNote], voice: &AriaVoice) -> u64 {
    // FNV-1a over the numbers' bits; the version changes it when the voice itself changes.
    const VERSION: u64 = 1;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ VERSION;
    let mut put = |x: u64| {
        for b in x.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let v = voice.clamped();
    for x in [
        v.female,
        v.child,
        v.vibrato_depth,
        v.vibrato_rate,
        v.breathiness,
        v.brightness,
        v.ring,
    ] {
        put(u64::from(x.to_bits()));
    }
    put(notes.len() as u64);
    for n in notes {
        put(n.start.to_bits());
        put(n.dur.to_bits());
        put(u64::from(n.pitch));
        put(n.lyric.len() as u64);
        for b in n.lyric.bytes() {
            put(u64::from(b));
        }
    }
    // 0 means "not made yet".
    h.max(1)
}

/// Reads a gzipped text that comes with the engine (empty if it cannot be read).
fn gunzip(gz: &[u8]) -> String {
    use std::io::Read;
    let mut text = String::new();
    if flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut text)
        .is_err()
    {
        text.clear();
    }
    text
}

fn g2p() -> &'static EnglishG2P {
    static G2P: OnceLock<EnglishG2P> = OnceLock::new();
    G2P.get_or_init(|| {
        let mut g = EnglishG2P::new();
        g.load_dict(&gunzip(include_bytes!(
            "../../prowave-cantor/data/cmudict.txt.gz"
        )));
        g
    })
}

fn mandarin() -> &'static MandarinLexicon {
    static ZH: OnceLock<MandarinLexicon> = OnceLock::new();
    ZH.get_or_init(|| {
        let mut zh = MandarinLexicon::new();
        zh.load(&gunzip(include_bytes!(
            "../../prowave-cantor/data/mandarin.txt.gz"
        )));
        zh
    })
}

/// A word's syllables through every front end of the engine.
fn word_syllables(word: &str) -> Vec<Syllable> {
    lyrics_to_syllables_with(word, g2p(), mandarin())
}

/// A held vowel: the syllable before, sung on at a new pitch.
fn held(prev: &Syllable) -> Syllable {
    Syllable {
        text: "~".into(),
        onset: Vec::new(),
        coda: Vec::new(),
        melisma: Some(true),
        phrase_end: false,
        ..prev.clone()
    }
}

/// The syllable each note sings. A word goes on its note and the `+` notes after it: one
/// syllable a note when the counts agree; with more notes than syllables, the last syllable is
/// held over the rest; with fewer, the last note sings the next syllable and the word's end (its
/// last consonants). `-` holds the vowel before.
pub fn syllables(lyrics: &[&str]) -> Vec<Syllable> {
    let la = || word_syllables(DEFAULT_LYRIC).remove(0);
    let mut out: Vec<Syllable> = Vec::with_capacity(lyrics.len());
    let mut i = 0;
    while i < lyrics.len() {
        match lyrics[i] {
            "-" | "+" if out.is_empty() => {
                out.push(la());
                i += 1;
            }
            "-" => {
                let again = out.last().map_or_else(la, held);
                out.push(again);
                i += 1;
            }
            word => {
                // The word's notes: this one and the `+` notes after it, holds in between.
                let mut notes = vec![i];
                let mut j = i + 1;
                while j < lyrics.len() && matches!(lyrics[j], "+" | "-") {
                    if lyrics[j] == "+" {
                        notes.push(j);
                    }
                    j += 1;
                }
                let word = if word == "+" { DEFAULT_LYRIC } else { word };
                let mut syl = word_syllables(word);
                if syl.is_empty() {
                    syl.push(la());
                }
                let n = notes.len();
                if syl.len() > n {
                    // The last note: the next syllable, ending as the word does.
                    let coda = syl.last().map(|s| s.coda.clone()).unwrap_or_default();
                    let end = syl.last().map(|s| (s.word_end, s.phrase_end));
                    syl.truncate(n);
                    if let (Some(last), Some((word_end, phrase_end))) = (syl.last_mut(), end) {
                        last.coda = coda;
                        last.word_end = word_end;
                        last.phrase_end = phrase_end;
                    }
                }
                let mut k = 0;
                for (at, l) in lyrics.iter().enumerate().take(j).skip(i) {
                    if *l == "-" || (at != i && k >= syl.len()) {
                        let again = out.last().map_or_else(la, held);
                        out.push(again);
                    } else {
                        out.push(syl[k].clone());
                        k += 1;
                    }
                }
                i = j;
            }
        }
    }
    out
}

/// Sings a phrase: `notes` in seconds from sample 0 of the result, which is at [`RATE`]. Mono.
/// Takes a while (a second of song takes a fraction of a second): run it on a background thread.
pub fn sing(notes: &[AriaNote], voice: &AriaVoice) -> Vec<f32> {
    let Some(first) = notes.first() else {
        return Vec::new();
    };
    let v = voice.clamped();
    let body = v.body();
    let words: Vec<&str> = notes.iter().map(|n| n.lyric.as_str()).collect();
    let syl = syllables(&words);
    let fs = f64::from(RATE);
    let mut singer = HumanVoice::new(fs, body.body(), oversample_for(fs));
    singer.set_source(&SourcePatch {
        f0: Some(midi_to_hz(f64::from(first.pitch))),
        voiced: Some(true),
        pressure: Some(PRESSURE),
        tension: Some(TENSION),
        breathiness: Some(f64::from(v.breathiness) / 100.0),
        brightness: Some(f64::from(v.brightness) / 100.0),
        vibrato_rate: Some(f64::from(v.vibrato_rate)),
        ..Default::default()
    });
    singer.set_articulation(
        &ArticPatch::default().with(ArticKey::Epilarynx, f64::from(v.ring) / 100.0),
        None,
    );
    // Seconds as beats: the planner's beat is one second at 60 BPM.
    let options = |t0: f64| SongOptions {
        body,
        bpm: 60.0,
        t0,
        vibrato: f64::from(v.vibrato_depth),
    };
    let mut end: f64 = 0.0;
    let mut run: Vec<SungNote> = Vec::new();
    let mut run_start = first.start;
    for (k, n) in notes.iter().enumerate() {
        run.push(SungNote {
            midi: f64::from(n.pitch),
            beats: n.dur,
            syl: syl[k].clone(),
        });
        let next_joins = notes
            .get(k + 1)
            .is_some_and(|m| m.start - (n.start + n.dur) <= JOIN);
        if !next_joins {
            let plan = plan_song(&run, &options(run_start));
            singer.schedule(&plan.gestures);
            end = end.max(plan.end).max(n.start + n.dur);
            run.clear();
            if let Some(m) = notes.get(k + 1) {
                run_start = m.start;
            }
        }
    }
    let mut out = vec![0f32; ((end + TAIL) * fs).round() as usize];
    for block in out.chunks_mut(128) {
        singer.render(block);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f64, dur: f64, pitch: u8, lyric: &str) -> AriaNote {
        AriaNote {
            start,
            dur,
            pitch,
            lyric: lyric.into(),
        }
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
    }

    #[test]
    fn words_go_to_notes_in_order_and_the_rest_sing_la() {
        assert_eq!(words_for("hello  world", 3), ["hello", "world", "la"]);
        assert_eq!(words_for("", 2), ["la", "la"]);
        assert_eq!(words_for("one two three", 2), ["one", "two"]);
        assert!(words_for("x", 0).is_empty());
    }

    #[test]
    fn a_phrase_sounds_where_its_notes_are() {
        // A note at 0.5 s: nothing before it, voice after it.
        let out = sing(&[note(0.5, 0.6, 57, "ah")], &AriaVoice::default());
        assert!(out.iter().all(|s| s.is_finite()));
        let before = &out[..(0.4 * f64::from(RATE)) as usize];
        let during = &out[(0.7 * f64::from(RATE)) as usize..(1.0 * f64::from(RATE)) as usize];
        assert!(rms(before) < 1e-4, "before: {}", rms(before));
        assert!(rms(during) > 1e-3, "during: {}", rms(during));
        assert!(out.len() as f64 / f64::from(RATE) >= 1.1);
        assert!(sing(&[], &AriaVoice::default()).is_empty());
    }

    #[test]
    fn one_word_over_several_notes_and_a_held_vowel_are_sung() {
        let notes = [
            note(0.0, 0.4, 60, "twinkle"),
            note(0.4, 0.4, 60, "+"),
            note(0.8, 0.4, 67, "-"),
        ];
        let out = sing(&notes, &AriaVoice::default());
        assert!(out.iter().all(|s| s.is_finite()));
        assert!(
            rms(&out[(0.9 * f64::from(RATE)) as usize..(1.1 * f64::from(RATE)) as usize]) > 1e-3
        );
        // Three notes, three syllables, however the marks are placed.
        assert_eq!(syllables(&["twinkle", "+", "-"]).len(), 3);
        assert_eq!(syllables(&["-", "+"]).len(), 2);
    }

    #[test]
    fn the_fingerprint_follows_what_changes_the_sound_and_nothing_else() {
        let notes = [note(0.0, 0.5, 60, "la")];
        let v = AriaVoice::default();
        let a = fingerprint(&notes, &v);
        assert_ne!(a, 0);
        assert_eq!(a, fingerprint(&notes, &v));
        assert_ne!(a, fingerprint(&[note(0.0, 0.5, 61, "la")], &v));
        assert_ne!(a, fingerprint(&[note(0.0, 0.5, 60, "ah")], &v));
        assert_ne!(a, fingerprint(&notes, &AriaVoice { ring: 50.0, ..v }));
        // A setting out of range names the sound it is put into.
        assert_eq!(
            fingerprint(&notes, &AriaVoice { ring: 500.0, ..v }),
            fingerprint(&notes, &AriaVoice { ring: 100.0, ..v })
        );
    }

    #[test]
    fn settings_are_put_in_range() {
        let wild = AriaVoice {
            female: f32::NAN,
            child: 900.0,
            vibrato_depth: -3.0,
            vibrato_rate: 99.0,
            breathiness: f32::INFINITY,
            brightness: 50.0,
            ring: -1.0,
        }
        .clamped();
        assert_eq!(wild.female, 0.0);
        assert_eq!(wild.child, 100.0);
        assert_eq!(wild.vibrato_depth, 0.0);
        assert_eq!(wild.vibrato_rate, 9.0);
        assert_eq!(wild.breathiness, 15.0, "not finite: the default");
        assert_eq!(wild.ring, 0.0);
    }
}
