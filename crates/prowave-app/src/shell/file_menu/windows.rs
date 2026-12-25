//! The floating windows of these menus: About Pro Wave, Project Alternatives, the report of a
//! Logic Pro import, and that of [`super::update`].

use gpui::{
    div, App, ClickEvent, Context, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_studio::about::HOME;
use prowave_studio::alternatives_ui::{self, Ask};
use prowave_studio::ViewState;
use prowave_ui_kit::{dp, Button};

use super::super::choices::say;
use super::super::{Look, Shell};
use super::update;
use super::widgets::{button, heading, weak};

/// Which of these windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileWindow {
    About,
    Alternatives,
    LogicImport,
    Update,
}

impl FileWindow {
    /// What the panel is known by.
    pub(in crate::shell) fn id(self) -> &'static str {
        match self {
            FileWindow::About => "about",
            FileWindow::Alternatives => "project-alternatives",
            FileWindow::LogicImport => "logic-import",
            FileWindow::Update => "update",
        }
    }

    /// The window's title while the view state asks for it.
    pub(in crate::shell) fn wanted(self, s: &ViewState) -> Option<String> {
        let (open, title) = match self {
            FileWindow::About => (s.show_about, "About Pro Wave"),
            FileWindow::Alternatives => {
                (s.file_menu.alternatives.list_open(), "Project Alternatives")
            }
            FileWindow::LogicImport => (s.logicx_report.is_some(), "Logic Pro Import"),
            FileWindow::Update => (s.show_update, "Update"),
        };
        open.then(|| tr(title).to_string())
    }

    pub(in crate::shell) fn closed(self, s: &mut ViewState) {
        match self {
            FileWindow::About => s.show_about = false,
            FileWindow::Alternatives => s.file_menu.alternatives.close_list(),
            FileWindow::LogicImport => s.logicx_report = None,
            FileWindow::Update => s.show_update = false,
        }
    }

    pub(in crate::shell) fn size(self) -> ((f32, f32), (f32, f32)) {
        match self {
            FileWindow::About => ((410.0, 380.0), (410.0, 320.0)),
            FileWindow::Alternatives => ((440.0, 260.0), (400.0, 160.0)),
            FileWindow::LogicImport => ((460.0, 460.0), (380.0, 200.0)),
            FileWindow::Update => ((420.0, 320.0), (380.0, 140.0)),
        }
    }
}

/// The window's content, `height` points high.
pub(in crate::shell) fn content(
    look: &Look,
    which: FileWindow,
    state: &super::State,
    height: f32,
) -> Div {
    let body = div()
        .id(which.id())
        .flex()
        .flex_col()
        .gap(dp(6.0))
        .p(dp(12.0))
        .h(dp(height))
        .overflow_y_scroll();
    let body = match which {
        FileWindow::About => about(look, body),
        FileWindow::Alternatives => alternatives(look, body),
        FileWindow::LogicImport => logic_import(look, body),
        FileWindow::Update => update::content(look, &state.updater, body),
    };
    div().child(body)
}

/// A line of a list that is picked with a click.
fn entry(
    look: &Look,
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    on: bool,
    pick: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let t = look.theme;
    let id: SharedString = id.into();
    let selector = id.clone();
    let line = div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .flex_shrink_0()
        .px(dp(6.0))
        .py(dp(2.0))
        .rounded(dp(3.0))
        .child(text.into())
        .on_click(pick);
    if on {
        line.bg(t.row_selected)
    } else {
        line.hover(move |style| style.bg(t.lane_selected))
    }
}

/// The projects Pro Wave stands on, and what each is for.
const CREDITS: &[(&str, &str)] = &[
    ("GPUI", "Apache-2.0"),
    ("wgpu, rtrb, Rhai", "MIT / Apache-2.0"),
    ("cpal", "Apache-2.0"),
    ("midir, rfd", "MIT"),
    ("Symphonia", "MPL-2.0"),
    ("Inter", "OFL-1.1"),
];

fn about(look: &Look, body: Stateful<Div>) -> Stateful<Div> {
    let centred = |text: Div| text.flex().justify_center();
    let home = Button::new("about-home")
        .text(HOME)
        .on_click(|_, cx| cx.open_url(HOME));
    body.child(centred(heading("Pro Wave").text_size(dp(18.0))))
        .child(centred(
            div().child(trf("Version {}", &[&env!("CARGO_PKG_VERSION")])),
        ))
        .child(say(
            "Free and open-source music production, written in Rust.",
        ))
        .child(trf("Licence: {}", &[&env!("CARGO_PKG_LICENSE")]))
        .child(div().flex().child(home))
        .child(div().h(dp(1.0)).flex_shrink_0().bg(look.theme.split))
        .child(say("Made with these open-source projects:"))
        .children(CREDITS.iter().map(|(name, licence)| {
            div()
                .flex()
                .gap(dp(16.0))
                .child(div().w(dp(160.0)).child(*name))
                .child(weak(look, *licence))
        }))
        .child(weak(
            look,
            tr("Pro Wave is not affiliated with Apple. Logic Pro is a trademark of Apple Inc."),
        ))
}

fn alternatives(look: &Look, body: Stateful<Div>) -> Stateful<Div> {
    let p = look.project();
    let (names, current) = (p.alternatives.names(), p.alternatives.current());
    let busy = !alternatives_ui::can_switch(p, look.view());
    let count = names.len();
    let rows = names.into_iter().enumerate().map(|(i, name)| {
        let shell = look.shell.clone();
        let line = entry(
            look,
            format!("alternative-{i}"),
            name,
            i == current,
            move |event, window, cx| {
                if event.click_count() == 2 && !busy {
                    shell.update(cx, |shell, cx| shell.switch_alternative(i, window, cx));
                }
            },
        );
        let act = |id: String, text: &str, enabled: bool, run: fn(&mut Shell, usize)| {
            Button::new(SharedString::from(id))
                .text(say(text))
                .min_width(64.0)
                .disabled(!enabled)
                .on_click(look.on_shell(move |shell, window, cx| {
                    run(shell, i);
                    shell.acted(window, cx);
                }))
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(dp(4.0))
            .child(div().flex_1().min_w_0().child(line))
            .child(act(
                format!("alternative-open-{i}"),
                "Open",
                i != current && !busy,
                |shell, i| {
                    let (p, s) = (&mut shell.session.project, &mut shell.session.ui);
                    alternatives_ui::show_alternative(p, s, i);
                },
            ))
            .child(act(
                format!("alternative-rename-{i}"),
                "Rename…",
                count > 1,
                |shell, i| {
                    let ask = alternatives_ui::ask_rename(&shell.session.project, i);
                    shell.session.ui.file_menu.alternatives.ask = ask;
                },
            ))
            .child(act(
                format!("alternative-delete-{i}"),
                "Delete",
                i > 0 && !busy,
                |shell, i| {
                    let ask = alternatives_ui::ask_delete(&shell.session.project, i);
                    shell.session.ui.file_menu.alternatives.ask = ask;
                },
            ))
    });
    let new = button(
        look,
        "alternative-new",
        "New Alternative…",
        !busy,
        |shell, window, cx| {
            let ask: Ask = alternatives_ui::ask_new(&shell.session.project);
            shell.session.ui.file_menu.alternatives.ask = Some(ask);
            shell.acted(window, cx);
        },
    );
    body.gap(dp(2.0))
        .children(rows)
        .child(div().flex().pt(dp(6.0)).child(new))
}

fn logic_import(look: &Look, body: Stateful<Div>) -> Stateful<Div> {
    let Some(report) = look.view().logicx_report.as_ref() else {
        return body;
    };
    let counts = trf(
        "{} tracks imported, {} plug-ins with their settings, {} plug-ins not found on this computer, {} stock plug-ins not carried over",
        &[
            &report.tracks,
            &report.with_settings,
            &report.missing.len(),
            &report.stock.len(),
        ],
    );
    let section = |title: &str, lines: Vec<String>| {
        (!lines.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .pt(dp(8.0))
                .child(heading(say(title)))
                .children(lines.into_iter().map(|line| div().child(line)))
        })
    };
    let missing = report
        .missing
        .iter()
        .map(|(name, vendor)| format!("{name} ({vendor})"))
        .collect();
    let ok = button(look, "logic-import-ok", "OK", true, |shell, window, cx| {
        shell.session.ui.logicx_report = None;
        shell.acted(window, cx);
    });
    body.child(counts)
        .children(section("Not found on this computer", missing))
        .children(section(
            "Stock plug-ins not carried over",
            report.stock.clone(),
        ))
        .children(section(
            "Other things not carried over",
            report.notes.clone(),
        ))
        .child(div().flex().pt(dp(8.0)).child(ok))
}

impl Shell {
    /// Escape closes About Pro Wave, as in the egui app.
    pub(in crate::shell) fn escape_about(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let closed = std::mem::take(&mut self.session.ui.show_about);
        if closed {
            self.acted(window, cx);
        }
        closed
    }

    fn switch_alternative(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        alternatives_ui::show_alternative(p, s, to);
        self.acted(window, cx);
    }
}
