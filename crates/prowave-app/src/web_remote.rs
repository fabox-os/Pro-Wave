//! The interface of [`prowave_studio::web_remote`].
pub(crate) use prowave_studio::web_remote::*;

use crate::i18n::{tr, trf};
#[cfg(test)]
use std::net::Ipv4Addr;

pub(crate) fn window(ctx: &egui::Context, remote: &mut Remote) {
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
use crate::mixer::Meters;
#[cfg(test)]
use crate::model::Project;
#[cfg(test)]
use crate::waker::Waker;
#[cfg(test)]
use std::time::Duration;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_remote_is_off_until_turned_on_and_off_again_stops_it() {
        let waker = Waker::default();
        let mut p = Project::demo();
        let mut remote = Remote {
            bind: Some(Ipv4Addr::LOCALHOST.into()),
            ..Remote::default()
        };
        tick(&waker, 0.0, &mut p, &mut remote, &Meters::default());
        assert!(remote.server.is_none(), "off by default");
        remote.on = true;
        tick(&waker, 0.0, &mut p, &mut remote, &Meters::default());
        let server = remote.server.as_ref().unwrap();
        assert!(server.addr().ip().is_loopback());
        assert_eq!(server.code().len(), 6);
        let addr = server.addr();
        remote.on = false;
        tick(&waker, 0.0, &mut p, &mut remote, &Meters::default());
        assert!(remote.server.is_none());
        std::thread::sleep(Duration::from_millis(100));
        assert!(std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err());
    }
}
