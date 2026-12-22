---
title: Overview
description: Learn what Kelp is, how habitats work, and how it fits into your existing Helm workflow.
---

**Kelp** is a fast, lightweight CLI written in Rust for managing Helm releases and Kubernetes manifests across many namespaces at once.

## The problem

When you operate dozens of namespaces across tenants, environments (`staging`, `prod`), or microservices, standard Helm usage breaks down into brittle shell loops:

- Deploying a chart update to 15 namespaces requires 15 separate `helm upgrade` commands—and 15 chances to miss one.
- Inspecting which chart version or revision is deployed everywhere requires custom scripts.
- Previewing diffs before rolling out or rolling back an entire environment becomes slow and stressful.

## How Kelp works

Kelp builds directly on top of your existing Helm charts and release workflow:

1. **Discover (`kelp init`)** — Scan an existing cluster's namespaces and Helm releases to generate `kelp.yaml`.
2. **Organize into habitats** — Group namespaces into logical zones using explicit `names`, dynamic Kubernetes `labels` selectors, and `exclude` lists.
3. **Validate (`kelp validate`)** — Catch broken zone references or missing `values` files completely offline.
4. **Preview (`kelp diff`)** — Compare live manifests (`helm get manifest`) against newly rendered templates (`helm template`) in parallel.
5. **Operate in parallel** — Run `kelp upgrade`, `kelp rollback`, `kelp history`, `kelp uninstall`, or `kelp build` across all targeted namespaces with one command.

## Two ways to use Kelp

- **Interactive mode (`kelp`)**: Launch an inline terminal session with a live `/` slash-command menu, Tab completion for zones/releases, and session-wide `/context`, `/dry-run`, `/config`, and `/lang` state.
- **One-shot CLI (`kelp <command>`)**: Run non-interactive commands in scripts and CI/CD pipelines with `-y/--yes`, `-o json|yaml`, and `diff --exit-code`.
