//! The figures and sliders of these editors' bars, and their menus.

use gpui::{App, Context, Window};
use prowave_studio::native_popup::Item;
use prowave_studio::session::Session;
use prowave_ui_kit::{Anchoring, Edit, MenuSpec, Taper, Target};

use super::super::choices;
use super::super::{Look, Shell};

/// The law of a zoom slider from 0 (everything fits) to `most` points a second, more of the
/// travel going to the low end.
pub(in crate::shell) fn zoom_taper(most: f32) -> Taper {
    let top = (most + 1.0).ln();
    Taper::mapped(
        move |v| (v.max(0.0) + 1.0).ln() / top,
        move |f| (f.clamp(0.0, 1.0) * top).exp() - 1.0,
    )
}

impl Look<'_> {
    /// The gesture handler of a figure that `apply` sets: a drag is one undo step. A `flex`
    /// figure makes the Flex sound wait until it is let go.
    pub(in crate::shell) fn figure(
        &self,
        flex: bool,
        apply: impl Fn(&mut Session, f32) + 'static,
    ) -> impl Fn(&Edit, &mut Window, &mut App) + 'static {
        let shell = self.shell.clone();
        move |&edit, window, cx| {
            shell.update(cx, |shell, cx| match edit {
                Edit::Begin => {
                    shell.driver.dragging = true;
                    shell.session.ui.flex.editor_dragging |= flex;
                }
                Edit::Change(value) => {
                    apply(&mut shell.session, value);
                    shell.tick(window, cx);
                }
                Edit::End => {
                    shell.driver.dragging = false;
                    if flex {
                        shell.session.ui.flex.editor_dragging = false;
                    }
                    shell.acted(window, cx);
                }
            });
        }
    }
}

impl Shell {
    /// Opens `items` over the pop-up button or under the pull-down button at `target`, and
    /// does `run` with what is picked, as one undo step.
    pub(in crate::shell) fn editor_menu<A: Clone + 'static>(
        &mut self,
        items: Vec<Item<A>>,
        target: Target,
        pop_up: bool,
        run: impl Fn(&mut Session, A) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chosen = items
            .iter()
            .position(|item| matches!(item, Item::Action { checked: true, .. }));
        let anchoring = match pop_up {
            true => Anchoring::Over(target, chosen.unwrap_or(0)),
            false => Anchoring::Below(target),
        };
        let built = choices::studio_menu(items);
        let spec = MenuSpec::new(built.entries.clone(), anchoring);
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(pick) = built.action(id) {
                    run(&mut shell.session, pick);
                    shell.acted(window, cx);
                }
            },
            window,
            cx,
        );
    }
}
