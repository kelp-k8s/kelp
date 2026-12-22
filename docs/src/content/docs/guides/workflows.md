---
title: Production & CI/CD Workflows
description: Practical patterns for safe production rollouts, emergency rollbacks, and GitOps drift checks.
---

## Safe Production Rollout

Validate locally, inspect diffs across every namespace, dry-run, then roll out:

```bash
kelp validate
kelp diff -t prod
kelp --dry-run upgrade -t prod
kelp upgrade -t prod
kelp status -t prod
```

## Emergency Bulk Rollback

Inspect revision history across the zone and roll every namespace back in one command:

```bash
kelp history -t prod -r web-app --max 5
kelp rollback -t prod -r web-app
kelp status -t prod
```

## CI/CD & GitOps Drift Detection

Use `kelp validate` and `kelp diff --exit-code` in GitHub Actions or GitLab CI:

```bash
# Fail fast if kelp.yaml has invalid references or missing values files
kelp -f deploy/kelp.yaml validate

# Exit code 0 = in sync, 2 = drift detected, 1 = error
kelp -f deploy/kelp.yaml diff -t prod --exit-code

# Non-interactive automated rollout
kelp -f deploy/kelp.yaml -c prod-cluster upgrade -t prod --yes

# Export structured status report
kelp -f deploy/kelp.yaml status -t prod -o json > release-status.json
```
