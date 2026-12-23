//! The interface of [`prowave_studio::lantern`].
pub(crate) use prowave_studio::lantern::*;

use crate::i18n::tr;
use crate::midi_out::MidiOut;
use crate::model::Project;
use egui::{Color32, RichText, ScrollArea};
use std::time::Duration;
use web_time::Instant;

/// How often the window asks the system for its ports again.
const PORT_REFRESH: Duration = Duration::from_secs(3);

/// Fills the list with a short, made-up session (for the layout pictures): a track's notes
/// going out, a keyboard coming in, and two clocks running.
pub fn demo() {
    // Times from a few seconds in, so none is before the start.
    let now = now_secs().max(6.0);
    let mut log = log();
    let rows: [(f64, Dir, &str, &[u8]); 9] = [
        (4.2, Dir::Out, "IAC Driver Bus 1", &[0xc0, 4]),
        (3.9, Dir::Out, "IAC Driver Bus 1", &[0xb0, 7, 100]),
        (3.5, Dir::In, "Keystation 49", &[0x90, 60, 96]),
        (3.4, Dir::Out, "IAC Driver Bus 1", &[0x90, 64, 90]),
        (3.1, Dir::In, "Keystation 49", &[0xb0, 64, 127]),
        (2.6, Dir::In, "Keystation 49", &[0xe0, 0, 72]),
        (2.0, Dir::Out, "IAC Driver Bus 1", &[0x80, 64, 0]),
        (
            1.2,
            Dir::Out,
            "IAC Driver Bus 1",
            &[0xf0, 0x7e, 0x7f, 6, 1, 0xf7],
        ),
        (0.4, Dir::In, "Keystation 49", &[0x80, 60, 40]),
    ];
    for (ago, dir, port, bytes) in rows {
        log.add(dir, port, bytes, now - ago);
    }
    for k in 0..40 {
        let t = now - 1.0 + f64::from(k) * 0.020_833;
        log.add(
            Dir::Out,
            "IAC Driver Bus 1",
            &[0xf8],
            t + 0.000_08 * f64::from(k % 3),
        );
        log.add(Dir::In, "Keystation 49", &[0xf8], t + 0.0004);
    }
}

/// Empties the activity list (the clock readings go on).
pub fn clear() {
    log().entries.clear();
}

/// The tracks of `p` that send to `port`, by name.
fn tracks_sending_to(p: &Project, port: &str) -> Vec<String> {
    crate::midi_out::routes_of(p)
        .iter()
        .zip(&p.tracks)
        .filter(|(r, _)| r.port.as_deref() == Some(port))
        .map(|(_, t)| t.name.clone())
        .collect()
}

/// A port's name cut to fit a column.
fn short(name: &str, width: usize) -> String {
    if name.chars().count() <= width {
        name.to_string()
    } else {
        let head: String = name.chars().take(width.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

/// Draws the window while it is open.
pub fn show(ctx: &egui::Context, p: &Project, state: &mut Lantern, out: Option<&MidiOut>) {
    if !state.open {
        return;
    }
    if state.refreshed.is_none_or(|t| t.elapsed() >= PORT_REFRESH) {
        state.out_ports = crate::midi_out::ports();
        state.in_ports = input_ports();
        state.refreshed = Some(Instant::now());
        if state
            .test_port
            .as_ref()
            .is_none_or(|t| !state.out_ports.contains(t))
        {
            state.test_port = state.out_ports.first().cloned();
        }
    }
    let mut open = true;
    egui::Window::new(tr("Lantern"))
        .open(&mut open)
        .default_size([680.0, 560.0])
        .show(ctx, |ui| {
            ports_section(ui, p, state);
            ui.separator();
            let (entries, clocks) = match (&state.frozen, state.paused) {
                (Some(frozen), true) => frozen.clone(),
                _ => log().snapshot(now_secs()),
            };
            ui.label(RichText::new(tr("Clock")).strong());
            if clocks.is_empty() {
                ui.label(RichText::new(tr("Nothing yet")).weak());
            }
            for c in &clocks {
                let arrow = if c.dir == Dir::Out { "→" } else { "←" };
                ui.monospace(format!(
                    "{arrow} {}   {:.1} BPM   ±{:.2} ms",
                    short(&c.port, 32),
                    c.bpm,
                    c.jitter_ms
                ));
            }
            ui.separator();
            tools_section(ui, state, out);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Activity")).strong());
                let label = if state.paused {
                    tr("Resume")
                } else {
                    tr("Pause")
                };
                if ui.button(label).clicked() {
                    state.paused = !state.paused;
                    state.frozen = state.paused.then(|| (entries.clone(), clocks.clone()));
                }
                if ui.button(tr("Clear")).clicked() {
                    clear();
                    state.frozen = None;
                    state.paused = false;
                }
            });
            if entries.is_empty() {
                ui.label(RichText::new(tr("Nothing yet")).weak());
            }
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for e in &entries {
                    let (arrow, colour) = match e.dir {
                        Dir::Out => ("→", Color32::from_rgb(0xe8, 0xb4, 0x5a)),
                        Dir::In => ("←", Color32::from_rgb(0x6f, 0xb2, 0xff)),
                    };
                    ui.monospace(
                        RichText::new(format!(
                            "{:9.3}  {arrow} {:<26} {}",
                            e.at,
                            short(&e.port, 26),
                            describe(&e.bytes, e.len)
                        ))
                        .color(colour),
                    );
                }
            });
        });
    state.open = open;
    ctx.request_repaint_after(Duration::from_millis(100));
}

/// The output and input ports, with what the project sends to each.
fn ports_section(ui: &mut egui::Ui, p: &Project, state: &Lantern) {
    ui.columns(2, |cols| {
        cols[0].label(RichText::new(tr("Output")).strong());
        if state.out_ports.is_empty() {
            cols[0].label(RichText::new(tr("No ports")).weak());
        }
        for port in &state.out_ports {
            let mut badges: Vec<String> = Vec::new();
            if p.midi_clock_out.as_deref() == Some(port.as_str()) {
                badges.push(tr("Clock").to_string());
            }
            if p.mtc_out.as_deref() == Some(port.as_str()) {
                badges.push("MTC".to_string());
            }
            badges.extend(tracks_sending_to(p, port));
            let text = if badges.is_empty() {
                short(port, 40)
            } else {
                format!("{}  ({})", short(port, 30), badges.join(", "))
            };
            cols[0].label(text);
        }
        cols[1].label(RichText::new(tr("Input")).strong());
        if state.in_ports.is_empty() {
            cols[1].label(RichText::new(tr("No ports")).weak());
        }
        for port in &state.in_ports {
            let mut badges: Vec<String> = Vec::new();
            if p.midi_clock_in.as_deref() == Some(port.as_str()) {
                badges.push(tr("Clock").to_string());
            }
            let text = if badges.is_empty() {
                short(port, 40)
            } else {
                format!("{}  ({})", short(port, 30), badges.join(", "))
            };
            cols[1].label(text);
        }
    });
}

/// The test note and All Notes Off, to the chosen port and channel.
fn tools_section(ui: &mut egui::Ui, state: &mut Lantern, out: Option<&MidiOut>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Port"));
        let shown = state
            .test_port
            .as_deref()
            .map_or_else(|| tr("No ports").to_string(), |t| short(t, 30));
        egui::ComboBox::from_id_salt("lantern_port")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for port in &state.out_ports {
                    ui.selectable_value(&mut state.test_port, Some(port.clone()), port);
                }
            });
        ui.label(tr("Channel"));
        ui.add(egui::DragValue::new(&mut state.test_channel).range(1..=16));
        let ready = out.is_some() && state.test_port.is_some();
        if ui
            .add_enabled(ready, egui::Button::new(tr("Send Test Note")))
            .clicked()
        {
            if let (Some(out), Some(port)) = (out, state.test_port.as_deref()) {
                out.test_note(port, state.test_channel);
            }
        }
        if ui
            .add_enabled(ready, egui::Button::new(tr("All Notes Off")))
            .clicked()
        {
            if let (Some(out), Some(port)) = (out, state.test_port.as_deref()) {
                out.all_notes_off(port);
            }
        }
    });
}

#[cfg(test)]
use std::collections::VecDeque;

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks(gap: f64, n: usize) -> VecDeque<f64> {
        (0..n).map(|i| 10.0 + i as f64 * gap).collect()
    }

    #[test]
    fn notes_are_named_as_logic_names_them() {
        assert_eq!(note_name(60), "C3");
        assert_eq!(note_name(61), "C#3");
        assert_eq!(note_name(21), "A-1");
        assert_eq!(note_name(0), "C-2");
        assert_eq!(note_name(127), "G8");
    }

    #[test]
    fn messages_are_described_in_words() {
        let d = |b: &[u8]| describe(b, b.len());
        assert_eq!(d(&[0x90, 60, 100]), "Note On C3 velocity 100, channel 1");
        assert_eq!(d(&[0x90, 60, 0]), "Note Off C3, channel 1");
        assert_eq!(d(&[0x8f, 60, 64]), "Note Off C3 velocity 64, channel 16");
        assert_eq!(
            d(&[0xb2, 64, 127]),
            "Controller 64 Sustain = 127, channel 3"
        );
        assert_eq!(d(&[0xb0, 20, 5]), "Controller 20 = 5, channel 1");
        assert_eq!(d(&[0xc0, 0]), "Program Change 1, channel 1");
        assert_eq!(d(&[0xd0, 77]), "Channel Pressure 77, channel 1");
        assert_eq!(d(&[0xa0, 61, 9]), "Key Pressure C#3 9, channel 1");
        assert_eq!(d(&[0xe0, 0, 64]), "Pitch Bend +0, channel 1");
        assert_eq!(d(&[0xe0, 127, 127]), "Pitch Bend +8191, channel 1");
        assert_eq!(d(&[0xe0, 0, 0]), "Pitch Bend -8192, channel 1");
        assert_eq!(
            describe(&[0xf0, 0x7e, 0x7f], 120),
            "System Exclusive, 120 bytes"
        );
        assert_eq!(d(&[0xf2, 0x00, 0x01]), "Song Position 128");
        assert_eq!(d(&[0xf1, 0x35]), "Time Code Quarter Frame 3");
        assert_eq!(d(&[0xfa]), "Start");
        assert_eq!(d(&[0xfc]), "Stop");
        assert_eq!(d(&[0xff]), "System Reset");
        assert_eq!(d(&[0x40]), "Data byte 40");
        assert_eq!(d(&[]), "");
        // Missing data bytes read as zero instead of failing.
        assert_eq!(d(&[0x90]), "Note Off C-2, channel 1");
    }

    #[test]
    fn the_clock_gives_a_tempo_and_how_steady_it_is() {
        // 20.833 ms between ticks is 120 BPM, and perfectly even has no jitter.
        let (bpm, jitter) = clock_reading(&ticks(60.0 / 120.0 / 24.0, 50)).expect("enough ticks");
        assert!((bpm - 120.0).abs() < 1e-9, "{bpm}");
        assert!(jitter < 1e-9, "{jitter}");
        let (bpm, _) = clock_reading(&ticks(60.0 / 90.0 / 24.0, 20)).expect("enough ticks");
        assert!((bpm - 90.0).abs() < 1e-9, "{bpm}");
        // Alternate ticks 1 ms early and late: a jitter of about 1 ms.
        let mut t = VecDeque::new();
        let mut at = 5.0;
        for i in 0..40 {
            at += 0.020_833 + if i % 2 == 0 { 0.001 } else { -0.001 };
            t.push_back(at);
        }
        let (_, jitter) = clock_reading(&t).expect("enough ticks");
        assert!((jitter - 1.0).abs() < 0.1, "{jitter}");
        // Too few ticks, or none that move, say nothing.
        assert_eq!(clock_reading(&ticks(0.02, 5)), None);
        assert_eq!(clock_reading(&ticks(0.0, 30)), None);
    }

    #[test]
    fn the_log_keeps_messages_and_reads_the_clock_apart() {
        let mut log = Log::default();
        log.add(Dir::Out, "A", &[0x90, 60, 100], 1.0);
        log.add(Dir::In, "B", &[0xb0, 1, 5], 2.0);
        log.add(Dir::In, "B", &[0xfe], 2.5);
        log.add(Dir::In, "B", &[], 2.6);
        for i in 0..30 {
            log.add(Dir::Out, "A", &[0xf8], 3.0 + f64::from(i) * 0.020_833);
        }
        let (entries, clocks) = log.snapshot(3.6);
        // Newest first; ticks, Active Sensing and empty messages are not rows.
        assert_eq!(entries.len(), 2);
        assert_eq!((entries[0].port.as_str(), entries[0].at), ("B", 2.0));
        assert_eq!(entries[1].dir, Dir::Out);
        assert_eq!(clocks.len(), 1);
        assert_eq!((clocks[0].port.as_str(), clocks[0].dir), ("A", Dir::Out));
        assert!((clocks[0].bpm - 120.0).abs() < 0.01, "{}", clocks[0].bpm);
        // A clock that stopped is no longer shown.
        let (_, later) = log.snapshot(9.0);
        assert!(later.is_empty());
    }

    #[test]
    fn the_list_is_bounded_and_a_stopped_clock_starts_over() {
        let mut log = Log::default();
        for i in 0..MAX_ENTRIES + 50 {
            log.add(Dir::In, "A", &[0x90, 60, 100], i as f64);
        }
        let (entries, _) = log.snapshot(0.0);
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].at, (MAX_ENTRIES + 49) as f64, "the newest stay");
        // A long message keeps its length but not all its bytes.
        let mut sysex = vec![0xf0];
        sysex.extend(std::iter::repeat_n(0x11, 5000));
        sysex.push(0xf7);
        log.add(Dir::Out, "A", &sysex, 1e6);
        let (entries, _) = log.snapshot(0.0);
        assert_eq!((entries[0].bytes.len(), entries[0].len), (MAX_BYTES, 5002));
        // Ticks 5 s apart are two clocks, not one slow one.
        let mut log = Log::default();
        for i in 0..20 {
            log.add(Dir::In, "C", &[0xf8], f64::from(i) * 0.02);
        }
        log.add(Dir::In, "C", &[0xf8], 20.0);
        let (_, clocks) = log.snapshot(20.1);
        assert!(clocks.is_empty(), "one tick after a gap says nothing yet");
        // The ticks of a port are bounded too.
        let mut log = Log::default();
        for i in 0..500 {
            log.add(Dir::In, "C", &[0xf8], f64::from(i) * 0.02);
        }
        assert!(log.ticks.values().all(|t| t.len() <= MAX_TICKS));
    }

    #[test]
    fn the_tracks_sending_to_a_port_are_the_external_midi_tracks_routed_to_it() {
        use crate::model::TrackKind;
        let mut p = Project::empty();
        let a = p.add_track(TrackKind::ExternalMidi);
        p.tracks[a].midi_port = Some("IAC Bus".to_string());
        let b = p.add_track(TrackKind::ExternalMidi);
        p.tracks[b].midi_port = Some("Other".to_string());
        // An instrument track that has a stale port left over does not send there.
        let c = p.add_track(TrackKind::Instrument);
        p.tracks[c].midi_port = Some("IAC Bus".to_string());
        assert_eq!(tracks_sending_to(&p, "IAC Bus"), [p.tracks[a].name.clone()]);
        assert!(tracks_sending_to(&p, "Nowhere").is_empty());
    }

    #[test]
    fn the_window_opens_from_the_menu_and_draws_in_every_state() {
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        let mut s = crate::UiState::new();
        let mut h = Harness::new(1000.0, 800.0);
        // Closed, it draws nothing and asks nothing of the system.
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &p, &mut s.lantern, None));
        }
        assert!(!s.lantern.open && s.lantern.refreshed.is_none());
        // Window > Lantern opens it and has it list the ports again.
        assert!(crate::menus::enabled("Lantern", &p, &s));
        crate::menus::apply("Lantern", &mut p, &mut s);
        assert!(s.lantern.open && s.lantern.refreshed.is_none());
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &p, &mut s.lantern, None));
        }
        assert!(s.lantern.open && s.lantern.refreshed.is_some());
        // Paused, with a long list, a System Exclusive message and every clock, it still draws.
        let entries: Vec<Entry> = (0..300)
            .map(|i| Entry {
                dir: if i % 2 == 0 { Dir::In } else { Dir::Out },
                port: "A port with a very long name that has to be cut to fit".to_string(),
                bytes: vec![0xf0, 1, 2, 3],
                len: 5000,
                at: f64::from(i),
            })
            .collect();
        let clocks = vec![ClockReading {
            dir: Dir::Out,
            port: "IAC".to_string(),
            bpm: 120.0,
            jitter_ms: 0.03,
        }];
        s.lantern.paused = true;
        s.lantern.frozen = Some((entries, clocks));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &p, &mut s.lantern, None));
        }
        assert!(s.lantern.open);
    }

    #[test]
    fn long_port_names_are_cut_to_fit() {
        assert_eq!(short("IAC Driver Bus 1", 40), "IAC Driver Bus 1");
        assert_eq!(short("A very long MIDI port name indeed", 10), "A very lo…");
        assert_eq!(short("é".repeat(50).as_str(), 5).chars().count(), 5);
    }
}
