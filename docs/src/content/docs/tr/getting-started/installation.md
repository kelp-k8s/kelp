---
title: Kurulum
description: Kelp'i macOS ve Linux üzerinde Homebrew ile kurun veya kaynaktan derleyin.
---

## Önkoşullar

- Sistem `PATH`'inde kurulu [`helm`](https://helm.sh/) (v3+)
- Hedef Kubernetes cluster'ına erişen geçerli bir kubeconfig (`~/.kube/config` veya `KUBECONFIG`)

## Homebrew ile Kurulum (macOS & Linux)

```bash
brew tap kelp-k8s/tap
brew trust kelp-k8s/tap
brew install kelp
```

:::tip[Otomatik Shell Tamamlama]
`v0.5.0` sürümünden itibaren Homebrew kurulumu `zsh`, `bash` ve `fish` otomatik tamamlama dosyalarını da otomatik olarak yükler.
:::

### Güncelleme

```bash
brew update && brew upgrade kelp
kelp --version
```

## Kaynaktan Derleme

[Rust](https://www.rust-lang.org/tools/install) (stable, edition 2024) gerektirir:

```bash
git clone https://github.com/kelp-k8s/kelp.git
cd kelp
cargo build --release
```

Derlenen binary `target/release/kelp` konumunda oluşur.

## Manuel Shell Tamamlama

Kaynaktan veya GitHub Releases üzerinden kurduysanız:

```bash
# Zsh
kelp completions zsh > ~/.zfunc/_kelp

# Bash
kelp completions bash > /usr/local/etc/bash_completion.d/kelp

# Fish
kelp completions fish > ~/.config/fish/completions/kelp.fish
```
