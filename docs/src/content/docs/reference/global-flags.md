---
title: Global Flags
description: Flags available across all Kelp subcommands.
---

Global flags can be placed before or after any subcommand:

```bash
kelp -f deploy/kelp.yaml -c prod-eu-west --dry-run upgrade -t prod
```

| Flag | Short | Default | Description |
| --- | --- | --- | --- |
| `--config <FILE>` | `-f` | `kelp.yaml` | Path to the Kelp configuration file. |
| `--context <CONTEXT>` | `-c` | `defaults.context` | Override Kubernetes kubeconfig context for both `kube` API and `helm`. |
| `--dry-run` | — | `false` | Simulate changes without mutating cluster resources. |
| `--yes` | `-y` | `false` | Skip interactive confirmation prompts on `upgrade`, `rollback`, and `uninstall`. |
| `--lang <en\|tr>` | — | `en` | Interface language (`en` default, `tr` supported). |
| `--help` | `-h` | — | Print help information. |
| `--version` | `-V` | — | Print version information. |
