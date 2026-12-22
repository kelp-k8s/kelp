---
title: Quick Start
description: Go from zero to your first bulk Kubernetes rollout with Kelp in five minutes.
---

## 1. Discover your cluster

Scan your active Kubernetes cluster to bootstrap `kelp.yaml`:

```bash
kelp init
```

This creates `kelp.yaml` with habitat zones and Helm releases discovered from your cluster.

## 2. Validate your configuration

Verify that all zone references, overrides, and `values` file paths are valid offline:

```bash
kelp validate
```

## 3. Check current release status

Inspect every Helm release across your configured habitats:

```bash
kelp status
```

Filter to a single zone or export JSON:

```bash
kelp status --target prod
kelp status --target prod -o json
```

## 4. Preview changes before upgrading

Compare live cluster manifests against the newly rendered chart templates:

```bash
kelp diff --target staging
```

## 5. Dry-run and roll out

Simulate first, then roll out in parallel:

```bash
kelp --dry-run upgrade --target staging
kelp upgrade --target staging
```

## 6. Or do all of it interactively

Run `kelp` with no arguments and type `/` to open the live slash-command menu:

```bash
kelp
```
