//! Time. The session is ticked at the frame rate while something moves and otherwise only when
//! it asks to be, through its [`Waker`]: an idle window costs nothing.

use std::time::{Duration, Instant};

use futures::channel::mpsc;
use futures::StreamExt;
use gpui::{App, Context, Task, Window};
use prowave_document::waker::Waker;
use prowave_studio::redraw::moving_interval;
use prowave_studio::session::Input;

use super::Shell;

/// The soonest a tick follows another: a waker that asks for one "now" gets the next frame.
const SOONEST: Duration = Duration::from_millis(16);
/// How long after the last change that was no action of its own (typing, a job that finished)
/// an edit is taken as whole.
const SETTLE: Duration = Duration::from_millis(600);
/// The longest step the transport takes without an audio device, when a tick comes late.
const LONGEST_STEP: f64 = 0.25;

pub(super) struct Driver {
    pub waker: Waker,
    /// What the waker was asked, until the window is there to answer it.
    requests: Option<mpsc::UnboundedReceiver<Duration>>,
    listener: Option<Task<()>>,
    /// The tick waiting for its time.
    next: Option<(Instant, Task<()>)>,
    /// The wait after which what changed by itself becomes an undo step.
    settling: Option<Task<()>>,
    /// When the last tick was.
    last: Instant,
    origin: Instant,
    /// The transport ran at the last tick, so the time since then moved the song.
    was_playing: bool,
    ticking: bool,
    /// A control is held: what it changes is one undo step, recorded when it is let go.
    pub dragging: bool,
    /// Escape went down since the last tick.
    pub escape: bool,
    /// Files dropped on the window since the last tick.
    pub dropped: Vec<std::path::PathBuf>,
    /// Musical Typing's keys.
    pub typed: super::instruments::typing::Keys,
}

impl Driver {
    pub fn new(cx: &App) -> Self {
        let (ask, requests) = mpsc::unbounded();
        let now = cx.background_executor().now();
        Self {
            waker: Waker::new(move |delay| {
                // The window may be gone, and a job of its own still running.
                let _ = ask.unbounded_send(delay);
            }),
            requests: Some(requests),
            listener: None,
            next: None,
            settling: None,
            last: now,
            origin: now,
            was_playing: false,
            ticking: false,
            dragging: false,
            escape: false,
            dropped: Vec::new(),
            typed: Default::default(),
        }
    }
}

impl Shell {
    /// The session's waker.
    pub(super) fn waker(&self) -> Waker {
        self.driver.waker.clone()
    }

    /// What needs the window, once it is there: answering the waker, keeping the keyboard,
    /// holding a close back while there are unsaved changes.
    pub(super) fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut requests) = self.driver.requests.take() else {
            return;
        };
        self.window = Some(window.window_handle());
        self.driver.listener = Some(cx.spawn_in(window, async move |shell, cx| {
            while let Some(delay) = requests.next().await {
                let asked = shell.update_in(cx, |shell, window, cx| {
                    shell.schedule(delay, window, cx);
                    // A job that asks for a tick now may have changed the project. A later
                    // one is the session's own timer, asked for on every tick.
                    if delay.is_zero() {
                        shell.settle(window, cx);
                    }
                });
                if asked.is_err() {
                    break;
                }
            }
        }));
        // A field or a menu that goes away must not take the keyboard with it.
        let lost = cx.on_focus_lost(window, |shell, window, cx| {
            window.focus(&shell.focus, cx);
        });
        self._events.push(lost);
        // What Musical Typing holds comes up when the window loses the keyboard.
        let activation = cx.observe_window_activation(window, |shell, window, cx| {
            if !window.is_window_active() {
                shell.typing_lost(window, cx);
            }
        });
        self._events.push(activation);
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |shell, cx| shell.may_close(window, cx))
                .unwrap_or(true)
        });
        if cfg!(target_os = "macos") {
            self.listen_to_system_menus(cx);
        }
        self.watch_width(window, cx);
        cx.defer_in(window, |shell, window, cx| shell.tick(window, cx));
    }

    /// Ticks the session no later than `delay` from now.
    pub(super) fn schedule(
        &mut self,
        delay: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delay = delay.max(SOONEST);
        let at = cx.background_executor().now() + delay;
        if self.driver.next.as_ref().is_some_and(|(due, _)| *due <= at) {
            return;
        }
        let timer = cx.spawn_in(window, async move |shell, cx| {
            cx.background_executor().timer(delay).await;
            // The window may be gone.
            let _ = shell.update_in(cx, |shell, window, cx| {
                if let Some((_, this)) = shell.driver.next.take() {
                    this.detach();
                }
                shell.tick(window, cx);
            });
        });
        self.driver.next = Some((at, timer));
    }

    /// Records what changed, once nothing more has for a moment.
    pub(super) fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wait = cx.spawn_in(window, async move |shell, cx| {
            cx.background_executor().timer(SETTLE).await;
            // The window may be gone.
            let _ = shell.update_in(cx, |shell, window, cx| {
                if let Some(this) = shell.driver.settling.take() {
                    this.detach();
                }
                shell.acted(window, cx);
            });
        });
        self.driver.settling = Some(wait);
    }

    /// An action of the user is done: one undo step, and the session moves on it at once.
    pub(super) fn acted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A control moved while Learn listens is mapped in the same step.
        prowave_studio::smart_mapping::poll(&mut self.session.project, &mut self.session.ui);
        self.session.end_gesture();
        self.tick(window, cx);
    }

    /// A drag whose view was taken away is over: recorded as one step as soon as the tick
    /// that took it is done.
    pub(super) fn drag_dropped(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.driver.dragging = false;
        cx.defer_in(window, |shell, window, cx| shell.acted(window, cx));
    }

    /// One tick of the session, and what the window does with its outcome.
    pub(super) fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What follows a tick belongs to the main window: asked from another one (the floating
        // Mixer), it is done there.
        if let Some(main) = self.window.filter(|&main| main != window.window_handle()) {
            let shell = cx.entity();
            cx.defer(move |cx| {
                // The main window may be gone.
                let _ = main.update(cx, |_, window, cx| {
                    shell.update(cx, |shell, cx| shell.tick(window, cx));
                });
            });
            return;
        }
        if self.driver.ticking {
            return;
        }
        self.driver.ticking = true;
        let now = cx.background_executor().now();
        let since = now.saturating_duration_since(self.driver.last);
        self.driver.last = now;
        let seconds = self.seconds(cx);
        let again = self.sound_piano(seconds);
        let again = [again, self.sound_score(seconds)]
            .into_iter()
            .flatten()
            .reduce(f64::min);
        let input = Input {
            dt: if self.driver.was_playing {
                since.as_secs_f64().min(LONGEST_STEP)
            } else {
                0.0
            },
            time: seconds,
            pointer_down: self.driver.dragging,
            escape: std::mem::take(&mut self.driver.escape),
            dropped: std::mem::take(&mut self.driver.dropped),
            typed: self
                .driver
                .typed
                .take(prowave_ui_kit::typing_in_field(window, cx)),
            ..Input::default()
        };
        let waker = self.waker();
        self.listen_analyzer();
        let tick = self.session.tick(&waker, input);
        self.feed_learning();
        self.driver.was_playing = self.session.project.playing;
        self.meters.update(&tick.levels, since.as_secs_f32());
        self.driver.ticking = false;
        self.handle_requests(tick.requests, window, cx);
        self.follow(window, cx);
        if self.moving() {
            self.schedule(moving_interval(), window, cx);
        }
        if let Some(again) = again {
            self.schedule(Duration::from_secs_f64(again), window, cx);
        }
        cx.notify();
    }

    /// The time since the window opened, in seconds.
    pub(super) fn seconds(&self, cx: &App) -> f64 {
        cx.background_executor()
            .now()
            .saturating_duration_since(self.driver.origin)
            .as_secs_f64()
    }

    /// Whether something on screen changes by itself, or a device has to be read.
    pub fn moving(&self) -> bool {
        let (p, s) = (&self.session.project, &self.session.ui);
        p.playing
            || p.recording
            || s.bouncing
            || self.meters.moving()
            || s.live.open && s.live.running()
            || self.analyzing()
            // The keyboard and the clock are read on each tick and wake no one.
            || self.session.midi.as_ref().is_some_and(|m| m.port_name().is_some())
            || p.midi_clock_in.is_some()
    }

    /// Whether a change of no action of its own is waiting to become an undo step.
    pub fn settling(&self) -> bool {
        self.driver.settling.is_some()
    }

    /// Whether a tick is waiting for its time.
    pub fn tick_pending(&self) -> bool {
        self.driver.next.is_some()
    }
}
