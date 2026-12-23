//! The named scenes through the headless harness: each renders at each window size, the same
//! picture twice, and the shell's panes are where the layout puts them at every scale.
#![cfg(any(target_os = "linux", target_os = "freebsd"))]

use gpui::AppContext;
use prowave_gpui::scenes::{Root, Scene, SCENES};
use prowave_gpui::shell::{mixer_pane_height, Layout};
use prowave_ui_kit::headless::{Harness, Shot};
use prowave_ui_kit::{Metrics, Theme};

fn shoot(harness: &mut Harness, scene: &Scene, w: u32, h: u32, scale: f32) -> Shot {
    let build = scene.build;
    let build = move |window: &mut gpui::Window, cx: &mut gpui::App| {
        let view = build(window, cx);
        cx.new(|_| Root(view))
    };
    harness
        .shot_after(w, h, scale, build, scene.input(scale))
        .expect(scene.name)
}

fn rgb(color: gpui::Rgba) -> u32 {
    let byte = |v: f32| (v * 255.0).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

#[test]
fn every_scene_is_the_same_picture_twice_at_every_size() {
    let mut harness = Harness::new().expect("harness");
    for scene in SCENES {
        for (w, h) in [(1920, 1080), (1024, 700)] {
            let first = shoot(&mut harness, scene, w, h, 1.0);
            assert_eq!(first.image.dimensions(), (w, h));
            let second = shoot(&mut harness, scene, w, h, 1.0);
            assert_eq!(
                first.png().unwrap(),
                second.png().unwrap(),
                "{} {w}x{h}",
                scene.name
            );
        }
    }
}

/// The control bar ends and the Mixer begins where the layout says, at 100 % and at 200 %.
#[test]
fn the_shell_panes_follow_the_layout_and_the_scale() {
    let (theme, m) = (Theme::LOGIC, Metrics::LOGIC);
    let scene = prowave_gpui::scenes::find("shell-mixer").unwrap();
    let mut harness = Harness::new().expect("harness");
    for scale in [1u32, 2] {
        let (w, h) = (1280, 800);
        let shot = shoot(&mut harness, scene, w * scale, h * scale, scale as f32);
        // The menu bar is drawn in the window where headless pictures are made.
        let layout = Layout::new(w as f32, h as f32 - m.menu_bar_h, &m);
        let menus = m.menu_bar_h as u32 * scale;
        assert_eq!(shot.pixel(2, menus / 2), rgb(theme.menu_bar), "x{scale}");
        let bar = menus + m.control_bar_h as u32 * scale;
        // Left of the first button group, so only the bar's background.
        assert_eq!(
            shot.pixel(2, (menus + bar) / 2),
            rgb(theme.control_bar),
            "x{scale}"
        );
        assert_eq!(
            shot.pixel(2, bar - scale - 1),
            rgb(theme.control_bar),
            "x{scale}"
        );
        assert_eq!(shot.pixel(2, bar - 1), rgb(theme.split), "x{scale}");
        assert_eq!(
            shot.pixel(2, bar + 2 * scale),
            rgb(theme.inspector_head),
            "x{scale}"
        );
        // The Mixer's menu bar, at its right edge.
        let height = h as f32 - m.menu_bar_h;
        let session = prowave_gpui::scenes::session();
        let mixer = mixer_pane_height(&session, height, layout.pane_h, &m);
        let pane = (h - mixer as u32) * scale;
        let x = w * scale - 2;
        assert_eq!(
            shot.pixel(x, pane + 2 * scale),
            rgb(theme.toolbar),
            "x{scale}"
        );
        assert_eq!(shot.pixel(x, pane - 2 * scale), rgb(theme.grid), "x{scale}");
    }
}
