/// One line of a menu. `A` is what picking it means to the widget that shows the menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Item<A> {
    /// A line that can be picked: greyed out unless `enabled`, with a check mark when
    /// `checked`.
    Action {
        text: String,
        enabled: bool,
        checked: bool,
        action: A,
    },
    /// A heading: text that cannot be picked ("Recent").
    Label(String),
    Separator,
    Sub {
        text: String,
        enabled: bool,
        items: Vec<Item<A>>,
    },
}

impl<A> Item<A> {
    /// A plain line.
    pub fn action(text: impl Into<String>, action: A) -> Self {
        Item::Action {
            text: text.into(),
            enabled: true,
            checked: false,
            action,
        }
    }

    /// A line with a check mark when `checked`.
    pub fn checked(text: impl Into<String>, checked: bool, action: A) -> Self {
        Item::Action {
            text: text.into(),
            enabled: true,
            checked,
            action,
        }
    }

    /// This line, greyed out unless `enabled`.
    pub fn enabled(mut self, on: bool) -> Self {
        match &mut self {
            Item::Action { enabled, .. } | Item::Sub { enabled, .. } => *enabled = on,
            Item::Label(_) | Item::Separator => {}
        }
        self
    }

    pub fn sub(text: impl Into<String>, items: Vec<Item<A>>) -> Self {
        Item::Sub {
            text: text.into(),
            enabled: true,
            items,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
