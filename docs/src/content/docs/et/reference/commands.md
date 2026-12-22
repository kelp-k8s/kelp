---
title: Käsud
description: Kelp v0.5.0 käskude täielik viide.
---

## `kelp init`

```bash
kelp init [--include-system] [--force]
```

Skannib klastri nimeruumid ja Helmi väljalasked faili `kelp.yaml`.

## `kelp validate`

```bash
kelp validate
```

Kontrollib `kelp.yaml` skeemi, tsooniviiteid, ülekirjutusi ja `values` failide olemasolu võrguühenduseta (väljundkood `0` või `1`).

## `kelp status`

```bash
kelp status [-t, --target <ZONE>] [-o, --output <table|json|yaml>]
```

Kuvab tsoonide kaupa filtreeritud Helmi väljalasete oleku.

## `kelp diff`

```bash
kelp diff [-t, --target <ZONE>] [-r, --release <NIMI>] [--context-lines <N>] [--exit-code]
```

Võrdleb elusaid manifeste (`helm get manifest`) ja värskelt renderdatud malle (`helm template`). `--exit-code` tagastab muudatuste korral koodi `2`.

## `kelp upgrade`

```bash
kelp upgrade [-t, --target <ZONE>] [-y, --yes]
```

Käivitatakse paralleelselt `helm upgrade --install --create-namespace` koos kinnitusküsimusega interaktiivses terminalis.

## `kelp history`

```bash
kelp history [-t, --target <ZONE>] [-r, --release <NIMI>] [--max <N>] [-o, --output <table|json|yaml>]
```

Näitab Helmi revisjonide ajalugu kõigis sihitud nimeruumides.

## `kelp rollback`

```bash
kelp rollback [-t, --target <ZONE>] [-r, --release <NIMI>] [--revision <REV>] [-y, --yes]
```

Kerib väljalasked tagasi eelmisele või määratud revisjonile.

## `kelp uninstall`

```bash
kelp uninstall [-t, --target <ZONE>] [-r, --release <NIMI>] [-y, --yes]
```

:::caution
`kelp uninstall` eemaldab elusad Kubernetese ressursid. Kasutage tundlikes keskkondades esmalt `--dry-run`.
:::

## `kelp build`

```bash
kelp build [-b, --base <TEE>] [-p, --patch <FAIL>] [-t, --target <ZONE>] [--name-prefix <EESLIIDE>] [--name-suffix <JÄRELLIIDE>] [-o, --output <FAIL>]
```

Genereerib mitme nimeruumi YAML manifestid `deep_merge` paikade ja transformaatoritega.

## `kelp completions`

```bash
kelp completions zsh
```

Genereerib käsurea automaattäitmise skripti (`bash`, `zsh`, `fish`, `powershell`, `elvish`).
