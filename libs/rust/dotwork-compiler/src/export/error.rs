//! What can go wrong leaving the editor, one sentence each.

use std::fmt;
use std::path::{Path, PathBuf};

use dotwork_runtime::schema::SchemaError;

#[derive(Debug, Clone, PartialEq)]
pub enum ExportError {
    /// A file or folder couldn't be read or written.
    Io { path: PathBuf, message: String },
    /// A file in a format dotwork-schema reads didn't read.
    Schema(String),
    /// dotwork-shader refused a shader, or didn't produce a target a platform needs.
    Shader(String),
    /// The bundle isn't closed and playable: `DotworkBundle::problems`, one per line.
    Bundle(Vec<String>),
    /// The `.dotwork` container (JSON or ZIP) is damaged, unsafe or doesn't match its own hashes.
    Container(String),
    /// A stage of the pipeline failed.
    Stage { stage: String, message: String },
    /// A stage has to run (its inputs changed) and nothing was given that can run it. Nothing is
    /// faked in its place.
    NoRunner { stage: String },
    /// A remix override names something the skin doesn't have, or a value it can't take.
    Remix(String),
    /// The export was refused before anything was written (a folder that isn't empty, a look with no
    /// such output, a missing spice). The sentence is the one the Dotwork app gives.
    Refused(String),
    /// A declaration (TypeScript, Swift, Kotlin) couldn't be generated.
    Declaration(String),
}

impl ExportError {
    pub(crate) fn io(path: &Path, error: impl fmt::Display) -> ExportError {
        ExportError::Io { path: path.to_path_buf(), message: error.to_string() }
    }
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExportError::Io { path, message } => write!(f, "{}: {message}", path.display()),
            ExportError::Schema(message)
            | ExportError::Shader(message)
            | ExportError::Container(message)
            | ExportError::Remix(message)
            | ExportError::Refused(message)
            | ExportError::Declaration(message) => f.write_str(message),
            ExportError::Bundle(problems) => write!(f, "The bundle isn't playable:\n{}", problems.join("\n")),
            ExportError::Stage { stage, message } => write!(f, "Stage \"{stage}\": {message}"),
            ExportError::NoRunner { stage } => write!(
                f,
                "Stage \"{stage}\" has to run again (what it reads changed), and nothing that can run it was given."
            ),
        }
    }
}

impl std::error::Error for ExportError {}

impl From<SchemaError> for ExportError {
    fn from(error: SchemaError) -> ExportError {
        ExportError::Schema(error.to_string())
    }
}

impl From<crate::shader::ShaderError> for ExportError {
    fn from(error: crate::shader::ShaderError) -> ExportError {
        ExportError::Shader(error.to_string())
    }
}

pub type Result<T, E = ExportError> = std::result::Result<T, E>;
