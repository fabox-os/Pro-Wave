//! What the tests of the faces that keep settings in a bank read back.

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, VisualTestContext};
use prowave_document::fx_banks;
use prowave_document::model::Insert;
use prowave_engine::FxKind;
use prowave_gpui::shell::Shell;

use super::{change, read};

/// Puts an effect of `kind` in the first slot of the first track, opens its window and returns
/// its key.
pub fn open_face(shell: &Entity<Shell>, cx: &mut VisualTestContext, insert: Insert) -> u32 {
    change(shell, cx, |s| s.project.tracks[0].inserts = vec![insert]);
    change(shell, cx, |s| s.ui.mixer.fx_window = Some((0, 0)));
    read(shell, cx, |s| {
        s.ui.mixer.plugin_windows.current().unwrap_or(0)
    })
}

pub fn insert(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Insert {
    read(shell, cx, |s| s.project.tracks[0].inserts[0])
}

pub fn bank(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<f32> {
    let insert = insert(shell, cx);
    fx_banks::of(insert.kind, insert.bank)
}

pub fn param(shell: &Entity<Shell>, cx: &mut VisualTestContext, param: usize) -> f32 {
    insert(shell, cx).params[param]
}

/// An effect of `kind` with `bank` in place of its own.
pub fn with_bank(kind: FxKind, bank: &[f32]) -> Insert {
    Insert {
        bank: Some(fx_banks::intern(bank)),
        ..Insert::new(kind)
    }
}

pub fn right_click_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
}
