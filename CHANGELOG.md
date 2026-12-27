# Changelog

All notable changes to **Kelp** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.6.0] - 2026-12-28

### Fixed
- **`kelp rollback`** and **`kelp uninstall`** now exit with code `1` when they fail in any namespace, instead of always reporting success to CI. The remaining namespaces and zones are still attempted. Pipelines that previously stayed green despite failed namespaces will now fail.
- **`kelp diff`** now exits with code `1`, with or without `--exit-code`, when the comparison fails in any namespace, and no longer prints "All targeted releases are up to date." in that case. An error takes precedence over exit code `2` for detected changes.
- **`/upgrade <zone> -r <name>`** in the interactive shell now upgrades only that release. The filter was accepted but ignored, so every release in the zone was upgraded.
- **`kelp diff`** no longer reports changes when nothing changed. It ignores trailing blank lines and chart hooks, and uses the values of the live release when `kelp.yaml` sets none, as `helm upgrade` does.
- **Relative paths** in `kelp.yaml` (`values` and local charts) are now looked up next to `kelp.yaml` first, then in the current directory, so `kelp -f deploy/kelp.yaml` works from any folder. If a file exists in both places, the one next to `kelp.yaml` is now used.
- **`kelp init`** no longer drops releases that share a chart but have different names, keeps the chart version each namespace runs, and reads pre-release versions such as `2.0.0-rc.1` correctly.
- **`kelp status`** and **`kelp init`** now see every release in the cluster. Helm returned only the first 256.
- **Interactive shell**: the header, prompt and `/context` now show the context set in `kelp.yaml`, and `/context clear` names the context commands will use. Before, the shell said "default (kubeconfig)" while commands ran on the context from `kelp.yaml`.
- **Interactive shell**: `↑` moves past commands without arguments, the prompt no longer disappears after a command fails, and lines longer than the terminal scroll with the cursor.
- **`kelp diff`**, **`history`**, **`rollback`** and **`uninstall`** now report an unknown `--release` name as an error instead of doing nothing. A release that targets a zone missing from `habitat` is also an error, before anything runs.
- **`kelp validate`** now reports unknown fields, such as a misspelled `overides`, and an invalid `defaults.timeout`.
- **`kelp build`** no longer crashes on an empty `labels:` field, keeps quotes around strings such as `"yes"` and `"0755"`, and reads the unquoted forms as `kubectl` does. It no longer adds a namespace to built-in cluster-scoped kinds such as `ClusterRole`.
- **`kelp build --name-prefix`** and **`--name-suffix`** also update references to the renamed resources, such as the ConfigMap a Pod uses. The names of `Namespace`, `CustomResourceDefinition` and `APIService` resources stay the same.
- **`kelp upgrade`** passes `--rollback-on-failure` instead of the deprecated `--atomic` when Helm 4 is installed.

### Added
- **`kelp upgrade -r, --release <NAME>`** upgrades a single release.
- **`kelp init`** fills in the chart repository when exactly one configured Helm repository has that chart and version, and otherwise lists the charts to complete.

### Changed
- **`kelp uninstall`** requires `--yes` (or `--dry-run`) when there is no terminal to confirm in, such as in CI. Before, it uninstalled without asking. Pipelines that run it without `--yes` will now fail.
- Confirmation prompts name the kubeconfig context that will change.
- **`kelp validate`** reports a chart without a repository, such as `chart: web`, as an error, because Helm cannot upgrade it.

## [0.5.1] - 2026-12-26

### Fixed
- **`kelp upgrade`** now exits with code `1` when the upgrade fails in any namespace, instead of always reporting success to CI. The remaining namespaces and zones are still attempted. Pipelines that previously stayed green despite failed namespaces will now fail.

## [0.5.0] - 2026-12-22

### Added
- **`kelp validate` (`/validate`)**: Offline validator checking `apiVersion`, `kind`, habitat zone references, override targets, duplicate releases, and `values` file existence.
- **`kelp history` (`/history`)**: Parallel Helm revision history across targeted habitat zones with `--max` and `-o table|json|yaml`.
- **`kelp uninstall` (`/uninstall`)**: Parallel `helm uninstall` across targeted habitat zones.
- **`kelp completions <shell>`**: Native shell completion generation (`bash`, `zsh`, `fish`, `powershell`, `elvish`) automatically installed via Homebrew.
- **CI/CD flags**: `-o/--output table|json|yaml` on `kelp status` and `kelp history`, `--exit-code` (exit `2` on drift) on `kelp diff`, and `-y/--yes` global flag for non-interactive mutations.
- **Interactive safety & UX**: Confirmation prompts for `upgrade`, `rollback`, and `uninstall` in interactive terminals (skipped under `--dry-run` or `--yes`), plus live spinners during cluster operations.

### Changed
- Switched macOS release builds in `.github/workflows/release.yml` to `macos-15-intel` (cross-compiling Apple Silicon `11.0+` and native Intel `10.15+`) to avoid ARM64 runner queue congestion, and enabled automatic Homebrew completion generation in `Formula/kelp.rb`.

## [0.4.1] - 2026-12-21

### Changed
- Polished the interactive welcome banner with a turquoise rounded frame and clearer `Config` / `Context` visual hierarchy.
- Upgraded `kelp status` output with status dot badges (`● deployed`, `● failed`, `● pending-*`), column contrast hierarchy, and a release/namespace count + timing summary footer.
- Upgraded the live `/` slash-command palette into a rounded bordered card with a dark-teal active selection highlight and inline shortcut bar using 256-color ANSI (compatible across macOS Terminal.app, iTerm2, Ghostty, Warp, Kitty, and VS Code).
- Consolidated macOS release builds onto a single runner with explicit deployment targets (`MACOSX_DEPLOYMENT_TARGET=11.0` for Apple Silicon and `10.15` for Intel x86_64) and upgraded GitHub Actions workflows to Node 24–native action versions.

## [0.4.0] - 2026-12-21

### Added
- **Interactive slash-command shell (`kelp`)**: Running `kelp` with no arguments launches an inline interactive REPL (preserving terminal scrollback) with a live filterable `/` command menu, `↑`/`↓` navigation, `Tab` completion for commands/zones/releases, command history, and persistent session state (`/context`, `/dry-run`, `/config`, `/habitats`, `/releases`, `/lang`).
- **Colorized terminal output**: TTY-aware colors for `status` tables, unified `diff` hunks, and `upgrade`/`rollback` results (automatically plain text when piped).
- **Internationalization (`--lang` / `/lang`)**: Full English default across CLI help, core errors, and interactive shell, with optional Turkish support (`--lang tr` or `/lang tr`).

## [0.3.0] - 2026-12-21

### Added
- **`kelp diff`**: Parallel unified diff comparing live Helm manifests (`helm get manifest`) against freshly rendered charts (`helm template`) with zero external plugins required.
- **`kelp rollback`**: Parallel `helm rollback` across targeted habitat zones with `--target`, `--release`, `--revision`, and `--dry-run` support.
- **Label-based habitat resolution (`habitat.labels`)**: Dynamic Kubernetes namespace discovery via label selectors combined with explicit `names`, `exclude` rules, and `-c/--context` support across all commands.
- **CI & release automation**: Added GitHub Actions CI (`rustfmt`, `clippy -D warnings`, `cargo test`) and an automated `kelp-k8s/homebrew-tap` formula update job on tag releases.

### Changed
- Upgraded workspace crates (`kelp-core` and `kelp-cli`) to Rust edition 2024.

## [0.2.0] - 2026-12-21

### Added
- **`kelp status`**: Tabular overview of Helm releases filtered by configured `kelp.yaml` habitat zones.
- **`kelp build`**: Kustomize-style multi-namespace YAML generation combining recursive `deep_merge` patches, resource matchers, common labels, and name prefix/suffix transformers.
- Comprehensive English `README.md` and MIT `LICENSE`.

## [0.1.0] - 2026-12-21

### Added
- Initial Rust workspace (`kelp-core` and `kelp-cli`).
- **`kelp init`**: Automatic cluster namespace and Helm release discovery into `kelp.yaml`.
- **`kelp upgrade`**: Concurrent `helm upgrade --install` runner with `--dry-run`, atomic rollbacks, timeouts, and per-zone overrides.
- Cross-platform release builds for macOS (ARM64 & Intel) and Linux (AMD64 & ARM64) distributed via `kelp-k8s/homebrew-tap`.

[0.6.0]: https://github.com/kelp-k8s/kelp/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/kelp-k8s/kelp/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/kelp-k8s/kelp/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/kelp-k8s/kelp/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/kelp-k8s/kelp/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/kelp-k8s/kelp/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/kelp-k8s/kelp/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/kelp-k8s/kelp/releases/tag/v0.1.0
