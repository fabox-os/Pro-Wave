//! The window of a hosted plug-in, with the host crate's C test effect built here and loaded
//! in this process. Skipped where there is no C compiler.

mod support;
mod windows;

use std::path::PathBuf;
use std::sync::OnceLock;

use gpui::{Entity, TestAppContext, VisualTestContext};
use prowave_document::hosted_plugins::{self as hosted, settings, Format, PluginInfo};
use prowave_document::model::{AutoMode, AutoTarget, Insert};
use prowave_engine::FxKind;
use prowave_gpui::shell::Shell;
use support::*;
use windows::*;

fn fixture() -> Option<&'static PathBuf> {
    static BUILT: OnceLock<Option<PathBuf>> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            if cfg!(windows) {
                return None;
            }
            let source = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../prowave-plugin-host/tests/fixture.c"
            );
            let out = std::env::temp_dir()
                .join(format!("prowave-gpui-fixture-{}.clap", std::process::id()));
            let flags: &[&str] = if cfg!(target_os = "macos") {
                &["-dynamiclib"]
            } else {
                &["-shared", "-fPIC"]
            };
            let built = std::process::Command::new("cc")
                .args(flags)
                .args(["-O2", "-o"])
                .arg(&out)
                .arg(source)
                .arg("-lm")
                .status()
                .ok()?;
            assert!(built.success(), "the C fixture did not build");
            Some(out)
        })
        .as_ref()
}

fn effect() -> Option<PluginInfo> {
    let path = fixture()?;
    prowave_plugin_host::scan_file(Format::Clap, path)
        .expect("the test plug-ins scan")
        .into_iter()
        .find(|i| !i.instrument)
}

/// A window on the test effect, loaded, on the first track.
struct Hosted<'a> {
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
    plugin: u32,
    info: PluginInfo,
    key: u32,
    config: tempfile::TempDir,
    /// The effect as the engine runs it: it takes a parameter as it processes a block.
    playing: prowave_engine::Fx,
}

impl<'a> Hosted<'a> {
    fn open(cx: &'a mut TestAppContext) -> Option<Self> {
        let info = effect()?;
        let plugin = hosted::add(&info, None);
        let playing = hosted::fx(plugin, false, 48_000.0);
        let (shell, cx) = open(cx);
        let config = tempfile::tempdir().expect("a folder");
        let folder = config.path().to_path_buf();
        shell.update(cx, |shell, _| shell.set_plugin_config(folder));
        let insert = Insert {
            hosted: plugin,
            ..Insert::new(FxKind::Plugin)
        };
        change(&shell, cx, |s| s.project.tracks[0].inserts = vec![insert]);
        let key = show(&shell, cx, 0, 0);
        Some(Self {
            shell,
            cx,
            plugin,
            info,
            key,
            config,
            playing,
        })
    }

    fn id(&self, what: &str) -> String {
        format!("fx{}-{what}", self.key)
    }

    fn click(&mut self, what: &str) {
        let name = self.id(what);
        click(self.cx, &name);
    }

    fn param(&self) -> f32 {
        hosted::param(self.plugin, 0)
    }

    /// Sets the gain, as the plug-in's own window would, and lets the plug-in play it.
    fn set_gain(&mut self, norm: f32) {
        hosted::set_param(self.plugin, 0, norm);
        for _ in 0..512 {
            self.playing.process(0.0, 0.0);
        }
    }
}

#[gpui::test]
fn the_window_shows_the_plug_ins_parameters_and_searches_them(cx: &mut TestAppContext) {
    let Some(mut w) = Hosted::open(cx) else {
        return;
    };
    // Without a window of its own on this system it shows the Controls.
    assert!(drawn(w.cx, &w.id("slider0")));
    assert!(drawn(w.cx, &w.id("slider1")));
    let steps = undo_steps(&w.shell, w.cx);
    let before = w.param();
    let slider = bounds(w.cx, &w.id("slider0"));
    w.cx.simulate_click(
        gpui::point(slider.right() - gpui::px(1.0), slider.center().y),
        gpui::Modifiers::none(),
    );
    assert!(w.param() > before);
    assert_eq!(
        undo_steps(&w.shell, w.cx),
        steps,
        "it keeps its own settings"
    );

    w.click("search");
    w.cx.simulate_input("cra");
    w.cx.run_until_parked();
    assert!(!drawn(w.cx, &w.id("slider0")));
    assert!(drawn(w.cx, &w.id("slider1")), "Crash is found");
}

#[gpui::test]
fn a_setting_is_saved_stepped_to_and_deleted_from_the_window(cx: &mut TestAppContext) {
    let Some(mut w) = Hosted::open(cx) else {
        return;
    };
    let folder = settings::folder(w.config.path(), &w.info);
    w.set_gain(0.75);
    w.click("save-as");
    assert!(drawn(w.cx, &w.id("name")));
    w.cx.simulate_input("Warm");
    w.cx.run_until_parked();
    w.click("save");
    assert_eq!(settings::list(&folder), ["Warm"]);

    w.set_gain(0.125);
    assert_eq!(w.param(), 0.125);
    w.click("next");
    assert_eq!(w.param(), 0.75);

    w.click("delete");
    assert!(settings::list(&folder).is_empty());
}

#[gpui::test]
fn the_settings_menu_loads_a_saved_setting_and_resets(cx: &mut TestAppContext) {
    let Some(mut w) = Hosted::open(cx) else {
        return;
    };
    w.set_gain(0.75);
    w.click("save-as");
    w.cx.simulate_input("Loud");
    w.click("save");
    w.click("setting");
    choose(w.cx, &["Reset Parameters"]);
    assert_eq!(w.param(), 0.5, "the gain's default");
    w.click("setting");
    choose(w.cx, &["Loud"]);
    assert_eq!(w.param(), 0.75);
}

#[gpui::test]
fn the_side_chain_and_the_power_button_change_the_insert(cx: &mut TestAppContext) {
    let Some(mut w) = Hosted::open(cx) else {
        return;
    };
    w.click("side");
    choose(w.cx, &["Bus 3"]);
    let insert = |w: &mut Hosted| read(&w.shell, w.cx, |s| s.project.tracks[0].inserts[0]);
    assert_eq!(insert(&mut w).side, 3);
    w.click("power");
    assert!(insert(&mut w).bypass);
}

#[gpui::test]
fn a_played_lane_locks_a_hosted_slider_in_read_mode(cx: &mut TestAppContext) {
    let Some(w) = Hosted::open(cx) else {
        return;
    };
    let gain = AutoTarget::Fx { slot: 0, param: 0 };
    change(&w.shell, w.cx, |s| {
        s.project.tracks[0].auto.mode = AutoMode::Read;
        s.project.tracks[0].auto.set_point(gain, 0.0, 0.25);
    });
    let before = w.param();
    let slider = bounds(w.cx, &w.id("slider0"));
    w.cx.simulate_click(
        gpui::point(slider.right() - gpui::px(1.0), slider.center().y),
        gpui::Modifiers::none(),
    );
    assert_eq!(w.param(), before);
    assert_eq!(
        read(&w.shell, w.cx, |s| s.project.tracks[0]
            .auto
            .lane(gain)
            .len()),
        1
    );
}

/// On the desktop the window is one of its own, which takes its keys itself: the name typed
/// after Save As goes into the name field, not to the key commands.
#[gpui::test]
fn the_name_field_of_a_native_window_takes_the_typing(cx: &mut TestAppContext) {
    let Some(info) = effect() else {
        return;
    };
    let plugin = hosted::add(&info, None);
    let mut playing = hosted::fx(plugin, false, 48_000.0);
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let session = prowave_gpui::scenes::session();
        let shell = Shell::with_menu_bar(session, true, cx).native_panels(cx);
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    let config = tempfile::tempdir().expect("a folder");
    let folder = config.path().to_path_buf();
    shell.update(cx, |shell, _| shell.set_plugin_config(folder));
    let insert = Insert {
        hosted: plugin,
        ..Insert::new(FxKind::Plugin)
    };
    change(&shell, cx, |s| s.project.tracks[0].inserts = vec![insert]);
    let key = show(&shell, cx, 0, 0);
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let handle = panels
        .read_with(cx, |panels, _| panels.window(&format!("plugin-{key}")))
        .expect("a window of its own");
    let mut window = VisualTestContext::from_window(handle, cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    for _ in 0..512 {
        playing.process(0.0, 0.0);
    }
    click(&mut window, &format!("fx{key}-save-as"));
    window.run_until_parked();
    window.simulate_input("Warm");
    window.run_until_parked();
    let automating = read(&shell, &mut window, |s| s.ui.mixer.auto_editor.track);
    assert_eq!(automating, None, "no key command ran");
    click(&mut window, &format!("fx{key}-save"));
    let folder = settings::folder(config.path(), &info);
    assert_eq!(settings::list(&folder), ["Warm"]);
}

#[gpui::test]
fn a_window_shown_another_plug_in_starts_its_search_afresh(cx: &mut TestAppContext) {
    let Some(mut w) = Hosted::open(cx) else {
        return;
    };
    let second = hosted::add(&w.info, None);
    let _playing = hosted::fx(second, false, 48_000.0);
    change(&w.shell, w.cx, |s| {
        s.project.tracks[0].inserts.push(Insert {
            hosted: second,
            ..Insert::new(FxKind::Plugin)
        });
    });
    w.click("search");
    w.cx.simulate_input("cra");
    w.cx.run_until_parked();
    // Linked, the one window shows the other slot.
    assert_eq!(show(&w.shell, w.cx, 0, 1), w.key);
    w.click("search");
    w.cx.simulate_input("g");
    w.cx.run_until_parked();
    let search = read(&w.shell, w.cx, |s| {
        let windows = &s.ui.mixer.plugin_windows;
        windows.windows()[0].search.clone()
    });
    assert_eq!(search, "g");
}
