//! Regenerates the committed schema artifacts under `docs/api/`.
//!
//! Run from the workspace root:
//! `cargo run -p atrium-contracts --example export_contracts`

use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let docs_api_dir = manifest_dir.join("..").join("..").join("docs").join("api");
    if let Err(error) = atrium_contracts::schema::write_all_to(&docs_api_dir) {
        eprintln!("failed to write schema artifacts: {error}");
        std::process::exit(1);
    }
    for (file_name, _) in atrium_contracts::schema::export_all() {
        println!("wrote {}", docs_api_dir.join(file_name).display());
    }
}
