---
title: Hızlı Başlangıç
description: Beş dakikada ilk toplu Kubernetes dağıtımınızı Kelp ile yönetin.
---

## 1. Cluster'ı tarayın

Aktif Kubernetes cluster'ınızı tarayıp başlangıç `kelp.yaml` dosyasını oluşturun:

```bash
kelp init
```

## 2. Konfigürasyonu doğrulayın

Tüm bölge referanslarının, override'ların ve `values` dosyalarının geçerli olduğunu çevrimdışı doğrulayın:

```bash
kelp validate
```

## 3. Mevcut durum tablosunu görün

Habitat bölgelerindeki tüm Helm release durumlarını inceleyin:

```bash
kelp status
kelp status --target prod
kelp status --target prod -o json
```

## 4. Güncelleme öncesi farkları önizleyin

Canlı cluster manifestleri ile yeni chart şablonlarını karşılaştırın:

```bash
kelp diff --target staging
```

## 5. Simüle edin ve yayınlayın

Önce `--dry-run` ile kontrol edin, ardından paralel güncelleyin:

```bash
kelp --dry-run upgrade --target staging
kelp upgrade --target staging
```

## 6. Veya hepsini interaktif yapın

Argümansız `kelp` çalıştırıp `/` yazarak canlı komut menüsünü açın (Türkçe arayüz için `--lang tr` veya içeride `/lang tr`):

```bash
kelp --lang tr
```
