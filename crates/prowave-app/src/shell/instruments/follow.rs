//! What the instrument windows keep in step with the session after each tick: which panels are
//! open, and what drawing them needs that only a mutable session can give.

use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, ScrollHandle, Window};
use prowave_document::hosted_plugins::{self, settings};
use prowave_document::model::Project;
use prowave_document::sampler_load::SamplerSource;
use prowave_studio::instrument_slot::{current, Instrument};
use prowave_studio::instruments::mapping::Mapping;
use prowave_studio::instruments::waveform::Wave;
use prowave_studio::session::Session;
use prowave_studio::{drum_kit, synth_window, ViewState};

use super::{Window as Instr, SINGLE};
use crate::shell::{PanelKind, Shell};

/// How often a running recording's level is read, and a hosted plug-in's own window looked at.
const METER: Duration = Duration::from_millis(33);
const HOSTED: Duration = Duration::from_millis(100);

type Loaded<T> = Option<Result<Arc<T>, String>>;

#[derive(Default)]
pub(in crate::shell) struct State {
    /// The zones the Sampler window shows.
    pub(super) zones: Loaded<Mapping>,
    /// The waveforms of the Quick Sampler window and of a pad's, `None` while they are read.
    pub(super) waves: [Loaded<Wave>; 2],
    /// The seconds and level of the recording of each of those windows.
    pub(super) meters: [Option<(f32, f32)>; 2],
    /// The Ultrabeat voice edited.
    pub(super) voice: usize,
    /// What the hosted instrument's Search holds.
    pub(super) search: String,
    pub(super) groups: ScrollHandle,
    pub(super) zone_list: ScrollHandle,
    /// The Multi-Output and Modulation sections are unfolded.
    pub(super) outputs_open: bool,
    pub(super) modulation_open: bool,
}

/// Puts away the windows whose track no longer has what they show.
fn drop_gone(p: &Project, s: &mut ViewState) {
    let track = |i: usize| p.tracks.get(i);
    let i = &mut s.instruments;
    if i.sampler
        .is_some_and(|t| track(t).is_none_or(|t| t.sampler.is_none()))
    {
        i.sampler = None;
    }
    if i.quick
        .is_some_and(|t| track(t).is_none_or(|t| t.sampler.is_none()))
    {
        i.quick = None;
        i.quick_view.recording = None;
    }
    if i.pad_quick
        .is_some_and(|(t, _)| track(t).is_none_or(|t| t.drums.is_none()))
    {
        i.pad_quick = None;
        i.pad_quick_view.recording = None;
    }
    if i.kit
        .is_some_and(|t| track(t).is_none_or(|t| t.acoustic.is_none()))
    {
        i.kit = None;
    }
    if s.show_drum_machine
        .is_some_and(|t| track(t).is_none_or(|t| t.drums.is_none()))
    {
        drum_kit::window::release(s);
        s.show_drum_machine = None;
    }
    if s.show_deepwater
        .is_some_and(|t| track(t).is_none_or(|t| t.deepwater.is_none()))
    {
        s.show_deepwater = None;
    }
}

/// The sound file a window's Quick Sampler plays.
fn quick_path(p: &Project, track: usize, pad: Option<usize>) -> Option<std::path::PathBuf> {
    let t = p.tracks.get(track)?;
    let sampler = match pad {
        None => t.sampler.clone().map(Box::new)?,
        Some(pad) => prowave_studio::instruments::pad_quick::sampler_of(t.drums.as_ref()?, pad),
    };
    match &sampler.source {
        SamplerSource::Quick(q) if !q.path.as_os_str().is_empty() => Some(q.path.clone()),
        _ => None,
    }
}

impl State {
    /// Reads what the open windows draw. Returns how soon to look again.
    fn read(
        &mut self,
        session: &mut Session,
        waker: &prowave_document::waker::Waker,
    ) -> Option<Duration> {
        let (p, s) = (&session.project, &mut session.ui);
        let i = &mut s.instruments;
        self.zones = i
            .sampler
            .and_then(|t| p.tracks.get(t)?.sampler.as_ref())
            .map(|sampler| i.editor.zones(sampler));
        let quick = i.quick.and_then(|t| quick_path(p, t, None));
        let pad = i.pad_quick.and_then(|(t, pad)| quick_path(p, t, Some(pad)));
        for (wave, path) in self.waves.iter_mut().zip([quick, pad]) {
            *wave = path.and_then(|path| i.waves.get(waker, &path));
        }
        let views = [&mut i.quick_view, &mut i.pad_quick_view];
        for (meter, view) in self.meters.iter_mut().zip(views) {
            *meter = view.recording.as_mut().map(|r| (r.seconds(), r.level()));
        }
        self.meters.iter().any(Option::is_some).then_some(METER)
    }
}

impl Shell {
    /// Reads the settings menu of the hosted instruments whose windows are open and watches
    /// their own windows. Returns how soon to look again.
    fn follow_hosted(&mut self, now: f64) -> Option<Duration> {
        let config = self.plugin_config();
        let mut again = None;
        for &track in &self.session.ui.instruments.windows {
            let t = self.session.project.tracks.get(track);
            let Some(Instrument::Hosted(plugin)) = t.map(current) else {
                continue;
            };
            let Some(instance) = hosted_plugins::instance(plugin) else {
                // Loading: looked at again until it is there or has failed.
                if hosted_plugins::error(plugin).is_none() {
                    again = Some(HOSTED);
                }
                continue;
            };
            // The window has no power button, so a click on the plug-in's own is dropped.
            instance.take_power_click();
            if instance.has_editor() {
                // The plug-in's window is in another process.
                again = Some(HOSTED);
            }
            if let (Some(info), Some(config)) = (hosted_plugins::info(plugin), &config) {
                let folder = settings::folder(config, &info);
                let rows = &mut self.session.ui.mixer.plugin_settings;
                rows.entry(plugin).or_default().refresh(&folder, now);
            }
        }
        again
    }

    /// Brings the instrument windows and their panels up to the session.
    pub(in crate::shell) fn follow_instruments(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.seconds(cx);
        let waker = self.waker();
        let tracks = self.session.project.tracks.len();
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        synth_window::follow(p, s);
        if s.show_drum_machine.is_some() {
            p.sync_pad_tracks();
        }
        drop_gone(p, s);
        if drum_kit::ops::end_preview(s, now) {
            self.schedule(Duration::from_millis(50), window, cx);
        }
        if self.session.project.tracks.len() != tracks {
            self.settle(window, cx);
        }
        let mut again = self.instruments.read(&mut self.session, &waker);
        again = again.into_iter().chain(self.follow_hosted(now)).min();
        if let Some(delay) = again {
            self.schedule(delay, window, cx);
        }
        self.follow_instrument_panels(window, cx);
    }

    fn follow_instrument_panels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (p, s) = (&self.session.project, &self.session.ui);
        let synths = s.instruments.windows.iter().map(|&t| Instr::Synth(t));
        let wanted: Vec<(Instr, String)> = synths
            .chain(SINGLE)
            .filter_map(|w| Some((w, w.title(p, s)?)))
            .collect();
        let panels = self.panels.clone();
        for id in panels.read(cx).ids() {
            let Some(shown) = Instr::of(&id) else {
                continue;
            };
            if !wanted.iter().any(|(w, _)| *w == shown) {
                self.panel_views
                    .retain(|(kind, _)| *kind != PanelKind::Instrument(shown));
                panels.update(cx, |panels, cx| panels.close(&id, window, cx));
            }
        }
        for (shown, title) in wanted {
            let id = shown.id();
            let size = shown.size(&self.session.project);
            if panels.read(cx).is_open(&id) {
                panels.update(cx, |panels, cx| panels.update(&id, title, size, window, cx));
            } else {
                let kind = PanelKind::Instrument(shown);
                let least = (size.0.min(420.0), size.1.min(260.0));
                self.open_sized(kind, title, (size, least), window, cx);
            }
        }
    }
}
