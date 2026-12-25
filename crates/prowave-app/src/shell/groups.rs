//! Mix > Edit Groups…: every mix group, its name, what it links and how many tracks it has.

use gpui::{
    div, App, AppContext, Context, Div, Entity, ParentElement, Styled, Subscription, Window,
};
use prowave_document::i18n::trf;
use prowave_document::model::{MixGroup, MAX_GROUPS};
use prowave_ui_kit::{
    dp, scroll_area, Button, ButtonLook, Icon, ScrollAxes, TextField, TextFieldEvent,
};

use super::choices::say;
use super::panel_view::ShellPanel;
use super::Look;

/// The most characters of a group's name.
const MAX_NAME: usize = 64;
const NAME_W: f32 = 150.0;
const LINK_W: f32 = 52.0;

/// A thing a group links: its column, the id of its box and the field.
type Link = (&'static str, &'static str, fn(&mut MixGroup) -> &mut bool);

const LINKS: [Link; 4] = [
    ("Volume", "group-volume", |g| &mut g.volume),
    ("Pan", "group-pan", |g| &mut g.pan),
    ("Mute", "group-mute", |g| &mut g.mute),
    ("Solo", "group-solo", |g| &mut g.solo),
];

impl ShellPanel {
    /// Keeps one name field for each group, showing its name.
    pub(super) fn follow_groups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let names: Vec<String> = {
            let shell = self.shell().read(cx);
            let groups = &shell.session().project.groups;
            groups.iter().map(|g| g.name.clone()).collect()
        };
        self.fields.truncate(names.len());
        for i in self.fields.len()..names.len() {
            let field =
                cx.new(|cx| TextField::new(format!("group-name-{i}"), window, cx).limit(MAX_NAME));
            let events = cx.subscribe_in(&field, window, move |panel, _, event, window, cx| {
                let (text, done) = match event {
                    TextFieldEvent::Changed(text) => (text.to_string(), false),
                    TextFieldEvent::Commit { text, .. } => (text.to_string(), true),
                    TextFieldEvent::Cancel => return,
                };
                panel.shell().update(cx, |shell, cx| {
                    if let Some(group) = shell.session.project.groups.get_mut(i) {
                        group.name = text;
                    }
                    // A burst of typing is one undo step.
                    if done {
                        shell.acted(window, cx);
                    } else {
                        shell.settle(window, cx);
                    }
                });
            });
            self.fields.push((field, events));
        }
        for ((field, _), name) in self.fields.iter().zip(names) {
            let read = field.read(cx);
            if !read.is_editing() && read.text() != name {
                field.update(cx, |field, cx| field.set_text(&name, cx));
            }
        }
    }
}

fn cell(width: f32) -> Div {
    div().flex().flex_shrink_0().items_center().w(dp(width))
}

pub(super) fn content(look: &Look, fields: &[(Entity<TextField>, Subscription)], cx: &App) -> Div {
    let p = look.project();
    let row = || {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(dp(8.0))
            .h(dp(24.0))
    };
    let mut list = div().flex().flex_col();
    if p.groups.is_empty() {
        list = list.child(say("No groups yet"));
    } else {
        let head = LINKS
            .iter()
            .fold(row().child(cell(56.0)).child(cell(NAME_W)), |head, link| {
                head.child(cell(LINK_W).child(say(link.0)))
            })
            .child(cell(44.0).child(say("Tracks")));
        list = list.child(head);
    }
    for (i, group) in p.groups.iter().enumerate() {
        let mut line = row()
            .child(cell(56.0).child(trf("Group {}", &[&(i + 1)])))
            .child(cell(NAME_W).children(fields.get(i).map(|(field, _)| field.clone())));
        for (name, id, field) in LINKS {
            let mut copy = group.clone();
            let on = *field(&mut copy);
            let button = Button::new(gpui::SharedString::from(format!("{id}-{i}")))
                .look(ButtonLook::Field)
                .width(13.0)
                .height(13.0)
                .label(say(name))
                .lit(look.theme.button_on);
            let button = if on {
                button.icon(Icon::Check, 10.0)
            } else {
                button
            };
            line = line.child(cell(LINK_W).child(look.toggle(button, on, move |s, on| {
                if let Some(group) = s.project.groups.get_mut(i) {
                    *field(group) = on;
                }
            })));
        }
        let members = p.tracks.iter().filter(|t| t.group == Some(i)).count();
        let delete = Button::new(gpui::SharedString::from(format!("group-delete-{i}")))
            .text(say("Delete Group"))
            .width(100.0)
            .on_click(look.act(move |s| s.project.delete_group(i)));
        list = list.child(
            line.child(cell(44.0).child(members.to_string()))
                .child(delete),
        );
    }
    let add = Button::new("group-new")
        .text(say("New Group"))
        .width(100.0)
        .disabled(p.groups.len() >= MAX_GROUPS)
        .on_click(look.act(|s| {
            let n = s.project.groups.len() + 1;
            s.project.add_group(&trf("Group {}", &[&n]));
        }));
    div()
        .flex()
        .flex_col()
        .size_full()
        .gap(dp(8.0))
        .p(dp(10.0))
        .child(div().flex_1().min_h_0().child(scroll_area(
            "groups",
            &look.scrolls.mappings,
            ScrollAxes::Both,
            list,
            cx,
        )))
        .child(div().flex().child(add))
}
