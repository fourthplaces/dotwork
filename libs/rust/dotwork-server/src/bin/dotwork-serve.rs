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
    eprintln!("dotwork-serve: http://{}/api/dotwork (roots: {})", server.local_addr(), roots.join(", "));
    server.run();
}
