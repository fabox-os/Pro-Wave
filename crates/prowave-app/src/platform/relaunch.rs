//! Linux: when the window cannot be drawn under Wayland (NVIDIA's drivers have done that), the
//! program starts again on X11, through XWayland, as the egui app does. GPUI itself tries every
//! graphics adapter, software ones too, so the egui app's other steps have no counterpart here.

use std::os::unix::process::CommandExt;
use std::process::Command;

/// Set in the new run, so that it is tried once. The egui app counts its steps in it.
const STEP: &str = "PROWAVE_GRAPHICS_STEP";

/// Whether X11 is worth a try after a window that could not be drawn.
fn try_other(tried: bool, wayland: bool, x11: bool) -> bool {
    cfg!(feature = "x11") && !tried && wayland && x11
}

fn set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

/// Replaces this program with a run on X11, with the same arguments, if that is worth a try.
/// Returns only when it is not, or the new run could not be started.
pub fn on_x11() {
    if !try_other(set(STEP), set("WAYLAND_DISPLAY"), set("DISPLAY")) {
        return;
    }
    let program = match std::env::current_exe() {
        Ok(program) => program,
        Err(error) => {
            tracing::error!("could not start again on X11: {error}");
            return;
        }
    };
    tracing::warn!("the window could not be drawn under Wayland; starting again on X11");
    let error = Command::new(program)
        .args(std::env::args_os().skip(1))
        .env(STEP, "1")
        .env_remove("WAYLAND_DISPLAY")
        .exec();
    tracing::error!("could not start again on X11: {error}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x11_is_tried_once_and_only_from_wayland() {
        assert_eq!(try_other(false, true, true), cfg!(feature = "x11"));
        assert!(!try_other(true, true, true));
        assert!(!try_other(false, false, true));
        assert!(!try_other(false, true, false));
    }
}
