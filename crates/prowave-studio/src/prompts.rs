//! What the interfaces' two small dialogs share: the rules of a name to type.
use crate::i18n::tr;

/// The answer to a small question: its confirming button, or Cancel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reply {
    Ok,
    Cancel,
}

/// The longest name, in characters, a project, template or alternative can have.
pub const MAX_NAME: usize = 100;

/// `name` without the spaces around it, if it can be the name of a file on every system.
pub fn valid_name(name: &str) -> Option<String> {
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
pub fn name_help() -> &'static str {
    tr("A name cannot be empty, start with a dot or contain / \\ : * ? \" < > |")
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
