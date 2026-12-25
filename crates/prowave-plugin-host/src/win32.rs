//! The window a plug-in's own view sits in on Windows: a top-level window with the plug-in's
//! area above a footer holding the power button (Logic's plug-in window header). user32 is
//! declared by hand.
//!
//! It is used on one thread only, the plug-in process's main thread.

use crate::EditorParent;
use std::cell::Cell;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;

type Hwnd = *mut c_void;
type Handle = *mut c_void;
type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

const FOOTER: i32 = 28;
const POWER_ID: usize = 1;

const WS_OVERLAPPED_FIXED: u32 = 0x00CA_0000; // caption, system menu, minimise box
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const BS_AUTOCHECKBOX: u32 = 0x0003;
const BS_PUSHLIKE: u32 = 0x1000;
const BM_SETCHECK: u32 = 0x00F1;
const WM_CLOSE: u32 = 0x0010;
const WM_COMMAND: u32 = 0x0111;
const SW_HIDE: i32 = 0;
const SW_SHOWNORMAL: i32 = 1;
const PM_REMOVE: u32 = 0x0001;
const GWLP_USERDATA: i32 = -21;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
const IDC_ARROW: usize = 32512;
const COLOR_BTNFACE_BRUSH: usize = 16;

#[repr(C)]
struct ClassEx {
    size: u32,
    style: u32,
    procedure: WndProc,
    class_extra: i32,
    window_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu_name: *const u16,
    class_name: *const u16,
    small_icon: Handle,
}

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: [i32; 2],
    private: u32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(class: *const ClassEx) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Handle,
        instance: Handle,
        param: *const c_void,
    ) -> Hwnd;
    fn DefWindowProcW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(window: Hwnd) -> i32;
    fn ShowWindow(window: Hwnd, command: i32) -> i32;
    fn SetForegroundWindow(window: Hwnd) -> i32;
    fn SetWindowTextW(window: Hwnd, text: *const u16) -> i32;
    fn SetWindowPos(
        window: Hwnd,
        after: Hwnd,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    fn MoveWindow(window: Hwnd, x: i32, y: i32, width: i32, height: i32, repaint: i32) -> i32;
    fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, ex_style: u32) -> i32;
    fn PeekMessageW(message: *mut Msg, window: Hwnd, first: u32, last: u32, remove: u32) -> i32;
    fn TranslateMessage(message: *const Msg) -> i32;
    fn DispatchMessageW(message: *const Msg) -> isize;
    fn SendMessageW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize;
    fn SetWindowLongPtrW(window: Hwnd, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(window: Hwnd, index: i32) -> isize;
    fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// What the window procedure saw, for the next tick to take.
#[derive(Default)]
struct Seen {
    closed: Cell<bool>,
    power: Cell<bool>,
}

unsafe extern "system" fn procedure(
    window: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    // SAFETY: the user data is null or the `Seen` the `Window` owns, which outlives the window.
    let seen = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const Seen).as_ref() };
    match (seen, message) {
        (Some(seen), WM_CLOSE) => {
            // The window is kept: closing is decided by the host's tick.
            seen.closed.set(true);
            0
        }
        (Some(seen), WM_COMMAND) if wparam & 0xFFFF == POWER_ID => {
            seen.power.set(true);
            0
        }
        // SAFETY: the system's default procedure with the arguments it gave.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

const CLASS: &str = "ProWavePluginWindow";

fn register_class() -> Vec<u16> {
    let name = wide(CLASS);
    // SAFETY: the structure lives for the call; a second registration of the same name fails
    // harmlessly.
    unsafe {
        let class = ClassEx {
            size: std::mem::size_of::<ClassEx>() as u32,
            style: 0,
            procedure,
            class_extra: 0,
            window_extra: 0,
            instance: GetModuleHandleW(std::ptr::null()),
            icon: std::ptr::null_mut(),
            cursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW as *const u16),
            background: COLOR_BTNFACE_BRUSH as Handle,
            menu_name: std::ptr::null(),
            class_name: name.as_ptr(),
            small_icon: std::ptr::null_mut(),
        };
        RegisterClassExW(&class);
    }
    name
}

pub(crate) struct Window {
    top: Hwnd,
    area: Hwnd,
    power: Hwnd,
    seen: Box<Seen>,
}

impl Window {
    pub(crate) fn new(title: &str) -> Option<Window> {
        let class = register_class();
        let title = wide(title);
        let button = wide("BUTTON");
        let label = wide("I/O");
        let seen = Box::new(Seen::default());
        // SAFETY: every string is NUL-terminated and lives for its call; the windows are made
        // and destroyed on this thread; `seen` outlives them (`Drop` destroys them first).
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let top = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPED_FIXED | WS_CLIPCHILDREN,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                480,
                360,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if top.is_null() {
                return None;
            }
            let area = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
                0,
                0,
                480,
                320,
                top,
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            let power = CreateWindowExW(
                0,
                button.as_ptr(),
                label.as_ptr(),
                WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX | BS_PUSHLIKE,
                6,
                322,
                44,
                22,
                top,
                POWER_ID as Handle,
                instance,
                std::ptr::null(),
            );
            if area.is_null() || power.is_null() {
                DestroyWindow(top);
                return None;
            }
            SetWindowLongPtrW(
                top,
                GWLP_USERDATA,
                std::ptr::from_ref::<Seen>(&seen) as isize,
            );
            Some(Window {
                top,
                area,
                power,
                seen,
            })
        }
    }

    /// The window a plug-in's view is put in.
    pub(crate) fn editor_parent(&self) -> EditorParent {
        EditorParent::Win32(self.area)
    }

    pub(crate) fn set_title(&self, title: &str) {
        let title = wide(title);
        // SAFETY: the window is alive; the string lives for the call.
        unsafe { SetWindowTextW(self.top, title.as_ptr()) };
    }

    pub(crate) fn set_power(&self, on: bool) {
        // SAFETY: the button is alive.
        unsafe { SendMessageW(self.power, BM_SETCHECK, usize::from(on), 0) };
    }

    /// Sizes the window around a view of `width` by `height` pixels.
    pub(crate) fn set_plugin_size(&self, width: u32, height: u32) {
        let width = width.clamp(64, 8192) as i32;
        let height = height.clamp(32, 8192) as i32;
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: width,
            bottom: height + FOOTER,
        };
        // SAFETY: the windows are alive; `rect` is writable.
        unsafe {
            AdjustWindowRectEx(&mut rect, WS_OVERLAPPED_FIXED, 0, 0);
            SetWindowPos(
                self.top,
                std::ptr::null_mut(),
                0,
                0,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            MoveWindow(self.area, 0, 0, width, height, 1);
            MoveWindow(self.power, 6, height + 3, 44, FOOTER - 6, 1);
        }
    }

    pub(crate) fn show(&self) {
        // SAFETY: the window is alive.
        unsafe {
            ShowWindow(self.top, SW_SHOWNORMAL);
            SetForegroundWindow(self.top);
        }
    }

    pub(crate) fn hide(&self) {
        // SAFETY: the window is alive.
        unsafe { ShowWindow(self.top, SW_HIDE) };
    }

    /// Handles the messages waiting for this thread (this window's and the plug-in's).
    pub(crate) fn pump(&self) {
        // SAFETY: `Msg` is plain data that all-zero is valid for.
        let mut message: Msg = unsafe { std::mem::zeroed() };
        // SAFETY: the message is writable; the calls run the windows' procedures on this
        // thread. A flood of messages is handled a few hundred at a time.
        unsafe {
            for _ in 0..500 {
                if PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    pub(crate) fn take_closed(&self) -> bool {
        self.seen.closed.take()
    }

    pub(crate) fn take_power_click(&self) -> bool {
        self.seen.power.take()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the window is alive and destroyed once, on the thread that made it; its
        // children go with it.
        unsafe {
            SetWindowLongPtrW(self.top, GWLP_USERDATA, 0);
            DestroyWindow(self.top);
        }
    }
}
