---
title: Kiirstart
description: Esimese Kubernetese hulgiväljalaske haldamine Kelpiga viie minutiga.
---

## 1. Tuvastage klaster

```bash
kelp init
```

## 2. Kontrollige seadistust

```bash
kelp validate
```

## 3. Vaadake hetkeolekut

```bash
kelp status
kelp status --target prod
kelp status --target prod -o json
```

## 4. Võrrelge muudatusi enne uuendust

```bash
kelp diff --target staging
```

## 5. Simuleerige ja rakendage

```bash
kelp --dry-run upgrade --target staging
kelp upgrade --target staging
```

## 6. Või kasutage interaktiivset kesta

```bash
kelp
```
