# Agent efficiency planning evidence

Historical planning record for branch `plan/cairn-agent-efficiency-20260906`, based on `cb0be66e0e992c0f4070956bb9d451d8a8fe7573`. These receipts validate authored plans, not current product behavior. See the [work index](agent-efficiency-roadmap.md) for current feature guides.

Each package retained proposal, design, and tasks receipts in `evidence/planning/`; shared receipts are in `evidence/agent-efficiency-planning/`.

## Recorded commands

The base CLI was built before creating change skeletons:

```text
nix build path:$PWD#cairn --no-link --print-out-paths
```

The configured builder produced `/nix/store/3283rffavlm6in8s6l031rzpid52s95w-cairn-0.1.0`, with an unknown `wasm-builtin` warning. No flake inputs, lockfiles, product code, or policy changed.

With that package's executable as `CAIRN`, the worktree ran:

```text
"$CAIRN" validate --root .
"$CAIRN" validate --root . --strict
"$CAIRN" change graph --root .
"$CAIRN" policy export --check
"$CAIRN" gate proposal CHANGE --root .
"$CAIRN" gate design CHANGE --root .
"$CAIRN" gate tasks CHANGE --root .
git diff --check
```

`CHANGE` selected each indexed package. These gates did not execute implementation checks.

## Observations and limits

Baseline validation passed. Final strict validation and dependency graph checks passed with eight active packages. All planning gates reported `valid: true`, `verdict: PASS`, and no issues. Task receipts retained 88 open tasks and none completed; policy freshness and whitespace checks passed.

A cached checker validated top-level verdicts, exact identities, and open-task state, including controls against misleading nested success. A separate cached prose check found no sentences above its configured descriptive limit.

The initial MCP duplication probe used an older binary; current source confirmed the mechanism, but the probe was not a current-head benchmark. Two independent agent reviews hit provider quotas, leaving local source review and deterministic checks without independent semantic approval.

The planning commit claimed no implementation tests, workspace suite, Clippy, or full Nix check. It did not sync, archive, push, or complete packages. Later implementation requires separate evidence.
