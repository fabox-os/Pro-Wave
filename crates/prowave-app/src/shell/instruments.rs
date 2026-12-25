//! The instrument windows: the software instruments and hosted plug-ins, the samplers, Drum Kit
//! Designer, Drum Machine, Deepwater, Aria and Musical Typing. Which are open is view state;
//! after every tick their panels are brought up to it, and here they are drawn.

mod aria;
mod deepwater;
mod drum;
mod follow;
mod hosted;
mod kit;
mod pad_strip;
mod pads;
mod parts;
mod places;
mod quick;
mod sampler;
mod sound;
mod synth;
mod synth_more;
pub(super) mod typing;
mod wave;
mod zone_detail;
mod zones;

use std::path::PathBuf;

use gpui::{div, App, Context, IntoElement, ParentElement, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::Project;
use prowave_studio::instruments::quick_window::{finish_recording, Host};
use prowave_studio::session::Session;
use prowave_studio::ViewState;
use prowave_studio::{drum_kit, instruments, synth_window};
use prowave_ui_kit::{dp, scroll_area, ScrollAxes};

use super::{Look, Shell, ShellPanel};

pub(super) use follow::State;

/// Which instrument window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// The software instrument, Electric Piano or hosted plug-in of a track.
    Synth(usize),
    Sampler,
    QuickSampler,
    /// The Quick Sampler of a Drum Machine pad.
    PadQuick,
    DrumKit,
    DrumMachine,
    Deepwater,
    Aria,
    MusicalTyping,
}

/// The windows there is at most one of.
const SINGLE: [Window; 8] = [
    Window::Sampler,
    Window::QuickSampler,
    Window::PadQuick,
    Window::DrumKit,
    Window::DrumMachine,
    Window::Deepwater,
    Window::Aria,
    Window::MusicalTyping,
];

impl Window {
    /// What its panel is known by.
    pub(super) fn id(self) -> String {
        match self {
            Window::Synth(track) => format!("instrument-synth-{track}"),
            Window::Sampler => "instrument-sampler".into(),
            Window::QuickSampler => "instrument-quick".into(),
            Window::PadQuick => "instrument-pad-quick".into(),
            Window::DrumKit => "instrument-drum-kit".into(),
            Window::DrumMachine => "instrument-drum-machine".into(),
            Window::Deepwater => "instrument-deepwater".into(),
            Window::Aria => "instrument-aria".into(),
            Window::MusicalTyping => "instrument-musical-typing".into(),
        }
    }

    /// The window a panel of this id shows.
    pub(super) fn of(id: &str) -> Option<Window> {
        match id.strip_prefix("instrument-synth-") {
            Some(track) => track.parse().ok().map(Window::Synth),
            None => SINGLE.into_iter().find(|w| w.id() == id),
        }
    }

    /// Its title while the view state asks for it, `None` when it does not.
    fn title(self, p: &Project, s: &ViewState) -> Option<String> {
        let named = |title: &str, track: usize| {
            let t = p.tracks.get(track)?;
            Some(format!("{title} · {}", t.name))
        };
        match self {
            Window::Synth(track) => {
                let open = s.instruments.windows.contains(&track);
                p.tracks
                    .get(track)
                    .filter(|_| open)
                    .map(synth_window::title)
            }
            Window::Sampler => named(tr("Sampler"), s.instruments.sampler?),
            Window::QuickSampler => named(tr("Quick Sampler"), s.instruments.quick?),
            Window::PadQuick => {
                let (track, pad) = s.instruments.pad_quick?;
                let kit = p.tracks.get(track)?.drums.as_ref()?;
                let label = kit.pad_label(pad.min(kit.pads.len().saturating_sub(1)));
                let shown = trf("Pad {}: {}", &[&(pad + 1), &label]);
                Some(format!("{} · {shown}", named(tr("Quick Sampler"), track)?))
            }
            Window::DrumKit => named(tr("Drum Kit Designer"), s.instruments.kit?),
            Window::DrumMachine => named(tr("Drum Machine"), s.show_drum_machine?),
            Window::Deepwater => named("Deepwater", s.show_deepwater?),
            Window::Aria => s.aria.open.then(|| tr("Aria").to_string()),
            Window::MusicalTyping => s.typing.open.then(|| {
                let title = tr("Musical Typing");
                match p.tracks.get(p.selected_track) {
                    Some(t) => format!("{title} - {}", t.name),
                    None => title.to_string(),
                }
            }),
        }
    }

    /// The window was closed: what it held is let go and the view state no longer asks for it.
    fn closed(self, session: &mut Session) {
        let (p, s) = (&mut session.project, &mut session.ui);
        match self {
            Window::Synth(track) => synth_window::close(p, s, track),
            Window::Sampler => {
                instruments::stop_key(s);
                s.instruments.sampler = None;
            }
            Window::QuickSampler => {
                if let Some(track) = s.instruments.quick.take() {
                    finish_recording(p, s, Host::Track(track));
                }
                instruments::stop_key(s);
            }
            Window::PadQuick => {
                if let Some((track, pad)) = s.instruments.pad_quick.take() {
                    finish_recording(p, s, Host::Pad { track, pad });
                }
                instruments::stop_key(s);
            }
            Window::DrumKit => {
                instruments::stop_key(s);
                s.instruments.kit = None;
            }
            Window::DrumMachine => {
                drum_kit::window::release(s);
                s.show_drum_machine = None;
            }
            Window::Deepwater => s.show_deepwater = None,
            Window::Aria => s.aria.open = false,
            Window::MusicalTyping => {
                s.typing.open = false;
                s.typing.release_all();
            }
        }
    }

    /// The content size of its panel in points.
    pub(super) fn size(self, p: &Project) -> (f32, f32) {
        match self {
            Window::Synth(track) => synth::size(p, track),
            Window::Sampler => (990.0, 660.0),
            Window::QuickSampler => (672.0, 620.0),
            Window::PadQuick => (672.0, 640.0),
            Window::DrumKit => (556.0, 560.0),
            Window::DrumMachine => (790.0, 660.0),
            Window::Deepwater => (380.0, 380.0),
            Window::Aria => (440.0, 460.0),
            Window::MusicalTyping => typing::SIZE,
        }
    }
}

/// The content of the panel of `window`, `size` points large.
pub(super) fn content(
    look: &Look,
    window: Window,
    state: &State,
    panel: &ShellPanel,
    (width, height): (f32, f32),
    cx: &App,
) -> gpui::Div {
    let body = match window {
        Window::Synth(track) => synth::content(look, track, state, panel, height),
        Window::Sampler => sampler::content(look, state, panel, cx),
        Window::QuickSampler => quick::content(look, state, false),
        Window::PadQuick => quick::content(look, state, true),
        Window::DrumKit => kit::content(look),
        Window::DrumMachine => drum::content(look),
        Window::Deepwater => deepwater::content(look),
        Window::Aria => aria::content(look, panel),
        Window::MusicalTyping => typing::content(look, places::Places::of(cx.keyboard_layout())),
    };
    // A hosted plug-in's rows scroll on their own.
    let own = matches!(window, Window::Synth(track) if hosted::is_hosted(look.project(), track));
    if own {
        return div().w(dp(width)).h(dp(height)).child(body);
    }
    let scroll = &panel.scrolls.mappings;
    div().w(dp(width)).h(dp(height)).child(scroll_area(
        "instrument-scroll",
        scroll,
        ScrollAxes::Both,
        body.into_any_element(),
        cx,
    ))
}

impl ShellPanel {
    /// Keeps the text fields of an instrument window.
    pub(super) fn follow_instrument_fields(
        &mut self,
        shown: Window,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        match shown {
            Window::Synth(track) => {
                let hosted = hosted::is_hosted(&self.shell().read(cx).session.project, track);
                if hosted {
                    self.follow_hosted_fields(track, window, cx);
                }
            }
            Window::Sampler => self.follow_sampler_fields(window, cx),
            Window::Aria => self.follow_aria_field(window, cx),
            _ => {}
        }
    }
}

impl Shell {
    /// [`Shell::pick_then`] of several files at once.
    fn pick_many(
        &mut self,
        extensions: &'static [&'static str],
        then: impl FnOnce(&mut Shell, Vec<PathBuf>) + 'static,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.asking {
            return;
        }
        self.asking = true;
        let dialog = rfd::AsyncFileDialog::new()
            .set_parent(window)
            .add_filter("Audio", extensions)
            .pick_files();
        cx.spawn_in(window, async move |shell, cx| {
            let files = dialog.await.unwrap_or_default();
            // The window may be gone.
            let _ = shell.update_in(cx, |shell, window, cx| {
                shell.asking = false;
                if !files.is_empty() {
                    let paths = files.iter().map(|f| f.path().to_path_buf()).collect();
                    then(shell, paths);
                }
                shell.acted(window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// The panel of `window` was closed by the user.
    pub(super) fn instrument_closed(&mut self, window: Window, cx: &mut Context<Self>) {
        self.panel_views
            .retain(|(kind, _)| *kind != super::PanelKind::Instrument(window));
        window.closed(&mut self.session);
        // A recording that ended loaded a sound: recorded as a step once the tick has it.
        self.driver.waker.wake();
        cx.notify();
    }
}
