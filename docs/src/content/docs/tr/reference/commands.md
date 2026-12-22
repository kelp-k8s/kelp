---
title: Komutlar
description: Kelp v0.5.0 için komut komut tam CLI başvurusu.
---

## `kelp init`

Aktif cluster'daki namespace ve Helm release'leri tarayıp `kelp.yaml` oluşturur.

```bash
kelp init [--include-system] [--force]
```

- `--include-system` — `kube-system`, `kube-public` ve `kube-node-lease` namespace'lerini dahil eder.
- `--force` — Mevcut `kelp.yaml` dosyasının üzerine yazar.

## `kelp validate`

`kelp.yaml` dosyasını çevrimdışı doğrular (`apiVersion`, `kind`, bölge referansları, override hedefleri, tekrarlayan release adları ve `values` dosyalarının varlığı).

```bash
kelp validate
```

Geçerliyse `0`, hata varsa `1` çıkış kodu döndürür.

## `kelp status`

Habitat bölgelerine göre filtrelenen Helm release durumlarını gösterir.

```bash
kelp status [-t, --target <ZONE>] [-o, --output <table|json|yaml>]
```

## `kelp diff`

Canlı cluster manifestleri (`helm get manifest`) ile yeni render edilen şablonlar (`helm template`) arasındaki farkı paralel hesaplar.

```bash
kelp diff [-t, --target <ZONE>] [-r, --release <AD>] [--context-lines <N>] [--exit-code]
```

- `--exit-code` — Değişiklik varsa `2`, güncelse `0`, hata varsa `1` çıkış kodu döndürür.

## `kelp upgrade`

Hedef habitat bölgelerinde `helm upgrade --install --create-namespace` komutunu paralel çalıştırır.

```bash
kelp upgrade [-t, --target <ZONE>] [-y, --yes]
```

İnteraktif terminalde `--yes` veya `--dry-run` yoksa işlem öncesi onay ister.

## `kelp history`

Hedef bölgelerdeki Helm revizyon geçmişini gösterir.

```bash
kelp history [-t, --target <ZONE>] [-r, --release <AD>] [--max <N>] [-o, --output <table|json|yaml>]
```

## `kelp rollback`

Hedef bölgelerdeki Helm release'lerini önceki (veya belirtilen) revizyona paralel geri alır.

```bash
kelp rollback [-t, --target <ZONE>] [-r, --release <AD>] [--revision <REV>] [-y, --yes]
```

## `kelp uninstall`

Hedef bölgelerdeki Helm release'lerini paralel kaldırır.

```bash
kelp uninstall [-t, --target <ZONE>] [-r, --release <AD>] [-y, --yes]
```

:::caution
`kelp uninstall` canlı Kubernetes kaynaklarını siler. Kritik ortamlarda önce `--dry-run` ile doğrulayın.
:::

## `kelp build`

`deep_merge` yamaları ve dönüştürücülerle hedef namespace'ler için çoklu YAML manifesti üretir.

```bash
kelp build [-b, --base <YOL>] [-p, --patch <DOSYA>] [-t, --target <ZONE>] [--name-prefix <ÖNEK>] [--name-suffix <SONEK>] [-o, --output <DOSYA>]
```

## `kelp completions`

`bash`, `zsh`, `fish`, `powershell` veya `elvish` için otomatik tamamlama script'i üretir.

```bash
kelp completions zsh
```
