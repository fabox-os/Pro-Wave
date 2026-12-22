//! The Onyx Drum Vault (Window > Onyx Drum Vault; the Drum Shelf in the code): a folder of drum samples, sorted by what each one is
//! (kick, snare, hats, toms...), and a button that puts the kit on the sixteen pads of the
//! Drum Machine of the selected track.
//!
//! The folder is read on a background thread (`shelf_kit.rs`). The window shows how many samples
//! of each kind there are (a click on a kind lists only those), every sample with its kind, and
//! the sixteen pads as the kit would fill them, before anything is changed.

use crate::drum_kit::DrumsUse;
use crate::i18n::{tr, trf};
use crate::model::{Project, TrackKind};
use crate::shelf_kit::{counts, pads, read_folder, Listing};
use crate::shelf_sort::SoundKind;
use crate::UiState;
use egui::{Color32, RichText, ScrollArea};
use prowave_engine::drum_machine::{key_of, PadKind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// A folder being read.
struct Reading {
    rx: Receiver<Listing>,
    stop: Arc<AtomicBool>,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The window's state.
#[derive(Default)]
pub struct Shelf {
    pub open: bool,
    folder: Option<PathBuf>,
    listing: Listing,
    reading: Option<Reading>,
    /// List only samples of this kind.
    filter: Option<SoundKind>,
    /// A folder panel to open on the next frame.
    pick: bool,
    /// What the last load did.
    note: Option<String>,
    /// The length of each sample listed, once read (`None`: it could not be).
    lengths: std::collections::HashMap<PathBuf, Option<f64>>,
}

impl Shelf {
    /// Starts reading `folder`.
    pub fn read(&mut self, folder: PathBuf) {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (root, flag) = (folder.clone(), stop.clone());
        let spawned = std::thread::Builder::new()
            .name("prowave-shelf".into())
            .spawn(move || {
                let _ = tx.send(read_folder(&root, &flag));
            });
        if spawned.is_ok() {
            self.folder = Some(folder);
            self.listing = Listing::default();
            self.filter = None;
            self.note = None;
            self.lengths.clear();
            self.reading = Some(Reading { rx, stop });
        }
    }
}

/// For pictures (`PROWAVE_SHOT_SCENE=shelf`): a folder of made-up, silent samples named as a
/// kit's are, opened in the window.
pub fn demo(shelf: &mut Shelf) {
    let root = crate::host::temp_dir().join("Shelf Demo Kit");
    for f in [
        "Kicks/Kick 01.wav",
        "Kicks/Kick 02.wav",
        "Kicks/808 Sub Bass C.wav",
        "Snares/Snare 01.wav",
        "Snares/Snare 02.wav",
        "Claps/Clap 01.wav",
        "Hats/Closed Hat 01.wav",
        "Hats/Open Hat 01.wav",
        "Toms/Tom Low.wav",
        "Toms/Tom Mid.wav",
        "Toms/Tom High.wav",
        "Cymbals/Crash 01.wav",
        "Cymbals/Ride 01.wav",
        "Percussion/Shaker 01.wav",
        "Percussion/Cowbell.wav",
        "FX/Riser 01.wav",
        "Loops/Drum Loop 120bpm.wav",
    ] {
        let path = root.join(f);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let data = 4000u32 * 2;
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        for x in [1u16, 1] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v.extend_from_slice(&44_100u32.to_le_bytes());
        v.extend_from_slice(&88_200u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        v.extend(std::iter::repeat_n(0u8, data as usize));
        let _ = std::fs::write(path, v);
    }
    shelf.open = true;
    shelf.read(root);
}

/// Puts the kit on the Drum Machine of `ti` (the track is given one if it has none): each pad
/// that has a sample takes it, and a sample that cannot be read leaves its pad as it was.
/// Returns how many pads took a sample and how many could not.
pub fn load_kit(p: &mut Project, ti: usize, listing: &Listing) -> (usize, usize) {
    let Some(track) = p.tracks.get_mut(ti) else {
        return (0, 0);
    };
    let kit = track.drums.get_or_insert_with(DrumsUse::new);
    let (mut put, mut failed) = (0, 0);
    for (pad, sample) in pads(&listing.samples).iter().enumerate() {
        let Some(sample) = sample.map(|i| &listing.samples[i]) else {
            continue;
        };
        if crate::drum_kit::check_sample(&sample.path).is_err() {
            failed += 1;
            continue;
        }
        kit.pads[pad].settings = PadKind::Sample.settings();
        kit.pads[pad].sample = Some(sample.path.clone());
        put += 1;
    }
    if put > 0 {
        track.sampler = None;
        track.epiano = None;
        track.soundfont = None;
        track.synth = None;
        track.acoustic = None;
        p.song_rev += 1;
    }
    (put, failed)
}

/// The track a kit goes on: the selected one if it plays MIDI notes.
fn target(p: &Project) -> Option<usize> {
    let t = p.tracks.get(p.selected_track)?;
    matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer).then_some(p.selected_track)
}

const INK: Color32 = Color32::from_rgb(0x08, 0x0c, 0x13);
const PANEL: Color32 = Color32::from_rgb(0x0c, 0x12, 0x1b);
const CHIP: Color32 = Color32::from_rgb(0x10, 0x18, 0x23);
const LINE: Color32 = Color32::from_rgb(0x24, 0x33, 0x44);
const CYAN: Color32 = Color32::from_rgb(0x2c, 0xc4, 0xe0);
const CYAN_DIM: Color32 = Color32::from_rgb(0x1f, 0x7f, 0x95);
const WHITE: Color32 = Color32::from_rgb(0xf2, 0xf6, 0xfa);
const SOFT: Color32 = Color32::from_rgb(0xb4, 0xc0, 0xcd);
const FAINT: Color32 = Color32::from_rgb(0x5d, 0x6a, 0x78);

/// A rounded button: filled cyan while it is on, a dark pill with an edge otherwise.
fn pill(ui: &mut egui::Ui, text: &str, on: bool, size: f32) -> egui::Response {
    let font = egui::FontId::proportional(size);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), WHITE);
    let (rect, response) =
        ui.allocate_exact_size(galley.size() + egui::vec2(26.0, 14.0), egui::Sense::click());
    let fill = if on {
        CYAN
    } else if response.hovered() {
        Color32::from_rgb(0x17, 0x22, 0x30)
    } else {
        CHIP
    };
    let g = ui.painter();
    g.rect_filled(rect, 12.0, fill);
    g.rect_stroke(
        rect,
        12.0,
        egui::Stroke::new(1.0, if on { CYAN } else { LINE }),
        egui::StrokeKind::Inside,
    );
    g.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        WHITE,
    );
    response
}

/// A small picture for a kind of sample, drawn in `c`.
fn kind_icon(g: &egui::Painter, centre: egui::Pos2, kind: SoundKind) {
    use egui::{pos2, vec2, Shape, Stroke};
    let s = Stroke::new(1.6, CYAN);
    match kind {
        SoundKind::Kick
        | SoundKind::Snare
        | SoundKind::Rim
        | SoundKind::TomLow
        | SoundKind::TomMid
        | SoundKind::TomHigh => {
            g.circle_stroke(centre, 9.0, s);
            g.circle_stroke(centre, 5.0, s);
            g.circle_filled(centre, 1.8, CYAN);
        }
        SoundKind::Bass808 => {
            g.rect_stroke(
                egui::Rect::from_center_size(centre, vec2(19.0, 19.0)),
                3.0,
                s,
                egui::StrokeKind::Middle,
            );
            g.circle_stroke(centre, 5.5, s);
            g.circle_filled(centre, 1.8, CYAN);
        }
        SoundKind::Clap | SoundKind::Perc | SoundKind::Shaker | SoundKind::Loop => {
            for (i, h) in [4.0f32, 9.0, 14.0, 8.0, 12.0, 5.0].into_iter().enumerate() {
                let x = centre.x - 10.0 + i as f32 * 4.0;
                g.line_segment(
                    [pos2(x, centre.y - h / 2.0), pos2(x, centre.y + h / 2.0)],
                    Stroke::new(1.8, CYAN),
                );
            }
        }
        SoundKind::Crash => {
            g.add(Shape::line(
                (0..=16)
                    .map(|k| {
                        let a = std::f32::consts::PI * (1.0 + k as f32 / 16.0);
                        pos2(centre.x + 10.0 * a.cos(), centre.y + 2.0 + 8.0 * a.sin())
                    })
                    .collect(),
                s,
            ));
            g.line_segment(
                [
                    pos2(centre.x, centre.y - 6.0),
                    pos2(centre.x, centre.y + 9.0),
                ],
                s,
            );
        }
        SoundKind::Ride | SoundKind::Fx | SoundKind::Other | SoundKind::SoundFont => {
            let r = 9.0;
            let star = vec![
                pos2(centre.x, centre.y - r),
                pos2(centre.x + 2.5, centre.y - 2.5),
                pos2(centre.x + r, centre.y),
                pos2(centre.x + 2.5, centre.y + 2.5),
                pos2(centre.x, centre.y + r),
                pos2(centre.x - 2.5, centre.y + 2.5),
                pos2(centre.x - r, centre.y),
                pos2(centre.x - 2.5, centre.y - 2.5),
            ];
            g.add(Shape::closed_line(star, s));
        }
        SoundKind::ClosedHat | SoundKind::OpenHat => {
            let open = kind == SoundKind::OpenHat;
            g.add(Shape::line(
                (0..=12)
                    .map(|k| {
                        let a = std::f32::consts::PI * (1.0 + k as f32 / 12.0);
                        let h = if open { 9.0 } else { 5.0 };
                        pos2(centre.x + 8.0 * a.cos(), centre.y + 4.0 + h * a.sin())
                    })
                    .collect(),
                s,
            ));
            g.line_segment(
                [
                    pos2(centre.x - 11.0, centre.y + 4.0),
                    pos2(centre.x + 11.0, centre.y + 4.0),
                ],
                s,
            );
        }
    }
}

/// The hexagon of the title bar.
fn logo(g: &egui::Painter, centre: egui::Pos2, r: f32) {
    use egui::{pos2, Shape, Stroke};
    let hex = |k: f32| -> Vec<egui::Pos2> {
        (0..6)
            .map(|i| {
                let a = (i as f32 * 60.0 - 90.0).to_radians();
                pos2(centre.x + r * k * a.cos(), centre.y + r * k * a.sin())
            })
            .collect()
    };
    for (w, a) in [(7.0, 20), (4.0, 50)] {
        g.add(Shape::closed_line(
            hex(1.0),
            Stroke::new(w, Color32::from_rgba_unmultiplied(0x2c, 0xc4, 0xe0, a)),
        ));
    }
    g.add(Shape::closed_line(hex(1.0), Stroke::new(2.0, CYAN)));
    g.add(Shape::closed_line(hex(0.55), Stroke::new(1.4, CYAN_DIM)));
}

/// "1:05" for 65 seconds.
fn clock(seconds: f64) -> String {
    let n = seconds.round().max(0.0) as u64;
    format!("{}:{:02}", n / 60, n % 60)
}

/// Window > Onyx Drum Vault.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.shelf.open {
        return;
    }
    if let Some(r) = &s.shelf.reading {
        match r.rx.try_recv() {
            Ok(listing) => {
                s.shelf.listing = listing;
                s.shelf.reading = None;
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100))
            }
            Err(TryRecvError::Disconnected) => s.shelf.reading = None,
        }
    }
    let mut open = true;
    let mut load = false;
    let frame = egui::Frame::NONE
        .fill(PANEL)
        .stroke(egui::Stroke::new(1.2, CYAN_DIM))
        .corner_radius(egui::CornerRadius::same(14));
    egui::Window::new("onyx_drum_vault")
        .id(egui::Id::unique("onyx_drum_vault"))
        .title_bar(false)
        .frame(frame)
        .default_size([832.0, 656.0])
        .min_width(560.0)
        .show(ctx, |ui| {
            // The title bar.
            let (bar, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::hover());
            let g = ui.painter().clone();
            g.rect_filled(
                bar,
                egui::CornerRadius {
                    nw: 14,
                    ne: 14,
                    sw: 0,
                    se: 0,
                },
                INK,
            );
            g.line_segment(
                [bar.left_bottom(), bar.right_bottom()],
                egui::Stroke::new(1.0, LINE),
            );
            let title = tr("Onyx Drum Vault").to_uppercase();
            let font = egui::FontId::proportional(21.0);
            let width: f32 = title.chars().count() as f32 * 15.5;
            let x0 = bar.center().x - width / 2.0 + 18.0;
            logo(&g, egui::pos2(x0 - 30.0, bar.center().y), 13.0);
            for (k, c) in title.chars().enumerate() {
                g.text(
                    egui::pos2(x0 + k as f32 * 15.5 + 7.0, bar.center().y),
                    egui::Align2::CENTER_CENTER,
                    c,
                    font.clone(),
                    Color32::from_rgb(0xe8, 0xee, 0xf5),
                );
            }
            let close = egui::Rect::from_center_size(
                egui::pos2(bar.right() - 26.0, bar.center().y),
                egui::vec2(26.0, 26.0),
            );
            let cr = ui.interact(
                close,
                ui.make_persistent_id("shelf_close"),
                egui::Sense::click(),
            );
            let tint = if cr.hovered() { WHITE } else { SOFT };
            let c = close.center();
            for (a, b) in [((-7.0, -7.0), (7.0, 7.0)), ((-7.0, 7.0), (7.0, -7.0))] {
                g.line_segment(
                    [c + egui::vec2(a.0, a.1), c + egui::vec2(b.0, b.1)],
                    egui::Stroke::new(2.2, tint),
                );
            }
            if cr.clicked() {
                open = false;
            }
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    let shelf = &mut s.shelf;
                    ui.horizontal(|ui| {
                        if pill(ui, tr("Open Folder…"), false, 15.0).clicked() {
                            shelf.pick = true;
                        }
                        match &shelf.folder {
                            Some(f) => {
                                pill(ui, &f.to_string_lossy(), false, 14.0);
                            }
                            None => {
                                ui.label(
                                    RichText::new(tr("Choose a folder of drum samples."))
                                        .color(FAINT),
                                );
                            }
                        }
                    });
                    if shelf.reading.is_some() {
                        ui.label(RichText::new(tr("Reading the folder…")).color(SOFT));
                        return;
                    }
                    let Some(root) = shelf.folder.clone() else {
                        return;
                    };
                    let total = shelf.listing.samples.len();
                    ui.horizontal(|ui| {
                        // "17 SAMPLES": the number large, the word small.
                        let text = trf("{} samples", &[&total]);
                        let (number, word) = text
                            .split_once(' ')
                            .map_or((text.as_str(), ""), |(a, b)| (a, b));
                        ui.label(RichText::new(number).color(CYAN).size(22.0));
                        ui.label(RichText::new(word.to_uppercase()).color(CYAN).size(14.0));
                        ui.label(RichText::new("●").color(CYAN).size(8.0));
                    });
                    ui.horizontal_wrapped(|ui| {
                        if pill(ui, tr("All"), shelf.filter.is_none(), 15.0).clicked() {
                            shelf.filter = None;
                        }
                        for (kind, n) in counts(&shelf.listing.samples) {
                            let on = shelf.filter == Some(kind);
                            if pill(ui, &format!("{} {n}", kind.tag()), on, 15.0).clicked() {
                                shelf.filter = if on { None } else { Some(kind) };
                            }
                        }
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!("▦  {}", tr("Pads").to_uppercase()))
                            .color(CYAN)
                            .size(15.0)
                            .strong(),
                    );
                    let fill = pads(&shelf.listing.samples);
                    let cell_w = (ui.available_width() - 3.0 * 8.0) / 4.0;
                    egui::Grid::new("shelf_pads")
                        .num_columns(4)
                        .spacing([8.0, 8.0])
                        .min_col_width(cell_w)
                        .show(ui, |ui| {
                            for (pad, sample) in fill.iter().enumerate() {
                                let key = crate::drum_machine_ui::key_name(key_of(pad));
                                let name = match sample.map(|i| &shelf.listing.samples[i]) {
                                    Some(sm) => sm
                                        .path
                                        .file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_default(),
                                    None => "—".to_string(),
                                };
                                let kind = crate::shelf_sort::PAD_KINDS[pad].tag();
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(cell_w, 34.0),
                                    egui::Sense::hover(),
                                );
                                let g = ui.painter();
                                g.rect_filled(rect, 8.0, CHIP);
                                g.rect_stroke(
                                    rect,
                                    8.0,
                                    egui::Stroke::new(1.0, LINE),
                                    egui::StrokeKind::Inside,
                                );
                                g.text(
                                    egui::pos2(rect.left() + 10.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    format!("{key} {kind}: {}", crop(&name, 16)),
                                    egui::FontId::monospace(13.0),
                                    if sample.is_some() { WHITE } else { FAINT },
                                );
                                if pad % 4 == 3 {
                                    ui.end_row();
                                }
                            }
                        });
                    let can = target(p).is_some() && fill.iter().any(Option::is_some);
                    ui.add_space(4.0);
                    ui.vertical_centered(|ui| {
                        let (rect, response) =
                            ui.allocate_exact_size(egui::vec2(300.0, 40.0), egui::Sense::click());
                        let g = ui.painter();
                        let (left, right) = if can {
                            (
                                Color32::from_rgb(0x2c, 0xc4, 0xd8),
                                Color32::from_rgb(0x3b, 0x6c, 0xdb),
                            )
                        } else {
                            (
                                Color32::from_rgb(0x24, 0x30, 0x3c),
                                Color32::from_rgb(0x24, 0x30, 0x3c),
                            )
                        };
                        let mut mesh = egui::Mesh::default();
                        mesh.colored_vertex(rect.left_top(), left);
                        mesh.colored_vertex(rect.right_top(), right);
                        mesh.colored_vertex(rect.right_bottom(), right);
                        mesh.colored_vertex(rect.left_bottom(), left);
                        mesh.add_triangle(0, 1, 2);
                        mesh.add_triangle(0, 2, 3);
                        // The pill is the mesh cut by rounded corners drawn over it.
                        g.add(egui::Shape::mesh(mesh));
                        g.rect_stroke(
                            rect.expand(6.0),
                            26.0,
                            egui::Stroke::new(6.0, PANEL),
                            egui::StrokeKind::Inside,
                        );
                        g.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("✦  {}", tr("Load Kit onto Drum Machine")),
                            egui::FontId::proportional(16.0),
                            if can { WHITE } else { FAINT },
                        );
                        if can && response.clicked() {
                            load = true;
                        }
                        if target(p).is_none() {
                            ui.label(
                                RichText::new(tr("Select an instrument track first.")).color(FAINT),
                            );
                        }
                    });
                    if let Some(n) = &shelf.note {
                        ui.label(RichText::new(n).color(SOFT));
                    }
                    if shelf.listing.cut {
                        ui.label(
                            RichText::new(trf(
                                "Only the first {} samples are listed.",
                                &[&crate::shelf_kit::MAX_SAMPLES],
                            ))
                            .color(FAINT),
                        );
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("▤  {}", tr("Sample Library").to_uppercase()))
                            .color(WHITE)
                            .size(17.0)
                            .strong(),
                    );
                    let shown: Vec<usize> = (0..total)
                        .filter(|i| {
                            shelf
                                .filter
                                .is_none_or(|k| shelf.listing.samples[*i].kind == k)
                        })
                        .collect();
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show_rows(ui, 38.0, shown.len(), |ui, range| {
                            for &i in &shown[range] {
                                let sm = shelf.listing.samples[i].clone();
                                let seconds =
                                    *shelf.lengths.entry(sm.path.clone()).or_insert_with(|| {
                                        prowave_engine::AudioFile::open(&sm.path)
                                            .ok()
                                            .map(|f| f.duration_secs())
                                    });
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 34.0),
                                    egui::Sense::hover(),
                                );
                                let g = ui.painter();
                                g.rect_filled(rect, 7.0, CHIP);
                                g.rect_stroke(
                                    rect,
                                    7.0,
                                    egui::Stroke::new(1.0, LINE),
                                    egui::StrokeKind::Inside,
                                );
                                kind_icon(
                                    g,
                                    egui::pos2(rect.left() + 24.0, rect.center().y),
                                    sm.kind,
                                );
                                let tag = g.text(
                                    egui::pos2(rect.left() + 46.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    sm.kind.tag(),
                                    egui::FontId::proportional(15.0),
                                    SOFT,
                                );
                                let dot = g.text(
                                    egui::pos2(tag.right() + 9.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    "•",
                                    egui::FontId::proportional(15.0),
                                    CYAN,
                                );
                                g.text(
                                    egui::pos2(dot.right() + 9.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    sm.shown(&root),
                                    egui::FontId::proportional(15.0),
                                    WHITE,
                                );
                                if let Some(t) = seconds {
                                    g.text(
                                        egui::pos2(rect.right() - 14.0, rect.center().y),
                                        egui::Align2::RIGHT_CENTER,
                                        clock(t),
                                        egui::FontId::proportional(13.0),
                                        FAINT,
                                    );
                                }
                            }
                        });
                });
        });
    if s.shelf.pick {
        s.shelf.pick = false;
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            s.shelf.read(folder);
        }
    }
    if load {
        if let Some(ti) = target(p) {
            let (put, failed) = load_kit(p, ti, &s.shelf.listing);
            let mut text = trf(
                "Put {} samples on the pads of {}",
                &[&put, &p.tracks[ti].name],
            );
            if failed > 0 {
                text = format!("{text}. {}", trf("{} could not be read", &[&failed]));
            }
            s.shelf.note = Some(text);
            s.show_drum_machine = Some(ti);
        }
    }
    if !open {
        s.shelf.open = false;
    }
}

/// `text` cut to `n` characters, with "…" where it was cut.
fn crop(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(n - 1).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;

    /// A mono 16-bit WAV of `frames` frames of silence.
    fn wav(path: &std::path::Path, frames: usize) {
        let data = frames as u32 * 2;
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&44_100u32.to_le_bytes());
        v.extend_from_slice(&88_200u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        v.extend(std::iter::repeat_n(0u8, data as usize));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, v).unwrap();
    }

    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tracks.push(Track::new("Beats", TrackKind::Instrument));
        p
    }

    #[test]
    fn a_kit_folder_is_read_and_put_on_the_pads_of_the_selected_track() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Kit");
        for f in [
            "Kick 1.wav",
            "Snare 1.wav",
            "Clap 1.wav",
            "Closed Hat.wav",
            "Open Hat.wav",
            "Loop 120bpm.wav",
        ] {
            wav(&root.join(f), 2000);
        }
        let mut shelf = Shelf::default();
        shelf.read(root);
        let begun = std::time::Instant::now();
        let mut s = UiState::new();
        s.shelf = shelf;
        s.shelf.open = true;
        let ctx = egui::Context::default();
        let mut p = project();
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        while s.shelf.reading.is_some() {
            assert!(begun.elapsed().as_secs() < 20, "the folder was not read");
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = ctx;
        assert_eq!(s.shelf.listing.samples.len(), 6);
        let listing = s.shelf.listing.clone();
        let (put, failed) = load_kit(&mut p, 0, &listing);
        assert_eq!((put, failed), (5, 0), "the loop is not put on a pad");
        let kit = p.tracks[0]
            .drums
            .as_ref()
            .expect("the track has a drum machine now");
        let name = |pad: usize| {
            kit.pads[pad]
                .sample
                .as_ref()
                .and_then(|f| f.file_name())
                .map(|n| n.to_string_lossy().into_owned())
        };
        assert_eq!(name(0).as_deref(), Some("Kick 1.wav"));
        assert_eq!(name(2).as_deref(), Some("Snare 1.wav"));
        assert_eq!(name(3).as_deref(), Some("Clap 1.wav"));
        assert_eq!(name(6).as_deref(), Some("Closed Hat.wav"));
        assert_eq!(name(10).as_deref(), Some("Open Hat.wav"));
        assert_eq!(kit.pads[0].settings.kind, PadKind::Sample);
        // A pad without a sample keeps its synthesized drum.
        assert_ne!(kit.pads[1].settings.kind, PadKind::Sample);
    }

    #[test]
    fn an_unreadable_sample_leaves_its_pad_alone_and_is_counted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Kit");
        wav(&root.join("Kick.wav"), 2000);
        std::fs::write(root.join("Snare.wav"), b"this is not audio").unwrap();
        let listing = crate::shelf_kit::read_folder(&root, &AtomicBool::new(false));
        let mut p = project();
        let (put, failed) = load_kit(&mut p, 0, &listing);
        assert_eq!((put, failed), (1, 1));
        let kit = p.tracks[0].drums.as_ref().unwrap();
        assert_ne!(
            kit.pads[2].settings.kind,
            PadKind::Sample,
            "the snare pad is as it was"
        );
    }

    #[test]
    fn the_window_draws_with_no_folder_and_with_a_kit() {
        let mut p = project();
        let mut s = UiState::new();
        s.shelf.open = true;
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        // A track that cannot play notes is not offered the kit.
        let mut p2 = Project::empty();
        p2.tracks.clear();
        p2.tracks.push(Track::new("Voice", TrackKind::Audio));
        assert_eq!(target(&p2), None);
        assert_eq!(target(&p), Some(0));
        assert_eq!(crop("a_very_long_sample_name.wav", 10), "a_very_lo…");
    }
}
