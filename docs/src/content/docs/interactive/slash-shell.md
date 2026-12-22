---
title: Slash-Command Shell
description: Use Kelp's inline interactive shell with a live / command palette, Tab completion, and session state.
---

Run `kelp` without a subcommand to launch the interactive shell:

```bash
kelp
```

The interactive shell runs **inline** in your terminal—preserving native scrollback so you can scroll and copy long `diff` or `status` outputs freely.

## Keyboard Shortcuts

| Key | Action |
| --- | --- |
| `/` | Open the live, filterable slash-command palette |
| `↑` / `↓` | Move selection inside the `/` menu, or browse command history |
| `Tab` | Autocomplete slash commands, habitat zone names, and release names |
| `Enter` | Execute the selected slash command or current line |
| `Esc` | Clear the current input line |
| `Ctrl+A` / `Ctrl+E` | Move cursor to start / end of line |
| `Ctrl+U` / `Ctrl+W` | Clear to start of line / delete previous word |
| `Ctrl+C` | Clear non-empty input, or exit when the line is empty |
| `Ctrl+D` | Exit when the line is empty |

## Available Slash Commands

| Command | Usage | Description |
| --- | --- | --- |
| `/status` | `/status [zone] [-o table\|json\|yaml]` | Show Helm release status across habitat zones |
| `/diff` | `/diff [zone] [-r <name>] [--context-lines <n>]` | Preview colorized unified diff between live and rendered manifests |
| `/upgrade` | `/upgrade [zone]` | Upgrade Helm releases in parallel across target zones |
| `/rollback` | `/rollback [zone] [-r <name>] [--revision <n>]` | Roll back Helm releases to a previous revision |
| `/history` | `/history [zone] [-r <name>] [--max <n>] [-o ...]` | Show Helm revision history across target zones |
| `/uninstall` | `/uninstall [zone] [-r <name>]` | Uninstall Helm releases in parallel across target zones |
| `/build` | `/build [-b <path>] [-p <file>] [-t <zone>] [-o <file>]` | Render YAML manifests with `deep_merge` overlays and transformers |
| `/validate` | `/validate` | Validate `kelp.yaml` references, overrides, and values files |
| `/init` | `/init [--include-system] [--force]` | Discover cluster namespaces/releases and write `kelp.yaml` |
| `/habitats` | `/habitats` *(alias: `/zones`)* | List configured habitat zones, labels, and exclusions |
| `/releases` | `/releases` | List configured Helm releases and zone overrides |
| `/context` | `/context [name\|clear]` | View or switch the active Kubernetes context |
| `/dry-run` | `/dry-run [on\|off]` | Toggle session-wide dry-run mode |
| `/config` | `/config [path\|reload]` | View, reload, or switch the active `kelp.yaml` file |
| `/lang` | `/lang [en\|tr]` | Switch interface language live between English and Turkish |
| `/clear` | `/clear` | Clear the terminal screen and redraw the welcome card |
| `/help` | `/help` | List all slash commands |
| `/exit` | `/exit` *(aliases: `/quit`, `/q`)* | Exit the interactive session |
