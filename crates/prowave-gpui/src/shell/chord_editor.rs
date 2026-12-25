//! The chord editor, in a floating window: the chord as it is typed, or its root, quality and
//! bass from lists. Every change shows at once, as in the egui app.

use gpui::{div, AppContext, Context, Div, ParentElement, Styled, Window};
use prowave_document::chords::{note_name, Quality};
use prowave_document::i18n::tr;
use prowave_studio::chord_track::quality_label;
use prowave_studio::native_popup::Item;
use prowave_ui_kit::{
    dp, Anchoring, Button, CommitBy, MenuButton, MenuSpec, Target, TextField, TextFieldEvent,
};

use super::choices::{self, say};
use super::panel_view::ShellPanel;
use super::{Look, Shell};

/// The most characters of a chord's name.
const MAX_NAME: usize = 16;

/// Which list of the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Root,
    Quality,
    Bass,
}

/// One choice of a list: the root, quality and bass the chord then has.
type Chosen = (u8, Quality, Option<u8>);

/// What `part` offers for the chord `now`, and which of it is chosen.
fn lines(part: Part, now: Chosen, flats: bool) -> (Vec<(String, Chosen)>, usize) {
    let (root, quality, bass) = now;
    let name = |pc| note_name(pc, flats).to_string();
    match part {
        Part::Root => (
            (0..12).map(|pc| (name(pc), (pc, quality, bass))).collect(),
            usize::from(root),
        ),
        Part::Quality => (
            Quality::ALL
                .map(|q| (quality_label(q).to_string(), (root, q, bass)))
                .to_vec(),
            Quality::ALL.iter().position(|&q| q == quality).unwrap_or(0),
        ),
        Part::Bass => (
            std::iter::once((tr("None").to_string(), (root, quality, None)))
                .chain((0..12).map(|pc| (name(pc), (root, quality, Some(pc)))))
                .collect(),
            bass.map_or(0, |pc| usize::from(pc) + 1),
        ),
    }
}

/// The root, quality and bass of the chord being edited.
fn edited(shell: &Shell) -> Option<Chosen> {
    let i = shell.session.ui.chords.editing?;
    let c = shell.session.project.chords.get(i)?;
    Some((c.root, c.quality, c.bass))
}

impl Shell {
    pub(super) fn open_chord_list(
        &mut self,
        part: Part,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(now) = edited(self) else {
            return;
        };
        let (lines, chosen) = lines(part, now, self.session.project.spells_flats());
        let items = lines
            .into_iter()
            .enumerate()
            .map(|(i, (text, value))| Item::Action {
                text,
                enabled: true,
                checked: i == chosen,
                action: value,
            })
            .collect();
        let menu = choices::studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, chosen));
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some((root, quality, bass)) = menu.action(id) {
                    let (p, s) = (&mut shell.session.project, &mut shell.session.ui);
                    s.chords.choose(p, root, quality, bass);
                    shell.acted(window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// OK, Return and Escape: the editor closes and keeps what it changed.
    fn close_chord_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.ui.chords.editing.take().is_some() {
            self.acted(window, cx);
        }
    }
}

impl ShellPanel {
    /// Keeps the name field, showing what the chord is called.
    pub(super) fn follow_chord(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fields.is_empty() {
            let field = cx.new(|cx| TextField::new("chord-name", window, cx).limit(MAX_NAME));
            let events = cx.subscribe_in(&field, window, |panel, _, event, window, cx| {
                let event = event.clone();
                panel.shell().update(cx, |shell, cx| match event {
                    TextFieldEvent::Changed(text) => {
                        let (p, s) = (&mut shell.session.project, &mut shell.session.ui);
                        s.chords.text = text.to_string();
                        s.chords.typed(p);
                        shell.settle(window, cx);
                    }
                    TextFieldEvent::Commit { by, .. } => {
                        if by == CommitBy::Enter {
                            shell.close_chord_editor(window, cx);
                        } else {
                            shell.acted(window, cx);
                        }
                    }
                    TextFieldEvent::Cancel => shell.close_chord_editor(window, cx),
                });
            });
            self.fields.push((field, events));
        }
        let (name, focus) = self.shell().update(cx, |shell, _| {
            let st = &mut shell.session.ui.chords;
            (st.text.clone(), std::mem::take(&mut st.focus))
        });
        let Some((field, _)) = self.fields.first() else {
            return;
        };
        let read = field.read(cx);
        if focus {
            let field = field.clone();
            // Not before the field has been drawn once: until then the window's own focus
            // does not count it as inside, and takes the keys back.
            cx.defer_in(window, move |_, window, cx| {
                field.update(cx, |field, cx| {
                    field.set_text(&name, cx);
                    field.select_all(cx);
                    field.focus(window, cx);
                });
            });
        } else if !read.is_editing() && read.text() != name {
            field.update(cx, |field, cx| field.set_text(&name, cx));
        }
    }
}

pub(super) fn content(look: &Look, panel: &ShellPanel) -> Div {
    let body = div().flex().flex_col().gap(dp(8.0)).p(dp(12.0));
    let Some(i) = look.view().chords.editing else {
        return body;
    };
    let p = look.project();
    let Some(c) = p.chords.get(i) else {
        return body;
    };
    let flats = p.spells_flats();
    let row = |label: &str| {
        div()
            .flex()
            .items_center()
            .gap(dp(8.0))
            .child(div().w(dp(64.0)).child(say(label)))
    };
    let list = |id: &'static str, label: &'static str, part: Part, value: String| {
        let shell = look.shell.clone();
        MenuButton::pop_up(id, value)
            .width(130.0)
            .label(say(label))
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_chord_list(part, target, window, cx);
                });
            })
    };
    let bass = c.bass.map_or(tr("None"), |pc| note_name(pc, flats));
    let delete = Button::new("chord-delete")
        .text(tr("Delete Chord"))
        .width(104.0)
        .on_click(look.act(move |s| {
            let (p, ui) = (&mut s.project, &mut s.ui);
            ui.chords.delete(p, i);
        }));
    let ok = Button::new("chord-ok")
        .text(tr("OK"))
        .width(64.0)
        .on_click(look.on_shell(|shell, window, cx| shell.close_chord_editor(window, cx)));
    body.child(
        row("Name").children(
            panel
                .fields
                .first()
                .map(|(field, _)| div().w(dp(130.0)).child(field.clone())),
        ),
    )
    .child(row("Root").child(list(
        "chord-root",
        "Root",
        Part::Root,
        note_name(c.root, flats).to_string(),
    )))
    .child(row("Quality").child(list(
        "chord-quality",
        "Quality",
        Part::Quality,
        quality_label(c.quality).to_string(),
    )))
    .child(row("Bass").child(list("chord-bass", "Bass", Part::Bass, bass.to_string())))
    .child(
        div()
            .flex()
            .justify_between()
            .pt(dp(6.0))
            .child(delete)
            .child(ok),
    )
}
