//! What the Tracks area keeps between frames: zoom, scroll, tool, selection and the drags under
//! way.
use super::{DragMode, NormalizeJob, Snap, TrackTool};

pub struct TracksView {
    /// A drag of a region's edge.
    pub resize: Option<super::Resize>,
    /// The regions a copy-drag made, each with the one it is a copy of.
    pub copies: Vec<((usize, usize), (usize, usize))>,
    /// How many visible tracks below (above when negative) its own a region drag is.
    pub row_offset: i32,
    /// Width of one bar in points (horizontal zoom).
    pub bar_w: f32,
    /// Track height in points (vertical zoom).
    pub row_h: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub snap: Snap,
    /// Snap to Grid, the division and Relative or Absolute Value (Mooring).
    pub mooring: crate::mooring::Mooring,
    pub drag_mode: DragMode,
    pub tool: TrackTool,

    /// What the other tools keep between frames.
    pub tools: crate::tracks_tools::State,

    /// The Marquee tool's range of time and tracks (Waterline).
    pub marquee: crate::waterline::State,

    /// The Solo tool is held down: whether the song was playing before the press (Spotlight).
    pub spotlight_was: Option<bool>,

    /// A Fade tool drag in progress: `true` for a fade in, `false` for a fade out.
    pub fade_drag: Option<bool>,
    /// A Fade tool drag that reshapes a fade (Control-Shift): Swell.
    pub swell_drag: Option<crate::swell::Drag>,
    /// The regions a Fade tool drag sets (Ebbtide): the one dragged, or every selected one.
    pub fade_targets: Vec<(usize, usize)>,
    /// A Pencil drag in progress: the (track, region) it is drawing.
    pub pencil_drag: Option<(usize, usize)>,
    /// A Flex Time marker being dragged: (track, region, marker, the result's length in
    /// seconds when it was grabbed). The length stays fixed for the whole drag: scaling by a
    /// length that the drag itself changes would make the marker run away from the pointer.
    pub flex_drag: Option<(usize, usize, usize, f64)>,
    pub catch: bool,
    /// Global Tempo track above the tracks (Track > Show Tempo Track).
    pub show_tempo: bool,
    /// Global Marker track above the tracks (Track > Show Marker Track).
    pub show_markers: bool,
    /// Global Signature track above the tracks (Track > Show Signature Track).
    pub show_signatures: bool,
    /// What the global tracks keep between frames.
    pub global: crate::global_tracks::GlobalView,
    /// The selected region (track, region): the one the Inspector shows, and the one a drag moves
    /// first. Every other selected region is in `extra`.
    pub selected: Option<(usize, usize)>,
    /// Where the lane context menu was opened: (track row, bar). Its Create Region entries use
    /// this rather than the pointer, which by then is over the menu.
    pub lane_menu: Option<(usize, f32)>,
    /// Selected regions besides `selected` (Select All, Shift-click). Never holds `selected`.
    pub extra: Vec<(usize, usize)>,
    /// Selected tracks besides `Project::selected_track` (Shift- and Command-click on headers).
    pub track_extra: Vec<usize>,
    /// Width of the lanes at the last frame (for Navigate > Zoom to Fit).
    pub lanes_w: f32,
    pub grab_beats: f64,
    /// A drag of selected regions in progress: each one's (track, region, start in beats) when it
    /// began, so they all move by the same distance.
    pub group_drag: Vec<(usize, usize, f64)>,
    /// A swipe on a take row in progress: the comp as it was and where the swipe began.
    pub swipe: Option<(Vec<crate::model::CompSegment>, f32)>,
    /// Normalize Region Gain scans still running.
    pub normalize_jobs: Vec<NormalizeJob>,
    /// For the layout pictures (`--shots`) only: the right-click menu shown open, of a track
    /// (`(t, None)`) or of a region (`(t, Some(r))`).
    pub shot_menu: Option<(usize, Option<usize>)>,
    /// Smart Tempo analyses still running.
    pub tempo_jobs: Vec<crate::smart_tempo::Job>,
    /// The multitrack Smart Tempo analysis, while it runs.
    pub tempo_all: Option<crate::smart_tempo::AllJob>,
    /// The Smart Tempo Editor window.
    pub tempo_editor: crate::smart_tempo::Editor,
}

impl TracksView {
    /// Whether region `r` of track `t` is selected.
    pub fn is_selected(&self, t: usize, r: usize) -> bool {
        self.selected == Some((t, r)) || self.extra.contains(&(t, r))
    }

    /// Every selected region, in track and region order.
    pub fn selection(&self) -> Vec<(usize, usize)> {
        let mut all: Vec<(usize, usize)> = self
            .selected
            .into_iter()
            .chain(self.extra.iter().copied())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Selects region `r` of track `t` alone.
    pub fn select_only(&mut self, t: usize, r: usize) {
        self.selected = Some((t, r));
        self.extra.clear();
    }

    /// Selects exactly these regions; the first one is the primary one. Nothing when empty.
    pub fn select_many(&mut self, regions: &[(usize, usize)]) {
        self.clear_selection();
        for &x in regions {
            if self.selected.is_none() {
                self.selected = Some(x);
            } else if self.selected != Some(x) && !self.extra.contains(&x) {
                self.extra.push(x);
            }
        }
    }

    /// Sets the selection to one region, or to nothing.
    pub fn set_primary(&mut self, one: Option<(usize, usize)>) {
        match one {
            Some((t, r)) => self.select_only(t, r),
            None => self.clear_selection(),
        }
    }

    /// Selects nothing.
    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.extra.clear();
        self.group_drag.clear();
    }

    /// Shift-click: adds region `r` of track `t` to the selection, or takes it out again.
    pub fn toggle(&mut self, t: usize, r: usize) {
        if self.selected == Some((t, r)) {
            // The primary one goes: the most recently added region takes its place.
            self.selected = self.extra.pop();
        } else if let Some(i) = self.extra.iter().position(|x| *x == (t, r)) {
            self.extra.remove(i);
        } else if self.selected.is_none() {
            self.selected = Some((t, r));
        } else {
            self.extra.push((t, r));
        }
    }

    /// A click on a region that is already selected: it becomes the primary one and the rest of
    /// the selection stays.
    pub fn make_primary(&mut self, t: usize, r: usize) {
        if let Some(i) = self.extra.iter().position(|x| *x == (t, r)) {
            if let Some(old) = self.selected {
                self.extra[i] = old;
            } else {
                self.extra.remove(i);
            }
            self.selected = Some((t, r));
        }
    }

    /// Edit > Select All: every region of every track.
    pub fn select_all(&mut self, p: &crate::model::Project) {
        let all: Vec<(usize, usize)> = p
            .tracks
            .iter()
            .enumerate()
            .flat_map(|(t, tr)| (0..tr.regions.len()).map(move |r| (t, r)))
            .collect();
        self.select_many(&all);
    }

    /// Every selected track, in order: the selected track and the ones picked with Shift or
    /// Command click (Track > Create Track Stack needs two or more).
    pub fn selected_tracks(&self, p: &crate::model::Project) -> Vec<usize> {
        let mut all: Vec<usize> = std::iter::once(p.selected_track)
            .chain(self.track_extra.iter().copied())
            .filter(|&t| t < p.tracks.len())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Whether track `i` is one of the selected tracks.
    pub fn track_selected(&self, p: &crate::model::Project, i: usize) -> bool {
        p.selected_track == i || self.track_extra.contains(&i)
    }

    /// A click on track `i`'s header, as the Mac and Logic do it: a plain click selects that track
    /// alone, Shift selects every track from the selected one to it, and Command toggles it in or
    /// out of the selection.
    pub fn click_track(
        &mut self,
        p: &mut crate::model::Project,
        i: usize,
        shift: bool,
        toggle: bool,
    ) {
        if i >= p.tracks.len() {
            return;
        }
        if shift {
            let (from, to) = (p.selected_track.min(i), p.selected_track.max(i));
            self.track_extra = (from..=to).filter(|&t| t != p.selected_track).collect();
        } else if toggle {
            if !self.track_selected(p, i) {
                self.track_extra.push(i);
            } else if i == p.selected_track {
                // The selected track goes out: the most recently picked one takes its place.
                if let Some(next) = self.track_extra.pop() {
                    p.selected_track = next;
                }
            } else {
                self.track_extra.retain(|&t| t != i);
            }
        } else {
            self.track_extra.clear();
            p.selected_track = i;
        }
    }

    /// Forgets selected regions the project no longer has (after a delete or an undo).
    pub fn prune(&mut self, p: &crate::model::Project) {
        self.track_extra
            .retain(|&t| t < p.tracks.len() && t != p.selected_track);
        let valid = |(t, r): (usize, usize)| p.tracks.get(t).is_some_and(|tr| r < tr.regions.len());
        self.extra.retain(|x| valid(*x));
        if self.selected.is_some_and(|x| !valid(x)) {
            self.selected = None;
        }
        if self.selected.is_none() {
            self.selected = self.extra.pop();
        }
    }
}

impl Default for TracksView {
    fn default() -> Self {
        Self {
            resize: None,
            copies: Vec::new(),
            row_offset: 0,
            bar_w: 62.0,
            row_h: 56.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            lanes_w: 1000.0,
            snap: Snap::Smart,
            mooring: crate::mooring::Mooring::default(),
            drag_mode: DragMode::NoOverlap,
            tool: TrackTool::Pointer,

            tools: crate::tracks_tools::State::default(),

            marquee: crate::waterline::State::default(),

            spotlight_was: None,

            fade_drag: None,
            swell_drag: None,
            fade_targets: Vec::new(),
            pencil_drag: None,
            flex_drag: None,
            catch: true,
            show_tempo: false,
            show_markers: false,
            show_signatures: false,
            global: Default::default(),
            selected: None,
            extra: Vec::new(),
            track_extra: Vec::new(),
            grab_beats: 0.0,
            group_drag: Vec::new(),
            swipe: None,
            normalize_jobs: Vec::new(),
            shot_menu: None,
            lane_menu: None,
            tempo_jobs: Vec::new(),
            tempo_all: None,
            tempo_editor: Default::default(),
        }
    }
}

/// Which optional items of the Tracks area's menu bar are shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ToolbarFit {
    pub snap: bool,
    pub drag: bool,
    pub tools: bool,
    pub wave: bool,
}

/// Logic hides the items that do not fit. `free` is the room left for them and `widths` what
/// Snap, Drag, the two tool menus and the waveform zoom buttons take, most useful first.
pub fn fit_toolbar(free: f32, [snap, drag, tools, wave]: [f32; 4]) -> ToolbarFit {
    let mut left = free;
    let mut take = |w: f32| {
        let fits = left >= w;
        if fits {
            left -= w;
        }
        fits
    };
    ToolbarFit {
        snap: take(snap),
        drag: take(drag),
        tools: take(tools),
        wave: take(wave),
    }
}
