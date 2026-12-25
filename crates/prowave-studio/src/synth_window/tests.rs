use super::*;
use crate::i18n::tr;
use crate::inspector::instrument::shown;
use crate::instrument_slot::{current, Instrument};
use crate::instrument_slot::{has_window, pick};
use crate::model::TrackKind;
use crate::model::{Project, Track};
use crate::ViewState;
use prowave_instruments::Kind;

#[test]
fn a_window_opens_once_and_closes_when_the_track_loses_its_instrument() {
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    open(&mut s, 1);
    open(&mut s, 1);
    assert_eq!(s.instruments.windows, vec![1]);
    p.tracks[1] = Track::new("Keys", TrackKind::Instrument);
    pick(&mut p.tracks[1], Instrument::Plugin(Kind::Organ));
    assert_eq!(shown(&p.tracks[1]), "Vintage B3");
    pick(&mut p.tracks[1], Instrument::Synth);
    assert_eq!(shown(&p.tracks[1]), tr("None"));
    close(&p, &mut s, 1);
    assert!(s.instruments.windows.is_empty());
}

#[test]
fn the_slot_of_a_quick_sampler_and_of_a_drum_pad_opens_the_window_they_have() {
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    p.tracks[1] = Track::new("Keys", TrackKind::Instrument);
    pick(&mut p.tracks[1], Instrument::QuickSampler);
    assert!(has_window(current(&p.tracks[1])));
    open(&mut s, 1);
    follow(&mut p, &mut s);
    assert_eq!(s.instruments.quick, Some(1));
    assert!(s.instruments.windows.is_empty());

    p.tracks[0] = Track::new("Beats", TrackKind::Instrument);
    pick(&mut p.tracks[0], Instrument::DrumMachine);
    p.sync_pad_tracks();
    let kick = p.pad_track(0, 0).expect("a pad track");
    open(&mut s, kick);
    follow(&mut p, &mut s);
    assert_eq!((s.show_drum_machine, s.drum_pad), (Some(0), 0));
    assert!(s.instruments.windows.is_empty());
}
