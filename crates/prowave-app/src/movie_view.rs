//! The movie on screen: the Video window (the picture at the playhead) and the Movie pane
//! (a filmstrip over the movie's length). Pictures come from [`crate::movie_decode`].
use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::movie::{self, MovieRef, MAX_START};
use crate::movie_decode::{self, Decoder, Frame, Info, Tools, THUMB_BOX};
use crate::picture::Picture;
use crate::waker::Waker;
use crate::widgets::{TEXT, TEXT_DIM};
use crate::UiState;
use egui::{
    pos2, vec2, Color32, ColorImage, Context, Id, LayerId, Order, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const THUMBS: usize = 12;
const PLAYHEAD: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);

#[derive(Default)]
pub struct MovieState {
    /// The Video window is open.
    pub window: bool,
    raise: bool,
    /// File > Movie > Open Movie… was chosen.
    pub pick: bool,
    /// The programs, looked for when a movie is first shown.
    tools: Option<Option<Tools>>,
    loaded: Option<Loaded>,
    /// The Movie track among the global tracks is shown.
    pub track_shown: bool,
    /// Its pictures.
    pub(crate) strip: Option<crate::movie_track::Strip>,
    /// What a menu entry asked to be done with the movie.
    pub ask: Option<crate::movie_jobs::Kind>,
    pub job: Option<crate::movie_jobs::Job>,
}

impl MovieState {
    pub fn open_window(&mut self) {
        self.window = true;
        self.raise = true;
    }
}

/// What is known and shown of one movie file.
struct Loaded {
    path: PathBuf,
    /// Filled by the thread that asks ffprobe.
    info: Arc<OnceLock<Option<Info>>>,
    decoder: Option<Decoder>,
    picture: Option<Picture>,
    serial: u64,
    thumbs: Option<Thumbs>,
}

/// The filmstrip's pictures, made one after the other on a thread.
struct Thumbs {
    made: Arc<Mutex<Vec<Frame>>>,
    textures: Vec<(Picture, f64)>,
    stop: Arc<AtomicBool>,
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn texture(ctx: &Context, name: &str, frame: &Frame) -> TextureHandle {
    let size = [frame.size.0, frame.size.1];
    let image = ColorImage::from_rgb(size, &frame.rgb);
    ctx.load_texture(name, image, TextureOptions::LINEAR)
}

fn strip(waker: &Waker, tools: &Tools, path: &std::path::Path, info: Info) -> Thumbs {
    let made = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let (theirs, stopped, waker) = (made.clone(), stop.clone(), waker.clone());
    let (tools, path) = (tools.clone(), path.to_path_buf());
    let _ = std::thread::Builder::new()
        .name("movie-thumbs".into())
        .spawn(move || {
            let size = info.fit(THUMB_BOX);
            for i in 0..THUMBS {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                let at = info.seconds * i as f64 / THUMBS as f64;
                let Some(frame) = movie_decode::still(&tools, &path, at, size, info.play_fps())
                else {
                    continue;
                };
                theirs.lock().unwrap_or_else(|e| e.into_inner()).push(frame);
                waker.wake();
            }
        });
    Thumbs {
        made,
        textures: Vec::new(),
        stop,
    }
}

/// Why there is no picture.
enum Missing {
    NoMovie,
    NoFile,
    NoTools,
    Reading,
    Unreadable,
}

impl Missing {
    fn text(&self, movie: Option<&MovieRef>) -> String {
        match self {
            Missing::NoMovie => tr("The project has no movie.").into(),
            Missing::NoFile => trf(
                "The movie file is not there: {}",
                &[&movie.map_or("", |m| &m.path)],
            ),
            Missing::NoTools => tr(
                "Movies need the ffmpeg and ffprobe programs, which were not found. Install FFmpeg, then try again.",
            )
            .into(),
            Missing::Reading => tr("Reading the movie…").into(),
            Missing::Unreadable => tr("This movie file cannot be opened").into(),
        }
    }
}

/// Brings what is loaded up to date with the project's movie.
fn load(waker: &Waker, p: &Project, s: &mut MovieState) -> Result<Info, Missing> {
    let Some(movie) = &p.movie else {
        s.loaded = None;
        return Err(Missing::NoMovie);
    };
    let path = PathBuf::from(&movie.path);
    if s.loaded.as_ref().is_some_and(|l| l.path != path) {
        s.loaded = None;
    }
    let Some(tools) = s.tools.get_or_insert_with(Tools::find).clone() else {
        return Err(Missing::NoTools);
    };
    if !path.is_file() {
        s.loaded = None;
        return Err(Missing::NoFile);
    }
    let loaded = s.loaded.get_or_insert_with(|| {
        let info = Arc::new(OnceLock::new());
        let (theirs, waker) = (info.clone(), waker.clone());
        let (tools, path_) = (tools.clone(), path.clone());
        let _ = std::thread::Builder::new()
            .name("movie-probe".into())
            .spawn(move || {
                let _ = theirs.set(movie_decode::probe(&tools, &path_));
                waker.wake();
            });
        Loaded {
            path: path.clone(),
            info,
            decoder: None,
            picture: None,
            serial: 0,
            thumbs: None,
        }
    });
    match loaded.info.get() {
        None => Err(Missing::Reading),
        Some(None) => Err(Missing::Unreadable),
        Some(Some(info)) => Ok(*info),
    }
}

/// What another view needs to draw the movie, once it has been read.
pub(crate) fn ready(waker: &Waker, p: &Project, s: &mut MovieState) -> Option<(Info, Tools)> {
    let info = load(waker, p, s).ok()?;
    let tools = s.tools.as_ref()?.clone()?;
    Some((info, tools))
}

/// Asks for the picture at movie time `at` and takes the newest one.
fn follow(ctx: &Context, s: &mut MovieState, info: Info, at: f64) {
    let (Some(loaded), Some(Some(tools))) = (s.loaded.as_mut(), s.tools.as_ref()) else {
        return;
    };
    let decoder = loaded.decoder.get_or_insert_with(|| {
        let ctx = ctx.clone();
        Decoder::new(tools.clone(), loaded.path.clone(), info, move || {
            ctx.request_repaint()
        })
    });
    if (0.0..info.seconds).contains(&at) {
        decoder.want(at);
    }
    let (serial, frame) = decoder.frame();
    if let Some(frame) = frame.filter(|_| serial != loaded.serial) {
        loaded.serial = serial;
        loaded.picture = Some(Picture::new(texture(ctx, "movie-frame", &frame)));
    }
}

/// `hh:mm:ss:ff` of `seconds` at `fps`, with a minus sign before the movie starts.
fn timecode(seconds: f64, fps: f64) -> String {
    let sign = if seconds < 0.0 { "-" } else { "" };
    let per_second = (fps.round() as u64).max(1);
    let frames = (seconds.abs() * fps + 1e-6).floor() as u64;
    let secs = frames / per_second;
    format!(
        "{sign}{:02}:{:02}:{:02}:{:02}",
        secs / 3600,
        secs / 60 % 60,
        secs % 60,
        frames % per_second
    )
}

/// The picture at the playhead, black outside the movie, fitted into `area`.
fn draw_picture(ui: &Ui, s: &MovieState, info: Info, at: f64, area: Rect) {
    let g = ui.painter_at(area);
    g.rect_filled(area, 0.0, Color32::BLACK);
    let picture = s.loaded.as_ref().and_then(|l| l.picture.as_ref());
    let picture = picture.and_then(|p| p.get::<TextureHandle>());
    let Some(picture) = picture.filter(|_| (0.0..info.seconds).contains(&at)) else {
        return;
    };
    let size = picture.size_vec2();
    let scale = (area.width() / size.x).min(area.height() / size.y);
    let rect = Rect::from_center_size(area.center(), size * scale);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    g.image(picture.id(), rect, uv, Color32::WHITE);
}

/// The Open / Remove / Try Again row under a picture or a message.
fn buttons(ui: &mut Ui, p: &mut Project, s: &mut UiState, missing: Option<&Missing>) {
    let label = if p.movie.is_some() {
        tr("Open Another Movie…")
    } else {
        tr("Open Movie…")
    };
    if ui.button(label).clicked() {
        crate::menus::apply("Open Movie…", p, s);
    }
    if p.movie.is_some() && ui.button(tr("Remove Movie")).clicked() {
        crate::menus::apply("Remove Movie", p, s);
    }
    if matches!(missing, Some(Missing::NoTools | Missing::Unreadable))
        && ui.button(tr("Try Again")).clicked()
    {
        s.movie.tools = None;
        s.movie.loaded = None;
    }
}

/// "Movie Start": where in the song the first picture shows.
fn start_control(ui: &mut Ui, p: &mut Project) {
    let Some(movie) = p.movie.as_mut() else {
        return;
    };
    ui.label(egui::RichText::new(tr("Movie Start")).color(TEXT_DIM));
    ui.add(
        egui::DragValue::new(&mut movie.start_secs)
            .range(-MAX_START..=MAX_START)
            .speed(0.04)
            .fixed_decimals(2)
            .suffix(" s"),
    );
}

fn contents(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let ctx = ui.ctx().clone();
    let info = match load(&ctx.waker(), p, &mut s.movie) {
        Ok(info) => info,
        Err(missing) => {
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.label(egui::RichText::new(missing.text(p.movie.as_ref())).color(TEXT_DIM));
                ui.add_space(8.0);
            });
            ui.horizontal_wrapped(|ui| buttons(ui, p, s, Some(&missing)));
            return;
        }
    };
    let Some(movie) = p.movie.clone() else {
        return;
    };
    let at = movie::movie_time(p, &movie);
    follow(&ctx, &mut s.movie, info, at);
    let room = ui.available_size();
    let height = (room.y - 58.0).max(90.0);
    let (area, _) = ui.allocate_exact_size(vec2(room.x, height), Sense::hover());
    draw_picture(ui, &s.movie, info, at, area);
    let mut shown = at.clamp(0.0, info.seconds);
    ui.horizontal(|ui| {
        ui.monospace(timecode(at, info.fps));
        ui.spacing_mut().slider_width = (ui.available_width() - 20.0).max(60.0);
        let slider = egui::Slider::new(&mut shown, 0.0..=info.seconds).show_value(false);
        if ui.add(slider).changed() {
            movie::seek(p, shown);
        }
    });
    ui.horizontal(|ui| {
        start_control(ui, p);
        buttons(ui, p, s, None);
    });
}

/// The filmstrip: pictures along the movie, the playhead over them; a click moves it there.
fn filmstrip(ui: &mut Ui, p: &mut Project, s: &mut MovieState, info: Info, at: f64, area: Rect) {
    let ctx = ui.ctx().clone();
    let (Some(loaded), Some(Some(tools))) = (s.loaded.as_mut(), s.tools.as_ref()) else {
        return;
    };
    let thumbs = loaded
        .thumbs
        .get_or_insert_with(|| strip(&ctx.waker(), tools, &loaded.path, info));
    {
        let made = thumbs.made.lock().unwrap_or_else(|e| e.into_inner());
        for frame in made.iter().skip(thumbs.textures.len()) {
            let name = format!("movie-thumb-{}", thumbs.textures.len());
            thumbs
                .textures
                .push((Picture::new(texture(&ctx, &name, frame)), frame.seconds));
        }
    }
    let resp = ui.interact(area, Id::unique("filmstrip"), Sense::click_and_drag());
    let g = ui.painter_at(area);
    g.rect_filled(area, 3.0, Color32::from_rgb(0x1c, 0x1c, 0x1e));
    let x_of = |t: f64| area.left() + (t / info.seconds) as f32 * area.width();
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let cell = area.width() / THUMBS as f32;
    for (picture, seconds) in &thumbs.textures {
        let Some(picture) = picture.get::<TextureHandle>() else {
            continue;
        };
        let size = picture.size_vec2();
        let scale = (cell / size.x).min(area.height() / size.y);
        let at = pos2(x_of(*seconds), area.center().y - size.y * scale / 2.0);
        g.image(
            picture.id(),
            Rect::from_min_size(at, size * scale),
            uv,
            Color32::WHITE,
        );
    }
    g.rect_stroke(area, 3.0, Stroke::new(1.0, TEXT_DIM), StrokeKind::Inside);
    if (0.0..=info.seconds).contains(&at) {
        let x = x_of(at);
        g.line_segment(
            [pos2(x, area.top()), pos2(x, area.bottom())],
            Stroke::new(1.5, PLAYHEAD),
        );
    }
    if resp.clicked() || resp.dragged() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let t = f64::from((pt.x - area.left()) / area.width()).clamp(0.0, 1.0);
            movie::seek(p, t * info.seconds);
        }
    }
}

/// The Movie pane (View > Show Movie): the picture at the playhead beside the filmstrip.
pub(crate) fn pane(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let ctx = ui.ctx().clone();
    let area = ui.max_rect().shrink(8.0);
    let info = match load(&ctx.waker(), p, &mut s.movie) {
        Ok(info) => info,
        Err(missing) => {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.3).max(8.0));
                ui.label(egui::RichText::new(missing.text(p.movie.as_ref())).color(TEXT_DIM));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() / 2.0 - 90.0).max(0.0));
                    buttons(ui, p, s, Some(&missing));
                });
            });
            return;
        }
    };
    let Some(movie) = p.movie.clone() else {
        return;
    };
    let at = movie::movie_time(p, &movie);
    follow(&ctx, &mut s.movie, info, at);
    let side = (area.height() * 16.0 / 9.0).min(area.width() * 0.4);
    let left = Rect::from_min_size(area.min, vec2(side, area.height()));
    draw_picture(ui, &s.movie, info, at, left);
    let right = Rect::from_min_max(pos2(left.right() + 10.0, area.top()), area.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(right).id_salt("strip"));
    child.horizontal(|ui| {
        let name = std::path::Path::new(&movie.path).file_name();
        ui.colored_label(TEXT, name.unwrap_or_default().to_string_lossy());
        ui.monospace(timecode(at, info.fps));
        start_control(ui, p);
        buttons(ui, p, s, None);
    });
    let top = child.min_rect().bottom() + 6.0;
    let film = Rect::from_min_max(
        pos2(right.left(), top),
        pos2(right.right(), (top + 84.0).min(right.bottom())),
    );
    filmstrip(&mut child, p, &mut s.movie, info, at, film);
}

/// Once a frame: the Open Movie dialog and the Video window.
pub(crate) fn show(ctx: &Context, p: &mut Project, s: &mut UiState) {
    if std::mem::take(&mut s.movie.pick) {
        let picked = rfd::FileDialog::new()
            .add_filter(tr("Movie"), &movie::EXTENSIONS)
            .pick_file();
        if let Some(path) = picked {
            s.status = Some(movie::open(p, &path));
            // As in Logic, the movie opens in its window.
            if p.movie.is_some() {
                s.movie.open_window();
                s.movie.loaded = None;
                s.movie.tools = None;
            }
        }
    }
    crate::movie_jobs::run_asked(p, s);
    if !s.movie.track_shown {
        s.movie.strip = None;
    }
    if !s.movie.window {
        // Nothing shows the movie any more: stop its ffmpeg.
        if !s.movie.track_shown && !crate::editor_pane::docked(s, crate::editor_pane::Pane::Movie) {
            s.movie.loaded = None;
        }
        return;
    }
    let id = Id::unique("video_window");
    if std::mem::take(&mut s.movie.raise) {
        ctx.move_to_top(LayerId::new(Order::Middle, id));
    }
    let mut open = true;
    egui::Window::new(tr("Video"))
        .id(id)
        .open(&mut open)
        .default_size(vec2(480.0, 340.0))
        .show(ctx, |ui| contents(ui, p, s));
    s.movie.window = open;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn timecode_counts_frames() {
        assert_eq!(timecode(0.0, 25.0), "00:00:00:00");
        assert_eq!(timecode(3661.2, 25.0), "01:01:01:05");
        assert_eq!(timecode(-1.0, 30.0), "-00:00:01:00");
    }

    /// The window and the pane draw with no movie, a missing one and, when ffmpeg is here,
    /// a real one, whose picture follows the playhead.
    #[test]
    fn the_window_and_the_pane_show_the_movie_at_the_playhead() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        s.movie.open_window();
        let mut h = crate::ui_test::Harness::new(1100.0, 700.0);
        let frame = |p: &mut Project, s: &mut UiState, ui: &mut Ui| {
            egui::Panel::bottom("b")
                .exact_size(300.0)
                .show(ui, |ui| pane(ui, p, s));
            show(ui.ctx(), p, s);
        };
        h.settle(|ui| frame(&mut p, &mut s, ui));
        let dir = tempfile::tempdir().unwrap();
        p.movie = Some(MovieRef {
            path: dir.path().join("gone.mov").to_string_lossy().into_owned(),
            start_secs: 0.0,
        });
        h.settle(|ui| frame(&mut p, &mut s, ui));
        let Some((_, path)) = movie_decode::tests::test_movie(dir.path()) else {
            eprintln!("skipped: no ffmpeg on this computer");
            return;
        };
        assert_eq!(movie::open(&mut p, &path), "Movie: test movie.avi");
        p.tempo = 120.0;
        p.position_beats = 2.0;
        let started = Instant::now();
        let ready = |s: &UiState| {
            s.movie.loaded.as_ref().is_some_and(|l| {
                l.picture.is_some() && l.thumbs.as_ref().is_some_and(|t| t.textures.len() > 3)
            })
        };
        while !ready(&s) {
            assert!(started.elapsed() < Duration::from_secs(30), "no pictures");
            h.settle(|ui| frame(&mut p, &mut s, ui));
            std::thread::sleep(Duration::from_millis(10));
        }
        // Closing the window and the pane lets the decoder go.
        s.movie.window = false;
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.movie.loaded.is_none());
    }
}
