---
title: kelp.yaml viide
description: Täielik skeemiviide failile kelp.yaml (defaults, habitat, releases, overrides ja patches).
---

Kelp juhib kõiki tegevusi ühest deklaratiivsest failist `kelp.yaml`.

## Täielik näide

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

## Peamised sektsioonid

### `defaults`

| Väli | Tüüp | Vaikeväärtus | Kirjeldus |
| --- | --- | --- | --- |
| `concurrency` | `usize` | `5` | Paralleelselt töödeldavate nimeruumide maksimum. |
| `timeout` | `string` | `"5m"` | Helmi aegumispiir (`--timeout`). |
| `atomic` | `bool` | `true` | Lisab `--atomic` (`upgrade`) ja `--wait` (`rollback` / `uninstall`). |
| `context` | `string?` | `null` | Vaikimisi kubeconfig kontekst (`-c` / `--context` kirjutab üle). |

### `habitat`

- `names`: eksplitsiitne nimeruumide loend.
- `labels`: dünaamiline Kubernetese sildivalija API kaudu.
- `exclude`: nimeruumid, mis tsoonist välja jäetakse.

### `releases` ja `patches`

- `releases`: määrab Helmi väljalasked (`name`, `chart`, `version`, `target`, `values` ja tsoonipõhised `overrides`).
- `patches`: Kustomize-stiilis `deep_merge` paigad, `commonLabels` ja `match` filtrid käsule `kelp build`.
