//! A command's refusal, as a plain sentence for Claude and the designer (`CommandError` in
//! LayerThingEngine).

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError {
    pub message: String,
}

impl CommandError {
    pub fn new(message: impl Into<String>) -> CommandError {
        CommandError { message: message.into() }
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

impl From<String> for CommandError {
    fn from(message: String) -> CommandError {
        CommandError { message }
    }
}

impl From<&str> for CommandError {
    fn from(message: &str) -> CommandError {
        CommandError::new(message)
    }
}
