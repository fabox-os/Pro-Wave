//! What Project Audio does with the files.
pub(crate) use prowave_studio::project_audio::ops::*;

use super::View;
use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;
use prowave_engine::AudioFile;
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

/// The most regions Import Region Information makes, and the largest file it reads.
const MAX_IMPORTED: usize = 1_000;
const MAX_INFO_BYTES: u64 = 1 << 20;

/// Adds a sound file to the project's list without placing it.
pub(crate) fn add_file(p: &mut Project, v: &mut View, path: &Path) -> Result<(), String> {
    AudioFile::open(path).map_err(|e| e.to_string())?;
    p.extras
        .audio_pool
        .entry(path)
        .ok_or_else(|| tr("Project Audio is full").to_string())?;
    v.selected = vec![path.to_path_buf()];
    Ok(())
}

/// Backup Files: copies the selected files (all when none is) into `dir`.
pub(crate) fn backup_to(p: &Project, s: &mut UiState, dir: &Path) {
    let mut done = 0;
    for file in selected_or_all(p, &s.browser.project_audio) {
        let Some(name) = file.path.file_name() else {
            continue;
        };
        let stem = stem_of(&name.to_string_lossy());
        let ext = file
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("wav");
        let free = (0..10_000).map(|n| match n {
            0 => dir.join(format!("{stem}.{ext}")),
            n => dir.join(format!("{stem} {n}.{ext}")),
        });
        let mut free = free.filter(|path| !path.exists());
        if std::fs::create_dir_all(dir).is_ok()
            && free
                .next()
                .is_some_and(|to| std::fs::copy(&file.path, to).is_ok())
        {
            done += 1;
        }
    }
    s.status = Some(trf("Copied {} files", &[&done]));
}

/// Copy/Convert Files: writes the selected files as WAV into `dir` and plays those instead.
pub(crate) fn convert_to(p: &mut Project, s: &mut UiState, dir: &Path) {
    let mut done = 0;
    let mut now = Vec::new();
    for file in selected_or_all(p, &s.browser.project_audio) {
        if let Some(new) = write_part(&file.path, dir, &stem_of(&file.name), 0, u64::MAX) {
            repoint(p, &file.path, &new, 0);
            now.push(new.path);
            done += 1;
        }
    }
    s.browser.project_audio.selected = now;
    s.status = Some(trf("Copied {} files", &[&done]));
    p.song_rev += 1;
}

/// Export Region Information: the regions of the selected files (all when none is) as JSON.
pub(crate) fn export_info(p: &Project, s: &mut UiState, path: &Path) {
    let mut list = Vec::new();
    for file in selected_or_all(p, &s.browser.project_audio) {
        for &(t, r) in &file.regions {
            let region = &p.tracks[t].regions[r];
            let Some(a) = &region.audio else { continue };
            let (start, len) = a.part();
            list.push(serde_json::json!({
                "file": file.name,
                "region": region.name,
                "bar": region.start_bar,
                "start_frame": start,
                "frames": len,
            }));
        }
    }
    let count = list.len();
    s.status = Some(
        match std::fs::write(path, serde_json::Value::from(list).to_string()) {
            Ok(()) => trf("Exported {} regions", &[&count]),
            Err(e) => trf("cannot write {}: {}", &[&path.display(), &e]),
        },
    );
}

/// Import Region Information: a region for each entry of an exported list whose file is in
/// the project.
pub(crate) fn import_info(p: &mut Project, s: &mut UiState, path: &Path) {
    use std::io::Read;
    let mut text = String::new();
    let read =
        std::fs::File::open(path).and_then(|f| f.take(MAX_INFO_BYTES).read_to_string(&mut text));
    let list: Vec<serde_json::Value> = match read.ok().and(serde_json::from_str(&text).ok()) {
        Some(list) => list,
        None => {
            s.status = Some(tr("This is not a list of regions").into());
            return;
        }
    };
    let known = files(p);
    let mut done = 0;
    for entry in list.iter().take(MAX_IMPORTED) {
        let name = entry["file"].as_str().unwrap_or_default();
        let Some(file) = known.iter().find(|f| f.name == name) else {
            continue;
        };
        let Ok(audio) = AudioFile::open(&file.path) else {
            continue;
        };
        let start = entry["start_frame"].as_u64().unwrap_or(0).min(audio.frames);
        let left = audio.frames - start;
        let len = entry["frames"].as_u64().unwrap_or(left).min(left);
        let bar = entry["bar"]
            .as_f64()
            .filter(|b| b.is_finite())
            .unwrap_or(1.0);
        let bar = bar.clamp(1.0, 100_000.0) as f32;
        let title = entry["region"].as_str().unwrap_or(name);
        let title: String = title.chars().take(200).collect();
        let t = audio_track(p);
        let ctx = egui::Context::default();
        let rate = f64::from(audio.sample_rate.max(1));
        let mut region = crate::import::region_at(p, audio, bar, title, &ctx.waker());
        let from = p.bar_to_beats(f64::from(bar - 1.0));
        let end = p.tempo_map().advance(from, len as f64 / rate);
        region.len_bars = (p.beats_to_bar(end) - f64::from(bar - 1.0)) as f32;
        if let Some(a) = region.audio.as_mut() {
            a.start_frame = start;
            a.len_frames = (len < left).then_some(len);
        }
        p.tracks[t].regions.push(region);
        p.selected_track = t;
        done += 1;
    }
    s.status = Some(trf("Imported {} regions", &[&done]));
    p.song_rev += 1;
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
