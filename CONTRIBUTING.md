# Contributing to Kelp

Thanks for your interest in contributing to **Kelp**! Whether you are fixing a bug, adding a command, improving documentation, or proposing an idea, contributions are always welcome.

## Workspace Layout

Kelp is a two-crate Rust workspace (edition 2024):

- `crates/kelp-core` — Core library containing `kelp.yaml` schema (`config.rs`), cluster discovery (`discovery.rs`), habitat namespace resolution (`habitat.rs`), Helm status (`status.rs`), unified manifest diff (`diff.rs`), YAML overlays (`overlay.rs`), and concurrent Helm execution (`runner.rs`).
- `crates/kelp-cli` — CLI binary (`kelp`), command dispatcher (`commands.rs`), and interactive slash-command shell (`repl.rs`).

## Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (stable, edition 2024) with `rustfmt` and `clippy`
- [`helm`](https://helm.sh/) on your `PATH` (for live cluster commands)

## Local Development & Verification

Before opening a pull request, make sure formatting, lints, and tests all pass cleanly:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

You can run the CLI directly from source:

```bash
cargo run -- --help
cargo run --               # launch interactive mode
```

## Pull Request Guidelines

- Keep PRs focused on a single feature or bug fix.
- Add unit tests for new core logic in `kelp-core` or parsing/completion helpers in `kelp-cli`.
- Keep user-facing CLI text in **English by default** (and update the Turkish localization entries in `kelp-cli` if adding interactive UI strings).
- Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages (`feat:`, `fix:`, `docs:`, `ci:`, `chore:`).
- Update `README.md` if you add or change CLI flags, subcommands, or `kelp.yaml` fields.

## Reporting Issues

When opening an issue, please include:

- `kelp --version` and `helm version`
- Your OS and architecture (e.g., macOS arm64, Linux amd64)
- Steps to reproduce and a minimal sanitized `kelp.yaml` if applicable

## License

By contributing to Kelp, you agree that your contributions will be licensed under the [MIT License](LICENSE).
