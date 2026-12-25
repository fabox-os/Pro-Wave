//! The place a view keeps its open menu: one at a time, drawn wherever the view puts it.

use std::rc::Rc;

use gpui::{
    div, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window,
};

use super::popup::{MenuEvent, MenuSpec, PopupMenu};

/// What is told which entry was chosen.
pub(crate) type OnPick = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

/// Holds the pop-up or context menu a view has open.
#[derive(Default)]
pub struct MenuHost {
    open: Option<(Entity<PopupMenu>, Subscription)>,
}

impl MenuHost {
    /// Opens a menu, closing the one that is open. `on_pick` is told what was chosen, once the
    /// focus is back where it was.
    pub fn show(
        &mut self,
        spec: MenuSpec,
        on_pick: impl Fn(SharedString, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close(window, cx);
        let on_pick: OnPick = Rc::new(on_pick);
        // macOS shows it with a menu of its own, when the program asks for that.
        #[cfg(target_os = "macos")]
        if super::system::show(&spec, on_pick.clone(), window, cx) {
            return;
        }
        let menu = cx.new(|cx| PopupMenu::open(spec, window, cx));
        let subscription = cx.subscribe_in(&menu, window, move |host, _, event, window, cx| {
            match event {
                MenuEvent::Picked(id) => {
                    let (id, on_pick) = (id.clone(), on_pick.clone());
                    window.defer(cx, move |window, cx| on_pick(id, window, cx));
                }
                MenuEvent::Closed => {}
                MenuEvent::Move(_) => return,
            }
            host.open = None;
            cx.notify();
        });
        self.open = Some((menu, subscription));
        cx.notify();
    }

    /// Closes the open menu, if any.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((menu, _subscription)) = self.open.take() {
            menu.update(cx, |menu, cx| menu.close(window, cx));
            cx.notify();
        }
    }

    /// The open menu.
    pub fn menu(&self) -> Option<&Entity<PopupMenu>> {
        self.open.as_ref().map(|(menu, _)| menu)
    }
}

impl Render for MenuHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_0()
            .children(self.menu().cloned())
    }
}
