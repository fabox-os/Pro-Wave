//! Panels: the program's floating windows (a plug-in manager, a mixer, a dialog). On the
//! desktop each is a native window of its own; in tests and screenshots each is a box drawn
//! over the window that opened it.
//!
//! A view keeps one [`Panels`] and draws it after its content, before its menus. A panel is
//! opened with what builds its view; the view is built in the window it lives in.

mod above;
mod overlay;
mod window;

pub use window::window_app_id;

use gpui::{
    AnyView, AnyWindowHandle, App, Context, EventEmitter, FocusHandle, Pixels, Point, SharedString,
    Window,
};

/// Where panels are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelMode {
    /// A native window each.
    Windows,
    /// Boxes over the opening window, where there is no window system.
    Overlay,
}

/// A panel to open.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelSpec {
    /// What it is known by: opening it again brings it to the front.
    pub id: SharedString,
    pub title: SharedString,
    /// The size of its content in points.
    pub size: (f32, f32),
    pub min_size: (f32, f32),
    pub resizable: bool,
    /// How many steps below and to the right of its place it opens, so that several do not
    /// cover one another.
    pub cascade: u8,
}

impl PanelSpec {
    pub fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        size: (f32, f32),
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            size,
            min_size: (200.0, 100.0),
            resizable: true,
            cascade: 0,
        }
    }

    pub fn cascade(mut self, steps: u8) -> Self {
        self.cascade = steps;
        self
    }

    pub fn min_size(mut self, width: f32, height: f32) -> Self {
        self.min_size = (width, height);
        self
    }

    pub fn fixed(mut self) -> Self {
        self.resizable = false;
        self
    }
}

/// What [`Panels`] tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelEvent {
    /// The user closed this panel, with its button or with its window's.
    Closed(SharedString),
}

/// What builds a panel's view, in the window it lives in.
type Build = Box<dyn FnOnce(&mut Window, &mut App) -> AnyView>;

/// A panel drawn over the window.
struct Boxed {
    view: Option<AnyView>,
    /// Its top left in points, once placed.
    at: Option<(f32, f32)>,
    size: (f32, f32),
    focus: FocusHandle,
    /// Where the focus was when it opened.
    return_to: Option<FocusHandle>,
}

enum Shown {
    Box(Boxed),
    /// The window, once the platform opened it.
    Window(Option<AnyWindowHandle>),
}

struct Panel {
    spec: PanelSpec,
    /// Tells this opening from another of the same id.
    serial: u64,
    shown: Shown,
}

/// A box being moved or resized by the pointer.
#[derive(Clone, Copy)]
struct Held {
    serial: u64,
    resize: bool,
    from: Point<Pixels>,
    /// Its place or size when taken hold of, in points.
    was: (f32, f32),
}

/// The panels a view has open, from the back to the front.
pub struct Panels {
    mode: PanelMode,
    open: Vec<Panel>,
    opened: u64,
    held: Option<Held>,
}

impl EventEmitter<PanelEvent> for Panels {}

impl Panels {
    pub fn new(mode: PanelMode, cx: &mut Context<Self>) -> Self {
        // The panel windows go with their owner.
        cx.on_release(|panels, cx| {
            for panel in panels.open.drain(..) {
                if let Shown::Window(Some(handle)) = panel.shown {
                    window::remove(handle, cx);
                }
            }
        })
        .detach();
        Self {
            mode,
            open: Vec::new(),
            opened: 0,
            held: None,
        }
    }

    pub fn mode(&self) -> PanelMode {
        self.mode
    }

    pub fn is_open(&self, id: &str) -> bool {
        self.find(id).is_some()
    }

    /// The open panels, the front one last.
    pub fn ids(&self) -> Vec<SharedString> {
        self.open.iter().map(|p| p.spec.id.clone()).collect()
    }

    /// The native window of a panel.
    pub fn window(&self, id: &str) -> Option<AnyWindowHandle> {
        match self.open[self.find(id)?].shown {
            Shown::Window(handle) => handle,
            Shown::Box(_) => None,
        }
    }

    /// The content size in points of a panel drawn over the window.
    pub fn box_size(&self, id: &str) -> Option<(f32, f32)> {
        match &self.open[self.find(id)?].shown {
            Shown::Box(boxed) => Some(boxed.size),
            Shown::Window(_) => None,
        }
    }

    fn find(&self, id: &str) -> Option<usize> {
        self.open.iter().position(|p| p.spec.id.as_ref() == id)
    }

    fn by_serial(&mut self, serial: u64) -> Option<&mut Panel> {
        self.open.iter_mut().find(|p| p.serial == serial)
    }

    /// Opens a panel, or brings the one with this id to the front.
    pub fn open(
        &mut self,
        spec: PanelSpec,
        build: impl FnOnce(&mut Window, &mut App) -> AnyView + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(at) = self.find(&spec.id) {
            self.raise(at, window, cx);
            return;
        }
        self.opened += 1;
        let serial = self.opened;
        let shown = match self.mode {
            PanelMode::Windows => Shown::Window(None),
            PanelMode::Overlay => Shown::Box(Boxed {
                view: None,
                at: None,
                size: spec.size,
                focus: cx.focus_handle(),
                return_to: window.focused(cx),
            }),
        };
        let spec_of_window = (self.mode == PanelMode::Windows).then(|| spec.clone());
        self.open.push(Panel {
            spec,
            serial,
            shown,
        });
        // Later, so that `build` may read the view that is opening the panel.
        let panels = cx.entity();
        let build: Build = Box::new(build);
        window.defer(cx, move |window, cx| match spec_of_window {
            Some(spec) => window::open(panels, spec, serial, build, window, cx),
            None => overlay::fill(panels, serial, build, window, cx),
        });
        cx.notify();
    }

    fn raise(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.open.remove(at);
        match &panel.shown {
            Shown::Box(boxed) => {
                if !boxed.focus.contains_focused(window, cx) {
                    window.focus(&boxed.focus, cx);
                }
            }
            Shown::Window(Some(handle)) => window::activate(*handle, cx),
            Shown::Window(None) => {}
        }
        self.open.push(panel);
        cx.notify();
    }

    /// Gives an open panel another title and content size, as when it comes to show something
    /// else.
    pub fn update(
        &mut self,
        id: &str,
        title: impl Into<SharedString>,
        size: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = title.into();
        let Some(at) = self.find(id) else { return };
        let panel = &mut self.open[at];
        if panel.spec.title == title && panel.spec.size == size {
            return;
        }
        let resized = panel.spec.size != size;
        panel.spec.title = title.clone();
        panel.spec.size = size;
        match &mut panel.shown {
            Shown::Box(boxed) => {
                if resized {
                    boxed.size = size;
                }
            }
            Shown::Window(Some(handle)) => {
                let point = f32::from(window.rem_size()) / 16.0;
                let size = resized.then_some((size.0 * point, size.1 * point));
                window::retitle(*handle, title, size, cx);
            }
            // Its window opens with the new ones.
            Shown::Window(None) => {}
        }
        cx.notify();
    }

    /// Gives the panels' own windows the interface scale, `rem` being their owner's.
    pub fn rescale(&mut self, rem: Pixels, cx: &mut Context<Self>) {
        for panel in &self.open {
            if let Shown::Window(Some(handle)) = panel.shown {
                window::rescale(handle, rem, cx);
            }
        }
    }

    /// Brings an open panel to the front.
    pub fn front_of(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.find(id) {
            self.raise(at, window, cx);
        }
    }

    /// The title of an open panel.
    pub fn title(&self, id: &str) -> Option<SharedString> {
        Some(self.open[self.find(id)?].spec.title.clone())
    }

    /// Closes a panel, with no event: the owner asked for it.
    pub fn close(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.find(id) else { return };
        match self.open.remove(at).shown {
            Shown::Box(boxed) => {
                let nowhere = window.focused(cx).is_none();
                if nowhere || boxed.focus.contains_focused(window, cx) {
                    match &boxed.return_to {
                        Some(back) => window.focus(back, cx),
                        None => window.blur(cx),
                    }
                }
            }
            Shown::Window(Some(handle)) => window::remove(handle, cx),
            Shown::Window(None) => {}
        }
        self.held = None;
        cx.notify();
    }

    /// The user closed the window of an opening, or it could not be opened.
    fn gone(&mut self, serial: u64, cx: &mut Context<Self>) {
        if let Some(at) = self.open.iter().position(|p| p.serial == serial) {
            let panel = self.open.remove(at);
            cx.emit(PanelEvent::Closed(panel.spec.id));
            cx.notify();
        }
    }
}
