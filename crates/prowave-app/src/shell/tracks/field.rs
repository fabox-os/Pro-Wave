//! A region renamed where its name stands: the Text tool and Rename Region put a field over the
//! name bar; Return or a press elsewhere takes the name, Escape leaves it.

use gpui::{div, AppContext, Context, Div, Entity, ParentElement, Styled, Subscription, Window};
use prowave_studio::tracks_area::tools;
use prowave_ui_kit::{dp, TextField, TextFieldEvent};

use super::geometry::Geo;
use super::Look;
use crate::shell::Shell;

pub(in crate::shell) struct RegionField {
    at: (usize, usize),
    field: Entity<TextField>,
    _events: Subscription,
}

impl Shell {
    /// Puts up or takes down the field as the session asks.
    pub(in crate::shell) fn follow_region_name(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = self.session.ui.tracks.tools.renaming.as_ref();
        let Some((t, r, name)) = asked.map(|(t, r, name)| (*t, *r, name.clone())) else {
            self.tracks.field = None;
            return;
        };
        if self.tracks.field.as_ref().is_some_and(|f| f.at == (t, r)) {
            return;
        }
        let home = self.focus.clone();
        let field = cx.new(|cx| {
            TextField::new("region-name", window, cx)
                .limit(tools::MOST_NAME)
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
                    shell.take_region_name((t, r), Some(text), window, cx);
                }
                TextFieldEvent::Cancel => shell.take_region_name((t, r), None, window, cx),
                TextFieldEvent::Changed(_) => {}
            },
        );
        self.tracks.field = Some(RegionField {
            at: (t, r),
            field,
            _events: events,
        });
        cx.notify();
    }

    /// Takes what the field holds, when one is up.
    pub(super) fn commit_region_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &self.tracks.field {
            let (at, text) = (open.at, open.field.read(cx).text().to_string());
            self.take_region_name(at, Some(&text), window, cx);
        }
    }

    fn take_region_name(
        &mut self,
        at: (usize, usize),
        name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tracks.field.as_ref().is_none_or(|f| f.at != at) {
            return;
        }
        self.tracks.field = None;
        self.session.ui.tracks.tools.renaming = None;
        if let Some(name) = name {
            if tools::rename_region(&mut self.session.project, at, name) {
                self.session.project.song_rev += 1;
            }
        }
        self.acted(window, cx);
    }

    /// The field of the region rename under way.
    pub fn region_name_field(&self) -> Option<&Entity<TextField>> {
        self.tracks.field.as_ref().map(|f| &f.field)
    }
}

/// The field, over the name bar of its region.
pub(super) fn region_field(look: &Look) -> Option<Div> {
    let open = look.tracks.field.as_ref()?;
    let (t, r) = open.at;
    let p = look.project();
    p.tracks.get(t)?.regions.get(r)?;
    let geo = Geo::new(look.session);
    let full = geo.region(p, t, r);
    let v = &look.view().tracks;
    Some(
        div()
            .absolute()
            .left(dp(full.x - v.scroll_x + 2.0))
            .top(dp(full.y - v.scroll_y))
            .w(dp(full.w.clamp(80.0, 240.0)))
            .child(open.field.clone()),
    )
}
