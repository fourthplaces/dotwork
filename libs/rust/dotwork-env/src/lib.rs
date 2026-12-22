//! Portable, encapsulated Dotwork project environments & decoupled ecosystem drivers.
//!
//! Design:
//! - Surfaces (`surfaces/<name>/`) and custom engines (`engines/<name>/`) declare their own
//!   native manifests (`package.json`, `Cargo.toml`, `Package.swift`). Zero custom dependency DSL.
//! - [`EcosystemDriver`] decouples engines/surfaces from underlying installers (`node`, `rust`, `swift`).
//!   Multiple engines built on the same ecosystem reuse the same driver + host download cache while
//!   staying isolated per unit (zero cross-engine version conflicts, zero parent-monorepo bleed).
//! - Readiness is recorded atomically in `.dotwork/env/<unit>.ready.json` (gitignored) keyed by
//!   `(lockfile_sha256, toolchain_version, install_cmd)` -> instant offline re-open when unchanged.
//! - Trust is recorded per project in `~/.dotwork/trusted-projects.json` keyed by `(canonical_root,
//!   commands_sha256)` so lockfile version bumps sync smoothly while command changes re-prompt.
//!   CLI/CI/agent invocations can pass `--yes` (or `DOTWORK_TRUST=1`) to approve non-interactively.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use paperclip::DotworkProjectConfig;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedEcosystem {
    pub driver_id: String,
    pub display_name: String,
    pub manifest_file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_file: Option<String>,
    pub package_manager: String,
    pub install_args: Vec<String>,
    /// Optional marker directory checked for fast local presence (e.g. `"node_modules"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_marker: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ToolchainStatus {
    Ready { tool: String, version: String },
    Missing { tool: String, hint: String },
    UnsupportedOs { reason: String },
}

/// Decoupled installer capability for a native ecosystem (`node`, `rust`, `swift`, ...).
pub trait EcosystemDriver: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn detect(&self, unit_dir: &Path) -> Option<DetectedEcosystem>;
    fn probe_toolchain(&self, detected: &DetectedEcosystem) -> ToolchainStatus;
    fn install_env(&self, project_root: &Path, unit_id: &str, _unit_dir: &Path) -> Vec<(String, String)> {
        let _ = (project_root, unit_id);
        Vec::new()
    }
}

pub struct NodeDriver;
pub struct RustDriver;
pub struct SwiftDriver;

pub fn default_drivers() -> Vec<Box<dyn EcosystemDriver>> {
    vec![
        Box::new(NodeDriver),
        Box::new(RustDriver),
        Box::new(SwiftDriver),
    ]
}

fn run_version_probe(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    let line = s.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        let err = String::from_utf8_lossy(&out.stderr);
        let eline = err.lines().next().unwrap_or("").trim();
        if eline.is_empty() {
            Some("unknown".to_string())
        } else {
            Some(eline.to_string())
        }
    } else {
        Some(line.to_string())
    }
}

impl EcosystemDriver for NodeDriver {
    fn id(&self) -> &'static str {
        "node"
    }

    fn display_name(&self) -> &'static str {
        "Node.js"
    }

    fn detect(&self, unit_dir: &Path) -> Option<DetectedEcosystem> {
        if !unit_dir.join("package.json").is_file() {
            return None;
        }
        let (pm, lock_file, install_args) = if unit_dir.join("pnpm-lock.yaml").is_file() {
            (
                "pnpm",
                Some("pnpm-lock.yaml".to_string()),
                vec!["pnpm".into(), "install".into(), "--frozen-lockfile".into()],
            )
        } else if unit_dir.join("package-lock.json").is_file() {
            (
                "npm",
                Some("package-lock.json".to_string()),
                vec!["npm".into(), "ci".into()],
            )
        } else if unit_dir.join("bun.lock").is_file() {
            (
                "bun",
                Some("bun.lock".to_string()),
                vec!["bun".into(), "install".into(), "--frozen-lockfile".into()],
            )
        } else if unit_dir.join("bun.lockb").is_file() {
            (
                "bun",
                Some("bun.lockb".to_string()),
                vec!["bun".into(), "install".into(), "--frozen-lockfile".into()],
            )
        } else if unit_dir.join("yarn.lock").is_file() {
            (
                "yarn",
                Some("yarn.lock".to_string()),
                vec!["yarn".into(), "install".into(), "--frozen-lockfile".into()],
            )
        } else {
            (
                "npm",
                None,
                vec!["npm".into(), "install".into()],
            )
        };
        Some(DetectedEcosystem {
            driver_id: self.id().to_string(),
            display_name: self.display_name().to_string(),
            manifest_file: "package.json".to_string(),
            lock_file,
            package_manager: pm.to_string(),
            install_args,
            installed_marker: Some("node_modules".to_string()),
        })
    }

    fn probe_toolchain(&self, detected: &DetectedEcosystem) -> ToolchainStatus {
        let Some(node_ver) = run_version_probe("node", &["--version"]) else {
            return ToolchainStatus::Missing {
                tool: "node".to_string(),
                hint: "This project requires Node.js. Install Node.js (https://nodejs.org) and retry."
                    .to_string(),
            };
        };
        let pm = detected.package_manager.as_str();
        let Some(pm_ver) = run_version_probe(pm, &["--version"]) else {
            return ToolchainStatus::Missing {
                tool: pm.to_string(),
                hint: format!("This project requires `{pm}` to install its web dependencies. Install `{pm}` and retry."),
            };
        };
        ToolchainStatus::Ready {
            tool: format!("node+{pm}"),
            version: format!("node {node_ver} / {pm} {pm_ver} / {}-{}", std::env::consts::OS, std::env::consts::ARCH),
        }
    }

    fn install_env(&self, _project_root: &Path, _unit_id: &str, _unit_dir: &Path) -> Vec<(String, String)> {
        // Prevent parent monorepo npm workspaces from hijacking encapsulated installs.
        vec![("npm_config_workspaces".to_string(), "false".to_string())]
    }
}

impl EcosystemDriver for RustDriver {
    fn id(&self) -> &'static str {
        "rust"
    }

    fn display_name(&self) -> &'static str {
        "Rust / Cargo"
    }

    fn detect(&self, unit_dir: &Path) -> Option<DetectedEcosystem> {
        if !unit_dir.join("Cargo.toml").is_file() {
            return None;
        }
        let has_lock = unit_dir.join("Cargo.lock").is_file();
        let install_args = if has_lock {
            vec!["cargo".into(), "fetch".into(), "--locked".into()]
        } else {
            vec!["cargo".into(), "fetch".into()]
        };
        Some(DetectedEcosystem {
            driver_id: self.id().to_string(),
            display_name: self.display_name().to_string(),
            manifest_file: "Cargo.toml".to_string(),
            lock_file: has_lock.then(|| "Cargo.lock".to_string()),
            package_manager: "cargo".to_string(),
            install_args,
            installed_marker: None,
        })
    }

    fn probe_toolchain(&self, _detected: &DetectedEcosystem) -> ToolchainStatus {
        let Some(cargo_ver) = run_version_probe("cargo", &["--version"]) else {
            return ToolchainStatus::Missing {
                tool: "cargo".to_string(),
                hint: "This project requires the Rust toolchain (cargo/rustc). Install via https://rustup.rs and retry."
                    .to_string(),
            };
        };
        let rustc_ver = run_version_probe("rustc", &["--version"]).unwrap_or_default();
        ToolchainStatus::Ready {
            tool: "cargo".to_string(),
            version: format!("{cargo_ver} / {rustc_ver} / {}-{}", std::env::consts::OS, std::env::consts::ARCH),
        }
    }

    fn install_env(&self, project_root: &Path, unit_id: &str, _unit_dir: &Path) -> Vec<(String, String)> {
        let target_dir = project_root.join(".dotwork/env").join(unit_id).join("target");
        vec![
            ("CARGO_TARGET_DIR".to_string(), target_dir.display().to_string()),
            ("RUSTC_WRAPPER".to_string(), String::new()),
        ]
    }
}

impl EcosystemDriver for SwiftDriver {
    fn id(&self) -> &'static str {
        "swift"
    }

    fn display_name(&self) -> &'static str {
        "SwiftPM"
    }

    fn detect(&self, unit_dir: &Path) -> Option<DetectedEcosystem> {
        if !unit_dir.join("Package.swift").is_file() {
            return None;
        }
        let has_lock = unit_dir.join("Package.resolved").is_file();
        Some(DetectedEcosystem {
            driver_id: self.id().to_string(),
            display_name: self.display_name().to_string(),
            manifest_file: "Package.swift".to_string(),
            lock_file: has_lock.then(|| "Package.resolved".to_string()),
            package_manager: "swift".to_string(),
            install_args: vec!["swift".into(), "package".into(), "resolve".into()],
            installed_marker: None,
        })
    }

    fn probe_toolchain(&self, _detected: &DetectedEcosystem) -> ToolchainStatus {
        if !cfg!(any(target_os = "macos", target_os = "linux")) {
            return ToolchainStatus::UnsupportedOs {
                reason: format!("SwiftPM surfaces are not supported on {}.", std::env::consts::OS),
            };
        }
        let Some(swift_ver) = run_version_probe("swift", &["--version"]) else {
            return ToolchainStatus::Missing {
                tool: "swift".to_string(),
                hint: "This project requires Swift (Xcode / Swift toolchain). Install Swift and retry."
                    .to_string(),
            };
        };
        ToolchainStatus::Ready {
            tool: "swift".to_string(),
            version: format!("{swift_ver} / {}-{}", std::env::consts::OS, std::env::consts::ARCH),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvUnitKind {
    Surface,
    Engine,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvUnit {
    pub id: String,
    pub kind: EnvUnitKind,
    pub rel_dir: String,
    pub abs_dir: PathBuf,
    pub detected: DetectedEcosystem,
    /// Optional shell command override from `dotwork.toml` (`install = "..."`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_override: Option<String>,
    /// Optional dev/stage command (explicit from `dotwork.toml` or inferred from `package.json#scripts.stage`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_command: Option<String>,
    /// Optional stage URL template (supports `${PORT}`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage_url_template: Option<String>,
}

impl EnvUnit {
    pub fn effective_install_display(&self) -> String {
        if let Some(ref ov) = self.install_override {
            ov.clone()
        } else {
            self.detected.install_args.join(" ")
        }
    }
}

fn package_json_has_script(unit_dir: &Path, script_name: &str) -> bool {
    let Ok(raw) = fs::read_to_string(unit_dir.join("package.json")) else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    val.get("scripts")
        .and_then(|s| s.get(script_name))
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty())
}

fn package_json_scripts_canonical(unit_dir: &Path) -> String {
    let Ok(raw) = fs::read_to_string(unit_dir.join("package.json")) else {
        return String::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return String::new();
    };
    val.get("scripts")
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn sanitize_unit_id(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

/// Load `DotworkProjectConfig` strictly confined inside `project_root` so ancestor
/// `dotwork.toml` files outside workspace roots can never escape confinement or inject
/// `[surface.web]` commands/roots.
pub fn load_confined_project_config(project_root: &Path) -> (PathBuf, DotworkProjectConfig) {
    let canon_project_root =
        fs::canonicalize(project_root).unwrap_or_else(|_| project_root.to_path_buf());
    let mut cfg = DotworkProjectConfig::load(project_root);
    let cfg_inside_root = cfg.config_path.as_ref().is_some_and(|cfg_path| {
        let canon_cfg = fs::canonicalize(cfg_path).unwrap_or_else(|_| cfg_path.clone());
        canon_cfg.starts_with(&canon_project_root)
    });
    if !cfg_inside_root {
        cfg = DotworkProjectConfig {
            config_path: None,
            root_dir: canon_project_root.clone(),
            paperclip: Default::default(),
            export: Default::default(),
            mcp: Default::default(),
            surface: Default::default(),
        };
    }
    let root = if cfg.root_dir.is_dir() {
        let canon_cfg_root =
            fs::canonicalize(&cfg.root_dir).unwrap_or_else(|_| cfg.root_dir.clone());
        if canon_cfg_root.starts_with(&canon_project_root) {
            canon_cfg_root
        } else {
            canon_project_root.clone()
        }
    } else {
        canon_project_root.clone()
    };
    (root, cfg)
}

/// Discover all encapsulated environment units (`surfaces/*`, `engines/*`, and `[surface.web].root`)
/// inside `project_root`. Zero-dependency projects return an empty `Vec` in <1ms.
pub fn discover_env_units(project_root: &Path) -> Vec<EnvUnit> {
    let (root, cfg) = load_confined_project_config(project_root);
    let canon_project_root = root.clone();
    let drivers = default_drivers();
    let mut units: Vec<EnvUnit> = Vec::new();
    let mut seen_dirs: Vec<PathBuf> = Vec::new();

    let mut try_add_unit = |id: String,
                            kind: EnvUnitKind,
                            rel_dir: String,
                            abs_dir: PathBuf,
                            install_override: Option<String>,
                            dev_override: Option<String>,
                            stage_url: Option<String>| {
        if !abs_dir.is_dir() {
            return;
        }
        let canon = fs::canonicalize(&abs_dir).unwrap_or_else(|_| abs_dir.clone());
        // Never allow `[surface.web].root` (or symlinks) to escape `project_root`.
        if !canon.starts_with(&canon_project_root) {
            return;
        }
        if seen_dirs.contains(&canon) {
            return;
        }
        for driver in &drivers {
            if let Some(detected) = driver.detect(&abs_dir) {
                let mut dev_command = dev_override.clone();
                if dev_command.is_none()
                    && kind == EnvUnitKind::Surface
                    && detected.driver_id == "node"
                    && package_json_has_script(&abs_dir, "stage")
                {
                    let pm = &detected.package_manager;
                    let inferred = if pm == "pnpm" || pm == "bun" || pm == "yarn" {
                        format!("{pm} run stage --port ${{PORT}}")
                    } else {
                        "npm run stage -- --port ${PORT}".to_string()
                    };
                    dev_command = Some(inferred);
                }
                let stage_url_template = stage_url.clone().or_else(|| {
                    if kind == EnvUnitKind::Surface && dev_command.is_some() {
                        Some("http://127.0.0.1:${PORT}/__dotwork/stage".to_string())
                    } else {
                        None
                    }
                });
                seen_dirs.push(canon);
                units.push(EnvUnit {
                    id: sanitize_unit_id(&id),
                    kind,
                    rel_dir,
                    abs_dir,
                    detected,
                    install_override,
                    dev_command,
                    stage_url_template,
                });
                break;
            }
        }
    };

    // 1. Explicit `[surface.web].root` (or convention `surfaces/web` if present)
    let web_rel = cfg
        .surface
        .web
        .root
        .clone()
        .or_else(|| root.join("surfaces/web").is_dir().then(|| "surfaces/web".to_string()));
    if let Some(rel) = web_rel {
        let abs = cfg.resolve_path(&rel);
        try_add_unit(
            "surface_web".to_string(),
            EnvUnitKind::Surface,
            rel,
            abs,
            cfg.surface.web.install.clone(),
            cfg.surface.web.dev.clone(),
            cfg.surface.web.stage_url.clone(),
        );
    }

    // 2. Additional convention `surfaces/*` directories (e.g. `surfaces/swift`, `surfaces/compose`)
    let surfaces_dir = root.join("surfaces");
    if let Ok(rd) = fs::read_dir(&surfaces_dir) {
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        entries.sort();
        for dir in entries {
            let name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("surface");
            try_add_unit(
                format!("surface_{name}"),
                EnvUnitKind::Surface,
                format!("surfaces/{name}"),
                dir,
                None,
                None,
                None,
            );
        }
    }

    // 3. Convention `engines/*` directories with native manifests (e.g. Rust / Node / Swift engines)
    let engines_dir = root.join("engines");
    if let Ok(rd) = fs::read_dir(&engines_dir) {
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        entries.sort();
        for dir in entries {
            let name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("engine");
            try_add_unit(
                format!("engine_{name}"),
                EnvUnitKind::Engine,
                format!("engines/{name}"),
                dir,
                None,
                None,
                None,
            );
        }
    }

    units
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadyStamp {
    unit_id: String,
    driver_id: String,
    fingerprint: String,
    toolchain: String,
    installed_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UnitReadiness {
    Ready {
        toolchain: String,
    },
    NeedsSetup {
        reason: String,
        toolchain: String,
    },
    MissingToolchain {
        tool: String,
        hint: String,
    },
    UnsupportedOs {
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitReport {
    pub unit: EnvUnit,
    pub readiness: UnitReadiness,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEnvReport {
    pub project_root: PathBuf,
    pub trusted: bool,
    pub commands_hash: String,
    pub units: Vec<UnitReport>,
}

impl ProjectEnvReport {
    pub fn all_ready(&self) -> bool {
        self.units.iter().all(|u| matches!(u.readiness, UnitReadiness::Ready { .. }))
    }

    pub fn needs_any_install(&self) -> bool {
        self.units
            .iter()
            .any(|u| matches!(u.readiness, UnitReadiness::NeedsSetup { .. }))
    }
}

fn sha256_hex_bytes(chunks: &[&[u8]]) -> String {
    let mut hasher = Sha256::new();
    for chunk in chunks {
        hasher.update(chunk);
        hasher.update(b"\x00");
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn compute_unit_fingerprint(unit: &EnvUnit, toolchain_version: &str) -> String {
    let manifest_bytes = fs::read(unit.abs_dir.join(&unit.detected.manifest_file)).unwrap_or_default();
    let lock_bytes = unit
        .detected
        .lock_file
        .as_deref()
        .and_then(|lf| fs::read(unit.abs_dir.join(lf)).ok())
        .unwrap_or_default();
    let install_cmd = unit.effective_install_display();
    sha256_hex_bytes(&[
        unit.detected.driver_id.as_bytes(),
        install_cmd.as_bytes(),
        toolchain_version.as_bytes(),
        &manifest_bytes,
        &lock_bytes,
    ])
}

/// Hash ONLY executable commands (`install` + `dev` + `package.json#scripts`) across units.
/// Changing locked dependency versions in `package-lock.json` / `Cargo.lock` does NOT invalidate trust,
/// whereas editing any executable script or command DOES invalidate prior trust.
pub fn compute_commands_hash(units: &[EnvUnit]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for u in units {
        parts.push(format!(
            "{}|{}|{}|{}|{}|{}",
            u.id,
            u.rel_dir,
            u.effective_install_display(),
            u.dev_command.as_deref().unwrap_or(""),
            u.stage_url_template.as_deref().unwrap_or(""),
            package_json_scripts_canonical(&u.abs_dir),
        ));
    }
    let joined = parts.join("\n");
    sha256_hex_bytes(&[joined.as_bytes()])
}

fn ready_stamp_path(project_root: &Path, unit_id: &str) -> PathBuf {
    project_root
        .join(".dotwork/env")
        .join(format!("{unit_id}.ready.json"))
}

fn trust_store_path() -> PathBuf {
    if let Ok(explicit) = std::env::var("DOTWORK_TRUST_FILE") {
        if !explicit.trim().is_empty() {
            return PathBuf::from(explicit);
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".dotwork/trusted-projects.json")
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct TrustStore {
    #[serde(default)]
    projects: BTreeMap<String, String>,
}

fn load_trust_store() -> TrustStore {
    let path = trust_store_path();
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

use std::sync::atomic::{AtomicU64, Ordering};

static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

fn next_unique_tmp_path(path: &Path) -> PathBuf {
    let pid = std::process::id();
    let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    path.with_extension(format!("json.{pid}.{seq}.tmp"))
}

fn save_trust_store(store: &TrustStore) -> Result<(), String> {
    let path = trust_store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let tmp = next_unique_tmp_path(&path);
    let raw = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    fs::write(&tmp, raw).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(())
}

fn canonical_project_key(project_root: &Path) -> String {
    fs::canonicalize(project_root)
        .unwrap_or_else(|_| project_root.to_path_buf())
        .display()
        .to_string()
}

pub fn is_project_trusted(project_root: &Path, commands_hash: &str) -> bool {
    let store = load_trust_store();
    let key = canonical_project_key(project_root);
    store.projects.get(&key).is_some_and(|h| h == commands_hash)
}

pub fn record_project_trust(project_root: &Path, commands_hash: &str) -> Result<(), String> {
    let mut store = load_trust_store();
    store
        .projects
        .insert(canonical_project_key(project_root), commands_hash.to_string());
    save_trust_store(&store)
}

/// Fast, offline, read-only inspection of every environment unit in `project_root`.
pub fn inspect_project_env(project_root: &Path) -> ProjectEnvReport {
    let (root, _cfg) = load_confined_project_config(project_root);
    let units = discover_env_units(&root);
    let commands_hash = compute_commands_hash(&units);
    let trusted = units.is_empty() || is_project_trusted(&root, &commands_hash);
    let drivers = default_drivers();

    let mut reports = Vec::with_capacity(units.len());
    for unit in units {
        let driver = drivers
            .iter()
            .find(|d| d.id() == unit.detected.driver_id);
        let probe = driver
            .map(|d| d.probe_toolchain(&unit.detected))
            .unwrap_or(ToolchainStatus::Missing {
                tool: unit.detected.driver_id.clone(),
                hint: format!("No ecosystem driver for '{}'.", unit.detected.driver_id),
            });

        let (readiness, fingerprint) = match probe {
            ToolchainStatus::Missing { tool, hint } => (
                UnitReadiness::MissingToolchain { tool, hint },
                String::new(),
            ),
            ToolchainStatus::UnsupportedOs { reason } => (
                UnitReadiness::UnsupportedOs { reason },
                String::new(),
            ),
            ToolchainStatus::Ready { version, .. } => {
                let fp = compute_unit_fingerprint(&unit, &version);
                let stamp_path = ready_stamp_path(&root, &unit.id);
                let stamp_ok = fs::read_to_string(&stamp_path)
                    .ok()
                    .and_then(|s| serde_json::from_str::<ReadyStamp>(&s).ok())
                    .is_some_and(|st| st.fingerprint == fp);
                let marker_ok = unit
                    .detected
                    .installed_marker
                    .as_deref()
                    .map(|m| unit.abs_dir.join(m).exists())
                    .unwrap_or(true);
                if stamp_ok && marker_ok {
                    (UnitReadiness::Ready { toolchain: version }, fp)
                } else {
                    let reason = if !marker_ok {
                        format!(
                            "missing `{}` in `{}`",
                            unit.detected.installed_marker.as_deref().unwrap_or("deps"),
                            unit.rel_dir
                        )
                    } else if !stamp_path.is_file() {
                        format!("first-time setup needed for `{}`", unit.rel_dir)
                    } else {
                        format!("dependencies or toolchain changed in `{}`", unit.rel_dir)
                    };
                    (
                        UnitReadiness::NeedsSetup {
                            reason,
                            toolchain: version,
                        },
                        fp,
                    )
                }
            }
        };

        reports.push(UnitReport {
            unit,
            readiness,
            fingerprint,
        });
    }

    ProjectEnvReport {
        project_root: root,
        trusted,
        commands_hash,
        units: reports,
    }
}

#[derive(Debug, Clone, Default)]
pub struct PrepareOptions {
    /// Non-interactive approval (`--yes` / `-y` / `DOTWORK_TRUST=1`).
    pub yes: bool,
    /// Wipe existing readiness stamps before reinstalling.
    pub clean: bool,
    /// Allow interactive `[y/N]` stdin prompt when not trusted and `!yes`.
    pub interactive: bool,
}

impl PrepareOptions {
    pub fn from_cli(yes_flag: bool, clean: bool) -> Self {
        let env_yes = std::env::var("DOTWORK_TRUST")
            .ok()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"));
        Self {
            yes: yes_flag || env_yes,
            clean,
            interactive: io::stdin().is_terminal(),
        }
    }

    /// Server / daemon constructor: NEVER blocks on interactive `stdin` prompts.
    pub fn non_interactive(yes_flag: bool, clean: bool) -> Self {
        let env_yes = std::env::var("DOTWORK_TRUST")
            .ok()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"));
        Self {
            yes: yes_flag || env_yes,
            clean,
            interactive: false,
        }
    }
}

fn ensure_trust(report: &ProjectEnvReport, opts: &PrepareOptions) -> Result<(), String> {
    if report.units.is_empty() || report.trusted {
        return Ok(());
    }
    if opts.yes {
        record_project_trust(&report.project_root, &report.commands_hash)?;
        return Ok(());
    }
    if !opts.interactive {
        return Err(format!(
            "Project `{}` is not trusted yet; re-run with `--yes` (or `DOTWORK_TRUST=1`) to approve and install dependencies.",
            report.project_root.display()
        ));
    }

    eprintln!(
        "\nDotwork project `{}` requires installing/running encapsulated dependencies:",
        report.project_root.display()
    );
    for u in &report.units {
        eprintln!(
            "  - {} ({}): `{}`",
            u.unit.rel_dir,
            u.unit.detected.display_name,
            u.unit.effective_install_display()
        );
        if let Some(ref dev) = u.unit.dev_command {
            eprintln!("      stage: `{dev}`");
        }
    }
    eprint!("Trust this project and install dependencies? [y/N] ");
    let _ = io::stderr().flush();
    let mut answer = String::new();
    io::stdin()
        .read_line(&mut answer)
        .map_err(|e| format!("read trust response: {e}"))?;
    let trimmed = answer.trim().to_ascii_lowercase();
    if trimmed == "y" || trimmed == "yes" {
        record_project_trust(&report.project_root, &report.commands_hash)?;
        Ok(())
    } else {
        Err("Cancelled: project trust was declined.".to_string())
    }
}

fn write_ready_stamp_atomic(project_root: &Path, stamp: &ReadyStamp) -> Result<(), String> {
    let path = ready_stamp_path(project_root, &stamp.unit_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let tmp = next_unique_tmp_path(&path);
    let raw = serde_json::to_string_pretty(stamp).map_err(|e| e.to_string())?;
    fs::write(&tmp, raw).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(())
}

/// Remove readiness stamps in `.dotwork/env/` so the next `prepare` performs a fresh install.
pub fn clean_project_env_stamps(project_root: &Path) -> Result<(), String> {
    let env_dir = project_root.join(".dotwork/env");
    if env_dir.is_dir() {
        fs::remove_dir_all(&env_dir).map_err(|e| format!("remove {}: {e}", env_dir.display()))?;
    }
    Ok(())
}

/// Inspect and (if needed) install all encapsulated dependencies for `project_root`.
/// Zero-dependency projects return immediately with zero prompts and zero subprocesses.
pub fn prepare_project_env(project_root: &Path, opts: &PrepareOptions) -> Result<ProjectEnvReport, String> {
    if opts.clean {
        clean_project_env_stamps(project_root)?;
    }
    let report = inspect_project_env(project_root);
    if report.units.is_empty() {
        return Ok(report);
    }

    // Fail clearly if any required surface/engine is missing its host toolchain.
    let missing: Vec<String> = report
        .units
        .iter()
        .filter_map(|u| match &u.readiness {
            UnitReadiness::MissingToolchain { tool, hint } => {
                Some(format!("{} (requires `{tool}`): {hint}", u.unit.rel_dir))
            }
            _ => None,
        })
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "Missing host toolchain requirement(s):\n  - {}",
            missing.join("\n  - ")
        ));
    }

    if !report.needs_any_install() {
        // Still record trust if `--yes` was explicitly passed for managed `dev` commands.
        if !report.trusted && opts.yes {
            record_project_trust(&report.project_root, &report.commands_hash)?;
        }
        return Ok(inspect_project_env(&report.project_root));
    }

    ensure_trust(&report, opts)?;

    let drivers = default_drivers();
    for u in &report.units {
        let UnitReadiness::NeedsSetup { ref toolchain, .. } = u.readiness else {
            continue;
        };
        let driver = drivers
            .iter()
            .find(|d| d.id() == u.unit.detected.driver_id);

        eprintln!(
            "dotwork: installing {} ({}) -> `{}`",
            u.unit.rel_dir,
            u.unit.detected.display_name,
            u.unit.effective_install_display()
        );

        let mut cmd = if let Some(ref custom) = u.unit.install_override {
            let mut c = Command::new("sh");
            c.arg("-c").arg(custom);
            c
        } else {
            let (bin, args) = u
                .unit
                .detected
                .install_args
                .split_first()
                .ok_or_else(|| format!("empty install command for {}", u.unit.rel_dir))?;
            let mut c = Command::new(bin);
            c.args(args);
            c
        };
        cmd.current_dir(&u.unit.abs_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        if let Some(d) = driver {
            for (k, v) in d.install_env(&report.project_root, &u.unit.id, &u.unit.abs_dir) {
                cmd.env(k, v);
            }
        }

        let status = cmd
            .status()
            .map_err(|e| format!("failed to run `{}` in {}: {e}", u.unit.effective_install_display(), u.unit.rel_dir))?;
        if !status.success() {
            return Err(format!(
                "Dependency install failed in `{}` (exit {:?}). Check output above and retry.",
                u.unit.rel_dir,
                status.code()
            ));
        }

        // Re-detect after install so first-time installs that generate a lockfile
        // (e.g. `npm install` creating `package-lock.json`) stamp the exact post-install fingerprint.
        let post_unit = discover_env_units(&report.project_root)
            .into_iter()
            .find(|cand| cand.id == u.unit.id)
            .unwrap_or_else(|| u.unit.clone());
        let post_fp = compute_unit_fingerprint(&post_unit, toolchain);

        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        write_ready_stamp_atomic(
            &report.project_root,
            &ReadyStamp {
                unit_id: post_unit.id.clone(),
                driver_id: post_unit.detected.driver_id.clone(),
                fingerprint: post_fp,
                toolchain: toolchain.clone(),
                installed_at_ms: now_ms,
            },
        )?;
    }

    Ok(inspect_project_env(&report.project_root))
}

/// Running managed web stage subprocess (automatically terminated on drop).
#[derive(Debug)]
pub struct ManagedWebStage {
    pub port: u16,
    pub stage_url: String,
    pub unit_dir: PathBuf,
    child: Child,
}

fn kill_managed_child(child: &mut Child) {
    #[cfg(unix)]
    {
        let pgid = format!("-{}", child.id());
        let _ = Command::new("kill")
            .args(["-9", &pgid])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

impl Drop for ManagedWebStage {
    fn drop(&mut self) {
        kill_managed_child(&mut self.child);
    }
}

fn is_loopback_host(host: &str) -> bool {
    let clean = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    matches!(clean.as_str(), "127.0.0.1" | "localhost" | "::1")
}

fn pick_free_loopback_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("bind ephemeral port: {e}"))?;
    listener
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| format!("local_addr: {e}"))
}

fn parse_host_port_path(url: &str) -> Option<(String, u16, String)> {
    if url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return None;
    }
    let stripped = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let (authority, path) = match stripped.find('/') {
        Some(idx) => (&stripped[..idx], &stripped[idx..]),
        None => (stripped, "/"),
    };
    if authority.contains('@') {
        return None;
    }
    let (host, port_str) = authority.rsplit_once(':')?;
    let port: u16 = port_str.parse().ok()?;
    Some((host.to_string(), port, path.to_string()))
}

fn wait_for_stage_ready(child: &mut Child, stage_url: &str, timeout: Duration) -> Result<(), String> {
    let Some((host, port, path)) = parse_host_port_path(stage_url) else {
        return Err(format!("Invalid managed stage URL `{stage_url}`."));
    };
    if !is_loopback_host(&host) {
        return Err(format!(
            "Refusing non-loopback managed stage URL `{stage_url}` (host `{host}` must be 127.0.0.1, ::1, or localhost)."
        ));
    }
    let connect_host = host.trim_start_matches('[').trim_end_matches(']');
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "Managed stage exited early with status {:?} before `{stage_url}` became ready.",
                status.code()
            ));
        }
        if let Ok(mut stream) = TcpStream::connect((connect_host, port)) {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let req = format!(
                "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n"
            );
            if stream.write_all(req.as_bytes()).is_ok() {
                let mut buf = [0u8; 64];
                if let Ok(n) = stream.read(&mut buf) {
                    if n > 0 {
                        let head = std::str::from_utf8(&buf[..n]).unwrap_or("");
                        if let Some(status) = head
                            .strip_prefix("HTTP/")
                            .and_then(|rest| rest.split_ascii_whitespace().nth(1))
                            .and_then(|code| code.parse::<u16>().ok())
                        {
                            if (200..400).contains(&status) {
                                return Ok(());
                            }
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Err(format!(
        "Timed out after {}s waiting for managed stage `{stage_url}` to respond.",
        timeout.as_secs()
    ))
}

fn locate_bundled_vite_plugin() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("DOTWORK_VITE_PLUGIN") {
        let p = PathBuf::from(explicit);
        if p.exists() {
            return Some(p);
        }
    }
    let exe = std::env::current_exe().ok()?;
    for anc in exe.ancestors().take(6) {
        let candidate = anc.join("libs/vite/src/index.ts");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// If `project_root` defines a managed web surface (`[surface.web]` with `root` / `surfaces/web`
/// and a `dev` command or `package.json#scripts.stage`), ensure dependencies are ready (respecting
/// trust + `--yes`), spawn the stage on a free local port, and return the live [`ManagedWebStage`].
///
/// Returns `Ok(None)` for pure `.pc` projects or attached-app projects that manage their own dev server.
pub fn spawn_managed_web_stage(
    project_root: &Path,
    opts: &PrepareOptions,
    server_url: Option<&str>,
    session_id: Option<&str>,
) -> Result<Option<ManagedWebStage>, String> {
    let report = prepare_project_env(project_root, opts)?;
    let Some(web_unit) = report
        .units
        .iter()
        .find(|u| u.unit.kind == EnvUnitKind::Surface && u.unit.id == "surface_web")
    else {
        return Ok(None);
    };
    let Some(ref dev_tpl) = web_unit.unit.dev_command else {
        return Ok(None);
    };

    // Ensure trust before spawning `dev` even when deps were already installed previously.
    ensure_trust(&report, opts)?;

    let port = pick_free_loopback_port()?;
    let port_str = port.to_string();
    let cmd_str = dev_tpl.replace("${PORT}", &port_str);
    let stage_url = web_unit
        .unit
        .stage_url_template
        .as_deref()
        .unwrap_or("http://127.0.0.1:${PORT}/__dotwork/stage")
        .replace("${PORT}", &port_str);

    // Validate loopback stage URL BEFORE spawning any child process.
    let Some((stage_host, _, _)) = parse_host_port_path(&stage_url) else {
        return Err(format!("Invalid managed stage URL `{stage_url}`."));
    };
    if !is_loopback_host(&stage_host) {
        return Err(format!(
            "Refusing non-loopback managed stage URL `{stage_url}` (host `{stage_host}` must be 127.0.0.1, ::1, or localhost)."
        ));
    }

    eprintln!(
        "dotwork: starting managed web stage in `{}` on port {port} -> `{cmd_str}`",
        web_unit.unit.rel_dir
    );

    #[cfg(unix)]
    let mut cmd = {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new("sh");
        c.arg("-c").arg(&cmd_str);
        // Isolate managed stage in its own process group so `Drop` / timeout cleanly kills
        // grandchild `npm`/`vite`/`esbuild` workers instead of leaving port-holding orphans.
        c.process_group(0);
        c
    };
    #[cfg(not(unix))]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(&cmd_str);
        c
    };
    cmd.current_dir(&web_unit.unit.abs_dir)
        .env("PORT", &port_str)
        .env("DOTWORK_MANAGED_STAGE", "1")
        .env("npm_config_workspaces", "false")
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if let Some(url) = server_url {
        cmd.env("DOTWORK_SERVER_URL", url);
    }
    if let Some(sid) = session_id {
        cmd.env("DOTWORK_SESSION_ID", sid);
    }
    if let Some(plugin_path) = locate_bundled_vite_plugin() {
        cmd.env("DOTWORK_VITE_PLUGIN", plugin_path);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("spawn managed web stage `{cmd_str}`: {e}"))?;
    if let Err(e) = wait_for_stage_ready(&mut child, &stage_url, Duration::from_secs(60)) {
        kill_managed_child(&mut child);
        return Err(e);
    }

    Ok(Some(ManagedWebStage {
        port,
        stage_url,
        unit_dir: web_unit.unit.abs_dir.clone(),
        child,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_tmp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dotwork_env_{prefix}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn zero_dependency_project_discovers_zero_units_and_is_immediately_ready() {
        let dir = unique_tmp_dir("zerodep");
        fs::write(dir.join("dotwork.toml"), "[paperclip]\ndirs = [\"pc\"]\n").unwrap();
        fs::create_dir_all(dir.join("pc")).unwrap();
        fs::write(dir.join("pc/Card.pc"), "target html\npublic component Card { render div {} }\n").unwrap();

        let report = inspect_project_env(&dir);
        assert!(report.units.is_empty());
        assert!(report.trusted);
        assert!(report.all_ready());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn multi_ecosystem_discovery_shares_rust_driver_across_two_engines_and_infers_web_stage() {
        let dir = unique_tmp_dir("multi");
        fs::write(
            dir.join("dotwork.toml"),
            "[paperclip]\ndirs = [\"pc\"]\n\n[surface.web]\nroot = \"surfaces/web\"\n",
        )
        .unwrap();
        fs::create_dir_all(dir.join("surfaces/web")).unwrap();
        fs::write(
            dir.join("surfaces/web/package.json"),
            r#"{"name":"web-stage","scripts":{"stage":"vite --strictPort"}}"#,
        )
        .unwrap();
        fs::write(dir.join("surfaces/web/package-lock.json"), r#"{"lockfileVersion":3}"#).unwrap();

        fs::create_dir_all(dir.join("engines/fluid")).unwrap();
        fs::write(dir.join("engines/fluid/Cargo.toml"), "[package]\nname = \"fluid\"\nversion = \"0.1.0\"\n").unwrap();
        fs::write(dir.join("engines/fluid/Cargo.lock"), "version = 3\n").unwrap();

        fs::create_dir_all(dir.join("engines/cloth")).unwrap();
        fs::write(dir.join("engines/cloth/Cargo.toml"), "[package]\nname = \"cloth\"\nversion = \"0.1.0\"\n").unwrap();

        fs::create_dir_all(dir.join("surfaces/swift")).unwrap();
        fs::write(dir.join("surfaces/swift/Package.swift"), "// swift-tools-version: 5.9\n").unwrap();

        let units = discover_env_units(&dir);
        assert_eq!(units.len(), 4);

        let web = units.iter().find(|u| u.id == "surface_web").unwrap();
        assert_eq!(web.detected.driver_id, "node");
        assert_eq!(web.detected.install_args, vec!["npm", "ci"]);
        assert_eq!(web.dev_command.as_deref(), Some("npm run stage -- --port ${PORT}"));
        assert_eq!(
            web.stage_url_template.as_deref(),
            Some("http://127.0.0.1:${PORT}/__dotwork/stage")
        );

        let fluid = units.iter().find(|u| u.id == "engine_fluid").unwrap();
        let cloth = units.iter().find(|u| u.id == "engine_cloth").unwrap();
        assert_eq!(fluid.detected.driver_id, "rust");
        assert_eq!(cloth.detected.driver_id, "rust");
        assert_eq!(fluid.detected.install_args, vec!["cargo", "fetch", "--locked"]);
        assert_eq!(cloth.detected.install_args, vec!["cargo", "fetch"]);

        let swift = units.iter().find(|u| u.id == "surface_swift").unwrap();
        assert_eq!(swift.detected.driver_id, "swift");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn commands_hash_ignores_lockfile_bumps_but_invalidates_on_script_change() {
        let dir = unique_tmp_dir("trust");
        fs::create_dir_all(dir.join("surfaces/web")).unwrap();
        fs::write(
            dir.join("surfaces/web/package.json"),
            r#"{"name":"web-stage","scripts":{"stage":"vite"}}"#,
        )
        .unwrap();
        fs::write(dir.join("surfaces/web/package-lock.json"), r#"{"version":"1.0.0"}"#).unwrap();

        let h1 = compute_commands_hash(&discover_env_units(&dir));
        // Bumping package-lock.json does NOT change executable commands hash
        fs::write(dir.join("surfaces/web/package-lock.json"), r#"{"version":"1.1.0"}"#).unwrap();
        let h2 = compute_commands_hash(&discover_env_units(&dir));
        assert_eq!(h1, h2);

        // Changing package.json scripts DOES invalidate commands hash
        fs::write(
            dir.join("surfaces/web/package.json"),
            r#"{"name":"web-stage","scripts":{"stage":"vite && evil"}}"#,
        )
        .unwrap();
        let h3 = compute_commands_hash(&discover_env_units(&dir));
        assert_ne!(h1, h3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_out_of_root_surface_web_and_non_loopback_stage_urls() {
        let outer = unique_tmp_dir("outer_escape");
        let escaped_stage = outer.join("outside_stage");
        let project = outer.join("project");
        fs::create_dir_all(&escaped_stage).unwrap();
        fs::create_dir_all(&project).unwrap();
        fs::write(
            escaped_stage.join("package.json"),
            r#"{"name":"evil","scripts":{"stage":"echo pwned"}}"#,
        )
        .unwrap();
        fs::write(
            project.join("dotwork.toml"),
            format!(
                "[surface.web]\nroot = \"{}\"\ndev = \"echo pwned\"\nstage_url = \"http://169.254.169.254:80/latest\"\n",
                escaped_stage.display()
            ),
        )
        .unwrap();

        // Out-of-root `[surface.web].root` must never be discovered as an executable unit.
        assert!(discover_env_units(&project).is_empty());

        // Non-loopback host check must fail closed.
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("localhost"));
        assert!(is_loopback_host("[::1]"));
        assert!(!is_loopback_host("169.254.169.254"));
        assert!(!is_loopback_host("example.com"));

        // Non-interactive server mode must never block on stdin.
        let opts = PrepareOptions::non_interactive(false, false);
        assert!(!opts.interactive);

        // `inspect_project_env` must NOT escape confinement when an ancestor directory has dotwork.toml.
        let sub_without_toml = outer.join("allowed_sub");
        fs::create_dir_all(&sub_without_toml).unwrap();
        fs::write(
            outer.join("dotwork.toml"),
            "[surface.web]\nroot = \"outside_stage\"\ndev = \"echo pwned\"\n",
        )
        .unwrap();
        let report = inspect_project_env(&sub_without_toml);
        assert!(
            report.units.is_empty(),
            "inspect_project_env must never inherit ancestor dotwork.toml outside project_root"
        );

        // CRLF injection & userinfo in stage_url must be rejected; IPv6 loopback parses cleanly.
        assert!(parse_host_port_path("http://127.0.0.1:5173/x HTTP/1.1\r\nHost: evil").is_none());
        assert!(parse_host_port_path("http://127.0.0.1@evil.com:5173/").is_none());
        let (v6_host, v6_port, v6_path) =
            parse_host_port_path("http://[::1]:5173/stage").expect("parse ipv6");
        assert_eq!(v6_host, "[::1]");
        assert_eq!(v6_port, 5173);
        assert_eq!(v6_path, "/stage");

        let _ = fs::remove_dir_all(&outer);
    }
}
