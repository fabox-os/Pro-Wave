//! The sound settings of the Sampler and Quick Sampler: the dials, the filter, the modulation
//! envelopes, the LFOs and the modulation matrix.

use gpui::{div, ParentElement, Styled};
use prowave_document::i18n::tr;
use prowave_document::model::SamplerUse;
use prowave_engine::sampler::{
    EnvSettings, FilterMode, LfoShape, ModDest, ModSource, SamplerSettings, PARAMS, VOICES,
};
use prowave_studio::instruments::quick_window::Host;
use prowave_studio::instruments::sound_rows::{DIALS, ENVELOPE, FILTER, LFO};
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, Slider, Taper};

use super::parts::{self, line, strong, weak};
use super::sampler::{edit_sampler, key};
use crate::shell::Look;

/// Changes the sampler's settings `T`, found by `find`.
fn of<T: 'static>(
    host: Host,
    find: impl Fn(&mut SamplerSettings) -> &mut T + 'static,
) -> impl Fn(&mut Session, &mut dyn FnMut(&mut T)) + 'static {
    move |session, change| {
        edit_sampler(session, host, |sampler, _| {
            change(find(&mut sampler.settings))
        });
    }
}

fn change(session: &mut Session, host: Host, change: impl FnOnce(&mut SamplerSettings)) {
    edit_sampler(session, host, |sampler, _| change(&mut sampler.settings));
}

/// Level, Attack and Release.
pub(super) fn dials(look: &Look, host: Host, params: [f32; PARAMS]) -> gpui::Div {
    let rows = DIALS.iter().map(|&(i, label, suffix)| {
        let d = prowave_engine::sampler::DIALS[i];
        parts::slide(
            look,
            key(host, format!("dial{i}")),
            tr(label),
            params[i],
            (d.min, d.max),
            suffix,
            false,
            move |session, value| {
                edit_sampler(session, host, |sampler, _| sampler.params[i] = value);
            },
        )
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(2.0))
        .children(rows)
}

/// The filter every voice goes through.
pub(super) fn filter(look: &Look, host: Host, sampler: &SamplerUse) -> gpui::Div {
    let f = &sampler.settings.filter;
    let on = parts::check(
        look,
        key(host, "filter-on"),
        tr("Filter"),
        f.on,
        move |session, on| change(session, host, |s| s.filter.on = on),
    );
    let column = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .child(on);
    if !f.on {
        return column;
    }
    let modes = FilterMode::ALL.iter().enumerate().map(|(i, &mode)| {
        parts::tab(
            look,
            key(host, format!("filter-mode{i}")),
            tr(mode.name()),
            f.mode == mode,
            move |session| change(session, host, |s| s.filter.mode = mode),
        )
    });
    let poles = parts::check(
        look,
        key(host, "four-pole"),
        "24 dB/oct",
        f.four_pole,
        move |session, on| change(session, host, |s| s.filter.four_pole = on),
    );
    let rows = FILTER.iter().enumerate().map(|(i, row)| {
        let id = key(host, format!("filter{i}"));
        parts::setting(look, id, row, f, of(host, |s| &mut s.filter))
    });
    column
        .child(line().child(tr("Type")).children(modes).child(poles))
        .children(rows)
}

fn envelope(look: &Look, host: Host, which: usize, e: &EnvSettings) -> gpui::Div {
    let title = ["Envelope 2", "Envelope 3"][which];
    let rows = ENVELOPE.iter().enumerate().map(|(i, row)| {
        let id = key(host, format!("env{which}-{i}"));
        let find: fn(&mut SamplerSettings) -> &mut EnvSettings = if which == 0 {
            |s| &mut s.env2
        } else {
            |s| &mut s.env3
        };
        parts::setting(look, id, row, e, of(host, find))
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(2.0))
        .child(strong(tr(title)))
        .children(rows)
}

/// The modulation envelopes, the LFOs, the voices and the bend range.
pub(super) fn generators(look: &Look, host: Host, sampler: &SamplerUse) -> gpui::Div {
    let s = &sampler.settings;
    let envelopes = line()
        .items_start()
        .gap(dp(16.0))
        .child(envelope(look, host, 0, &s.env2))
        .child(envelope(look, host, 1, &s.env3));
    let lfos = s.lfos.iter().enumerate().map(|(n, lfo)| {
        let shapes = LfoShape::ALL
            .iter()
            .map(|s| tr(s.name()).to_string())
            .collect();
        let at = LfoShape::ALL
            .iter()
            .position(|&s| s == lfo.shape)
            .unwrap_or(0);
        let shape = parts::list(
            &look.shell,
            key(host, format!("lfo{n}-shape")),
            shapes,
            at,
            120.0,
            move |session, i| {
                change(session, host, |s| {
                    if let Some(&shape) = LfoShape::ALL.get(i) {
                        s.lfos[n].shape = shape;
                    }
                });
            },
        );
        let rows = LFO.iter().enumerate().map(|(i, row)| {
            let id = key(host, format!("lfo{n}-{i}"));
            parts::setting(look, id, row, lfo, of(host, move |s| &mut s.lfos[n]))
        });
        let sync = parts::check(
            look,
            key(host, format!("lfo{n}-sync")),
            tr("Key Sync"),
            lfo.key_sync,
            move |session, on| change(session, host, |s| s.lfos[n].key_sync = on),
        );
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(dp(2.0))
            .child(strong(format!("LFO {}", n + 1)))
            .child(parts::row(tr("Waveform"), 96.0, shape))
            .children(rows)
            .child(sync)
    });
    let voices = parts::whole(
        look,
        key(host, "voices"),
        f32::from(s.voices),
        (1.0, VOICES as f32),
        move |session, v| change(session, host, |s| s.voices = v as u8),
    );
    let bend = parts::number(
        look,
        key(host, "bend"),
        f32::from(s.bend_range),
        (0.0, 24.0),
        0.1,
        56.0,
        |v| format!("{v:.0} st"),
        move |session, v| change(session, host, |s| s.bend_range = v as u8),
    )
    .step(1.0);
    // Two LFOs in a row, the third under the first.
    let mut lfos = lfos.collect::<Vec<_>>().into_iter();
    let first = line()
        .items_start()
        .gap(dp(16.0))
        .children(lfos.by_ref().take(2));
    let rest = line().items_start().gap(dp(16.0)).children(lfos);
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(8.0))
        .child(envelopes)
        .child(first)
        .child(rest)
        .child(
            line()
                .child(tr("Voices"))
                .child(voices)
                .child(tr("Pitch Bend Range"))
                .child(bend),
        )
}

/// The ten rows of the modulation matrix.
pub(super) fn matrix(look: &Look, host: Host, sampler: &SamplerUse) -> gpui::Div {
    let cell = |w: f32| div().flex().flex_shrink_0().items_center().w(dp(w));
    let head = [
        ("#", 22.0),
        ("Source", 124.0),
        ("Via", 124.0),
        ("Destination", 134.0),
        ("Amount", 104.0),
    ];
    let head = line().children(head.map(|(t, w)| cell(w).child(weak(look.theme, tr(t)))));
    let sources = || {
        ModSource::ALL
            .iter()
            .map(|s| tr(s.name()).to_string())
            .collect()
    };
    let rows = sampler.settings.matrix.iter().enumerate().map(|(i, slot)| {
        let source = |id: &str, now: ModSource, via: bool| {
            let at = ModSource::ALL.iter().position(|&s| s == now).unwrap_or(0);
            parts::list(
                &look.shell,
                key(host, format!("{id}{i}")),
                sources(),
                at,
                120.0,
                move |session, n| {
                    change(session, host, |s| {
                        if let Some(&source) = ModSource::ALL.get(n) {
                            if via {
                                s.matrix[i].via = source;
                            } else {
                                s.matrix[i].source = source;
                            }
                        }
                    });
                },
            )
        };
        let dests = ModDest::ALL
            .iter()
            .map(|d| tr(d.name()).to_string())
            .collect();
        let at = ModDest::ALL
            .iter()
            .position(|&d| d == slot.dest)
            .unwrap_or(0);
        let dest = parts::list(
            &look.shell,
            key(host, format!("dest{i}")),
            dests,
            at,
            130.0,
            move |session, n| {
                change(session, host, |s| {
                    if let Some(&dest) = ModDest::ALL.get(n) {
                        s.matrix[i].dest = dest;
                    }
                });
            },
        );
        let amount = Slider::new(
            key(host, format!("amount{i}")),
            slot.amount,
            Taper::linear(-1.0, 1.0),
        )
        .width(100.0)
        .default_value(0.0)
        .label(tr("Amount"))
        .on_edit(parts::held(&look.shell, move |session, v| {
            change(session, host, |s| s.matrix[i].amount = v);
        }));
        let (scale, unit) = slot.dest.scale();
        let value = if slot.dest == ModDest::None {
            String::new()
        } else {
            format!("{:+.1} {unit}", slot.amount * scale)
        };
        line()
            .child(cell(22.0).child((i + 1).to_string()))
            .child(cell(124.0).child(source("source", slot.source, false)))
            .child(cell(124.0).child(source("via", slot.via, true)))
            .child(cell(134.0).child(dest))
            .child(cell(104.0).child(amount))
            .child(div().flex_shrink_0().w(dp(70.0)).child(value))
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(3.0))
        .child(strong(tr("Modulation Matrix")))
        .child(head)
        .children(rows)
}
