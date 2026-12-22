//! How many channels PipeWire's source has, so that the inputs of a multichannel interface can
//! all be picked: a capture stream is given whatever number it asks for. The registry of the
//! server is read once; the declarations follow `pipewire/core.h` and `spa/utils/hook.h`.

use super::pipewire_api::api;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long the server may take to list what it has.
const ANSWER: Duration = Duration::from_millis(500);
/// Nodes and ports read at most.
const MOST: usize = 4096;
const VERSION_REGISTRY: u32 = 3;
/// `PW_ID_CORE`.
const CORE_ID: u32 = 0;

/// `struct spa_interface`: what every proxy starts with.
#[repr(C)]
struct Interface {
    kind: *const c_char,
    version: u32,
    funcs: *const c_void,
    data: *mut c_void,
}

/// `struct spa_hook`, filled in by the library.
#[repr(C)]
struct Hook {
    opaque: [*mut c_void; 6],
}

impl Hook {
    fn new() -> Self {
        Self {
            opaque: [std::ptr::null_mut(); 6],
        }
    }
}

type AddListener =
    unsafe extern "C" fn(*mut c_void, *mut Hook, *const c_void, *mut c_void) -> c_int;

/// The first methods of `struct pw_core_methods`.
#[repr(C)]
struct CoreMethods {
    version: u32,
    add_listener: AddListener,
    hello: *const c_void,
    sync: unsafe extern "C" fn(*mut c_void, u32, c_int) -> c_int,
    pong: *const c_void,
    error: *const c_void,
    get_registry: unsafe extern "C" fn(*mut c_void, u32, usize) -> *mut c_void,
}

/// The first methods of `struct pw_registry_methods`.
#[repr(C)]
struct RegistryMethods {
    version: u32,
    add_listener: AddListener,
}

/// `struct pw_core_events` up to the one listened to.
#[repr(C)]
struct CoreEvents {
    version: u32,
    info: *const c_void,
    done: unsafe extern "C" fn(*mut c_void, u32, c_int),
    rest: [*const c_void; 7],
}

/// `struct pw_registry_events`.
#[repr(C)]
struct RegistryEvents {
    version: u32,
    global: unsafe extern "C" fn(*mut c_void, u32, u32, *const c_char, u32, *const Dict),
    global_remove: *const c_void,
}

#[repr(C)]
struct DictItem {
    key: *const c_char,
    value: *const c_char,
}

/// `struct spa_dict`.
#[repr(C)]
struct Dict {
    flags: u32,
    count: u32,
    items: *const DictItem,
}

/// A source node: its id and how much the session manager prefers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Source {
    id: u32,
    priority: i64,
}

/// What the registry said.
#[derive(Default)]
struct Found {
    sources: Vec<Source>,
    /// The node of each port that a source gives sound on.
    ports: Vec<u32>,
}

impl Found {
    /// The ports of the source preferred most (the first of equals).
    fn channels(&self) -> Option<u16> {
        let mut best: Option<Source> = None;
        for &s in &self.sources {
            if best.is_none_or(|b| s.priority > b.priority) {
                best = Some(s);
            }
        }
        let best = best?;
        let count = self.ports.iter().filter(|&&n| n == best.id).count();
        (count > 0).then(|| count.min(usize::from(u16::MAX)) as u16)
    }

    /// Notes a global of the registry, `kind` with its properties.
    fn note(&mut self, id: u32, kind: &str, get: impl Fn(&str) -> Option<String>) {
        if self.sources.len() + self.ports.len() >= MOST {
            return;
        }
        if kind.ends_with("Node") {
            if get("media.class").is_some_and(|c| c.starts_with("Audio/Source")) {
                let priority = get("priority.session").and_then(|p| p.parse().ok());
                self.sources.push(Source {
                    id,
                    priority: priority.unwrap_or(0),
                });
            }
        } else if kind.ends_with("Port")
            && get("port.direction").as_deref() == Some("out")
            && get("port.monitor").as_deref() != Some("true")
        {
            if let Some(node) = get("node.id").and_then(|n| n.parse().ok()) {
                self.ports.push(node);
            }
        }
    }
}

struct Listening {
    found: Found,
    done: AtomicBool,
}

static CORE_EVENTS: CoreEvents = CoreEvents {
    version: 0,
    info: std::ptr::null(),
    done,
    rest: [std::ptr::null(); 7],
};
static REGISTRY_EVENTS: RegistryEvents = RegistryEvents {
    version: 0,
    global,
    global_remove: std::ptr::null(),
};

// SAFETY: tables of functions and nulls, never written.
unsafe impl Sync for CoreEvents {}
unsafe impl Sync for RegistryEvents {}

unsafe extern "C" fn done(state: *mut c_void, id: u32, _seq: c_int) {
    if id == CORE_ID {
        // SAFETY: `state` is the `Listening` of the running enumeration.
        let done = unsafe { &*std::ptr::addr_of!((*state.cast::<Listening>()).done) };
        done.store(true, Ordering::Release);
    }
}

unsafe extern "C" fn global(
    state: *mut c_void,
    id: u32,
    _permissions: u32,
    kind: *const c_char,
    _version: u32,
    props: *const Dict,
) {
    if kind.is_null() || props.is_null() {
        return;
    }
    // SAFETY: PipeWire passes a NUL-terminated type and a dictionary of `count` pairs of
    // NUL-terminated strings, all valid for this call; the loop thread alone writes `found`.
    unsafe {
        let kind = CStr::from_ptr(kind).to_string_lossy();
        let dict = &*props;
        let items = if dict.items.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(dict.items, dict.count as usize)
        };
        let get = |key: &str| {
            items
                .iter()
                .find(|i| !i.key.is_null() && CStr::from_ptr(i.key).to_bytes() == key.as_bytes())
                .filter(|i| !i.value.is_null())
                .map(|i| CStr::from_ptr(i.value).to_string_lossy().into_owned())
        };
        let found = &mut *std::ptr::addr_of_mut!((*state.cast::<Listening>()).found);
        found.note(id, &kind, get);
    }
}

/// The methods of a proxy, and the object to call them on.
///
/// # Safety
/// `proxy` is a live proxy whose methods are a `T`.
unsafe fn methods<'a, T>(proxy: *mut c_void) -> Option<(&'a T, *mut c_void)> {
    let interface = &*proxy.cast::<Interface>();
    let methods = interface.funcs.cast::<T>().as_ref()?;
    Some((methods, interface.data))
}

/// The channels of the source a capture stream would be connected to, when the server says.
pub(crate) fn source_channels() -> Option<u16> {
    let api = api()?;
    // SAFETY: the objects are made, used and destroyed in order, under the loop's lock while
    // the loop runs; the hooks and `listening` outlive the proxies they are given to.
    unsafe {
        let thread = (api.loop_new)(c"prowave-sources".as_ptr(), std::ptr::null());
        if thread.is_null() {
            return None;
        }
        let context = (api.context_new)((api.loop_get)(thread), std::ptr::null_mut(), 0);
        if context.is_null() || (api.loop_start)(thread) != 0 {
            if !context.is_null() {
                (api.context_destroy)(context);
            }
            (api.loop_destroy)(thread);
            return None;
        }
        let listening = Box::into_raw(Box::new(Listening {
            found: Found::default(),
            done: AtomicBool::new(false),
        }));
        let (mut core_hook, mut registry_hook) = (Hook::new(), Hook::new());
        (api.loop_lock)(thread);
        let core = (api.context_connect)(context, std::ptr::null_mut(), 0);
        let mut registry = std::ptr::null_mut();
        if let Some((m, object)) = (!core.is_null())
            .then(|| methods::<CoreMethods>(core))
            .flatten()
        {
            let events = std::ptr::addr_of!(CORE_EVENTS).cast();
            (m.add_listener)(object, &mut core_hook, events, listening.cast());
            registry = (m.get_registry)(object, VERSION_REGISTRY, 0);
            if let Some((r, object_r)) = (!registry.is_null())
                .then(|| methods::<RegistryMethods>(registry))
                .flatten()
            {
                let events = std::ptr::addr_of!(REGISTRY_EVENTS).cast();
                (r.add_listener)(object_r, &mut registry_hook, events, listening.cast());
                (m.sync)(object, CORE_ID, 0);
            }
        }
        (api.loop_unlock)(thread);
        let until = Instant::now() + ANSWER;
        let flag = &*std::ptr::addr_of!((*listening).done);
        while !registry.is_null() && !flag.load(Ordering::Acquire) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        (api.loop_stop)(thread);
        let answered = flag.load(Ordering::Acquire);
        if !registry.is_null() {
            (api.proxy_destroy)(registry);
        }
        if !core.is_null() {
            (api.core_disconnect)(core);
        }
        (api.context_destroy)(context);
        (api.loop_destroy)(thread);
        let listening = Box::from_raw(listening);
        answered.then(|| listening.found.channels()).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(found: &mut Found, id: u32, kind: &str, props: &[(&str, &str)]) {
        found.note(id, kind, |key| {
            props
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_string())
        });
    }

    #[test]
    fn the_channels_are_the_ports_of_the_preferred_source() {
        let mut found = Found::default();
        let node = "PipeWire:Interface:Node";
        let port = "PipeWire:Interface:Port";
        assert_eq!(found.channels(), None, "no source");
        let webcam = [
            ("media.class", "Audio/Source"),
            ("priority.session", "1000"),
        ];
        note(&mut found, 40, node, &webcam);
        let interface = [
            ("media.class", "Audio/Source"),
            ("priority.session", "2000"),
        ];
        note(&mut found, 41, node, &interface);
        note(&mut found, 42, node, &[("media.class", "Audio/Sink")]);
        for (of, monitor) in [(40, "false"), (41, "false"), (41, "false"), (42, "true")] {
            let of = of.to_string();
            let props = [
                ("node.id", of.as_str()),
                ("port.direction", "out"),
                ("port.monitor", monitor),
            ];
            note(&mut found, 50, port, &props);
        }
        note(
            &mut found,
            60,
            port,
            &[("node.id", "41"), ("port.direction", "in")],
        );
        assert_eq!(found.channels(), Some(2));
    }
}
