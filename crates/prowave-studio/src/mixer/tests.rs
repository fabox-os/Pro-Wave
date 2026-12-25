use super::*;
use crate::mixer::edit::{apply_insert, InsertAct};
use crate::mixer::slot_menus::{aux_bus_items, aux_bus_names, port_items, source_items};
use crate::mixer::slot_menus::{paste_strips, select_audio_strips};
use crate::model::Insert;
use prowave_engine::FxKind;
use prowave_engine::InputSource;

#[test]
fn mixer_defaults_to_the_saved_plugin_ui_mode() {
    // `default()` must read the persisted preference rather than hard-code sliders. The
    // round-trip of that file is covered in `plugin_ui_prefs`; this checks the wiring.
    assert_eq!(
        MixerView::default().preferred_plugin_ui,
        crate::plugin_ui_prefs::load()
    );
    assert_eq!(
        MixerView::with_plugin_ui(PluginUiMode::Editor).preferred_plugin_ui,
        PluginUiMode::Editor
    );
}

fn mixer_project() -> Project {
    let mut p = Project::empty();
    p.add_track(TrackKind::Aux);
    p.selected_track = 0;
    p
}

#[test]
fn select_audio_strips_paste_and_signal_flow_work_on_several_strips() {
    let mut p = mixer_project();
    let a = p.add_track(TrackKind::Audio);
    let b = p.add_track(TrackKind::Audio);
    p.selected_track = 0;
    let mut extra = Vec::new();
    select_audio_strips(&mut p, &mut extra);
    assert_eq!((p.selected_track, extra.clone()), (a, vec![b]));

    let copied = CopiedStrip {
        inserts: Vec::new(),
        sends: Vec::new(),
        volume_db: -6.0,
        pan: 0.5,
    };
    paste_strips(&mut p, &copied, &[a, b]);
    assert_eq!((p.tracks[a].volume_db, p.tracks[b].volume_db), (-6.0, -6.0));
    assert_eq!(p.tracks[0].volume_db, 0.0);

    let mut v = MixerView::default();
    let all = strip_keys(&p, &v).len();
    v.signal_flow = true;
    p.selected_track = a;
    let flow = strip_keys(&p, &v);
    assert!(flow.len() < all);
    assert!(flow.contains(&StripKey::Track(a)) && !flow.contains(&StripKey::Track(b)));
}

#[test]
fn the_slot_menus_add_replace_move_bypass_and_remove_effects() {
    let mut p = mixer_project();
    let mut v = MixerView::default();
    for kind in [FxKind::ChannelEq, FxKind::Compressor, FxKind::Reverb] {
        apply_insert(&mut p, &mut v, 0, 99, InsertAct::Add(Insert::new(kind)));
    }
    let kinds = |p: &Project| {
        p.tracks[0]
            .inserts
            .iter()
            .map(|x| x.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(&p),
        [FxKind::ChannelEq, FxKind::Compressor, FxKind::Reverb]
    );
    assert_eq!(v.fx_window, Some((0, 2)), "a new effect opens its window");
    apply_insert(&mut p, &mut v, 0, 2, InsertAct::Move(-1));
    assert_eq!(
        kinds(&p),
        [FxKind::ChannelEq, FxKind::Reverb, FxKind::Compressor]
    );
    assert_eq!(v.fx_window, Some((0, 1)), "the window follows its effect");
    apply_insert(&mut p, &mut v, 0, 0, InsertAct::Move(-1));
    apply_insert(&mut p, &mut v, 0, 2, InsertAct::Move(1));
    assert_eq!(kinds(&p).len(), 3, "moving past an end does nothing");
    apply_insert(&mut p, &mut v, 0, 1, InsertAct::Bypass);
    assert!(p.tracks[0].inserts[1].bypass);
    apply_insert(
        &mut p,
        &mut v,
        0,
        1,
        InsertAct::Replace(Insert::new(FxKind::Delay)),
    );
    assert_eq!(p.tracks[0].inserts[1], Insert::new(FxKind::Delay));
    apply_insert(&mut p, &mut v, 0, 0, InsertAct::Remove);
    assert_eq!(
        v.fx_window,
        Some((0, 0)),
        "the window moved up with the others"
    );
    apply_insert(&mut p, &mut v, 0, 0, InsertAct::Remove);
    assert_eq!(v.fx_window, None, "its effect is gone");
    apply_insert(&mut p, &mut v, 0, 5, InsertAct::Remove);
    apply_insert(&mut p, &mut v, 9, 0, InsertAct::Open);
    for _ in 0..20 {
        apply_insert(
            &mut p,
            &mut v,
            0,
            0,
            InsertAct::Add(Insert::new(FxKind::Chorus)),
        );
    }
    assert_eq!(p.tracks[0].inserts.len(), prowave_engine::MAX_INSERTS);
}

#[test]
fn no_plug_in_removes_a_filled_slots_effect() {
    let mut p = mixer_project();
    let mut v = MixerView::default();
    apply_insert(
        &mut p,
        &mut v,
        0,
        0,
        InsertAct::Add(Insert::new(FxKind::Delay)),
    );
    apply_insert(
        &mut p,
        &mut v,
        0,
        1,
        InsertAct::Add(Insert::new(FxKind::Reverb)),
    );
    apply_insert(&mut p, &mut v, 0, 0, InsertAct::Remove);
    assert_eq!(
        p.tracks[0].inserts.len(),
        1,
        "only the first slot is cleared"
    );
    assert_eq!(p.tracks[0].inserts[0].kind, FxKind::Reverb);
    apply_insert(&mut p, &mut v, 0, 1, InsertAct::Remove);
    assert_eq!(
        p.tracks[0].inserts.len(),
        1,
        "No Plug-in on the empty slot does nothing"
    );
}

#[test]
fn the_stereo_out_strip_takes_the_audio_fx_menu_like_a_track() {
    let mut p = Project::empty();
    let mut v = MixerView::default();
    apply_insert(
        &mut p,
        &mut v,
        MASTER_STRIP,
        0,
        InsertAct::Add(Insert::new(FxKind::Reverb)),
    );
    apply_insert(
        &mut p,
        &mut v,
        MASTER_STRIP,
        1,
        InsertAct::Add(Insert::new(FxKind::Compressor)),
    );
    assert_eq!(p.master_inserts.len(), 2);
    assert!(p.tracks[0].inserts.is_empty(), "no track was touched");
    assert_eq!(
        v.fx_window,
        Some((MASTER_STRIP, 1)),
        "the new effect's window opens"
    );
    apply_insert(&mut p, &mut v, MASTER_STRIP, 0, InsertAct::Bypass);
    assert!(p.master_inserts[0].bypass);
    apply_insert(&mut p, &mut v, MASTER_STRIP, 0, InsertAct::Move(1));
    assert_eq!(p.master_inserts[1].kind, FxKind::Reverb);
    assert_eq!(
        v.fx_window,
        Some((MASTER_STRIP, 0)),
        "the window follows its effect"
    );
    apply_insert(
        &mut p,
        &mut v,
        MASTER_STRIP,
        0,
        InsertAct::Replace(Insert::new(FxKind::Delay)),
    );
    assert_eq!(p.master_inserts[0], Insert::new(FxKind::Delay));
    apply_insert(&mut p, &mut v, MASTER_STRIP, 0, InsertAct::Remove);
    assert_eq!(p.master_inserts.len(), 1);
}

#[test]
fn a_bus_names_the_aux_strip_that_listens_to_it() {
    let mut p = Project::empty();
    p.add_track(TrackKind::Audio);
    p.add_track(TrackKind::Aux);
    p.add_track(TrackKind::Aux);
    let aux = aux_bus_names(&p);
    // The first Aux listens to Bus 1 and the second to Bus 2, in track order.
    assert_eq!(
        aux,
        vec![(1, "Aux 1".to_string()), (2, "Aux 2".to_string())]
    );
    assert_eq!(bus_label(1, &aux), "Bus 1 › Aux 1");
    assert_eq!(bus_label(3, &aux), "Bus 3");
}

fn picks<A: Clone>(items: &[Item<A>]) -> Vec<(String, A)> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Item::Action { text, action, .. } => out.push((text.clone(), action.clone())),
            Item::Sub { items, .. } => out.extend(picks(items)),
            Item::Label(_) | Item::Separator => {}
        }
    }
    out
}

fn checked<A>(items: &[Item<A>]) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Item::Action {
                text,
                checked: true,
                ..
            } => out.push(text.clone()),
            Item::Sub { items, .. } => out.extend(checked(items)),
            _ => {}
        }
    }
    out
}

#[test]
fn an_audio_inputs_menu_is_logics_inputs_pairs_and_the_bus_submenu() {
    let items = source_items(InputSource::Stereo(2), 4, |s| s);
    let lines: Vec<&str> = items
        .iter()
        .filter_map(|i| match i {
            Item::Action { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines,
        [
            "No Input",
            "Input 1",
            "Input 2",
            "Input 3",
            "Input 4",
            "Input 1 + 2",
            "Input 3 + 4"
        ]
    );
    assert_eq!(checked(&items), ["Input 3 + 4"], "the pair in use");
    let Some(Item::Sub {
        text, items: bus, ..
    }) = items.last()
    else {
        panic!("the Bus submenu comes last");
    };
    assert_eq!(text, "Bus");
    let shown_buses: Vec<u16> = picks(&items)
        .into_iter()
        .filter_map(|(_, s)| match s {
            InputSource::Bus(b) => Some(b),
            _ => None,
        })
        .collect();
    assert_eq!(
        shown_buses,
        (1..=256).collect::<Vec<u16>>(),
        "all 256 buses"
    );
    // Buses 1 to 32 are listed directly, then the pages of 32 as submenus.
    assert_eq!(
        bus.iter()
            .take_while(|i| !matches!(i, Item::Separator))
            .count(),
        32
    );
    let pages: Vec<&str> = bus
        .iter()
        .filter_map(|i| match i {
            Item::Sub { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        pages,
        [
            "33 - 64",
            "65 - 96",
            "97 - 128",
            "129 - 160",
            "161 - 192",
            "193 - 224",
            "225 - 256"
        ]
    );
}

#[test]
fn no_input_and_a_bus_are_checked_and_a_device_without_inputs_lists_none() {
    assert_eq!(
        checked(&source_items(InputSource::None, 2, |s| s)),
        ["No Input"]
    );
    let bus = source_items(InputSource::Bus(22), 0, |s| s);
    assert_eq!(checked(&bus), ["Bus 22"]);
    assert!(
        !picks(&bus).iter().any(|(t, _)| t.starts_with("Input")),
        "no device inputs"
    );
    assert!(picks(&source_items(InputSource::None, 2, |s| s))
        .contains(&("Input 2".to_string(), InputSource::Mono(1))));
}

#[test]
fn an_aux_input_menu_is_the_bus_submenu_checked_on_its_bus() {
    let items = aux_bus_items(9);
    assert_eq!(
        items.len(),
        1,
        "an Aux takes no device input, so no No Input"
    );
    assert_eq!(checked(&items), ["Bus 9"]);
    let all = picks(&items);
    assert_eq!(all.len(), 256);
    assert!(all.contains(&("Bus 256".to_string(), 256)));
}

#[test]
fn the_port_menu_has_no_port_and_keeps_a_port_that_is_gone() {
    let ports = ["Synth".to_string(), "IAC".to_string()];
    let items = port_items(Some("Gone"), &ports, |p| p);
    assert_eq!(checked(&items), ["Gone"]);
    let names: Vec<String> = picks(&items).into_iter().map(|(t, _)| t).collect();
    assert_eq!(names, ["No Port", "Gone", "Synth", "IAC"]);
    let items = port_items(Some("IAC"), &ports, |p| p);
    assert_eq!(checked(&items), ["IAC"]);
    assert_eq!(picks(&items)[0], ("No Port".to_string(), None));
    assert_eq!(checked(&port_items(None, &ports, |p| p)), ["No Port"]);
}

#[test]
fn strips_follow_the_filter_buttons_and_folders_have_none() {
    let all = [true; 8];
    let mut only_aux = [false; 8];
    only_aux[2] = true;
    assert!(strip_visible(TrackKind::Aux, &all));
    assert!(strip_visible(TrackKind::Aux, &only_aux));
    assert!(!strip_visible(TrackKind::Audio, &only_aux));
    assert!(!strip_visible(TrackKind::Instrument, &only_aux));
    assert!(!strip_visible(TrackKind::Aux, &[false; 8]));
    assert!(
        !strip_visible(TrackKind::Folder, &all),
        "a folder has no channel strip"
    );
}
