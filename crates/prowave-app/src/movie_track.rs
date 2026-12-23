//! The Movie track among the global tracks: pictures of the movie at their places in the song.
//! A click moves the playhead there; a double-click opens the Video window.
use crate::egui_edge::ContextWaker;
use crate::i18n::tr;
use crate::model::Project;
use crate::movie_decode::{self, Frame, Info, Tools};
use crate::picture::Picture;
use crate::waker::Waker;
use crate::widgets::TEXT_DIM;
use crate::UiState;
use egui::{pos2, Align2, Color32, ColorImage, FontId, Rect, Sense, Stroke, TextureHandle, Ui};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

pub(crate) const HEIGHT: f32 = 44.0;
/// Pictures kept; past this only those in view stay.
const CACHE: usize = 200;
/// The closest two pictures of the track are, in seconds of the movie.
const FINEST: f64 = 0.25;

#[derive(Default)]
struct Queue {
    /// The times wanted, in milliseconds of the movie.
    wanted: Vec<i64>,
    done: Vec<(i64, Option<Frame>)>,
    quit: bool,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

fn lock(m: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pictures of one movie, made on a thread as the view asks for them.
pub(crate) struct Strip {
    path: PathBuf,
    shared: Shared,
    pictures: HashMap<i64, Picture>,
    /// Times ffmpeg gave no picture for.
    none: HashSet<i64>,
}

impl Drop for Strip {
    fn drop(&mut self) {
        lock(&self.shared.0).quit = true;
        self.shared.1.notify_one();
    }
}

impl Strip {
    fn new(waker: &Waker, tools: Tools, path: PathBuf, info: Info) -> Self {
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

/// Takes the pictures made and asks for those of `visible` still missing.
fn update(strip: &mut Strip, ctx: &egui::Context, visible: &[i64]) {
    let done = std::mem::take(&mut lock(&strip.shared.0).done);
    for (ms, frame) in done {
        match frame {
            Some(f) => {
                let image = ColorImage::from_rgb([f.size.0, f.size.1], &f.rgb);
                let name = format!("movie-track-{ms}");
                let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
                strip.pictures.insert(ms, Picture::new(texture));
            }
            None => {
                strip.none.insert(ms);
            }
        }
    }
    if strip.pictures.len() > CACHE {
        strip.pictures.retain(|ms, _| visible.contains(ms));
    }
    let missing: Vec<i64> = visible
        .iter()
        .filter(|ms| !strip.pictures.contains_key(ms) && !strip.none.contains(ms))
        .copied()
        .collect();
    lock(&strip.shared.0).wanted = missing;
    strip.shared.1.notify_one();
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

/// The time between two pictures when one picture's width holds `seconds` of the movie: the
/// pictures touch, each showing at least half of itself.
fn step(seconds: f64) -> f64 {
    let mut step = FINEST;
    while step * 2.0 <= seconds && step < 3600.0 {
        step *= 2.0;
    }
    step
}

/// Draws the track's `header` and `lane`.
pub(crate) fn show(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    header: Rect,
    lane: Rect,
    x_of: impl Fn(f64) -> f32,
    beat_of: impl Fn(f32) -> f64,
) {
    let gh = ui.painter_at(header);
    gh.rect_filled(header, 0.0, Color32::from_gray(0x3a));
    gh.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x22)),
    );
    gh.text(
        pos2(header.left() + 12.0, header.center().y),
        Align2::LEFT_CENTER,
        tr("Movie"),
        FontId::proportional(13.0),
        Color32::from_gray(0xdc),
    );
    let g = ui.painter_at(lane);
    g.rect_filled(lane, 0.0, Color32::from_rgb(0x1c, 0x1c, 0x1e));
    let response = ui.interact(lane, egui::Id::unique("movie_track_lane"), Sense::click());
    let hint = |text: &str| {
        g.text(
            pos2(lane.left() + 8.0, lane.center().y),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(11.0),
            TEXT_DIM,
        );
    };
    let Some(movie) = p.movie.clone() else {
        s.movie.strip = None;
        hint(tr("No movie: click to open one"));
        if response.clicked() {
            s.movie.pick = true;
        }
        return;
    };
    if response.double_clicked() {
        s.movie.open_window();
    } else if response.clicked() {
        if let Some(pt) = response.interact_pointer_pos() {
            p.position_beats = beat_of(pt.x).max(0.0);
        }
    }
    let ctx = ui.ctx().clone();
    let Some((info, tools)) = crate::movie_view::ready(&ctx.waker(), p, &mut s.movie) else {
        hint(tr("Reading the movie…"));
        return;
    };
    let path = PathBuf::from(&movie.path);
    if s.movie.strip.as_ref().is_some_and(|t| t.path != path) {
        s.movie.strip = None;
    }
    let strip = s
        .movie
        .strip
        .get_or_insert_with(|| Strip::new(&ctx.waker(), tools, path, info));
    let tempo = p.tempo_map();
    let movie_time = |x: f32| tempo.seconds_at(beat_of(x)) - movie.start_secs;
    let x_at = |seconds: f64| x_of(tempo.beat_at(movie.start_secs + seconds));
    let (w, h) = info.fit(movie_decode::THUMB_BOX);
    let width = (HEIGHT - 2.0) * w as f32 / h as f32;
    let (from, to) = (movie_time(lane.left()), movie_time(lane.right()));
    let per_pixel = (to - from) / f64::from(lane.width().max(1.0));
    let step = step(per_pixel * f64::from(width));
    let first = (from.max(0.0) / step).floor() as u64;
    let cells: Vec<f64> = (first..)
        .map(|k| k as f64 * step)
        .take_while(|&t| t < to.min(info.seconds))
        .take(512)
        .collect();
    let keys: Vec<i64> = cells.iter().map(|t| (t * 1000.0).round() as i64).collect();
    update(strip, &ctx, &keys);
    for (&t, ms) in cells.iter().zip(&keys) {
        let left = x_at(t);
        let right = x_at((t + step).min(info.seconds)).min(left + width);
        let cell = Rect::from_min_max(
            pos2(left, lane.top() + 1.0),
            pos2(right.max(left), lane.bottom() - 1.0),
        );
        let made = strip.pictures.get(ms);
        if let Some(picture) = made.and_then(|p| p.get::<TextureHandle>()) {
            // A narrow cell shows the middle of its picture rather than a squeezed one.
            let used = (cell.width() / width).clamp(0.0, 1.0);
            let side = (1.0 - used) / 2.0;
            let uv = Rect::from_min_max(pos2(side, 0.0), pos2(side + used, 1.0));
            g.image(picture.id(), cell, uv, Color32::WHITE);
        }
        g.line_segment(
            [cell.left_top(), cell.left_bottom()],
            Stroke::new(1.0, Color32::from_gray(0x55)),
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::movie::MovieRef;
    use std::time::{Duration, Instant};

    /// The track draws with no movie, then shows pictures of one, and a click moves the
    /// playhead.
    #[test]
    fn the_track_shows_pictures_of_the_movie_and_moves_the_playhead() {
        let mut p = Project::demo();
        p.tempo = 120.0;
        let mut s = UiState::new();
        s.movie.track_shown = true;
        let mut h = crate::ui_test::Harness::new(800.0, 200.0);
        let header = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(100.0, HEIGHT));
        let lane = Rect::from_min_size(pos2(100.0, 0.0), egui::vec2(700.0, HEIGHT));
        // 100 points a beat: the lane holds 3.5 seconds.
        let frame = |p: &mut Project, s: &mut UiState, ui: &mut Ui| {
            let x = |beat: f64| lane.left() + beat as f32 * 100.0;
            let beat = |x: f32| f64::from(x - lane.left()) / 100.0;
            show(ui, p, s, header, lane, x, beat);
        };
        h.settle(|ui| frame(&mut p, &mut s, ui));
        assert!(s.movie.strip.is_none());
        let dir = tempfile::tempdir().unwrap();
        let Some((_, path)) = movie_decode::tests::test_movie(dir.path()) else {
            eprintln!("skipped: no ffmpeg on this computer");
            return;
        };
        p.movie = Some(MovieRef {
            path: path.to_string_lossy().into_owned(),
            start_secs: 0.0,
        });
        let started = Instant::now();
        while s.movie.strip.as_ref().is_none_or(|t| t.pictures.len() < 3) {
            assert!(started.elapsed() < Duration::from_secs(30), "no pictures");
            h.settle(|ui| frame(&mut p, &mut s, ui));
            std::thread::sleep(Duration::from_millis(10));
        }
        let at = pos2(300.0, HEIGHT / 2.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        h.frame(vec![egui::Event::PointerMoved(at)], |ui| {
            frame(&mut p, &mut s, ui)
        });
        h.frame(vec![button(true)], |ui| frame(&mut p, &mut s, ui));
        h.frame(vec![button(false)], |ui| frame(&mut p, &mut s, ui));
        assert!(
            (p.position_beats - 2.0).abs() < 0.01,
            "{}",
            p.position_beats
        );
    }

    #[test]
    fn pictures_are_spaced_by_doublings_of_a_quarter_second() {
        assert_eq!(step(0.0), 0.25);
        assert_eq!(step(0.3), 0.25);
        assert_eq!(step(3.0), 2.0);
        assert_eq!(step(4.0), 4.0);
        assert!(step(1e12) < 8000.0);
    }
}
