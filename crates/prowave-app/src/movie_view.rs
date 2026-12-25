//! The interface of [`prowave_studio::movie_view`].
pub(crate) use prowave_studio::movie_view::*;

use crate::egui_edge::ContextWaker;
use crate::i18n::tr;
use crate::model::Project;
use crate::movie::{self, MAX_START};
use crate::movie_decode::{Frame, Info};
use crate::picture::Picture;
use crate::widgets::{TEXT, TEXT_DIM};
use crate::UiState;
use egui::{
    pos2, vec2, Color32, ColorImage, Context, Id, LayerId, Order, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui,
};

const PLAYHEAD: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);

fn texture(ctx: &Context, name: &str, frame: &Frame) -> TextureHandle {
    let size = [frame.size.0, frame.size.1];
    let image = ColorImage::from_rgb(size, &frame.rgb);
    ctx.load_texture(name, image, TextureOptions::LINEAR)
}

/// Asks for the picture at movie time `at` and takes the newest one.
fn follow(ctx: &Context, s: &mut MovieState, info: Info, at: f64) {
    s.follow(&ctx.waker(), info, at, |frame| {
        Picture::new(texture(ctx, "movie-frame", frame))
    });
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
    if missing.is_some_and(Missing::can_retry) && ui.button(tr("Try Again")).clicked() {
        s.movie.retry();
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
    let upload =
        |i: usize, frame: &Frame| Picture::new(texture(&ctx, &format!("movie-thumb-{i}"), frame));
    let Some(thumbs) = s.filmstrip(&ctx.waker(), info, upload) else {
        return;
    };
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
        let ask = prowave_studio::file_dialog::FileAsk::OpenMovie;
        if let Some(path) = crate::file_commands::pick(ask, p) {
            prowave_studio::movie_view::picked(p, s, &path);
        }
    }
    crate::movie_jobs::run_asked(p, s);
    if !s.movie.track_shown {
        s.movie.strip = None;
    }
    if !s.movie.window {
        // Nothing shows the movie any more: stop its ffmpeg.
        let docked = crate::editor_pane::docked(s, crate::editor_pane::Pane::Movie);
        s.movie.let_go_unshown(docked);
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
    use crate::movie::MovieRef;
    use crate::movie_decode;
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
        let Some((_, path)) = movie_decode::test_support::test_movie(dir.path()) else {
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
