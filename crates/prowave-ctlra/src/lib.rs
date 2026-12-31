//! Hardware controllers, through OpenAV Ctlra's C drivers (see `NOTICE`): Native Instruments'
//! Maschine and Traktor Kontrol units and the 3Dconnexion SpaceMouse, over USB. Linux only;
//! elsewhere [`Hub::open`] finds nothing. Logic Pro equivalent: Control Surfaces.

/// What kind of control moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Value 1 pressed, 0 released.
    Button,
    /// Value is the turn, positive clockwise.
    Encoder,
    /// Value 0..=1.
    Slider,
    /// A pad of the grid: value is how hard it was hit, 0 when released.
    Pad,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub device: String,
    /// Ctlra's name for the control (may be empty, as for most pads).
    pub name: String,
    pub kind: Kind,
    /// The control's number among its kind; for a pad, its place in the grid.
    pub id: u32,
    pub value: f32,
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Event, Kind};
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::path::Path;
    use std::ptr::NonNull;

    #[repr(C)]
    struct Raw {
        kind: u32,
        id: u32,
        value: f32,
        device: [c_char; 64],
        name: [c_char; 48],
    }

    extern "C" {
        fn pw_hub_new(libusb: *const c_char, found: *mut c_int) -> *mut c_void;
        fn pw_hub_next(hub: *mut c_void, out: *mut Raw) -> c_int;
        fn pw_hub_free(hub: *mut c_void);
    }

    fn text(bytes: &[c_char]) -> String {
        // SAFETY: the bridge writes these with `snprintf`, so they end in a NUL.
        unsafe { CStr::from_ptr(bytes.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }

    /// The open controllers. Ctlra keeps global state: hold one `Hub`, on one thread.
    pub struct Hub {
        raw: NonNull<c_void>,
        found: usize,
    }

    impl Hub {
        /// Opens every supported controller plugged in now; later ones arrive by themselves.
        /// `None` when libusb is not installed. `libusb` names another library (for tests).
        pub fn open(libusb: Option<&Path>) -> Option<Hub> {
            let path = libusb.and_then(|p| CString::new(p.to_str()?).ok());
            let mut found = 0;
            // SAFETY: a NUL-terminated path or null, and a place for the count.
            let raw = unsafe {
                pw_hub_new(
                    path.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
                    &mut found,
                )
            };
            NonNull::new(raw).map(|raw| Hub {
                raw,
                found: found.max(0) as usize,
            })
        }

        /// How many controllers were there when the hub opened.
        pub fn found(&self) -> usize {
            self.found
        }

        /// The next control that moved, reading the devices when none is waiting.
        pub fn poll(&mut self) -> Option<Event> {
            let mut e = Raw {
                kind: 0,
                id: 0,
                value: 0.0,
                device: [0; 64],
                name: [0; 48],
            };
            // SAFETY: a live hub and a place for one event.
            if unsafe { pw_hub_next(self.raw.as_ptr(), &mut e) } == 0 {
                return None;
            }
            Some(Event {
                device: text(&e.device),
                name: text(&e.name),
                kind: match e.kind {
                    0 => Kind::Button,
                    1 => Kind::Encoder,
                    2 => Kind::Slider,
                    _ => Kind::Pad,
                },
                id: e.id,
                value: match e.value {
                    v if !v.is_finite() => 0.0,
                    // Faders and pads are positions; only an encoder has a sign.
                    v if e.kind == 1 => v,
                    v => v.clamp(0.0, 1.0),
                },
            })
        }
    }

    impl Drop for Hub {
        fn drop(&mut self) {
            // SAFETY: made by `pw_hub_new`, freed once.
            unsafe { pw_hub_free(self.raw.as_ptr()) }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod elsewhere {
    use super::Event;

    pub struct Hub;

    impl Hub {
        pub fn open(_libusb: Option<&std::path::Path>) -> Option<Hub> {
            None
        }
        pub fn found(&self) -> usize {
            0
        }
        pub fn poll(&mut self) -> Option<Event> {
            None
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub use elsewhere::Hub;
#[cfg(target_os = "linux")]
pub use linux::Hub;
