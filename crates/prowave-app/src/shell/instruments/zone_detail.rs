//! The settings of the picked zone of the Sampler's Mapping view: its sample, keys and level,
//! playback and envelope.

use gpui::{div, AnyElement, IntoElement, ParentElement, SharedString, Styled};
use prowave_document::i18n::tr;
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::inspector::instrument::AUDIO_TYPES;
use prowave_studio::inspector::number::note_name;
use prowave_studio::instruments::mapping::{Mapping, ZoneDef};
use prowave_studio::instruments::quick_window::Host;
use prowave_studio::instruments::zone_view::{
    loop_name, replace_sample, set_controller, tidy, LOOP_MODES,
};
use prowave_studio::instruments::State as Instruments;
use prowave_studio::session::Session;
use prowave_ui_kit::dp;

use super::parts::{self, error, line, strong};
use super::sampler::{choose, key};
use super::zones::edit_zones;
use crate::shell::Look;

/// Changes the picked zone `i`, keeping its figures in order.
fn zone(track: usize, i: usize, change: impl Fn(&mut ZoneDef) + 'static) -> impl Fn(&mut Session) {
    move |session| {
        edit_zones(session, track, |mapping, _| {
            if let Some(z) = mapping.zones.get_mut(i) {
                change(z);
                tidy(z);
            }
        });
    }
}

fn zone_value(
    track: usize,
    i: usize,
    set: impl Fn(&mut ZoneDef, f32) + 'static,
) -> impl Fn(&mut Session, f32) {
    move |session, value| {
        edit_zones(session, track, |mapping, _| {
            if let Some(z) = mapping.zones.get_mut(i) {
                set(z, value);
                tidy(z);
            }
        });
    }
}

/// The settings of the picked zone.
pub(super) fn detail(
    look: &Look,
    track: usize,
    mapping: &Mapping,
    picked: Option<usize>,
) -> gpui::Div {
    let Some((i, z)) = picked.and_then(|i| Some((i, mapping.zones.get(i)?))) else {
        return div().child(tr("Select a zone to edit it."));
    };
    let host = Host::Track(track);
    let missing = prowave_document::sampler_load::error(&z.path)
        .is_some()
        .then(|| error(look.theme, tr("missing")));
    let pick =
        |id: &str,
         text: &str,
         then: fn(&mut Mapping, &mut Instruments, usize, std::path::PathBuf)| {
            choose(
                look,
                key(host, id),
                text,
                || FileDialogSpec::new(Picker::OpenFile).filter("Audio", AUDIO_TYPES),
                move |shell, path| {
                    edit_zones(&mut shell.session, track, |mapping, state| {
                        if i < mapping.zones.len() {
                            then(mapping, state, i, path);
                        }
                    });
                },
            )
        };
    let replace = pick("replace", tr("Replace Sample…"), |m, _, i, path| {
        replace_sample(&mut m.zones[i], path);
    });
    let take = pick("take", tr("Add Round Robin Take…"), |m, s, i, path| {
        s.editor.zone = m.add_round_robin(i, path).or(s.editor.zone);
    });
    let split = pick("split", tr("Split Velocity Layer…"), |m, s, i, path| {
        s.editor.zone = m.split_velocity(i, path).or(s.editor.zone);
    });
    let remove = parts::push(
        look,
        key(host, "remove"),
        tr("Remove Zone"),
        move |session| {
            edit_zones(session, track, |mapping, state| {
                if i < mapping.zones.len() {
                    mapping.remove_zone(i);
                    state.editor.zone = None;
                }
            });
        },
    );
    let groups: Vec<String> = mapping.groups.iter().map(|g| g.name.clone()).collect();
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .child(line().child(strong(z.name())).children(missing))
        .child(line().child(replace).child(take).child(split).child(remove))
        .child(
            line()
                .items_start()
                .gap(dp(16.0))
                .child(keys_and_level(look, track, i, z, groups))
                .child(playback(look, track, i, z))
                .child(envelope(look, track, i, z)),
        )
}

fn column() -> gpui::Div {
    div().flex().flex_col().flex_shrink_0().gap(dp(2.0))
}

/// The pieces the three columns of a zone's settings are made of.
struct Fields<'a, 'b> {
    look: &'a Look<'b>,
    track: usize,
    i: usize,
}

impl Fields<'_, '_> {
    fn id(&self, what: &str) -> SharedString {
        key(Host::Track(self.track), format!("z{}-{what}", self.i))
    }

    fn number(
        &self,
        what: &str,
        value: f32,
        range: (f32, f32),
        per_point: f32,
        show: fn(f32) -> String,
        set: impl Fn(&mut ZoneDef, f32) + 'static,
    ) -> AnyElement {
        let change = zone_value(self.track, self.i, set);
        parts::number(
            self.look,
            self.id(what),
            value,
            range,
            per_point,
            56.0,
            show,
            change,
        )
        .into_any_element()
    }

    fn check(
        &self,
        what: &str,
        on: bool,
        set: impl Fn(&mut ZoneDef, bool) + Clone + 'static,
    ) -> gpui::Div {
        let (track, i) = (self.track, self.i);
        parts::check(self.look, self.id(what), "", on, move |session, on| {
            let set = set.clone();
            zone(track, i, move |z| set(z, on))(session);
        })
    }
}

fn whole(v: f32) -> String {
    format!("{v:.0}")
}

fn hundredths(v: f32) -> String {
    format!("{v:.2}")
}

fn name(v: f32) -> String {
    note_name(v as u8)
}

const NAME_W: f32 = 84.0;

fn keys_and_level(
    look: &Look,
    track: usize,
    i: usize,
    z: &ZoneDef,
    groups: Vec<String>,
) -> gpui::Div {
    let f = Fields { look, track, i };
    let key = |what, value: u8, set: fn(&mut ZoneDef, u8)| {
        f.number(
            what,
            f32::from(value),
            (0.0, 127.0),
            0.25,
            name,
            move |z, v| {
                set(z, v.round() as u8);
            },
        )
    };
    let velocity = line()
        .child(f.number(
            "vel-low",
            f32::from(z.vel_low),
            (0.0, 127.0),
            0.5,
            whole,
            |z, v| {
                z.vel_low = v.round() as u8;
            },
        ))
        .child(f.number(
            "vel-high",
            f32::from(z.vel_high),
            (0.0, 127.0),
            0.5,
            whole,
            |z, v| {
                z.vel_high = v.round() as u8;
            },
        ));
    let shell = f.look.shell.clone();
    let group = parts::list(
        &shell,
        f.id("group"),
        groups,
        z.group,
        100.0,
        move |session, n| zone(track, i, move |z| z.group = n)(session),
    );
    column()
        .child(parts::row(
            tr("Root Key"),
            NAME_W,
            key("root", z.root_key, |z, v| z.root_key = v),
        ))
        .child(parts::row(
            tr("Low Key"),
            NAME_W,
            key("low", z.key_low, |z, v| z.key_low = v),
        ))
        .child(parts::row(
            tr("High Key"),
            NAME_W,
            key("high", z.key_high, |z, v| z.key_high = v),
        ))
        .child(parts::row(tr("Velocity"), NAME_W, velocity))
        .child(parts::row(
            tr("Tune"),
            NAME_W,
            f.number(
                "tune",
                z.tune_cents,
                (-2400.0, 2400.0),
                5.0,
                |v| format!("{v:.0} ct"),
                |z, v| {
                    z.tune_cents = v;
                },
            ),
        ))
        .child(parts::row(
            tr("Volume"),
            NAME_W,
            f.number(
                "volume",
                z.volume_db,
                (-96.0, 24.0),
                0.2,
                |v| format!("{v:.1} dB"),
                |z, v| {
                    z.volume_db = v;
                },
            ),
        ))
        .child(parts::row(
            tr("Pan"),
            NAME_W,
            f.number("pan", z.pan, (-1.0, 1.0), 0.01, hundredths, |z, v| {
                z.pan = v
            }),
        ))
        .child(parts::row(
            tr("Key Tracking"),
            NAME_W,
            f.check("track", z.pitch_track, |z, on| z.pitch_track = on),
        ))
        .child(parts::row(tr("Group"), NAME_W, group))
}

fn playback(look: &Look, track: usize, i: usize, z: &ZoneDef) -> gpui::Div {
    const MOST: f32 = 2_000_000_000.0;
    let f = Fields { look, track, i };
    let loops = LOOP_MODES
        .iter()
        .map(|&m| tr(loop_name(m)).to_string())
        .collect();
    let at = LOOP_MODES
        .iter()
        .position(|&m| m == z.loop_mode)
        .unwrap_or(0);
    let shell = look.shell.clone();
    let mode = parts::list(&shell, f.id("loop"), loops, at, 130.0, move |session, n| {
        zone(track, i, move |z| {
            if let Some(&mode) = LOOP_MODES.get(n) {
                z.loop_mode = mode;
            }
        })(session);
    });
    let frames = |what, value: u32, set: fn(&mut ZoneDef, u32)| {
        f.number(
            what,
            value as f32,
            (0.0, MOST),
            100.0,
            whole,
            move |z, v| set(z, v as u32),
        )
    };
    let robin = line()
        .child(f.number(
            "rr",
            f32::from(z.seq_position),
            (1.0, f32::from(z.seq_length.max(1))),
            0.1,
            whole,
            |z, v| z.seq_position = v.round() as u8,
        ))
        .child("/")
        .child(f.number(
            "rr-length",
            f32::from(z.seq_length),
            (1.0, 32.0),
            0.1,
            whole,
            |z, v| {
                z.seq_length = v.round() as u8;
            },
        ));
    let mut controller = line().child({
        let (track, i) = (f.track, f.i);
        parts::check(look, f.id("cc"), "", z.cc.is_some(), move |session, on| {
            zone(track, i, move |z| set_controller(z, on))(session);
        })
    });
    if let Some(cc) = &z.cc {
        controller = controller
            .child(f.number(
                "cc-number",
                f32::from(cc.number),
                (0.0, 127.0),
                0.5,
                |v| format!("CC {v:.0}"),
                |z, v| {
                    if let Some(cc) = &mut z.cc {
                        cc.number = v.round() as u8;
                    }
                },
            ))
            .child(f.number(
                "cc-low",
                f32::from(cc.low),
                (0.0, 127.0),
                0.5,
                whole,
                |z, v| {
                    if let Some(cc) = &mut z.cc {
                        cc.low = v.round() as u8;
                    }
                },
            ))
            .child(f.number(
                "cc-high",
                f32::from(cc.high),
                (0.0, 127.0),
                0.5,
                whole,
                |z, v| {
                    if let Some(cc) = &mut z.cc {
                        cc.high = v.round() as u8;
                    }
                },
            ));
    }
    let choke = |what, value: u32, set: fn(&mut ZoneDef, u32)| {
        f.number(what, value as f32, (0.0, MOST), 0.1, whole, move |z, v| {
            set(z, v as u32)
        })
    };
    column()
        .child(parts::row(tr("Loop"), NAME_W, mode))
        .child(parts::row(
            tr("Sample Start"),
            NAME_W,
            frames("start", z.start, |z, v| z.start = v),
        ))
        .child(parts::row(
            tr("Sample End"),
            NAME_W,
            frames("end", z.end, |z, v| z.end = v),
        ))
        .child(parts::row(
            tr("Loop Start"),
            NAME_W,
            frames("loop-start", z.loop_start, |z, v| z.loop_start = v),
        ))
        .child(parts::row(
            tr("Loop End"),
            NAME_W,
            frames("loop-end", z.loop_end, |z, v| z.loop_end = v),
        ))
        .child(parts::row(
            tr("Reverse"),
            NAME_W,
            f.check("reverse", z.reverse, |z, on| z.reverse = on),
        ))
        .child(parts::row(tr("Round Robin"), NAME_W, robin))
        .child(parts::row(tr("Controller"), NAME_W, controller))
        .child(parts::row(
            tr("Choke Group"),
            NAME_W,
            choke("choke", z.choke, |z, v| z.choke = v),
        ))
        .child(parts::row(
            tr("Choked By"),
            NAME_W,
            choke("off-by", z.off_by, |z, v| z.off_by = v),
        ))
}

/// A stage of a zone's envelope: its name, value, most, and where it is written.
type Stage = (&'static str, f32, f32, fn(&mut ZoneDef, f32));

fn envelope(look: &Look, track: usize, i: usize, z: &ZoneDef) -> gpui::Div {
    let f = Fields { look, track, i };
    let rows: [Stage; 5] = [
        ("Attack", z.attack, 10.0, |z, v| z.attack = v),
        ("Hold", z.hold, 10.0, |z, v| z.hold = v),
        ("Decay", z.decay, 30.0, |z, v| z.decay = v),
        ("Sustain", z.sustain, 1.0, |z, v| z.sustain = v),
        ("Release", z.release, 30.0, |z, v| z.release = v),
    ];
    column().children(rows.map(|(label, value, most, set)| {
        let control = f.number(label, value, (0.0, most), 0.01, hundredths, set);
        parts::row(tr(label), 70.0, control)
    }))
}
