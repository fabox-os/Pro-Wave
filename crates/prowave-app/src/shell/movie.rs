//! The movie on screen: the Video window (the picture at the playhead) and the Movie pane
//! (View > Show Movie, a filmstrip beside it), what they keep up to date after each tick, and
//! the jobs of File > Movie. What is decoded and done is the studio's, as in the egui app.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    canvas, div, App, Context, Corners, Div, InteractiveElement, ParentElement, RenderImage,
    Styled, Window,
};
use prowave_studio::editor_pane::{self, Pane};
use prowave_studio::movie::{self, MAX_START};
use prowave_studio::movie_decode::{Frame, Info};
use prowave_studio::movie_jobs::{self, Kind};
use prowave_studio::movie_view::{self, timecode, Missing, MovieState, THUMBS};
use prowave_studio::picture::Picture;
use prowave_ui_kit::{dp, hex, Button, DragValue, Edit, Pad, PadEvent, Slider, Taper};

use super::canvas::{Area, Canvas, BLACK};
use super::choices::say;
use super::{Look, Shell};

/// The id of the Video window's panel.
const WINDOW: &str = "video";
/// The height of the filmstrip.
const FILM_H: f32 = 84.0;

/// The picture as the renderer takes it: blue, green, red, alpha.
pub(super) fn image_of(frame: &Frame) -> Option<Arc<RenderImage>> {
    let (w, h) = frame.size;
    let mut bgra = Vec::with_capacity(w * h * 4);
    for rgb in frame.rgb.as_chunks::<3>().0 {
        bgra.extend_from_slice(&[rgb[2], rgb[1], rgb[0], 255]);
    }
    let buffer = image::RgbaImage::from_raw(u32::try_from(w).ok()?, u32::try_from(h).ok()?, bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// The renderer's image behind a picture made with [`image_of`].
pub(super) fn image_in(picture: &Picture) -> Option<&Arc<RenderImage>> {
    picture.get::<Option<Arc<RenderImage>>>()?.as_ref()
}

fn uploaded(frame: &Frame) -> Picture {
    Picture::new(image_of(frame))
}

/// The images the Video window and the Movie pane have on the graphics card.
fn images(s: &MovieState) -> Vec<Arc<RenderImage>> {
    let Some(loaded) = &s.loaded else {
        return Vec::new();
    };
    let thumbs = loaded.thumbs.iter().flat_map(|t| &t.textures);
    let pictures = loaded.picture.iter().chain(thumbs.map(|(p, _)| p));
    pictures.filter_map(image_in).cloned().collect()
}

impl Shell {
    /// After a tick: starts what File > Movie asked for, feeds the views of the movie that
    /// are shown and frees what none of them draws any more.
    pub(super) fn follow_movie(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_movie_job(window, cx);
        let waker = self.waker();
        let docked = editor_pane::docked(&self.session.ui, Pane::Movie);
        let (p, s) = (&self.session.project, &mut self.session.ui);
        s.movie.let_go_unshown(docked);
        if s.movie.window || docked {
            let read = movie_view::load(&waker, p, &mut s.movie);
            if let (Ok(info), Some(found)) = (read, p.movie.as_ref()) {
                let at = movie::movie_time(p, found);
                s.movie.follow(&waker, info, at, uploaded);
                if docked {
                    s.movie.filmstrip(&waker, info, |_, frame| uploaded(frame));
                }
            }
        }
        let raise = std::mem::take(&mut s.movie.raise);
        let now = images(&s.movie);
        for old in std::mem::replace(&mut self.movie_images, now) {
            if !self.movie_images.iter().any(|i| Arc::ptr_eq(i, &old)) {
                cx.drop_image(old, Some(window));
            }
        }
        if raise {
            self.panels
                .update(cx, |panels, cx| panels.front_of(WINDOW, window, cx));
        }
    }

    /// Import Audio from Movie, Detect Cuts and Export Audio to Movie, which asks for its
    /// file first.
    fn run_movie_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking {
            return;
        }
        let (p, s) = (&self.session.project, &mut self.session.ui);
        let Some(kind) = s.movie.ask.take() else {
            return;
        };
        if kind != Kind::Export {
            movie_jobs::start(p, s, kind, None);
            // The next tick looks for its answer.
            self.schedule(Duration::ZERO, window, cx);
        } else if let Some(spec) = movie_jobs::export_dialog(p) {
            self.pick_then(spec, window, cx, |shell, path, _, _| {
                movie_jobs::export_to(&shell.session.project, &mut shell.session.ui, path);
            });
        }
    }

    /// Moves the playhead to `seconds` of the movie.
    fn seek_movie(&mut self, seconds: f64, window: &mut Window, cx: &mut Context<Self>) {
        movie::seek(&mut self.session.project, seconds);
        self.tick(window, cx);
    }

    /// "Movie Start" being dragged or typed: one undo step.
    fn movie_start(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        match edit {
            Edit::Begin => self.driver.dragging = true,
            Edit::Change(value) => {
                if let Some(movie) = self.session.project.movie.as_mut() {
                    movie.start_secs = f64::from(value).clamp(-MAX_START, MAX_START);
                }
                self.tick(window, cx);
            }
            Edit::End => {
                self.driver.dragging = false;
                self.acted(window, cx);
            }
        }
    }

    fn filmstrip_pointer(
        &mut self,
        event: PadEvent,
        (width, seconds): (f32, f64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PadEvent::Down { at, .. } | PadEvent::Drag { at, .. } => {
                let part = f64::from(at.0 / width.max(1.0)).clamp(0.0, 1.0);
                self.seek_movie(part * seconds, window, cx);
            }
            PadEvent::Up { .. } => self.acted(window, cx),
            PadEvent::Secondary { .. } => {}
        }
    }
}

/// The picture at the playhead, black outside the movie, fitted into `width` by `height`.
fn picture(look: &Look, info: Info, at: f64, (width, height): (f32, f32)) -> Div {
    let loaded = look.view().movie.loaded.as_ref();
    let image = loaded
        .and_then(|l| l.picture.as_ref())
        .and_then(image_in)
        .filter(|_| (0.0..info.seconds).contains(&at))
        .cloned();
    let painted = canvas(
        |_, _, _| (),
        move |bounds, (), window: &mut Window, cx: &mut App| {
            let mut c = Canvas::new(window, cx, bounds.origin);
            c.rect(Area::new(0.0, 0.0, width, height), BLACK);
            let Some(image) = image else {
                return;
            };
            let size = image.size(0);
            let (w, h) = (i32::from(size.width) as f32, i32::from(size.height) as f32);
            let scale = (width / w).min(height / h);
            let (w, h) = (w * scale, h * scale);
            let fitted = c.bounds(Area::new((width - w) / 2.0, (height - h) / 2.0, w, h));
            // A picture that cannot be drawn is only left out.
            let _ = c
                .window
                .paint_image(fitted, fitted, Corners::default(), image, 0, false);
        },
    )
    .size_full();
    div()
        .debug_selector(|| "movie-picture".to_string())
        .flex_shrink_0()
        .w(dp(width))
        .h(dp(height))
        .child(painted)
}

fn button(id: &'static str, label: &str) -> Button {
    Button::new(id)
        .text(say(label))
        .height(20.0)
        .min_width(56.0)
}

/// The Open, Remove and Try Again buttons under a picture or a message.
fn buttons(look: &Look, missing: Option<&Missing>) -> Div {
    let has = look.project().movie.is_some();
    let label = if has {
        "Open Another Movie…"
    } else {
        "Open Movie…"
    };
    let open = button("movie-open", label)
        .on_click(look.on_shell(|shell, window, cx| shell.pick("Open Movie…", window, cx)));
    let remove = has.then(|| {
        button("movie-remove", "Remove Movie")
            .on_click(look.on_shell(|shell, window, cx| shell.pick("Remove Movie", window, cx)))
    });
    let retry = missing
        .is_some_and(Missing::can_retry)
        .then(|| button("movie-retry", "Try Again").on_click(look.act(|s| s.ui.movie.retry())));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(dp(8.0))
        .child(open)
        .children(remove)
        .children(retry)
}

/// "Movie Start": where in the song the first picture shows.
fn start_control(look: &Look) -> Option<Div> {
    let start = look.project().movie.as_ref()?.start_secs;
    let shell = look.shell.clone();
    let max = MAX_START as f32;
    let drag = DragValue::new("movie-start", start as f32, -max, max, 0.04)
        .step(0.01)
        .typed()
        .width(76.0)
        .label(say("Movie Start"))
        .format(|v| format!("{v:.2} s"))
        .on_edit(move |&edit, window, cx| {
            shell.update(cx, |shell, cx| shell.movie_start(edit, window, cx));
        });
    let caption = div()
        .text_color(look.theme.text_dim)
        .child(say("Movie Start"));
    Some(
        div()
            .flex()
            .items_center()
            .gap(dp(6.0))
            .child(caption)
            .child(drag),
    )
}

/// The message in place of the picture, over the buttons that can help.
fn missing_view(look: &Look, missing: &Missing) -> Div {
    let text = missing.text(look.project().movie.as_ref());
    div()
        .debug_selector(|| "movie-missing".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .gap(dp(8.0))
        .px(dp(16.0))
        .child(
            div()
                .text_color(look.theme.text_dim)
                .text_center()
                .child(text),
        )
        .child(buttons(look, Some(missing)))
}

/// The position of the playhead in the movie, when there is one to show.
fn playhead(look: &Look) -> Result<(Info, f64), Missing> {
    let p = look.project();
    let info = movie_view::status(p, &look.view().movie)?;
    let movie = p.movie.as_ref().ok_or(Missing::NoMovie)?;
    Ok((info, movie::movie_time(p, movie)))
}

/// The content of the Video window, `width` by `height` points.
pub(super) fn window(look: &Look, (width, height): (f32, f32)) -> Div {
    let body = div().flex().flex_col().size_full().gap(dp(6.0)).p(dp(8.0));
    let (info, at) = match playhead(look) {
        Ok(found) => found,
        Err(missing) => return body.child(missing_view(look, &missing)),
    };
    let across = (width - 16.0).max(60.0);
    let seek = look.shell.clone();
    let slider = Slider::new(
        "video-seek",
        at.clamp(0.0, info.seconds) as f32,
        Taper::linear(0.0, info.seconds as f32),
    )
    .width((across - 96.0).max(60.0))
    .label(say("Video"))
    .on_edit(move |edit, window, cx| {
        if let &Edit::Change(seconds) = edit {
            seek.update(cx, |shell, cx| {
                shell.seek_movie(f64::from(seconds), window, cx);
            });
        }
    });
    let position = div()
        .flex()
        .items_center()
        .gap(dp(8.0))
        .child(div().w(dp(88.0)).child(timecode(at, info.fps)))
        .child(slider);
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(dp(12.0))
        .children(start_control(look))
        .child(buttons(look, None));
    body.child(picture(
        look,
        info,
        at,
        (across, (height - 100.0).max(90.0)),
    ))
    .child(position)
    .child(controls)
}

/// Pictures along the movie with the playhead over them; a press or a drag moves it there.
fn filmstrip(look: &Look, info: Info, at: f64, width: f32) -> Div {
    let pictures: Vec<(Arc<RenderImage>, f64)> = look
        .view()
        .movie
        .loaded
        .iter()
        .flat_map(|l| &l.thumbs)
        .flat_map(|t| &t.textures)
        .filter_map(|(picture, seconds)| Some((image_in(picture)?.clone(), *seconds)))
        .collect();
    let line = look.theme.text_dim;
    let painted = canvas(
        |_, _, _| (),
        move |bounds, (), window: &mut Window, cx: &mut App| {
            let mut c = Canvas::new(window, cx, bounds.origin);
            let whole = Area::new(0.0, 0.0, width, FILM_H);
            c.round(whole, 3.0, hex(0x1c1c1e));
            let x_of = |t: f64| (t / info.seconds) as f32 * width;
            let cell = width / THUMBS as f32;
            for (image, seconds) in pictures {
                let size = image.size(0);
                let (w, h) = (i32::from(size.width) as f32, i32::from(size.height) as f32);
                let scale = (cell / w).min(FILM_H / h);
                let (w, h) = (w * scale, h * scale);
                let face = c.bounds(Area::new(x_of(seconds), (FILM_H - h) / 2.0, w, h));
                // A picture that cannot be drawn is only left out.
                let _ = c
                    .window
                    .paint_image(face, face, Corners::default(), image, 0, false);
            }
            c.layer(|c| {
                c.outline(whole, 3.0, 1.0, line);
                if (0.0..=info.seconds).contains(&at) {
                    c.rect(Area::new(x_of(at), 0.0, 1.5, FILM_H), hex(0xf2f2f2));
                }
            });
        },
    )
    .size_full();
    let shell = look.shell.clone();
    let seconds = info.seconds;
    let pad = Pad::new("movie-filmstrip-pad").on_event(move |&event, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.filmstrip_pointer(event, (width, seconds), window, cx);
        });
    });
    div()
        .debug_selector(|| "movie-filmstrip".to_string())
        .relative()
        .flex_shrink_0()
        .w(dp(width))
        .h(dp(FILM_H))
        .child(painted)
        .child(pad)
}

/// The Movie pane's body: the picture beside the file's name, the controls and the filmstrip.
pub(super) fn pane(look: &Look) -> Div {
    let body = div().flex().flex_1().min_h_0().gap(dp(10.0)).p(dp(8.0));
    let (info, at) = match playhead(look) {
        Ok(found) => found,
        Err(missing) => return body.child(missing_view(look, &missing)),
    };
    let width = look.layout.main_w - 16.0;
    // The pane's height less its title, its divider and the padding.
    let height = (look.editor_h - 1.0 - look.m.piano_tab_h - 16.0).max(40.0);
    let side = (height * 16.0 / 9.0).min(width * 0.4);
    let film = (width - side - 10.0).max(120.0);
    let name = look
        .project()
        .movie
        .as_ref()
        .and_then(|m| std::path::Path::new(&m.path).file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(dp(12.0))
        .child(name)
        .child(timecode(at, info.fps))
        .children(start_control(look))
        .child(buttons(look, None));
    body.child(picture(look, info, at, (side, height))).child(
        div()
            .flex()
            .flex_col()
            .w(dp(film))
            .gap(dp(6.0))
            .child(head)
            .child(filmstrip(look, info, at, film)),
    )
}
