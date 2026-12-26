//! Runs the real `kelp` binary against a stand-in `helm` to check its exit code.
#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

fn upgrade(extra_args: &[&str]) -> Output {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let path = format!(
        "{}:{}",
        fixtures.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new(env!("CARGO_BIN_EXE_kelp"))
        .env("PATH", path)
        .arg("--config")
        .arg(fixtures.join("partial-failure.yaml"))
        .args(["--yes", "upgrade"])
        .args(extra_args)
        .output()
        .expect("kelp should run")
}

#[test]
fn exits_with_1_when_any_namespace_fails_after_trying_every_zone() {
    let out = upgrade(&[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_eq!(out.status.code(), Some(1), "stdout: {stdout}");
    assert!(stderr.contains("Upgrade failed for 1 of 3"), "{stderr}");
    assert!(stdout.contains("✓ healthy"), "{stdout}");
    assert!(stdout.contains("✓ steady"), "{stdout}");
}

#[test]
fn exits_with_0_when_every_namespace_succeeds() {
    let out = upgrade(&["--target", "stable"]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
