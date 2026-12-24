use super::*;
use crate::mixer::edit::{apply_insert, InsertAct};
use crate::mixer::insert_move::drop_insert;
use crate::mixer::MixerView;
use crate::model::{Insert, TrackKind};
use prowave_engine::FxKind;

/// Two audio tracks: a Compressor and a Gate on the first, a Limiter on the second.
fn song() -> (Project, MixerView) {
    let mut p = Project::empty();
    p.add_track(TrackKind::Audio);
    p.tracks[0].inserts = vec![Insert::new(FxKind::Compressor), Insert::new(FxKind::Gate)];
    p.tracks[1].inserts = vec![Insert::new(FxKind::Limiter)];
    p.selected_track = 0;
    (p, MixerView::default())
}

fn open(p: &mut Project, v: &mut MixerView, strip: usize, slot: usize) {
    apply_insert(p, v, strip, slot, InsertAct::Open);
    v.plugin_windows.sync(p, &mut v.fx_window);
}

fn sync(p: &Project, v: &mut MixerView) {
    v.plugin_windows.sync(p, &mut v.fx_window);
}

fn places(v: &MixerView) -> Vec<(usize, usize)> {
    v.plugin_windows
        .windows()
        .iter()
        .map(|w| (w.strip, w.slot))
        .collect()
}

#[test]
fn linked_one_window_shows_what_was_opened_last() {
    let (mut p, mut v) = song();
    open(&mut p, &mut v, 0, 0);
    let key = v.plugin_windows.current();
    open(&mut p, &mut v, 1, 0);
    assert_eq!(places(&v), [(1, 0)]);
    assert_eq!(v.plugin_windows.current(), key, "the same window");
    assert_eq!(v.fx_window, Some((1, 0)));
}

#[test]
fn unlinked_each_plug_in_gets_a_window_and_keeps_it() {
    let (mut p, mut v) = song();
    v.plugin_windows.link = LinkMode::Off;
    open(&mut p, &mut v, 0, 0);
    open(&mut p, &mut v, 0, 1);
    open(&mut p, &mut v, 1, 0);
    assert_eq!(places(&v), [(0, 0), (0, 1), (1, 0)]);
    // Asking for one again brings it forward; it gets no second window.
    open(&mut p, &mut v, 0, 0);
    assert_eq!(places(&v), [(0, 1), (1, 0), (0, 0)]);
    let front = v.plugin_windows.current();
    assert_eq!(v.plugin_windows.take_raise(), front);
    let key = v.plugin_windows.windows()[0].key;
    v.plugin_windows.close(key, &mut v.fx_window);
    assert_eq!(places(&v), [(1, 0), (0, 0)]);
}

#[test]
fn a_window_follows_its_plug_in_and_closes_with_it() {
    let (mut p, mut v) = song();
    v.plugin_windows.link = LinkMode::Off;
    open(&mut p, &mut v, 1, 0);
    open(&mut p, &mut v, 0, 1);
    // Moved up, then to another strip.
    apply_insert(&mut p, &mut v, 0, 1, InsertAct::Move(-1));
    sync(&p, &mut v);
    assert_eq!(places(&v), [(1, 0), (0, 0)]);
    drop_insert(&mut p, &mut v, (0, 0), (1, 1), false);
    sync(&p, &mut v);
    assert_eq!(places(&v), [(1, 0), (1, 1)]);
    // Its track moves.
    p.tracks.swap(0, 1);
    sync(&p, &mut v);
    assert_eq!(places(&v), [(0, 0), (0, 1)]);
    assert_eq!(v.fx_window, Some((0, 1)));
    // Replaced, the slot's window shows the new plug-in.
    let act = InsertAct::Replace(Insert::new(FxKind::Echo));
    apply_insert(&mut p, &mut v, 0, 1, act);
    sync(&p, &mut v);
    assert_eq!(places(&v), [(0, 0), (0, 1)]);
    // Removed, its window goes and the other stays.
    apply_insert(&mut p, &mut v, 0, 1, InsertAct::Remove);
    sync(&p, &mut v);
    assert_eq!(places(&v), [(0, 0)]);
    assert_eq!(v.fx_window, Some((0, 0)));
    // A copy of a strip is not what the window shows.
    p.tracks.remove(0);
    sync(&p, &mut v);
    assert_eq!(places(&v), []);
    assert_eq!(v.fx_window, None);
}

#[test]
fn multi_shows_the_selected_track_s_plug_in_of_the_same_row() {
    let (mut p, mut v) = song();
    v.plugin_windows.link = LinkMode::Multi;
    open(&mut p, &mut v, 0, 0);
    open(&mut p, &mut v, 0, 1);
    p.selected_track = 1;
    sync(&p, &mut v);
    // The second track has no second effect: that window stays.
    assert_eq!(places(&v), [(1, 0), (0, 1)]);
}

#[test]
fn closing_by_command_closes_the_window_used_last() {
    let (mut p, mut v) = song();
    v.plugin_windows.link = LinkMode::Off;
    open(&mut p, &mut v, 0, 0);
    open(&mut p, &mut v, 1, 0);
    let first = v.plugin_windows.windows()[0].key;
    v.plugin_windows.focus(first, &mut v.fx_window);
    assert_eq!(v.fx_window, Some((0, 0)));
    v.fx_window = None;
    sync(&p, &mut v);
    assert_eq!(places(&v), [(1, 0)]);
    assert_eq!(v.fx_window, Some((1, 0)));
}

#[test]
fn show_hide_all_brings_the_same_windows_back() {
    let (mut p, mut v) = song();
    v.plugin_windows.link = LinkMode::Off;
    open(&mut p, &mut v, 0, 0);
    assert!(!v.plugin_windows.toggle_all(&mut v.fx_window), "one window");
    open(&mut p, &mut v, 1, 0);
    assert!(v.plugin_windows.toggle_all(&mut v.fx_window));
    sync(&p, &mut v);
    assert_eq!((places(&v), v.fx_window), (vec![], None));
    assert!(v.plugin_windows.toggle_all(&mut v.fx_window));
    sync(&p, &mut v);
    assert_eq!(places(&v), [(0, 0), (1, 0)]);
}

#[test]
fn a_slot_s_menu_chooses_the_view() {
    let (mut p, mut v) = song();
    apply_insert(&mut p, &mut v, 0, 0, InsertAct::Controls);
    sync(&p, &mut v);
    let view = v.plugin_windows.windows()[0].view;
    assert_eq!(view, Some(PluginUiMode::Sliders));
    // Asked again with the window open: the view is applied to it.
    apply_insert(&mut p, &mut v, 0, 0, InsertAct::Open);
    sync(&p, &mut v);
    assert_eq!(v.plugin_windows.windows().len(), 1);
}
