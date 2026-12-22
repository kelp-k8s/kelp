---
title: Paigaldamine
description: Paigaldage Kelp macOS-is ja Linuxis Homebrew'ga või kompileerige lähtekoodist.
---

## Eeldused

- Süsteemi `PATH`-is saadaval [`helm`](https://helm.sh/) (v3+)
- Kehtiv kubeconfig (`~/.kube/config` või `KUBECONFIG`)

## Paigaldamine Homebrew'ga (macOS ja Linux)

```bash
brew tap kelp-k8s/tap
brew trust kelp-k8s/tap
brew install kelp
```

:::tip[Automaatne käsurea täitmine]
Alates versioonist `v0.5.0` paigaldab Homebrew automaatselt `zsh`, `bash` ja `fish` käsurea automaattäitmise.
:::

### Uuendamine

```bash
brew update && brew upgrade kelp
kelp --version
```

## Kompileerimine lähtekoodist

Nõuab [Rusti](https://www.rust-lang.org/tools/install) (stable, edition 2024):

```bash
git clone https://github.com/kelp-k8s/kelp.git
cd kelp
cargo build --release
```

Binaar luuakse asukohta `target/release/kelp`.

## Käsurea täitmine käsitsi

```bash
# Zsh
kelp completions zsh > ~/.zfunc/_kelp

# Bash
kelp completions bash > /usr/local/etc/bash_completion.d/kelp

# Fish
kelp completions fish > ~/.config/fish/completions/kelp.fish
```
