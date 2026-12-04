//! Who made an edit (`EditOrigin` in LayerThing's CanvasModel.swift).

use std::fmt;

/// The designer at the controls, or Claude through a command. Undo names Claude's edits, and the
/// designer's held dials make Claude's sets wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EditOrigin {
    Designer,
    Claude,
}

impl EditOrigin {
    /// The undo step's name: the action itself for the designer, `"<Action> by Claude"` for Claude
    /// ("Add Canvas by Claude"; never "Claude: ..." or "Claude's ...").
    pub fn undo_name(self, action: &str) -> String {
        match self {
            EditOrigin::Designer => action.to_string(),
            EditOrigin::Claude => format!("{action} by Claude"),
        }
    }

    /// `"designer"` or `"claude"`, as `activity.list` writes `who`.
    pub fn as_str(self) -> &'static str {
        match self {
            EditOrigin::Designer => "designer",
            EditOrigin::Claude => "claude",
        }
    }

    /// The words hosts send: `designer` / `claude`, and the web studio's `human` / `ai`.
    pub fn parse(text: &str) -> Option<EditOrigin> {
        match text {
            "designer" | "human" => Some(EditOrigin::Designer),
            "claude" | "ai" => Some(EditOrigin::Claude),
            _ => None,
        }
    }
}

impl fmt::Display for EditOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_is_named_after_the_action() {
        assert_eq!(EditOrigin::Claude.undo_name("Add Canvas"), "Add Canvas by Claude");
        assert_eq!(EditOrigin::Designer.undo_name("Add Canvas"), "Add Canvas");
        assert_eq!(EditOrigin::parse("human"), Some(EditOrigin::Designer));
        assert_eq!(EditOrigin::parse("claude"), Some(EditOrigin::Claude));
        assert_eq!(EditOrigin::parse("someone"), None);
    }
}
