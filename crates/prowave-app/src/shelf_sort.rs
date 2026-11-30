//! What a drum sample is, told from its name: kick, snare, clap, closed hat, open hat, rim, toms,
//! percussion, shaker, crash, ride, 808 bass, effect or loop. And where the samples of a kit go
//! on the Drum Machine's sixteen pads when a whole kit is put on it ([`assign_pads`]).
//!
//! The file name is read first, then the folders it is in (the innermost first). A name is cut
//! into words at every character that is not a letter or a digit, between letters and digits,
//! and at a capital after a small letter ("ClosedHiHat01" is closed, hi, hat, 01), so the short
//! codes of drum machines (BD, SD, HH, CP, LT) are found as whole words only.

/// The kinds of drum sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SoundKind {
    Kick,
    Snare,
    Clap,
    ClosedHat,
    OpenHat,
    Rim,
    TomLow,
    TomMid,
    TomHigh,
    Perc,
    Shaker,
    Crash,
    Ride,
    Bass808,
    Fx,
    /// A loop or a break: browsed, never put on a channel by a kit load.
    Loop,
    Other,
    /// A SoundFont file (`.sf2`): listed with a kit's samples, never put on a pad.
    SoundFont,
}

impl SoundKind {
    pub const ALL: [SoundKind; 18] = [
        SoundKind::Kick,
        SoundKind::Snare,
        SoundKind::Clap,
        SoundKind::ClosedHat,
        SoundKind::OpenHat,
        SoundKind::Rim,
        SoundKind::TomLow,
        SoundKind::TomMid,
        SoundKind::TomHigh,
        SoundKind::Perc,
        SoundKind::Shaker,
        SoundKind::Crash,
        SoundKind::Ride,
        SoundKind::Bass808,
        SoundKind::Fx,
        SoundKind::Loop,
        SoundKind::Other,
        SoundKind::SoundFont,
    ];

    /// The short name printed on tags and filter keys.
    pub fn tag(self) -> &'static str {
        match self {
            SoundKind::Kick => "KICK",
            SoundKind::Snare => "SNARE",
            SoundKind::Clap => "CLAP",
            SoundKind::ClosedHat => "HAT",
            SoundKind::OpenHat => "OPEN HAT",
            SoundKind::Rim => "RIM",
            SoundKind::TomLow => "TOM L",
            SoundKind::TomMid => "TOM M",
            SoundKind::TomHigh => "TOM H",
            SoundKind::Perc => "PERC",
            SoundKind::Shaker => "SHAKER",
            SoundKind::Crash => "CRASH",
            SoundKind::Ride => "RIDE",
            SoundKind::Bass808 => "808",
            SoundKind::Fx => "FX",
            SoundKind::Loop => "LOOP",
            SoundKind::Other => "OTHER",
            SoundKind::SoundFont => "SF2",
        }
    }
}

/// The words of a name, in small letters.
pub fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev: Option<char> = None;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev = None;
            continue;
        }
        let cut = prev.is_some_and(|p| {
            (p.is_ascii_digit() != c.is_ascii_digit()) || (p.is_lowercase() && c.is_uppercase())
        });
        if cut && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        cur.extend(c.to_lowercase());
        prev = Some(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn any(w: &[String], list: &[&str]) -> bool {
    w.iter().any(|t| list.contains(&t.as_str()))
}

/// A word that holds one of `list` (for the long words: "kicks", "subkick", "snaredrum").
fn holds(w: &[String], list: &[&str]) -> bool {
    w.iter().any(|t| list.iter().any(|k| t.contains(k)))
}

/// Two words side by side ("bass drum", "hi hat", "side stick").
fn pair(w: &[String], a: &[&str], b: &[&str]) -> bool {
    w.windows(2)
        .any(|p| a.contains(&p[0].as_str()) && b.contains(&p[1].as_str()))
}

fn is_loop(w: &[String]) -> bool {
    any(
        w,
        &[
            "loop", "loops", "bpm", "break", "breaks", "groove", "grooves", "fill", "fills",
        ],
    ) || w
        .iter()
        .any(|t| t.ends_with("loop") || t.ends_with("loops"))
}

/// The class a list of words names, without the loop test.
fn kind_of(w: &[String]) -> Option<SoundKind> {
    use SoundKind::*;
    // Hats first: "open" and "closed" belong to them.
    let hat = any(
        w,
        &[
            "hat", "hats", "hh", "hhat", "chh", "ohh", "hhc", "hho", "cht", "oht",
        ],
    ) || holds(
        w,
        &[
            "hihat", "hi-hat", "highhat", "hithat", "clhat", "ophat", "opnhat", "chhat", "clhh",
            "ophh",
        ],
    ) || pair(w, &["hi", "high"], &["hat", "hats"])
        || w.iter().any(|t| {
            (t.ends_with("hat") || t.ends_with("hats"))
                && ["open", "closed", "close", "cl", "op", "o", "c", "pedal"]
                    .iter()
                    .any(|p| t.starts_with(p) && t.len() <= p.len() + 4)
        });
    let hat_code = any(w, &["ch", "oh"]) && !holds(w, &["tom", "conga", "bongo"]);
    if hat || hat_code {
        let open = any(w, &["open", "opn", "op", "ohh", "oh", "hho", "o", "oht"])
            || w.iter().any(|t| {
                t.starts_with("open")
                    || t.ends_with("ophat")
                    || t.ends_with("opnhat")
                    || t.ends_with("ophh")
                    || t == "ohat"
            });
        let closed = any(
            w,
            &[
                "closed", "close", "cl", "chh", "ch", "hhc", "pedal", "foot", "c",
            ],
        );
        return Some(if open && !closed { OpenHat } else { ClosedHat });
    }
    if holds(w, &["clap", "snap"]) || any(w, &["clp", "cp"]) {
        return Some(Clap);
    }
    if holds(w, &["rimshot", "sidestick", "xstick"])
        || any(w, &["rim", "rims", "rs", "stick", "sticks"])
        || pair(w, &["side", "cross", "x"], &["stick"])
    {
        return Some(Rim);
    }
    if holds(w, &["snare"]) || any(w, &["snr", "sn", "sd", "snar", "snares", "sdrum"]) {
        return Some(Snare);
    }
    if holds(w, &["kick", "bassdrum", "bdrum", "kik"])
        || any(
            w,
            &["kik", "kck", "bd", "kd", "kicks", "bds", "kdrum", "kikz"],
        )
        || pair(w, &["bass", "base"], &["drum", "drums"])
    {
        return Some(Kick);
    }
    // "hitom", "lotom", "midtom": a tom run together with where it sits.
    let joined_tom = w.iter().find_map(|t| {
        [
            "hitom", "htom", "lotom", "ltom", "midtom", "mtom", "flrtom", "ftom",
        ]
        .iter()
        .find(|j| t.ends_with(*j) || t.ends_with(&format!("{j}s")))
        .map(|j| j.chars().next().unwrap_or('m'))
    });
    if let Some(c) = joined_tom {
        return Some(match c {
            'h' => TomHigh,
            'l' | 'f' => TomLow,
            _ => TomMid,
        });
    }
    let tom_word = w
        .iter()
        .find(|t| t.starts_with("tom") && t.len() <= 6 && *t != "tomb");
    if tom_word.is_some() || any(w, &["lt", "mt", "ht", "ft"]) || holds(w, &["floortom"]) {
        let rest = tom_word.map(|t| &t[3..]).unwrap_or("");
        let low = any(w, &["low", "lo", "floor", "lt", "ft", "l"])
            || rest.starts_with('l')
            || rest.starts_with('f');
        let high = any(w, &["hi", "high", "ht", "h", "rack"]) || rest.starts_with('h');
        return Some(if low {
            TomLow
        } else if high {
            TomHigh
        } else {
            TomMid
        });
    }
    if any(w, &["ride", "rides", "rd"]) {
        return Some(Ride);
    }
    if holds(w, &["crash", "cymbal", "cymbl", "splash", "china"])
        || any(w, &["cym", "cymb", "cy", "cr"])
    {
        return Some(Crash);
    }
    if holds(w, &["shaker", "maraca", "tambourine", "cabasa"]) || any(w, &["shk", "tamb", "ma"]) {
        return Some(Shaker);
    }
    if holds(
        w,
        &[
            "perc",
            "conga",
            "bongo",
            "cowbell",
            "clave",
            "block",
            "triangle",
            "guiro",
            "timbale",
            "agogo",
            "tabla",
            "djembe",
            "cajon",
            "udu",
            "cuica",
            "whistle",
            "vibraslap",
        ],
    ) || any(
        w,
        &[
            "cb", "cl", "lc", "mc", "hc", "snap", "snaps", "click", "knock", "bell", "bells",
            "wood",
        ],
    ) {
        return Some(Perc);
    }
    if any(w, &["subbass"])
        || pair(w, &["808"], &["s"])
        || (any(w, &["808"]) && any(w, &["bass", "sub", "glide"]))
        || pair(w, &["sub"], &["bass"])
    {
        return Some(Bass808);
    }
    if any(
        w,
        &[
            "fx", "sfx", "noise", "riser", "risers", "sweep", "sweeps", "impact", "impacts", "vox",
            "vocal", "vocals", "chant", "chants", "adlib", "adlibs", "tag", "tags", "zap", "laser",
            "scratch", "reverse", "rev", "stab", "hit", "hits",
        ],
    ) {
        return Some(Fx);
    }
    None
}

/// The two-letter codes of drum machines (BD, SD, CR, MT…). They are also what machines are
/// called (CR-78, MT-32, RD-8), so they count less than whole words: see [`classify`].
const CODES: [&str; 24] = [
    "hh", "ch", "oh", "cp", "rs", "sn", "sd", "bd", "kd", "lt", "mt", "ht", "ft", "rd", "cy", "cr",
    "ma", "cb", "cl", "lc", "mc", "hc", "op", "pc",
];

/// "snares on" and "snares off" say how a drum was recorded, not what it is.
fn without_snares_on_off(w: &mut Vec<String>) {
    let mut i = 0;
    while i + 1 < w.len() {
        if (w[i] == "snares" || w[i] == "snare") && (w[i + 1] == "on" || w[i + 1] == "off") {
            w.drain(i..i + 2);
        } else {
            i += 1;
        }
    }
}

/// The class of a sample from its path inside the kit ("Hits/Bass Drum [BD]/E808_BD-09.wav").
/// A loop is a loop wherever the path says so; otherwise the file name wins and the folders
/// (the innermost first) are a hint. A file named for nothing but the number 808 is an 808 bass.
///
/// A two-letter code counts in a folder's name only when the name is one or two words ("BD",
/// "808cy"), not in a longer one ("[KB6]_Roland_CR-78" is a machine, not a crash); and in a file
/// name it does not count when a folder's longer name has the same code before the same
/// number ("CR78 Metal.wav" in that folder).
pub fn sort_path(path: &str) -> SoundKind {
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let file = parts.pop().unwrap_or_default();
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let mut fw = words(stem);
    let mut folders: Vec<Vec<String>> = parts.iter().rev().map(|p| words(p)).collect();
    if is_loop(&fw) || folders.iter().any(|w| is_loop(w)) {
        return SoundKind::Loop;
    }
    without_snares_on_off(&mut fw);
    // The machines the folders name: (code, number).
    let mut machines: Vec<(String, String)> = Vec::new();
    for w in folders.iter_mut().filter(|w| w.len() > 2) {
        for p in w.windows(2) {
            if CODES.contains(&p[0].as_str()) && p[1].chars().all(|c| c.is_ascii_digit()) {
                machines.push((p[0].clone(), p[1].clone()));
            }
        }
        w.retain(|t| !CODES.contains(&t.as_str()));
    }
    let mut i = 0;
    while i + 1 < fw.len() {
        if machines.iter().any(|(c, n)| *c == fw[i] && *n == fw[i + 1]) {
            fw.drain(i..i + 2);
        } else {
            i += 1;
        }
    }
    if let Some(c) = kind_of(&fw) {
        return c;
    }
    if fw.first().is_some_and(|t| t == "808") {
        return SoundKind::Bass808;
    }
    // Stretched spellings: "haaatt", "snaaar", "kiiick".
    let squashed: Vec<String> = fw.iter().map(|t| squash(t)).collect();
    if let Some(c) = kind_of(&squashed) {
        return c;
    }
    // A letter before a number: "K01", "S 2", "H03" (kick, snare, hat).
    for p in fw.windows(2) {
        if p[1].chars().all(|c| c.is_ascii_digit()) {
            match p[0].as_str() {
                "k" => return SoundKind::Kick,
                "s" => return SoundKind::Snare,
                "h" => return SoundKind::ClosedHat,
                _ => {}
            }
        }
    }
    if let Some(c) = folders.iter().find_map(|w| kind_of(w)) {
        return c;
    }
    // An 808 named among other words ("BWB MINI RNB 808 (5)"), not a machine's name.
    let machine = |t: &str| matches!(t, "tr" | "e" | "td" | "rx" | "tb");
    if fw
        .iter()
        .enumerate()
        .any(|(i, t)| t == "808" && (i == 0 || !machine(&fw[i - 1])))
    {
        return SoundKind::Bass808;
    }
    SoundKind::Other
}

/// A word with every run of one letter made one ("haaatt" is "hat").
fn squash(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut last = None;
    for c in t.chars() {
        if Some(c) != last || c.is_ascii_digit() {
            out.push(c);
        }
        last = Some(c);
    }
    out
}

/// The kind each of the Drum Machine's sixteen pads (keys 36 to 51) is for: the General MIDI
/// layout, so a kit's second snare, second closed hat and the extra toms have pads of their own.
pub const PAD_KINDS: [SoundKind; PADS] = [
    SoundKind::Kick,
    SoundKind::Rim,
    SoundKind::Snare,
    SoundKind::Clap,
    SoundKind::Snare,
    SoundKind::TomLow,
    SoundKind::ClosedHat,
    SoundKind::TomLow,
    SoundKind::ClosedHat,
    SoundKind::TomMid,
    SoundKind::OpenHat,
    SoundKind::TomMid,
    SoundKind::TomHigh,
    SoundKind::Crash,
    SoundKind::TomHigh,
    SoundKind::Ride,
];

/// How many pads there are.
pub const PADS: usize = 16;

/// What a pad takes when the kit has nothing of its own kind (the first time its kind comes
/// round: a second pad of a kind goes without rather than repeat a sample).
pub fn stand_ins(kind: SoundKind) -> &'static [SoundKind] {
    use SoundKind::*;
    match kind {
        Clap => &[Snare, Rim],
        OpenHat => &[ClosedHat],
        Rim => &[Perc],
        TomLow => &[TomMid, TomHigh],
        TomMid => &[TomLow, TomHigh],
        TomHigh => &[TomMid, TomLow],
        Crash => &[Ride],
        Ride => &[Crash],
        _ => &[],
    }
}

/// The order the left-over samples fill the pads still empty.
const FILL_ORDER: [SoundKind; 6] = [
    SoundKind::Perc,
    SoundKind::Shaker,
    SoundKind::Bass808,
    SoundKind::Fx,
    SoundKind::Other,
    SoundKind::Perc,
];

/// Where the samples of a kit go: for each of the sixteen pads, the index of its sample in
/// `kinds` (the kit's samples in order), or `None` to leave the pad as it is.
///
/// Each pad of [`PAD_KINDS`] takes the first unused sample of its kind. A pad that finds none
/// and is the first of its kind takes a stand-in (a snare for a missing clap, a closed hat for a
/// missing open hat, and so on); the samples left over (percussion, shakers, 808s, effects and
/// the rest) then fill the pads still empty, one of each in turn. Loops and SoundFont files are
/// never placed. No sample is placed twice.
pub fn assign_pads(kinds: &[SoundKind]) -> [Option<usize>; PADS] {
    let mut out: [Option<usize>; PADS] = [None; PADS];
    let mut used = vec![false; kinds.len()];
    let take = |k: SoundKind, used: &mut Vec<bool>| -> Option<usize> {
        let i = (0..kinds.len()).find(|&i| !used[i] && kinds[i] == k)?;
        used[i] = true;
        Some(i)
    };
    for (pad, kind) in PAD_KINDS.iter().enumerate() {
        out[pad] = take(*kind, &mut used);
    }
    for (pad, kind) in PAD_KINDS.iter().enumerate() {
        let first_of_its_kind = PAD_KINDS.iter().position(|k| k == kind) == Some(pad);
        if out[pad].is_none() && first_of_its_kind {
            out[pad] = stand_ins(*kind).iter().find_map(|s| take(*s, &mut used));
        }
    }
    let mut empty: Vec<usize> = (0..PADS).filter(|p| out[*p].is_none()).collect();
    empty.reverse();
    'fill: loop {
        let mut placed = false;
        for kind in FILL_ORDER {
            let Some(pad) = empty.last().copied() else {
                break 'fill;
            };
            if let Some(i) = take(kind, &mut used) {
                out[pad] = Some(i);
                empty.pop();
                placed = true;
            }
        }
        if !placed {
            break;
        }
    }
    out
}

/// Compares names as people sort them: runs of digits by their value ("Kick 2" before
/// "Kick 10"), letters without regard to case.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let strip = |s: &[u8]| {
                let z = s.iter().take_while(|c| **c == b'0').count();
                s[z.min(s.len().saturating_sub(1))..].to_vec()
            };
            let (x, y) = (strip(&a[si..i]), strip(&b[sj..j]));
            let o = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
            if o != Ordering::Equal {
                return o;
            }
        } else {
            let o = a[i].to_ascii_lowercase().cmp(&b[j].to_ascii_lowercase());
            if o != Ordering::Equal {
                return o;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j)).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::SoundKind::*;
    use super::*;

    #[test]
    fn names_are_cut_into_words() {
        assert_eq!(
            words("ClosedHiHat01-01"),
            ["closed", "hi", "hat", "01", "01"]
        );
        assert_eq!(words("808_HH__CL"), ["808", "hh", "cl"]);
        assert_eq!(words("E808_BD[long]-09"), ["e", "808", "bd", "long", "09"]);
        assert_eq!(words("KR55CYMB"), ["kr", "55", "cymb"]);
    }

    /// File names as sample libraries have them.
    #[test]
    fn real_file_names_get_their_class() {
        let cases: [(&str, SoundKind); 46] = [
            ("samples/Kick04.wav", Kick),
            ("samples/Snare09.wav", Snare),
            ("samples/ClosedHiHat01-01.wav", ClosedHat),
            ("samples/OpenHiHat02-01.wav", OpenHat),
            ("samples/Cymbal01-01.wav", Crash),
            ("[KB6]_Akai_MPC2000/808_HH__CL.wav", ClosedHat),
            ("Hits/Bass Drum [BD]/E808_BD[long]-09.wav", Kick),
            ("Hits/Claves [CL]/E808_CL-02.wav", Perc),
            ("Hits/Congas [HC-MC-LC]/E808_LC-06.wav", Perc),
            ("Hits/Cymbal [CY]/E808_CY-08.wav", Crash),
            ("Hits/Rimshot [RS]/E808_RS-05.wav", Rim),
            ("Hits/Tom Toms [LT-MT-HT]/E808_HT-11.wav", TomHigh),
            ("Hits/Tom Toms [LT-MT-HT]/E808_LT-01.wav", TomLow),
            ("Hits/Tom Toms [LT-MT-HT]/E808_MT-01.wav", TomMid),
            ("Loops/105bpm/E808_Loop_Hats_105-04.wav", Loop),
            ("Loops/132bpm/E808_Loop_SD_132-03.wav", Loop),
            ("110bpm/AM_Eighties08_110-01.wav", Loop),
            ("808/CB.WAV", Perc),
            ("808cy/CY1000.WAV", Crash),
            ("808lt/LT25.WAV", TomLow),
            ("808sd/SD5075.WAV", Snare),
            ("bd/BT7AADA.wav", Kick),
            ("dr55kit/DR55SNAR.WAV", Snare),
            ("kr55kit/KR55CYMB.WAV", Crash),
            ("linndrum/tomll.wav", TomLow),
            ("linndrum/tomh.wav", TomHigh),
            ("cw_blofeld_bd34.wav", Kick),
            ("cw_blofeld_perc14.wav", Perc),
            ("cw_blofeld_tom04.wav", TomMid),
            (
                "WAV-Samples/claps/Bluezone-Rhythm-Lab-Free-Techno-Claps-010.wav",
                Clap,
            ),
            ("WAV-Samples/percussions/Bluezone-Percussions-024.wav", Perc),
            ("drums-collection-1/01 1337 Kick.mp3", Kick),
            ("drums-collection-1/06 fake rim.mp3", Rim),
            ("drums-collection-1/09 swunk shaker.mp3", Shaker),
            ("drums-collection-1/11 jpeg tom.mp3", TomMid),
            ("Bass-Drum-1.wav", Kick),
            ("Boom-Kick.wav", Kick),
            ("Kicks/OZ_kick_hard.wav", Kick),
            ("808s/Spinz 808.wav", Bass808),
            ("808 Sub Bass C.wav", Bass808),
            ("808 03.wav", Bass808),
            ("Snares/808 Snare.wav", Snare),
            ("Hi Hats/Open/OH_tight 02.wav", OpenHat),
            ("Rides/Ride Bell 1.wav", Ride),
            ("FX/Riser 01.wav", Fx),
            ("WAV/Snap Break 165.wav", Loop),
        ];
        for (path, want) in cases {
            assert_eq!(sort_path(path), want, "{path}");
        }
        // What machines are called is not what a sample is.
        for (path, want) in [
            ("[KB6]_Roland_CR-78/[KB6]_Roland_CR-78/Guiro.wav", Perc),
            ("[KB6]_Roland_CR-78/[KB6]_Roland_CR-78/Metal.wav", Other),
            ("[KB6]_Roland_CR-78/CR78 Metal.wav", Other),
            ("[KB6]_Roland_CR-78/CR78 CY.wav", Crash),
            ("[KB6]_Casio_MT-40/Beat 1.wav", Other),
            ("Roland MT-32 Kit/MT32_Kick.wav", Kick),
            ("JazzFunkKit/bop kick - snares off - 6.flac", Kick),
            ("JazzFunkKit/rimshot - snares on - 9.flac", Rim),
            ("JazzFunkKit/snare - snares on - 2.flac", Snare),
        ] {
            assert_eq!(sort_path(path), want, "{path}");
        }
        // More names from real kits.
        for (path, want) in [
            ("[KB6]_Casio_SK1/skclhat.wav", ClosedHat),
            ("[KB6]_Casio_SK1/skophat.wav", OpenHat),
            ("[KB6]_Casio_SK1/skhitom.wav", TomHigh),
            ("[KB6]_Casio_SK1/sklotom.wav", TomLow),
            ("did it again/did it again haaatt.wav", ClosedHat),
            ("did it again/did it again ooohat.wav", OpenHat),
            ("did it again/did it again snaaar.wav", Snare),
            ("Dust-and-Grain/WAV/DG-K01-crate-weight.wav", Kick),
            ("Dust-and-Grain/WAV/DG-S02-dry.wav", Snare),
            ("Dust-and-Grain/WAV/DG-H01-needle.wav", ClosedHat),
            ("Kick/KDrum-03.wav", Kick),
            ("Lucky You Drumkit/BWB MINI RNB 808  (5).wav", Bass808),
            ("Snaps/Snap 3.wav", Clap),
            ("Snare fills/Demo Drum Fills.wav", Loop),
            ("Percussion/Cajon Slap.wav", Perc),
            ("Vox/Producer Tag 2.wav", Fx),
            ("[KB6]_Roland_TR-808/TR 808 1.wav", Other),
            ("BURNT SKIES/HITHAT CEREAL.wav", ClosedHat),
            ("Boss DR-110/DR110CHT.WAV", ClosedHat),
            ("Boss DR-110/DR110OHT.WAV", OpenHat),
            ("Korg_KPR77/KPRCLHH.WAV", ClosedHat),
            ("Korg_KPR77/KPROPHH.WAV", OpenHat),
            ("Korg_KPR77/KPRCYMBL.WAV", Crash),
            ("Broccoli Drum Kit/KWKIK093_2.wav", Kick),
        ] {
            assert_eq!(sort_path(path), want, "{path}");
        }
        assert_eq!(sort_path("armora/000_beep.wav"), Other);
        assert_eq!(
            sort_path("that/what.wav"),
            Other,
            "hat inside a word is not a hat"
        );
    }

    #[test]
    fn a_full_kit_lands_on_the_general_midi_pads() {
        // Two of everything, in an order that is not the pads'.
        let kit = [
            Ride, Crash, Fx, Bass808, Shaker, Perc, TomHigh, TomMid, TomLow, Rim, OpenHat,
            ClosedHat, Clap, Snare, Kick, Kick, Snare, Loop, Other, ClosedHat, TomLow, TomMid,
            TomHigh,
        ];
        let p = assign_pads(&kit);
        for (pad, kind) in PAD_KINDS.iter().enumerate() {
            assert_eq!(kit[p[pad].unwrap()], *kind, "pad {}", pad + 1);
        }
        assert!(p.iter().flatten().all(|i| kit[*i] != Loop), "no loops");
        let mut seen: Vec<usize> = p.iter().flatten().copied().collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), PADS, "no sample twice");
    }

    #[test]
    fn missing_kinds_get_stand_ins_then_the_rest() {
        // No clap, no open hat: the second snare and the second hat stand in for them.
        let kit = [Kick, Snare, Snare, ClosedHat, ClosedHat, Perc];
        let p = assign_pads(&kit);
        assert_eq!(p[0], Some(0), "kick");
        assert_eq!(p[2], Some(1), "snare");
        assert_eq!(p[4], Some(2), "the second snare has its own pad");
        // The clap pad took a stand-in: a sample that is not twice on the pads.
        let placed: Vec<usize> = p.iter().flatten().copied().collect();
        let mut sorted = placed.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(placed.len(), sorted.len());
        assert!(
            placed.contains(&5),
            "the percussion fills a pad that is left"
        );
        // Many kicks and one snare: the snare still gets its pad; one kick, not thirty.
        let mut kit = vec![Kick; 30];
        kit.push(Snare);
        let p = assign_pads(&kit);
        assert_eq!(p[0], Some(0));
        assert_eq!(p[2], Some(30));
        assert_eq!(
            p.iter().flatten().count(),
            2,
            "kicks do not fill the other pads"
        );
        // Only loops: nothing to place.
        assert!(assign_pads(&[Loop, Loop]).iter().all(Option::is_none));
        assert!(assign_pads(&[]).iter().all(Option::is_none));
    }

    #[test]
    fn names_sort_by_their_numbers() {
        let mut v = vec!["Kick 10", "kick 2", "Kick 1", "Snare 1"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["Kick 1", "kick 2", "Kick 10", "Snare 1"]);
        assert_eq!(natural_cmp("a007", "a7"), std::cmp::Ordering::Less);
    }
}
