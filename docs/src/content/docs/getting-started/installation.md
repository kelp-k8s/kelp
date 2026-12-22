---
title: Installation
description: Install Kelp on macOS and Linux via Homebrew or build from source.
---

## Prerequisites

- [`helm`](https://helm.sh/) (v3+) installed and available on your `PATH`
- A valid kubeconfig (`~/.kube/config` or `KUBECONFIG`) pointing to your Kubernetes cluster

## Install via Homebrew (macOS & Linux)

```bash
brew tap kelp-k8s/tap
brew trust kelp-k8s/tap
brew install kelp
```

:::tip[Automatic Shell Completions]
Starting with `v0.5.0`, Homebrew automatically installs native tab completions for `zsh`, `bash`, and `fish`.
:::

### Upgrading

```bash
brew update && brew upgrade kelp
kelp --version
```

## Build from Source

Requires [Rust](https://www.rust-lang.org/tools/install) (stable, edition 2024):

```bash
git clone https://github.com/kelp-k8s/kelp.git
cd kelp
cargo build --release
```

The compiled binary is written to `target/release/kelp`.

## Manual Shell Completions

If you installed from source or GitHub Releases, generate completions with `kelp completions`:

```bash
# Zsh
kelp completions zsh > ~/.zfunc/_kelp

# Bash
kelp completions bash > /usr/local/etc/bash_completion.d/kelp

# Fish
kelp completions fish > ~/.config/fish/completions/kelp.fish
```
