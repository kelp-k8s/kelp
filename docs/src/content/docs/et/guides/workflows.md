---
title: Tootmis- ja CI/CD-töövood
description: Praktilised mustrid turvaliseks tootmisjuurutuseks, tagasikerimiseks ja GitOps drift-kontrolliks.
---

## Turvaline tootmisjuurutus

```bash
kelp validate
kelp diff -t prod
kelp --dry-run upgrade -t prod
kelp upgrade -t prod
kelp status -t prod
```

## Kiire hulgitagasikerimine (Rollback)

```bash
kelp history -t prod -r web-app --max 5
kelp rollback -t prod -r web-app
kelp status -t prod
```

## CI/CD ja GitOps drift-tuvastus

```bash
# Katkesta kohe, kui kelp.yaml sisaldab vigu
kelp -f deploy/kelp.yaml validate

# Väljundkood 0 = ajakohane, 2 = tuvastati muudatused, 1 = viga
kelp -f deploy/kelp.yaml diff -t prod --exit-code

# Mitteinteraktiivne juurutus
kelp -f deploy/kelp.yaml -c prod-cluster upgrade -t prod --yes

# JSON olekuraport
kelp -f deploy/kelp.yaml status -t prod -o json > release-status.json
```
