//! Offline renders of several files, one after the other, with a progress window: what Export >
//! All Tracks as Audio Files, Bounce > Tracks in Place and Share run on. Each job is its own copy
//! of the project, so the project on screen is not touched.
use crate::bounce;
use crate::bounce::Bounce;
pub use crate::model::Project;
use std::collections::VecDeque;
use std::path::Path;
use std::path::PathBuf;

/// One file to render: what `project` plays from `start_beat` to `end_beat`.
pub struct Job {
    pub project: Project,
    pub start_beat: f64,
    pub end_beat: f64,
    /// Render on past `end_beat` until what still sounds has died away.
    pub tail: bool,
    pub path: PathBuf,
    /// How the file is written.
    pub output: crate::bounce_output::Output,
}

pub struct RenderQueue {
    waiting: VecDeque<Job>,
    running: Option<(Bounce, Project)>,
    pub total: usize,
    pub done: Vec<PathBuf>,
    sample_rate: u32,
}

/// How a queue ended.
pub enum End {
    /// The files written, in the order of the jobs.
    Done(Vec<PathBuf>),
    Cancelled,
    Failed(String),
}

impl RenderQueue {
    pub fn new(jobs: Vec<Job>, sample_rate: u32) -> Self {
        Self {
            total: jobs.len(),
            waiting: jobs.into(),
            running: None,
            done: Vec::new(),
            sample_rate,
        }
    }

    /// Moves the renders on; `Some` once there is nothing left to do.
    pub fn poll(&mut self) -> Option<End> {
        if let Some((bounce, project)) = &mut self.running {
            if bounce.advance(project) {
                return None;
            }
        }
        if let Some((bounce, mut project)) = self.running.take() {
            match bounce.finish(None, &mut project, true) {
                Ok(Some(finished)) => self.done.push(finished.path),
                Ok(None) => return Some(End::Cancelled),
                Err(e) => return Some(End::Failed(e)),
            }
        }
        let Some(job) = self.waiting.pop_front() else {
            return Some(End::Done(std::mem::take(&mut self.done)));
        };
        match Bounce::start_offline(
            self.sample_rate,
            &job.project,
            job.start_beat,
            job.end_beat,
            job.path,
            job.output,
            job.tail,
        ) {
            Ok(bounce) => self.running = Some((bounce, job.project)),
            Err(e) => return Some(End::Failed(e)),
        }
        None
    }

    /// The share of all the jobs done, 0 to 1.
    pub fn progress(&self) -> f32 {
        let current = self.running.as_ref().map_or(0.0, |(b, p)| b.progress(p));
        (self.done.len() as f32 + current) / self.total.max(1) as f32
    }
}

/// The beat the last region of the project ends at (0 when there is none).
pub fn song_end(p: &Project) -> f64 {
    p.tracks
        .iter()
        .flat_map(|t| &t.regions)
        .map(|r| p.region_end_beats(r))
        .fold(0.0, f64::max)
}

/// `name` as part of a file name.
pub fn file_stem(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"/\:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(80)
        .collect();
    match clean.trim().trim_start_matches('.') {
        "" => "audio".to_string(),
        s => s.to_string(),
    }
}

/// The sample rate renders use: the audio device's, or the offline rate without one.
pub fn sample_rate(s: &crate::ViewState) -> u32 {
    s.audio_info
        .as_ref()
        .map_or(bounce::OFFLINE_RATE, |a| a.sample_rate)
}

/// `dir/stem.extension`, or `stem 2`, `stem 3`…: a file that neither exists nor is in `taken`.
pub fn free_file(dir: &Path, stem: &str, extension: &str, taken: &[PathBuf]) -> PathBuf {
    let free = |p: &PathBuf| !p.exists() && !taken.contains(p);
    let first = dir.join(format!("{stem}.{extension}"));
    if free(&first) {
        return first;
    }
    let mut n = 2u32;
    loop {
        let path = dir.join(format!("{stem} {n}.{extension}"));
        if free(&path) {
            return path;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_made_safe_and_never_reused() {
        assert_eq!(file_stem("Lead: A/B?"), "Lead_ A_B_");
        assert_eq!(file_stem("  .. "), "audio");
        let dir = Path::new("/nowhere");
        let taken = [dir.join("Bass.wav"), dir.join("Bass 2.wav")];
        assert_eq!(
            free_file(dir, "Bass", "wav", &taken),
            dir.join("Bass 3.wav")
        );
        assert_eq!(
            free_file(dir, "Bass", "flac", &taken),
            dir.join("Bass.flac")
        );
    }
}
