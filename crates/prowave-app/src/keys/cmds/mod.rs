//! The key commands that are not menu entries, one module for each area.
use super::command::{Action, Command, DefaultKey, Scope};
use crate::keys::{Key, Modifiers};
use crate::model::Project;
use crate::UiState;

mod audio;
mod audio_file;
mod automation;
mod common;
mod drum_pads;
mod events;
mod live;
pub(crate) mod markers;
mod marquee;
mod marquee_ops;
pub(crate) mod memory;
mod mixer;
mod mixer_parts;
pub(crate) mod naming;
pub(crate) mod navigate;
pub(crate) mod nudge;
mod piano;
mod project_audio;
mod quick_sampler;
mod region_edits;
mod region_stretch;
mod regions;
mod sampler;
mod score;
mod score_notation;
pub(crate) mod screensets;
mod select;
mod smart_tempo;
pub(crate) mod step_input;
mod step_lanes;
mod step_rows;
mod step_values;
mod steps;
mod takes;
mod tools;
mod track_views;
mod tracks;
mod transform;
mod transport;
mod views;
mod views_extra;

/// What a command does.
type Run = fn(&mut Project, &mut UiState);

/// Fills one section of the command list.
pub(super) struct Reg<'a> {
    out: &'a mut Vec<Command>,
    group: &'static str,
    scope: Scope,
}

impl<'a> Reg<'a> {
    pub fn new(out: &'a mut Vec<Command>, group: &'static str, scope: Scope) -> Self {
        Self { out, group, scope }
    }

    fn push(&mut self, id: &'static str, title: &'static str, action: Action) -> &mut Self {
        self.out.push(Command {
            id,
            title,
            group: self.group,
            submenu: None,
            scope: self.scope,
            action,
            repeats: false,
            in_text: false,
            in_dialogs: false,
            arg: None,
            keys: [None; 2],
        });
        self
    }

    /// A command.
    pub fn cmd(&mut self, id: &'static str, title: &'static str, run: Run) -> &mut Self {
        self.push(id, title, Action::Run(run))
    }

    /// A command that runs with `arg`, for a family with a title of its own for each.
    pub fn arg(
        &mut self,
        id: &'static str,
        title: &'static str,
        run: fn(&mut Project, &mut UiState, u16),
        arg: u16,
    ) -> &mut Self {
        self.push(id, title, Action::Arg(run, arg))
    }

    /// The commands `<prefix><n>` for each `n`, named by `title` with `{}` filled by `label(n)`.
    pub fn numbered(
        &mut self,
        prefix: &str,
        title: &'static str,
        numbers: impl IntoIterator<Item = u16>,
        label: impl Fn(u16) -> String,
        run: fn(&mut Project, &mut UiState, u16),
    ) -> &mut Self {
        for n in numbers {
            // The list is built once and lives as long as the program.
            let id = Box::leak(format!("{prefix}{n}").into_boxed_str());
            let arg: &'static str = Box::leak(label(n).into_boxed_str());
            self.push(id, title, Action::Arg(run, n));
            if let Some(c) = self.out.last_mut() {
                c.arg = Some(arg);
            }
        }
        self
    }

    /// Holding the key of the last command down runs it again.
    pub fn repeats(&mut self) -> &mut Self {
        if let Some(c) = self.out.last_mut() {
            c.repeats = true;
        }
        self
    }

    fn give(&mut self, modifiers: Modifiers, key: Key, mac_only: bool) -> &mut Self {
        if let Some(c) = self.out.last_mut() {
            if let Some(slot) = c.keys.iter_mut().find(|k| k.is_none()) {
                *slot = Some(DefaultKey {
                    modifiers,
                    key,
                    mac_only,
                });
            }
        }
        self
    }

    /// Logic's key for the last command (or the `n`th numbered one before the end).
    pub fn key(&mut self, modifiers: Modifiers, key: Key) -> &mut Self {
        self.give(modifiers, key, false)
    }

    /// Logic's key for the last command where it uses Control, which only a Mac has apart from
    /// Command.
    pub fn mac_key(&mut self, modifiers: Modifiers, key: Key) -> &mut Self {
        self.give(modifiers, key, true)
    }

    /// Gives the numbered commands just made these keys, in order.
    pub fn keys_for_last(&mut self, keys: &[(Modifiers, Key)]) -> &mut Self {
        let start = self.out.len().saturating_sub(keys.len());
        for (c, &(modifiers, key)) in self.out[start..].iter_mut().zip(keys) {
            c.keys[0] = Some(DefaultKey {
                modifiers,
                key,
                mac_only: modifiers.ctrl,
            });
        }
        self
    }
}

/// Every command of these modules.
pub(super) fn all(out: &mut Vec<Command>) {
    transport::add(out);
    markers::add(out);
    marquee::add(out);
    nudge::add(out);
    regions::add(out);
    takes::add(out);
    tracks::add(out);
    track_views::add(out);
    select::add(out);
    mixer::add(out);
    mixer_parts::add(out);
    views_extra::add(out);
    automation::add(out);
    views::add(out);
    tools::add(out);
    piano::add(out);
    events::add(out);
    steps::add(out);
    score::add(out);
    score_notation::add(out);
    audio::add(out);
    audio_file::add(out);
    project_audio::add(out);
    transform::add(out);
    drum_pads::add(out);
    sampler::add(out);
    quick_sampler::add(out);
    smart_tempo::add(out);
    navigate::add(out);
    region_edits::add(out);
    step_lanes::add(out);
    step_input::add(out);
    live::add(out);
    screensets::add(out);
}
