//! View > Show Performers: who plays by themselves in the song. A row for every track with
//! Session Player regions (the Drummer) and for every Aria singer; choosing one selects its
//! region and opens its editor.
use crate::editor_pane::{self, Pane};
use crate::egui_edge::ToColor32;
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::model::{Generator, Project, TrackKind};
use crate::session_player::is_drummer;
use crate::widgets::TEXT_DIM;
use crate::{Bottom, UiState};
use egui::Ui;

const LABELS: &[&str] = &["Show Performers"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| editor_pane::docked(s, Pane::Performers),
    apply: |_, _, s| editor_pane::toggle(s, Pane::Performers),
    ..Feature::NONE
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    Drummer,
    Singer,
}

/// A performer: the track, its first region that performs, how many it has.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Performer {
    role: Role,
    track: usize,
    region: usize,
    count: usize,
}

fn performers(p: &Project) -> Vec<Performer> {
    let mut out = Vec::new();
    for (track, t) in p.tracks.iter().enumerate() {
        let found = |role: Role| -> Option<Performer> {
            let mut regions = t.regions.iter().enumerate().filter(|(_, r)| match role {
                Role::Drummer => is_drummer(r),
                // Words from a MIDI file on another track are not sung.
                Role::Singer => t.kind == TrackKind::Aria && r.aria.is_some(),
            });
            let (region, _) = regions.next()?;
            Some(Performer {
                role,
                track,
                region,
                count: 1 + regions.count(),
            })
        };
        out.extend(found(Role::Drummer));
        out.extend(found(Role::Singer));
        if t.kind == TrackKind::Drummer && !t.regions.iter().any(is_drummer) {
            out.push(Performer {
                role: Role::Drummer,
                track,
                region: usize::MAX,
                count: 0,
            });
        }
    }
    out
}

/// Selects the performer's region and shows its editor.
fn open(p: &mut Project, s: &mut UiState, who: Performer) {
    p.selected_track = who.track;
    if who.count == 0 {
        s.tracks.clear_selection();
    } else {
        s.tracks.select_only(who.track, who.region);
    }
    match who.role {
        Role::Drummer => s.bottom = Bottom::Pane(Pane::Session),
        Role::Singer => s.aria.open = true,
    }
}

pub(crate) fn draw(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let list = performers(p);
    if list.is_empty() {
        let can = crate::menus::enabled("New Drummer Region", p, s);
        if editor_pane::empty(
            ui,
            tr("No performers yet: add a Drummer region or an Aria track."),
            Some((tr("New Drummer Region"), can)),
        ) {
            crate::menus::apply("New Drummer Region", p, s);
        }
        return;
    }
    let mut chosen = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.add_space(4.0);
            for who in &list {
                let t = &p.tracks[who.track];
                let role = match who.role {
                    Role::Drummer => tr("Drummer"),
                    Role::Singer => tr("Singer"),
                };
                let style = t
                    .regions
                    .get(who.region)
                    .and_then(|r| r.generated.as_ref())
                    .and_then(|g| match &g.source {
                        Generator::Drummer(d) => Some(crate::step_editor::style_name(d.style)),
                        Generator::Pattern(_) => None,
                    });
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    let (dot, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(dot.center(), 4.0, t.color.color32());
                    if ui.selectable_label(false, &t.name).clicked() {
                        chosen = Some(*who);
                    }
                    ui.label(egui::RichText::new(role).color(TEXT_DIM));
                    if let Some(style) = style {
                        ui.label(egui::RichText::new(style).color(TEXT_DIM));
                    }
                    ui.label(
                        egui::RichText::new(trf("Regions: {}", &[&who.count])).color(TEXT_DIM),
                    );
                });
            }
        });
    if let Some(who) = chosen {
        open(p, s, who);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn performers_are_listed_and_open_their_editor() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        p.tracks.clear();
        let d = p.add_track(TrackKind::Drummer);
        assert_eq!(performers(&p)[0].count, 0, "a Drummer track with no region");
        p.add_generated_region(d, true, 1.0).unwrap();
        p.add_generated_region(d, true, 9.0).unwrap();
        let sing = p.add_track(TrackKind::Instrument);
        p.add_generated_region(sing, false, 1.0).unwrap();
        p.tracks[sing].regions[0].generated = None;
        p.tracks[sing].regions[0].aria = Some(Default::default());
        assert_eq!(performers(&p).len(), 1, "words alone make no singer");
        p.tracks[sing].kind = TrackKind::Aria;
        let list = performers(&p);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].role, list[0].count), (Role::Drummer, 2));
        assert_eq!((list[1].role, list[1].track), (Role::Singer, sing));
        open(&mut p, &mut s, list[0]);
        assert!(s.bottom == Bottom::Pane(Pane::Session));
        assert_eq!(s.tracks.selected, Some((d, 0)));
        open(&mut p, &mut s, list[1]);
        assert!(s.aria.open);
    }

    #[test]
    fn the_entry_docks_the_pane_and_draws_it() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        crate::menus::apply("Show Performers", &mut p, &mut s);
        assert!(crate::menus::checked("Show Performers", &p, &s));
        let mut h = crate::ui_test::Harness::new(900.0, 320.0);
        h.settle(|ui| editor_pane::dock(ui, &mut p, &mut s, Pane::Performers));
    }
}
