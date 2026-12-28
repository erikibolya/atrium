// Test-only executable. Its identity must match the throwaway signed manifest.
fn main() {
    if std::env::args_os().skip(1).eq(["--version"]) {
        let commit = "a".repeat(40);
        println!(
            r#"{{"service":"atrium-desktop","version":"1000.0.0-dev.1","channel":"dev","build_commit":"{commit}","build_commit_label":"{commit}"}}"#
        );
    } else {
        assert_eq!(std::env::args_os().count(), 1);
        println!("Updated Atrium fixture PID {}", std::process::id());
    }
}
