---
title: Üldised lipud
description: Kõigis Kelpi alamkäskudes kehtivad globaalsed lipud.
---

Üldisi lippe saab lisada enne või pärast mis tahes alamkäsku:

```bash
kelp -f deploy/kelp.yaml -c prod-eu-west --dry-run upgrade -t prod
```

| Lipp | Lühike | Vaikeväärtus | Kirjeldus |
| --- | --- | --- | --- |
| `--config <FAIL>` | `-f` | `kelp.yaml` | Faili `kelp.yaml` asukoht. |
| `--context <KONTEKST>` | `-c` | `defaults.context` | Kirjutab üle kubeconfig konteksti nii Kubernetese API kui Helmi jaoks. |
| `--dry-run` | — | `false` | Simuleerib tegevusi klastrit muutmata. |
| `--yes` | `-y` | `false` | Jätab vahele kinnitusküsimused (`upgrade`, `rollback`, `uninstall`). |
| `--lang <en\|tr>` | — | `en` | Liidese keel (`en` vaikimisi, `tr` toetatud). |
| `--help` | `-h` | — | Kuvab abiteabe. |
| `--version` | `-V` | — | Kuvab versiooni. |
