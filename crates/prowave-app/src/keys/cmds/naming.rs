//! The interface of [`prowave_studio::keys::cmds::naming`].
pub(crate) use prowave_studio::keys::cmds::naming::*;

use crate::i18n::tr;
use crate::model::Project;
use crate::prompts::Reply;
use crate::UiState;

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
