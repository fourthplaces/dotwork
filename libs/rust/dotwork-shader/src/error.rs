//! The one error type this crate returns, with the LayerThing sentences where `MetalSource.swift` has one.

use std::fmt;
use std::path::PathBuf;

use serde_json::{json, Map, Value};

/// A compiler message pinned to a place in one of the files that went into the shader. The place is
/// always in the file the author wrote, never a line of the combined source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    /// The label of the file: a spice or lib path, the module's entry, or `<generated host prelude>`.
    pub file: Option<String>,
    /// 1-based line in `file`.
    pub line: Option<u32>,
    /// 1-based column, in characters.
    pub column: Option<u32>,
    /// The compiler's full report on the combined source, for a log.
    pub detail: Option<String>,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>) -> Diagnostic {
        Diagnostic { message: message.into(), file: None, line: None, column: None, detail: None }
    }

    /// `file:line:col: error: message`, the form editors and terminals link.
    pub fn headline(&self) -> String {
        match (&self.file, self.line, self.column) {
            (Some(file), Some(line), Some(column)) => format!("{file}:{line}:{column}: error: {}", self.message),
            (Some(file), Some(line), None) => format!("{file}:{line}: error: {}", self.message),
            (Some(file), None, _) => format!("{file}: error: {}", self.message),
            (None, _, _) => format!("error: {}", self.message),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut fields = Map::new();
        fields.insert("message".into(), Value::from(self.message.clone()));
        if let Some(file) = &self.file {
            fields.insert("file".into(), Value::from(file.clone()));
        }
        if let Some(line) = self.line {
            fields.insert("line".into(), Value::from(line));
        }
        if let Some(column) = self.column {
            fields.insert("column".into(), Value::from(column));
        }
        if let Some(detail) = &self.detail {
            fields.insert("detail".into(), Value::from(detail.clone()));
        }
        Value::Object(fields)
    }
}

/// Why a spice or lib name was refused before any file was looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpiceNameProblem {
    /// A `..` path step: it would reach outside the look's and the shared spice folders.
    DotDot,
    /// Starts with `/`: a spice is named, not pathed.
    Absolute,
    Empty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShaderError {
    /// JSON input without the shape this needs (a look without `outputs`, a param without `id`).
    Input(String),
    /// The look has no output of this kind.
    NoOutput { kind: String },
    SpiceName { name: String, problem: SpiceNameProblem },
    /// No file for a spice (Metal) or lib (WGSL). `local` is `None` when no look or module folder was
    /// given; `shared` is `None` when no spice drawer was given.
    SpiceMissing { name: String, local: Option<PathBuf>, shared: Option<PathBuf> },
    /// A WGSL lib in a namespace this build can't link (`std::` was the old `rm_shader` built-ins).
    LibNamespace { lib: String, reason: String },
    /// An output or target entry that isn't a path inside the look or module folder.
    EntryPath { entry: String, reason: String },
    /// `what` is "Metal entry file" or "WGSL entry file".
    ReadEntry { path: PathBuf, what: String },
    Io { path: PathBuf, message: String },
    /// The manifest's params or inputs can't be laid out the way the host binds them.
    Layout(String),
    /// A kernel the host prelude can't be put around.
    Kernel(String),
    /// naga couldn't parse the WGSL.
    Parse(Diagnostic),
    /// naga parsed the WGSL but it isn't valid.
    Validation(Diagnostic),
    /// Valid WGSL whose resources or entry points don't match what the host binds.
    HostContract(Vec<String>),
    /// naga couldn't write a target, or what it wrote fails the target's checks. `target` is
    /// `metal_msl`, `glsl_es300` or `spirv`.
    Backend { target: String, entry_point: String, message: String },
}

impl ShaderError {
    /// A stable word for each case, for JSON and for tests.
    pub fn kind(&self) -> &'static str {
        match self {
            ShaderError::Input(_) => "input",
            ShaderError::NoOutput { .. } => "no_output",
            ShaderError::SpiceName { .. } => "spice_name",
            ShaderError::SpiceMissing { .. } => "spice_missing",
            ShaderError::LibNamespace { .. } => "lib_namespace",
            ShaderError::EntryPath { .. } => "entry_path",
            ShaderError::ReadEntry { .. } => "read_entry",
            ShaderError::Io { .. } => "io",
            ShaderError::Layout(_) => "layout",
            ShaderError::Kernel(_) => "kernel",
            ShaderError::Parse(_) => "parse",
            ShaderError::Validation(_) => "validation",
            ShaderError::HostContract(_) => "host_contract",
            ShaderError::Backend { .. } => "backend",
        }
    }

    /// The diagnostic of a parse or validation error.
    pub fn diagnostic(&self) -> Option<&Diagnostic> {
        match self {
            ShaderError::Parse(diagnostic) | ShaderError::Validation(diagnostic) => Some(diagnostic),
            _ => None,
        }
    }

    /// `{ "kind", "message" }`, plus `diagnostic` or `problems` when there are any.
    pub fn to_json(&self) -> Value {
        let mut value = json!({ "kind": self.kind(), "message": self.to_string() });
        if let Some(diagnostic) = self.diagnostic() {
            value["diagnostic"] = diagnostic.to_json();
        }
        if let ShaderError::HostContract(problems) = self {
            value["problems"] = Value::from(problems.clone());
        }
        value
    }
}

impl fmt::Display for ShaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShaderError::Input(message) | ShaderError::Layout(message) | ShaderError::Kernel(message) => {
                f.write_str(message)
            }
            ShaderError::NoOutput { kind } => write!(f, "The look has no \"{kind}\" output."),
            ShaderError::SpiceName { name, problem } => match problem {
                SpiceNameProblem::DotDot => write!(f, "Spice names can't contain \"..\": \"{name}\"."),
                SpiceNameProblem::Absolute => write!(f, "Spice names can't start with \"/\": \"{name}\"."),
                SpiceNameProblem::Empty => f.write_str("A spice name is empty."),
            },
            ShaderError::SpiceMissing { name, local, shared } => match (local, shared) {
                (Some(local), Some(shared)) => {
                    write!(f, "No spice \"{name}\": looked for {} or {}.", local.display(), shared.display())
                }
                (Some(local), None) => {
                    write!(f, "No spice \"{name}\": looked for {} (no spice drawer given).", local.display())
                }
                (None, Some(shared)) => write!(f, "No spice \"{name}\": looked for {}.", shared.display()),
                (None, None) => write!(f, "No spice \"{name}\": no look folder or spice drawer given."),
            },
            ShaderError::LibNamespace { lib, reason } => write!(f, "Can't link \"{lib}\": {reason}"),
            ShaderError::EntryPath { entry, reason } => write!(f, "The entry \"{entry}\" {reason}"),
            ShaderError::ReadEntry { path, what } => write!(f, "Couldn't read the {what} {}.", path.display()),
            ShaderError::Io { path, message } => write!(f, "{}: {message}", path.display()),
            ShaderError::Parse(diagnostic) | ShaderError::Validation(diagnostic) => {
                f.write_str(&diagnostic.headline())
            }
            ShaderError::HostContract(problems) => {
                f.write_str("The shader doesn't match the resources the host binds:")?;
                for problem in problems {
                    write!(f, "\n- {problem}")?;
                }
                Ok(())
            }
            ShaderError::Backend { target, entry_point, message } => {
                write!(f, "Couldn't write {target} for entry point {entry_point}: {message}")
            }
        }
    }
}

impl std::error::Error for ShaderError {}

/// An error and every error that caused it, joined with `: `. naga's validation errors nest the real
/// reason several levels down.
pub(crate) fn error_chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let line = cause.to_string();
        if !text.ends_with(&line) {
            text.push_str(": ");
            text.push_str(&line);
        }
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spice_messages_match_metal_source_swift() {
        let dotdot = ShaderError::SpiceName { name: "../x".into(), problem: SpiceNameProblem::DotDot };
        assert_eq!(dotdot.to_string(), "Spice names can't contain \"..\": \"../x\".");
        let missing = ShaderError::SpiceMissing {
            name: "grain".into(),
            local: Some(PathBuf::from("/l/spices/metal/grain.metal")),
            shared: Some(PathBuf::from("/s/metal/grain.metal")),
        };
        assert_eq!(
            missing.to_string(),
            "No spice \"grain\": looked for /l/spices/metal/grain.metal or /s/metal/grain.metal."
        );
        let no_drawer =
            ShaderError::SpiceMissing { name: "grain".into(), local: Some(PathBuf::from("/l/g.metal")), shared: None };
        assert_eq!(no_drawer.to_string(), "No spice \"grain\": looked for /l/g.metal (no spice drawer given).");
        let entry = ShaderError::ReadEntry { path: PathBuf::from("/l/look.metal"), what: "Metal entry file".into() };
        assert_eq!(entry.to_string(), "Couldn't read the Metal entry file /l/look.metal.");
    }

    #[test]
    fn headlines_name_the_place() {
        let mut diagnostic = Diagnostic::new("expected `;`");
        assert_eq!(diagnostic.headline(), "error: expected `;`");
        diagnostic.file = Some("shader.wgsl".into());
        diagnostic.line = Some(3);
        diagnostic.column = Some(9);
        assert_eq!(diagnostic.headline(), "shader.wgsl:3:9: error: expected `;`");
        let json = ShaderError::Parse(diagnostic).to_json();
        assert_eq!(json["kind"], "parse");
        assert_eq!(json["diagnostic"]["line"], 3);
    }
}
