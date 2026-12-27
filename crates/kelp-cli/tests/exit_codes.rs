//! Runs the real `kelp` binary against a stand-in `helm` to check its exit codes.
#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

const UP_TO_DATE: &str = "All targeted releases are up to date.";

fn kelp(config: &str, args: &[&str]) -> Output {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let path = format!(
        "{}:{}",
        fixtures.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new(env!("CARGO_BIN_EXE_kelp"))
        .env("PATH", path)
        .arg("--config")
        .arg(fixtures.join(config))
        .arg("--yes")
        .args(args)
        .output()
        .expect("kelp should run")
}

/// Checks the exit code and returns stdout and stderr.
fn run(config: &str, args: &[&str], expected_code: i32) -> (String, String) {
    let out = kelp(config, args);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "kelp {args:?}\nstdout: {stdout}\nstderr: {stderr}"
    );
    (stdout, stderr)
}

#[test]
fn mutations_exit_with_1_when_any_namespace_fails_after_trying_every_zone() {
    for (command, action, mark) in [
        ("upgrade", "Upgrade", "✓"),
        ("rollback", "Rollback", "↩"),
        ("uninstall", "Uninstall", "✓"),
    ] {
        let (stdout, stderr) = run("partial-failure.yaml", &[command], 1);

        assert!(
            stderr.contains(&format!("{action} failed for 1 of 3")),
            "{stderr}"
        );
        assert!(stdout.contains(&format!("{mark} healthy")), "{stdout}");
        assert!(stdout.contains(&format!("{mark} steady")), "{stdout}");
    }
}

#[test]
fn mutations_exit_with_0_when_every_namespace_succeeds() {
    for command in ["upgrade", "rollback", "uninstall"] {
        run("partial-failure.yaml", &[command, "--target", "stable"], 0);
    }
}

#[test]
fn diff_exits_with_1_when_any_namespace_fails() {
    for args in [&["diff"][..], &["diff", "--exit-code"]] {
        let (stdout, stderr) = run("partial-failure.yaml", args, 1);

        assert!(stderr.contains("Diff failed for 1 of 3"), "{stderr}");
        assert!(stdout.contains("stable / steady"), "{stdout}");
        assert!(!stdout.contains(UP_TO_DATE), "{stdout}");
    }
}

#[test]
fn diff_failure_takes_precedence_over_detected_changes() {
    let (stdout, _) = run("drift.yaml", &["diff", "--exit-code"], 1);
    assert!(stdout.contains("[CHANGED] mixed / drifted"), "{stdout}");
}

#[test]
fn diff_without_failures_keeps_its_exit_codes() {
    let changed = ["diff", "--target", "changed"];
    run("drift.yaml", &changed, 0);
    run("drift.yaml", &[&changed[..], &["--exit-code"]].concat(), 2);

    let in_sync = ["diff", "--target", "stable", "--exit-code"];
    let (stdout, _) = run("partial-failure.yaml", &in_sync, 0);
    assert!(stdout.contains(UP_TO_DATE), "{stdout}");
}
