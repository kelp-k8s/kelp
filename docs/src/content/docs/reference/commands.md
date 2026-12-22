---
title: Commands
description: Complete command-by-command CLI reference for Kelp v0.5.0.
---

## `kelp init`

Scan namespaces and Helm releases in the current cluster and write `kelp.yaml`.

```bash
kelp init [--include-system] [--force]
```

- `--include-system` — Include `kube-system`, `kube-public`, and `kube-node-lease`.
- `--force` — Overwrite an existing `kelp.yaml`.

## `kelp validate`

Validate `kelp.yaml` offline (checks `apiVersion`, `kind`, habitat references, override targets, duplicate releases, and `values` file existence).

```bash
kelp validate
```

Exits `0` if valid, `1` if validation errors are present.

## `kelp status`

Display Helm releases filtered by your configured habitat zones.

```bash
kelp status [-t, --target <ZONE>] [-o, --output <table|json|yaml>]
```

- `-t, --target <ZONE>` — Filter to a specific habitat zone.
- `-o, --output <FORMAT>` — Output format: `table` (default), `json`, or `yaml`.

## `kelp diff`

Compare live cluster manifests (`helm get manifest`) against freshly rendered templates (`helm template`) in parallel.

```bash
kelp diff [-t, --target <ZONE>] [-r, --release <NAME>] [--context-lines <N>] [--exit-code]
```

- `-t, --target <ZONE>` — Filter to a specific habitat zone.
- `-r, --release <NAME>` — Limit diff to one release name.
- `--context-lines <N>` — Unchanged context lines around each hunk (default: `3`).
- `--exit-code` — Exit with code `2` when changes are detected (`0` if up to date, `1` on error).

## `kelp upgrade`

Run `helm upgrade --install --create-namespace` in parallel across target habitat zones.

```bash
kelp upgrade [-t, --target <ZONE>] [-y, --yes]
```

Prompts for confirmation in interactive terminals unless `--yes` or `--dry-run` is set.

## `kelp history`

Show Helm revision history across targeted habitat zones.

```bash
kelp history [-t, --target <ZONE>] [-r, --release <NAME>] [--max <N>] [-o, --output <table|json|yaml>]
```

- `--max <N>` — Maximum revisions per namespace (default: `10`).

## `kelp rollback`

Roll back Helm releases in parallel across target habitat zones.

```bash
kelp rollback [-t, --target <ZONE>] [-r, --release <NAME>] [--revision <REV>] [-y, --yes]
```

- `--revision <REV>` — Target Helm revision number (omit to roll back to the previous revision).

## `kelp uninstall`

Uninstall Helm releases in parallel across target habitat zones.

```bash
kelp uninstall [-t, --target <ZONE>] [-r, --release <NAME>] [-y, --yes]
```

:::caution
`kelp uninstall` deletes live Kubernetes resources managed by Helm. Run with `--dry-run` first in sensitive environments.
:::

## `kelp build`

Render multi-document YAML manifests per target namespace using `deep_merge` patches and transformers.

```bash
kelp build [-b, --base <PATH>] [-p, --patch <FILE>] [-t, --target <ZONE>] [--name-prefix <PREFIX>] [--name-suffix <SUFFIX>] [-o, --output <FILE>]
```

- `-b, --base <PATH>` — Base manifest file or directory. If omitted, renders `kelp.yaml` releases via `helm template`.
- `-p, --patch <FILE>` — Extra overlay YAML merged via `deep_merge`.
- `--name-prefix` / `--name-suffix` — Prepend or append strings to resource `metadata.name`.
- `-o, --output <FILE>` — Write rendered YAML to a file instead of stdout.

## `kelp completions`

Generate shell completion scripts for `bash`, `zsh`, `fish`, `powershell`, or `elvish`.

```bash
kelp completions zsh
```
