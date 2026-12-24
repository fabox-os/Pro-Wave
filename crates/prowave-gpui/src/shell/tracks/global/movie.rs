//! The Movie track: pictures of the movie at their places in the song. The pictures are made by
//! the studio's thread; this uploads them and draws those in view.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Corners, RenderImage, Window};
use prowave_document::i18n::tr;
use prowave_document::waker::Waker;
use prowave_studio::movie_decode::{self, Frame};
use prowave_studio::movie_track::{Lane as Cells, Strip};
use prowave_studio::movie_view;
use prowave_studio::picture::Picture;
use prowave_ui_kit::Theme;

use super::Across;
use crate::shell::canvas::{Area, Canvas};
use crate::shell::Shell;

/// The picture as the renderer takes it: blue, green, red, alpha.
fn image_of(frame: &Frame) -> Option<Arc<RenderImage>> {
    let (w, h) = frame.size;
    let mut bgra = Vec::with_capacity(w * h * 4);
    for rgb in frame.rgb.as_chunks::<3>().0 {
        bgra.extend_from_slice(&[rgb[2], rgb[1], rgb[0], 255]);
    }
    let buffer = image::RgbaImage::from_raw(u32::try_from(w).ok()?, u32::try_from(h).ok()?, bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// Frees what a picture took on the graphics card.
fn release(window: &mut Window, pictures: impl IntoIterator<Item = Picture>) {
    for picture in pictures {
        if let Some(Some(image)) = picture.get::<Option<Arc<RenderImage>>>() {
            // It was never drawn when this fails: there is nothing to free then.
            let _ = window.drop_image(image.clone());
        }
    }
}

impl Shell {
    /// Without the Movie track its pictures are let go, and without any view of the movie
    /// what was read of it, as the egui app does.
    pub(super) fn follow_movie_track(&mut self, shown: bool, window: &mut Window) {
        let movie = &mut self.session.ui.movie;
        if shown {
            return;
        }
        if let Some(mut strip) = movie.strip.take() {
            release(window, std::mem::take(&mut strip.pictures).into_values());
        }
        if !movie.window {
            movie.loaded = None;
        }
    }
}

fn hint(c: &mut Canvas, theme: Theme, area: Area, text: &str) {
    c.text(8.0, area.y + area.h / 2.0, 11.0, theme.label, tr(text));
}

pub(super) fn paint(
    shell: &mut Shell,
    c: &mut Canvas,
    theme: Theme,
    a: Across,
    area: Area,
    waker: &Waker,
) {
    let (p, s) = (&shell.session.project, &mut shell.session.ui);
    let Some(movie) = p.movie.clone() else {
        if let Some(mut strip) = s.movie.strip.take() {
            release(c.window, std::mem::take(&mut strip.pictures).into_values());
        }
        hint(c, theme, area, "No movie: click to open one");
        return;
    };
    let Some((info, tools)) = movie_view::ready(waker, p, &mut s.movie) else {
        hint(c, theme, area, "Reading the movie…");
        return;
    };
    let path = PathBuf::from(&movie.path);
    if let Some(mut old) = s.movie.strip.take_if(|t| t.path != path) {
        release(c.window, std::mem::take(&mut old.pictures).into_values());
    }
    let strip = s
        .movie
        .strip
        .get_or_insert_with(|| Strip::new(waker, tools, path, info));
    let tempo = p.tempo_map();
    let (w, h) = info.fit(movie_decode::THUMB_BOX);
    let width = (area.h - 2.0) * w as f32 / h as f32;
    let cells = Cells {
        movie: &movie,
        tempo: &tempo,
        left: 0.0,
        right: a.width,
        x_of: &|beat| a.x_of(beat),
        beat_of: &|x| a.beat_of(x),
    }
    .cells(width, info.seconds);
    let keys: Vec<i64> = cells.iter().map(|c| c.ms).collect();
    let gone = strip.update(&keys, |_, frame| Picture::new(image_of(frame)));
    release(c.window, gone);
    for cell in cells {
        let face = Area::new(
            cell.left,
            area.y + 1.0,
            cell.right - cell.left,
            area.h - 2.0,
        );
        let made = strip.pictures.get(&cell.ms);
        if let Some(Some(image)) = made.and_then(|p| p.get::<Option<Arc<RenderImage>>>()) {
            let image = image.clone();
            // A narrow cell shows the middle of its picture rather than a squeezed one.
            let whole = Area::new(face.x - (width - face.w) / 2.0, face.y, width, face.h);
            let (bounds, whole) = (c.bounds(face), c.bounds(whole));
            // A picture that cannot be drawn is only left out.
            let _ = c
                .window
                .paint_image(bounds, whole, Corners::default(), image, 0, false);
        }
        c.rect(Area::new(face.x, face.y, 1.0, face.h), theme.header_line);
    }
}
