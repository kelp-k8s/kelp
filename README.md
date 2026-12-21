# Kelp

[![CI](https://github.com/kelp-k8s/kelp/actions/workflows/ci.yml/badge.svg)](https://github.com/kelp-k8s/kelp/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/kelp-k8s/kelp?color=5ce1e6)](https://github.com/kelp-k8s/kelp/releases/latest)
[![Homebrew](https://img.shields.io/badge/homebrew-kelp--k8s%2Ftap-fbb040?logo=homebrew&logoColor=white)](https://github.com/kelp-k8s/homebrew-tap)
[![License: MIT](https://img.shields.io/github/license/kelp-k8s/kelp)](LICENSE)

> **Many namespaces. One command.** Bulk Kubernetes namespace management built on Helm.

<p align="center">
  <img src="assets/kelp-cli-preview.png" alt="Kelp interactive CLI preview showing /status table and live / slash-command menu" width="680" />
</p>

Kelp is a fast, lightweight CLI written in Rust for managing Helm releases and Kubernetes manifests across many namespaces at once. Group your namespaces into declarative **habitats** in a single `kelp.yaml` file, then inspect, diff, render, upgrade, or roll back in parallel with one command.

## Features

- **Interactive Slash-Command Shell** — Run bare `kelp` to launch a Claude Code–style interactive terminal session with a live `/` command menu, `↑`/`↓` navigation, `Tab` autocompletion for zones/releases, command history, and persistent session state (`/context`, `/dry-run`, `/config`).
- **Parallel Helm Upgrades & Rollbacks** — Roll out or roll back Helm releases across dozens of namespaces concurrently with configurable concurrency, atomic rollbacks, timeouts, and per-zone overrides.
- **Live Manifest Diffs** — Preview unified diffs between live cluster manifests and newly rendered Helm charts across all targeted namespaces before upgrading (`kelp diff`).
- **Automatic Cluster Discovery** — Scan an existing cluster's namespaces and Helm releases to bootstrap a ready-to-edit `kelp.yaml` automatically (`kelp init`).
- **Habitat-Based Targeting** — Organize namespaces into logical zones (`prod`, `staging`, `tenants`, etc.) using explicit `names`, dynamic Kubernetes `labels` selectors, and `exclude` lists.
- **Tabular Status Overview** — Inspect Helm release health, charts, revisions, and app versions filtered by your configured habitats in a clean table (`kelp status`).
- **Kustomize-Style Overlay & Patch Support** — Render multi-namespace YAML manifests using recursive `deep_merge` patches, resource matchers, common labels, and name prefix/suffix transformers (`kelp build`).

## Prerequisites

- [`helm`](https://helm.sh/) installed and available on your `PATH`
- A valid kubeconfig (`~/.kube/config` or `KUBECONFIG`) pointing to your target Kubernetes cluster

## Installation

### Homebrew (macOS & Linux)

```bash
brew tap kelp-k8s/tap
brew trust kelp-k8s/tap
brew install kelp
```

### Build from Source

Requires [Rust](https://www.rust-lang.org/tools/install) (edition 2024):

```bash
git clone https://github.com/kelp-k8s/kelp.git
cd kelp
cargo build --release
```

The compiled binary will be available at `target/release/kelp`.

## Interactive Mode

Run `kelp` without a subcommand to enter the interactive shell:

```bash
kelp
```

Inside the interactive shell:
- Type `/` to open the live filterable slash-command palette (`↑`/`↓` to select, `Tab` to autocomplete commands, habitat zones, and release names, `Enter` to run).
- Use session commands to inspect or switch state without retyping flags:
  - `/status [zone]`, `/diff [zone]`, `/upgrade [zone]`, `/rollback [zone]`, `/build [...]`, `/init`
  - `/habitats` and `/releases` — inspect your `kelp.yaml` configuration
  - `/context [name|clear]` — switch or reset the active kubeconfig context
  - `/dry-run [on|off]` — toggle session-wide dry-run mode
  - `/config [path|reload]` — reload or switch the active `kelp.yaml`
  - `/lang [en|tr]` — switch interface language (`en` default, `tr` supported)
  - `/clear`, `/help`, `/exit`

All one-shot CLI commands below continue to work non-interactively for scripts and CI pipelines.

## Quick Start

1. **Discover your cluster and generate `kelp.yaml`:**

   ```bash
   kelp init
   ```

2. **Check the current status of releases across your habitats:**

   ```bash
   kelp status
   ```

3. **Preview an upgrade with `--dry-run`, then roll it out:**

   ```bash
   kelp --dry-run upgrade --target staging
   kelp upgrade --target staging
   ```

4. **Render overlaid manifests for target namespaces:**

   ```bash
   kelp build --base manifests/ --target prod --output rendered.yaml
   ```

## Configuration (`kelp.yaml`)

```yaml
apiVersion: kelp.gilaburu.co/v1alpha1
kind: KelpConfig

defaults:
  concurrency: 5
  timeout: 5m
  atomic: true
  context: my-cluster

habitat:
  staging:
    names:
      - tenant-a-stg
      - tenant-b-stg
  prod:
    labels:
      tier: production
    exclude:
      - tenant-canary

releases:
  - name: web-app
    chart: oci://ghcr.io/example/charts/web-app
    version: 1.4.0
    target:
      - staging
      - prod
    values: values/base.yaml
    overrides:
      prod:
        version: 1.4.2
        values: values/prod.yaml
        set:
          replicaCount: "3"

patches:
  - target:
      - prod
    commonLabels:
      managed-by: kelp
      tier: production
    match:
      kind: Deployment
    set:
      spec.replicas: 3
```

## CLI Reference

### Global Flags

These flags can be passed before or after any subcommand:

| Flag | Description | Default |
| --- | --- | --- |
| `-f, --config <CONFIG>` | Path to the Kelp configuration file | `kelp.yaml` |
| `-c, --context <CONTEXT>` | Override the Kubernetes kubeconfig context | Config `defaults.context` / active context |
| `--dry-run` | Simulate actions without applying cluster changes | `false` |
| `--lang <LANG>` | Interface language (`en` or `tr`) | `en` |
| `-h, --help` | Print help information | — |
| `-V, --version` | Print version information | — |

### Commands

#### `kelp init`

Scan namespaces and Helm releases in the current Kubernetes cluster and generate `kelp.yaml`.

```bash
kelp init [--include-system] [--force]
```

- `--include-system` — Include system namespaces (`kube-system`, `kube-public`, `kube-node-lease`).
- `--force` — Overwrite an existing `kelp.yaml` file.

#### `kelp status`

Display a tabular overview of Helm releases matching your configured habitat zones (`ZONE`, `NAMESPACE`, `RELEASE`, `CHART`, `REVISION`, `STATUS`, `APP VERSION`).

```bash
kelp status [-t, --target <ZONE>]
```

- `-t, --target <ZONE>` — Filter output to a specific habitat zone.

#### `kelp upgrade`

Run `helm upgrade --install` in parallel across all namespaces in the target habitat zones.

```bash
kelp upgrade [-t, --target <ZONE>]
```

- `-t, --target <ZONE>` — Upgrade releases only for a specific habitat zone (applying matching `overrides`).

#### `kelp diff`

Compare currently deployed Helm manifests (`helm get manifest`) against freshly rendered templates (`helm template`) in parallel across targeted namespaces.

```bash
kelp diff [-t, --target <ZONE>] [-r, --release <RELEASE>] [--context-lines <N>]
```

- `-t, --target <ZONE>` — Diff releases only for a specific habitat zone.
- `-r, --release <RELEASE>` — Limit diff to a specific release name.
- `--context-lines <N>` — Number of unchanged context lines around each diff hunk (default: `3`).

#### `kelp rollback`

Roll back Helm releases in parallel across targeted habitat zones to a previous revision.

```bash
kelp rollback [-t, --target <ZONE>] [-r, --release <RELEASE>] [--revision <REV>]
```

- `-t, --target <ZONE>` — Roll back releases only for a specific habitat zone.
- `-r, --release <RELEASE>` — Limit rollback to a specific release name.
- `--revision <REV>` — Target Helm revision number (omitting it rolls back to the previous revision).

#### `kelp build`

Generate multi-document YAML manifests per target namespace by applying `deep_merge` overlays and Kustomize-style transformers (`namespace`, `commonLabels`, `name_prefix`, `name_suffix`).

```bash
kelp build [-b, --base <PATH>] [-p, --patch <FILE>] [-t, --target <ZONE>] [--name-prefix <PREFIX>] [--name-suffix <SUFFIX>] [-o, --output <FILE>]
```

- `-b, --base <PATH>` — Base YAML manifest file or directory. If omitted, releases in `kelp.yaml` are rendered via `helm template`.
- `-p, --patch <FILE>` — Additional overlay YAML file merged into each document via `deep_merge`.
- `-t, --target <ZONE>` — Limit output to a specific habitat zone.
- `--name-prefix <PREFIX>` — Prefix to prepend to resource names.
- `--name-suffix <SUFFIX>` — Suffix to append to resource names.
- `-o, --output <FILE>` — Write rendered YAML to a file instead of stdout.

## Contributing & Changelog

- See [CHANGELOG.md](CHANGELOG.md) for the full release history.
- Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## License

This project is licensed under the [MIT License](LICENSE).
