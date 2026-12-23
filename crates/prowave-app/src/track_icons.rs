//! Track icons drawn with egui: the art is in the studio (`prowave_studio::track_art`), and
//! the gradients come from per-vertex mesh colours.

use crate::rgb::Rgb;
use egui::{epaint::Mesh, pos2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
pub(crate) use prowave_document::track_icons::*;
use prowave_studio::track_art::{self, Ink};

use crate::egui_edge::ToColor32;

/// Width (points) of the hairline drawn around gradient meshes: egui does not anti-alias mesh
/// edges, so without it shapes look jagged; the feathered stroke smooths them.
const EDGE_AA: f32 = 0.75;

struct Brush<'a>(&'a Painter);

fn at((x, y): (f32, f32)) -> Pos2 {
    pos2(x, y)
}

fn points(pts: &[(f32, f32)]) -> Vec<Pos2> {
    pts.iter().map(|&p| at(p)).collect()
}

impl Ink for Brush<'_> {
    fn shaded(&mut self, pts: &[(f32, f32)], top: Rgb, bottom: Rgb) {
        let (top, bottom) = (top.color32(), bottom.color32());
        let (ymin, ymax) = pts
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        let col = |y: f32| {
            let t = (y - ymin) / (ymax - ymin).max(1e-3);
            top.lerp_to_gamma(bottom, t.clamp(0.0, 1.0))
        };
        let (cx, cy) = pts.iter().fold((0.0, 0.0), |(a, b), p| (a + p.0, b + p.1));
        let (cx, cy) = (cx / pts.len() as f32, cy / pts.len() as f32);
        let mut m = Mesh::default();
        m.colored_vertex(pos2(cx, cy), col(cy));
        for &(x, y) in pts {
            m.colored_vertex(pos2(x, y), col(y));
        }
        let n = pts.len() as u32;
        for i in 0..n {
            m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        self.0.add(Shape::mesh(m));
        self.0.add(Shape::closed_line(
            points(pts),
            Stroke::new(EDGE_AA, top.lerp_to_gamma(bottom, 0.5)),
        ));
    }

    fn flat(&mut self, pts: &[(f32, f32)], colour: Rgb) {
        // egui anti-aliases convex polygons.
        self.0.add(Shape::convex_polygon(
            points(pts),
            colour.color32(),
            Stroke::NONE,
        ));
    }

    fn tile(&mut self, min: (f32, f32), max: (f32, f32), radius: f32, colour: Rgb) {
        let r = Rect::from_min_max(at(min), at(max));
        self.0.rect_filled(r, radius, colour.color32());
    }

    fn frame(&mut self, min: (f32, f32), max: (f32, f32), radius: f32, width: f32, colour: Rgb) {
        let r = Rect::from_min_max(at(min), at(max));
        let stroke = Stroke::new(width, colour.color32());
        self.0.rect_stroke(r, radius, stroke, StrokeKind::Middle);
    }

    fn radial(&mut self, spot: (f32, f32), ring: &[(f32, f32)], inner: Rgb, outer: Rgb) {
        let (inner, outer): (Color32, Color32) = (inner.color32(), outer.color32());
        let mut m = Mesh::default();
        m.colored_vertex(at(spot), inner);
        let n = ring.len() as u32;
        for &p in ring {
            m.colored_vertex(at(p), outer);
        }
        for i in 0..n {
            m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        self.0.add(Shape::mesh(m));
        self.0.add(Shape::closed_line(
            points(ring),
            Stroke::new(EDGE_AA, outer),
        ));
    }

    fn sideways(&mut self, xs: [f32; 3], (y0, y1): (f32, f32), colours: [Rgb; 3]) {
        let mut m = Mesh::default();
        for (x, c) in xs.into_iter().zip(colours) {
            m.colored_vertex(pos2(x, y0), c.color32());
            m.colored_vertex(pos2(x, y1), c.color32());
        }
        for i in 0..2u32 {
            let a = i * 2;
            m.add_triangle(a, a + 1, a + 2);
            m.add_triangle(a + 1, a + 3, a + 2);
        }
        self.0.add(Shape::mesh(m));
    }

    fn stroke(&mut self, pts: &[(f32, f32)], width: f32, colour: Rgb) {
        self.0.add(Shape::line(
            points(pts),
            Stroke::new(width, colour.color32()),
        ));
    }
}

/// Draws a track icon scaled to `r`.
pub fn draw_icon(g: &Painter, r: Rect, kind: IconKind) {
    let c = r.center();
    let side = r.width().min(r.height());
    track_art::draw(&mut Brush(g), (c.x, c.y), side, kind);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Project;

    #[test]
    fn demo_tracks_get_the_expected_icons() {
        let p = Project::demo();
        let kinds: Vec<IconKind> = p.tracks.iter().map(icon_kind).collect();
        assert_eq!(
            kinds,
            vec![
                IconKind::WoodKeys,
                IconKind::Piano,
                IconKind::Synth,
                IconKind::DrummerTile,
                IconKind::Bass,
                IconKind::Mic
            ]
        );
    }

    #[test]
    fn aux_and_folder_tracks_have_their_own_icons() {
        use crate::model::{Track, TrackKind};
        // Not the note tile, whatever the name or patch category says.
        let mut aux = Track::new("Piano Reverb", TrackKind::Aux);
        aux.category = Some("Piano");
        assert_eq!(track_icon(&aux), IconKind::Aux);
        assert_eq!(
            track_icon(&Track::new("Drums", TrackKind::Folder)),
            IconKind::Folder
        );
    }

    #[test]
    fn instrument_tracks_without_a_patch_show_the_note_tile() {
        let mut p = Project::demo();
        // No Library patch loaded: the generic tile, even with an instrument-like name.
        assert_eq!(track_icon(&p.tracks[0]), IconKind::Note);
        assert_eq!(track_icon(&p.tracks[1]), IconKind::Note);
        // Drummer and audio tracks keep their own icons.
        assert_eq!(track_icon(&p.tracks[3]), IconKind::DrummerTile);
        assert_eq!(track_icon(&p.tracks[5]), IconKind::Mic);
        // Loading a patch shows its instrument.
        p.tracks[1].category = Some("Piano");
        assert_eq!(track_icon(&p.tracks[1]), IconKind::Piano);
    }
}
