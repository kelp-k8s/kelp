---
title: kelp.yaml Reference
description: Complete schema reference for defaults, habitats, releases, overrides, and patches in kelp.yaml.
---

Kelp drives every operation from a single declarative `kelp.yaml` file.

## Complete Example

```yaml
apiVersion: kelp.gilaburu.co/v1alpha1
kind: KelpConfig

defaults:
  concurrency: 5
  timeout: 5m
  atomic: true
  context: prod-eu-west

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

## Top-Level Fields

### `defaults`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `concurrency` | `usize` | `5` | Maximum number of namespaces processed concurrently. |
| `timeout` | `string` | `"5m"` | Timeout passed to Helm (`--timeout`). |
| `atomic` | `bool` | `true` | Passes `--atomic` on `upgrade` and `--wait` on `rollback` / `uninstall`. |
| `context` | `string?` | `null` | Default kubeconfig context (overridden by `-c` / `--context`). |

### `habitat`

Map of zone name to a `HabitatZone`:

- `names` (`string[]?`): Explicit namespace names belonging to the zone.
- `labels` (`map<string, string>?`): Kubernetes namespace label selector queried dynamically via the Kubernetes API.
- `exclude` (`string[]?`): Namespace names excluded from the resolved zone.

:::note[Offline Mode]
When a zone only defines `names` (no `labels`), Kelp does not connect to the Kubernetes API during `kelp build --base` or `kelp validate`.
:::

### `releases`

List of `ReleaseEntry` items:

- `name` (`string`): Helm release name.
- `chart` (`string`): Chart reference (repo chart, OCI URI, or local path).
- `version` (`string?`): Optional chart version.
- `target` (`string[]`): One or more habitat zone names.
- `values` (`string?`): Base Helm values file path (`-f`).
- `overrides` (`map<zone, ReleaseOverride>`): Per-zone overrides (`version`, `values`, and `set` key/value pairs).

### `patches`

List of `PatchEntry` items applied by `kelp build`:

- `target` (`string[]`): Habitat zones where this patch applies.
- `commonLabels` (`map<string, string>?`): Labels merged into `metadata.labels`.
- `match` (`map<string, string>?`): Resource filter (e.g., `kind: Deployment`, `name: web`, or dotted paths like `metadata.name`).
- `set` (`map<string, any>?`): Nested YAML values or dot-notation keys (e.g., `spec.replicas: 3`) merged recursively via `deep_merge`.
