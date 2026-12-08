//! Lightweight polling filesystem watcher for `.pc` files owned by active [`SessionStore`]
//! sessions. Uses SHA-256 self-echo and ABA suppression so Studio's own writes never bounce back.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use crate::sessions::SessionStore;

const MAX_DEPTH: usize = 6;
const MAX_ENTRIES: usize = 5_000;

#[derive(Clone, Debug, PartialEq, Eq)]
struct DiskSig {
    size: u64,
    modified_nanos: Option<u128>,
}

fn disk_sig(path: &Path) -> Option<DiskSig> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    Some(DiskSig {
        size: meta.len(),
        modified_nanos,
    })
}

fn scan_pc_dir(root: &Path, max_depth: usize, budget: usize) -> Vec<(String, PathBuf)> {
    if !root.is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, prefix, level)) = stack.pop() {
        if out.len() >= budget {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name_os = entry.file_name();
            let name = name_os.to_string_lossy();
            if name.starts_with('.')
                || matches!(
                    name.as_ref(),
                    "node_modules" | "target" | "dist" | "dist-embed" | "build"
                )
            {
                continue;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let rel = if prefix.is_empty() {
                name.into_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if ft.is_dir() {
                if level < max_depth {
                    stack.push((path, rel, level + 1));
                }
            } else if ft.is_file() && path.extension().and_then(OsStr::to_str) == Some("pc") {
                out.push((rel, path));
                if out.len() >= budget {
                    break;
                }
            }
        }
    }
    out
}

/// Polls filesystem-backed sessions in [`SessionStore`] for external `.pc` edits.
#[derive(Default)]
pub(crate) struct SessionPcWatcher {
    sigs: HashMap<(String, String), DiskSig>,
    seeded_sessions: HashSet<String>,
}

impl SessionPcWatcher {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn poll(&mut self, sessions: &SessionStore) -> usize {
        let open_sessions: HashSet<String> = sessions
            .list_sessions()
            .into_iter()
            .map(|s| s.session_id)
            .collect();
        let targets = sessions.watched_pc_targets();
        let mut keep: HashMap<(String, String), DiskSig> = HashMap::new();
        let mut ingested = 0usize;

        for target in targets {
            let is_initial_seed = !self.seeded_sessions.contains(&target.session_id);
            self.seeded_sessions.insert(target.session_id.clone());

            let files: Vec<(String, PathBuf)> = match target.only_rel_paths {
                Some(rels) => rels
                    .into_iter()
                    .map(|rel| {
                        let full = target.root_dir.join(&rel);
                        (rel, full)
                    })
                    .collect(),
                None => scan_pc_dir(&target.root_dir, MAX_DEPTH, MAX_ENTRIES),
            };

            for (rel, full) in files {
                let Some(sig) = disk_sig(&full) else {
                    continue;
                };
                let key = (target.session_id.clone(), rel.clone());
                if is_initial_seed {
                    keep.insert(key, sig);
                    continue;
                }
                if self.sigs.get(&key) == Some(&sig) {
                    keep.insert(key, sig);
                    continue;
                }
                match std::fs::read_to_string(&full) {
                    Ok(content) => {
                        match sessions.ingest_external_pc_change(&target.session_id, &rel, &content)
                        {
                            Ok(Some(_outcome)) => {
                                ingested += 1;
                                keep.insert(key, sig);
                            }
                            Ok(None) | Err(_) => {
                                keep.insert(key, sig);
                            }
                        }
                    }
                    Err(_) => {
                        if let Some(prev) = self.sigs.get(&key).cloned() {
                            keep.insert(key, prev);
                        }
                    }
                }
            }
        }

        self.sigs = keep;
        self.seeded_sessions.retain(|sid| open_sessions.contains(sid));
        ingested
    }
}

/// Handle on the watcher thread. Dropping wakes the thread immediately and joins it cleanly.
pub(crate) struct Watching {
    stop: Arc<AtomicBool>,
    wake_tx: Option<mpsc::SyncSender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.wake_tx.take();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

pub(crate) fn start_session_pc_watcher_with_ticks(
    sessions: Arc<SessionStore>,
    interval: Duration,
    ticks: Arc<AtomicU64>,
) -> Watching {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let (wake_tx, wake_rx) = mpsc::sync_channel::<()>(0);
    let thread = thread::Builder::new()
        .name("dotwork-pc-watcher".into())
        .spawn(move || {
            let mut watcher = SessionPcWatcher::new();
            while !flag.load(Ordering::Relaxed) {
                match wake_rx.recv_timeout(interval) {
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                watcher.poll(&sessions);
                ticks.fetch_add(1, Ordering::Relaxed);
            }
        })
        .expect("pc watcher thread");
    Watching {
        stop,
        wake_tx: Some(wake_tx),
        thread: Some(thread),
    }
}

pub(crate) fn start_session_pc_watcher(
    sessions: Arc<SessionStore>,
    interval: Duration,
) -> Watching {
    start_session_pc_watcher_with_ticks(sessions, interval, Arc::new(AtomicU64::new(0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designer::LlmDesignerProvider;
    use crate::dotproj::{DotprojArchive, PcEntrypoint};
    use crate::sessions::OpenSessionInput;
    use crate::vision::AutoVisionProvider;

    fn test_store() -> Arc<SessionStore> {
        SessionStore::new(
            LlmDesignerProvider::from_env(),
            AutoVisionProvider::from_env(),
            false,
        )
    }

    #[test]
    fn session_pc_watcher_ingests_external_edit_emits_refactor_suggestions_and_suppresses_echo() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("demo.dotproj");

        let ui_v1 = "target html\n\npublic component Badge {\n  render span { text \"ok\" }\n}\n";
        let page_v1 =
            "target html\nimport \"./ui.pc\" as ui\n\npublic component Page {\n  render div { ui.Badge() }\n}\n";

        let mut archive = DotprojArchive::new("demo", "Demo");
        archive.manifest.engine = Some("html".to_string());
        archive.manifest.pc_entries = vec![
            PcEntrypoint {
                id: "page".into(),
                path: "page.pc".into(),
                target: "html".into(),
                label: "Page".into(),
                active: true,
            },
            PcEntrypoint {
                id: "ui".into(),
                path: "ui.pc".into(),
                target: "html".into(),
                label: "UI".into(),
                active: false,
            },
        ];
        archive.pc_files.insert("ui.pc".into(), ui_v1.into());
        archive.pc_files.insert("page.pc".into(), page_v1.into());
        archive.write_dir(&proj_dir).unwrap();

        let store = test_store();
        let (sid, initial_rev, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj_dir.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut rx = store.subscribe();
        let mut watcher = SessionPcWatcher::new();

        assert_eq!(watcher.poll(&store), 0);
        let rev_after_seed = store.snapshot(&sid).unwrap().0;
        assert_eq!(rev_after_seed, initial_rev);

        let ui_studio =
            "target html\n\npublic component Badge {\n  render span { text \"studio\" }\n}\n";
        store
            .write_pc_file(&sid, "ui.pc", ui_studio, "designer")
            .unwrap();
        let rev_after_studio = store.snapshot(&sid).unwrap().0;
        while rx.try_recv().is_ok() {}
        std::fs::write(proj_dir.join("pc").join("ui.pc"), ui_studio).unwrap();
        assert_eq!(watcher.poll(&store), 0, "self-echo write must be suppressed");
        let rev_after_echo = store.snapshot(&sid).unwrap().0;
        assert_eq!(rev_after_echo, rev_after_studio);
        assert!(rx.try_recv().is_err(), "self-echo must emit zero session events");

        let ui_external =
            "target html\n\npublic component Pill {\n  render span { text \"external\" }\n}\n";
        std::fs::write(proj_dir.join("pc").join("ui.pc"), ui_external).unwrap();
        assert_eq!(watcher.poll(&store), 1);

        let mut saw_suggestions = false;
        while let Ok(ev) = rx.try_recv() {
            if ev.session_id == sid && ev.event_type == "pc_updated" {
                if let Some(arr) = ev
                    .payload
                    .get("refactorSuggestions")
                    .and_then(|v| v.as_array())
                {
                    if !arr.is_empty() {
                        saw_suggestions = true;
                    }
                }
            }
        }
        assert!(saw_suggestions);
    }

    #[test]
    fn single_file_session_ignores_unrelated_sibling_pc_files() {
        let tmp = tempfile::tempdir().unwrap();
        let main_pc = tmp.path().join("main.pc");
        let sibling_pc = tmp.path().join("unrelated.pc");
        std::fs::write(
            &main_pc,
            "target html\n\npublic component Main {\n  render div { text \"hi\" }\n}\n",
        )
        .unwrap();
        std::fs::write(
            &sibling_pc,
            "target html\n\npublic component Other {\n  render div { text \"other\" }\n}\n",
        )
        .unwrap();

        let store = test_store();
        let (_sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(main_pc.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut watcher = SessionPcWatcher::new();
        assert_eq!(watcher.poll(&store), 0);

        std::fs::write(
            &sibling_pc,
            "target html\n\npublic component Other {\n  render div { text \"changed\" }\n}\n",
        )
        .unwrap();
        assert_eq!(watcher.poll(&store), 0);
        assert!(!store.ingest_external_pc_path(&sibling_pc));

        std::fs::write(
            &main_pc,
            "target html\n\npublic component Main {\n  render div { text \"updated\" }\n}\n",
        )
        .unwrap();
        assert_eq!(watcher.poll(&store), 1);
        assert!(store.ingest_external_pc_path(&main_pc));
    }

    #[test]
    fn watcher_never_overwrites_unsaved_studio_state_on_seed_or_stale_disk_aba() {
        let tmp = tempfile::tempdir().unwrap();
        let main_pc = tmp.path().join("main.pc");
        let v0 = "target html\n\npublic component Main {\n  render div { text \"v0\" }\n}\n";
        let v_a = "target html\n\npublic component Main {\n  render div { text \"studio-A\" }\n}\n";
        let v_b = "target html\n\npublic component Main {\n  render div { text \"studio-B\" }\n}\n";
        let v_ext = "target html\n\npublic component Main {\n  render div { text \"external-C\" }\n}\n";
        std::fs::write(&main_pc, v0).unwrap();

        let store = test_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(main_pc.clone()),
                ..Default::default()
            })
            .unwrap();

        store.write_pc_file(&sid, "main.pc", v_a, "studio").unwrap();
        let mut watcher = SessionPcWatcher::new();
        assert_eq!(watcher.poll(&store), 0);
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_a));

        store.write_pc_file(&sid, "main.pc", v_b, "studio").unwrap();
        std::fs::write(&main_pc, v_a).unwrap();
        assert_eq!(watcher.poll(&store), 0);
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_b));

        std::fs::write(&main_pc, v_b).unwrap();
        assert_eq!(watcher.poll(&store), 0);
        std::fs::write(&main_pc, v_a).unwrap();
        assert_eq!(watcher.poll(&store), 1);
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_a));

        std::fs::write(&main_pc, v_ext).unwrap();
        assert_eq!(watcher.poll(&store), 1);
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_ext));
    }
}
