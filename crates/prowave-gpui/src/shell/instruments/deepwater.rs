//! The Deepwater window: the sub bass of a track, synthesized or a one-shot you choose, with
//! its dials.

use gpui::{div, ParentElement, Styled};
use prowave_document::i18n::tr;
use prowave_document::model::DeepwaterUse;
use prowave_studio::deepwater_window::{dials, logarithmic, source_name, whole, SAMPLE_TYPES};
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, Slider, Taper};

use super::parts::{self, body, line, strong};
use super::sampler::choose;
use crate::shell::Look;

fn edit(session: &mut Session, track: usize, change: impl FnOnce(&mut DeepwaterUse)) {
    let t = session.project.tracks.get_mut(track);
    if let Some(deep) = t.and_then(|t| t.deepwater.as_mut()) {
        change(deep);
    }
}

pub(super) fn content(look: &Look) -> gpui::Div {
    let Some(track) = look.view().show_deepwater else {
        return div();
    };
    let t = look.project().tracks.get(track);
    let Some(deep) = t.and_then(|t| t.deepwater.as_ref()) else {
        return div();
    };
    let load = choose(
        look,
        "deepwater-load".into(),
        tr("Choose One-Shot…"),
        || FileDialogSpec::new(Picker::OpenFile).filter("Audio", SAMPLE_TYPES),
        move |shell, path| {
            edit(&mut shell.session, track, |deep| {
                deep.sample = Some(path.to_string_lossy().into_owned());
            });
        },
    );
    let clear = deep.sample.is_some().then(|| {
        parts::push(look, "deepwater-clear", "×", move |session| {
            edit(session, track, |deep| deep.sample = None);
        })
    });
    let source = line()
        .child(strong(source_name(deep)))
        .child(load)
        .children(clear);
    let rows = dials(deep).map(|(i, info)| {
        let value = deep.params[i];
        if info.stepped {
            let check = parts::check(
                look,
                format!("deepwater{i}"),
                "",
                value >= 0.5,
                move |session, on| {
                    edit(session, track, |d| d.params[i] = f32::from(u8::from(on)));
                },
            );
            return parts::row(info.name, 120.0, check);
        }
        let (lo, hi) = (info.lo, info.hi);
        let taper = if logarithmic(i) && lo > 0.0 {
            let span = (hi / lo).ln();
            Taper::mapped(
                move |v| (v / lo).max(1.0).ln() / span,
                move |n| lo * (span * n).exp(),
            )
        } else {
            Taper::linear(lo, hi)
        };
        let round = whole(i);
        let slider = Slider::new(format!("deepwater{i}"), value, taper)
            .width(140.0)
            .label(info.name)
            .on_edit(parts::held(&look.shell, move |session, v| {
                let v = if round { v.round() } else { v };
                edit(session, track, |d| d.params[i] = v);
            }));
        let unit = if info.unit.is_empty() {
            String::new()
        } else {
            format!(" {}", info.unit)
        };
        let text = if round {
            format!("{value:.0}{unit}")
        } else {
            parts::figure(value, lo, hi, &unit)
        };
        parts::row(
            info.name,
            120.0,
            line().child(slider).child(div().w(dp(70.0)).child(text)),
        )
    });
    body().child(source).children(rows)
}
