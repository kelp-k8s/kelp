//! Runs the real `kelp` binary against a stand-in `helm` and checks the calls it makes.
#![cfg(unix)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Runs kelp from the fixtures folder, with the config in a subfolder. Returns the helm calls.
fn kelp(test: &str, args: &[&str], input: &str) -> (Output, String) {
    let base = ["--config", "subdir/release.yaml", "--yes"];
    kelp_raw(test, &[&base, args].concat(), input)
}

/// The same, without any flags of its own.
fn kelp_raw(test: &str, args: &[&str], input: &str) -> (Output, String) {
    let log = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{test}.log"));
    let _ = std::fs::remove_file(&log);
    let path = format!(
        "{}:{}",
        fixtures().join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_kelp"))
        .current_dir(fixtures())
        .env("PATH", path)
        .env("HELM_LOG", &log)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("kelp should run");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    (out, std::fs::read_to_string(&log).unwrap_or_default())
}

#[test]
fn upgrade_touches_only_the_requested_release() {
    for (test, args, input) in [
        ("upgrade-cli", &["upgrade", "-r", "web"][..], ""),
        ("upgrade-shell", &[], "/upgrade prod -r web\n"),
    ] {
        let (_, calls) = kelp(test, args, input);
        assert!(calls.contains("upgrade --install web "), "{calls}");
        assert!(!calls.contains("upgrade --install db "), "{calls}");
    }
}

#[test]
fn an_unknown_release_name_is_an_error() {
    for command in ["upgrade", "diff", "history", "rollback", "uninstall"] {
        let (out, calls) = kelp(&format!("unknown-{command}"), &[command, "-r", "typo"], "");
        assert_eq!(out.status.code(), Some(1), "{command}");
        assert!(calls.is_empty(), "{command}: {calls}");
    }
}

#[test]
fn a_release_with_an_unknown_zone_is_an_error_before_anything_runs() {
    for command in ["upgrade", "diff", "build", "uninstall"] {
        let (out, calls) = kelp_raw(
            &format!("zone-{command}"),
            &["-f", "typos.yaml", "--yes", command],
            "",
        );
        assert_eq!(out.status.code(), Some(1), "{command}");
        assert!(calls.is_empty(), "{command}: {calls}");
    }
}

#[test]
fn validate_reports_unknown_fields_and_bad_timeouts() {
    let (out, _) = kelp_raw("validate-typos", &["-f", "typos.yaml", "validate"], "");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout.contains("overides"), "{stdout}");
    assert!(stdout.contains("'banana' is not a duration"), "{stdout}");
}

#[test]
fn uninstall_without_a_terminal_needs_yes() {
    let config = ["-f", "subdir/release.yaml"];
    let (out, calls) = kelp_raw("no-yes", &[&config[..], &["uninstall"]].concat(), "n\n");
    assert_eq!(out.status.code(), Some(1));
    assert!(calls.is_empty(), "{calls}");

    for flag in ["--yes", "--dry-run"] {
        let (out, calls) = kelp_raw(
            &format!("with{flag}"),
            &[&config[..], &["uninstall", flag]].concat(),
            "",
        );
        assert_eq!(out.status.code(), Some(0), "{flag}");
        assert!(calls.contains("uninstall web "), "{flag}: {calls}");
    }
}

#[test]
fn status_asks_helm_for_every_release() {
    let (_, calls) = kelp("status", &["status"], "");
    assert!(calls.contains("list --all-namespaces --max 0 "), "{calls}");
}

#[test]
fn values_files_are_found_next_to_the_config() {
    for command in ["upgrade", "diff", "build"] {
        let (_, calls) = kelp(&format!("values-{command}"), &[command], "");
        assert!(
            calls.contains("-f subdir/settings/base.yaml -f subdir/settings/prod.yaml"),
            "{command}: {calls}"
        );
    }
}

#[test]
fn diff_ignores_trailing_blank_lines_and_hooks_and_keeps_live_values() {
    let (out, calls) = kelp("diff", &["diff", "--exit-code"], "");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(
        calls
            .lines()
            .filter(|c| c.starts_with("template"))
            .all(|c| c.contains("--no-hooks"))
    );
    // Only `db` has no values in kelp.yaml
    assert!(calls.contains("get values db "), "{calls}");
    assert!(!calls.contains("get values web "), "{calls}");
}
