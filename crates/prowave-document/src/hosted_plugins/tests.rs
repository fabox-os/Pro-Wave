use super::*;

fn info(name: &str) -> PluginInfo {
    PluginInfo {
        format: Format::Clap,
        id: format!("org.test.{name}"),
        name: name.to_string(),
        vendor: "Test\tVendor".to_string(),
        path: PathBuf::from("/plug-ins/test.clap"),
        instrument: false,
    }
}

#[test]
fn a_plugin_that_is_not_installed_passes_the_sound_and_keeps_its_state() {
    let mut missing = info("Missing");
    missing.path = PathBuf::from("/nonexistent/missing.clap");
    let plugin = add(&missing, Some(vec![1, 2, 3]));
    assert_eq!(name(plugin), "Missing");
    let mut fx = fx(plugin, false, 48_000.0);
    // Without its plug-in the slot passes the sound, one block late like a loaded one.
    let last = (0..=PLUGIN_BLOCK).map(|_| fx.process(0.5, -0.5)).last();
    assert_eq!(last, Some((0.5, -0.5)));
    assert_eq!(fx.latency_samples(), PLUGIN_BLOCK);
    assert!(error(plugin).is_some());
    assert!(instance(plugin).is_none());
    assert_eq!(
        state(plugin),
        Some(vec![1, 2, 3]),
        "saving keeps what was loaded"
    );
    assert_eq!(latency_samples(plugin), PLUGIN_BLOCK);
}

#[test]
fn an_unknown_number_is_a_plain_plug_in() {
    assert_eq!(name(0), "Plug-in");
    assert_eq!(name(u32::MAX), "Plug-in");
    assert!(info_of_none());
}

fn info_of_none() -> bool {
    super::info(u32::MAX).is_none() && state(0).is_none()
}

fn cached(format: Format, path: &str, stamp: u64, plugins: Vec<PluginInfo>) -> Scanned {
    Scanned {
        format,
        path: PathBuf::from(path),
        stamp,
        plugins,
    }
}

/// A rack as the app has it after a scan: the given slots and the catalog they are built from.
fn rack_with(slots: Vec<Slot>, catalog: Vec<PluginInfo>) -> Rack {
    Rack {
        slots,
        catalog,
        scan: Scan::Done,
        ..Rack::default()
    }
}

fn slot_for(info: PluginInfo, error: Option<&str>) -> Slot {
    Slot {
        info,
        name: "Test",
        instance: None,
        rate: 0.0,
        saved: Some(vec![9]),
        error: error.map(str::to_string),
        checked: None,
    }
}

#[test]
fn the_catalog_lists_the_cache_and_the_audio_units_and_counts_its_changes() {
    let mut rack = Rack {
        scan: Scan::Running(0, 2),
        ..Rack::default()
    };
    rack.files = vec![cached(
        Format::Clap,
        "/plug-ins/a.clap",
        1,
        vec![info("Zed")],
    )];
    rack.rebuild();
    assert_eq!(rack.catalog.len(), 1, "the cache is listed before any scan");
    let generation = rack.generation;
    rack.rebuild();
    assert_eq!(rack.generation, generation, "no change, no new generation");
    rack.audio_units = vec![info("Alpha")];
    rack.rebuild();
    assert_eq!(rack.generation, generation + 1);
    let names: Vec<&str> = rack.catalog.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Zed"], "sorted by name within a vendor");
}

#[test]
fn a_plug_in_is_missing_only_after_the_scan_and_when_it_is_not_installed() {
    let missing = info("Missing");
    let mut rack = rack_with(vec![slot_for(missing.clone(), Some("no file"))], Vec::new());
    assert!(rack.is_missing(&rack.slots[0]));
    rack.scan = Scan::Running(1, 3);
    assert!(
        !rack.is_missing(&rack.slots[0]),
        "not yet: the scan may still find it"
    );
    rack.scan = Scan::Done;
    rack.catalog = vec![missing.clone()];
    assert!(!rack.is_missing(&rack.slots[0]), "listed: installed");
    rack.catalog.clear();
    rack.slots[0].error = None;
    assert!(
        !rack.is_missing(&rack.slots[0]),
        "a plug-in that loads is not missing"
    );
}

#[test]
fn a_plug_in_whose_file_is_still_there_is_not_missing() {
    // The crate's own manifest is a file that is certainly there.
    let mut here = info("Here");
    here.path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let rack = rack_with(vec![slot_for(here, Some("not listed"))], Vec::new());
    assert!(!rack.is_missing(&rack.slots[0]));
}

#[test]
fn a_missing_plug_in_is_found_again_once_and_loaded_with_its_state() {
    let mut rack = rack_with(vec![slot_for(info("Back"), Some("no file"))], Vec::new());
    rack.retry();
    assert_eq!(rack.revision, 0, "still not installed: nothing to rebuild");
    assert!(rack.slots[0].error.is_some());

    // Reinstalled: the catalog lists it and the next look takes it over.
    let mut back = info("Back");
    back.path = PathBuf::from("/plug-ins/reinstalled.clap");
    rack.catalog = vec![back.clone()];
    rack.generation = 1;
    rack.retry();
    assert_eq!(rack.revision, 1, "the engine must rebuild its chains");
    assert!(rack.slots[0].error.is_none());
    assert_eq!(rack.slots[0].info, back, "the installed entry is used");
    assert_eq!(
        rack.slots[0].saved,
        Some(vec![9]),
        "the state from the project is kept for the load"
    );

    // Loading failed again (it is in the catalog but would not start): no retry at the same
    // catalog, so no rebuild loop.
    rack.slots[0].error = Some("would not start".into());
    rack.retry();
    assert_eq!(rack.revision, 1);
    // A new catalog gives it another try.
    rack.generation = 2;
    rack.retry();
    assert_eq!(rack.revision, 2);
}

#[test]
fn a_plug_in_that_is_loaded_is_never_retried() {
    let mut rack = rack_with(vec![slot_for(info("Loaded"), None)], vec![info("Loaded")]);
    rack.retry();
    assert_eq!(rack.revision, 0);
}
