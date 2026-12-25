//! Help > Web Remote…: the transport and mixer in the browser of a phone or tablet on the
//! local network. Off until the user turns it on in its window, and off again at the next
//! start. The server and its safeguards are `prowave-remote`; here it is started and stopped and
//! fed; `state` says what a device is sent and may change.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::mixer::Meters;
use crate::waker::Waker;
use prowave_remote::lan_address;
use prowave_remote::Server;
use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::sync::Arc;

use crate::i18n::tr;
pub use crate::model::Project;
use serde_json::json;
use state::meters_message;
use state::perform;
use state::state_message;
use std::time::Duration;
const LABELS: &[&str] = &["Web Remote…"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| s.remote.open = !s.remote.open,
    window: Some(WindowId::WebRemote),
    ..Feature::NONE
};

/// Where the server is tried first; another port is taken if this one is busy.
const PORT: u16 = 47_800;

#[derive(Default)]
pub struct Remote {
    /// The window is shown.
    pub open: bool,
    /// The user turned the remote on.
    pub on: bool,
    pub server: Option<Server>,
    /// Why it could not start.
    pub error: Option<String>,
    /// What was last sent, so only changes go out.
    pub state: String,
    pub meters: String,
    pub strings: String,
    pub joined: u64,
    pub pushed: f64,
    /// The address to listen on instead of the local network's (tests).
    pub bind: Option<IpAddr>,
}

impl Remote {
    pub fn start(&mut self, waker: &Waker) {
        let bind = self
            .bind
            .unwrap_or_else(|| lan_address().unwrap_or(Ipv4Addr::LOCALHOST).into());
        let wake = waker.clone();
        match Server::start(bind, PORT, Arc::new(move || wake.wake())) {
            Ok(server) => {
                tracing::info!("web remote at {}", server.url());
                self.server = Some(server);
                self.error = None;
                (self.state, self.meters, self.strings) = Default::default();
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.on = false;
            }
        }
    }
}

pub mod plugins;

pub mod sends;

pub mod state;

/// The most often the state and meters are sent, in seconds.
const PUSH_EVERY: f64 = 0.05;

/// The page's texts in the app's language.
fn strings() -> String {
    json!({
        "code": tr("Pairing code"),
        "connect": tr("Connect"),
        "to_start": tr("Go to Beginning"),
        "back": tr("Rewind"),
        "stop": tr("Stop"),
        "play": tr("Play"),
        "forward": tr("Forward"),
        "cycle": tr("Cycle"),
        "master": tr("Stereo Out"),
        "wrong_code": tr("That is not the code shown on the computer."),
        "locked": tr("Too many wrong codes. Wait, then use the new code."),
        "full": tr("Too many devices are connected."),
        "closed": tr("The connection ended."),
        "mute": tr("Mute"),
        "solo": tr("Solo"),
        "pan": tr("Pan"),
        "volume": tr("Volume"),
        "record": tr("Record"),
        "record_enable": tr("Record Enable"),
        "sends": tr("Sends"),
        "bus": tr("Bus {}"),
        "pre": tr("Pre Fader"),
        "effects": tr("Audio FX"),
        "bypass": tr("Bypass"),
        "close": tr("Close"),
        "add_send": tr("Add Send"),
        "remove_send": tr("Remove Send"),
        "new_bus": tr("New Bus"),
    })
    .to_string()
}

/// Once per frame: starts or stops the server to match the user's choice, carries out the
/// devices' requests and sends them what changed.
pub fn tick(waker: &Waker, now: f64, p: &mut Project, remote: &mut Remote, meters: &Meters) {
    match (remote.on, remote.server.is_some()) {
        (true, false) => remote.start(waker),
        (false, true) => remote.server = None,
        _ => {}
    }
    let Some(server) = &remote.server else {
        return;
    };
    let texts = strings();
    if texts != remote.strings {
        server.set_strings(texts.clone());
        remote.strings = texts;
    }
    while let Some(request) = server.next_request() {
        let result = perform(&request, p);
        server.reply(request.client, &request.id, result);
    }
    if server.clients() == 0 {
        return;
    }
    let joined = server.joined();
    if joined != remote.joined {
        remote.joined = joined;
        (remote.state, remote.meters) = Default::default();
        remote.pushed = f64::MIN;
    }
    let sounding = meters.master.0.max(meters.master.1) > 0.001;
    if now - remote.pushed >= PUSH_EVERY {
        remote.pushed = now;
        let state = state_message(p).to_string();
        if state != remote.state {
            server.broadcast(&state);
            remote.state = state;
        }
        let levels = meters_message(meters).to_string();
        if levels != remote.meters {
            server.broadcast(&levels);
            remote.meters = levels;
        }
    } else {
        waker.wake_after(Duration::from_secs_f64(PUSH_EVERY));
    }
    if p.playing || sounding {
        waker.wake_after(Duration::from_secs_f64(PUSH_EVERY));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
