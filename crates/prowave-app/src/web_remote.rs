//! Help > Web Remote…: the transport and mixer in the browser of a phone or tablet on the
//! local network. Off until the user turns it on in its window, and off again at the next
//! start. The server and its safeguards are `prowave-remote`; here its requests are carried
//! out and the project's state is sent to the paired devices.
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::mixer::Meters;
use crate::model::Project;
use crate::semaphore;
use prowave_remote::{lan_address, Request, Server};
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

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
/// The most tracks shown on a device.
const MAX_TRACKS: usize = 256;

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
        "master": tr("Master"),
        "wrong_code": tr("That is not the code shown on the computer."),
        "locked": tr("Too many wrong codes. Wait, then use the new code."),
        "full": tr("Too many devices are connected."),
        "closed": tr("The connection ended."),
        "mute": tr("Mute"),
        "solo": tr("Solo"),
        "pan": tr("Pan"),
        "volume": tr("Volume"),
    })
    .to_string()
}

/// What a device shows of the project.
fn state_message(p: &Project) -> Value {
    let (bar, beat, _) = p.bar_beat_tick();
    let mut tracks = semaphore::tracks_json(p);
    if let Value::Array(tracks) = &mut tracks {
        tracks.truncate(MAX_TRACKS);
    }
    json!({
        "type": "state",
        "name": p.name,
        "tempo": p.tempo_at(p.position_beats),
        "playing": p.playing,
        "cycle": p.cycle,
        "position": {"bar": bar, "beat": beat},
        "tracks": tracks,
    })
}

fn meters_message(m: &Meters) -> Value {
    // Rounded so that silence and a held level are not sent again and again.
    let pair =
        |(l, r): (f32, f32)| json!([(l * 500.0).round() / 500.0, (r * 500.0).round() / 500.0]);
    json!({
        "type": "meters",
        "master": pair(m.master),
        "tracks": m.tracks.iter().take(MAX_TRACKS).map(|&t| pair(t)).collect::<Vec<_>>(),
    })
}

/// Carries out a device's request. The parameters come from the network: they are checked.
fn perform(request: &Request, p: &mut Project) -> Result<Value, String> {
    match request.method {
        "state.get" => Ok(state_message(p)),
        "transport.cycle" => {
            let on = request.params.get("on").and_then(Value::as_bool);
            p.cycle = on.ok_or("on is true or false")?;
            Ok(state_message(p))
        }
        method => semaphore::control(method, &request.params, p).map_err(|(_, message)| message),
    }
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

    fn request(method: &'static str, params: Value) -> Request {
        Request {
            client: 1,
            id: json!(1),
            method,
            params,
        }
    }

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

    #[test]
    fn requests_drive_the_transport_and_the_mixer_within_their_ranges() {
        let mut p = Project::demo();
        perform(&request("transport.play", Value::Null), &mut p).unwrap();
        assert!(p.playing);
        perform(&request("transport.stop", Value::Null), &mut p).unwrap();
        assert!(!p.playing);
        perform(&request("transport.locate", json!({"bar": 3})), &mut p).unwrap();
        assert_eq!(p.position_beats, 8.0);
        perform(&request("transport.cycle", json!({"on": true})), &mut p).unwrap();
        assert!(p.cycle);
        let set = json!({"track": 2, "volume_db": -12.5, "pan": 0.5, "mute": true});
        perform(&request("track.set", set), &mut p).unwrap();
        let t = &p.tracks[1];
        assert_eq!((t.volume_db, t.pan, t.mute), (-12.5, 0.5, true));
        // Out of range or of the wrong kind: refused, and nothing changes.
        for bad in [
            json!({"track": 2, "volume_db": 100}),
            json!({"track": 2, "pan": "left"}),
            json!({"track": 0, "mute": false}),
            json!({"track": 999, "mute": false}),
            json!(null),
        ] {
            assert!(perform(&request("track.set", bad), &mut p).is_err());
        }
        assert!(perform(&request("transport.cycle", json!({"on": 1})), &mut p).is_err());
        assert!(perform(&request("transport.locate", json!({})), &mut p).is_err());
        assert_eq!(p.tracks[1].volume_db, -12.5);
    }

    #[test]
    fn a_device_is_sent_the_transport_and_every_strip() {
        let mut p = Project::demo();
        p.position_beats = 9.0;
        let state = state_message(&p);
        assert_eq!(state["position"], json!({"bar": 3, "beat": 2}));
        assert_eq!(state["tracks"].as_array().unwrap().len(), p.tracks.len());
        assert_eq!(state["tracks"][0]["name"], json!(p.tracks[0].name));
        let meters = Meters {
            master: (0.25, 0.50001),
            tracks: vec![(0.1, 0.1)],
            ..Meters::default()
        };
        assert_eq!(meters_message(&meters)["master"], json!([0.25, 0.5]));
    }
}
