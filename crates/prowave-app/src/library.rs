//! Library (Logic Pro: Library pane): "Library / All Sounds" header, the selected patch's
//! icon and name, Search Sounds, the category column with the patch column next to it,
//! and the Revert / Delete / Save… footer.
//!
//! Choosing a patch loads it on the selected track: the track takes the patch name, its
//! instrument slot and Audio FX chain change, and the icon follows the category. Revert
//! restores the previous instrument as well as its patch and FX. These sounds are Pro Wave's
//! own synthesized or physical-model instruments, not downloaded or sampled sound libraries.
use crate::i18n::tr;
use crate::model::{Project, TrackKind};
use crate::track_icons::{draw_icon, track_icon};
use crate::widgets::{stroke, BTN_BG, TEXT, TEXT_DIM};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Shape, Stroke, Ui};

const PANEL_BG: Color32 = Color32::from_rgb(0x38, 0x38, 0x38);
const ROW_H: f32 = 19.0;
const SEL_BG: Color32 = Color32::from_rgb(0x5a, 0x5a, 0x5a);

pub struct Category {
    pub name: &'static str,
    pub fx: &'static [&'static str],
    pub patches: &'static [&'static str],
}

const EQ_COMP: &[&str] = &["Channel EQ", "Compressor"];
const EQ_COMP_VERB: &[&str] = &["Channel EQ", "Compressor", "Space D"];
const KEYS_FX: &[&str] = &["Channel EQ", "Tremolo", "Tape Delay"];
const SYNTH_FX: &[&str] = &["Channel EQ", "Chorus", "Tape Delay", "Space D"];

pub static CATEGORIES: &[Category] = &[
    Category {
        name: "User Patches",
        fx: &[],
        patches: &[],
    },
    Category {
        name: "Bass",
        fx: EQ_COMP,
        patches: &[
            "Deep Finger Bass",
            "Fretless Glide",
            "Picked Rock Bass",
            "Round Upright",
            "Slap Funk Bass",
            "Sub Synth Bass",
            "Vintage Muted Bass",
        ],
    },
    Category {
        name: "Drum Kit",
        fx: EQ_COMP_VERB,
        patches: &[
            "Brushed Jazz Kit",
            "Dry Studio Kit",
            "Garage Room Kit",
            "Live Arena Kit",
            "Tight Funk Kit",
            "Warm Vintage Kit",
        ],
    },
    Category {
        name: "Electronic Drum Kit",
        fx: EQ_COMP,
        patches: &[
            "Boom Bap Machine",
            "Classic 808 Kit",
            "Classic 909 Kit",
            "Electro Pulse Kit",
            "Lo-Fi Beat Box",
            "Trap Night Kit",
        ],
    },
    Category {
        name: "Guitar",
        fx: &["Channel EQ", "Compressor", "Space D"],
        patches: &[
            "Bright Steel String",
            "Clean Strat Chords",
            "Nylon Concert",
            "Twelve String Shimmer",
            "Warm Jazz Hollow",
        ],
    },
    Category {
        name: "Guitar Amp",
        fx: &["Amp Designer", "Channel EQ", "Space D"],
        patches: &[
            "British Crunch",
            "Clean Combo",
            "Plexi Lead",
            "Studio Clean",
            "Surf Combo",
            "Tweed Drive",
        ],
    },
    Category {
        name: "Keyboards",
        fx: KEYS_FX,
        patches: &[
            "Bright Tine Piano",
            "Classic Tine Piano",
            "Dark Tine Ballad",
            "Glassy Reed Piano",
            "Phased Tines",
            "Stage Suitcase",
            "Velvet Reed Piano",
            "Wide Tine Stereo",
        ],
    },
    Category {
        name: "Mallet",
        fx: &["Channel EQ", "Space D"],
        patches: &[
            "Concert Marimba",
            "Soft Vibraphone",
            "Toy Glockenspiel",
            "Warm Xylophone",
        ],
    },
    Category {
        name: "Orchestral",
        fx: &["Channel EQ", "Space D"],
        patches: &[
            "Chamber Ensemble",
            "Film Score Tutti",
            "Pizzicato Section",
            "Soft Woodwinds",
        ],
    },
    Category {
        name: "Percussion",
        fx: EQ_COMP,
        patches: &[
            "Conga Set",
            "Frame Drum",
            "Shaker Loop Kit",
            "Tambourine Kit",
        ],
    },
    Category {
        name: "Piano",
        fx: &["Channel EQ", "Compressor", "Space D"],
        patches: &[
            "Bright Concert Grand",
            "Felt Upright",
            "Intimate Studio Grand",
            "Mellow Grand",
            "Pop Rock Grand",
        ],
    },
    Category {
        name: "Quick Sampler",
        fx: EQ_COMP,
        patches: &["Chopped Vocal", "One Shot Hit", "Sliced Breakbeat"],
    },
    Category {
        name: "Studio Horns",
        fx: &["Channel EQ", "Space D"],
        patches: &[
            "Brass Section",
            "Soft Flugelhorn",
            "Tenor Sax Solo",
            "Trombone Section",
        ],
    },
    Category {
        name: "Studio Strings",
        fx: &["Channel EQ", "Space D"],
        patches: &[
            "Cello Section",
            "Full Strings Legato",
            "Strings Spiccato",
            "Violin Section",
        ],
    },
    Category {
        name: "Synthesizer",
        fx: SYNTH_FX,
        patches: &[
            "Airy Glass Pad",
            "Analog Drift Pad",
            "Bright Saw Lead",
            "Classic Analog Pad",
            "Detuned Supersaw",
            "Evolving Motion Pad",
            "Fat Mono Bass",
            "Hollow Pulse Lead",
            "Lush Poly Strings",
            "Night Drive Arp",
            "Soft Brass Synth",
            "Warm Juno-style Pad",
        ],
    },
    Category {
        name: "Vintage B3 Organ",
        fx: &["Channel EQ", "Overdrive"],
        patches: &[
            "Classic Rock Organ",
            "Gospel Drawbars",
            "Jazz Combo Organ",
            "Soft Ballad Organ",
        ],
    },
    Category {
        name: "Vintage Clav",
        fx: &["Channel EQ", "Phaser"],
        patches: &["Funky Clav", "Muted Clav", "Wah Clav"],
    },
    Category {
        name: "Vintage Electric Piano",
        fx: KEYS_FX,
        patches: &[
            "Classic Tine Piano",
            "Mellow Reed Piano",
            "Suitcase Tremolo",
        ],
    },
    Category {
        name: "Vintage Mellotron",
        fx: &["Channel EQ", "Space D"],
        patches: &["Tape Choir", "Tape Flutes", "Tape Strings"],
    },
    Category {
        name: "World",
        fx: &["Channel EQ", "Space D"],
        patches: &["Kalimba", "Koto", "Sitar", "Steel Drums"],
    },
    Category {
        name: "Arpeggiator",
        fx: SYNTH_FX,
        patches: &["Bouncing Arp", "Gated Pluck Arp", "Rising Sequence"],
    },
    Category {
        name: "Cinematic",
        fx: SYNTH_FX,
        patches: &["Dark Atmosphere", "Epic Riser", "Tension Drone"],
    },
    Category {
        name: "Legacy",
        fx: EQ_COMP,
        patches: &["Analog Brass", "Classic Pluck", "Retro Lead"],
    },
];

/// What the track had before patches were auditioned on it (for Revert).
#[derive(Clone)]
struct Saved {
    track: usize,
    name: String,
    inserts: Vec<crate::model::Insert>,
    category: Option<&'static str>,
    instrument: Option<&'static str>,
    soundfont: Option<crate::model::SoundFontUse>,
    sampler: Option<crate::model::SamplerUse>,
    vst3_instrument: Option<crate::model::Vst3InstrumentUse>,
    epiano: Option<crate::model::EPianoUse>,
    organ: Option<prowave_project::OrganDoc>,
    synth: Option<prowave_project::SynthDoc>,
    drums: Option<crate::drum_kit::DrumsUse>,
    midi_fx: Vec<crate::midi_fx::FxSlot>,
}

#[derive(Default)]
pub struct LibraryView {
    pub category: Option<usize>,
    pub search: String,
    /// (category, patch) last loaded.
    pub loaded: Option<(usize, usize)>,
    saved: Option<Saved>,
    scroll_left: f32,
    scroll_right: f32,
}

fn id(key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique(("library", key))
}

/// The shipped library contains no bundled sampler audio. Keep old category/name IDs valid
/// for saved projects, but don't present an empty User Patches folder or invented audio presets.
/// Hide the one intentionally duplicated piano preset under its second heading.
fn visible_patch(cat: usize, patch: usize) -> bool {
    CATEGORIES
        .get(cat)
        .and_then(|c| c.patches.get(patch).map(|name| (c.name, *name)))
        .is_some_and(|(category, name)| {
            category != "Quick Sampler"
                && !(category == "Vintage Electric Piano" && name == "Classic Tine Piano")
        })
}
fn visible_categories() -> Vec<usize> {
    CATEGORIES
        .iter()
        .enumerate()
        .filter(|(ci, c)| (0..c.patches.len()).any(|pi| visible_patch(*ci, pi)))
        .map(|(ci, _)| ci)
        .collect()
}

fn piano_params(name: &str) -> crate::model::EPianoUse {
    use prowave_engine::epiano::dial::*;
    let (tone, bark, decay, tremolo, rate) = match name {
        "Bright Tine Piano" => (0.87, 0.57, 0.82, 0.0, 5.5),
        "Classic Tine Piano" => (0.60, 0.50, 1.00, 0.0, 5.5),
        "Dark Tine Ballad" => (0.29, 0.27, 1.48, 0.0, 5.5),
        "Glassy Reed Piano" => (0.9, 0.78, 1.1, 0.05, 5.5),
        "Phased Tines" => (0.67, 0.48, 1.25, 0.0, 5.0),
        "Stage Suitcase" => (0.58, 0.58, 1.1, 0.35, 5.5),
        "Velvet Reed Piano" => (0.35, 0.23, 1.3, 0.0, 5.0),
        "Wide Tine Stereo" => (0.75, 0.40, 1.2, 0.64, 4.7),
        "Mellow Reed Piano" => (0.42, 0.35, 1.6, 0.12, 4.0),
        "Suitcase Tremolo" => (0.68, 0.60, 0.95, 0.8, 5.8),
        _ => (0.6, 0.5, 1.0, 0.0, 5.5),
    };
    let mut e = crate::model::EPianoUse::default();
    e.params[TONE] = tone;
    e.params[BARK] = bark;
    e.params[DECAY] = decay;
    e.params[TREMOLO_DEPTH] = tremolo;
    e.params[TREMOLO_RATE] = rate;
    e
}

/// Distinguish patches on the same drum synthesizer with actual channel-strip settings.
/// This avoids six identical labels for a single acoustic/electronic kit.
fn patch_inserts(c: &Category, name: &str) -> Vec<crate::model::Insert> {
    use prowave_engine::FxKind;
    let mut fx = crate::model::inserts_from_names(c.fx);
    let kit = match name {
        "Brushed Jazz Kit" => Some((-2., -3., 3., -18., 2., -22.)),
        "Dry Studio Kit" => Some((0., 1., 0., -15., 2.5, -96.)),
        "Garage Room Kit" => Some((2., 1., -2., -22., 3., -12.)),
        "Live Arena Kit" => Some((3., -1., 2., -20., 3.5, -8.)),
        "Tight Funk Kit" => Some((1., 2., 3., -25., 4., -30.)),
        "Warm Vintage Kit" => Some((4., 0., -4., -24., 2., -19.)),
        "Boom Bap Machine" => Some((4., -2., -3., -24., 4., -96.)),
        "Classic 808 Kit" => Some((6., -1., -2., -20., 2.5, -96.)),
        "Classic 909 Kit" => Some((3., 3., 1., -22., 3.5, -96.)),
        "Electro Pulse Kit" => Some((1., -1., 5., -16., 3., -96.)),
        "Lo-Fi Beat Box" => Some((2., -4., -6., -29., 5., -96.)),
        "Trap Night Kit" => Some((8., -3., 3., -26., 4., -96.)),
        _ => None,
    };
    if let Some((low, mid, high, threshold, ratio, wet)) = kit {
        for ins in &mut fx {
            match ins.kind {
                FxKind::ChannelEq => {
                    ins.params[0] = low;
                    ins.params[1] = mid;
                    ins.params[4] = high;
                }
                FxKind::Compressor => {
                    ins.params[0] = threshold;
                    ins.params[1] = ratio;
                }
                FxKind::Reverb => {
                    ins.params[prowave_engine::sd::WET] = wet;
                }
                _ => {}
            }
        }
    }
    if c.name == "Keyboards" || c.name == "Vintage Electric Piano" {
        // Use the physical-model piano's own tremolo; don't accidentally double it with
        // the newly implemented global audio insert.
        if let Some(t) = fx.iter_mut().find(|i| i.kind == FxKind::Tremolo) {
            t.params[1] = 0.;
        }
        if name == "Phased Tines" {
            fx.push(crate::model::Insert::new(FxKind::Phaser));
        }
    }
    fx
}

/// The same filtered catalog used by the Library browser and the local MCP bridge.
pub(crate) fn available_patch_names() -> Vec<&'static str> {
    CATEGORIES
        .iter()
        .enumerate()
        .flat_map(|(ci, c)| {
            c.patches
                .iter()
                .enumerate()
                .filter(move |(pi, _)| visible_patch(ci, *pi))
                .map(|(_, name)| *name)
        })
        .collect()
}

/// Apply a listed patch through the actual Library path, including real source selection.
pub(crate) fn apply_available_patch(p: &mut Project, name: &str) -> bool {
    let Some((ci, pi)) = CATEGORIES.iter().enumerate().find_map(|(ci, c)| {
        c.patches
            .iter()
            .enumerate()
            .find(|(pi, n)| visible_patch(ci, *pi) && **n == name)
            .map(|(pi, _)| (ci, pi))
    }) else {
        return false;
    };
    let mut view = LibraryView::default();
    load_patch(p, &mut view, ci, pi);
    view.loaded.is_some()
}

fn load_patch(p: &mut Project, v: &mut LibraryView, cat: usize, patch: usize) {
    if !visible_patch(cat, patch) {
        return;
    }
    let Some(c) = CATEGORIES.get(cat) else { return };
    let Some(name) = c.patches.get(patch) else {
        return;
    };
    let ti = p.selected_track;
    let Some(t) = p.tracks.get_mut(ti) else {
        return;
    };
    // Folder/VCA strips cannot sound; External MIDI depends on an external instrument.
    if matches!(
        t.kind,
        TrackKind::Folder | TrackKind::Vca | TrackKind::ExternalMidi
    ) {
        return;
    }
    if v.saved.as_ref().is_none_or(|s| s.track != ti) {
        v.saved = Some(Saved {
            track: ti,
            name: t.name.clone(),
            inserts: t.inserts.clone(),
            category: t.category,
            instrument: t.instrument,
            soundfont: t.soundfont.clone(),
            sampler: t.sampler.clone(),
            vst3_instrument: t.vst3_instrument.clone(),
            epiano: t.epiano,
            organ: t.organ,
            synth: t.synth,
            drums: t.drums.clone(),
            midi_fx: t.midi_fx.clone(),
        });
    }
    t.name = (*name).to_string();
    t.category = Some(c.name);
    t.inserts = patch_inserts(c, name);
    if matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer) {
        // The engine gives these sample/physical sources precedence over the synth patch.
        // A Library instrument must replace them, not just rename the still-playing source.
        t.soundfont = None;
        t.sampler = None;
        t.vst3_instrument = None;
        t.drums = None;
        t.epiano = None;
        t.organ = None;
        t.synth = None;
        t.instrument = Some(match c.name {
            "Drum Kit" | "Electronic Drum Kit" => "Pro Wave Drum Kit",
            "Vintage B3 Organ" => "Pro Wave Organ",
            "Keyboards" | "Vintage Electric Piano" => "Electric Piano",
            _ => "Pro Wave Synth",
        });
        if c.name == "Vintage B3 Organ" {
            t.organ = Some(crate::patches::organ_settings(name));
        }
        if c.name == "Keyboards" || c.name == "Vintage Electric Piano" {
            t.epiano = Some(piano_params(name));
        }
        if let Some(saved) = &v.saved {
            t.midi_fx = saved.midi_fx.clone();
        }
        if (c.name == "Arpeggiator" || *name == "Night Drive Arp")
            && t.midi_fx.len() < crate::midi_fx::MAX_FX
            && !t
                .midi_fx
                .iter()
                .any(|slot| matches!(slot.fx, crate::midi_fx::MidiFx::Arpeggiator { .. }))
        {
            use crate::{
                midi_fx::{ArpPattern, FxSlot, MidiFx},
                pattern::StepRate,
            };
            let (rate, pattern, octaves, gate) = match *name {
                "Gated Pluck Arp" => (StepRate::Sixteenth, ArpPattern::UpDown, 1, 45),
                "Rising Sequence" => (StepRate::Eighth, ArpPattern::Up, 2, 75),
                _ => (StepRate::Sixteenth, ArpPattern::Up, 1, 80),
            };
            t.midi_fx.push(FxSlot {
                fx: MidiFx::Arpeggiator {
                    rate,
                    pattern,
                    octaves,
                    gate,
                },
                on: true,
            });
        }
    }
    p.song_rev = p.song_rev.wrapping_add(1);
    v.loaded = Some((cat, patch));
}

fn revert(p: &mut Project, v: &mut LibraryView) {
    if let Some(s) = v.saved.take() {
        if let Some(t) = p.tracks.get_mut(s.track) {
            t.name = s.name;
            t.inserts = s.inserts;
            t.category = s.category;
            t.instrument = s.instrument;
            t.soundfont = s.soundfont;
            t.sampler = s.sampler;
            t.vst3_instrument = s.vst3_instrument;
            t.epiano = s.epiano;
            t.organ = s.organ;
            t.synth = s.synth;
            t.drums = s.drums;
            t.midi_fx = s.midi_fx;
            p.song_rev = p.song_rev.wrapping_add(1);
        }
        v.loaded = None;
    }
}

/// A list row; returns the click response.
fn list_row(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    key: (u8, usize, usize),
    text: &str,
    selected: bool,
    chevron: bool,
) -> egui::Response {
    let resp = ui.interact(r, id(key), Sense::click());
    if selected {
        g.rect_filled(r, 3.0, SEL_BG);
    } else if resp.hovered() {
        g.rect_filled(r, 3.0, Color32::from_white_alpha(10));
    }
    let font = FontId::proportional(12.5);
    let max_w = r.width() - if chevron { 22.0 } else { 10.0 };
    let shown = crate::mixer::elide(g, text, &font, max_w);
    g.text(
        pos2(r.left() + 6.0, r.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        TEXT,
    );
    if chevron {
        let c = pos2(r.right() - 9.0, r.center().y);
        g.add(Shape::line(
            vec![
                c + vec2(-2.0, -4.0),
                c + vec2(2.0, 0.0),
                c + vec2(-2.0, 4.0),
            ],
            stroke(TEXT_DIM),
        ));
    }
    resp
}

/// Scrollable column of rows; returns the clicked index.
#[allow(clippy::too_many_arguments)]
fn column(
    ui: &Ui,
    g: &Painter,
    rect: Rect,
    which: u8,
    scroll: &mut f32,
    items: &[String],
    selected: Option<usize>,
    chevrons: bool,
) -> Option<usize> {
    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| rect.contains(pt))
    {
        *scroll -= ui.input(|i| i.smooth_scroll_delta.y);
    }
    let content = items.len() as f32 * ROW_H;
    *scroll = scroll.clamp(0.0, (content - rect.height()).max(0.0));
    let gc = g.with_clip_rect(rect.intersect(g.clip_rect()));
    let mut clicked = None;
    for (i, text) in items.iter().enumerate() {
        let y = rect.top() + i as f32 * ROW_H - *scroll;
        if y + ROW_H < rect.top() || y > rect.bottom() {
            continue;
        }
        let r = Rect::from_min_size(pos2(rect.left() + 4.0, y), vec2(rect.width() - 8.0, ROW_H))
            .intersect(rect);
        if list_row(
            ui,
            &gc,
            r,
            (which, i, items.len()),
            text,
            selected == Some(i),
            chevrons,
        )
        .clicked()
        {
            clicked = Some(i);
        }
    }
    clicked
}

fn footer_button(ui: &Ui, g: &Painter, r: Rect, key: &str, label: &str, enabled: bool) -> bool {
    let resp = enabled.then(|| ui.interact(r, id(("footer", key)), Sense::click()));
    let hovered = resp.as_ref().is_some_and(|r| r.hovered());
    g.rect_filled(
        r,
        4.0,
        if hovered {
            Color32::from_gray(0x62)
        } else {
            BTN_BG
        },
    );
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        if enabled {
            TEXT
        } else {
            Color32::from_gray(0x78)
        },
    );
    resp.is_some_and(|r| r.clicked())
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let panel = ui.available_rect_before_wrap();
    ui.allocate_rect(panel, Sense::hover());
    let g = ui.painter_at(panel);
    g.rect_filled(panel, 0.0, PANEL_BG);
    g.line_segment(
        [panel.right_top(), panel.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x22)),
    );
    let v = &mut s.library;
    // Once the user changes strips, the previous audition is committed; never revert a
    // different track through the current Library panel.
    if v.saved
        .as_ref()
        .is_some_and(|saved| saved.track != p.selected_track)
    {
        v.saved = None;
        v.loaded = None;
    }
    if v.category
        .is_some_and(|ci| !visible_categories().contains(&ci))
    {
        v.category = None;
    }
    let left = panel.left();
    let w = panel.width();

    // Header: "Library  All Sounds ⇕"
    let hy = panel.top() + 14.0;
    let lib = g.text(
        pos2(panel.center().x - 6.0, hy),
        Align2::RIGHT_CENTER,
        tr("Library"),
        FontId::proportional(13.0),
        TEXT,
    );
    let all = g.text(
        pos2(panel.center().x + 2.0, hy),
        Align2::LEFT_CENTER,
        if p.tracks
            .get(p.selected_track)
            .is_some_and(|t| !matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer))
        {
            tr("Audio FX")
        } else {
            tr("All Sounds")
        },
        FontId::proportional(12.5),
        TEXT_DIM,
    );
    let c = pos2(all.right() + 8.0, hy);
    g.add(Shape::line(
        vec![
            c + vec2(-2.5, -1.5),
            c + vec2(0.0, -4.0),
            c + vec2(2.5, -1.5),
        ],
        stroke(TEXT_DIM),
    ));
    g.add(Shape::line(
        vec![c + vec2(-2.5, 1.5), c + vec2(0.0, 4.0), c + vec2(2.5, 1.5)],
        stroke(TEXT_DIM),
    ));
    let _ = lib;

    // Big icon of the selected track's sound, and its name.
    let icon = Rect::from_center_size(pos2(panel.center().x, panel.top() + 82.0), vec2(84.0, 84.0));
    if let Some(t) = p.tracks.get(p.selected_track) {
        draw_icon(&g, icon, track_icon(t));
        let font = FontId::proportional(12.5);
        let name = crate::mixer::elide(&g, &t.name, &font, w - 20.0);
        g.text(
            pos2(panel.center().x, icon.bottom() + 16.0),
            Align2::CENTER_CENTER,
            name,
            font,
            TEXT,
        );
    }

    // Search field.
    let search_r =
        Rect::from_min_size(pos2(left + 8.0, icon.bottom() + 32.0), vec2(w - 16.0, 22.0));
    g.rect_filled(search_r, 5.0, Color32::from_gray(0x2a));
    let mc = pos2(search_r.left() + 12.0, search_r.center().y);
    g.circle_stroke(mc + vec2(-1.0, -1.0), 4.0, stroke(TEXT_DIM));
    g.line_segment([mc + vec2(2.0, 2.0), mc + vec2(5.0, 5.0)], stroke(TEXT_DIM));
    let edit_r = Rect::from_min_max(
        pos2(search_r.left() + 22.0, search_r.top() + 2.0),
        pos2(search_r.right() - 6.0, search_r.bottom() - 2.0),
    );
    ui.put(
        edit_r,
        egui::TextEdit::singleline(&mut v.search)
            .hint_text(tr("Search Sounds"))
            .frame(egui::Frame::NONE)
            .text_color(TEXT)
            .font(FontId::proportional(12.5)),
    );

    // Columns.
    let footer_h = 34.0;
    let cols = Rect::from_min_max(
        pos2(left, search_r.bottom() + 8.0),
        pos2(panel.right(), panel.bottom() - footer_h),
    );
    let query = v.search.trim().to_lowercase();
    let can_load = p.tracks.get(p.selected_track).is_some_and(|t| {
        !matches!(
            t.kind,
            TrackKind::Folder | TrackKind::Vca | TrackKind::ExternalMidi
        )
    });
    if !can_load {
        g.text(
            pos2(cols.center().x, cols.top() + 20.0),
            Align2::CENTER_CENTER,
            tr("No results"),
            FontId::proportional(12.0),
            TEXT_DIM,
        );
    } else if !query.is_empty() {
        // Search results: one column of "Patch" rows across every category.
        let query = &query;
        let hits: Vec<(usize, usize)> = CATEGORIES
            .iter()
            .enumerate()
            .flat_map(|(ci, c)| {
                c.patches
                    .iter()
                    .enumerate()
                    .filter(move |(pi, n)| {
                        visible_patch(ci, *pi) && n.to_lowercase().contains(query.as_str())
                    })
                    .map(move |(pi, _)| (ci, pi))
            })
            .collect();
        let items: Vec<String> = hits
            .iter()
            .map(|(ci, pi)| CATEGORIES[*ci].patches[*pi].to_string())
            .collect();
        let sel = v.loaded.and_then(|l| hits.iter().position(|h| *h == l));
        if let Some(i) = column(ui, &g, cols, 2, &mut v.scroll_right, &items, sel, false) {
            let (ci, pi) = hits[i];
            load_patch(p, v, ci, pi);
        }
        if hits.is_empty() {
            g.text(
                pos2(cols.center().x, cols.top() + 20.0),
                Align2::CENTER_CENTER,
                tr("No results"),
                FontId::proportional(12.0),
                TEXT_DIM,
            );
        }
    } else {
        let split = if v.category.is_some() {
            left + w * 0.5
        } else {
            panel.right()
        };
        let left_col = Rect::from_min_max(cols.min, pos2(split, cols.bottom()));
        let categories = visible_categories();
        let cat_items: Vec<String> = categories
            .iter()
            .map(|&ci| tr(CATEGORIES[ci].name).to_string())
            .collect();
        let selected = v
            .category
            .and_then(|ci| categories.iter().position(|&i| i == ci));
        if let Some(i) = column(
            ui,
            &g,
            left_col,
            0,
            &mut v.scroll_left,
            &cat_items,
            selected,
            true,
        ) {
            let ci = categories[i];
            v.category = if v.category == Some(ci) {
                None
            } else {
                Some(ci)
            };
            v.scroll_right = 0.0;
        }
        if let Some(ci) = v.category.filter(|ci| categories.contains(ci)) {
            let right_col = Rect::from_min_max(pos2(split, cols.top()), cols.max);
            g.line_segment(
                [pos2(split, cols.top()), pos2(split, cols.bottom())],
                Stroke::new(1.0, Color32::from_gray(0x2c)),
            );
            let patches: Vec<_> = (0..CATEGORIES[ci].patches.len())
                .filter(|&pi| visible_patch(ci, pi))
                .collect();
            let items: Vec<String> = patches
                .iter()
                .map(|&pi| CATEGORIES[ci].patches[pi].to_string())
                .collect();
            let sel = v
                .loaded
                .filter(|(c, _)| *c == ci)
                .and_then(|(_, pi)| patches.iter().position(|&i| i == pi));
            if let Some(i) = column(
                ui,
                &g,
                right_col,
                1,
                &mut v.scroll_right,
                &items,
                sel,
                false,
            ) {
                load_patch(p, v, ci, patches[i]);
            }
        }
    }

    // Footer: Revert / Delete / Save…
    let fy = panel.bottom() - footer_h + 6.0;
    g.line_segment(
        [pos2(left, fy - 6.0), pos2(panel.right(), fy - 6.0)],
        Stroke::new(1.0, Color32::from_gray(0x2a)),
    );
    let bw = (w - 32.0) / 3.0;
    let can_revert = v.saved.is_some();
    if footer_button(
        ui,
        &g,
        Rect::from_min_size(pos2(left + 8.0, fy), vec2(bw, 22.0)),
        "revert",
        tr("Revert"),
        can_revert,
    ) {
        revert(p, v);
    }
    footer_button(
        ui,
        &g,
        Rect::from_min_size(pos2(left + 16.0 + bw, fy), vec2(bw, 22.0)),
        "delete",
        tr("Delete"),
        false,
    );
    footer_button(
        ui,
        &g,
        Rect::from_min_size(pos2(left + 24.0 + 2.0 * bw, fy), vec2(bw, 22.0)),
        "save",
        tr("Save…"),
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn category(name: &str) -> usize {
        CATEGORIES
            .iter()
            .position(|c| c.name == name)
            .unwrap_or(usize::MAX)
    }

    #[test]
    fn loading_a_patch_updates_the_selected_track_and_revert_restores_it() {
        let mut p = Project::demo();
        p.selected_track = 0;
        let before = (p.tracks[0].name.clone(), p.tracks[0].inserts.clone());
        let mut v = LibraryView::default();
        let synth = category("Synthesizer");
        load_patch(&mut p, &mut v, synth, 0);
        let t = &p.tracks[0];
        assert_eq!(t.name, CATEGORIES[synth].patches[0]);
        assert_eq!(t.instrument, Some("Pro Wave Synth"));
        assert_eq!(
            t.inserts,
            crate::model::inserts_from_names(CATEGORIES[synth].fx)
        );
        assert_eq!(t.category, Some("Synthesizer"));
        // A second audition keeps the original state for Revert.
        load_patch(&mut p, &mut v, category("Bass"), 1);
        revert(&mut p, &mut v);
        let t = &p.tracks[0];
        assert_eq!((t.name.clone(), t.inserts.clone()), before);
        assert_eq!(t.category, None);
        assert!(v.loaded.is_none());
    }

    #[test]
    fn the_guitar_amp_patches_put_the_amp_on_the_track() {
        let mut p = Project::demo();
        p.selected_track = 0;
        let mut v = LibraryView::default();
        load_patch(&mut p, &mut v, category("Guitar Amp"), 0);
        assert_eq!(p.tracks[0].category, Some("Guitar Amp"));
        assert!(p.tracks[0]
            .inserts
            .iter()
            .any(|i| i.kind == prowave_engine::FxKind::Amp));
    }

    #[test]
    fn aux_tracks_take_the_channel_strip_but_not_an_instrument_and_folders_nothing() {
        let mut p = Project::demo();
        let aux = p.add_track(TrackKind::Aux);
        let mut v = LibraryView::default();
        load_patch(&mut p, &mut v, category("Guitar"), 0);
        assert_eq!(p.tracks[aux].instrument, None);
        assert_eq!(p.tracks[aux].category, Some("Guitar"));

        let folder = p.add_track(TrackKind::Folder);
        let name = p.tracks[folder].name.clone();
        load_patch(&mut p, &mut v, category("Bass"), 0);
        assert_eq!(p.tracks[folder].name, name);
        assert_eq!(p.tracks[folder].category, None);
    }

    #[test]
    fn audio_tracks_keep_their_input_instead_of_an_instrument() {
        let mut p = Project::demo();
        let audio = p
            .tracks
            .iter()
            .position(|t| t.kind == TrackKind::Audio)
            .unwrap_or(0);
        p.selected_track = audio;
        let mut v = LibraryView::default();
        load_patch(&mut p, &mut v, category("Guitar"), 0);
        assert_eq!(p.tracks[audio].instrument, None);
        assert_eq!(p.tracks[audio].category, Some("Guitar"));
    }

    #[test]
    fn catalog_has_no_unavailable_or_duplicate_names() {
        let names = available_patch_names();
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(names.len(), unique.len());
        assert_eq!(
            names.iter().filter(|n| **n == "Classic Tine Piano").count(),
            1
        );
        let mut p = Project::empty();
        assert!(!apply_available_patch(&mut p, "Chopped Vocal"));
        assert!(!apply_available_patch(&mut p, "One Shot Hit"));
        assert!(apply_available_patch(&mut p, "Classic Tine Piano"));
        assert!(p.tracks[0].epiano.is_some());
        eprintln!(
            "{} playable patches in {} categories",
            names.len(),
            visible_categories().len()
        );
    }

    #[test]
    fn switching_patches_replaces_sample_sources_and_revert_restores_them() {
        let mut p = Project::empty();
        let t = &mut p.tracks[0];
        t.soundfont = Some(crate::model::SoundFontUse {
            path: "/missing/test.sf2".into(),
            bank: 0,
            program: 8,
        });
        t.sampler = Some(crate::model::SamplerUse::new(
            crate::sampler_load::SamplerSource::Sfz("/missing/test.sfz".into()),
        ));
        t.epiano = Some(crate::model::EPianoUse::default());
        t.vst3_instrument = Some(crate::model::Vst3InstrumentUse {
            format: "vst3".into(),
            path: "/missing/test.vst3".into(),
            class_id: "00112233445566778899aabbccddeeff".into(),
            name: "Test instrument".into(),
            state_hex: String::new(),
            parameters: Vec::new(),
            parameter_info: Vec::new(),
        });
        t.instrument = Some("Electric Piano");
        let before = t.clone();
        let mut v = LibraryView::default();
        let rev = p.song_rev;
        load_patch(&mut p, &mut v, category("Bass"), 0);
        let t = &p.tracks[0];
        assert!(
            t.soundfont.is_none() && t.sampler.is_none() && t.epiano.is_none() && t.drums.is_none()
        );
        assert!(t.vst3_instrument.is_none());
        assert_ne!(p.song_rev, rev);
        load_patch(&mut p, &mut v, category("Vintage Electric Piano"), 1);
        assert!(p.tracks[0].epiano.is_some());
        revert(&mut p, &mut v);
        let t = &p.tracks[0];
        assert_eq!(t.instrument, before.instrument);
        assert_eq!(t.soundfont, before.soundfont);
        assert_eq!(t.sampler, before.sampler);
        assert_eq!(t.vst3_instrument, before.vst3_instrument);
        assert_eq!(t.epiano, before.epiano);
        assert_eq!(t.midi_fx, before.midi_fx);
    }

    #[test]
    fn custom_synth_survives_library_audition_and_revert() {
        let mut p = Project::empty();
        let ci = category("Synthesizer");
        load_patch(&mut p, &mut LibraryView::default(), ci, 0);
        let mut custom = crate::patches::synth_doc(crate::patches::synth_patch(&p.tracks[0]));
        custom.cutoff = 2345.;
        custom.detune_b = 31.;
        p.tracks[0].synth = Some(custom);
        let mut view = LibraryView::default();
        load_patch(&mut p, &mut view, category("Bass"), 0);
        assert!(p.tracks[0].synth.is_none());
        revert(&mut p, &mut view);
        assert_eq!(p.tracks[0].synth, Some(custom));
        assert_eq!(crate::patches::synth_patch(&p.tracks[0]).cutoff, 2345.);
    }

    #[test]
    fn custom_organ_registration_survives_library_audition_and_revert() {
        let mut p = Project::empty();
        let ci = category("Vintage B3 Organ");
        load_patch(&mut p, &mut LibraryView::default(), ci, 0);
        let mut customized = p.tracks[0].organ.expect("native organ");
        customized.drawbars = [1, 2, 3, 4, 5, 6, 7, 8, 2];
        customized.leslie = 2;
        p.tracks[0].organ = Some(customized);
        let mut view = LibraryView::default();
        load_patch(&mut p, &mut view, category("Bass"), 0);
        assert!(p.tracks[0].organ.is_none());
        revert(&mut p, &mut view);
        assert_eq!(p.tracks[0].organ, Some(customized));
        assert_eq!(
            crate::patches::synth_patch(&p.tracks[0]).drawbars,
            customized.drawbars
        );
    }

    #[test]
    fn drum_and_organ_presets_are_distinct() {
        for name in ["Drum Kit", "Electronic Drum Kit", "Vintage B3 Organ"] {
            let ci = category(name);
            let mut signatures = Vec::new();
            for pi in 0..CATEGORIES[ci].patches.len() {
                let mut p = Project::empty();
                load_patch(&mut p, &mut LibraryView::default(), ci, pi);
                let t = &p.tracks[0];
                let signature = (crate::patches::synth_patch(t), t.inserts.clone());
                assert!(
                    !signatures.contains(&signature),
                    "duplicate {name}: {}",
                    t.name
                );
                signatures.push(signature);
            }
        }
    }

    #[test]
    fn every_visible_patch_produces_finite_audible_audio() {
        use prowave_engine::SfPlayer;
        use prowave_engine::{Chain, Command, EngineCore, Fx, Shared};
        use std::sync::Arc;
        let mut failures = Vec::new();
        for ci in visible_categories() {
            for pi in 0..CATEGORIES[ci].patches.len() {
                if !visible_patch(ci, pi) {
                    continue;
                }
                let mut p = Project::empty();
                load_patch(&mut p, &mut LibraryView::default(), ci, pi);
                let t = &mut p.tracks[0];
                let synth = crate::patches::synth_patch(t);
                let pitch = if CATEGORIES[ci].name.contains("Drum Kit") {
                    36
                } else {
                    60
                };
                t.regions.push(crate::model::Region {
                    name: "Synthetic test note".into(),
                    start_bar: 1.0,
                    len_bars: 1.0,
                    notes: vec![crate::model::Note {
                        start: 0.0,
                        len: 1.5,
                        pitch,
                        vel: 100,
                    }],
                    controls: vec![],
                    folder: None,
                    audio: None,
                    params: Default::default(),
                    generated: None,
                    aria: None,
                });
                let (mut tx, rx) = rtrb::RingBuffer::<Command>::new(64);
                let (trash_tx, mut trash_rx) = rtrb::RingBuffer::new(64);
                let mut core = EngineCore::new(48_000, rx, trash_tx, Arc::new(Shared::new()));
                let mut state = core.take_state_reader().expect("state reader");
                let t = &p.tracks[0];
                let mut commands = vec![
                    Command::SetSong(Box::new(crate::engine_sync::offline_song(&p))),
                    Command::SetTempoMap(Box::new(p.tempo_map())),
                    Command::SetTrackPatch {
                        track: 0,
                        patch: synth,
                    },
                    Command::SetInserts {
                        track: 0,
                        chain: Box::new(Chain::new(
                            t.inserts
                                .iter()
                                .map(|ins| Fx::new(ins.kind, ins.params, ins.bypass, 48_000.0))
                                .collect(),
                        )),
                    },
                ];
                if let Some(ep) = t.epiano {
                    commands.push(Command::SetTrackSoundFont {
                        track: 0,
                        player: Some(Box::new(SfPlayer::electric_piano(ep.params, 48_000.0))),
                    });
                }
                commands.extend([Command::SetPosition { beat: 0.0 }, Command::Play]);
                for cmd in commands {
                    assert!(tx.push(cmd).is_ok());
                }
                let mut out = [0.0f32; 512];
                let mut peak = 0.0_f32;
                let mut finite = true;
                for _ in 0..220 {
                    core.process(&mut out);
                    finite &= out.iter().all(|s| s.is_finite());
                    peak = out.iter().fold(peak, |a, b| a.max(b.abs()));
                    let (l, r) = state.read().track_peaks(0);
                    finite &= l.is_finite() && r.is_finite();
                    while trash_rx.pop().is_ok() {}
                }
                if !finite || peak <= 1e-4 {
                    failures.push(format!(
                        "{} / {}: peak {peak}, finite={finite}",
                        CATEGORIES[ci].name, t.name
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "inaudible/non-finite patches: {failures:#?}"
        );
    }

    #[test]
    fn every_category_except_user_patches_has_patches() {
        for c in CATEGORIES.iter().skip(1) {
            assert!(!c.patches.is_empty(), "{}", c.name);
        }
    }
}
