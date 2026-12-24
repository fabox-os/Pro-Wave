//! The Track Inspector's instrument row: what it reads, its menu and what picking an entry
//! does. Both interfaces show the menu; the files it asks for are chosen by the interface and
//! handed to [`load`].
use crate::i18n::{tr, trf};
use crate::instrument_slot::{self, Instrument};
use crate::model::{Project, SoundFontUse, Track};
use crate::native_popup::Item;
use crate::sampler_load::SamplerSource;
use crate::ViewState;
use prowave_instruments::Kind;
use std::path::{Path, PathBuf};

/// The audio files the Quick Sampler takes.
pub const AUDIO_TYPES: &[&str] = &["wav", "aif", "aiff", "flac", "ogg", "mp3", "caf", "m4a"];

/// A line of the instrument menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstrumentPick {
    ChooseSoundFont,
    ChooseHydrogenKit,
    ElectricPiano,
    Deepwater,
    EditDeepwater,
    RemoveDeepwater,
    DrumMachine,
    EditDrumMachine,
    RemoveDrumMachine,
    DrumKit,
    RemoveDrumKit,
    Software(Kind),
    OpenWindow,
    OpenSampler,
    OpenQuickSampler,
    LoadSfz,
    LoadExs,
    LoadAudio,
    RemoveSampler,
    RemoveElectricPiano,
    /// A preset of the loaded SoundFont: bank and program.
    Preset(u16, u8),
    RemoveSoundFont,
}

/// The menu, in the parts that are shown differently.
pub struct InstrumentMenu {
    /// The instruments, up to the Sampler.
    pub head: Vec<Item<InstrumentPick>>,
    /// The Sampler's submenu, under its title.
    pub sampler_title: &'static str,
    pub sampler: Vec<Item<InstrumentPick>>,
    /// Why the Sampler's instrument did not load: shown between the two parts of the submenu.
    pub sampler_error: Option<String>,
    pub sampler_remove: Vec<Item<InstrumentPick>>,
    /// What follows the Sampler.
    pub foot: Vec<Item<InstrumentPick>>,
    /// The loaded SoundFont's presets, a list that scrolls.
    pub presets: Vec<Item<InstrumentPick>>,
    /// What follows the presets.
    pub tail: Vec<Item<InstrumentPick>>,
}

/// The instrument menu of track `t`.
pub fn menu(t: &Track) -> InstrumentMenu {
    use InstrumentPick as Pick;
    let line = |text: &str, pick| Item::action(text, pick);
    let mut head = vec![
        line(tr("Choose SoundFont…"), Pick::ChooseSoundFont),
        line(tr("Choose Hydrogen Drum Kit…"), Pick::ChooseHydrogenKit),
        line(tr("Electric Piano"), Pick::ElectricPiano),
        line("Deepwater", Pick::Deepwater),
    ];
    if t.deepwater.is_some() {
        head.push(line(tr("Edit Deepwater…"), Pick::EditDeepwater));
        head.push(line(tr("Remove Deepwater"), Pick::RemoveDeepwater));
    }
    head.push(Item::Separator);
    head.push(line(tr("Drum Machine"), Pick::DrumMachine));
    if t.drums.is_some() {
        head.push(line(tr("Edit Drum Machine…"), Pick::EditDrumMachine));
        head.push(line(tr("Remove Drum Machine"), Pick::RemoveDrumMachine));
    }
    head.push(line(tr("Drum Kit Designer"), Pick::DrumKit));
    if t.acoustic.is_some() {
        head.push(line(tr("Remove Drum Kit"), Pick::RemoveDrumKit));
    }
    head.push(Item::Separator);
    let software = Kind::ALL
        .map(|kind| line(kind.name(), Pick::Software(kind)))
        .into_iter()
        .collect();
    head.push(Item::sub(tr("Software Instrument"), software));
    if instrument_slot::has_window(instrument_slot::current(t)) {
        head.push(line(tr("Open Instrument Window"), Pick::OpenWindow));
    }
    head.push(Item::Separator);

    let sampler = vec![
        line(tr("Open Sampler…"), Pick::OpenSampler),
        line(tr("Open Quick Sampler…"), Pick::OpenQuickSampler),
        Item::Separator,
        line(tr("Load SFZ Instrument…"), Pick::LoadSfz),
        line(tr("Load EXS Instrument…"), Pick::LoadExs),
        line(tr("Load Audio File (Quick Sampler)…"), Pick::LoadAudio),
    ];
    let mut sampler_error = None;
    let mut sampler_remove = Vec::new();
    if let Some(s) = &t.sampler {
        sampler_error =
            crate::sampler_load::error(s.source.path()).map(|e| trf("Cannot load: {}", &[&e]));
        sampler_remove = vec![
            Item::Separator,
            line(tr("Remove Sampler"), Pick::RemoveSampler),
        ];
    }
    let mut foot = Vec::new();
    if t.epiano.is_some() {
        foot.push(Item::Separator);
        foot.push(line(tr("Remove Electric Piano"), Pick::RemoveElectricPiano));
    }
    let (mut presets, mut tail) = (Vec::new(), Vec::new());
    if let (Some(sf), None, None) = (&t.soundfont, t.epiano, &t.sampler) {
        if let Some(bank) = crate::soundfonts::loaded(&sf.path) {
            foot.push(Item::Separator);
            presets = bank
                .presets()
                .iter()
                .map(|preset| {
                    let picked = preset.bank == sf.bank && preset.program == sf.program;
                    let pick = Pick::Preset(preset.bank, preset.program);
                    Item::checked(&preset.name, picked, pick)
                })
                .collect();
        }
        tail = vec![
            Item::Separator,
            line(tr("Remove SoundFont"), Pick::RemoveSoundFont),
        ];
    }
    InstrumentMenu {
        head,
        sampler_title: tr("Sampler"),
        sampler,
        sampler_error,
        sampler_remove,
        foot,
        presets,
        tail,
    }
}

/// A file the menu needs before it can go on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileWanted {
    pub pick: InstrumentPick,
    /// The kind of file, as the dialog names it, and its extensions.
    pub name: &'static str,
    pub extensions: &'static [&'static str],
}

/// What is left to the interface after a pick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Then {
    Nothing,
    /// The window of the track's instrument is wanted.
    Window,
    /// A file is to be chosen, then given to [`load`].
    File(FileWanted),
}

fn wants(pick: InstrumentPick, name: &'static str, extensions: &'static [&'static str]) -> Then {
    Then::File(FileWanted {
        pick,
        name,
        extensions,
    })
}

/// Does what `pick` says on track `ti`.
pub fn apply(p: &mut Project, s: &mut ViewState, ti: usize, pick: InstrumentPick) -> Then {
    use InstrumentPick as Pick;
    if ti >= p.tracks.len() {
        return Then::Nothing;
    }
    let t = &mut p.tracks[ti];
    match pick {
        Pick::ChooseSoundFont => return wants(pick, "SoundFont", &["sf2", "SF2"]),
        Pick::ChooseHydrogenKit => {
            // A kit is a downloaded `.h2drumkit` archive, or the `drumkit.xml` of one that is
            // already unpacked.
            return wants(pick, "Hydrogen drum kit", &["h2drumkit", "xml"]);
        }
        Pick::LoadSfz => return wants(pick, "SFZ", &["sfz", "SFZ"]),
        Pick::LoadExs => return wants(pick, "EXS", &["exs", "EXS"]),
        Pick::LoadAudio => return wants(pick, "Audio", AUDIO_TYPES),
        Pick::ElectricPiano => {
            crate::instruments::clear(t);
            t.epiano = Some(crate::model::EPianoUse::default());
        }
        Pick::Deepwater => {
            crate::instruments::clear(t);
            t.deepwater = Some(crate::model::DeepwaterUse::default());
            s.show_deepwater = Some(ti);
        }
        Pick::EditDeepwater => s.show_deepwater = Some(ti),
        Pick::RemoveDeepwater => {
            t.deepwater = None;
            t.synth = None;
        }
        Pick::DrumMachine => {
            crate::instruments::clear(t);
            t.drums = Some(crate::drum_kit::DrumsUse::new());
            s.show_drum_machine = Some(ti);
        }
        Pick::EditDrumMachine => s.show_drum_machine = Some(ti),
        Pick::RemoveDrumMachine => t.drums = None,
        Pick::DrumKit => crate::instruments::open_kit(p, s, ti),
        Pick::RemoveDrumKit => t.acoustic = None,
        Pick::Software(kind) => {
            instrument_slot::pick(t, Instrument::Plugin(kind));
            return Then::Window;
        }
        Pick::OpenWindow => return Then::Window,
        Pick::OpenSampler => crate::instruments::open_sampler(p, s, ti),
        Pick::OpenQuickSampler => crate::instruments::open_quick(p, s, ti),
        Pick::RemoveSampler => t.sampler = None,
        Pick::RemoveElectricPiano => t.epiano = None,
        Pick::Preset(bank, program) => {
            if let Some(sf) = t.soundfont.as_mut() {
                (sf.bank, sf.program) = (bank, program);
            }
        }
        Pick::RemoveSoundFont => t.soundfont = None,
    }
    Then::Nothing
}

/// The file chosen for `pick` is put on track `ti`.
pub fn load(p: &mut Project, s: &mut ViewState, ti: usize, pick: InstrumentPick, path: PathBuf) {
    use InstrumentPick as Pick;
    if ti >= p.tracks.len() {
        return;
    }
    match pick {
        Pick::ChooseSoundFont => {
            use_soundfont_file(p, ti, path.to_string_lossy().into_owned());
        }
        Pick::ChooseHydrogenKit => match hydrogen_kit_file(&path) {
            Ok(file) => use_soundfont_file(p, ti, file),
            Err(e) => {
                tracing::warn!("{e}");
                s.status = Some(e);
            }
        },
        Pick::LoadSfz => use_sampler(p, ti, SamplerSource::Sfz(path)),
        Pick::LoadExs => use_sampler(p, ti, SamplerSource::Exs(path)),
        Pick::LoadAudio => {
            crate::instruments::open_quick(p, s, ti);
            crate::instruments::load_quick(p, s, ti, &path);
        }
        _ => {}
    }
}

/// Makes the track play the Sampler with `source`, and not a SoundFont or the Electric Piano.
pub fn use_sampler(p: &mut Project, ti: usize, source: SamplerSource) {
    let sampler = crate::instruments::import::new_sampler(source);
    crate::instruments::set_sampler(p, ti, sampler);
}

/// Gives track `ti` the SoundFont or Hydrogen drum kit at `path`, playing its first preset.
pub fn use_soundfont_file(p: &mut Project, ti: usize, path: String) {
    // Read the file again, even if it was loaded before.
    crate::soundfonts::forget(&path);
    let first = match crate::soundfonts::load(&path) {
        Ok(bank) => bank
            .presets()
            .first()
            .map_or((0, 0), |pr| (pr.bank, pr.program)),
        Err(e) => {
            tracing::warn!("{e}");
            (0, 0)
        }
    };
    crate::instruments::clear(&mut p.tracks[ti]);
    p.tracks[ti].soundfont = Some(SoundFontUse {
        path,
        bank: first.0,
        program: first.1,
    });
}

/// The `drumkit.xml` to play for what the user picked: an archive is unpacked first.
pub fn hydrogen_kit_file(path: &Path) -> Result<String, String> {
    let file = if crate::hydrogen_archive::is_archive(path) {
        let into = crate::hydrogen_archive::kits_dir()
            .ok_or_else(|| "there is no folder to unpack the drum kit into".to_string())?;
        crate::hydrogen_archive::unpack(path, &into)?
    } else {
        path.to_path_buf()
    };
    Ok(file.to_string_lossy().into_owned())
}

/// A SoundFont setting in the inspector: the preset and the file name, or the file name and
/// "missing" when the file is gone.
pub fn soundfont_label(sf: &SoundFontUse) -> String {
    let path = Path::new(&sf.path);
    let file = path
        .file_name()
        .map_or_else(|| sf.path.clone(), |n| n.to_string_lossy().into_owned());
    let preset = crate::soundfonts::loaded(&sf.path).and_then(|bank| {
        bank.presets()
            .iter()
            .find(|pr| pr.bank == sf.bank && pr.program == sf.program)
            .map(|pr| pr.name.clone())
    });
    match preset {
        Some(name) => format!("{name} ({file})"),
        None if !path.exists() => format!("{file} · {}", tr("missing")),
        None => file,
    }
}

/// What the instrument row says for a software instrument.
fn software_name(t: &Track) -> String {
    match instrument_slot::current(t) {
        Instrument::Plugin(kind) => kind.name().to_string(),
        Instrument::Hosted(plugin) => crate::hosted_plugins::name(plugin).to_string(),
        Instrument::Pad => tr("Drum Pad").to_string(),
        _ => tr("None").to_string(),
    }
}

/// What the instrument row of `t` reads.
pub fn shown(t: &Track) -> String {
    match (&t.soundfont, t.epiano) {
        _ if t.acoustic.is_some() => tr("Drum Kit Designer").to_string(),
        _ if t.drums.is_some() => tr("Drum Machine").to_string(),
        _ if t.deepwater.is_some() => "Deepwater".to_string(),
        _ if t.sampler.is_some() => {
            let sampler = t.sampler.as_ref();
            let name = sampler.map(|s| s.source.name()).unwrap_or_default();
            let quick = sampler.is_some_and(|s| s.source.kind() == "quick");
            let kind = if quick {
                tr("Quick Sampler")
            } else {
                tr("Sampler")
            };
            format!("{kind} · {name}")
        }
        (_, Some(_)) => tr("Electric Piano").to_string(),
        (None, None) => software_name(t),
        (Some(sf), None) => soundfont_label(sf),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    fn project() -> (Project, ViewState) {
        let mut p = Project::empty();
        p.tracks[0].kind = TrackKind::Instrument;
        (p, ViewState::new())
    }

    fn picks(items: &[Item<InstrumentPick>]) -> Vec<InstrumentPick> {
        let mut out = Vec::new();
        for item in items {
            match item {
                Item::Action { action, .. } => out.push(*action),
                Item::Sub { items, .. } => out.extend(picks(items)),
                Item::Label(_) | Item::Separator => {}
            }
        }
        out
    }

    #[test]
    fn the_menu_follows_what_the_track_plays() {
        let (mut p, mut s) = project();
        let has = |t: &Track, pick| picks(&menu(t).head).contains(&pick);
        assert!(!has(&p.tracks[0], InstrumentPick::RemoveDrumMachine));
        assert_eq!(
            apply(&mut p, &mut s, 0, InstrumentPick::DrumMachine),
            Then::Nothing
        );
        assert!(p.tracks[0].drums.is_some());
        assert_eq!(s.show_drum_machine, Some(0));
        assert!(has(&p.tracks[0], InstrumentPick::RemoveDrumMachine));
        assert_eq!(shown(&p.tracks[0]), "Drum Machine");
        apply(&mut p, &mut s, 0, InstrumentPick::ElectricPiano);
        let foot = picks(&menu(&p.tracks[0]).foot);
        assert_eq!(foot, [InstrumentPick::RemoveElectricPiano]);
        assert_eq!(shown(&p.tracks[0]), "Electric Piano");
        let kind = Kind::ALL[0];
        let then = apply(&mut p, &mut s, 0, InstrumentPick::Software(kind));
        assert_eq!(then, Then::Window);
        assert_eq!(shown(&p.tracks[0]), kind.name());
        assert!(matches!(
            apply(&mut p, &mut s, 0, InstrumentPick::LoadSfz),
            Then::File(FileWanted { name: "SFZ", .. })
        ));
        load(
            &mut p,
            &mut s,
            0,
            InstrumentPick::LoadSfz,
            "/s/kit.sfz".into(),
        );
        assert!(shown(&p.tracks[0]).starts_with("Sampler · kit"));
        assert!(!menu(&p.tracks[0]).sampler_remove.is_empty());
        assert_eq!(
            apply(&mut p, &mut s, 9, InstrumentPick::DrumKit),
            Then::Nothing
        );
    }
}
