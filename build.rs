//! The API's types from Proto/equities/v1/equities.proto (and the records
//! it imports, records.proto, generated from the Rust): prost's messages,
//! and pbjson's serde for their JSON form (the Connect protocol's
//! application/json). protox compiles the file in Rust, so the build needs
//! no protoc.

use prost::Message;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto = "Proto/equities/v1/equities.proto";
    println!("cargo:rerun-if-changed={}", proto);
    println!("cargo:rerun-if-changed=Proto/equities/v1/records.proto");
    let descriptors = protox::compile([proto], ["Proto"])?;
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR")?);
    prost_build::Config::new().compile_fds(descriptors.clone())?;
    pbjson_build::Builder::new()
        .register_descriptors(&descriptors.encode_to_vec())?
        .out_dir(&out)
        .build(&[".equities.v1", ".equities.records.v1"])?;
    Ok(())
}
