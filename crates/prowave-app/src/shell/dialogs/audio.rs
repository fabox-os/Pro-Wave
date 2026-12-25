//! Project Settings > Audio, as the Devices page of Logic's Settings > Audio, and Measure
//! Recording Delay.

use gpui::{div, Div, InteractiveElement, ParentElement, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_studio::native_popup::Item;
use prowave_studio::project_settings::{buffer_text, device_choice, device_text, threads_text};
use prowave_studio::recording_delay::{channels_and_rate, error_text, found_text, measure};
use prowave_studio::session::Session;
use prowave_ui_kit::dp;

use super::super::choices::say;
use super::super::Look;
use super::widgets::{
    body, button, check, figure, hinted, indented, line, pop_up, row, Figure, Typing,
};

const POPUP_W: f32 = 220.0;

/// The system's default and every output, the one chosen checked. A choice is only asked for;
/// the tick restarts the engine on it.
fn devices(s: &Session) -> Vec<Item<Option<String>>> {
    let chosen = s.ui.audio_prefs.device.as_deref();
    let default = Item::checked(tr("System Default"), chosen.is_none(), None);
    let found = s.ui.audio_devices.iter().map(|d| {
        let on = chosen == Some(d.id.as_str());
        Item::checked(d.name.clone(), on, Some(d.id.clone()))
    });
    std::iter::once(default).chain(found).collect()
}

fn buffers(s: &Session) -> Vec<Item<u32>> {
    let chosen = s.ui.audio_prefs.buffer;
    let sizes = prowave_engine::buffer_choices(s.ui.audio_buffer_range).into_iter();
    sizes
        .map(|n| Item::checked(n.to_string(), chosen == Some(n), n))
        .collect()
}

/// Automatic, or a number up to the machine's cores.
fn threads(s: &Session) -> Vec<Item<Option<u32>>> {
    let chosen = s.ui.audio_prefs.threads;
    let automatic = Item::checked(tr("Automatic"), chosen.is_none(), None);
    let numbers = (1..=prowave_engine::available_threads() as u32)
        .map(|n| Item::checked(n.to_string(), chosen == Some(n), Some(n)));
    std::iter::once(automatic).chain(numbers).collect()
}

pub(super) fn tab(look: &Look, typing: Option<&Typing>) -> Div {
    let s = look.view();
    let cores = prowave_engine::available_threads();
    let device = pop_up(
        look,
        "audio-device",
        device_text(s),
        POPUP_W,
        devices,
        |s, id| s.ui.audio_request = Some(device_choice(&s.ui.audio_prefs, id)),
    );
    let buffer = pop_up(
        look,
        "audio-buffer",
        buffer_text(s),
        90.0,
        buffers,
        |s, n| {
            s.ui.audio_request = Some(s.ui.audio_prefs.with_buffer(Some(n)));
        },
    );
    let processing = pop_up(
        look,
        "audio-threads",
        threads_text(s, cores),
        110.0,
        threads,
        |s, n| s.ui.audio_request = Some(s.ui.audio_prefs.with_threads(n)),
    );
    let slipstream = check(
        look,
        "audio-slipstream",
        say("Monitor in the output's own callback"),
        s.audio_prefs.slipstream,
        true,
        |s, on| s.ui.audio_request = Some(s.ui.audio_prefs.with_slipstream(on)),
    );
    let low = check(
        look,
        "audio-low-latency",
        say("On"),
        s.low_latency.on,
        true,
        |s, on| {
            s.ui.low_latency.on = on;
            s.ui.low_latency.save();
        },
    );
    let limit = hinted(
        "latency-limit-hint",
        "While the mode is on, plug-ins that would make a record-enabled, monitored or selected instrument track later than this are bypassed.",
        figure(look, typing, Figure::LatencyLimit, true),
    );
    let delay = hinted(
        "recording-delay-hint",
        "Recordings are moved this many samples earlier than the delays the audio system reports ask for (later when negative).",
        figure(look, typing, Figure::RecordingDelay, true),
    );
    let measure = button("recording-delay-measure", "Measure…")
        .on_click(look.act(|s| s.ui.recording_delay.window = true));
    let info = s.audio_info.as_ref();
    let latency = info
        .and_then(|i| i.latency_ms())
        .map(|ms| trf("Output {} ms", &[&format!("{ms:.1}")]));
    let rate = info.map(|i| trf("{} Hz", &[&i.sample_rate]));
    let desktop = cfg!(any(target_os = "macos", target_os = "linux", windows));
    body()
        .child(row("Output Device").child(device))
        .child(row("I/O Buffer Size").child(buffer).child(say("Samples")))
        .child(row("Processing Threads").child(processing))
        .children(desktop.then(|| {
            let hint = "Reads the input in the same audio thread as the sound going out, so monitoring has no extra stream to wait for and, on one device, no drift. Uses the system's default output and input. If it cannot start, the usual output is used.";
            row("Slipstream").child(hinted("audio-slipstream-hint", hint, slipstream))
        }))
        .child(
            row("Low Latency Mode")
                .child(low)
                .child(say("Limit"))
                .child(limit),
        )
        .child(
            row("Recording Delay")
                .child(delay)
                .child(say("Samples"))
                .child(measure),
        )
        .child(row("Resulting Latency").children(latency))
        .child(row("Sample Rate").children(rate))
        .child(
            indented()
                .text_color(look.theme.text_dim)
                .child(say("Inputs are chosen with the Input slot of each audio track.")),
        )
}

pub(super) fn delay_window(look: &Look) -> Div {
    let delay = &look.view().recording_delay;
    let (channels, rate) = channels_and_rate(look.view());
    let project = look.project();
    let idle = delay.running.is_none() && !project.playing && !project.recording;
    let channel = pop_up(
        look,
        "delay-channel",
        (delay.channel + 1).to_string(),
        70.0,
        move |s| {
            let chosen = s.ui.recording_delay.channel;
            (0..channels)
                .map(|c| Item::checked((c + 1).to_string(), c == chosen, c))
                .collect()
        },
        |s, c| s.ui.recording_delay.channel = c,
    );
    let start = button("delay-measure", "Measure")
        .disabled(!idle)
        .on_click(look.on_shell(|shell, window, cx| {
            let waker = shell.waker();
            measure(&mut shell.session.ui, &waker);
            shell.acted(window, cx);
        }));
    let found = match &delay.result {
        Some(Ok(m)) => {
            let (value, text) = found_text(m, rate);
            let take = button("delay-use", "Use This Value").on_click(look.act(move |s| {
                s.ui.recording_delay.samples = value;
                s.ui.recording_delay.save();
            }));
            Some(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(dp(6.0))
                    .child(text)
                    .child(take),
            )
        }
        Some(Err(e)) => Some(div().child(error_text(e))),
        None => None,
    };
    body()
        .debug_selector(|| "recording-delay-window".to_string())
        .child(say(
            "Connect an output to an input with a cable, turn monitoring of that input off, stop playback, then measure.",
        ))
        .child(
            line()
                .child(say("Input Channel"))
                .child(channel)
                .child(start),
        )
        .children(delay.running.is_some().then(|| say("Measuring…")))
        .children(found)
}
