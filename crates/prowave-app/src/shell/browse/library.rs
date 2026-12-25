//! The Library, as Logic's: the selected track's icon and name, Search Sounds, the categories
//! with the patches beside them, and Revert, Delete and Save…. A click on a patch puts it on
//! the selected track.

use std::rc::Rc;

use gpui::{
    div, AnyElement, App, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, UniformListScrollHandle,
    Window,
};
use prowave_document::i18n::tr;
use prowave_document::track_icons::track_icon;
use prowave_studio::library::actions::{ask_delete, ask_save, deletable, load_hit};
use prowave_studio::library::{load, user, Hit, LibraryView, CATEGORIES};
use prowave_ui_kit::{dp, icon, virtual_list, Button, DpStyled, Icon, Metrics, Theme};

use super::rows::{self, cut};
use crate::shell::choices::say;
use crate::shell::tracks::icons;
use crate::shell::{Look, Shell};

/// The side of the selected track's icon.
const ICON: f32 = 84.0;

/// What the two columns list, worked out after each tick.
#[derive(Default)]
pub(in crate::shell) struct Lists {
    categories: Rc<Vec<SharedString>>,
    chosen: Option<usize>,
    patches: Rc<Vec<(Hit, SharedString)>>,
    /// The row of the patch that was loaded.
    loaded: Option<usize>,
    /// The patches are what a search found, over every category.
    searching: bool,
    can_delete: bool,
    left: UniformListScrollHandle,
    right: UniformListScrollHandle,
}

impl Lists {
    pub(super) fn refresh(&mut self, v: &mut LibraryView) {
        if self.categories.len() != CATEGORIES.len()
            || self
                .categories
                .first()
                .is_some_and(|c| c != tr(CATEGORIES[0].name))
        {
            self.categories = Rc::new(CATEGORIES.iter().map(|c| say(c.name)).collect());
        }
        let query = v.search.trim().to_lowercase();
        let searching = !query.is_empty();
        let chosen = v.category.filter(|&c| c < CATEGORIES.len());
        let hits = match (searching, chosen) {
            (true, _) => v.search_hits(&query),
            (false, Some(c)) => v.patches_of(c),
            (false, None) => Vec::new(),
        };
        let patches: Vec<(Hit, SharedString)> = hits
            .into_iter()
            .map(|hit| {
                let name = v.name_of(&hit);
                (hit, name.into())
            })
            .collect();
        // Another category, or another search, starts at its top.
        if chosen != self.chosen || searching != self.searching {
            self.right.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.loaded = patches.iter().position(|(hit, _)| v.is_loaded(hit));
        self.patches = Rc::new(patches);
        (self.chosen, self.searching) = (chosen, searching);
        self.can_delete = deletable(v).is_some();
    }
}

impl Shell {
    fn open_category(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let v = &mut self.session.ui.library;
        v.category = if v.category == Some(at) {
            None
        } else {
            Some(at)
        };
        self.acted(window, cx);
    }

    /// Loads a patch onto the selected track: one undo step.
    fn load_patch(&mut self, hit: &Hit, window: &mut Window, cx: &mut Context<Self>) {
        let waker = self.waker();
        let session = &mut self.session;
        load_hit(&mut session.project, &mut session.ui, hit, &waker);
        self.acted(window, cx);
    }

    /// The patches the Library's right column shows (tests).
    pub fn shown_patches(&self) -> Vec<SharedString> {
        self.browse
            .library
            .patches
            .iter()
            .map(|(_, name)| name.clone())
            .collect()
    }
}

fn head(look: &Look) -> Div {
    let t = look.theme;
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap(dp(8.0))
        .h(dp(28.0))
        .text_size(dp(13.0))
        .child(say("Library"))
        .child(div().text_color(t.text_dim).child(say("All Sounds")))
        .child(icon(Icon::ChevronUpDown, 10.0, t.text_dim))
}

/// The selected track's icon and name.
fn track(look: &Look) -> Div {
    let p = look.project();
    let shown = p.tracks.get(p.selected_track);
    let name: SharedString = shown.map_or_else(Default::default, |t| t.name.clone().into());
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .gap(dp(6.0))
        .pb(dp(8.0))
        .child(
            div()
                .size(dp(ICON))
                .children(shown.map(|t| icons::icon(track_icon(t), ICON))),
        )
        .child(
            div()
                .debug_selector(|| "library-track".to_string())
                .w_full()
                .px(dp(10.0))
                .flex()
                .justify_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(dp(12.5))
                .child(name),
        )
}

fn category_row(
    shell: &Entity<Shell>,
    i: usize,
    name: SharedString,
    chosen: bool,
    cx: &App,
) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let h = cx.global::<Metrics>().library_row_h;
    let shell = shell.clone();
    rows::row(
        ("category", i),
        format!("category:{i}"),
        h,
        chosen.then_some(theme.browser_picked),
        theme,
    )
    .child(cut(name))
    .child(icon(Icon::ChevronRight, 9.0, theme.text_dim))
    .on_click(move |_, window, cx| {
        shell.update(cx, |shell, cx| shell.open_category(i, window, cx));
    })
    .into_any_element()
}

fn patch_row(
    shell: &Entity<Shell>,
    i: usize,
    (hit, name): (Hit, SharedString),
    loaded: bool,
    cx: &App,
) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let h = cx.global::<Metrics>().library_row_h;
    let shell = shell.clone();
    rows::row(
        ("patch", i),
        format!("patch:{i}"),
        h,
        loaded.then_some(theme.browser_picked),
        theme,
    )
    .child(cut(name))
    .on_click(move |_, window, cx| {
        let hit = hit.clone();
        shell.update(cx, |shell, cx| shell.load_patch(&hit, window, cx));
    })
    .into_any_element()
}

/// The categories, with the patches of the chosen one beside them; or what a search found.
fn columns(look: &Look, lists: &Lists) -> Div {
    let t = look.theme;
    let column = || div().flex_1().min_w_0().h_full();
    let patches = |lists: &Lists| {
        let (shown, loaded) = (lists.patches.clone(), lists.loaded);
        let shell = look.shell.clone();
        virtual_list(
            "library-patches",
            shown.len(),
            &lists.right,
            move |range, _, cx| {
                range
                    .filter_map(|i| {
                        let one = shown.get(i)?.clone();
                        Some(patch_row(&shell, i, one, loaded == Some(i), cx))
                    })
                    .collect()
            },
        )
    };
    let holder = div().flex().flex_1().min_h_0().bg(t.browser_list);
    if lists.searching {
        if lists.patches.is_empty() {
            return holder.child(column().child(rows::message(&t, "No results")));
        }
        return holder.child(column().child(patches(lists)));
    }
    let (names, chosen) = (lists.categories.clone(), lists.chosen);
    let shell = look.shell.clone();
    let left = virtual_list(
        "library-categories",
        names.len(),
        &lists.left,
        move |range, _, cx| {
            range
                .filter_map(|i| {
                    let name = names.get(i)?.clone();
                    Some(category_row(&shell, i, name, chosen == Some(i), cx))
                })
                .collect()
        },
    );
    holder.child(column().child(left)).children(chosen.map(|_| {
        column()
            .border_l_dp(1.0)
            .border_color(t.browser_head)
            .child(patches(lists))
    }))
}

fn footer(look: &Look, lists: &Lists) -> Div {
    let t = look.theme;
    let button = |id: &'static str, text: &'static str, enabled: bool| {
        Button::new(id)
            .text(tr(text))
            .min_width(60.0)
            .height(19.0)
            .disabled(!enabled)
    };
    let revert = button(
        "library-revert",
        "Revert",
        look.view().library.saved.is_some(),
    )
    .on_click(look.act(|s| load::revert(&mut s.project, &mut s.ui.library)));
    let delete = button("library-delete", "Delete", lists.can_delete)
        .on_click(look.act(|s| ask_delete(&mut s.ui.library)));
    let save = button("library-save", "Save…", user::can_save(look.project()))
        .on_click(look.act(|s| ask_save(&s.project, &mut s.ui.library)));
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(32.0))
        .px(dp(8.0))
        .bg(t.browser_bar)
        .border_t_dp(1.0)
        .border_color(t.split)
        .child(revert)
        .child(div().flex_1())
        .child(delete)
        .child(save)
}

pub(in crate::shell) fn library(look: &Look, state: &super::State) -> Div {
    rows::pane(look, look.m.library_w)
        .debug_selector(|| "library".to_string())
        .border_r_dp(1.0)
        .child(head(look))
        .child(track(look))
        .children(state.library_search.as_ref().map(|f| {
            div()
                .flex_shrink_0()
                .px(dp(6.0))
                .pb(dp(8.0))
                .child(rows::search(&f.field, &look.theme, look.m.search_h))
        }))
        .child(columns(look, &state.library))
        .child(footer(look, &state.library))
}
