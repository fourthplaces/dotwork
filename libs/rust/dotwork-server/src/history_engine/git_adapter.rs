//! Pure read-only ambient Git History Adapter (`git_adapter`).
//!
//! Hydrates real Git commit DAG history + local Git branches (as DAG Takes `git/<branch>`)
//! directly into [`GraphHistoryStore`] using strictly read-only piped `git` subprocesses
//! (`rev-parse`, `log`, `ls-tree`, `cat-file --batch`, `for-each-ref`) — ZERO `git checkout`,
//! ZERO working-tree mutation, ZERO `.git/HEAD` mutation, and ZERO C `libgit2` dependencies!
//!
//! Strictly separated from `store.rs` so `store.rs` remains 100% pure zero-I/O memory.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

use crate::workspace_store::{
    default_retention_for_path, guess_media_type, normalize_doc_path, DocKind, DocRef,
};

use super::store::{GraphHistoryStore, MAIN_REF};

#[derive(Debug, Clone)]
pub struct GitHistoryOptions {
    /// Maximum chronological commits on `HEAD` touching `project_root` to ingest (default `64`).
    pub max_commits: usize,
    /// Also ingest recent commits from other local branches as DAG Takes (`git/<branch>`).
    pub include_branches: bool,
    /// Maximum additional local branches to expose as Takes (default `5`).
    pub max_branches: usize,
    /// Maximum commits per side branch beyond merge-base (default `16`).
    pub max_branch_commits: usize,
    /// Skip any individual Git blob larger than this cap (default `8 MB`).
    pub max_blob_bytes: usize,
}

impl Default for GitHistoryOptions {
    fn default() -> Self {
        Self {
            max_commits: 64,
            include_branches: true,
            max_branches: 5,
            max_branch_commits: 16,
            max_blob_bytes: 8 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHistoryImportReport {
    pub repo_root: String,
    pub project_prefix: String,
    pub head_commit: Option<String>,
    pub commits_imported: usize,
    pub branches_imported: Vec<String>,
    pub blobs_loaded: usize,
}

#[derive(Debug, Clone)]
struct GitCommitMeta {
    sha: String,
    parents: Vec<String>,
    author: String,
    at_ms: u64,
    subject: String,
}

#[derive(Debug, Clone)]
struct GitTreeEntry {
    ws_path: String,
    oid: String,
    is_text: bool,
}

fn run_git(repo_dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("spawn git {:?}: {e}", args.first().copied().unwrap_or("")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("git {:?} failed: {stderr}", args));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Detect the enclosing Git repository root and relative subdir prefix for `project_dir`.
/// Returns `None` cleanly when `project_dir` is not inside a Git worktree or `git` is absent.
pub fn detect_git_repo(project_dir: &Path) -> Option<(PathBuf, String)> {
    let dir = if project_dir.is_file() {
        project_dir.parent()?
    } else {
        project_dir
    };
    if !dir.is_dir() {
        return None;
    }
    let toplevel = run_git(dir, &["rev-parse", "--show-toplevel"]).ok()?;
    let root = PathBuf::from(toplevel.trim());
    if !root.is_dir() {
        return None;
    }
    let prefix_raw = run_git(dir, &["rev-parse", "--show-prefix"]).unwrap_or_default();
    let prefix = prefix_raw
        .trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_string();
    Some((root, prefix))
}

fn is_ignored_segment(seg: &str) -> bool {
    matches!(
        seg,
        "node_modules" | "target" | ".git" | ".build" | "dist" | "dist-embed" | ".swiftpm"
    )
}

/// Map a project-relative path inside `<project_root>` to its canonical `WorkspaceDocumentStore` path
/// and return `Some((ws_path, is_text))` if it belongs in the design/code/asset workspace.
fn map_project_rel_to_ws(rel: &str) -> Option<(String, bool)> {
    let clean = rel.trim_start_matches('/').replace('\\', "/");
    if clean.is_empty() {
        return None;
    }
    if clean.split('/').any(is_ignored_segment) {
        return None;
    }
    let lower = clean.to_ascii_lowercase();
    let is_text = lower.ends_with(".pc")
        || lower.ends_with(".ts")
        || lower.ends_with(".tsx")
        || lower.ends_with(".js")
        || lower.ends_with(".jsx")
        || lower.ends_with(".mjs")
        || lower.ends_with(".css")
        || lower.ends_with(".json")
        || lower.ends_with(".toml")
        || lower.ends_with(".swift")
        || lower.ends_with(".kt")
        || lower.ends_with(".wgsl")
        || lower.ends_with(".glsl")
        || lower.ends_with(".metal")
        || lower.ends_with(".svg");
    let is_asset_bin = lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
        || lower.ends_with(".woff2")
        || lower.ends_with(".woff")
        || lower.ends_with(".ttf")
        || lower.ends_with(".otf")
        || lower.ends_with(".lottie");

    if !is_text && !is_asset_bin {
        return None;
    }

    let ws_raw = if clean.starts_with("pc/")
        || clean.starts_with("code/")
        || clean.starts_with("assets/")
        || clean.starts_with("engines/")
        || clean.starts_with("shaders/")
    {
        clean
    } else if lower.ends_with(".pc") || lower.ends_with(".swift") || lower.ends_with(".kt") {
        format!("pc/{clean}")
    } else if lower.ends_with(".ts")
        || lower.ends_with(".tsx")
        || lower.ends_with(".js")
        || lower.ends_with(".jsx")
        || lower.ends_with(".mjs")
    {
        format!("code/{clean}")
    } else if lower.ends_with(".wgsl") || lower.ends_with(".glsl") || lower.ends_with(".metal") {
        format!("shaders/{clean}")
    } else if is_asset_bin || lower.ends_with(".svg") {
        format!("assets/{clean}")
    } else if clean == "dotwork.toml" || clean == "project.json" {
        clean
    } else {
        return None;
    };

    let norm = normalize_doc_path(&ws_raw).ok()?;
    Some((norm, is_text))
}

fn parse_git_log_lines(raw: &str) -> Vec<GitCommitMeta> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\u{1f}').collect();
        if parts.len() < 5 {
            continue;
        }
        let sha = parts[0].trim().to_string();
        if sha.is_empty() {
            continue;
        }
        let parents = parts[1]
            .split_whitespace()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let author = parts[2].trim().to_string();
        let ts_sec = parts[3].trim().parse::<u64>().unwrap_or(0);
        let subject_raw = parts[4..].join(" ");
        let subject = if subject_raw.trim().is_empty() {
            format!("git {}", &sha[..7.min(sha.len())])
        } else {
            subject_raw.trim().to_string()
        };
        out.push(GitCommitMeta {
            sha,
            parents,
            author: if author.is_empty() {
                "git".to_string()
            } else {
                author
            },
            at_ms: ts_sec.saturating_mul(1000),
            subject,
        });
    }
    out
}

fn list_commit_tree_entries(
    repo_root: &Path,
    sha: &str,
    prefix: &str,
) -> Result<Vec<GitTreeEntry>, String> {
    let mut args = vec!["ls-tree", "-r", sha];
    if !prefix.is_empty() {
        args.push("--");
        args.push(prefix);
    }
    let raw = run_git(repo_root, &args)?;
    let mut entries = Vec::new();
    let strip_prefix = if prefix.is_empty() {
        String::new()
    } else {
        format!("{prefix}/")
    };
    for line in raw.lines() {
        let Some((meta, path_part)) = line.split_once('\t') else {
            continue;
        };
        let meta_parts: Vec<&str> = meta.split_whitespace().collect();
        if meta_parts.len() < 3 || meta_parts[1] != "blob" {
            continue;
        }
        let oid = meta_parts[2].to_string();
        let rel = if !strip_prefix.is_empty() {
            match path_part.strip_prefix(&strip_prefix) {
                Some(r) => r,
                None => continue,
            }
        } else {
            path_part
        };
        if let Some((ws_path, is_text)) = map_project_rel_to_ws(rel) {
            entries.push(GitTreeEntry {
                ws_path,
                oid,
                is_text,
            });
        }
    }
    Ok(entries)
}

/// Stream all unique Git blob OIDs in ONE single piped `git cat-file --batch` subprocess!
fn batch_read_git_blobs(
    repo_root: &Path,
    oids: &[String],
    max_blob_bytes: usize,
) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut out = HashMap::new();
    if oids.is_empty() {
        return Ok(out);
    }
    let mut child = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn git cat-file --batch: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        for oid in oids {
            let _ = writeln!(stdin, "{oid}");
        }
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "missing stdout on git cat-file --batch".to_string())?;
    let mut reader = BufReader::new(stdout);
    let mut header = String::new();

    for _ in 0..oids.len() {
        header.clear();
        let n = reader
            .read_line(&mut header)
            .map_err(|e| format!("read cat-file header: {e}"))?;
        if n == 0 {
            break;
        }
        let parts: Vec<&str> = header.trim().split_whitespace().collect();
        if parts.len() < 3 || parts[1] == "missing" {
            continue;
        }
        let oid = parts[0].to_string();
        let obj_type = parts[1];
        let size: usize = parts[2].parse().unwrap_or(0);
        if obj_type == "blob" && size <= max_blob_bytes {
            let mut buf = vec![0u8; size];
            reader
                .read_exact(&mut buf)
                .map_err(|e| format!("read cat-file blob {oid}: {e}"))?;
            out.insert(oid, buf);
        } else {
            // Drain oversized/non-blob bytes cleanly to stay aligned with next batch entry
            let mut remaining = size;
            let mut scratch = [0u8; 8192];
            while remaining > 0 {
                let take = remaining.min(scratch.len());
                reader
                    .read_exact(&mut scratch[..take])
                    .map_err(|e| format!("skip cat-file object {oid}: {e}"))?;
                remaining -= take;
            }
        }
        // Consume trailing LF separator
        let mut lf = [0u8; 1];
        let _ = reader.read_exact(&mut lf);
    }

    let _ = child.wait();
    Ok(out)
}

/// Ambiently load real Git commit history (and optionally local branches as DAG Takes `git/<name>`)
/// for `project_dir` into `store`.
///
/// Returns `Ok(None)` cleanly when `project_dir` is not inside a Git repository or has zero commits
/// touching `project_dir`. Never modifies `.git` or the working tree!
pub fn load_git_history_into_store(
    project_dir: &Path,
    store: &mut GraphHistoryStore,
    opts: &GitHistoryOptions,
) -> Result<Option<GitHistoryImportReport>, String> {
    let Some((repo_root, prefix)) = detect_git_repo(project_dir) else {
        return Ok(None);
    };
    let limit_str = opts.max_commits.max(1).to_string();
    let mut log_args = vec![
        "log",
        "--reverse",
        "-n",
        &limit_str,
        "--format=%H%x1f%P%x1f%an%x1f%at%x1f%s",
    ];
    if !prefix.is_empty() {
        log_args.push("--");
        log_args.push(&prefix);
    }
    let log_raw = match run_git(&repo_root, &log_args) {
        Ok(s) => s,
        Err(_) => return Ok(None),
    };
    let main_commits = parse_git_log_lines(&log_raw);
    if main_commits.is_empty() {
        return Ok(None);
    }

    let head_sha = main_commits.last().map(|c| c.sha.clone());

    // Optionally discover other local branches to expose as DAG Takes (`git/<branch>`)
    let mut branch_commits_list: Vec<(String, Vec<GitCommitMeta>)> = Vec::new();
    if opts.include_branches && opts.max_branches > 0 {
        if let Ok(refs_raw) = run_git(
            &repo_root,
            &["for-each-ref", "--format=%(refname:short)\t%(objectname)", "refs/heads"],
        ) {
            let current_branch = run_git(&repo_root, &["rev-parse", "--abbrev-ref", "HEAD"])
                .ok()
                .map(|s| s.trim().to_string());
            for line in refs_raw.lines() {
                if branch_commits_list.len() >= opts.max_branches {
                    break;
                }
                let Some((bname, bsha)) = line.split_once('\t') else {
                    continue;
                };
                let bname = bname.trim();
                let bsha = bsha.trim();
                if bname.is_empty()
                    || current_branch.as_deref() == Some(bname)
                    || head_sha.as_deref() == Some(bsha)
                {
                    continue;
                }
                let range = format!("HEAD..{bname}");
                let blimit = opts.max_branch_commits.max(1).to_string();
                let mut bargs = vec![
                    "log",
                    "--reverse",
                    "-n",
                    &blimit,
                    "--format=%H%x1f%P%x1f%an%x1f%at%x1f%s",
                    &range,
                ];
                if !prefix.is_empty() {
                    bargs.push("--");
                    bargs.push(&prefix);
                }
                if let Ok(braw) = run_git(&repo_root, &bargs) {
                    let parsed = parse_git_log_lines(&braw);
                    if !parsed.is_empty() {
                        branch_commits_list.push((bname.to_string(), parsed));
                    }
                }
            }
        }
    }

    // Collect trees for all unique commits & batch-fetch all unique blob OIDs in ONE `cat-file` call!
    let mut commit_trees: HashMap<String, Vec<GitTreeEntry>> = HashMap::new();
    let mut unique_oids: HashSet<String> = HashSet::new();

    for c in main_commits
        .iter()
        .chain(branch_commits_list.iter().flat_map(|(_, v)| v.iter()))
    {
        if commit_trees.contains_key(&c.sha) {
            continue;
        }
        let entries = list_commit_tree_entries(&repo_root, &c.sha, &prefix)?;
        for e in &entries {
            unique_oids.insert(e.oid.clone());
        }
        commit_trees.insert(c.sha.clone(), entries);
    }

    let oid_list: Vec<String> = unique_oids.into_iter().collect();
    let raw_blobs = batch_read_git_blobs(&repo_root, &oid_list, opts.max_blob_bytes)?;

    // Intern all fetched blobs into `store.blob_store_mut()` (spilling >= 64KB to disk CAS!)
    let mut oid_to_sha_len: HashMap<String, (String, u64)> = HashMap::with_capacity(raw_blobs.len());
    for (oid, bytes) in &raw_blobs {
        let (sha256, len) = store.blob_store_mut().put(bytes);
        oid_to_sha_len.insert(oid.clone(), (sha256, len));
    }

    let build_docs_for = |sha: &str| -> BTreeMap<String, DocRef> {
        let mut docs = BTreeMap::new();
        if let Some(entries) = commit_trees.get(sha) {
            for e in entries {
                let Some((sha256, bytes_len)) = oid_to_sha_len.get(&e.oid) else {
                    continue;
                };
                docs.insert(
                    e.ws_path.clone(),
                    DocRef {
                        kind: if e.is_text { DocKind::Text } else { DocKind::Blob },
                        sha256: sha256.clone(),
                        media_type: guess_media_type(&e.ws_path),
                        bytes_len: *bytes_len,
                        retention: default_retention_for_path(&e.ws_path),
                    },
                );
            }
        }
        docs
    };

    // Ingest main lineage chronologically
    let mut git_sha_to_beat_id: HashMap<String, String> = HashMap::new();
    let mut prev_main_beat: Option<String> = None;
    let mut commits_imported = 0usize;

    for (idx, c) in main_commits.iter().enumerate() {
        let docs = build_docs_for(&c.sha);
        let parent_beat = c
            .parents
            .first()
            .and_then(|p| git_sha_to_beat_id.get(p).cloned())
            .or_else(|| prev_main_beat.clone());
        let merge_parents: Vec<String> = c
            .parents
            .iter()
            .skip(1)
            .filter_map(|p| git_sha_to_beat_id.get(p).cloned())
            .collect();
        let bid = store.ingest_external_commit(
            MAIN_REF,
            parent_beat.as_deref(),
            merge_parents,
            format!("git:{}", c.sha),
            c.author.clone(),
            c.at_ms,
            c.subject.clone(),
            docs,
            idx == 0,
        );
        git_sha_to_beat_id.insert(c.sha.clone(), bid.clone());
        prev_main_beat = Some(bid);
        commits_imported += 1;
    }

    // Ingest diverged local branches as DAG Takes (`git/<branch>`)
    let mut branches_imported = Vec::new();
    for (bname, bcommits) in branch_commits_list {
        let ref_name = format!("git/{bname}");
        let mut prev_branch_beat: Option<String> = None;
        for c in &bcommits {
            if let Some(existing) = git_sha_to_beat_id.get(&c.sha) {
                prev_branch_beat = Some(existing.clone());
                continue;
            }
            let docs = build_docs_for(&c.sha);
            let parent_beat = c
                .parents
                .first()
                .and_then(|p| git_sha_to_beat_id.get(p).cloned())
                .or_else(|| prev_branch_beat.clone())
                .or_else(|| prev_main_beat.clone());
            let bid = store.ingest_external_commit(
                &ref_name,
                parent_beat.as_deref(),
                Vec::new(),
                format!("git:{}", c.sha),
                c.author.clone(),
                c.at_ms,
                format!("[{bname}] {}", c.subject),
                docs,
                false,
            );
            git_sha_to_beat_id.insert(c.sha.clone(), bid.clone());
            prev_branch_beat = Some(bid);
            commits_imported += 1;
        }
        if prev_branch_beat.is_some() {
            branches_imported.push(ref_name);
        }
    }

    Ok(Some(GitHistoryImportReport {
        repo_root: repo_root.to_string_lossy().into_owned(),
        project_prefix: prefix,
        head_commit: head_sha,
        commits_imported,
        branches_imported,
        blobs_loaded: raw_blobs.len(),
    }))
}
