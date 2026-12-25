//! File > Print and File > Page Setup…: the two sheets over the window. The document, the
//! printing and the saving are `prowave-studio`'s.

use gpui::{
    div, AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Styled, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_document::page_setup::{Paper, MARGINS};
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::print_project::{self, Parts};
use prowave_studio::print_score;
use prowave_ui_kit::{
    dp, Anchoring, Button, ButtonLook, DpStyled, Icon, MenuButton, MenuSpec, Slider, Taper, Target,
};

use super::choices::{self, say};
use super::controls::Param;
use super::prompts::cover;
use super::{Look, Shell};

/// What Print or Save as PDF… was pressed for.
#[derive(Clone, Copy, PartialEq)]
enum To {
    Printer,
    File,
}

impl Shell {
    /// Reads how the system's print command ended, and keeps the dialog's choices possible.
    pub(super) fn follow_print(&mut self) {
        let waker = self.waker();
        let (p, s) = (&self.session.project, &mut self.session.ui);
        print_project::poll(&waker, s);
        if let Some(parts) = &mut s.file_menu.print.dialog {
            parts.score &= print_score::has_notes(p, p.selected_track);
        }
    }

    /// Escape and Cancel on Print or Page Setup. Returns whether one was open.
    pub(super) fn cancel_print(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let menu = &mut self.session.ui.file_menu;
        let open = menu.print.dialog.take().is_some() | menu.page.dialog.take().is_some();
        if open {
            self.acted(window, cx);
        }
        open
    }

    fn choose_parts(
        &mut self,
        change: impl FnOnce(&mut Parts),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(parts) = &mut self.session.ui.file_menu.print.dialog {
            change(parts);
            self.acted(window, cx);
        }
    }

    fn print(&mut self, to: To, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking {
            return;
        }
        let Some(parts) = self.session.ui.file_menu.print.dialog else {
            return;
        };
        let Some(pdf) = print_project::document(&self.session.project, parts) else {
            return;
        };
        if to == To::Printer {
            self.session.ui.file_menu.print.dialog = None;
            print_project::send(&mut self.session.ui, &pdf);
            self.acted(window, cx);
            return;
        }
        // The dialog stays behind the file dialog: cancelled there, it is still up.
        let spec = FileDialogSpec::new(Picker::SaveFile)
            .title(tr("Save as PDF"))
            .filter("PDF", &["pdf"])
            .name(print_project::file_name(&self.session.project));
        self.asking = true;
        let answer = (self.pick_file.clone())(spec, window, cx);
        cx.spawn_in(window, async move |shell, cx| {
            let path = answer.await;
            // The window may be gone.
            let _ = shell.update_in(cx, |shell, window, cx| {
                shell.asking = false;
                if let Some(path) = path {
                    shell.session.ui.file_menu.print.dialog = None;
                    print_project::save(&mut shell.session.ui, &pdf, path);
                }
                shell.acted(window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn open_paper_menu(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let Some(setup) = self.session.ui.file_menu.page.dialog else {
            return;
        };
        let items = Paper::ALL
            .into_iter()
            .map(|paper| {
                prowave_studio::native_popup::Item::checked(
                    paper.name(),
                    setup.paper == paper,
                    paper,
                )
            })
            .collect();
        let chosen = Paper::ALL
            .iter()
            .position(|&p| p == setup.paper)
            .unwrap_or(0);
        let menu = choices::studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, chosen));
        self.show(
            spec,
            move |shell, id, window, cx| {
                let page = &mut shell.session.ui.file_menu.page;
                if let (Some(paper), Some(setup)) = (menu.action(id), &mut page.dialog) {
                    setup.paper = paper;
                    shell.acted(window, cx);
                }
            },
            window,
            cx,
        );
    }
}

/// A box that is checked or not, with its text.
fn check(
    look: &Look,
    id: &'static str,
    text: String,
    on: bool,
    enabled: bool,
    change: impl Fn(&mut Parts) + 'static,
) -> Div {
    let square = Button::new(id)
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(text.clone())
        .disabled(!enabled)
        .lit(look.theme.button_on)
        .on(on);
    let square = if on {
        square.icon(Icon::Check, 10.0)
    } else {
        square
    };
    let change = std::rc::Rc::new(change);
    let square = square.on_click(look.on_shell(move |shell, window, cx| {
        let change = change.clone();
        shell.choose_parts(move |parts| change(parts), window, cx);
    }));
    let ink = if enabled {
        look.theme.text
    } else {
        look.theme.text_dim
    };
    div()
        .flex()
        .items_center()
        .gap(dp(8.0))
        .child(square)
        .child(div().text_color(ink).child(text))
}

/// The frame of a sheet, `width` points wide.
fn frame(look: &Look, id: &'static str, title: &str, width: f32) -> gpui::Stateful<Div> {
    let t = look.theme;
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .gap(dp(10.0))
        .w(dp(width))
        .p(dp(16.0))
        .rounded(dp(8.0))
        .bg(t.inspector)
        .border_dp(1.0)
        .border_color(t.split)
        .child(div().text_size(dp(13.0)).child(say(title)))
}

fn button(
    look: &Look,
    id: &'static str,
    text: &str,
    enabled: bool,
    run: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> Button {
    Button::new(id)
        .text(say(text))
        .min_width(80.0)
        .disabled(!enabled)
        .on_click(look.on_shell(run))
}

fn cancel(look: &Look, id: &'static str) -> Button {
    button(look, id, "Cancel", true, |shell, window, cx| {
        shell.cancel_print(window, cx);
    })
}

fn print_sheet(look: &Look, parts: Parts) -> gpui::Stateful<Div> {
    let p = look.project();
    let track = p.tracks.get(p.selected_track).map(|t| t.name.clone());
    let notes = print_score::has_notes(p, p.selected_track);
    let score = trf("Score of \"{}\"", &[&track.unwrap_or_default()]);
    let paper = format!(
        "{} · {}",
        p.page.paper.name(),
        if p.page.landscape {
            tr("Landscape")
        } else {
            tr("Portrait")
        }
    );
    let any = parts.arrangement || parts.score;
    frame(look, "print", "Print", 360.0)
        .child(check(
            look,
            "print-arrangement",
            tr("Arrangement (all tracks)").to_string(),
            parts.arrangement,
            true,
            |parts| parts.arrangement = !parts.arrangement,
        ))
        .child(check(
            look,
            "print-score",
            score,
            parts.score && notes,
            notes,
            |parts| parts.score = !parts.score,
        ))
        .child(div().text_color(look.theme.text_dim).child(paper))
        .child(
            div()
                .flex()
                .justify_end()
                .gap(dp(8.0))
                .child(cancel(look, "print-cancel"))
                .child(button(
                    look,
                    "print-pdf",
                    "Save as PDF…",
                    any,
                    |shell, window, cx| {
                        shell.print(To::File, window, cx);
                    },
                ))
                .child(button(
                    look,
                    "print-send",
                    "Print",
                    any,
                    |shell, window, cx| {
                        shell.print(To::Printer, window, cx);
                    },
                )),
        )
}

/// A line of Page Setup: its name and what chooses it.
fn line(name: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(dp(12.0))
        .child(div().w(dp(90.0)).child(say(name)))
}

fn page_sheet(look: &Look, setup: prowave_document::page_setup::PageSetup) -> gpui::Stateful<Div> {
    let shell = look.shell.clone();
    let paper = MenuButton::pop_up("paper", setup.paper.name())
        .width(120.0)
        .label(say("Paper Size"))
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| shell.open_paper_menu(target, window, cx));
        });
    let orientation = |id: &'static str, text: &str, landscape: bool| {
        button(look, id, text, true, move |shell, window, cx| {
            if let Some(setup) = &mut shell.session.ui.file_menu.page.dialog {
                setup.landscape = landscape;
                shell.acted(window, cx);
            }
        })
        .on(setup.landscape == landscape)
    };
    let margins = Slider::new(
        "page-margins",
        setup.margin_mm,
        Taper::linear(*MARGINS.start(), *MARGINS.end()),
    )
    .width(160.0)
    .label(say("Margins"))
    .format(|v| format!("{v:.0} mm"))
    .on_edit(look.edit(Param::PageMargin));
    frame(look, "page-setup", "Page Setup", 340.0)
        .child(line("Paper Size").child(paper))
        .child(
            line("Orientation")
                .child(orientation("portrait", "Portrait", false))
                .child(orientation("landscape", "Landscape", true)),
        )
        .child(
            line("Margins")
                .child(margins)
                .child(format!("{:.0} mm", setup.margin_mm)),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(dp(8.0))
                .child(cancel(look, "page-cancel"))
                .child(button(look, "page-ok", "OK", true, |shell, window, cx| {
                    if let Some(setup) = shell.session.ui.file_menu.page.dialog.take() {
                        shell.session.project.page = setup;
                        shell.acted(window, cx);
                    }
                })),
        )
}

/// The Print sheet or the Page Setup sheet, whichever is open.
pub(super) fn overlay(look: &Look) -> Option<AnyElement> {
    let menu = &look.view().file_menu;
    let sheet = if let Some(setup) = menu.page.dialog {
        page_sheet(look, setup)
    } else {
        print_sheet(look, menu.print.dialog?)
    };
    Some(
        cover(0.5)
            .flex()
            .items_center()
            .justify_center()
            .child(sheet)
            .into_any_element(),
    )
}
