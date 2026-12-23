//! Keeps a panel's window in front of the window that opened it. `WindowKind::Floating` does it
//! on Linux and macOS; GPUI's Windows backend ignores that kind, so the owner is set here.

pub(super) use imp::{keep_above, owner_of};

#[cfg(all(windows, target_pointer_width = "64"))]
mod imp {
    use gpui::{AnyWindowHandle, App, Window};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[derive(Clone, Copy)]
    pub struct Owner(isize);

    /// `GWLP_HWNDPARENT`: on a top-level window, this index sets the owner, which Windows
    /// always keeps behind the windows it owns.
    const GWLP_HWNDPARENT: i32 = -8;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowLongPtrW(window: isize, index: i32, value: isize) -> isize;
    }

    fn hwnd(window: &Window) -> Option<isize> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
            _ => None,
        }
    }

    pub fn owner_of(window: &Window) -> Option<Owner> {
        hwnd(window).map(Owner)
    }

    pub fn keep_above(panel: AnyWindowHandle, owner: Option<Owner>, cx: &mut App) {
        let Some(Owner(owner)) = owner else { return };
        let _ = panel.update(cx, |_, window, _| {
            if let Some(panel) = hwnd(window) {
                // SAFETY: both handles come from GPUI windows of this thread, and user32
                // only fails the call on a handle that no longer names a window.
                unsafe { SetWindowLongPtrW(panel, GWLP_HWNDPARENT, owner) };
            }
        });
    }
}

#[cfg(not(all(windows, target_pointer_width = "64")))]
mod imp {
    use gpui::{AnyWindowHandle, App, Window};

    #[derive(Clone, Copy)]
    pub struct Owner;

    pub fn owner_of(_: &Window) -> Option<Owner> {
        None
    }

    pub fn keep_above(_: AnyWindowHandle, _: Option<Owner>, _: &mut App) {}
}
