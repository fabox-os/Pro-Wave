//! Live Loops in the project file.
use super::{Cells, LiveCell, Mode, Quantize, Settings, MAX_SCENES};
use crate::model::Region;
use prowave_project::{LiveCellDoc, LiveDoc, MediaFile, RegionDoc};
use std::collections::HashMap;
use std::path::PathBuf;

const MAX_BEATS: f64 = 4096.0;

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::StartStop => "startstop",
        Mode::Momentary => "momentary",
        Mode::OneShot => "oneshot",
        Mode::Retrigger => "retrigger",
    }
}

fn quantize_name(q: Quantize) -> &'static str {
    match q {
        Quantize::Off => "off",
        Quantize::Sixteenth => "1/16",
        Quantize::Eighth => "1/8",
        Quantize::Quarter => "1/4",
        Quantize::Half => "1/2",
        Quantize::Bar => "1bar",
        Quantize::TwoBars => "2bars",
        Quantize::FourBars => "4bars",
    }
}

/// The documents of a row's cells, adding their audio files to `media`.
pub(crate) fn cells_to_doc(
    cells: &Cells,
    media: &mut Vec<MediaFile>,
    by_source: &mut HashMap<PathBuf, String>,
) -> Vec<LiveCellDoc> {
    cells
        .iter()
        .enumerate()
        .filter_map(|(scene, cell)| {
            let cell = cell.as_ref()?;
            Some(LiveCellDoc {
                scene: scene as u8,
                mode: mode_name(cell.mode).into(),
                beats: cell.beats,
                region: crate::project_io::region_doc(&cell.region, media, by_source),
            })
        })
        .collect()
}

/// A row's cells from their documents; `region` makes each one's region (none when its audio
/// is gone). The file is untrusted: scenes and lengths are checked.
pub(crate) fn cells_of(
    docs: &[LiveCellDoc],
    mut region: impl FnMut(&RegionDoc) -> Option<Region>,
) -> Cells {
    let mut cells = Cells::new();
    for doc in docs.iter().filter(|d| d.scene < MAX_SCENES) {
        if !(doc.beats.is_finite() && doc.beats > 0.0 && doc.beats <= MAX_BEATS) {
            continue;
        }
        let Some(made) = region(&doc.region) else {
            continue;
        };
        let at = usize::from(doc.scene);
        if cells.len() <= at {
            cells.resize_with(at + 1, || None);
        }
        let mode = Mode::ALL
            .into_iter()
            .find(|m| mode_name(*m) == doc.mode)
            .unwrap_or_default();
        cells[at] = Some(Box::new(LiveCell {
            region: made,
            mode,
            beats: doc.beats,
        }));
    }
    cells
}

pub(crate) fn settings_to_doc(settings: &Settings) -> Option<LiveDoc> {
    (*settings != Settings::default()).then(|| LiveDoc {
        quantize: quantize_name(settings.quantize).into(),
        scenes: settings.scenes,
    })
}

pub(crate) fn settings_of(doc: Option<&LiveDoc>) -> Settings {
    let Some(doc) = doc else {
        return Settings::default();
    };
    Settings {
        quantize: Quantize::ALL
            .into_iter()
            .find(|q| quantize_name(*q) == doc.quantize)
            .unwrap_or_default(),
        scenes: doc.scenes.clamp(1, MAX_SCENES),
    }
}
