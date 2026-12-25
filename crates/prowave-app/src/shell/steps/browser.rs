//! The Pattern Browser: the factory patterns, and the user's patterns and templates.

use gpui::{
    div, Div, InteractiveElement, IntoElement, MouseButton, ParentElement, Stateful,
    StatefulInteractiveElement, Styled,
};
use prowave_document::i18n::tr;
use prowave_document::pattern::PatternParams;
use prowave_studio::native_popup::Item;
use prowave_studio::step_editor::{edit, library};
use prowave_ui_kit::{dp, Button, ButtonLook, DpStyled};

use super::super::choices::{self, say};
use super::super::Look;
use super::{name_of, shown, view_of, Content};
use crate::shell::editors::Surface;

/// Its width, as in the egui app.
const WIDTH: f32 = 170.0;

pub(super) fn list(look: &Look, surface: Surface) -> Stateful<Div> {
    let t = look.theme;
    let view = view_of(look.view(), surface);
    let id = name_of(surface, "pattern-browser");
    let title = |text: &'static str| div().px(dp(6.0)).pt(dp(6.0)).child(text);
    let entry = |name: String, key: String, pattern: PatternParams| {
        let pick = look.act(move |session| {
            let (p, s) = (&mut session.project, &session.ui);
            if let Some(Content::Pattern(t, r)) = shown(p, s, surface) {
                edit::commit(p, (t, r), pattern.clone());
            }
        });
        Button::new(gpui::SharedString::from(key))
            .look(ButtonLook::Plain)
            .text(name)
            .height(20.0)
            .min_width(24.0)
            .on_click(pick)
    };
    let mut rows: Vec<gpui::AnyElement> = vec![title(tr("Factory Patterns")).into_any_element()];
    for (i, e) in library::factory().into_iter().enumerate() {
        let key = format!("{id}-factory-{i}");
        rows.push(
            div()
                .flex()
                .child(entry(e.name, key, e.pattern))
                .into_any_element(),
        );
    }
    let saved = view.library.loaded();
    for (heading, templates) in [(tr("My Patterns"), false), (tr("My Templates"), true)] {
        rows.push(title(heading).into_any_element());
        for (i, e) in saved.iter().enumerate() {
            if e.is_template() != templates {
                continue;
            }
            let key = format!("{id}-saved-{i}");
            let (shell, name) = (look.shell.clone(), e.name.clone());
            rows.push(
                div()
                    .flex()
                    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                        let name = name.clone();
                        let at = event.position;
                        shell.update(cx, |shell, cx| {
                            let menu = choices::studio_menu(vec![Item::action(tr("Delete"), ())]);
                            shell.show_at(
                                menu,
                                at,
                                move |shell, (), _, _| {
                                    let s = &mut shell.session.ui;
                                    super::on_surface(s, surface, |s| {
                                        // A file that cannot be written keeps the entry
                                        // next time.
                                        let _ = s.steps.library.remove(&name);
                                    });
                                },
                                window,
                                cx,
                            );
                        });
                    })
                    .child(entry(e.name.clone(), key, e.pattern.clone()))
                    .into_any_element(),
            );
        }
    }
    if saved.is_empty() {
        rows.push(
            div()
                .px(dp(6.0))
                .text_color(t.text_dim)
                .child(say("Nothing saved yet"))
                .into_any_element(),
        );
    }
    let selector = id.clone();
    div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(WIDTH))
        .min_h_0()
        .overflow_y_scroll()
        .bg(t.toolbar)
        .border_r_dp(1.0)
        .border_color(t.split)
        .pb(dp(6.0))
        .children(rows)
}
