//! Window > Aria: the words and the voice of the selected region of an Aria track.

use gpui::{div, AppContext, Context, ParentElement, Styled, Window};
use prowave_document::aria_voice::{AriaPart, MAX_LYRIC_CHARS};
use prowave_document::i18n::{tr, trf};
use prowave_studio::aria_track::selected;
use prowave_studio::aria_window::{state_text, VOICE_ROWS};
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, Slider, Taper, TextField, TextFieldEvent};

use super::parts::{self, body, line, strong, weak};
use crate::shell::{Look, ShellPanel};

/// Changes the words and voice of the selected Aria region: the engine sings it again.
fn edit(session: &mut Session, change: impl FnOnce(&mut AriaPart)) {
    let Some((t, r)) = selected(&session.project, &session.ui) else {
        return;
    };
    let p = &mut session.project;
    let region = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r));
    let Some(part) = region.and_then(|r| r.aria.as_mut()) else {
        return;
    };
    let before = part.clone();
    change(part);
    if *part != before {
        p.song_rev += 1;
    }
}

pub(super) fn content(look: &Look, panel: &ShellPanel) -> gpui::Div {
    let none = tr("Select a region of an Aria track to write its words and shape its voice.");
    let p = look.project();
    let Some((t, r)) = selected(p, look.view()) else {
        return body().child(none);
    };
    let region = p.tracks.get(t).and_then(|t| t.regions.get(r));
    let Some((region, part)) = region.and_then(|r| Some((r, r.aria.as_ref()?))) else {
        return body();
    };
    let notes = region.notes.len();
    let help = trf(
        "{} notes. One word to a note; + sings the word's next syllable, - holds the vowel.",
        &[&notes],
    );
    let words = panel.fields.first().map(|(field, _)| {
        div()
            .flex_shrink_0()
            .w(dp(400.0))
            .h(dp(80.0))
            .child(field.clone())
    });
    let mut voice = part.voice.clone();
    let rows = VOICE_ROWS
        .iter()
        .enumerate()
        .map(|(i, &(name, at, lo, hi, unit))| {
            let value = *at(&mut voice);
            let slider = Slider::new(format!("aria-voice{i}"), value, Taper::linear(lo, hi))
                .width(170.0)
                .label(tr(name))
                .on_edit(parts::held(&look.shell, move |session, v| {
                    edit(session, |part| *at(&mut part.voice) = v);
                }));
            let text = format!("{value:.0}{unit}");
            parts::row(
                tr(name),
                110.0,
                line().child(slider).child(div().w(dp(70.0)).child(text)),
            )
        })
        .collect::<Vec<_>>();
    let busy = !look.view().aria.renders.is_empty();
    body()
        .child(strong(region.name.clone()))
        .child(weak(look.theme, help))
        .children(words)
        .children(rows)
        .child(weak(look.theme, state_text(busy, notes)))
}

impl ShellPanel {
    /// Keeps the lyrics field of the Aria window.
    pub(super) fn follow_aria_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fields.is_empty() {
            let field = cx.new(|cx| {
                TextField::new("aria-lyrics", window, cx)
                    .multiline()
                    .limit(MAX_LYRIC_CHARS)
                    .placeholder(tr("la la la"))
            });
            let events = cx.subscribe_in(&field, window, |panel, _, event, window, cx| {
                if let TextFieldEvent::Changed(text) = event {
                    let text = text.to_string();
                    panel.shell().update(cx, |shell, cx| {
                        edit(&mut shell.session, |part| part.lyrics = text);
                        shell.settle(window, cx);
                        cx.notify();
                    });
                }
            });
            self.fields.push((field, events));
        }
        let session = &self.shell().read(cx).session;
        let words = selected(&session.project, &session.ui).and_then(|(t, r)| {
            let region = session.project.tracks.get(t)?.regions.get(r)?;
            Some(region.aria.as_ref()?.lyrics.clone())
        });
        if let (Some((field, _)), Some(words)) = (self.fields.first(), words) {
            let read = field.read(cx);
            if !read.is_editing() && read.text() != words {
                field.update(cx, |field, cx| field.set_text(&words, cx));
            }
        }
    }
}
