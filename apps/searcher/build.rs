fn main() -> Result<(), Box<dyn std::error::Error>> {
    std::env::set_var("PROTOC", protoc_bin_vendored::protoc_bin_path()?);
    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .compile_protos(&["proto/localshred.proto"], &["proto"])?;
    println!("cargo:rerun-if-changed=proto/localshred.proto");
    Ok(())
}
