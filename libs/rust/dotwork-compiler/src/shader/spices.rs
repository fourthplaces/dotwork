//! Finding spices (Metal) and libs (WGSL) in a look's or module's own folder and in the shared
//! spice drawer (`libs/spices`).
//!
//! The rule is `MetalSource.build`'s: `<folder>/spices/<lang>/<name>.<ext>` first, then
//! `<drawer>/<lang>/<name>.<ext>`. A spice is named, not pathed. A name with a `..` step would reach
//! outside both folders, so it is refused before any file is looked at.

use std::path::{Path, PathBuf};

use crate::shader::error::{ShaderError, SpiceNameProblem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpiceLang {
    Wgsl,
}

impl SpiceLang {
    /// The drawer's folder for this language, which is also the file extension.
    pub fn folder(self) -> &'static str {
        match self {
            SpiceLang::Wgsl => "wgsl",
        }
    }
}

/// A spice file found and read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSpice {
    /// As the look or manifest lists it: `hash`, or `lt::hash` for a WGSL lib.
    pub listed: String,
    /// The spice's own name: `hash`.
    pub name: String,
    pub path: PathBuf,
    /// What `#line` and diagnostics call the file. It is `spices/<lang>/<name>.<lang>` for the look's or
    /// module's own copy, and the full drawer path otherwise, as `MetalSource.swift` writes it.
    pub label: String,
    /// Whether it came from the look's or module's own `spices/` folder.
    pub local: bool,
    pub text: String,
}

/// Refuses a name with a `..` step (the same sentence as Swift), one that starts with `/`, or an
/// empty one. `listed` is the name to quote.
pub fn check_name(name: &str, listed: &str) -> Result<(), ShaderError> {
    let problem = if name.split('/').any(|step| step == "..") {
        Some(SpiceNameProblem::DotDot)
    } else if name.starts_with('/') {
        Some(SpiceNameProblem::Absolute)
    } else if name.is_empty() {
        Some(SpiceNameProblem::Empty)
    } else {
        None
    };
    match problem {
        Some(problem) => Err(ShaderError::SpiceName { name: listed.to_string(), problem }),
        None => Ok(()),
    }
}

/// Reads source files for the compiler instead of the filesystem: a host that holds a skin's files
/// itself (in memory, or behind its own grants) answers with a file's text, or `Ok(None)` when it
/// has no such file. The compiler only asks for the paths it would otherwise look at.
#[derive(Clone, Copy)]
pub struct SourceFiles<'a>(pub &'a dyn Fn(&Path) -> Result<Option<String>, String>);

impl std::fmt::Debug for SourceFiles<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SourceFiles(..)")
    }
}

/// Finds and reads the spice `name`. It looks in `<owner_dir>/spices/<lang>/` before
/// `<spices_dir>/<lang>/`. `owner_dir` is the look or module folder.
pub fn resolve(
    lang: SpiceLang,
    listed: &str,
    name: &str,
    owner_dir: Option<&Path>,
    spices_dir: Option<&Path>,
) -> Result<ResolvedSpice, ShaderError> {
    resolve_with(lang, listed, name, owner_dir, spices_dir, None)
}

/// [`resolve`], reading each place through `files` when given (nothing is then read from the
/// filesystem) and from the filesystem otherwise.
pub fn resolve_with(
    lang: SpiceLang,
    listed: &str,
    name: &str,
    owner_dir: Option<&Path>,
    spices_dir: Option<&Path>,
    files: Option<SourceFiles<'_>>,
) -> Result<ResolvedSpice, ShaderError> {
    check_name(name, listed)?;
    let folder = lang.folder();
    let local_name = format!("spices/{folder}/{name}.{folder}");
    let local = owner_dir.map(|dir| dir.join(&local_name));
    let shared = spices_dir.map(|dir| dir.join(format!("{folder}/{name}.{folder}")));

    for (place, is_local) in [(&local, true), (&shared, false)] {
        let Some(path) = place else { continue };
        let io = |message: String| ShaderError::Io { path: path.clone(), message };
        let text = match files {
            Some(SourceFiles(read)) => match read(path).map_err(io)? {
                Some(text) => text,
                None => continue,
            },
            None if path.is_file() => std::fs::read_to_string(path).map_err(|error| io(error.to_string()))?,
            None => continue,
        };
        let label = if is_local { local_name } else { path.display().to_string() };
        return Ok(ResolvedSpice {
            listed: listed.to_string(),
            name: name.to_string(),
            path: path.clone(),
            label,
            local: is_local,
            text,
        });
    }
    Err(ShaderError::SpiceMissing { name: listed.to_string(), local, shared })
}

/// The spice a WGSL lib names: `dw::hash` (canonical), `lt::hash` (legacy alias), and a bare `hash`
/// all resolve to the drawer's `wgsl/hash.wgsl`.
pub fn wgsl_lib_spice_name(listed: &str) -> Result<&str, ShaderError> {
    match listed.split_once("::") {
        None => Ok(listed),
        Some(("dw" | "lt", name)) => Ok(name),
        Some(("std", _)) => Err(ShaderError::LibNamespace {
            lib: listed.to_string(),
            reason: "std:: libs were built into the old rm_shader compiler and aren't in this repository. \
                     Link a dw:: spice from libs/spices/wgsl (its functions have their own prefixed names) \
                     or put the functions in the module."
                .to_string(),
        }),
        Some((namespace, _)) => Err(ShaderError::LibNamespace {
            lib: listed.to_string(),
            reason: format!("\"{namespace}::\" isn't a lib namespace this build knows; dw:: (or legacy lt::) is the spice drawer."),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked_before_files() {
        assert!(matches!(
            check_name("../secret", "../secret"),
            Err(ShaderError::SpiceName { problem: SpiceNameProblem::DotDot, .. })
        ));
        assert!(matches!(
            check_name("a/../b", "a/../b"),
            Err(ShaderError::SpiceName { problem: SpiceNameProblem::DotDot, .. })
        ));
        assert!(check_name("a..b", "a..b").is_ok());
        assert!(matches!(
            check_name("/etc/x", "/etc/x"),
            Err(ShaderError::SpiceName { problem: SpiceNameProblem::Absolute, .. })
        ));
        assert!(matches!(check_name("", ""), Err(ShaderError::SpiceName { problem: SpiceNameProblem::Empty, .. })));
    }

    #[test]
    fn lib_namespaces() {
        assert_eq!(wgsl_lib_spice_name("dw::hash").unwrap(), "hash");
        assert_eq!(wgsl_lib_spice_name("lt::hash").unwrap(), "hash");
        assert_eq!(wgsl_lib_spice_name("noise").unwrap(), "noise");
        assert!(matches!(wgsl_lib_spice_name("std::hash"), Err(ShaderError::LibNamespace { .. })));
        assert!(matches!(wgsl_lib_spice_name("acme::hash"), Err(ShaderError::LibNamespace { .. })));
    }
}
