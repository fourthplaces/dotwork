//! Live TypeScript/JavaScript bundler for `.dotproj/code/*` backing components and portable
//! `behavior.js` scripts (web Workers + Apple `JavaScriptCore` on iOS Metal).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundleTarget {
    /// Browser ESM module (`--format=esm --target=es2020`) for `@dotwork/code-runtime`.
    WebEsm,
    /// Portable zero-DOM ES2020 IIFE (`--format=iife --global-name=__dotworkBehavior --platform=neutral`)
    /// suitable for BOTH Web Workers and Apple `JavaScriptCore` (`JSContext`) driving Metal.
    PortableBehavior,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeDiagnostic {
    pub severity: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleOutput {
    pub ok: bool,
    pub js: String,
    pub bundler: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<CodeDiagnostic>,
}

/// Sanitize a relative path under `code/` against path traversal.
pub fn normalize_code_path(raw: &str) -> Result<String, String> {
    let mut trimmed = raw.trim();
    loop {
        let next = trimmed
            .trim_start_matches('/')
            .trim_start_matches("./");
        let next = next.strip_prefix("code/").unwrap_or(next);
        if next == trimmed {
            break;
        }
        trimmed = next;
    }
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
        || Path::new(trimmed)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(format!("invalid code path \"{raw}\""));
    }
    Ok(trimmed.to_string())
}

/// Locate an `esbuild` executable from env, workspace `node_modules`, or `PATH`.
pub fn find_esbuild_binary() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("DOTWORK_ESBUILD_BIN") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }

    let mut search_roots = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        search_roots.push(cwd);
    }
    search_roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

    for root in search_roots {
        for ancestor in root.ancestors().take(6) {
            let candidates = [
                ancestor.join("node_modules/.bin/esbuild"),
                ancestor.join("node_modules/.pnpm/node_modules/.bin/esbuild"),
            ];
            for cand in candidates {
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join("esbuild");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    None
}

/// Bundle `entry_rel` from an in-memory `code/` map into either browser ESM or portable `behavior.js`.
pub fn bundle_code_entry(
    code_files: &BTreeMap<String, String>,
    entry_rel: &str,
    target: BundleTarget,
) -> BundleOutput {
    let clean_entry = match normalize_code_path(entry_rel) {
        Ok(p) => p,
        Err(e) => {
            return BundleOutput {
                ok: false,
                js: String::new(),
                bundler: "none".to_string(),
                diagnostics: vec![CodeDiagnostic {
                    severity: "error".to_string(),
                    message: e,
                    file: Some(entry_rel.to_string()),
                    line: None,
                    column: None,
                }],
            };
        }
    };

    let Some(entry_src) = code_files.get(&clean_entry) else {
        return BundleOutput {
            ok: false,
            js: String::new(),
            bundler: "none".to_string(),
            diagnostics: vec![CodeDiagnostic {
                severity: "error".to_string(),
                message: format!("code file \"code/{clean_entry}\" not found"),
                file: Some(clean_entry),
                line: None,
                column: None,
            }],
        };
    };

    if let Some(esbuild) = find_esbuild_binary() {
        return run_esbuild(&esbuild, code_files, &clean_entry, target);
    }

    // Fallback when esbuild is not installed: allow plain JS/MJS directly so lightweight hosts still work.
    if clean_entry.ends_with(".js") || clean_entry.ends_with(".mjs") {
        let js = match target {
            BundleTarget::WebEsm => entry_src.clone(),
            BundleTarget::PortableBehavior => wrap_plain_js_behavior(entry_src),
        };
        return BundleOutput {
            ok: true,
            js,
            bundler: "passthrough-js".to_string(),
            diagnostics: Vec::new(),
        };
    }

    BundleOutput {
        ok: false,
        js: String::new(),
        bundler: "missing-esbuild".to_string(),
        diagnostics: vec![CodeDiagnostic {
            severity: "error".to_string(),
            message: "esbuild binary not found (set DOTWORK_ESBUILD_BIN or run `pnpm install`)"
                .to_string(),
            file: Some(clean_entry),
            line: None,
            column: None,
        }],
    }
}

fn run_esbuild(
    esbuild: &Path,
    code_files: &BTreeMap<String, String>,
    clean_entry: &str,
    target: BundleTarget,
) -> BundleOutput {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => {
            return BundleOutput {
                ok: false,
                js: String::new(),
                bundler: "esbuild".to_string(),
                diagnostics: vec![CodeDiagnostic {
                    severity: "error".to_string(),
                    message: format!("failed to create bundler tempdir: {e}"),
                    file: Some(clean_entry.to_string()),
                    line: None,
                    column: None,
                }],
            };
        }
    };

    for (rel, content) in code_files {
        let Ok(clean) = normalize_code_path(rel) else {
            continue;
        };
        let dst = tmp.path().join(&clean);
        if let Some(parent) = dst.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&dst, content.as_bytes()) {
            return BundleOutput {
                ok: false,
                js: String::new(),
                bundler: "esbuild".to_string(),
                diagnostics: vec![CodeDiagnostic {
                    severity: "error".to_string(),
                    message: format!("failed to stage code/{clean}: {e}"),
                    file: Some(clean),
                    line: None,
                    column: None,
                }],
            };
        }
    }

    let entry_path = tmp.path().join(clean_entry);
    let mut cmd = Command::new(esbuild);
    cmd.arg(&entry_path)
        .arg("--bundle")
        .arg("--target=es2020")
        .arg("--loader:.ts=ts")
        .arg("--loader:.tsx=tsx")
        .arg("--jsx=automatic")
        .arg("--log-level=warning");

    match target {
        BundleTarget::WebEsm => {
            cmd.arg("--format=esm").arg("--platform=browser");
        }
        BundleTarget::PortableBehavior => {
            cmd.arg("--format=iife")
                .arg("--global-name=__dotworkBehavior")
                .arg("--platform=neutral");
        }
    }

    match cmd.output() {
        Ok(output) if output.status.success() => BundleOutput {
            ok: true,
            js: String::from_utf8_lossy(&output.stdout).into_owned(),
            bundler: "esbuild".to_string(),
            diagnostics: parse_esbuild_stderr(
                &String::from_utf8_lossy(&output.stderr),
                tmp.path(),
                "warning",
            ),
        },
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let mut diags = parse_esbuild_stderr(&stderr, tmp.path(), "error");
            if diags.is_empty() {
                diags.push(CodeDiagnostic {
                    severity: "error".to_string(),
                    message: stderr.trim().to_string(),
                    file: Some(clean_entry.to_string()),
                    line: None,
                    column: None,
                });
            }
            BundleOutput {
                ok: false,
                js: String::new(),
                bundler: "esbuild".to_string(),
                diagnostics: diags,
            }
        }
        Err(e) => BundleOutput {
            ok: false,
            js: String::new(),
            bundler: "esbuild".to_string(),
            diagnostics: vec![CodeDiagnostic {
                severity: "error".to_string(),
                message: format!("failed to execute esbuild: {e}"),
                file: Some(clean_entry.to_string()),
                line: None,
                column: None,
            }],
        },
    }
}

fn parse_esbuild_stderr(stderr: &str, tmp_root: &Path, default_severity: &str) -> Vec<CodeDiagnostic> {
    let root_prefix = format!("{}/", tmp_root.display());
    let mut diags = Vec::new();
    let lines: Vec<&str> = stderr.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if let Some(rest) = line.strip_prefix("✘ [ERROR] ").or_else(|| line.strip_prefix("▲ [WARNING] ")) {
            let severity = if line.starts_with("✘") {
                "error"
            } else {
                "warning"
            };
            let mut file = None;
            let mut line_no = None;
            let mut col_no = None;
            if let Some(next_line) = lines.get(i + 1) {
                let loc = next_line.trim();
                let cleaned = loc.strip_prefix(&root_prefix).unwrap_or(loc);
                let parts: Vec<&str> = cleaned.split(':').collect();
                if parts.len() >= 3 {
                    file = Some(parts[0].trim().to_string());
                    line_no = parts[1].trim().parse::<u32>().ok();
                    col_no = parts[2].trim().parse::<u32>().ok();
                }
            }
            diags.push(CodeDiagnostic {
                severity: severity.to_string(),
                message: rest.trim().to_string(),
                file,
                line: line_no,
                column: col_no,
            });
        } else if line.contains("error:") && diags.is_empty() {
            diags.push(CodeDiagnostic {
                severity: default_severity.to_string(),
                message: line.replace(&root_prefix, ""),
                file: None,
                line: None,
                column: None,
            });
        }
        i += 1;
    }
    diags
}

fn wrap_plain_js_behavior(src: &str) -> String {
    format!(
        "var __dotworkBehavior = (function() {{\n  var exports = {{}};\n{src}\n  return exports;\n}})();\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundles_typescript_to_esm_and_portable_behavior_iife() {
        let mut files = BTreeMap::new();
        files.insert(
            "math.ts".to_string(),
            "export const clamp01 = (v: number): number => Math.max(0, Math.min(1, v));\n"
                .to_string(),
        );
        files.insert(
            "orb-snap.ts".to_string(),
            r#"import { clamp01 } from "./math";
export function onTick(world: { setParam: (k: string, v: number) => void }, input: { pointerX?: number }) {
  world.setParam("energy", clamp01(input.pointerX ?? 0.5));
}
"#
            .to_string(),
        );

        let esm = bundle_code_entry(&files, "orb-snap.ts", BundleTarget::WebEsm);
        assert!(esm.ok, "esm bundle failed: {:?}", esm.diagnostics);
        assert!(esm.js.contains("onTick"));
        assert!(!esm.js.contains(": number"));

        let behavior = bundle_code_entry(&files, "orb-snap.ts", BundleTarget::PortableBehavior);
        assert!(behavior.ok, "behavior bundle failed: {:?}", behavior.diagnostics);
        assert!(behavior.js.contains("__dotworkBehavior"));
        assert!(behavior.js.contains("onTick"));

        // Broken syntax surfaces structured diagnostic
        files.insert("broken.ts".to_string(), "export function oops( {\n".to_string());
        let bad = bundle_code_entry(&files, "broken.ts", BundleTarget::WebEsm);
        assert!(!bad.ok);
        assert!(!bad.diagnostics.is_empty());
    }
}
