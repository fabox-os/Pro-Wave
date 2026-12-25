//! The checks of the interface languages (`prowave_document::i18n`) that need the whole
//! interface: every text it shows has a translation in every language.
use crate::i18n::{table, Lang};

/// Texts that are the same in every language and need no translation line.
const UNTRANSLATED: [&str; 5] = ["MIDI", "EQ", "Pro Wave", "Lantern", "MTC"];

/// The Rust string literal starting at `s` (just after its opening quote), unescaped.
fn literal(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                // A line continuation swallows the spaces that open the next line.
                '\n' => chars = chars.as_str().trim_start().chars(),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// The source files of the interface and of what it shows, tests apart.
fn sources() -> Vec<String> {
    let studio = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    let mut folders = vec![studio.join("src")];
    folders.extend(
        ["prowave-document", "prowave-app", "prowave-ui-kit"]
            .map(|c| studio.join("..").join(c).join("src")),
    );
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.ends_with("i18n.rs")
                && !path.ends_with("i18n_tests.rs")
                && !path.ends_with("tests.rs")
            {
                files.push(path);
            }
        }
    }
    files.sort();
    files
        .iter()
        .map(|f| {
            // Git checks the sources out with CRLF line ends on Windows.
            let text = std::fs::read_to_string(f).unwrap().replace("\r\n", "\n");
            let end = ["\n#[cfg(test)]\nmod tests", "\n#[cfg(test)]\npub mod tests"]
                .iter()
                .filter_map(|m| text.find(m))
                .min()
                .unwrap_or(text.len());
            text[..end].to_string()
        })
        .collect()
}

/// Whether some source writes `k` as a string literal. The GPUI views hand many texts to
/// their own helpers, which translate them.
fn written(code: &[String], k: &str) -> bool {
    let escaped = k
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    let quoted = format!("\"{escaped}\"");
    code.iter().any(|c| c.contains(&quoted))
}

/// Every English text the interface shows: `tr("…")` / `trf("…")` / `say("…")` /
/// `word("…")` in the code, plus the tables translated where they are drawn.
fn interface_texts() -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    let mut add = |k: &str| {
        if !UNTRANSLATED.contains(&k) && !keys.iter().any(|x| x == k) {
            keys.push(k.to_string());
        }
    };
    for code in sources() {
        // The kit translates column titles and placeholders where it draws them.
        let calls = [
            "tr(",
            "trf(",
            "say(",
            "word(",
            "placeholder(",
            "Column::new(",
        ];
        for call in calls {
            for (at, _) in code.match_indices(call) {
                let ident_before = code[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_');
                let rest = code[at + call.len()..].trim_start();
                if ident_before || !rest.starts_with('"') {
                    continue;
                }
                if let Some(k) = literal(&rest[1..]) {
                    add(&k);
                }
            }
        }
    }
    for (title, items) in crate::menus::MENUS {
        add(title);
        for it in items.iter().filter(|i| **i != "-") {
            add(it);
        }
    }
    for it in crate::menus::all_entries() {
        if Lang::from_native_name(it).is_none() {
            add(it);
        }
    }
    for t in crate::tracks_area::TrackTool::MENU {
        add(t.name());
    }
    for (_, t, _, _) in crate::inspector::number::SAMPLER_ROWS {
        add(t);
    }
    for (_, t, _, _) in crate::inspector::number::PIANO_ROWS {
        add(t);
    }
    for t in crate::tooltips::all_texts() {
        add(t);
    }
    for kind in prowave_engine::drum_machine::PadKind::ALL {
        add(kind.name());
    }
    {
        use prowave_engine::drumkit::{model_names, KitPreset, Piece};
        use prowave_engine::sampler::{FilterMode, LfoShape, ModDest, ModSource};
        for v in FilterMode::ALL {
            add(v.name());
        }
        for v in LfoShape::ALL {
            add(v.name());
        }
        for v in ModSource::ALL {
            add(v.name());
        }
        for v in ModDest::ALL {
            add(v.name());
        }
        for piece in Piece::ALL {
            add(piece.name());
            model_names(piece).into_iter().for_each(&mut add);
        }
        KitPreset::ALL.into_iter().for_each(|k| add(k.name()));
        crate::instruments::quick::QuickMode::ALL
            .into_iter()
            .for_each(|m| add(m.name()));
        crate::instruments::zone_view::LOOP_NAMES
            .into_iter()
            .for_each(&mut add);
    }
    for (t, _) in crate::inspector::choices::QUANTIZE {
        add(t);
    }
    for (t, _) in crate::inspector::choices::FADE_CURVES {
        add(t);
    }
    for (t, _) in crate::note_edit::GRIDS {
        add(t);
    }
    for (t, _) in crate::note_edit::MODES {
        add(t);
    }
    crate::piano_lane::NAMED
        .into_iter()
        .filter_map(crate::piano_lane::controller_name)
        .for_each(&mut add);
    for c in crate::piano_color::NoteColor::ALL {
        add(c.label());
    }
    crate::piano_roll::TOOL_NAMES.into_iter().for_each(&mut add);
    {
        use crate::piano_roll::content::{Shown, TABS};
        TABS.into_iter().for_each(&mut add);
        let messages = [Shown::Empty, Shown::Folder(0, 0)];
        messages
            .iter()
            .filter_map(|s| s.message())
            .for_each(&mut add);
        use crate::piano_quantize::{Settings, Slide};
        let plain = Settings::default();
        let groove = Settings {
            groove: Some(0),
            ..plain
        };
        for v in [plain, groove] {
            Slide::shown(&v).iter().for_each(|s| add(s.label()));
        }
    }
    for t in crate::mixer::FILTERS {
        add(t);
    }
    for t in prowave_instruments::all_texts() {
        add(t)
    }
    for t in prowave_engine::tideswing::SHAPES {
        add(t);
    }
    for c in crate::keys::commands() {
        add(c.title);
        add(c.group);
    }
    for t in crate::live::all_texts() {
        add(t);
    }
    for c in crate::library::CATEGORIES {
        add(c.name);
    }
    for t in crate::start_screen::Template::ALL {
        add(t.name());
        add(t.about());
    }
    for (t, ..) in crate::note_select::EDIT_MENU {
        add(t);
    }
    for (t, ..) in crate::note_select::SELECT_MENU {
        add(t);
    }
    for mode in crate::control_bar::LcdMode::ALL {
        add(mode.name());
    }
    for part in crate::mixer::components::Part::ALL {
        add(part.name());
    }
    // The Compressor's face translates these parameter names as it draws them.
    for i in [
        prowave_fx::compressor::idx::AUTO_GAIN,
        prowave_fx::compressor::idx::DETECTOR,
        prowave_fx::compressor::idx::DISTORTION,
    ] {
        add(prowave_fx::compressor::PARAMS[i].name);
    }
    crate::plugin_picker::CATEGORIES
        .into_iter()
        .for_each(&mut add);
    keys
}

fn placeholders(s: &str) -> usize {
    s.matches("{}").count()
}

#[test]
fn every_language_translates_every_text() {
    let keys = interface_texts();
    assert!(keys.len() > 300, "found {} texts", keys.len());
    let code = sources();
    // A text one language has, every language needs.
    let mut needed: std::collections::BTreeSet<&str> = keys.iter().map(String::as_str).collect();
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        needed.extend(table(lang).unwrap().keys().copied());
    }
    let unused: std::collections::BTreeSet<&str> = needed
        .iter()
        .copied()
        .filter(|k| !keys.iter().any(|x| x == k) && !written(&code, k))
        .collect();
    let mut problems: Vec<String> = unused
        .iter()
        .map(|k| format!("not used any more: \"{k}\""))
        .collect();
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        let table = table(lang).unwrap();
        for k in &needed {
            match table.get(k) {
                None => problems.push(format!("{}: missing \"{k}\"", lang.code())),
                Some(v) if placeholders(v) != placeholders(k) => {
                    problems.push(format!("{}: placeholders differ in \"{k}\"", lang.code()))
                }
                Some(_) => {}
            }
        }
        // Every line is `text = translation`; a mistyped line would be silently dropped.
        let src = lang.source().unwrap();
        for l in src.lines() {
            if !l.trim().is_empty() && !l.starts_with('#') && !l.contains(" = ") {
                problems.push(format!("{}: malformed line \"{l}\"", lang.code()));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
