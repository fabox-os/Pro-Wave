//! Help > Web Remote…: the transport and mixer in the browser of a phone or tablet on the
//! local network. Off until the user turns it on in its window, and off again at the next
//! start. The server and its safeguards are `prowave-remote`; here it is started and stopped and
//! fed; `state` says what a device is sent and may change.
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::mixer::Meters;
use crate::model::Project;
use prowave_remote::{lan_address, Server};
use serde_json::json;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

mod plugins;
mod sends;
mod state;
use state::{meters_message, perform, state_message};

const LABELS: &[&str] = &["Web Remote…"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| s.remote.open = !s.remote.open,
    show: |ctx, _, s| window(ctx, &mut s.remote),
    ..Feature::NONE
};

/// Where the server is tried first; another port is taken if this one is busy.
const PORT: u16 = 47_800;
/// The most often the state and meters are sent, in seconds.
const PUSH_EVERY: f64 = 0.05;

#[derive(Default)]
pub struct Remote {
    /// The window is shown.
    pub open: bool,
    /// The user turned the remote on.
    pub on: bool,
    server: Option<Server>,
    /// Why it could not start.
    error: Option<String>,
    /// What was last sent, so only changes go out.
    state: String,
    meters: String,
    strings: String,
    joined: u64,
    pushed: f64,
    /// The address to listen on instead of the local network's (tests).
    bind: Option<IpAddr>,
}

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

impl Remote {
    fn start(&mut self, ctx: &egui::Context) {
        let bind = self
            .bind
            .unwrap_or_else(|| lan_address().unwrap_or(Ipv4Addr::LOCALHOST).into());
        let wake = ctx.clone();
        match Server::start(bind, PORT, Arc::new(move || wake.request_repaint())) {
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

/// Once per frame: starts or stops the server to match the user's choice, carries out the
/// devices' requests and sends them what changed.
pub(crate) fn tick(ctx: &egui::Context, p: &mut Project, remote: &mut Remote, meters: &Meters) {
    match (remote.on, remote.server.is_some()) {
        (true, false) => remote.start(ctx),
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
    let now = ctx.input(|i| i.time);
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
        ctx.request_repaint_after(Duration::from_secs_f64(PUSH_EVERY));
    }
    if p.playing || sounding {
        ctx.request_repaint_after(Duration::from_secs_f64(PUSH_EVERY));
    }
}

fn window(ctx: &egui::Context, remote: &mut Remote) {
    if !remote.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("Web Remote"))
        .id(egui::Id::unique("web-remote"))
        .collapsible(false)
        .resizable(false)
        .default_width(340.0)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .open(&mut open)
        .show(ctx, |ui| {
            ui.checkbox(
                &mut remote.on,
                tr("Let devices on this network control Pro Wave"),
            );
            if let Some(error) = &remote.error {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    trf("The Web Remote could not start: {}", &[error]),
                );
            }
            let Some(server) = &remote.server else {
                return;
            };
            ui.separator();
            ui.label(tr("Open this address in the browser of a phone or tablet:"));
            ui.add(egui::Label::new(
                egui::RichText::new(server.url()).size(18.0).monospace(),
            ));
            if server.addr().ip().is_loopback() {
                ui.label(tr(
                    "No local network was found: only this computer can connect.",
                ));
            }
            ui.label(tr("Pairing code"));
            ui.label(
                egui::RichText::new(server.code())
                    .size(32.0)
                    .monospace()
                    .strong(),
            );
            ui.label(trf("Connected devices: {}", &[&server.clients()]));
            ui.add_space(4.0);
            ui.small(tr(
                "The connection is not encrypted: use it only on a network you trust.",
            ));
        });
    remote.open = open;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_remote_is_off_until_turned_on_and_off_again_stops_it() {
        let ctx = egui::Context::default();
        let mut p = Project::demo();
        let mut remote = Remote {
            bind: Some(Ipv4Addr::LOCALHOST.into()),
            ..Remote::default()
        };
        tick(&ctx, &mut p, &mut remote, &Meters::default());
        assert!(remote.server.is_none(), "off by default");
        remote.on = true;
        tick(&ctx, &mut p, &mut remote, &Meters::default());
        let server = remote.server.as_ref().unwrap();
        assert!(server.addr().ip().is_loopback());
        assert_eq!(server.code().len(), 6);
        let addr = server.addr();
        remote.on = false;
        tick(&ctx, &mut p, &mut remote, &Meters::default());
        assert!(remote.server.is_none());
        std::thread::sleep(Duration::from_millis(100));
        assert!(std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err());
    }
}
