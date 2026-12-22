//! The small window of the commands that ask for a name or a number: rename a marker or the
//! selected regions, Go to Marker Number, find a track and change the time signature.
use crate::i18n::tr;
use crate::model::Project;
use crate::prompts::Reply;
use crate::UiState;

/// What the typed text is for.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum What {
    Marker(usize),
    Regions(Vec<(usize, usize)>),
    MarkerNumber,
    FindTrack,
    /// The time signature from the 1-based bar.
    Signature(u32),
    /// The version of this track on show.
    Alternative(usize),
    /// A row of the pattern on show.
    PatternRow(usize),
    /// Saving the pattern on show to the library; `true` as a template without its steps.
    SavePattern(bool),
    /// Go to Page in the Score.
    ScorePage,
    /// Text written over the Score.
    ScoreText,
    /// How many dB Change Gain adds to the selection.
    AudioGain,
    /// The name of the selected file in Project Audio.
    AudioFileName,
}

/// The window while it is open.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Naming {
    pub what: What,
    pub text: String,
}

pub(super) fn ask(s: &mut UiState, what: What, text: impl Into<String>) {
    s.key_commands.memory.naming = Some(Naming {
        what,
        text: text.into(),
    });
}

/// Does what the window was opened for with the text typed.
pub(crate) fn apply(p: &mut Project, s: &mut UiState, naming: &Naming) {
    let text: String = naming.text.trim().chars().take(100).collect();
    // An empty row name shows the drum's or note's name again.
    if text.is_empty() && !matches!(naming.what, What::PatternRow(_)) {
        return;
    }
    match &naming.what {
        What::Marker(i) => {
            if let Some(marker) = p.markers.get_mut(*i) {
                marker.name = text;
            }
        }
        What::Regions(list) => {
            for &(t, r) in list {
                if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                    region.name.clone_from(&text);
                }
            }
            p.song_rev += 1;
        }
        What::MarkerNumber => {
            let number = text.parse::<usize>().ok().filter(|&n| n > 0);
            if let Some(marker) = number.and_then(|n| p.markers.get(n - 1)) {
                p.position_beats = marker.beat;
            } else {
                s.status = Some(tr("There is no marker with that number").into());
            }
        }
        What::FindTrack => find_track(p, s, &text),
        What::Signature(bar) => match signature(&text) {
            Some(sig) => {
                p.set_signature_from(*bar, sig);
            }
            None => s.status = Some(tr("Type a time signature such as 3/4").into()),
        },
        What::Alternative(i) => {
            if let Some(t) = p.tracks.get_mut(*i) {
                t.extra.alternative_name = text;
            }
        }
        What::PatternRow(row) => {
            let row = *row;
            super::steps::edit(p, s, |pat, _| {
                if let Some(r) = pat.rows.get_mut(row) {
                    r.opts.name = text;
                }
            });
        }
        What::SavePattern(template) => save_pattern(p, s, &text, *template),
        What::ScorePage => match text.parse::<usize>() {
            Ok(n) => super::score_notation::goto_page(p, s, n),
            Err(_) => s.status = Some(tr("Type a page number").into()),
        },
        What::ScoreText => super::score_notation::insert_text(p, s, text),
        What::AudioFileName => crate::project_audio::ops::rename(p, s, &text),
        What::AudioGain => match text.parse::<f32>() {
            Ok(db) => super::audio_file::change_gain(p, s, db),
            Err(_) => s.status = Some(tr("Type a number of dB").into()),
        },
    }
}

fn save_pattern(p: &Project, s: &mut UiState, name: &str, template: bool) {
    let at = super::steps::region(p, s);
    let Some(mut pat) = at.and_then(|at| super::steps::pattern_of(p, at)) else {
        return;
    };
    if template {
        pat = pat.template();
    }
    if s.steps.library.add(name, pat).is_err() {
        s.status = Some(tr("Could not save the pattern library").into());
    }
}

/// Selects the next track after the selected one whose name contains `text`.
fn find_track(p: &mut Project, s: &mut UiState, text: &str) {
    let wanted = text.to_lowercase();
    let count = p.tracks.len();
    let found = (1..=count)
        .map(|i| (p.selected_track + i) % count)
        .find(|&t| p.tracks[t].name.to_lowercase().contains(&wanted));
    match found {
        Some(t) => p.selected_track = t,
        None => s.status = Some(tr("No track has that name").into()),
    }
}

fn signature(text: &str) -> Option<(u8, u8)> {
    let (num, den) = text.split_once('/')?;
    let num = num.trim().parse().ok().filter(|n| (1..=99).contains(n))?;
    let den = den
        .trim()
        .parse()
        .ok()
        .filter(|d| [2, 4, 8, 16].contains(d))?;
    Some((num, den))
}

/// Once per frame: draws the window while it is open.
pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(mut naming) = s.key_commands.memory.naming.take() else {
        return;
    };
    let (title, ok) = match naming.what {
        What::Marker(_) => (tr("Rename Marker"), tr("Rename")),
        What::Regions(_) => (tr("Rename Regions"), tr("Rename")),
        What::MarkerNumber => (tr("Go to Marker Number"), tr("OK")),
        What::FindTrack => (tr("Search and Select Track"), tr("OK")),
        What::Signature(_) => (tr("Time Signature"), tr("OK")),
        What::Alternative(_) => (tr("Rename Track Alternative"), tr("Rename")),
        What::PatternRow(_) => (tr("Rename Row"), tr("Rename")),
        What::SavePattern(false) => (tr("Save Pattern"), tr("Save")),
        What::SavePattern(true) => (tr("Save Pattern Template"), tr("Save")),
        What::ScorePage => (tr("Go to Page"), tr("OK")),
        What::ScoreText => (tr("Insert Score Text"), tr("OK")),
        What::AudioGain => (tr("Change Gain (dB)"), tr("OK")),
        What::AudioFileName => (tr("Rename"), tr("OK")),
    };
    match crate::prompts::name_window(ctx, "key-command", title, &mut naming.text, ok, None) {
        Some(Reply::Ok) => apply(p, s, &naming),
        Some(Reply::Cancel) => {}
        None => s.key_commands.memory.naming = Some(naming),
    }
}
