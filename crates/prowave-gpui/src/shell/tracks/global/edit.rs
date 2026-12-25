//! What opens over the global tracks to edit them: the name field of a marker or a section, and
//! the signature editor.

use gpui::{
    anchored, deferred, div, AppContext, Context, Div, Entity, InteractiveElement, ParentElement,
    Styled, Subscription, Window,
};
use prowave_document::model::SIGNATURE_DENOMINATORS;
use prowave_studio::keys::dispatch::Press;
use prowave_studio::keys::{Key, Modifiers};
use prowave_studio::{arrangement_track, global_tracks, marker_track, signature_track};
use prowave_ui_kit::{dp, Button, DpStyled, DragValue, Edit, TextField, TextFieldEvent};

use super::super::super::choices::say;
use super::{Across, Lane};
use crate::shell::{Look, Shell};

/// Whose name a field over the lanes holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    Section(usize),
    Marker(usize),
}

/// The field renaming a marker or a section.
pub(in crate::shell) struct NameField {
    of: Named,
    field: Entity<TextField>,
    _events: Subscription,
}

impl Shell {
    /// Puts up or takes down the field as the session asks, and ends what belonged to a lane
    /// that is no longer shown.
    pub(in crate::shell) fn follow_global(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = global_tracks::shown(&self.session.ui);
        let visible = |lane: Lane| shown[lane as usize];
        self.follow_movie_track(visible(Lane::Movie), window);
        if self
            .tracks
            .global
            .gesture
            .as_ref()
            .is_some_and(|g| !visible(g.lane))
        {
            if let Some(g) = self.tracks.global.gesture.take() {
                self.global_drag_ends(g);
                self.drag_dropped(window, cx);
            }
        }
        let s = &mut self.session.ui;
        if !visible(Lane::Arrangement) {
            s.arrangement.renaming = None;
        }
        if !visible(Lane::Marker) {
            s.tracks.global.marker_rename = None;
        }
        if !visible(Lane::Signature) {
            s.tracks.global.signature_edit = None;
        }
        let asked = match (&s.arrangement.renaming, &s.tracks.global.marker_rename) {
            (Some((i, name)), _) => Some((Named::Section(*i), name.clone())),
            (None, Some((i, name))) => Some((Named::Marker(*i), name.clone())),
            (None, None) => None,
        };
        let Some((of, name)) = asked else {
            self.tracks.global.field = None;
            return;
        };
        if self
            .tracks
            .global
            .field
            .as_ref()
            .is_some_and(|f| f.of == of)
        {
            return;
        }
        let home = self.focus.clone();
        let limit = match of {
            Named::Section(_) => arrangement_track::MAX_NAME,
            Named::Marker(_) => marker_track::MAX_NAME,
        };
        let field = cx.new(|cx| {
            TextField::new("global-name", window, cx)
                .limit(limit)
                .home(home)
        });
        field.update(cx, |field, cx| {
            field.set_text(&name, cx);
            field.select_all(cx);
            field.focus(window, cx);
        });
        let events = cx.subscribe_in(
            &field,
            window,
            move |shell, _, event, window, cx| match event {
                TextFieldEvent::Commit { text, .. } => {
                    shell.take_global_name(of, Some(text), window, cx);
                }
                TextFieldEvent::Cancel => shell.take_global_name(of, None, window, cx),
                TextFieldEvent::Changed(_) => {}
            },
        );
        self.tracks.global.field = Some(NameField {
            of,
            field,
            _events: events,
        });
        cx.notify();
    }

    /// Takes what the field holds, when one is up.
    pub(super) fn commit_global_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &self.tracks.global.field {
            let (of, text) = (open.of, open.field.read(cx).text().to_string());
            self.take_global_name(of, Some(&text), window, cx);
        }
    }

    fn take_global_name(
        &mut self,
        of: Named,
        name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tracks.global.field.as_ref().is_none_or(|f| f.of != of) {
            return;
        }
        self.tracks.global.field = None;
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        match of {
            Named::Section(_) => match name {
                Some(name) => s.arrangement.take_name(p, name),
                None => s.arrangement.renaming = None,
            },
            Named::Marker(i) => {
                s.tracks.global.marker_rename = None;
                if let Some(name) = name {
                    marker_track::rename(p, i, name);
                }
            }
        }
        self.acted(window, cx);
    }

    /// The field of the marker or section rename under way.
    pub fn global_name_field(&self) -> Option<&Entity<TextField>> {
        self.tracks.global.field.as_ref().map(|f| &f.field)
    }

    fn close_signature_editor(&mut self, cx: &mut Context<Self>) {
        if self
            .session
            .ui
            .tracks
            .global
            .signature_edit
            .take()
            .is_some()
        {
            cx.notify();
        }
    }

    /// A key the global tracks take before the key commands: Return and Escape close the
    /// signature editor, Delete and Backspace remove the chosen section or chord.
    pub(in crate::shell) fn global_key(
        &mut self,
        press: &Press,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if press.modifiers != Modifiers::NONE {
            return false;
        }
        match press.key {
            Key::Enter | Key::Escape if self.session.ui.tracks.global.signature_edit.is_some() => {
                self.close_signature_editor(cx);
                true
            }
            Key::Delete | Key::Backspace => {
                if self.automation_delete() {
                    self.acted(window, cx);
                    return true;
                }
                let (p, s) = (&mut self.session.project, &mut self.session.ui);
                let done = global_tracks::delete_selected(p, s);
                if done {
                    self.acted(window, cx);
                }
                done
            }
            _ => false,
        }
    }
}

/// Where the lanes lie across, at the last frame.
fn across(look: &Look) -> Across {
    let v = &look.view().tracks;
    Across {
        ppb: crate::shell::tracks::beat_width(look.session),
        scroll: v.scroll_x,
        width: f32::from(look.tracks.global.view.get().size.width) / look.point,
    }
}

/// The field, over the block of what it renames.
pub(super) fn name_field(look: &Look, rows: &[(Lane, f32, f32)]) -> Option<Div> {
    let open = look.tracks.global.field.as_ref()?;
    let (a, p) = (across(look), look.project());
    let (lane, x, width) = match open.of {
        Named::Section(i) => {
            let bar = p.arrangement.get(i)?.start_bar;
            let x = a.x_of(p.bar_to_beats(f64::from(bar)));
            (Lane::Arrangement, x, 180.0)
        }
        Named::Marker(i) => (Lane::Marker, a.x_of(p.markers.get(i)?.beat), 160.0),
    };
    let &(_, top, _) = rows.iter().find(|r| r.0 == lane)?;
    Some(
        div()
            .absolute()
            .left(dp(x.max(0.0)))
            .top(dp(top + 2.0))
            .w(dp(width))
            .child(open.field.clone()),
    )
}

/// The numerator and denominator of the signature change being edited, under its block.
pub(super) fn signature_editor(look: &Look, rows: &[(Lane, f32, f32)]) -> Option<Div> {
    let bar = look.view().tracks.global.signature_edit?;
    let &(_, top, height) = rows.iter().find(|r| r.0 == Lane::Signature)?;
    let p = look.project();
    let (num, den) = signature_track::at(p, bar);
    let x = across(look)
        .x_of(p.bar_to_beats(f64::from(bar.saturating_sub(1))))
        .max(0.0);
    let (t, m) = (look.theme, look.m);
    let edited = look.shell.clone();
    let numerator = DragValue::new("signature-numerator", f32::from(num), 1.0, 99.0, 0.1)
        .step(1.0)
        .width(34.0)
        .label(say("Numerator"))
        .on_edit(move |edit, window, cx| {
            let edit = *edit;
            edited.update(cx, |shell, cx| match edit {
                Edit::Begin => shell.driver.dragging = true,
                Edit::Change(value) => {
                    let p = &mut shell.session.project;
                    let den = signature_track::at(p, bar).1;
                    signature_track::set(p, bar, (value.round().clamp(1.0, 99.0) as u8, den));
                    shell.tick(window, cx);
                }
                Edit::End => {
                    shell.driver.dragging = false;
                    shell.acted(window, cx);
                }
            });
        });
    let denominators = SIGNATURE_DENOMINATORS.map(|d| {
        Button::new(("signature-denominator", usize::from(d)))
            .text(d.to_string())
            .on(d == den)
            .width(22.0)
            .on_click(look.act(move |s| {
                let p = &mut s.project;
                let num = signature_track::at(p, bar).0;
                signature_track::set(p, bar, (num, d));
            }))
    });
    let close = look.shell.clone();
    let done = look.shell.clone();
    let popup = div()
        .id("signature-editor")
        .debug_selector(|| "signature-editor".to_string())
        .occlude()
        .flex()
        .items_center()
        .gap(dp(4.0))
        .p(dp(6.0))
        .rounded(dp(m.menu_radius))
        .bg(t.menu)
        .border_dp(1.0)
        .border_color(t.menu_line)
        .child(numerator)
        .child(div().child("/"))
        .children(denominators)
        .child(
            Button::new("signature-ok")
                .text(say("OK"))
                .on_click(move |_, cx| {
                    done.update(cx, |shell, cx| shell.close_signature_editor(cx));
                }),
        )
        .on_mouse_down_out(move |_, _, cx| {
            close.update(cx, |shell, cx| shell.close_signature_editor(cx));
        });
    Some(
        div()
            .absolute()
            .left(dp(x))
            .top(dp(top + height + 2.0))
            .child(deferred(anchored().snap_to_window().child(popup)).with_priority(1)),
    )
}
