//! The Web Remote's plug-in panel: a strip's effects, their bypass and their settings. A device
//! names an effect by its strip (0 is Stereo Out), its place and its name, so one that was
//! reordered or replaced meanwhile is refused rather than changed by mistake.
use super::state::{flag, number, number_of, MAX_TRACKS};
use crate::automation;
use crate::i18n::tr;
use crate::model::{AutoTarget, Insert, Project};
use serde_json::{json, Value};

/// The most settings of one plug-in a device is sent.
const MAX_SETTINGS: usize = 128;

/// The names and bypass of a strip's effects, for its buttons.
pub(super) fn summary(inserts: &[Insert]) -> Value {
    inserts
        .iter()
        .map(|i| json!({"name": i.label(), "bypass": i.bypass}))
        .collect()
}

/// Where the effect of a request is: its strip (`None` for Stereo Out) and its slot.
fn find(p: &Project, params: &Value) -> Result<(Option<usize>, usize), String> {
    let track = match number_of(params, "track")? {
        0 => None,
        n => Some(
            usize::try_from(n - 1)
                .ok()
                .filter(|&i| i < p.tracks.len().min(MAX_TRACKS))
                .ok_or("no such track")?,
        ),
    };
    let slot = usize::try_from(number_of(params, "slot")?).map_err(|e| e.to_string())?;
    let insert = inserts(p, track).get(slot).ok_or("no such effect")?;
    if params
        .get("name")
        .is_some_and(|name| name.as_str() != Some(&insert.label()))
    {
        return Err("another effect is in that place now".into());
    }
    Ok((track, slot))
}

fn inserts(p: &Project, track: Option<usize>) -> &[Insert] {
    match track {
        Some(i) => &p.tracks[i].inserts,
        None => &p.master_inserts,
    }
}

fn insert_mut(p: &mut Project, track: Option<usize>, slot: usize) -> Option<&mut Insert> {
    match track {
        Some(i) => p.tracks[i].inserts.get_mut(slot),
        None => p.master_inserts.get_mut(slot),
    }
}

/// How many settings the panel shows for `insert`.
fn count(insert: &Insert) -> usize {
    let n = if insert.hosted != 0 {
        crate::hosted_plugins::param_count(insert.hosted)
    } else if let Some(id) = insert.plugin {
        crate::plugins::info(id).map_or(0, |i| i.controls.len().min(insert.params.len()))
    } else {
        insert.kind.params().len()
    };
    n.min(MAX_SETTINGS)
}

/// The lane's value while the strip plays one for setting `k`, and whether the user may move
/// it now.
fn automated(p: &Project, track: Option<usize>, slot: usize, k: usize) -> (Option<f32>, bool) {
    // Stereo Out has no automation lanes.
    let Some(t) = track.map(|i| &p.tracks[i]) else {
        return (None, false);
    };
    let target = AutoTarget::Fx {
        slot: slot as u8,
        param: k as u8,
    };
    let played = t.auto.played(target, p.position_beats);
    (played, played.is_some() || !automation::editable(t, target))
}

/// Setting `k` as the panel shows it: its name, its position 0..=1, its value in words and,
/// for a list or a switch, the choices with their positions.
fn setting(insert: &Insert, k: usize, played: Option<f32>) -> Value {
    if insert.hosted != 0 {
        let value = played.unwrap_or_else(|| crate::hosted_plugins::param(insert.hosted, k));
        return json!({
            "name": crate::hosted_plugins::param_name(insert.hosted, k),
            "value": value,
            "text": format!("{:.0} %", value * 100.0),
        });
    }
    if let Some(info) = insert.plugin.and_then(crate::plugins::info) {
        let control = &info.controls[k];
        let value = played.unwrap_or(insert.params[k]);
        return json!({
            "name": control.name,
            "value": value,
            "text": control.text(control.clamp(control.at_norm(value))),
        });
    }
    let kind = insert.kind;
    let info = &kind.params()[k];
    let natural = played.map_or(insert.params[k], |n| info.from_norm(n));
    let mut out = json!({
        "name": info.name,
        "value": info.to_norm(natural),
        "text": crate::fx_ui::param_text(kind, info, natural),
    });
    let listed = crate::fxp_common::choices(kind, info).is_some() || info.name == "Side Chain";
    if listed {
        out["choices"] = (info.min as u32..=info.max as u32)
            .map(|c| {
                let c = c as f32;
                json!({"value": info.to_norm(c), "name": crate::fx_ui::param_text(kind, info, c)})
            })
            .collect();
    }
    out
}

/// The panel of one effect.
pub(super) fn view(p: &Project, params: &Value) -> Result<Value, String> {
    let (track, slot) = find(p, params)?;
    let insert = &inserts(p, track)[slot];
    let missing = insert.hosted == 0
        && insert
            .plugin
            .is_some_and(|id| crate::plugins::info(id).is_none());
    let settings: Vec<Value> = (0..count(insert))
        .map(|k| {
            let (played, locked) = automated(p, track, slot, k);
            let mut s = setting(insert, k, played);
            s["locked"] = json!(locked);
            s
        })
        .collect();
    let note = if missing {
        Some(tr(
            "This plug-in is not on this computer; the sound passes through.",
        ))
    } else if settings.is_empty() {
        Some(tr("This plug-in has no settings."))
    } else {
        None
    };
    Ok(json!({
        "type": "plugin",
        "track": track.map_or(0, |i| i + 1),
        "slot": slot,
        "name": insert.label(),
        "strip": track.map_or_else(|| tr("Stereo Out").to_string(), |i| p.tracks[i].name.clone()),
        "bypass": insert.bypass,
        "note": note,
        "settings": settings,
    }))
}

/// Switches an effect off or on.
pub(super) fn bypass(p: &mut Project, params: &Value) -> Result<Value, String> {
    let (track, slot) = find(p, params)?;
    let on = flag(params, "on")?;
    if let Some(insert) = insert_mut(p, track, slot) {
        insert.bypass = on;
    }
    view(p, params)
}

/// Moves one setting to position `value` (0..=1). `ended` (the default) says the finger left
/// the control, which ends a Touch pass.
pub(super) fn set(p: &mut Project, params: &Value) -> Result<Value, String> {
    let (track, slot) = find(p, params)?;
    let value = number(params, "value", &(0.0..=1.0))?;
    let k = usize::try_from(number_of(params, "param")?).map_err(|e| e.to_string())?;
    let insert = inserts(p, track)[slot];
    if k >= count(&insert) {
        return Err("no such setting".into());
    }
    let ended = params.get("ended").and_then(Value::as_bool).unwrap_or(true);
    // What automation and the built-in effects keep: the setting's own units (a plug-in's
    // settings are positions).
    let natural = if insert.hosted != 0 {
        value
    } else {
        insert
            .kind
            .params()
            .get(k)
            .map_or(value, |i| i.from_norm(value))
    };
    match track {
        Some(i) => {
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: k as u8,
            };
            if !automation::editable(&p.tracks[i], target) {
                return Err("the setting is playing its automation".into());
            }
            let (beat, playing) = (p.position_beats, p.playing);
            automation::moved(&mut p.tracks[i], target, natural);
            if ended {
                automation::released(&mut p.tracks[i], target, beat, playing);
            }
        }
        None if insert.hosted != 0 => {
            crate::hosted_plugins::set_param(insert.hosted, k, natural);
        }
        None => {
            if let Some(insert) = p.master_inserts.get_mut(slot) {
                if let Some(to) = insert.params.get_mut(k) {
                    *to = natural;
                }
            }
        }
    }
    view(p, params)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::AutoMode;
    use crate::web_remote::state::{perform, state_message};
    use prowave_engine::FxKind;
    use prowave_remote::Request;

    fn call(p: &mut Project, method: &'static str, params: Value) -> Result<Value, String> {
        perform(
            &Request {
                client: 1,
                id: json!(1),
                method,
                params,
            },
            p,
        )
    }

    fn with_effects() -> Project {
        let mut p = Project::demo();
        p.tracks[0].inserts = vec![
            Insert::new(FxKind::Compressor),
            Insert::new(FxKind::Tremolo),
        ];
        p.master_inserts = vec![Insert::new(FxKind::Compressor)];
        p
    }

    #[test]
    fn a_device_sees_an_effects_settings_and_moves_and_bypasses_it() {
        let mut p = with_effects();
        let state = state_message(&p);
        assert_eq!(state["tracks"][0]["inserts"][1]["name"], json!("Tremolo"));
        assert_eq!(state["master"]["inserts"][0]["bypass"], json!(false));

        let at = json!({"track": 1, "slot": 1});
        let view = call(&mut p, "plugins.get", at).unwrap();
        assert_eq!(view["name"], json!("Tremolo"));
        let settings = view["settings"].as_array().unwrap();
        assert_eq!(settings.len(), FxKind::Tremolo.params().len());
        let sync = settings
            .iter()
            .position(|s| s["choices"].is_array())
            .unwrap();
        assert_eq!(settings[sync]["choices"].as_array().unwrap().len(), 2);
        assert_eq!(settings[0]["locked"], json!(false));

        for (k, info) in FxKind::Tremolo.params().iter().enumerate() {
            let set = json!({"track": 1, "slot": 1, "name": "Tremolo", "param": k, "value": 1.0});
            let view = call(&mut p, "plugin.set", set).unwrap();
            assert_eq!(p.tracks[0].inserts[1].params[k], info.from_norm(1.0));
            assert!((view["settings"][k]["value"].as_f64().unwrap() - 1.0).abs() < 1e-3);
        }
        let view = call(
            &mut p,
            "plugin.bypass",
            json!({"track": 1, "slot": 1, "on": true}),
        );
        assert_eq!(view.unwrap()["bypass"], json!(true));
        assert!(p.tracks[0].inserts[1].bypass && !p.tracks[0].inserts[0].bypass);
    }

    #[test]
    fn stereo_out_effects_are_set_too() {
        let mut p = with_effects();
        let set = json!({"track": 0, "slot": 0, "param": 0, "value": 0.0});
        let view = call(&mut p, "plugin.set", set).unwrap();
        assert_eq!(view["strip"], json!("Stereo Out"));
        assert_eq!(
            p.master_inserts[0].params[0],
            FxKind::Compressor.params()[0].min
        );
    }

    #[test]
    fn a_wrong_place_name_setting_or_value_changes_nothing() {
        let mut p = with_effects();
        let before = p.tracks[0].inserts.clone();
        for bad in [
            json!({"track": 99, "slot": 0, "param": 0, "value": 0.5}),
            json!({"track": 1, "slot": 2, "param": 0, "value": 0.5}),
            json!({"track": 1, "slot": 1, "name": "Gain", "param": 0, "value": 0.5}),
            json!({"track": 1, "slot": 1, "param": 40, "value": 0.5}),
            json!({"track": 1, "slot": 1, "param": -1, "value": 0.5}),
            json!({"track": 1, "slot": 1, "param": 0, "value": 1.5}),
            json!({"track": 1, "slot": 1, "param": 0, "value": "1"}),
            json!(null),
        ] {
            assert!(call(&mut p, "plugin.set", bad.clone()).is_err(), "{bad}");
        }
        let bypass = json!({"track": 1, "slot": 0, "on": 1});
        assert!(call(&mut p, "plugin.bypass", bypass).is_err());
        assert!(p.tracks[0].inserts == before);
    }

    #[test]
    fn a_setting_that_plays_its_automation_is_locked() {
        let mut p = with_effects();
        let target = AutoTarget::Fx { slot: 0, param: 0 };
        p.tracks[0].auto.set_point(target, 0.0, 0.25);
        p.tracks[0].auto.mode = AutoMode::Read;
        let at = json!({"track": 1, "slot": 0});
        let view = call(&mut p, "plugins.get", at).unwrap();
        assert_eq!(view["settings"][0]["locked"], json!(true));
        assert!((view["settings"][0]["value"].as_f64().unwrap() - 0.25).abs() < 1e-3);
        let set = json!({"track": 1, "slot": 0, "param": 0, "value": 0.9});
        assert!(call(&mut p, "plugin.set", set).is_err());
    }
}
