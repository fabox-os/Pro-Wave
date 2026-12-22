//! The two small dialogs several File entries need, drawn like the "save changes?" prompt: a
//! name to type, and a question before something is thrown away.
use crate::i18n::tr;
use egui::{Context, Id, Key};

/// The longest name, in characters, a project, template or alternative can have.
const MAX_NAME: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Reply {
    Ok,
    Cancel,
}

/// `name` without the spaces around it, if it can be the name of a file on every system.
pub(crate) fn valid_name(name: &str) -> Option<String> {
    let name = name.trim();
    let bad = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    let usable = !name.is_empty()
        && name.chars().count() <= MAX_NAME
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains(bad);
    usable.then(|| name.to_string())
}

/// Why [`valid_name`] refused a name, to show under the field.
pub(crate) fn name_help() -> &'static str {
    tr("A name cannot be empty, start with a dot or contain / \\ : * ? \" < > |")
}

/// A window with a name to type. Return or `ok` answers [`Reply::Ok`], Escape or Cancel
/// [`Reply::Cancel`]; `None` while it stays open.
pub(crate) fn name_window(
    ctx: &Context,
    id: &str,
    title: &str,
    name: &mut String,
    ok: &str,
    error: Option<&str>,
) -> Option<Reply> {
    let mut reply = None;
    let modal = egui::Modal::new(Id::unique(("name", id))).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.heading(title);
        ui.add_space(8.0);
        ui.label(tr("Name"));
        let field = ui.text_edit_singleline(name);
        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            reply = Some(Reply::Ok);
        } else if !field.has_focus() && !field.lost_focus() {
            field.request_focus();
        }
        if let Some(error) = error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(ok).clicked() {
                reply = Some(Reply::Ok);
            }
            if ui.button(tr("Cancel")).clicked() {
                reply = Some(Reply::Cancel);
            }
        });
    });
    if modal.should_close() && reply.is_none() {
        reply = Some(Reply::Cancel);
    }
    reply
}

/// A question with a Cancel button and a `confirm` button. Escape cancels.
pub(crate) fn confirm(
    ctx: &Context,
    id: &str,
    question: &str,
    detail: &str,
    confirm: &str,
) -> Option<Reply> {
    let mut reply = None;
    let modal = egui::Modal::new(Id::unique(("confirm", id))).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading("Pro Wave");
        ui.add_space(6.0);
        ui.label(question);
        ui.label(detail);
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(confirm).clicked() {
                reply = Some(Reply::Ok);
            }
            if ui.button(tr("Cancel")).clicked() {
                reply = Some(Reply::Cancel);
            }
        });
    });
    if modal.should_close() && reply.is_none() {
        reply = Some(Reply::Cancel);
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_are_not_file_names_are_refused() {
        assert_eq!(valid_name("  Night Drive 2 "), Some("Night Drive 2".into()));
        assert_eq!(valid_name("Été — démo"), Some("Été — démo".into()));
        for bad in [
            "", "   ", ".hidden", "a/b", "a\\b", "c:", "..", "why?", "ta\tb", "end.",
        ] {
            assert_eq!(valid_name(bad), None, "{bad:?}");
        }
        assert_eq!(valid_name(&"a".repeat(MAX_NAME + 1)), None);
    }
}
