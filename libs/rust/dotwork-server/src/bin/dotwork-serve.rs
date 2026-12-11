//! `dotwork-serve`: the companion that serves the Studio over local HTTP during development.
//!
//! ```text
//! cargo run -p dotwork-server --bin dotwork-serve -- --help
//! ```

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{}", dotwork_server::USAGE);
        return;
    }
    let config = match dotwork_server::ServerConfig::from_args(args) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("dotwork-serve: {message}");
            std::process::exit(2);
        }
    };
    let server = match dotwork_server::Server::bind(config) {
        Ok(server) => server,
        Err(dotwork_server::StartError::InUse(addr)) => {
            eprintln!("dotwork-serve: {addr} is already in use: another server is running there.");
            std::process::exit(3);
        }
        Err(dotwork_server::StartError::Config(message)) => {
            eprintln!("dotwork-serve: {message}");
            std::process::exit(2);
        }
        Err(error) => {
            eprintln!("dotwork-serve: {error}");
            std::process::exit(1);
        }
    };
    let roots: Vec<String> = server.config().roots.iter().map(|root| root.display().to_string()).collect();
    let studio = server
        .config()
        .resolved_ui_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "none".to_string());
    let endpoint = format!("http://{}", server.local_addr());
    let bearer_token = std::env::var("DOTWORK_SERVER_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let _daemon_lock = dotwork_server::register_daemon_lockfiles(
        &endpoint,
        &server.config().roots,
        bearer_token.as_deref(),
        "dotwork-serve",
    );
    eprintln!(
        "dotwork-serve: {endpoint}/api/dotwork (roots: {}, studio: {})",
        roots.join(", "),
        studio
    );
    server.run();
}
