//! Browser audition: decode only an explicitly selected user file, off the UI thread.
//! The monitor-only engine path bypasses the project's recording/bounce output.
use crate::file_browser::LoopChoice;
use crate::i18n::{tr, trf};
use crate::model::Project;
use prowave_engine::sample_file::SampleData;
use prowave_engine::{AudioFile, Engine};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

struct Job {
    path: PathBuf,
    result: Receiver<Result<SampleData, String>>,
    abandoned: bool,
}

pub struct Preview {
    pub gain: f32,
    request: Option<LoopChoice>,
    job: Option<Job>,
    playing: bool,
    need_stop: bool,
    last_gain: f32,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            gain: 0.35,
            request: None,
            job: None,
            playing: false,
            need_stop: false,
            last_gain: 0.35,
        }
    }
}

impl Preview {
    pub fn on(&self) -> bool {
        self.playing || self.loading()
    }

    pub fn loading(&self) -> bool {
        self.request.is_some() || self.job.as_ref().is_some_and(|job| !job.abandoned)
    }

    pub fn stop(&mut self) {
        self.request = None;
        if let Some(job) = &mut self.job {
            job.abandoned = true;
        }
        self.need_stop |= self.playing;
        self.playing = false;
    }

    pub fn request(&mut self, choice: LoopChoice) {
        self.stop();
        self.request = Some(choice);
    }

    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        engine: Option<&mut Engine>,
        status: &mut Option<String>,
        busy: bool,
    ) {
        if busy {
            self.stop();
        }
        let Some(engine) = engine else {
            if self.on() {
                *status = Some(tr("No audio output for preview").into());
            }
            self.stop();
            self.need_stop = false;
            return;
        };
        if self.need_stop {
            if !engine.stop_preview() {
                // A short-lived full queue must not let an audition keep playing.
                ctx.request_repaint_after(std::time::Duration::from_millis(12));
                return;
            }
            self.need_stop = false;
        }
        if self.playing && !engine.preview_active() {
            self.playing = false;
        }
        // Never create a second decode job while the first is still running. A different
        // selection/cancel abandons the old result, without ever playing it later.
        let result = match &self.job {
            Some(job) => match job.result.try_recv() {
                Ok(result) => Some((job.path.clone(), job.abandoned, result)),
                Err(TryRecvError::Disconnected) => Some((
                    job.path.clone(),
                    job.abandoned,
                    Err("preview worker disconnected".into()),
                )),
                Err(TryRecvError::Empty) => None,
            },
            None => None,
        };
        if result.is_some() {
            self.job = None;
        }
        if let Some((path, abandoned, result)) = result {
            if !abandoned && !busy {
                match result {
                    Ok(sample) => match engine.preview(sample, self.gain) {
                        Ok(()) => {
                            self.playing = true;
                            self.last_gain = self.gain;
                        }
                        Err(e) => {
                            *status = Some(trf("Cannot preview {}: {}", &[&path.display(), &e]));
                        }
                    },
                    Err(e) => {
                        *status = Some(trf("Cannot preview {}: {}", &[&path.display(), &e]));
                    }
                }
            }
        }
        if self.playing && self.gain != self.last_gain && engine.set_preview_gain(self.gain) {
            self.last_gain = self.gain;
        }
        if self.job.is_none() {
            if let Some(choice) = self.request.take() {
                let (tx, result) = mpsc::channel();
                let path = choice.path.clone();
                let map = project.tempo_map();
                let origin = project.bar_start(project.position_beats);
                let key = project.key.to_owned();
                let ctx = ctx.clone();
                let spawned = std::thread::Builder::new()
                    .name("prowave-loop-preview".into())
                    .spawn(move || {
                        let decoded = decode(choice, &map, origin, &key);
                        let _ = tx.send(decoded);
                        ctx.request_repaint();
                    });
                match spawned {
                    Ok(_) => {
                        self.job = Some(Job {
                            path,
                            result,
                            abandoned: false,
                        })
                    }
                    Err(e) => *status = Some(trf("Cannot preview {}: {}", &[&path.display(), &e])),
                }
            }
        }
        if self.job.is_some() || self.playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

fn decode(
    choice: LoopChoice,
    map: &prowave_engine::TempoMap,
    origin: f64,
    key: &str,
) -> Result<SampleData, String> {
    let mut sample = prowave_engine::read_preview(&choice.path)?;
    // Adapt only a complete decoded loop with usable source metadata. A long preview
    // excerpt is played as-is, so it is never stretched to represent the full file.
    if choice.match_tempo || choice.match_key {
        if let (Ok(file), Some(tags)) = (
            AudioFile::open(&choice.path),
            crate::apple_loops::read_file(&choice.path),
        ) {
            if sample.frames.len() as u64 == file.frames && sample.sample_rate == file.sample_rate {
                let plan = crate::loop_import::plan_for(
                    &file,
                    &tags,
                    map,
                    origin,
                    key,
                    choice.match_tempo,
                    choice.match_key,
                );
                if plan.changes_sound() {
                    let stereo = sample.frames.iter().flatten().copied().collect();
                    let rendered = plan.render(&file, stereo);
                    let limit = (sample.sample_rate as usize
                        * prowave_engine::MAX_PREVIEW_SECONDS as usize)
                        .min(prowave_engine::MAX_PREVIEW_FRAMES);
                    sample.frames = rendered
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .take(limit)
                        .copied()
                        .collect();
                }
            }
        }
    }
    Ok(sample)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_real_tagged_caf_fixture_is_previewed_at_the_project_tempo() -> Result<(), String> {
        fn chunk(file: &mut Vec<u8>, name: &[u8; 4], bytes: &[u8]) {
            file.extend(name);
            file.extend((bytes.len() as i64).to_be_bytes());
            file.extend(bytes);
        }
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("test-loop.caf");
        let rate = 8_000u32;
        let mut caf = b"caff\0\x01\0\0".to_vec();
        let mut desc = f64::from(rate).to_be_bytes().to_vec();
        desc.extend(b"lpcm");
        for number in [0u32, 4, 1, 2, 16] {
            desc.extend(number.to_be_bytes());
        }
        chunk(&mut caf, b"desc", &desc);
        let mut pcm = vec![0u8; 4];
        for i in 0..rate {
            let frame =
                (((i as f32 * 220.0 / rate as f32) * std::f32::consts::TAU).sin() * 4000.) as i16;
            pcm.extend(frame.to_be_bytes());
            pcm.extend(frame.to_be_bytes());
        }
        chunk(&mut caf, b"data", &pcm);
        let mut tags = vec![
            0x29, 0x81, 0x92, 0x73, 0xb5, 0xbf, 0x4a, 0xef, 0xb7, 0x8d, 0x62, 0xd1, 0xef, 0x90,
            0xbb, 0x2c,
        ];
        tags.extend(3u32.to_be_bytes());
        tags.extend(b"beat count\x002\0key signature\0C\0key type\0major\0");
        chunk(&mut caf, b"uuid", &tags);
        std::fs::write(&path, &caf).map_err(|e| e.to_string())?;
        let project_map = prowave_engine::TempoMap::constant(60.0, (4, 4));
        let sample = decode(
            LoopChoice {
                path: path.clone(),
                match_tempo: true,
                match_key: true,
            },
            &project_map,
            0.0,
            "Cmaj",
        )?;
        assert!(
            (sample.seconds() - 2.0).abs() < 0.01,
            "matched to two seconds: {}",
            sample.seconds()
        );
        assert_eq!(std::fs::read(path).map_err(|e| e.to_string())?, caf);
        Ok(())
    }

    #[test]
    fn cancelled_decode_is_abandoned_and_new_selection_replaces_request() {
        let mut p = Preview::default();
        p.request(LoopChoice {
            path: "one.wav".into(),
            match_tempo: true,
            match_key: true,
        });
        let (_tx, result) = mpsc::channel();
        p.job = Some(Job {
            path: "one.wav".into(),
            result,
            abandoned: false,
        });
        p.request = None;
        p.request(LoopChoice {
            path: "two.wav".into(),
            match_tempo: false,
            match_key: false,
        });
        assert!(p.job.as_ref().is_some_and(|job| job.abandoned));
        assert!(p.loading());
        p.stop();
        assert!(!p.on());
        assert!(p.request.is_none());
    }
}
