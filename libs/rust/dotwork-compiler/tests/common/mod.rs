//! Repository paths and Apple's Metal compiler, shared by the integration tests.
//!
//! Every fixture is a real file in this repository, found relative to this crate.
//!
//! Metal source is verified the way Dotwork loads it: `MTLDevice.makeLibrary(source:options:)` on
//! this Mac's GPU, through a small Swift helper built once with `xcrun swiftc`, which also checks that
//! the library has the functions the host looks up. When the helper can't be built or run, Xcode's
//! offline compiler (`xcrun metal`) is used instead. On macOS, when neither can run, the tests fail
//! rather than pass without checking anything; elsewhere Metal checks are skipped with a message,
//! unless `DOTWORK_REQUIRE_METAL` is set.
//!
//! SPIR-V is read back with naga's SPIR-V front end and validated again, and also checked by
//! Khronos's `spirv-val` for Vulkan 1.1 when it is installed (required with
//! `DOTWORK_REQUIRE_SPIRV_VAL`).

#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use serde_json::Value;

/// The repository root: `libs/rust/dotwork-shader/../../..`.
pub fn repo() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    root.canonicalize().unwrap_or(root)
}

/// The shared spice drawer, `libs/spices`.
pub fn spices_dir() -> PathBuf {
    repo().join("libs/spices")
}

pub fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub fn read_json(path: &Path) -> Value {
    serde_json::from_str(&read_text(path)).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The folders directly inside `dir` that hold `file`, sorted by name.
pub fn folders_with(dir: &Path, file: &str) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_name()?.to_string_lossy().into_owned();
            if path.join(file).is_file() {
                Some((name, path))
            } else {
                None
            }
        })
        .collect();
    found.sort();
    found
}

/// `(name, attribute)` for each argument of an MSL function naga wrote, in order: the identifier
/// before each `[[...]]` in the function's signature (`constant Params& params [[buffer(1)]]` is
/// `("params", "buffer(1)")`). Panics when the MSL has no such function.
pub fn msl_arguments(msl: &str, function: &str) -> Vec<(String, String)> {
    let start = msl.find(&format!(" {function}(")).unwrap_or_else(|| panic!("the MSL has no function {function}"));
    let end = start + msl[start..].find(") {").unwrap_or_else(|| panic!("{function}'s signature doesn't end"));
    let mut rest = &msl[start..end];
    let mut arguments = Vec::new();
    while let Some(open) = rest.find("[[") {
        let close = open + rest[open..].find("]]").unwrap_or_else(|| panic!("an attribute of {function} doesn't close"));
        let before = rest[..open].trim_end();
        let name_at = before.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |at| at + 1);
        arguments.push((before[name_at..].to_string(), rest[open + 2..close].to_string()));
        rest = &rest[close + 2..];
    }
    arguments
}

/// Whether `name` is a whole identifier in shader text.
pub fn has_identifier(text: &str, name: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == name)
}

/// What checks Metal source on this machine.
#[derive(Debug, Clone)]
pub enum MetalVerifier {
    /// The Swift helper at this path: `MTLCreateSystemDefaultDevice().makeLibrary(source:options:)`,
    /// then a check that every named function is in the library.
    Runtime(PathBuf),
    /// `xcrun -sdk macosx metal -c`: compiles, but can't list the library's functions.
    Offline,
}

/// The helper: source on stdin, function names as arguments, optionally led by `--msl=2.4` to compile
/// with `MTLCompileOptions.languageVersion = .version2_4` (the iOS player's floor). Exit 0 with the
/// library's function names on stdout; 1 when the source doesn't compile, 2 when a named function is
/// missing, 3 when there is no Metal device, 4 for an unknown language version.
const RUNTIME_HELPER: &str = r#"import Foundation
import Metal

let source = String(decoding: FileHandle.standardInput.readDataToEndOfFile(), as: UTF8.self)
func fail(_ message: String, _ code: Int32) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(code)
}
var wanted = Array(CommandLine.arguments.dropFirst())
let options = MTLCompileOptions()
if let first = wanted.first, first.hasPrefix("--msl=") {
    wanted.removeFirst()
    switch first {
    case "--msl=2.4": options.languageVersion = .version2_4
    default: fail("unknown language version \(first)", 4)
    }
}
guard let device = MTLCreateSystemDefaultDevice() else { fail("no Metal device", 3) }
let library: MTLLibrary
do {
    library = try device.makeLibrary(source: source, options: options)
} catch {
    fail("\(error)", 1)
}
let names = Set(library.functionNames)
let missing = wanted.filter { !names.contains($0) }
if !missing.isEmpty {
    fail("missing functions: \(missing.joined(separator: ", ")); the library has: \(names.sorted().joined(separator: ", "))", 2)
}
print(names.sorted().joined(separator: "\n"))
"#;

/// Builds the runtime helper into this target's test scratch folder, once per helper source: a
/// binary already built from the same source is reused, and concurrent test binaries each build to
/// their own file and rename it into place.
fn build_runtime_helper() -> Result<PathBuf, String> {
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dotwork-shader");
    std::fs::create_dir_all(&scratch).map_err(|error| format!("{}: {error}", scratch.display()))?;
    let stamp = format!("{:016x}", fnv1a(RUNTIME_HELPER.as_bytes()));
    let binary = scratch.join(format!("metal-check-{stamp}"));
    if binary.is_file() {
        return Ok(binary);
    }
    let pid = std::process::id();
    let source = scratch.join(format!("metal-check-{stamp}-{pid}.swift"));
    let building = scratch.join(format!("metal-check-{stamp}-{pid}.building"));
    std::fs::write(&source, RUNTIME_HELPER).map_err(|error| format!("{}: {error}", source.display()))?;
    let output = Command::new("xcrun")
        .args(["-sdk", "macosx", "swiftc", "-O"])
        .arg(&source)
        .arg("-o")
        .arg(&building)
        .output()
        .map_err(|error| format!("couldn't run xcrun swiftc: {error}"))?;
    let _ = std::fs::remove_file(&source);
    if !output.status.success() {
        let _ = std::fs::remove_file(&building);
        return Err(format!("xcrun swiftc couldn't build the helper: {}", String::from_utf8_lossy(&output.stderr)));
    }
    std::fs::rename(&building, &binary).map_err(|error| format!("{}: {error}", binary.display()))?;
    Ok(binary)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Runs `program args...` with `source` on stdin. `Ok(stdout)` on success, `Err(stderr)` otherwise.
fn run_with_stdin(program: &Path, args: &[&str], source: &str) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("couldn't run {}: {error}", program.display()))?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let text = source.to_string();
    let writer = std::thread::spawn(move || stdin.write_all(text.as_bytes()));
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    let _ = writer.join();
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let mut message = String::from_utf8_lossy(&output.stderr).into_owned();
        if message.trim().is_empty() {
            message = format!("{} exited with {}", program.display(), output.status);
        }
        Err(message)
    }
}

const PROBE: &str = "#include <metal_stdlib>\nusing namespace metal;\nfragment float4 probe() { return float4(0.0); }\n";

/// The verifier this machine has, found once per test binary. `None` (skip) only off macOS without
/// `DOTWORK_REQUIRE_METAL`; on macOS no verifier at all is a test failure.
pub fn metal_verifier() -> Option<&'static MetalVerifier> {
    static FOUND: OnceLock<Result<MetalVerifier, String>> = OnceLock::new();
    let found = FOUND.get_or_init(|| {
        let runtime = build_runtime_helper().and_then(|helper| {
            run_with_stdin(&helper, &["probe"], PROBE)?;
            Ok(MetalVerifier::Runtime(helper))
        });
        let runtime_problem = match runtime {
            Ok(verifier) => return Ok(verifier),
            Err(problem) => problem,
        };
        match offline_compile(PROBE, None) {
            Ok(()) => {
                eprintln!(
                    "Metal checks use the offline compiler: the MTLDevice helper can't run ({})",
                    runtime_problem.lines().next().unwrap_or("no message")
                );
                Ok(MetalVerifier::Offline)
            }
            Err(offline_problem) => Err(format!(
                "the MTLDevice helper can't run ({}) and neither can the offline compiler ({})",
                runtime_problem.trim(),
                offline_problem.trim()
            )),
        }
    });
    match found {
        Ok(verifier) => Some(verifier),
        Err(reason) => {
            if cfg!(target_os = "macos") || std::env::var_os("DOTWORK_REQUIRE_METAL").is_some() {
                panic!("Metal source can't be verified on this machine: {reason}");
            }
            eprintln!("skipping Metal checks: {reason}");
            None
        }
    }
}

/// Whether Metal source can be checked here (see [`metal_verifier`]).
pub fn metal_available() -> bool {
    metal_verifier().is_some()
}

/// Checks Metal source with the compiler's default language version (how Dotwork loads looks): it
/// compiles into a library and, with the runtime helper, the library has each of `functions`. `Err`
/// holds the compiler's diagnostics or the missing names.
pub fn metal_compile(source: &str, functions: &[&str]) -> Result<(), String> {
    match metal_verifier() {
        Some(MetalVerifier::Runtime(helper)) => run_with_stdin(helper, functions, source).map(|_| ()),
        Some(MetalVerifier::Offline) => offline_compile(source, None),
        None => Ok(()),
    }
}

/// [`metal_compile`] at Metal Shading Language 2.4 exactly, the version naga writes for the iOS and
/// macOS players: source that needs anything newer fails.
pub fn metal_compile_msl24(source: &str, functions: &[&str]) -> Result<(), String> {
    match metal_verifier() {
        Some(MetalVerifier::Runtime(helper)) => {
            let mut args = vec!["--msl=2.4"];
            args.extend_from_slice(functions);
            run_with_stdin(helper, &args, source).map(|_| ())
        }
        Some(MetalVerifier::Offline) => offline_compile(source, Some("-std=macos-metal2.4")),
        None => Ok(()),
    }
}

/// `xcrun -sdk macosx metal [-std=...] -x metal -c - -o /dev/null`, fed through stdin.
fn offline_compile(source: &str, standard: Option<&str>) -> Result<(), String> {
    let mut args = vec!["-sdk", "macosx", "metal"];
    args.extend(standard);
    args.extend(["-x", "metal", "-c", "-", "-o", "/dev/null"]);
    run_with_stdin(Path::new("xcrun"), &args, source).map(|_| ())
}

/// What validated a SPIR-V module, for the test's own message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpirvValidator {
    /// naga's SPIR-V front end read it back and naga's validator accepted the module.
    NagaRoundTrip,
    /// That, and Khronos's `spirv-val --target-env vulkan1.1` (Android API 29's Vulkan) accepted it.
    NagaAndSpirvVal,
}

/// Validates SPIR-V words: naga reads them back into a module that validates and has `entry_points`
/// (name and stage) in order; when `spirv-val` is on PATH it must accept the binary for Vulkan 1.1.
/// `DOTWORK_REQUIRE_SPIRV_VAL` makes a missing `spirv-val` a failure instead of a note.
pub fn validate_spirv(
    label: &str,
    words: &[u32],
    entry_points: &[(&str, naga::ShaderStage)],
) -> Result<SpirvValidator, String> {
    let bytes = dotwork_compiler::shader::spirv_bytes(words);
    let options = naga::front::spv::Options::default();
    let module = naga::front::spv::parse_u8_slice(&bytes, &options).map_err(|error| format!("{label}: naga can't read the SPIR-V back: {error}"))?;
    // The round trip goes through naga's SPIR-V reader, which knows fewer shortcuts than its WGSL
    // one; every capability is allowed so only the module's structure and types are judged here.
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .map_err(|error| format!("{label}: the SPIR-V read back doesn't validate: {error:?}"))?;
    let mut found: Vec<(&str, naga::ShaderStage)> =
        module.entry_points.iter().map(|entry| (entry.name.as_str(), entry.stage)).collect();
    found.sort_by_key(|(name, _)| *name);
    let mut entry_points = entry_points.to_vec();
    entry_points.sort_by_key(|(name, _)| *name);
    if found != entry_points {
        return Err(format!("{label}: the SPIR-V read back has entry points {found:?}, expected {entry_points:?}"));
    }
    if spirv_val(label, &bytes)? {
        Ok(SpirvValidator::NagaAndSpirvVal)
    } else {
        Ok(SpirvValidator::NagaRoundTrip)
    }
}

/// Runs `spirv-val --target-env vulkan1.1` on the bytes. `Ok(false)` when it isn't installed.
///
/// Each call writes its own scratch file: the label, the process id (test binaries run side by side)
/// and a per-process call number (parallel tests in one binary validate under the same label), so no
/// call overwrites or removes another's file.
fn spirv_val(label: &str, bytes: &[u8]) -> Result<bool, String> {
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dotwork-shader");
    std::fs::create_dir_all(&scratch).map_err(|error| format!("{}: {error}", scratch.display()))?;
    let safe: String = label.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let file = scratch.join(format!("{safe}-{}-{call}.spv", std::process::id()));
    std::fs::write(&file, bytes).map_err(|error| format!("{}: {error}", file.display()))?;
    let result = Command::new("spirv-val").args(["--target-env", "vulkan1.1"]).arg(&file).output();
    let _ = std::fs::remove_file(&file);
    match result {
        Ok(output) if output.status.success() => Ok(true),
        Ok(output) => Err(format!(
            "{label}: spirv-val refuses the SPIR-V:\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )),
        Err(error) => {
            if std::env::var_os("DOTWORK_REQUIRE_SPIRV_VAL").is_some() {
                return Err(format!("DOTWORK_REQUIRE_SPIRV_VAL is set but spirv-val can't run: {error}"));
            }
            Ok(false)
        }
    }
}
