---
title: kelp.yaml Başvurusu
description: kelp.yaml içindeki defaults, habitat, releases, overrides ve patches şema açıklamaları.
---

Kelp tüm işlemleri tek bir bildirimsel `kelp.yaml` dosyasından yönetir.

## Tam Örnek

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

## Üst Düzey Alanlar

### `defaults`

| Alan | Tür | Varsayılan | Açıklama |
| --- | --- | --- | --- |
| `concurrency` | `usize` | `5` | Aynı anda paralel işlenecek maksimum namespace sayısı. |
| `timeout` | `string` | `"5m"` | Helm'e iletilen zaman aşımı (`--timeout`). |
| `atomic` | `bool` | `true` | `upgrade` için `--atomic`, `rollback` / `uninstall` için `--wait` ekler. |
| `context` | `string?` | `null` | Varsayılan kubeconfig context'i (`-c` / `--context` ile ezilir). |

### `habitat`

Bölge adından `HabitatZone` tanımına eşleme:

- `names` (`string[]?`): Bölgeye ait açık namespace listesi.
- `labels` (`map<string, string>?`): Kubernetes API üzerinden dinamik namespace seçici.
- `exclude` (`string[]?`): Çözümlenen listeden hariç tutulacak namespace'ler.

:::note[Çevrimdışı Çalışma]
Bir bölge yalnızca `names` tanımlıyorsa (`labels` yoksa), `kelp build --base` ve `kelp validate` komutları Kubernetes API'ye bağlanmadan tamamen çevrimdışı çalışır.
:::

### `releases`

- `name` (`string`): Helm release adı.
- `chart` (`string`): Chart referansı (repo chart, OCI URI veya yerel dizin).
- `version` (`string?`): İsteğe bağlı chart sürümü.
- `target` (`string[]`): Bir veya daha fazla habitat bölgesi adı.
- `values` (`string?`): Temel Helm values dosyası (`-f`).
- `overrides` (`map<zone, ReleaseOverride>`): Bölgeye özel `version`, `values` ve `set` ezmeleri.

### `patches`

`kelp build` tarafından uygulanan Kustomize tarzı yamalar:

- `target` (`string[]`): Yamanın uygulanacağı habitat bölgeleri.
- `commonLabels` (`map<string, string>?`): `metadata.labels` içine birleştirilecek etiketler.
- `match` (`map<string, string>?`): Kaynak filtresi (ör. `kind: Deployment`, `name: web`, `metadata.name`).
- `set` (`map<string, any>?`): İç içe YAML veya noktalı yol (`spec.replicas: 3`) olarak `deep_merge` yamaları.
