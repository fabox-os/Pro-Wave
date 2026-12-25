//! The Smart Tempo Editor, docked (View > Show Smart Tempo) or in its window: the beats found
//! over the waveform, the tools that correct them, and what applies them. What its buttons and
//! its picture do is `prowave-studio`'s.

mod picture;

use gpui::{div, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled};
use prowave_studio::editor_pane::Pane;
use prowave_studio::smart_tempo::audio_of;
use prowave_studio::smart_tempo_editor::actions::{self, Action, Tool};
use prowave_studio::smart_tempo_pane;
use prowave_studio::Bottom;
use prowave_ui_kit::{dp, Button, Edit, Slider};

use super::choices::say;
use super::editors::{self, Surface};
use super::parts::caption;
use super::{Look, Shell};

type At = (usize, usize);

/// The region whose beats the editor of `surface` shows: the window keeps its own, the dock
/// follows the selected audio region.
pub(in crate::shell) fn region(look: &Look, surface: Surface) -> Result<At, &'static str> {
    let (p, s) = (look.project(), look.view());
    let nothing = "Select an audio region to see its beats.";
    if surface == Surface::Window {
        let (t, r, _) = s.tracks.tempo_editor.target.clone().ok_or(nothing)?;
        return audio_of(p, t, r).map(|_| (t, r)).ok_or(nothing);
    }
    let (t, r) = smart_tempo_pane::target(p, s).ok_or(nothing)?;
    let audio = p.tracks[t].regions[r].audio.as_ref().ok_or(nothing)?;
    if audio.plays_part() {
        return Err(
            "This region plays only part of its recording, which this command cannot handle yet",
        );
    }
    if !s.tracks.tempo_editor.shows(t, r, &audio.file.path) {
        return Err("Analysing…");
    }
    Ok((t, r))
}

fn name_of(surface: Surface, name: &str) -> gpui::SharedString {
    gpui::SharedString::from(match surface {
        Surface::Window => format!("tempo-window-{name}"),
        _ => format!("tempo-{name}"),
    })
}

/// The bottom pane with the Smart Tempo Editor in it.
pub(in crate::shell) fn pane(look: &Look) -> Div {
    editors::pane(look, Pane::SmartTempo, editor(look, Surface::Dock))
}

/// The content of the editor's window.
pub(in crate::shell) fn window(look: &Look) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(editor(look, Surface::Window))
}

fn editor(look: &Look, surface: Surface) -> gpui::Stateful<Div> {
    let id = name_of(surface, "editor");
    let selector = id.clone();
    let root = div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_y_scroll()
        .gap(dp(6.0))
        .p(dp(8.0))
        .bg(look.theme.toolbar);
    let at = match region(look, surface) {
        Ok(at) => at,
        Err(why) => return root.child(editors::message(look, why)),
    };
    let multitrack = look.view().tracks.tempo_editor.multitrack;
    let root = root.child(top(look, surface));
    if multitrack {
        multitrack_view(look, surface, at, root)
    } else {
        region_view(look, surface, at, root)
    }
}

fn button(surface: Surface, name: &str, label: &str) -> Button {
    Button::new(name_of(surface, name))
        .text(say(label))
        .height(20.0)
        .min_width(24.0)
}

/// A row that wraps, so that nothing is cut off.
fn row() -> Div {
    div()
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .gap_x(dp(6.0))
        .gap_y(dp(4.0))
}

/// Region or Multitrack, and the zoom.
fn top(look: &Look, surface: Surface) -> Div {
    let editor = &look.view().tracks.tempo_editor;
    let which = [
        ("region", "Region", false),
        ("multitrack", "Multitrack", true),
    ]
    .map(|(name, label, multi)| {
        button(surface, name, label)
            .on(editor.multitrack == multi)
            .on_click(look.act(move |session| {
                session.ui.tracks.tempo_editor.multitrack = multi;
            }))
    });
    let shell = look.shell.clone();
    let zoom = Slider::new(
        name_of(surface, "zoom"),
        editor.zoom,
        editors::zoom_taper(1000.0),
    )
    .width(90.0)
    .label(say("Horizontal Zoom"))
    .on_edit(move |edit, _, cx| {
        if let Edit::Change(to) = *edit {
            shell.update(cx, |shell, cx| {
                shell.session.ui.tracks.tempo_editor.zoom = to;
                cx.notify();
            });
        }
    });
    row()
        .children(which)
        .child(caption(look, "Zoom"))
        .child(zoom)
}

/// ×2, ÷2, the downbeat and what the pointer does.
fn beat_tools(look: &Look, surface: Surface, ready: bool) -> Div {
    let tool = |name: &str, text: &'static str, tip: &'static str, tool: Tool| {
        let button = Button::new(name_of(surface, name))
            .text(text)
            .height(20.0)
            .min_width(24.0)
            .disabled(!ready)
            .on_click(look.act(move |session| {
                actions::tool(session.ui.tracks.tempo_editor.beats_mut(), tool);
            }));
        if tip.is_empty() {
            button
        } else {
            button.tooltip(say(tip))
        }
    };
    row()
        .child(tool("twice", "×2", "Twice the tempo", Tool::Twice))
        .child(tool("half", "÷2", "Half the tempo", Tool::Half))
        .child(caption(look, "Downbeat:"))
        .child(tool("downbeat-back", "◀", "", Tool::DownbeatBack))
        .child(tool("downbeat-on", "▶", "", Tool::DownbeatOn))
        .child(div().text_color(look.theme.text_dim).child(say(
            "Click adds a beat, drag moves it, right-click deletes it, double-click sets \
                 the downbeat.",
        )))
}

/// The buttons that make the project or the region follow the beats.
fn follow_button(
    look: &Look,
    surface: Surface,
    at: At,
    (name, label, tip): (&str, &str, &str),
    ready: bool,
    action: Action,
) -> Button {
    button(surface, name, label)
        .tooltip(say(tip))
        .disabled(!ready)
        .on_click(look.act(move |session| {
            let (p, s) = (&mut session.project, &mut session.ui);
            actions::apply(p, s, at, action);
        }))
}

fn region_view(
    look: &Look,
    surface: Surface,
    at: At,
    root: gpui::Stateful<Div>,
) -> gpui::Stateful<Div> {
    let (p, s) = (look.project(), look.view());
    let e = &s.tracks.tempo_editor;
    let mut title = row().child(
        div()
            .text_color(look.theme.text)
            .child(p.tracks[at.0].regions[at.1].name.clone()),
    );
    if e.waiting {
        title = title.child(say("Analysing…"));
    } else {
        title = title.children(actions::summary(&e.found, Some(e.confidence)));
    }
    let ready = !e.waiting && e.found.beats.len() >= 2;
    let follows = ready && e.found.edited().len() >= 2;
    let buttons = row()
        .child(follow_button(
            look,
            surface,
            at,
            (
                "adapt",
                "Adapt Project Tempo",
                "The project follows the beats of this region",
            ),
            follows,
            Action::AdaptProject,
        ))
        .child(follow_button(
            look,
            surface,
            at,
            (
                "follow",
                "Region Follows Project Tempo",
                "Flex Time moves the beats of this region onto the project's",
            ),
            follows,
            Action::FollowProject,
        ))
        .child(
            button(surface, "analyse-all", "Analyse All Audio Regions")
                .tooltip(say("Multitrack: the tempo of all the audio heard together"))
                .on_click(look.act(move |session| {
                    let action = actions::analyse_all(&mut session.ui);
                    let (p, s) = (&mut session.project, &mut session.ui);
                    actions::apply(p, s, at, action);
                })),
        );
    root.child(title)
        .child(beat_tools(look, surface, ready))
        .child(picture::area(look, surface))
        .child(buttons)
}

fn multitrack_view(
    look: &Look,
    surface: Surface,
    at: At,
    root: gpui::Stateful<Div>,
) -> gpui::Stateful<Div> {
    let (p, s) = (look.project(), look.view());
    let multi = &s.tracks.tempo_editor.multi;
    let ticks = actions::audio_tracks(p).map(|(t, name)| {
        let on = !multi.excluded.contains(&t);
        Button::new(name_of(surface, &format!("track-{t}")))
            .text(name.to_string())
            .height(20.0)
            .min_width(24.0)
            .on(on)
            .on_click(look.act(move |session| actions::include(&mut session.ui, t, !on)))
    });
    let mut run = row().child(
        button(surface, "analyse", "Analyse Selected Tracks").on_click(look.act(move |session| {
            let (p, s) = (&mut session.project, &mut session.ui);
            actions::apply(p, s, at, Action::AnalyseTracks);
        })),
    );
    if multi.job.is_some() {
        run = run.child(say("Analysing…"));
    } else if !multi.beats.beats.is_empty() {
        run = run.children(actions::summary(&multi.beats, None));
    }
    let ready = multi.job.is_none() && multi.beats.beats.len() >= 2;
    let adapt = follow_button(
        look,
        surface,
        at,
        (
            "adapt",
            "Adapt Project Tempo",
            "Multitrack: the tempo of all the audio heard together",
        ),
        ready,
        Action::AdaptProject,
    );
    root.child(row().children(ticks))
        .child(run)
        .child(beat_tools(look, surface, ready))
        .child(picture::area(look, surface))
        .child(row().child(adapt))
}

impl Shell {
    /// Keeps the Smart Tempo Editor in step: the docked one reads the selected region's beats,
    /// the window follows its region, and the tracks heard together come back.
    pub(in crate::shell) fn follow_tempo(&mut self) {
        let waker = self.waker();
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        if s.bottom == Bottom::Pane(Pane::SmartTempo) {
            smart_tempo_pane::follow(p, s);
        }
        actions::window(p, s);
        if s.tracks.tempo_editor.multi.job.is_some() {
            actions::poll_tracks(&waker, s);
        }
    }
}
