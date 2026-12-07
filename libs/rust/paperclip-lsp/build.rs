fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=../dotwork-server/proto/dotwork_session.proto");
    tonic_build::configure()
        .build_server(false)
        .build_client(true)
        .compile_protos(
            &["../dotwork-server/proto/dotwork_session.proto"],
            &["../dotwork-server/proto"],
        )?;
    Ok(())
}
