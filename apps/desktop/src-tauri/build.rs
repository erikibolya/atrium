fn main() {
    // Compile-time build metadata env; absent values stay honestly unknown in version.rs.
    println!("cargo:rerun-if-env-changed=ATRIUM_BUILD_COMMIT");
    println!("cargo:rerun-if-env-changed=ATRIUM_BUILD_CHANNEL");
    tauri_build::build();
}
