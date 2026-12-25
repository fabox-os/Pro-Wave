//! The plug-in windows, over the Mixer they were opened from.

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::model::Insert;
use prowave_engine::FxKind;
use prowave_studio::plugin_ui_prefs::PluginUiMode;
use prowave_studio::plugin_windows::LinkMode;
use prowave_studio::session::Session;

use super::console::song;
use crate::shell::Shell;

/// The Channel EQ with bands set so that there is a curve to see.
fn equalized() -> Insert {
    use prowave_fx::channel_eq::{index, FREQ, GAIN, ON, Q};
    let mut insert = Insert::new(FxKind::ChannelEq);
    for (band, field, value) in [
        (0, ON, 1.0),
        (0, FREQ, 60.0),
        (2, GAIN, 4.5),
        (2, FREQ, 220.0),
        (3, GAIN, -6.0),
        (3, FREQ, 900.0),
        (3, Q, 2.5),
        (5, GAIN, 3.0),
        (5, FREQ, 4_500.0),
        (6, GAIN, -3.0),
    ] {
        insert.params[index(band, field)] = value;
    }
    insert
}

/// The demo song with `inserts` on its first track, and the window of the first open.
fn session(inserts: Vec<Insert>) -> Session {
    let mut session = song(0);
    session.project.tracks[0].inserts = inserts;
    session.project.selected_track = 0;
    session.ui.mixer.fx_window = Some((0, 0));
    session
}

/// A shell on `session` whose windows open once it is in its window, then changed by
/// `after` one step at a time.
fn view(
    session: Session,
    after: Vec<fn(&mut Session)>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session, cx));
    let opened = shell.clone();
    window.defer(cx, move |window, cx| {
        opened.update(cx, |shell, cx| {
            shell.change(|_| {}, window, cx);
            for step in after {
                shell.change(step, window, cx);
            }
        });
    });
    shell.into()
}

fn one(insert: Insert, window: &mut Window, cx: &mut App) -> AnyView {
    view(session(vec![insert]), Vec::new(), window, cx)
}

/// The demo song with the window of each face that keeps settings in a bank or draws a
/// response, one at a time, by name; see [`super::face_songs`].
pub(super) fn face_songs() -> [super::FaceSong; 4] {
    [
        ("Delay Designer", || session(vec![delay_designer_insert()])),
        ("Pedalboard", || session(vec![pedalboard_insert()])),
        ("Match EQ", || session(vec![match_eq_insert()])),
        ("Space Designer", || session(vec![shaped_reverb()])),
    ]
}

/// See [`super::plugin_song`].
pub(super) fn several(windows: usize) -> Session {
    let mut session = session(vec![
        equalized(),
        Insert::new(FxKind::Compressor),
        Insert::new(FxKind::ChromaVerb),
    ]);
    session.ui.mixer.plugin_windows.link = LinkMode::Off;
    let analyzer = prowave_studio::fx_curves::Analyzer::Post;
    session.ui.mixer.eq_analyzers.insert((0, 0), analyzer);
    if windows == 0 {
        session.ui.mixer.fx_window = None;
    }
    session
}

pub(super) fn channel_eq(window: &mut Window, cx: &mut App) -> AnyView {
    one(equalized(), window, cx)
}

pub(super) fn compressor(window: &mut Window, cx: &mut App) -> AnyView {
    let mut insert = Insert::new(FxKind::Compressor);
    insert.params[0] = -24.0;
    insert.params[1] = 4.0;
    insert.params[4] = 6.0;
    one(insert, window, cx)
}

pub(super) fn amp(window: &mut Window, cx: &mut App) -> AnyView {
    one(Insert::new(FxKind::Amp), window, cx)
}

pub(super) fn grouped(window: &mut Window, cx: &mut App) -> AnyView {
    one(Insert::new(FxKind::ChromaVerb), window, cx)
}

pub(super) fn rack(window: &mut Window, cx: &mut App) -> AnyView {
    one(Insert::new(FxKind::MultiComp), window, cx)
}

pub(super) fn controls(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = session(vec![Insert::new(FxKind::Delay)]);
    let windows = &mut session.ui.mixer.plugin_windows;
    windows.ask(Some(PluginUiMode::Sliders));
    view(session, Vec::new(), window, cx)
}

pub(super) fn tape_delay(window: &mut Window, cx: &mut App) -> AnyView {
    one(Insert::new(FxKind::Delay), window, cx)
}

pub(super) fn chorus(window: &mut Window, cx: &mut App) -> AnyView {
    one(Insert::new(FxKind::Chorus), window, cx)
}

pub(super) fn hornet(window: &mut Window, cx: &mut App) -> AnyView {
    let mut insert = Insert::new(FxKind::FetComp);
    insert.params[prowave_engine::hornet::idx::INPUT] = 18.0;
    one(insert, window, cx)
}

pub(super) fn vortex(window: &mut Window, cx: &mut App) -> AnyView {
    one(Insert::new(FxKind::VortexPulse), window, cx)
}

/// Plumbline with four seconds of a made-up voice in its graph.
pub(super) fn plumbline(window: &mut Window, cx: &mut App) -> AnyView {
    let session = session(vec![Insert::new(FxKind::Plumbline)]);
    let shell = cx.new(|cx| Shell::new(session, cx));
    let opened = shell.clone();
    window.defer(cx, move |window, cx| {
        opened.update(cx, |shell, cx| {
            shell.change(|_| {}, window, cx);
            shell.show_pitches(window, cx);
        });
    });
    shell.into()
}

/// Link off: a window for each.
pub(super) fn two(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = session(vec![
        Insert::new(FxKind::Compressor),
        Insert::new(FxKind::Overdrive),
    ]);
    session.ui.mixer.plugin_windows.link = LinkMode::Off;
    let second: fn(&mut Session) = |s| s.ui.mixer.fx_window = Some((0, 1));
    view(session, vec![second], window, cx)
}

/// Delay Designer with taps of its own, one of them muted.
fn delay_designer_insert() -> Insert {
    use prowave_fx::delay_designer::{bank_of, Tap};
    let tap = |time_ms: f32, level_db: f32, pan: f32| Tap {
        time_ms,
        level_db,
        pan,
        ..Tap::default()
    };
    let mut muted = tap(1_125.0, -22.0, 0.3);
    muted.mute = true;
    let taps = [
        tap(187.0, -4.0, -0.7),
        tap(375.0, -9.0, 0.7),
        tap(750.0, -13.0, -0.3),
        muted,
        tap(1_500.0, -26.0, 0.0),
    ];
    let mut insert = Insert::new(FxKind::DelayDesigner);
    insert.bank = Some(prowave_document::fx_banks::intern(&bank_of(&taps)));
    insert
}

pub(super) fn delay_designer(window: &mut Window, cx: &mut App) -> AnyView {
    one(delay_designer_insert(), window, cx)
}

/// A row of pedals of different groups, one bypassed and one with a macro on a knob.
fn pedalboard_insert() -> Insert {
    use prowave_fx::pedalboard::{bank_of, SlotSettings};
    let mut row: Vec<SlotSettings> = [1, 3, 20, 33, 12].map(SlotSettings::new).to_vec();
    row[1].macros[0] = 1;
    row[2].on = false;
    let mut insert = Insert::new(FxKind::Pedalboard);
    insert.bank = Some(prowave_document::fx_banks::intern(&bank_of(&row)));
    insert
}

pub(super) fn pedalboard(window: &mut Window, cx: &mut App) -> AnyView {
    one(pedalboard_insert(), window, cx)
}

/// Match EQ with both sounds learned.
fn match_eq_insert() -> Insert {
    use prowave_fx::match_eq::{default_bank, BANDS};
    use prowave_studio::fxp_match_eq::{learned, Learning};
    let shaped = |f: fn(f32) -> f32| {
        let mut spectrum = [0.0; BANDS];
        for (i, v) in spectrum.iter_mut().enumerate() {
            *v = f(i as f32);
        }
        spectrum
    };
    let mut bank = default_bank();
    let reference = shaped(|i| -24.0 - (i - 6.0).abs() * 0.5 + 5.0 * (i * 0.45).sin());
    let current = shaped(|i| -30.0 - (i - 16.0).abs() * 0.9 + 3.0 * (i * 0.8).cos());
    learned(&mut bank, Learning::Reference, &reference, 30.0);
    learned(&mut bank, Learning::Current, &current, 30.0);
    let mut insert = Insert::new(FxKind::MatchEq);
    insert.bank = Some(prowave_document::fx_banks::intern(&bank));
    insert
}

pub(super) fn match_eq(window: &mut Window, cx: &mut App) -> AnyView {
    one(match_eq_insert(), window, cx)
}

/// Space Designer with an envelope to see.
fn shaped_reverb() -> Insert {
    use prowave_engine::sd;
    let mut insert = Insert::new(FxKind::Reverb);
    for (param, value) in [
        (sd::VOLUME_ENV, 1.0),
        (sd::INIT_LEVEL, 60.0),
        (sd::ATTACK, 420.0),
        (sd::DECAY, 2.2),
        (sd::CURVE, 1.0),
        (sd::END_LEVEL, 18.0),
        (sd::OUTPUT_EQ, 1.0),
        (sd::WET, -9.0),
    ] {
        insert.params[param] = value;
    }
    insert
}

pub(super) fn space_designer(window: &mut Window, cx: &mut App) -> AnyView {
    one(shaped_reverb(), window, cx)
}

/// The synthesized response with the Filter Envelope in the display, at 75 %.
pub(super) fn space_designer_filter(window: &mut Window, cx: &mut App) -> AnyView {
    use prowave_engine::sd;
    let mut insert = shaped_reverb();
    insert.params[sd::IR_TYPE] = 1.0;
    insert.params[sd::FILTER_ENV] = 1.0;
    insert.params[sd::FILTER_START] = 14_000.0;
    insert.params[sd::FILTER_END] = 1_200.0;
    let mut session = session(vec![insert]);
    session.ui.mixer.fx_window = Some((0, 0));
    let shell = cx.new(|cx| Shell::new(session, cx));
    let opened = shell.clone();
    window.defer(cx, move |window, cx| {
        opened.update(cx, |shell, cx| {
            shell.change(|_| {}, window, cx);
            shell.show_filter_view(75, window, cx);
        });
    });
    shell.into()
}
