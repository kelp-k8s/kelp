---
title: Genel Bayraklar
description: Tüm Kelp alt komutlarında geçerli global bayraklar.
---

Genel bayraklar herhangi bir alt komuttan önce veya sonra verilebilir:

```bash
kelp -f deploy/kelp.yaml -c prod-eu-west --dry-run upgrade -t prod
```

| Bayrak | Kısa | Varsayılan | Açıklama |
| --- | --- | --- | --- |
| `--config <DOSYA>` | `-f` | `kelp.yaml` | Kelp yapılandırma dosyasının yolu. |
| `--context <CONTEXT>` | `-c` | `defaults.context` | Hem Kubernetes API hem `helm` için kubeconfig context'ini ezer. |
| `--dry-run` | — | `false` | Cluster'da değişiklik yapmadan simüle eder. |
| `--yes` | `-y` | `false` | `upgrade`, `rollback` ve `uninstall` onay istemlerini atlar. |
| `--lang <en\|tr>` | — | `en` | Arayüz dili (`en` varsayılan, `tr` desteklenir). |
| `--help` | `-h` | — | Yardım metnini gösterir. |
| `--version` | `-V` | — | Sürüm bilgisini gösterir. |
