//! A text field as a code editor: Tab indents, Shift-Tab takes a level away, Escape leaves.

mod field_support;

use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled};
use gpui::{FocusHandle, InteractiveElement, TestAppContext, Window};
use prowave_ui_kit::TextField;

struct Owner {
    field: Entity<TextField>,
    home: FocusHandle,
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div()
            .size_full()
            .track_focus(&self.home)
            .text_size(gpui::px(12.0))
            .line_height(gpui::px(16.0))
            .child(
                gpui::div()
                    .w(gpui::px(300.0))
                    .h(gpui::px(120.0))
                    .child(self.field.clone()),
            )
    }
}

#[gpui::test]
fn tab_indents_and_shift_tab_takes_a_level_away(cx: &mut TestAppContext) {
    cx.update(prowave_ui_kit::init);
    let (owner, cx) = cx.add_window_view(|window, cx| {
        let home = cx.focus_handle();
        window.focus(&home, cx);
        let field = cx.new(|cx| TextField::new("code", window, cx).code().home(home.clone()));
        Owner { field, home }
    });
    cx.update(|window, _| window.activate_window());
    let field = owner.read_with(cx, |owner, _| owner.field.clone());
    field.update_in(cx, |field, window, cx| {
        field.set_text("if x {\n}", cx);
        field.focus(window, cx);
    });
    let text =
        |cx: &mut gpui::VisualTestContext| field.read_with(cx, |field, _| field.text().to_string());
    cx.simulate_keystrokes("up end enter tab tab");
    assert_eq!(text(cx), "if x {\n\t\t\n}");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(text(cx), "if x {\n\t\n}");
    // Four spaces are a level too, and a line with none keeps its text.
    cx.simulate_keystrokes("shift-tab shift-tab");
    cx.simulate_input("      y");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(text(cx), "if x {\n  y\n}");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(text(cx), "if x {\n  y\n}");
    // Undo takes the indent back.
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    assert_eq!(text(cx), "if x {\n      y\n}");
    // Escape leaves the field and keeps the text.
    cx.simulate_keystrokes("escape");
    assert_eq!(text(cx), "if x {\n      y\n}");
    let left = owner.update_in(cx, |owner, window, _| owner.home.is_focused(window));
    assert!(left);
}
