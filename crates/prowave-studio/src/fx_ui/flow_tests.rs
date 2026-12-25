
use super::*;
use crate::model::Insert;

use crate::plugin_ui_prefs::PluginUiMode;

#[test]
fn plumbline_shows_its_notes_and_its_settings_in_words() {
    let kind = FxKind::Plumbline;
    let text = |name: &str, v: f32| {
        let info = kind.params().iter().find(|q| q.name == name).unwrap();
        param_text(kind, info, v)
    };
    assert_eq!(text("Key", 10.0), "A");
    assert_eq!(text("Scale", 2.0), "Minor");
    assert_eq!(text("Retune Speed", 35.0), "35 ms");
    assert_eq!(text("Flex-Tune", 0.0), "Off");
    assert_eq!(text("Formant", -300.0), "-3.0 st");
}

#[test]
fn plugin_view_defaults_to_the_preference() {
    assert_eq!(
        plugin_view(true, false, PluginUiMode::Sliders, None),
        PluginView::Sliders
    );
    assert_eq!(
        plugin_view(true, false, PluginUiMode::Editor, None),
        PluginView::Editor
    );
}

#[test]
fn plugin_view_honors_an_explicit_choice() {
    assert_eq!(
        plugin_view(
            true,
            false,
            PluginUiMode::Sliders,
            Some(PluginUiMode::Editor),
        ),
        PluginView::Editor
    );
    assert_eq!(
        plugin_view(
            true,
            false,
            PluginUiMode::Editor,
            Some(PluginUiMode::Sliders),
        ),
        PluginView::Sliders
    );
}

#[test]
fn plugin_view_falls_back_when_there_is_no_usable_editor() {
    assert_eq!(
        plugin_view(false, false, PluginUiMode::Editor, None),
        PluginView::Sliders
    );
    assert_eq!(
        plugin_view(true, true, PluginUiMode::Editor, Some(PluginUiMode::Editor),),
        PluginView::Sliders
    );
}

#[test]
fn a_knob_of_a_stereo_out_effect_moves_its_setting() {
    let mut p = Project::empty();
    p.master_inserts = vec![Insert::new(FxKind::Compressor)];
    let insert = p.master_inserts[0];
    let edit = |param, value| Edit {
        param,
        value,
        ended: true,
    };
    apply_effect(
        &mut p,
        crate::mixer::MASTER_STRIP,
        0,
        insert,
        insert,
        // Out of range, not finite, or a parameter the effect does not have.
        &[
            edit(0, -30.0),
            edit(1, 1000.0),
            edit(2, f32::NAN),
            edit(30, 1.0),
        ],
    );
    let infos = FxKind::Compressor.params();
    let after = p.master_inserts[0];
    assert_eq!(after.params[0], -30.0);
    assert_eq!(after.params[1], infos[1].max);
    assert_eq!(after.params[2], insert.params[2]);
}
