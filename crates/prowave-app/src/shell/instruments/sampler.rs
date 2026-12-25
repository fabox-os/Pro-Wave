//! The Sampler window (Logic: Sampler): the zone and group editor, the sound settings and the
//! modulation matrix, with the buttons that load instruments and keep patches.

use gpui::{div, App, AppContext, Context, ParentElement, SharedString, Styled, Window};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::SamplerUse;
use prowave_document::sampler_load::SamplerSource;
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::instruments::patch;
use prowave_studio::instruments::quick_window::Host;
use prowave_studio::instruments::sampler_window::{
    can_revert, keep, load_instrument, load_patch, Tab,
};
use prowave_studio::session::Session;
use prowave_studio::ViewState;
use prowave_ui_kit::{TextField, TextFieldEvent};

use super::follow::State;
use super::parts::{self, body, error, line, strong};
use super::{sound, zones};
use crate::shell::{Look, Shell, ShellPanel};

/// The identity of control `what` of the sampler of `host`.
pub(super) fn key(host: Host, what: impl std::fmt::Display) -> SharedString {
    match host {
        Host::Track(track) => format!("sampler{track}-{what}").into(),
        Host::Pad { track, pad } => format!("pad{track}-{pad}-{what}").into(),
    }
}

/// Changes the Sampler of `host`: a track's, or a Drum Machine pad's.
pub(super) fn edit_sampler(
    session: &mut Session,
    host: Host,
    change: impl FnOnce(&mut SamplerUse, &mut ViewState),
) {
    let (p, s) = (&mut session.project, &mut session.ui);
    match host {
        Host::Track(track) => {
            let t = p.tracks.get_mut(track);
            if let Some(sampler) = t.and_then(|t| t.sampler.as_mut()) {
                change(sampler, s);
            }
        }
        Host::Pad { track, pad } => {
            let Some(kit) = p.tracks.get(track).and_then(|t| t.drums.clone()) else {
                return;
            };
            let Some(tune) = kit.pads.get(pad).map(|p| p.settings.tune) else {
                return;
            };
            let current = prowave_studio::instruments::pad_quick::sampler_of(&kit, pad);
            let mut next = current.clone();
            change(&mut next, s);
            prowave_studio::instruments::pad_quick::keep(
                p, track, pad, &kit, &current, &next, tune,
            );
        }
    }
}

pub(super) fn content(look: &Look, state: &State, panel: &ShellPanel, cx: &App) -> gpui::Div {
    let view = look.view();
    let Some(track) = view.instruments.sampler else {
        return div();
    };
    let Some(sampler) = look
        .project()
        .tracks
        .get(track)
        .and_then(|t| t.sampler.as_ref())
    else {
        return div();
    };
    let host = Host::Track(track);
    let message = view.instruments.error.clone().map(|e| error(look.theme, e));
    let shown = view.instruments.editor.tab;
    let tabs = [
        (Tab::Mapping, "Mapping"),
        (Tab::Sound, "Sound"),
        (Tab::Modulation, "Modulation"),
    ];
    let tabs = tabs.into_iter().enumerate().map(|(i, (tab, name))| {
        parts::tab(
            look,
            key(host, format!("tab{i}")),
            tr(name),
            tab == shown,
            move |session| session.ui.instruments.editor.tab = tab,
        )
    });
    let page = match shown {
        Tab::Mapping => match &state.zones {
            Some(Ok(mapping)) => zones::view(look, track, mapping, state, panel, cx),
            Some(Err(e)) => error(look.theme, trf("Cannot load: {}", &[e])),
            None => div(),
        },
        Tab::Sound => div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(prowave_ui_kit::dp(8.0))
            .child(sound::dials(look, host, sampler.params))
            .child(sound::filter(look, host, sampler))
            .child(sound::generators(look, host, sampler)),
        Tab::Modulation => sound::matrix(look, host, sampler),
    };
    body()
        .child(toolbar(look, track, sampler, panel))
        .children(message)
        .child(line().children(tabs))
        .child(page)
}

/// A button that asks for a file and does `then` with it.
pub(super) fn choose(
    look: &Look,
    id: SharedString,
    text: &str,
    spec: impl Fn() -> FileDialogSpec + 'static,
    then: impl Fn(&mut Shell, std::path::PathBuf) + Clone + 'static,
) -> prowave_ui_kit::Button {
    parts::button(id, text.to_string()).on_click(look.on_shell(move |shell, window, cx| {
        let then = then.clone();
        shell.pick_then(spec(), window, cx, move |shell, path, _, _| {
            then(shell, path)
        });
    }))
}

fn toolbar(look: &Look, track: usize, sampler: &SamplerUse, panel: &ShellPanel) -> gpui::Div {
    let host = Host::Track(track);
    let name = match (&sampler.source, panel.fields.first()) {
        (SamplerSource::Custom(_), Some((field, _))) => {
            div().w(prowave_ui_kit::dp(180.0)).child(field.clone())
        }
        (source, _) => strong(source.name()),
    };
    let import = choose(
        look,
        key(host, "import"),
        tr("Import SFZ/EXS…"),
        || FileDialogSpec::new(Picker::OpenFile).filter("SFZ, EXS", &["sfz", "SFZ", "exs", "EXS"]),
        move |shell, path| {
            let session = &mut shell.session;
            load_instrument(&mut session.project, &mut session.ui, track, &path);
        },
    );
    let load = choose(
        look,
        key(host, "load-patch"),
        tr("Load Patch…"),
        || FileDialogSpec::new(Picker::OpenFile).filter("Pro Wave Sampler", &[patch::EXTENSION]),
        move |shell, path| {
            let session = &mut shell.session;
            load_patch(&mut session.project, &mut session.ui, track, &path);
        },
    );
    let suggested = format!("{}.{}", sampler.source.name(), patch::EXTENSION);
    let save = choose(
        look,
        key(host, "save-patch"),
        tr("Save Patch…"),
        move || {
            FileDialogSpec::new(Picker::SaveFile)
                .filter("Pro Wave Sampler", &[patch::EXTENSION])
                .name(suggested.clone())
        },
        move |shell, path| {
            let session = &mut shell.session;
            let t = session.project.tracks.get(track);
            if let Some(sampler) = t.and_then(|t| t.sampler.as_ref()) {
                session.ui.instruments.error = patch::save(&path, sampler).err();
            }
        },
    );
    let revert = can_revert(sampler).then(|| {
        parts::push(
            look,
            key(host, "revert"),
            tr("Revert Zones"),
            move |session| {
                edit_sampler(session, host, |sampler, _| sampler.edit = None);
            },
        )
    });
    line()
        .child(name)
        .child(import)
        .child(load)
        .child(save)
        .children(revert)
}

impl ShellPanel {
    /// Keeps the name fields of the Sampler window: of a custom instrument and of the group.
    pub(super) fn follow_sampler_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fields.is_empty() {
            for (which, name) in ["sampler-name", "sampler-group-name"]
                .into_iter()
                .enumerate()
            {
                let field = cx.new(|cx| TextField::new(name, window, cx));
                let events = cx.subscribe_in(&field, window, move |panel, _, event, window, cx| {
                    if let TextFieldEvent::Changed(text) = event {
                        let text = text.to_string();
                        panel.shell().update(cx, |shell, cx| {
                            name_changed(&mut shell.session, which, text);
                            shell.settle(window, cx);
                            cx.notify();
                        });
                    }
                });
                self.fields.push((field, events));
            }
        }
        let session = &self.shell().read(cx).session;
        let (p, editor) = (&session.project, &session.ui.instruments);
        let sampler = editor
            .sampler
            .and_then(|t| p.tracks.get(t)?.sampler.as_ref());
        let source = match sampler.map(|s| &s.source) {
            Some(SamplerSource::Custom(name)) => Some(name.clone()),
            _ => None,
        };
        let group = match (&self.shell().read(cx).instruments.zones, sampler) {
            (Some(Ok(zones)), Some(_)) => {
                let at = editor
                    .editor
                    .group
                    .min(zones.groups.len().saturating_sub(1));
                zones.groups.get(at).map(|g| g.name.clone())
            }
            _ => None,
        };
        for ((field, _), text) in self.fields.iter().zip([source, group]) {
            let Some(text) = text else { continue };
            let read = field.read(cx);
            if !read.is_editing() && read.text() != text {
                field.update(cx, |field, cx| field.set_text(&text, cx));
            }
        }
    }
}

fn name_changed(session: &mut Session, which: usize, text: String) {
    let Some(track) = session.ui.instruments.sampler else {
        return;
    };
    edit_sampler(session, Host::Track(track), |sampler, s| {
        if which == 0 {
            if let SamplerSource::Custom(name) = &mut sampler.source {
                *name = text;
            }
            return;
        }
        let Ok(zones) = s.instruments.editor.zones(sampler) else {
            return;
        };
        let mut edited = (*zones).clone();
        let at = s.instruments.editor.group;
        if let Some(group) = edited.groups.get_mut(at) {
            group.name = text;
        }
        if edited != *zones {
            keep(sampler, edited);
        }
    });
}
