//! The Movie track among the global tracks: pictures of the movie at their places in the song.
//! A click moves the playhead there; a double-click opens the Video window.
use crate::movie_decode;
use crate::movie_decode::Frame;
use crate::movie_decode::Info;
use crate::movie_decode::Tools;
use crate::picture::Picture;
use crate::waker::Waker;
use prowave_document::movie::MovieRef;
use prowave_engine::TempoMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::MutexGuard;

#[derive(Default)]
pub struct Queue {
    /// The times wanted, in milliseconds of the movie.
    pub wanted: Vec<i64>,
    pub done: Vec<(i64, Option<Frame>)>,
    quit: bool,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

pub fn lock(m: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pictures of one movie, made on a thread as the view asks for them.
pub struct Strip {
    pub path: PathBuf,
    pub shared: Shared,
    pub pictures: HashMap<i64, Picture>,
    /// Times ffmpeg gave no picture for.
    pub none: HashSet<i64>,
}

impl Drop for Strip {
    fn drop(&mut self) {
        lock(&self.shared.0).quit = true;
        self.shared.1.notify_one();
    }
}

impl Strip {
    pub fn new(waker: &Waker, tools: Tools, path: PathBuf, info: Info) -> Self {
        let shared: Shared = Arc::default();
        let (theirs, waker, movie) = (shared.clone(), waker.clone(), path.clone());
        let _ = std::thread::Builder::new()
            .name("movie-track".into())
            .spawn(move || make(&theirs, &tools, &movie, info, &waker));
        Self {
            path,
            shared,
            pictures: HashMap::new(),
            none: HashSet::new(),
        }
    }
}

fn make(
    shared: &(Mutex<Queue>, Condvar),
    tools: &Tools,
    path: &std::path::Path,
    info: Info,
    waker: &Waker,
) {
    let (queue, changed) = shared;
    let size = info.fit(movie_decode::THUMB_BOX);
    loop {
        let ms = {
            let mut q = lock(queue);
            loop {
                if q.quit {
                    return;
                }
                let made = |ms: &i64| q.done.iter().any(|(m, _)| m == ms);
                if let Some(ms) = q.wanted.iter().find(|ms| !made(ms)) {
                    break *ms;
                }
                q = changed.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        let at = ms as f64 / 1000.0;
        let frame = movie_decode::still(tools, path, at, size, info.play_fps());
        let mut q = lock(queue);
        q.wanted.retain(|m| *m != ms);
        q.done.push((ms, frame));
        drop(q);
        waker.wake();
    }
}

/// Pictures kept; past this only those in view stay.
const CACHE: usize = 200;
/// The closest two pictures of the track are, in seconds of the movie.
const FINEST: f64 = 0.25;

/// The time between two pictures when one picture's width holds `seconds` of the movie: the
/// pictures touch, each showing at least half of itself.
pub fn step(seconds: f64) -> f64 {
    let mut step = FINEST;
    while step * 2.0 <= seconds && step < 3600.0 {
        step *= 2.0;
    }
    step
}

/// One picture of the track: its time in the movie, its left and right ends on screen and the
/// key it is kept under.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub ms: i64,
    pub left: f32,
    pub right: f32,
}

/// Where the movie lies in the lanes.
pub struct Lane<'a> {
    pub movie: &'a MovieRef,
    pub tempo: &'a TempoMap,
    /// The lane's left and right edges on screen.
    pub left: f32,
    pub right: f32,
    pub x_of: &'a dyn Fn(f64) -> f32,
    pub beat_of: &'a dyn Fn(f32) -> f64,
}

impl Lane<'_> {
    /// The pictures that show, `width` wide each, of a movie `seconds` long.
    pub fn cells(&self, width: f32, seconds: f64) -> Vec<Cell> {
        let movie_time = |x: f32| self.tempo.seconds_at((self.beat_of)(x)) - self.movie.start_secs;
        let x_at = |at: f64| (self.x_of)(self.tempo.beat_at(self.movie.start_secs + at));
        let (from, to) = (movie_time(self.left), movie_time(self.right));
        let per_pixel = (to - from) / f64::from((self.right - self.left).max(1.0));
        let step = step(per_pixel * f64::from(width));
        let first = (from.max(0.0) / step).floor() as u64;
        (first..)
            .map(|k| k as f64 * step)
            .take_while(|&t| t < to.min(seconds))
            .take(512)
            .map(|t| {
                let left = x_at(t);
                let right = x_at((t + step).min(seconds)).min(left + width);
                Cell {
                    ms: (t * 1000.0).round() as i64,
                    left,
                    right: right.max(left),
                }
            })
            .collect()
    }
}

impl Strip {
    /// Takes the pictures made, `upload` turning each into one of the interface's, and asks
    /// for those of `visible` still missing. Returns the pictures let go of.
    pub fn update(
        &mut self,
        visible: &[i64],
        mut upload: impl FnMut(i64, &Frame) -> Picture,
    ) -> Vec<Picture> {
        let done = std::mem::take(&mut lock(&self.shared.0).done);
        for (ms, frame) in done {
            match frame {
                Some(f) => {
                    self.pictures.insert(ms, upload(ms, &f));
                }
                None => {
                    self.none.insert(ms);
                }
            }
        }
        let mut dropped = Vec::new();
        if self.pictures.len() > CACHE {
            let gone: Vec<i64> = self
                .pictures
                .keys()
                .filter(|ms| !visible.contains(ms))
                .copied()
                .collect();
            dropped.extend(gone.iter().filter_map(|ms| self.pictures.remove(ms)));
        }
        let missing: Vec<i64> = visible
            .iter()
            .filter(|ms| !self.pictures.contains_key(ms) && !self.none.contains(ms))
            .copied()
            .collect();
        lock(&self.shared.0).wanted = missing;
        self.shared.1.notify_one();
        dropped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_spaced_by_doublings_of_a_quarter_second() {
        assert_eq!(step(0.0), 0.25);
        assert_eq!(step(0.3), 0.25);
        assert_eq!(step(3.0), 2.0);
        assert_eq!(step(4.0), 4.0);
        assert!(step(1e12) < 8000.0);
    }
}
