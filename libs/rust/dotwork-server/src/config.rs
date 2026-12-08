//! How a server is set up: where it listens, which folders are its workspace, and which host names
//! it answers to.
//!
//! Roots, first that is given: `--root` flags; else `DOTWORK_WORKSPACE_ROOTS` (an OS path list,
//! `:`-separated, `;` on Windows; test fixtures use it to serve private temp folders only); else
//! `DOTWORK_PROJECTS_DIR` (the gallery folder the Python server already reads). The launchers (the
//! Web Designer's Vite plugin, server/serve.py) set `DOTWORK_PROJECTS_DIR` to the same folder the
//! Python server uses, so the gallery roots are preserved.

use std::ffi::OsStr;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Where the dev companion listens unless told otherwise (the Python server is 8650).
pub const DEFAULT_PORT: u16 = 8651;
/// An OS path list of workspace roots (wins over [`PROJECTS_ENV`]).
pub const ROOTS_ENV: &str = "DOTWORK_WORKSPACE_ROOTS";
/// The gallery folder the Python server serves (`<repo>/projects` by default there).
pub const PROJECTS_ENV: &str = "DOTWORK_PROJECTS_DIR";
/// Optional override directory containing built Studio static assets (`embed.html` or `index.html`).
pub const STUDIO_DIR_ENV: &str = "DOTWORK_STUDIO_DIR";
/// Legacy/alias override directory containing built Studio static assets (`index.html` + `assets/`).
pub const STUDIO_UI_DIR_ENV: &str = "DOTWORK_STUDIO_UI_DIR";

fn has_studio_entry(dir: &std::path::Path) -> bool {
    dir.join("embed.html").is_file() || dir.join("index.html").is_file()
}

/// Locate built Studio static assets from `DOTWORK_STUDIO_DIR` or `DOTWORK_STUDIO_UI_DIR`.
/// Host shells pass their own static bundle directory explicitly so `dotwork-server` stays
/// 100% decoupled from designer directory layouts.
pub fn resolve_default_studio_ui_dir() -> Option<PathBuf> {
    for env_key in [STUDIO_DIR_ENV, STUDIO_UI_DIR_ENV] {
        if let Ok(raw) = std::env::var(env_key) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                if has_studio_entry(&p) {
                    return absolute(&p).or(Some(p));
                }
            }
        }
    }
    None
}

pub const USAGE: &str = "\
dotwork-serve: the Dotwork Studio over local HTTP, SSE and WebSocket (/api/dotwork/*).

Usage: dotwork-serve [options]

  --port N          Listen on this port (default 8651).
  --bind ADDR       Listen on this address (default 127.0.0.1). A non-loopback address needs
                    --allow-remote.
  --root DIR        A workspace folder (repeat for more). Without any: DOTWORK_WORKSPACE_ROOTS
                    (an OS path list), else DOTWORK_PROJECTS_DIR.
  --spices DIR      The shared spice drawer skins compile with (libs/spices).
  --blob-root DIR   Where content-addressed blobs live (default: dotwork-blobs in the temp folder).
  --studio DIR      Serve the built Studio page from DIR at /studio/ (alias: --ui-dir; default:
                    DOTWORK_STUDIO_DIR / DOTWORK_STUDIO_UI_DIR, else this checkout's dist-embed or dist).
  --allow-remote    Allow --bind to a non-loopback address.
  --allow-host NAME Also answer requests whose Host or Origin is NAME (repeat for more).
  --poll-ms N       Check open boards, looks and the gallery for changes every N ms (default 300;
                    0 turns watching off).
  -h, --help        This text.
";

/// A server's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerConfig {
    pub bind: SocketAddr,
    /// Absolute, lexically normal workspace folders. The only places the server reads or writes.
    pub roots: Vec<PathBuf>,
    pub blob_root: Option<PathBuf>,
    pub spices_dir: Option<PathBuf>,
    /// Allow a non-loopback `bind`.
    pub allow_remote: bool,
    /// Host names answered besides the loopback ones.
    pub allowed_hosts: Vec<String>,
    /// How often the watcher looks; `None` turns watching off.
    pub poll_interval: Option<Duration>,
    /// The gallery (every root) is scanned once every this many polls.
    pub gallery_every: u32,
    /// Connections served at once (SSE and WebSocket subscribers count).
    pub max_connections: usize,
    /// The built Studio web page directory, served at `/studio/`.
    pub studio_dir: Option<PathBuf>,
}

impl Default for ServerConfig {
    fn default() -> ServerConfig {
        ServerConfig {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DEFAULT_PORT),
            roots: Vec::new(),
            blob_root: None,
            spices_dir: None,
            allow_remote: false,
            allowed_hosts: Vec::new(),
            poll_interval: Some(Duration::from_millis(300)),
            gallery_every: 5,
            max_connections: 256,
            studio_dir: None,
        }
    }
}

/// An absolute, lexically normal path: relative ones against the current folder.
fn absolute(path: &std::path::Path) -> Option<PathBuf> {
    let absolute = std::path::absolute(path).ok()?;
    Some(normalize(&absolute))
}

fn push_unique(roots: &mut Vec<PathBuf>, path: PathBuf) {
    if !roots.contains(&path) {
        roots.push(path);
    }
}

/// Parse and validate an HTTP `Host` / URL authority (`name[:port]`, `[ipv6][:port]`, or bare
/// IPv6), rejecting empty values, `@` userinfo, whitespace/control chars, path delimiters,
/// unclosed IPv6 brackets, and invalid `u16` ports. Returns the normalized lowercase host name
/// without surrounding brackets or trailing dot.
pub fn parse_authority_host(raw: &str) -> Result<String, String> {
    let host = raw.trim();
    if host.is_empty()
        || host.contains('@')
        || host.contains('/')
        || host.contains('\\')
        || host.contains('?')
        || host.contains('#')
        || host.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(format!("malformed authority \"{host}\""));
    }
    let name = if let Some(rest) = host.strip_prefix('[') {
        let Some((v6, after)) = rest.split_once(']') else {
            return Err(format!("unclosed IPv6 bracket in \"{host}\""));
        };
        if v6.is_empty() {
            return Err(format!("empty IPv6 host in \"{host}\""));
        }
        if !after.is_empty() {
            let Some(port) = after.strip_prefix(':') else {
                return Err(format!("unexpected trailing bytes in \"{host}\""));
            };
            if port.is_empty() || port.parse::<u16>().is_err() {
                return Err(format!("invalid port \"{port}\" in \"{host}\""));
            }
        }
        v6
    } else if host.matches(':').count() > 1 {
        // A bare IPv6 address.
        host
    } else if let Some((h, port)) = host.split_once(':') {
        if h.is_empty() || port.is_empty() || port.parse::<u16>().is_err() {
            return Err(format!("invalid host:port \"{host}\""));
        }
        h
    } else {
        host
    };
    let normalized = name.trim_end_matches('.').to_ascii_lowercase();
    if normalized.is_empty() {
        return Err(format!("empty host in \"{host}\""));
    }
    Ok(normalized)
}

/// Parse and validate an HTTP/HTTPS/Tauri `Origin` (`scheme://authority[/...]`) and return its
/// normalized lowercase host name. Rejects `null`, empty authorities, `@` userinfo, and invalid ports.
pub fn parse_origin_host(origin: &str) -> Result<String, String> {
    let trimmed = origin.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("malformed origin \"{trimmed}\""));
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return Err(format!("missing scheme in origin \"{trimmed}\""));
    };
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "tauri") {
        return Err(format!("disallowed scheme \"{scheme}\" in origin \"{trimmed}\""));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    parse_authority_host(authority)
}

impl ServerConfig {
    /// A loopback server on `port` (0: any free one) over `roots`, watching every `poll`.
    pub fn local(port: u16, roots: impl IntoIterator<Item = PathBuf>) -> ServerConfig {
        let mut config = ServerConfig { bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port), ..ServerConfig::default() };
        for root in roots {
            if let Some(root) = absolute(&root) {
                push_unique(&mut config.roots, root);
            }
        }
        config
    }

    /// The roots the environment names: `workspace_roots` (an OS path list) when it holds any,
    /// else `projects_dir`. Empty entries are skipped; relative ones are taken from the current
    /// folder.
    pub fn roots_from(workspace_roots: Option<&OsStr>, projects_dir: Option<&OsStr>) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        if let Some(list) = workspace_roots {
            for path in std::env::split_paths(list) {
                if path.as_os_str().is_empty() {
                    continue;
                }
                if let Some(path) = absolute(&path) {
                    push_unique(&mut roots, path);
                }
            }
        }
        if roots.is_empty() {
            if let Some(path) = projects_dir.filter(|dir| !dir.is_empty()).and_then(|dir| absolute(std::path::Path::new(dir))) {
                roots.push(path);
            }
        }
        roots
    }

    /// [`ServerConfig::roots_from`] with this process's environment.
    pub fn roots_from_env() -> Vec<PathBuf> {
        let workspace = std::env::var_os(ROOTS_ENV);
        let projects = std::env::var_os(PROJECTS_ENV);
        ServerConfig::roots_from(workspace.as_deref(), projects.as_deref())
    }

    /// The settings the command line gives (see [`USAGE`]), with the environment's roots when no
    /// `--root` is given.
    pub fn from_args<I: IntoIterator<Item = String>>(args: I) -> Result<ServerConfig, String> {
        let mut config = ServerConfig::default();
        let mut port: Option<u16> = None;
        let mut flag_roots: Vec<PathBuf> = Vec::new();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name.to_string(), Some(value.to_string())),
                _ => (arg.clone(), None),
            };
            let mut value = |what: &str| -> Result<String, String> {
                match inline.clone() {
                    Some(value) => Ok(value),
                    None => args.next().ok_or_else(|| format!("{name} needs {what}.")),
                }
            };
            match name.as_str() {
                "--port" => {
                    let text = value("a port number")?;
                    port = Some(text.parse().map_err(|_| format!("--port takes a port number, not {text}."))?);
                }
                "--bind" => {
                    let text = value("an address")?;
                    config.bind = match text.parse::<SocketAddr>() {
                        Ok(address) => address,
                        Err(_) => {
                            let ip: IpAddr = text
                                .trim_start_matches('[')
                                .trim_end_matches(']')
                                .parse()
                                .map_err(|_| format!("--bind takes an IP address, like 127.0.0.1, not {text}."))?;
                            SocketAddr::new(ip, config.bind.port())
                        }
                    };
                }
                "--root" => {
                    let text = value("a folder")?;
                    let path = absolute(std::path::Path::new(&text)).ok_or_else(|| format!("--root {text} isn't a usable path."))?;
                    push_unique(&mut flag_roots, path);
                }
                "--spices" => config.spices_dir = absolute(std::path::Path::new(&value("a folder")?)),
                "--blob-root" => config.blob_root = absolute(std::path::Path::new(&value("a folder")?)),
                "--studio" | "--ui-dir" => config.studio_dir = absolute(std::path::Path::new(&value("a folder")?)),
                "--allow-remote" => config.allow_remote = true,
                "--allow-host" => config.allowed_hosts.push(value("a host name")?.to_ascii_lowercase()),
                "--poll-ms" => {
                    let text = value("milliseconds")?;
                    let ms: u64 = text.parse().map_err(|_| format!("--poll-ms takes milliseconds, not {text}."))?;
                    config.poll_interval = (ms > 0).then(|| Duration::from_millis(ms.max(20)));
                }
                other => return Err(format!("Unknown option {other}.")),
            }
        }
        if let Some(port) = port {
            config.bind.set_port(port);
        }
        if config.studio_dir.is_none() {
            config.studio_dir = resolve_default_studio_ui_dir();
        }
        config.roots = if flag_roots.is_empty() { ServerConfig::roots_from_env() } else { flag_roots };
        Ok(config)
    }

    /// Resolve a Studio UI directory: explicit override or `DOTWORK_STUDIO_DIR` / `DOTWORK_STUDIO_UI_DIR`.
    pub fn resolved_ui_dir(&self) -> Option<PathBuf> {
        self.studio_dir.clone().or_else(resolve_default_studio_ui_dir)
    }

    /// Refuses settings that would serve nothing, or serve beyond this machine unasked.
    pub fn check(&self) -> Result<(), String> {
        if self.roots.is_empty() {
            return Err(format!(
                "No workspace folders: pass --root DIR, or set {ROOTS_ENV} (an OS path list) or {PROJECTS_ENV}."
            ));
        }
        if let Some(root) = self.roots.iter().find(|root| !root.is_absolute()) {
            return Err(format!("A workspace folder must be absolute, not {}.", root.display()));
        }
        if !self.bind.ip().is_loopback() && !self.allow_remote {
            return Err(format!(
                "{} isn't a loopback address. The workspace server answers this machine only; pass --allow-remote to listen there anyway.",
                self.bind.ip()
            ));
        }
        Ok(())
    }

    /// Whether a `Host` header (`name[:port]`, `[v6]:port`) names this machine or an allowed host.
    pub fn admits_host(&self, host: &str) -> bool {
        parse_authority_host(host).is_ok_and(|name| self.admits_name(&name))
    }

    /// Whether an `Origin` header (`scheme://host[:port]`) is this machine or an allowed host.
    /// `null` (a sandboxed or file page) never is.
    pub fn admits_origin(&self, origin: &str) -> bool {
        parse_origin_host(origin).is_ok_and(|name| self.admits_name(&name))
    }

    fn admits_name(&self, name: &str) -> bool {
        let name = name.trim_end_matches('.').to_ascii_lowercase();
        if name == "localhost" || name.ends_with(".localhost") {
            return true;
        }
        if let Ok(ip) = name.parse::<IpAddr>() {
            if ip.is_loopback() || (self.allow_remote && ip == self.bind.ip()) {
                return true;
            }
        }
        self.allowed_hosts.contains(&name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_roots_win_over_the_projects_folder() {
        let list = std::env::join_paths(["/tmp/a", "", "/tmp/b", "/tmp/a/../a"]).unwrap();
        let roots = ServerConfig::roots_from(Some(&list), Some(OsStr::new("/tmp/projects")));
        assert_eq!(roots, vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]);
        let roots = ServerConfig::roots_from(None, Some(OsStr::new("/tmp/projects")));
        assert_eq!(roots, vec![PathBuf::from("/tmp/projects")]);
        let roots = ServerConfig::roots_from(Some(OsStr::new("")), Some(OsStr::new("/tmp/projects")));
        assert_eq!(roots, vec![PathBuf::from("/tmp/projects")]);
        assert!(ServerConfig::roots_from(None, None).is_empty());
    }

    #[test]
    fn flags_parse_and_loopback_is_the_default() {
        let config = ServerConfig::from_args(
            ["--port", "9001", "--root", "/tmp/w", "--root=/tmp/x", "--poll-ms", "0", "--allow-host", "Studio.Local"]
                .map(String::from),
        )
        .unwrap();
        assert_eq!(config.bind, "127.0.0.1:9001".parse().unwrap());
        assert_eq!(config.roots, vec![PathBuf::from("/tmp/w"), PathBuf::from("/tmp/x")]);
        assert_eq!(config.poll_interval, None);
        assert!(config.check().is_ok());
        assert!(ServerConfig::from_args(["--frobnicate".to_string()]).is_err());
        let remote = ServerConfig::from_args(["--bind", "0.0.0.0", "--root", "/tmp/w"].map(String::from)).unwrap();
        assert_eq!(remote.bind.port(), DEFAULT_PORT);
        assert!(remote.check().unwrap_err().contains("--allow-remote"));
        assert!(ServerConfig { roots: Vec::new(), ..ServerConfig::default() }.check().is_err());

        assert!(config.admits_host("localhost:5185") && config.admits_host("127.0.0.1:8651"));
        assert!(config.admits_host("[::1]:8651") && config.admits_host("app.localhost"));
        assert!(config.admits_host("studio.local:5185"), "an allowed host");
        assert!(!config.admits_host("evil.example") && !config.admits_host("192.168.1.9:5185"));
        assert!(config.admits_origin("http://localhost:5185") && config.admits_origin("http://127.0.0.1:8650"));
        assert!(!config.admits_origin("null") && !config.admits_origin("https://evil.example"));
        assert!(!config.admits_origin("file:///tmp/x.html"));
    }
}
