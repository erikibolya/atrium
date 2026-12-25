fn main() {
    // Compile-time build metadata env; absent values stay honestly unknown in version.rs.
    println!("cargo:rerun-if-env-changed=ATRIUM_BUILD_COMMIT");
    println!("cargo:rerun-if-env-changed=ATRIUM_BUILD_CHANNEL");
    println!("cargo:rerun-if-env-changed=ATRIUM_UPDATER_ARTIFACT_BASE_URL");
    tauri_build::build();
}
