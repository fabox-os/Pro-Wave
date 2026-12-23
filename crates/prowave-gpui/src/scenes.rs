//! The views the screenshot tool can photograph, by name.

mod controls;
mod gallery;
mod notes;

use gpui::{AnyView, App, AppContext, Context, IntoElement, Render, Window};

use crate::shell::{Pane, Shell};

/// A named view.
pub struct Scene {
    pub name: &'static str,
    pub build: fn(&mut App) -> AnyView,
}

pub const SCENES: &[Scene] = &[
    Scene {
        name: "shell-mixer",
        build: |cx| cx.new(|cx| Shell::new(Pane::Mixer, cx)).into(),
    },
    Scene {
        name: "shell-editor",
        build: |cx| cx.new(|cx| Shell::new(Pane::Editor, cx)).into(),
    },
    Scene {
        name: "gallery",
        build: |cx| cx.new(|_| gallery::Gallery).into(),
    },
    Scene {
        name: "controls",
        build: |cx| cx.new(|_| controls::Controls).into(),
    },
    Scene {
        name: "notes-10k",
        build: |cx| cx.new(|_| notes::Notes).into(),
    },
];

/// The scene called `name`.
pub fn find(name: &str) -> Option<&'static Scene> {
    SCENES.iter().find(|s| s.name == name)
}

/// A window root around any scene's view.
pub struct Root(pub AnyView);

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}
