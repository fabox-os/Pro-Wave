//! Live Loops commands: scenes, the selected track's cells and the start grid.
use super::Reg;
use crate::keys::command::{Command, Scope};
use crate::live::Quantize;
use egui::{Key, Modifiers};

const GROUP: &str = "Live Loops";

pub(super) fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    reg.numbered(
        "live.scene_",
        "Start Scene {}",
        1..=8,
        |n| n.to_string(),
        |p, s, n| s.live.start_scene(p, scene(n)),
    );
    reg.numbered(
        "live.cell_",
        "Trigger Cell {} of Selected Track",
        1..=8,
        |n| n.to_string(),
        |p, s, n| {
            let track = p.selected_track;
            s.live.press(p, track, scene(n));
            s.live.release(p);
        },
    );
    reg.cmd("live.stop_all", "Stop All Cells", |p, s| s.live.stop_all(p))
        .key(Modifiers::COMMAND, Key::Enter);
    reg.cmd("live.stop_track", "Stop Cells of Selected Track", |p, s| {
        s.live.stop(p, p.selected_track);
    });
    reg.cmd("live.back_to_tracks", "Back to Tracks", |p, s| {
        s.live.back_to_tracks(p);
    });
    reg.cmd("live.quantize_off", "Cell Start Quantize: Off", |p, _| {
        p.live.quantize = Quantize::Off;
    });
    reg.cmd("live.quantize_16", "Cell Start Quantize: 1/16", |p, _| {
        p.live.quantize = Quantize::Sixteenth;
    });
    reg.cmd("live.quantize_8", "Cell Start Quantize: 1/8", |p, _| {
        p.live.quantize = Quantize::Eighth;
    });
    reg.cmd("live.quantize_4", "Cell Start Quantize: 1/4", |p, _| {
        p.live.quantize = Quantize::Quarter;
    });
    reg.cmd("live.quantize_2", "Cell Start Quantize: 1/2", |p, _| {
        p.live.quantize = Quantize::Half;
    });
    reg.cmd("live.quantize_bar", "Cell Start Quantize: 1 Bar", |p, _| {
        p.live.quantize = Quantize::Bar;
    });
    reg.cmd(
        "live.quantize_2_bars",
        "Cell Start Quantize: 2 Bars",
        |p, _| {
            p.live.quantize = Quantize::TwoBars;
        },
    );
    reg.cmd(
        "live.quantize_4_bars",
        "Cell Start Quantize: 4 Bars",
        |p, _| {
            p.live.quantize = Quantize::FourBars;
        },
    );
}

/// Scenes are numbered from 1 for the user.
fn scene(n: u16) -> u8 {
    u8::try_from(n - 1).unwrap_or(0)
}
