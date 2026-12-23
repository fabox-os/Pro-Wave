//! What the View menu shows or hides in the Tracks area: the track headers, the ruler, the
//! grid, the markers in the ruler and the advanced tools.
use crate::egui_edge::ToColor32;
use crate::global_tracks::Shown;
use crate::menu_features::Feature;
use crate::model::Project;
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Ui};

#[derive(Debug)]
pub struct ViewOptions {
    pub track_header: bool,
    pub ruler: bool,
    /// The bar and beat lines behind the regions.
    pub grid: bool,
    /// Marker flags in the ruler.
    pub markers: bool,
    /// The automation, Flex, second tool, drag mode and waveform zoom controls of the
    /// Tracks toolbar.
    pub advanced_tools: bool,
    /// The global tracks View > Show Global Tracks hid, to bring back.
    pub(crate) hidden_globals: Option<Shown>,
    /// The global tracks Show Single Global Track put away.
    pub(crate) single_global: Option<Shown>,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            track_header: true,
            ruler: true,
            grid: true,
            markers: true,
            advanced_tools: true,
            hidden_globals: None,
            single_global: None,
        }
    }
}

/// The entries run here.
const LABELS: &[&str] = &[
    "Show Track Header",
    "Show Ruler",
    "Show Grid",
    "Show Markers",
    "Show Advanced Tools",
];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked,
    apply,
    ..Feature::NONE
};

fn flag<'a>(o: &'a mut ViewOptions, label: &str) -> Option<&'a mut bool> {
    Some(match label {
        "Show Track Header" => &mut o.track_header,
        "Show Ruler" => &mut o.ruler,
        "Show Grid" => &mut o.grid,
        "Show Markers" => &mut o.markers,
        "Show Advanced Tools" => &mut o.advanced_tools,
        _ => return None,
    })
}

fn checked(label: &str, _: &Project, s: &UiState) -> bool {
    let o = &s.view;
    match label {
        "Show Track Header" => o.track_header,
        "Show Ruler" => o.ruler,
        "Show Grid" => o.grid,
        "Show Markers" => o.markers,
        "Show Advanced Tools" => o.advanced_tools,
        _ => false,
    }
}

fn apply(label: &str, _: &mut Project, s: &mut UiState) {
    if let Some(on) = flag(&mut s.view, label) {
        *on = !*on;
    }
}

/// Height of a marker flag in the ruler.
const FLAG_H: f32 = 11.0;

/// Draws the markers as flags along the bottom of the ruler; a click on one puts the playhead
/// there.
pub(crate) fn ruler_markers(
    ui: &Ui,
    g: &Painter,
    p: &mut Project,
    ruler: Rect,
    x_of: impl Fn(f64) -> f32,
) {
    let mut go = None;
    for (i, m) in p.markers.iter().enumerate() {
        let x = x_of(m.beat);
        if x > ruler.right() {
            break;
        }
        // Up to the next marker at most, so that flags never cover one another.
        let next = p.markers.get(i + 1).map_or(f32::INFINITY, |n| x_of(n.beat));
        let text = g.layout_no_wrap(m.name.clone(), FontId::proportional(9.0), Color32::WHITE);
        let width = (text.size().x + 8.0).min(next - x - 1.0).max(3.0);
        let flag = Rect::from_min_size(pos2(x, ruler.bottom() - FLAG_H), vec2(width, FLAG_H));
        if flag.right() < ruler.left() {
            continue;
        }
        let resp = ui.interact(
            flag.intersect(ruler),
            egui::Id::unique(("ruler_marker", i)),
            Sense::click(),
        );
        g.rect_filled(flag, 2.0, m.color.color32());
        g.with_clip_rect(flag.intersect(ruler)).text(
            pos2(flag.left() + 4.0, flag.center().y),
            Align2::LEFT_CENTER,
            &m.name,
            FontId::proportional(9.0),
            Color32::WHITE,
        );
        if resp.clicked() {
            go = Some(m.beat);
        }
    }
    if let Some(beat) = go {
        p.position_beats = beat;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;

    /// Where the playhead goes on a click at `at` in the Tracks area, shown with `options`.
    fn clicked(at: egui::Pos2, options: impl Fn(&mut ViewOptions)) -> f64 {
        let (mut p, mut s) = (Project::empty(), UiState::new());
        options(&mut s.view);
        p.add_marker(8.0);
        let meters = crate::mixer::Meters::default();
        let mut h = Harness::new(1600.0, 900.0);
        let mut run = |ui: &mut Ui| crate::tracks_area::show(ui, &mut p, &mut s, &meters);
        h.settle(&mut run);
        h.click(at, &mut run);
        p.position_beats
    }

    #[test]
    fn the_ruler_the_headers_and_the_marker_flags_go_when_switched_off() {
        // The ruler is below the toolbar (30 points) and right of the headers (340); a bar
        // is 62 points. Its lower half locates.
        let ruler = pos2(440.0, 50.0);
        assert!((clicked(ruler, |_| {}) - 100.0 / 15.5).abs() < 1e-3);
        assert_eq!(clicked(ruler, |o| o.ruler = false), 0.0);
        // Without the headers the ruler starts at the left edge.
        let moved = clicked(ruler, |o| o.track_header = false);
        assert!((moved - 440.0 / 15.5).abs() < 1e-3, "{moved}");
        // The marker's flag at bar 3 puts the playhead on the marker exactly.
        let flag = pos2(340.0 + 124.0 + 6.0, 50.0);
        assert_eq!(clicked(flag, |_| {}), 8.0);
        assert!(clicked(flag, |o| o.markers = false) > 8.1);
    }

    #[test]
    fn each_entry_switches_its_own_option() {
        let (mut p, mut s) = (Project::empty(), UiState::new());
        for label in LABELS {
            assert!((FEATURE.checked)(label, &p, &s), "{label} starts on");
            (FEATURE.apply)(label, &mut p, &mut s);
            assert!(!(FEATURE.checked)(label, &p, &s), "{label}");
        }
        let o = &s.view;
        assert!(!(o.track_header || o.ruler || o.grid || o.markers || o.advanced_tools));
    }
}
