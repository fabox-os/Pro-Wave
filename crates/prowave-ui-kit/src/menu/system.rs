//! The pop-up and context menus as macOS's own (`NSMenu`, through `muda`, as the egui app shows
//! them), once the program turns them on with [`use_system_popups`]. Tests and screenshots do
//! not, so there, and on the other systems, the kit draws every menu itself.
//!
//! A system menu runs its own event loop until it closes. Shown from inside a GPUI callback it
//! would keep the application borrowed all that time, so a run-loop timer shows it just after,
//! and the window goes on drawing under it. (A dispatch to the main queue would hold up the
//! queue.)

use gpui::App;

#[cfg(target_os = "macos")]
pub(crate) use mac::show;

/// Shows pop-up and context menus with the system's menus where it has them (macOS). A menu
/// with icons or colour patches is still drawn by the kit.
pub fn use_system_popups(cx: &mut App) {
    #[cfg(target_os = "macos")]
    mac::turn_on(cx);
    #[cfg(not(target_os = "macos"))]
    let _ = cx;
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::ffi::{c_char, c_void, CStr};
    use std::rc::Rc;
    use std::sync::Mutex;

    use futures::channel::oneshot;
    use gpui::{App, Global, Pixels, Point, SharedString, Window};
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{CheckMenuItem, ContextMenu, IsMenuItem, Menu, MenuEvent, MenuItem};
    use muda::{PredefinedMenuItem, Submenu};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use crate::menu::place::Anchoring;
    use crate::menu::popup::MenuSpec;
    use crate::menu::MenuEntry;

    struct SystemPopups;

    impl Global for SystemPopups {}

    /// Who waits for the line picked in the open menu.
    static WAITING: Mutex<Option<oneshot::Sender<String>>> = Mutex::new(None);

    thread_local! {
        /// The menu to show at the next turn of the run loop: it is made and shown on the main
        /// thread.
        static NEXT: RefCell<Option<Open>> = const { RefCell::new(None) };
    }

    struct Open {
        menu: Menu,
        /// The window's view, retained until the menu has closed.
        view: *mut c_void,
        /// Where its top left goes, in points from the view's top left.
        at: (f64, f64),
    }

    pub(super) fn turn_on(cx: &mut App) {
        // muda takes one handler for the life of the process.
        MenuEvent::set_event_handler(Some(|event: MenuEvent| {
            let waiting = WAITING.lock().ok().and_then(|mut w| w.take());
            if let Some(waiting) = waiting {
                // The window that asked may be gone.
                let _ = waiting.send(event.id.0);
            }
        }));
        cx.set_global(SystemPopups);
    }

    /// Whether a line needs what only the kit's own menus draw.
    fn drawn_only(entries: &[MenuEntry]) -> bool {
        entries.iter().any(|entry| match entry {
            MenuEntry::Item(item) => item.icon.is_some() || item.swatch.is_some(),
            MenuEntry::Submenu(menu) => drawn_only(&menu.entries),
            MenuEntry::Separator | MenuEntry::Label(_) => false,
        })
    }

    /// The key command as the menus print it on macOS ("⇧⌘Z"), for one letter or digit.
    fn accelerator(shortcut: &str) -> Option<Accelerator> {
        let mut mods = Modifiers::empty();
        let mut rest = shortcut.chars().peekable();
        while let Some(held) = rest.peek().and_then(|c| match c {
            '⌃' => Some(Modifiers::CONTROL),
            '⇧' => Some(Modifiers::SHIFT),
            '⌥' => Some(Modifiers::ALT),
            '⌘' => Some(Modifiers::META),
            _ => None,
        }) {
            mods |= held;
            rest.next();
        }
        let key = rest.next().filter(|c| c.is_ascii_alphanumeric())?;
        if rest.next().is_some() {
            return None;
        }
        let name = if key.is_ascii_digit() {
            format!("Digit{key}")
        } else {
            format!("Key{}", key.to_ascii_uppercase())
        };
        Some(Accelerator::new(mods, name.parse::<Code>().ok()?))
    }

    /// muda reads a single `&` as the mark of a mnemonic.
    fn text(title: &str) -> String {
        title.replace('&', "&&")
    }

    /// Adds `entries` through `append`; a line's id is its number in `ids`.
    fn fill(append: &dyn Fn(&dyn IsMenuItem), entries: &[MenuEntry], ids: &mut Vec<SharedString>) {
        for entry in entries {
            match entry {
                MenuEntry::Separator => append(&PredefinedMenuItem::separator()),
                MenuEntry::Label(label) => append(&MenuItem::new(text(label), false, None)),
                MenuEntry::Item(item) => {
                    let id = ids.len().to_string();
                    ids.push(item.id.clone());
                    let keys = item.shortcut.as_ref().and_then(|s| accelerator(s));
                    let (title, on) = (text(&item.title), item.enabled);
                    match item.checked {
                        Some(mark) => {
                            append(&CheckMenuItem::with_id(id, title, on, mark, keys));
                        }
                        None => append(&MenuItem::with_id(id, title, on, keys)),
                    }
                }
                MenuEntry::Submenu(menu) => {
                    let sub = Submenu::new(text(&menu.title), menu.enabled);
                    fill(
                        &|line| {
                            // A line AppKit refuses is left out.
                            let _ = sub.append(line);
                        },
                        &menu.entries,
                        ids,
                    );
                    append(&sub);
                }
            }
        }
    }

    fn view_of(window: &Window) -> Option<*mut c_void> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::AppKit(handle) => Some(handle.ns_view.as_ptr()),
            _ => None,
        }
    }

    /// Where the menu's top left goes, in the window.
    fn anchor(anchoring: &Anchoring) -> Point<Pixels> {
        match anchoring {
            Anchoring::At(point) => *point,
            Anchoring::Below(target) => target.get().bottom_left(),
            Anchoring::Over(target, _) => target.get().origin,
        }
    }

    /// Shows `spec` as a system menu and tells `on_pick` what was chosen. Returns false if the
    /// kit has to draw it.
    pub(crate) fn show(
        spec: &MenuSpec,
        on_pick: Rc<dyn Fn(SharedString, &mut Window, &mut App)>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !cx.has_global::<SystemPopups>() || drawn_only(&spec.entries) {
            return false;
        }
        let Some(view) = view_of(window) else {
            return false;
        };
        let menu = Menu::new();
        let mut ids = Vec::new();
        fill(
            &|line| {
                // A line AppKit refuses is left out.
                let _ = menu.append(line);
            },
            &spec.entries,
            &mut ids,
        );
        let (send, picked) = oneshot::channel();
        let Ok(mut waiting) = WAITING.lock() else {
            return false;
        };
        *waiting = Some(send);
        drop(waiting);
        let at = anchor(&spec.anchoring);
        let at = (f64::from(f32::from(at.x)), f64::from(f32::from(at.y)));
        // SAFETY: the view of a live window. It is retained until the menu has closed.
        unsafe { objc_retain(view) };
        NEXT.with(|next| {
            if let Some(unshown) = next.borrow_mut().replace(Open { menu, view, at }) {
                // SAFETY: retained above, for a menu that will not be shown.
                unsafe { objc_release(unshown.view) };
            }
        });
        on_run_loop(show_next);
        window
            .spawn(cx, async move |cx| {
                // Cancelled when the menu closes with nothing chosen.
                let Ok(id) = picked.await else { return };
                let Some(id) = id.parse::<usize>().ok().and_then(|i| ids.get(i).cloned()) else {
                    return;
                };
                // The window may be gone.
                let _ = cx.update(|window, cx| on_pick(id, window, cx));
            })
            .detach();
        true
    }

    #[link(name = "objc")]
    extern "C" {
        fn objc_retain(object: *mut c_void) -> *mut c_void;
        fn objc_release(object: *mut c_void);
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopCommonModes: *const c_void;
        fn CFRunLoopGetMain() -> *mut c_void;
        fn CFAbsoluteTimeGetCurrent() -> f64;
        fn CFRunLoopTimerCreate(
            allocator: *const c_void,
            fire: f64,
            interval: f64,
            flags: u64,
            order: isize,
            callout: extern "C" fn(*mut c_void, *mut c_void),
            context: *const c_void,
        ) -> *mut c_void;
        fn CFRunLoopAddTimer(run_loop: *mut c_void, timer: *mut c_void, mode: *const c_void);
        fn CFRelease(object: *const c_void);
    }

    /// Runs `work` once on the main thread's run loop, at its next turn, in every mode (a menu
    /// being open is one).
    fn on_run_loop(work: extern "C" fn(*mut c_void, *mut c_void)) {
        // SAFETY: Core Foundation calls with their own argument types; the run loop keeps the
        // timer after `CFRunLoopAddTimer`, so this reference to it is released.
        unsafe {
            let timer = CFRunLoopTimerCreate(
                std::ptr::null(),
                CFAbsoluteTimeGetCurrent(),
                0.0,
                0,
                0,
                work,
                std::ptr::null(),
            );
            if !timer.is_null() {
                CFRunLoopAddTimer(CFRunLoopGetMain(), timer, kCFRunLoopCommonModes);
                CFRelease(timer);
            }
        }
    }

    /// Whether the view is still in a window.
    ///
    /// # Safety
    /// `view` is a live `NSView`; main thread.
    unsafe fn in_a_window(view: *mut c_void) -> bool {
        let selector: &CStr = c"window";
        // SAFETY: `-[NSView window]` takes nothing and returns an object, and `objc_msgSend` is
        // called through that type.
        unsafe {
            let send: unsafe extern "C" fn(*mut c_void, *const c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const c_void);
            !send(view, sel_registerName(selector.as_ptr())).is_null()
        }
    }

    /// Run by the run loop, outside any GPUI callback: shows the waiting menu and stays in the
    /// system's menu loop until it closes.
    extern "C" fn show_next(_: *mut c_void, _: *mut c_void) {
        let Some(open) = NEXT.with(|next| next.borrow_mut().take()) else {
            return;
        };
        let (x, y) = open.at;
        let at = muda::dpi::Position::Logical(muda::dpi::LogicalPosition::new(x, y));
        // SAFETY: the view was retained by `show`, and this is the main thread. muda needs it
        // in a window, which is checked first.
        let picked = unsafe {
            in_a_window(open.view) && open.menu.show_context_menu_for_nsview(open.view, Some(at))
        };
        // SAFETY: the retain of `show`.
        unsafe { objc_release(open.view) };
        if !picked {
            // Nobody waits for a choice any more.
            if let Ok(mut waiting) = WAITING.lock() {
                waiting.take();
            }
        }
    }
}
