//! The key commands that are not menu entries, one module for each area.
use super::command::Action;
use super::command::Command;
use super::command::DefaultKey;
use super::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::ViewState;

pub mod audio;

pub mod audio_file;

pub mod automation;

pub mod common;

pub mod drum_pads;

pub mod events;

pub mod live;

pub mod markers;

pub mod marquee;

pub mod marquee_ops;

pub mod memory;

pub mod mixer;

pub mod mixer_parts;

pub mod naming;

pub mod navigate;

pub mod nudge;

pub mod piano;

pub mod project_audio;

pub mod quick_sampler;

pub mod region_edits;

pub mod region_stretch;

pub mod regions;

pub mod sampler;

pub mod score;

pub mod score_notation;

pub mod screensets;

pub mod select;

pub mod smart_tempo;

pub mod step_input;

pub mod step_lanes;

pub mod step_rows;

pub mod step_values;

pub mod steps;

pub mod takes;

pub mod tools;

pub mod track_views;

pub mod tracks;

pub mod transform;

pub mod transport;

pub mod views;

pub mod views_extra;

/// What a command does.
type Run = fn(&mut Project, &mut ViewState);

/// Fills one section of the command list.
pub struct Reg<'a> {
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
        run: fn(&mut Project, &mut ViewState, u16),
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
        run: fn(&mut Project, &mut ViewState, u16),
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
pub fn all(out: &mut Vec<Command>) {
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
