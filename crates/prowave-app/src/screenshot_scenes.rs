//! Sets up the scenes the screenshot mode pictures.
use super::*;
use crate::egui_edge::ContextWaker;

/// The Flex and Smart Tempo layout pictures (`PROWAVE_SHOT_SCENE=flex…`): a drum loop on an
/// audio track, made in the temporary folder, with Flex markers, a Flex Pitch MIDI track and
/// a Groove Track; `flexeditor` opens the Smart Tempo Editor on it, `flexmenu` the loop's
/// right-click menu and `flexgroove` a track's.
pub(crate) fn shot_flex_scene(app: &mut App, ctx: &egui::Context, kind: &str) {
    let dir = std::env::temp_dir().join("prowave-shots");
    let _ = std::fs::create_dir_all(&dir);
    let wav = dir.join("Drum Loop.wav");
    // Two bars of a 96 BPM beat: kick, snare and hats, a little late here and there.
    let rate = 44_100usize;
    let beat = 60.0 / 96.0;
    let frames = (beat * 8.0 * 2.0 * rate as f64) as usize;
    let mut v = vec![0f32; frames];
    let mut seed = 7u32;
    for k in 0..32 {
        let t = k as f64 * beat / 2.0 + if k % 4 == 3 { 0.025 } else { 0.0 };
        let at = (t * rate as f64) as usize;
        let (len, level, low) = match k % 4 {
            0 => (9000, 0.9, true),
            2 => (6000, 0.8, false),
            _ => (2500, 0.07, false),
        };
        for i in 0..len {
            if at + i >= frames {
                break;
            }
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            let decay = (-(i as f32) / (len as f32 / 5.0)).exp();
            let body = if low {
                (i as f32 * 60.0 * std::f32::consts::TAU / rate as f32).sin()
            } else {
                noise
            };
            v[at + i] += body * level * decay;
        }
    }
    let stereo: Vec<f32> = v.iter().flat_map(|s| [*s, *s]).collect();
    if prowave_engine::write_wav(&wav, &stereo, rate as u32).is_err() {
        return;
    }
    let pr = &mut app.session.project;
    pr.position_beats = 0.0;
    if import::import_audio(pr, &wav, &ctx.waker()).is_err() {
        return;
    }
    let t = pr.tracks.len() - 1;
    pr.tracks[t].regions[0].start_bar = 3.0;
    // Move the audio track near the top, where the pictures see it.
    let track = pr.tracks.remove(t);
    pr.tracks.insert(5, track);
    let t = 5;
    flex_edit::set_mode(pr, t, 0, prowave_engine::FlexMode::Rhythmic);
    if let Some(f) = pr.tracks[t].regions[0]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    {
        f.markers = flex_edit::markers_from(
            (1..32).map(|k| (k as f64 * beat / 2.0, k as f64 * beat / 2.0 * 0.98)),
        );
    }
    groove::set_groove_track(pr, Some(t));
    pr.tracks[0].params.follow_groove = true;
    pr.selected_track = t;
    app.session.ui.tracks.select_only(t, 0);
    match kind {
        "editor" => smart_tempo::open_editor(&app.session.project, &mut app.session.ui, t, 0),
        "menu" => app.session.ui.tracks.shot_menu = Some((t, Some(0))),
        "groove" => app.session.ui.tracks.shot_menu = Some((0, None)),
        _ => {}
    }
}

/// The Mixer layout pictures (`PROWAVE_SHOT_SCENE=mix…`): the demo project playing, with two
/// Aux strips (a reverb and a delay), sends to them, effects on the strips, a compressor
/// working, and automation in its different modes. `mixfx` also opens the compressor's window,
/// `mixeq` the Channel EQ's, `mixspace` the Space Designer's and `mixauto` the Automation editor;
/// `mixplugin` puts a hosted plug-in on a strip and opens its window, `mixplugins` opens the
/// Plugin Manager, `mixnewtrack` the Create New Track dialog.
pub(crate) fn shot_mixer_scene(app: &mut App, ctx: &egui::Context, kind: &str) {
    use model::{AutoMode, AutoTarget, Insert, SendSlot, TrackKind};
    use prowave_engine::FxKind;
    let p = &mut app.session.project;
    let aux = |p: &mut model::Project, name: &str, kind: FxKind, mix: usize| {
        let i = p.add_track(TrackKind::Aux);
        p.tracks[i].name = name.into();
        let mut fx = Insert::new(kind);
        fx.params[mix] = 1.0;
        p.tracks[i].inserts = vec![fx];
        p.tracks[i].volume_db = -4.0;
    };
    aux(p, "Hall Reverb", FxKind::Reverb, 3);
    aux(p, "Echo", FxKind::Delay, 4);
    let at =
        |p: &model::Project, name: &str| p.tracks.iter().position(|t| t.name == name).unwrap_or(0);
    let piano = at(p, "Classic Electric Piano");
    let grand = at(p, "Steinway Grand Piano");
    let pad = at(p, "Analog Pad");
    let drums = at(p, "Drummer");
    let bass = at(p, "Electric Bass");
    let vocal = at(p, "Lead Vocal");
    for (t, a, b) in [
        (piano, 0.45, 0.30),
        (grand, 0.35, 0.0),
        (pad, 0.60, 0.25),
        (bass, 0.20, 0.0),
        (vocal, 0.58, 0.42),
    ] {
        let mut v = vec![SendSlot {
            bus: Some(1),
            level: a,
            pre: t == pad,
            tap: Default::default(),
        }];
        if b > 0.0 {
            v.push(SendSlot {
                bus: Some(2),
                level: b,
                pre: false,
                tap: Default::default(),
            });
        }
        p.tracks[t].sends = v;
    }
    // A broad boost low and high, a notch in the middle.
    let mut eq = Insert::new(FxKind::ChannelEq);
    let old = prowave_fx::channel_eq::from_three_band(&[4.0, -3.5, 600.0, 1.4, 5.0]);
    eq.params[..old.len()].copy_from_slice(&old);
    p.tracks[piano].inserts = vec![Insert::new(FxKind::Delay), eq];
    let mut eq2 = Insert::new(FxKind::ChannelEq);
    let old = prowave_fx::channel_eq::from_three_band(&[-2.0, 5.0, 2500.0, 0.9, 1.0]);
    eq2.params[..old.len()].copy_from_slice(&old);
    let mut comp = Insert::new(FxKind::Compressor);
    comp.params[0] = -34.0;
    comp.params[1] = 6.0;
    if kind == "vortex" {
        // The Vortex Pulse pedal, with a good deal of Sustain.
        comp = Insert::new(FxKind::VortexPulse);
        comp.params[prowave_engine::vortex_pulse::idx::SUSTAIN] = 7.0;
        comp.params[prowave_engine::vortex_pulse::idx::LEVEL] = 7.0;
    }
    if kind == "plumbline" {
        // Plumbline in A minor, retuning in 35 ms.
        comp = Insert::new(FxKind::Plumbline);
        comp.params[0] = 10.0;
        comp.params[1] = 2.0;
        comp.params[3] = 35.0;
    }
    if kind == "hornet" {
        // The Hornet Compressor's faceplate, with the Input up and a fast attack.
        comp = Insert::new(FxKind::FetComp);
        comp.params[prowave_engine::hornet::idx::INPUT] = 14.0;
        comp.params[prowave_engine::hornet::idx::ATTACK] = 6.0;
    }
    p.tracks[grand].inserts = vec![eq2, comp];
    let mut multi = Insert::new(FxKind::MultiEq);
    multi.params[..16].copy_from_slice(&[
        70.0, 3.0, 200.0, -4.0, 1.2, 700.0, 2.5, 1.5, 2200.0, -3.0, 2.0, 5500.0, 5.0, 1.0, 11000.0,
        -2.0,
    ]);
    p.tracks[pad].inserts = vec![Insert::new(FxKind::Chorus), multi];
    // A noise gate and a limiter on the vocal, and a group of the two pianos.
    let mut gate = Insert::new(FxKind::Gate);
    gate.params[0] = -38.0;
    let mut limiter = Insert::new(FxKind::Limiter);
    limiter.params[0] = 9.0;
    limiter.params[1] = -3.0;
    p.tracks[vocal].inserts = vec![gate, limiter];
    if let Some(g) = p.add_group("Keys") {
        p.assign_group(piano, Some(g));
        p.assign_group(grand, Some(g));
    }
    for (t, mode) in [
        (piano, AutoMode::Read),
        (grand, AutoMode::Read),
        (pad, AutoMode::Touch),
        (drums, AutoMode::Latch),
        (bass, AutoMode::Off),
    ] {
        p.tracks[t].auto.mode = mode;
    }
    for (beat, db) in [
        (0.0, -9.0),
        (16.0, -3.2),
        (32.0, -9.0),
        (48.0, -1.0),
        (64.0, -12.0),
    ] {
        p.tracks[piano].auto.set_point(AutoTarget::Volume, beat, db);
    }
    for (beat, pan) in [(0.0, -0.6), (24.0, 0.6), (48.0, -0.2)] {
        p.tracks[piano].auto.set_point(AutoTarget::Pan, beat, pan);
    }
    p.tracks[grand]
        .auto
        .set_point(AutoTarget::Volume, 0.0, -4.0);
    // The Tape Delay's feedback follows a lane with bent stretches.
    let feedback = AutoTarget::Fx { slot: 0, param: 1 };
    for (beat, v) in [(0.0, 0.2), (16.0, 0.8), (40.0, 0.35), (60.0, 0.9)] {
        p.tracks[piano].auto.set_point(feedback, beat, v);
    }
    p.tracks[piano].auto.fx[0].points[0].curve = 0.7;
    p.tracks[piano].auto.fx[0].points[1].curve = -0.6;
    p.tracks[piano].auto.shown = feedback;
    let (piano_t, grand_t) = (piano, grand);
    p.selected_track = grand_t;
    p.position_beats = 16.0;
    p.playing = true;
    app.session.ui.show_mixer = true;
    app.session.ui.bottom = Bottom::Mixer;
    match kind {
        "fx" | "hornet" | "vortex" | "plumbline" => {
            app.session.ui.mixer.fx_window = Some((grand_t, 1));
            if kind == "plumbline" {
                #[allow(deprecated)]
                let id = egui::Id::new(("plumbline_window", grand_t, 1usize));
                plumbline_ui::seed_history(ctx, id);
            }
        }
        "lantern" => {
            app.session.ui.lantern.open = true;
            lantern::demo();
        }

        "tidegauge" => app.session.ui.tidegauge.open = true,
        "tidegaugek" => {
            app.session.ui.tidegauge.open = true;
            app.session.ui.tidegauge.k_scale = Some(14);
        }
        // The Chartroom with "mix" typed.
        "chartroom" => {
            chartroom::toggle(&mut app.session.ui.chartroom);
            app.session.ui.chartroom.type_for_picture("mix");
        }

        "skimmer" => app.session.ui.skimmer.open = true,

        "tideswing" | "riptide" | "breakwater" | "whitecap" => {
            let kind = match kind {
                "riptide" => FxKind::FreqShift,
                "breakwater" => FxKind::SoftClip,
                "whitecap" => FxKind::Transient,
                _ => FxKind::AutoPan,
            };
            let mut insert = Insert::new(kind);
            if kind == FxKind::FreqShift {
                insert.params[prowave_engine::riptide::idx::SHIFT] = 140.0;
                insert.params[prowave_engine::riptide::idx::FEEDBACK] = 35.0;
            }
            app.session.project.tracks[grand_t].inserts[1] = insert;
            app.session.ui.mixer.fx_window = Some((grand_t, 1));
        }
        "eq" => app.session.ui.mixer.fx_window = Some((piano_t, 1)),
        "multi" => app.session.ui.mixer.fx_window = Some((pad, 1)),
        "chorus" => app.session.ui.mixer.fx_window = Some((pad, 0)),
        "limiter" => app.session.ui.mixer.fx_window = Some((vocal, 1)),
        "delay" => {
            let echo = app
                .session
                .project
                .tracks
                .iter()
                .position(|t| t.name == "Echo")
                .unwrap_or(0);
            app.session.ui.mixer.fx_window = Some((echo, 0));
        }
        "master" => {
            // The Mastering Glue preset on the Stereo Out strip.
            let mut glue = Insert::new(FxKind::Reverb);
            glue.params = space_designer_ui::mastering_preset(0);
            app.session.project.master_inserts = vec![glue];
            app.session.ui.mixer.fx_window = Some((mixer::MASTER_STRIP, 0));
        }
        "space" => {
            app.session.project.tracks[bass].inserts = vec![Insert::new(FxKind::Reverb)];
            app.session.ui.mixer.fx_window = Some((bass, 0));
        }
        // A hosted plug-in's window: the first Audio Unit the system lists (macOS has its
        // own), since no plug-in file is certain to be installed.
        "plugin" => {
            if let Some(info) = prowave_plugin_host::scan_audio_units().first() {
                let hosted = Insert::new_hosted(hosted_plugins::add(info, None));
                app.session.project.tracks[bass].inserts = vec![hosted];
                app.session.ui.mixer.fx_window = Some((bass, 0));
            }
        }
        "plugins" => app.session.ui.show_plugin_manager = true,
        "newtrack" => app.session.ui.new_track.open(),
        "auto" => {
            app.session.ui.mixer.auto_editor.track = Some(piano_t);
            app.session.ui.mixer.auto_editor.span = 72.0;
        }
        _ => {}
    }
}
