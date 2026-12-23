//! The tools of the Tracks area, the snap grid and the drag modes.
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::mooring::DIVISIONS;
use crate::tracks_area::DragMode;
use crate::tracks_area::Snap;
use crate::tracks_area::TrackTool;
use crate::ViewState;

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Tools", Scope::Tracks);
    reg.cmd("tool.eraser", "Eraser Tool", |_, s| {
        tool(s, TrackTool::Eraser)
    });
    reg.cmd("tool.text", "Text Tool", |_, s| tool(s, TrackTool::Text));
    reg.cmd("tool.scissors", "Scissors Tool", |_, s| {
        tool(s, TrackTool::Scissors);
    });
    reg.cmd("tool.glue", "Join Tool", |_, s| tool(s, TrackTool::Glue));
    reg.cmd("tool.mute", "Mute Tool", |_, s| tool(s, TrackTool::Mute));
    reg.cmd("tool.zoom", "Zoom Tool", |_, s| tool(s, TrackTool::Zoom));
    reg.cmd(
        "tool.automation_select",
        "Automation Select Tool",
        |_, s| {
            tool(s, TrackTool::AutomationSelect);
        },
    );
    reg.cmd("tool.automation_curve", "Automation Curve Tool", |_, s| {
        tool(s, TrackTool::AutomationCurve);
    });
    reg.cmd("tool.flex", "Flex Tool", |_, s| tool(s, TrackTool::Flex));
    reg.cmd("tool.gain", "Gain Tool", |_, s| tool(s, TrackTool::Gain));
    reg.cmd("tool.slide", "Slip Tool", |_, s| tool(s, TrackTool::Slide));
    reg.cmd("tool.rotate", "Rotate Tool", |_, s| {
        tool(s, TrackTool::Rotate)
    });

    let mut reg = Reg::new(out, "Snap", Scope::Global);
    reg.cmd("snap.smart", "Snap Mode: Smart", |_, s| {
        snap(s, Snap::Smart)
    });
    reg.cmd("snap.bar", "Snap Mode: Bar", |_, s| snap(s, Snap::Bar));
    reg.cmd("snap.beat", "Snap Mode: Beat", |_, s| snap(s, Snap::Beat));
    reg.cmd("snap.division", "Snap Mode: Division", |_, s| {
        snap(s, Snap::Division);
    });
    reg.cmd("snap.ticks", "Snap Mode: Ticks", |_, s| {
        snap(s, Snap::Ticks)
    });
    reg.cmd("snap.relative", "Snap Relative to Position", |_, s| {
        s.tracks.mooring.relative = !s.tracks.mooring.relative;
    });
    reg.cmd("snap.finer", "Next Higher Division", |_, s| division(s, 1))
        .repeats();
    reg.cmd("snap.coarser", "Next Lower Division", |_, s| {
        division(s, -1)
    })
    .repeats();
    reg.numbered(
        "snap.division_",
        "Set Division to {}",
        DIVISIONS,
        crate::mooring::division_label,
        |_, s, n| s.tracks.mooring.division = n,
    );
    reg.cmd("drag.overlap", "Drag Mode: Overlap", |_, s| {
        drag(s, DragMode::Overlap);
    });
    reg.cmd("drag.no_overlap", "Drag Mode: No Overlap", |_, s| {
        drag(s, DragMode::NoOverlap);
    });
    reg.cmd("drag.crossfade", "Drag Mode: X-Fade", |_, s| {
        drag(s, DragMode::XFade);
    });
    reg.cmd("drag.shuffle_right", "Drag Mode: Shuffle R", |_, s| {
        drag(s, DragMode::ShuffleR);
    });
    reg.cmd("drag.shuffle_left", "Drag Mode: Shuffle L", |_, s| {
        drag(s, DragMode::ShuffleL);
    });
}

fn tool(s: &mut ViewState, tool: TrackTool) {
    s.tracks.tool = tool;
}

fn snap(s: &mut ViewState, snap: Snap) {
    s.tracks.snap = snap;
    s.tracks.mooring.on = true;
}

fn drag(s: &mut ViewState, mode: DragMode) {
    s.tracks.drag_mode = mode;
}

fn division(s: &mut ViewState, by: isize) {
    let now = DIVISIONS
        .iter()
        .position(|&d| d == s.tracks.mooring.division)
        .unwrap_or(3);
    let next = now.saturating_add_signed(by).min(DIVISIONS.len() - 1);
    s.tracks.mooring.division = DIVISIONS[next];
}
