---
title: Production & CI/CD Akışları
description: Güvenli production dağıtımı, acil durum rollback ve GitOps drift kontrolü senaryoları.
---

## Güvenli Production Dağıtımı

```bash
kelp validate
kelp diff -t prod
kelp --dry-run upgrade -t prod
kelp upgrade -t prod
kelp status -t prod
```

## Acil Durum Toplu Geri Alma (Rollback)

```bash
kelp history -t prod -r web-app --max 5
kelp rollback -t prod -r web-app
kelp status -t prod
```

## CI/CD & GitOps Drift Tespiti

```bash
# Geçersiz bölge veya eksik values dosyasında anında dur
kelp -f deploy/kelp.yaml validate

# Çıkış kodu 0 = güncel, 2 = drift tespit edildi, 1 = hata
kelp -f deploy/kelp.yaml diff -t prod --exit-code

# Onaysız otomatik dağıtım
kelp -f deploy/kelp.yaml -c prod-cluster upgrade -t prod --yes

# JSON durum raporu üretme
kelp -f deploy/kelp.yaml status -t prod -o json > release-status.json
```
