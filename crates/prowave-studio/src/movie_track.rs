//! The Movie track among the global tracks: pictures of the movie at their places in the song.
//! A click moves the playhead there; a double-click opens the Video window.
use crate::movie_decode;
use crate::movie_decode::Frame;
use crate::movie_decode::Info;
use crate::movie_decode::Tools;
use crate::picture::Picture;
use crate::waker::Waker;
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
