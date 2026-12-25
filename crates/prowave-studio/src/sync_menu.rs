//! The right-click menu of the SMPTE time in the control bar (Logic Pro: Project Settings >
//! Synchronization): the frame rate and start time the time is shown with, and the MIDI ports
//! MIDI Time Code goes out to and is followed from.

use prowave_engine::SmpteRate;

use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::native_popup::Item;
use crate::project_io::valid_smpte_start;

/// The start times the menu offers: midnight, Logic's own 01:00:00:00, and the 00:59:55:00 of
/// film work, which leaves five seconds before the hour for a countdown.
const STARTS: [[u8; 4]; 3] = [[0, 0, 0, 0], [0, 59, 55, 0], [1, 0, 0, 0]];

/// A frame rate as the menu names it.
pub fn rate_label(rate: SmpteRate) -> String {
    match rate {
        SmpteRate::Fps24 => trf("{} fps", &[&"24"]),
        SmpteRate::Fps25 => trf("{} fps", &[&"25"]),
        SmpteRate::Fps29_97NonDrop => trf("{} fps", &[&"29.97"]),
        SmpteRate::Fps29_97Drop => trf("{} fps Drop Frame", &[&"29.97"]),
        SmpteRate::Fps30 => trf("{} fps", &[&"30"]),
    }
}

fn start_label(start: [u8; 4], rate: SmpteRate) -> String {
    let sep = if rate.is_drop_frame() { ';' } else { ':' };
    format!(
        "{:02}:{:02}:{:02}{sep}{:02}",
        start[0], start[1], start[2], start[3]
    )
}

/// What picking a line of the menu does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Rate(SmpteRate),
    Start([u8; 4]),
    ClockIn(Option<String>),
    ClockOut(Option<String>),
    MtcOut(Option<String>),
    MtcIn(Option<String>),
}

/// A submenu of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sub {
    FrameRate,
    StartTime,
    FollowClock,
    SendClock,
    SendTimeCode,
    FollowTimeCode,
}

impl Sub {
    /// The submenus above the separator, and below it.
    pub const DISPLAY: [Sub; 2] = [Sub::FrameRate, Sub::StartTime];
    pub const SYNC: [Sub; 4] = [
        Sub::FollowClock,
        Sub::SendClock,
        Sub::SendTimeCode,
        Sub::FollowTimeCode,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Sub::FrameRate => tr("Frame Rate"),
            Sub::StartTime => tr("Start Time"),
            Sub::FollowClock => tr("Follow MIDI Clock"),
            Sub::SendClock => tr("Send MIDI Clock"),
            Sub::SendTimeCode => tr("Send MIDI Time Code"),
            Sub::FollowTimeCode => tr("Follow MIDI Time Code"),
        }
    }

    /// What is set, as the line that is checked reads, without asking for the MIDI ports.
    pub fn current(self, p: &Project) -> String {
        let port = |port: &Option<String>| port.clone().unwrap_or_else(|| tr("Off").to_string());
        match self {
            Sub::FrameRate => rate_label(p.smpte_rate),
            Sub::StartTime => start_label(p.smpte_start, p.smpte_rate),
            Sub::FollowClock => port(&p.midi_clock_in),
            Sub::SendClock => port(&p.midi_clock_out),
            Sub::SendTimeCode => port(&p.mtc_out),
            Sub::FollowTimeCode => port(&p.mtc_in),
        }
    }

    /// Its lines. The MIDI ports are asked for now.
    pub fn items(self, p: &Project) -> Vec<Item<Pick>> {
        match self {
            Sub::FrameRate => SmpteRate::ALL
                .into_iter()
                .map(|rate| Item::checked(rate_label(rate), p.smpte_rate == rate, Pick::Rate(rate)))
                .collect(),
            Sub::StartTime => STARTS
                .into_iter()
                .map(|start| {
                    let start = valid_smpte_start(start, p.smpte_rate);
                    let text = start_label(start, p.smpte_rate);
                    Item::checked(text, p.smpte_start == start, Pick::Start(start))
                })
                .collect(),
            Sub::FollowClock => ports(crate::clock_in::ports(), &p.midi_clock_in, Pick::ClockIn),
            Sub::SendClock => ports(crate::midi_out::ports(), &p.midi_clock_out, Pick::ClockOut),
            Sub::SendTimeCode => ports(crate::midi_out::ports(), &p.mtc_out, Pick::MtcOut),
            Sub::FollowTimeCode => ports(crate::mtc_in::ports(), &p.mtc_in, Pick::MtcIn),
        }
    }
}

/// Off, then every port, the one in use checked.
fn ports(
    names: Vec<String>,
    current: &Option<String>,
    pick: impl Fn(Option<String>) -> Pick,
) -> Vec<Item<Pick>> {
    let mut items = vec![Item::checked(tr("Off"), current.is_none(), pick(None))];
    if names.is_empty() {
        items.push(Item::action(tr("No MIDI ports found"), pick(None)).enabled(false));
    }
    items.extend(names.into_iter().map(|name| {
        let chosen = current.as_deref() == Some(&name);
        Item::checked(name.clone(), chosen, pick(Some(name)))
    }));
    items
}

/// The whole menu as it would open now.
pub fn items(p: &Project) -> Vec<Item<Pick>> {
    let sub = |sub: Sub| Item::sub(sub.title(), sub.items(p));
    Sub::DISPLAY
        .into_iter()
        .map(sub)
        .chain([Item::Separator])
        .chain(Sub::SYNC.into_iter().map(sub))
        .collect()
}

/// Does what was picked.
pub fn apply(p: &mut Project, pick: Pick) {
    match pick {
        Pick::Rate(rate) => {
            p.smpte_rate = rate;
            p.smpte_start = valid_smpte_start(p.smpte_start, rate);
        }
        Pick::Start(start) => p.smpte_start = start,
        Pick::ClockIn(port) => p.midi_clock_in = port,
        Pick::ClockOut(port) => p.midi_clock_out = port,
        Pick::MtcOut(port) => {
            // A port that is both followed and fed would chase its own time code.
            if port.is_some() {
                p.mtc_in = None;
            }
            p.mtc_out = port;
        }
        Pick::MtcIn(port) => {
            if port.is_some() {
                p.mtc_out = None;
            }
            p.mtc_in = port;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_times_exist_at_every_rate() {
        for rate in SmpteRate::ALL {
            for start in STARTS {
                let fixed = valid_smpte_start(start, rate);
                assert_eq!(valid_smpte_start(fixed, rate), fixed);
                assert!(!start_label(fixed, rate).is_empty());
            }
        }
        assert_eq!(
            start_label([0, 59, 55, 2], SmpteRate::Fps29_97Drop),
            "00:59:55;02"
        );
        assert_eq!(start_label([1, 0, 0, 0], SmpteRate::Fps25), "01:00:00:00");
    }

    #[test]
    fn a_rate_keeps_the_start_time_valid_and_time_code_goes_one_way() {
        let mut p = Project::empty();
        apply(&mut p, Pick::Rate(SmpteRate::Fps29_97Drop));
        apply(&mut p, Pick::Start([1, 0, 0, 0]));
        assert_eq!(p.smpte_rate, SmpteRate::Fps29_97Drop);
        assert_eq!(p.smpte_start, [1, 0, 0, 0]);

        apply(&mut p, Pick::MtcIn(Some("desk".to_string())));
        apply(&mut p, Pick::MtcOut(Some("desk".to_string())));
        assert_eq!(
            (p.mtc_in.as_deref(), p.mtc_out.as_deref()),
            (None, Some("desk"))
        );
        apply(&mut p, Pick::MtcIn(Some("desk".to_string())));
        assert_eq!(
            (p.mtc_in.as_deref(), p.mtc_out.as_deref()),
            (Some("desk"), None)
        );
        // Switching one off leaves the other.
        apply(&mut p, Pick::MtcOut(None));
        assert_eq!(p.mtc_in.as_deref(), Some("desk"));
    }

    #[test]
    fn the_menu_checks_what_is_set() {
        let p = Project::empty();
        let checked = |sub: Sub| {
            sub.items(&p)
                .into_iter()
                .filter(|i| matches!(i, Item::Action { checked: true, .. }))
                .count()
        };
        for sub in Sub::DISPLAY.into_iter().chain(Sub::SYNC) {
            assert_eq!(checked(sub), 1, "{sub:?}");
        }
        assert_eq!(items(&p).len(), 7);
    }
}
