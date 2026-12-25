//! View > Show Performers: who plays by themselves in the song. A row for every track with
//! Session Player regions (the Drummer) and for every Aria singer; choosing one selects its
//! region and opens its editor.
use crate::editor_pane;
use crate::editor_pane::{Bottom, Pane};
use crate::i18n::tr;
use crate::menu_features::Feature;
use crate::model::{Generator, Project, TrackKind};
use crate::ViewState;
use prowave_document::drummers::is_drummer;

const LABELS: &[&str] = &["Show Performers"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| editor_pane::docked(s, Pane::Performers),
    apply: |_, _, s| editor_pane::toggle(s, Pane::Performers),
    ..Feature::NONE
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Drummer,
    Singer,
}

/// A performer: the track, its first region that performs, how many it has.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Performer {
    pub role: Role,
    pub track: usize,
    pub region: usize,
    pub count: usize,
}

pub fn performers(p: &Project) -> Vec<Performer> {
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

/// A performer's row: the track's name, what they are, the drummer's style and how many
/// regions they have.
pub fn texts(p: &Project, who: Performer) -> (String, &'static str, Option<&'static str>, String) {
    let Some(t) = p.tracks.get(who.track) else {
        return Default::default();
    };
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
    let count = crate::i18n::trf("Regions: {}", &[&who.count]);
    (t.name.clone(), role, style, count)
}

/// Selects the performer's region and shows its editor.
pub fn open(p: &mut Project, s: &mut ViewState, who: Performer) {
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
