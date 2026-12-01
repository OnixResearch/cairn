# Artifact workflow inspection

Use these read-only commands to see what an active change needs next:

```bash
cairn workflow status CHANGE --root PATH
cairn workflow instructions ARTIFACT --change CHANGE --root PATH
```

`status` reads `.cairn/changes/CHANGE/` and reports artifacts, dependencies, blockers, files, and `next_actions` in policy order. `instructions` returns the selected artifact's output path, template, constraints, prerequisites, upstream hashes, and current state. It can return instructions for a blocked artifact; inspect its blockers before authoring.

`--schema ID` asserts the selected workflow schema. It cannot override the profile stored in change metadata. See [workflow profiles](workflow-profiles.md).

<!--
r[impl cairn.artifact_workflow_contract.docs]
r[verify cairn.artifact_workflow_contract.docs.boundary]
r[verify cairn.artifact_workflow_contract.boundary.nonclaim]
-->

## States

| State | Meaning |
|---|---|
| `done` | Present and structurally admitted |
| `ready` | Absent, with required dependencies complete |
| `blocked` | An incomplete dependency or invalid present artifact |
| `skipped` | Omitted by the selected policy |

A skipped artifact satisfies a dependency only when policy permits it. `done` does not mean true or approved; `ready` does not authorize a write.

## Receipt and policy

`policy_hash` binds the generated policy; `input_hash` binds the selected change, schema, and observations; `receipt_hash` binds the result. File rows include relative paths and BLAKE3 identities.

`cairn-policy/default.ncl` owns artifact IDs, paths, dependencies, stages, instructions, bounds, and skip rules. Runtime uses its checked JSON projection without evaluating Nickel. Admission rejects duplicate IDs, unknown dependencies, cycles, unsafe paths, invalid templates, and unsupported values.

## MCP

`cairn_workflow_status` requires `change`; `cairn_workflow_instructions` requires `change` and `artifact`. Both accept optional `root`, `policy`, and `schema`, reject unknown fields, and share the CLI's pure model.

Workflow inspection establishes structural state only. Run lifecycle gates separately; review sync and archive plans before execution. Neither the report nor its instructions establish evidence truth, task completion, implementation correctness, or release eligibility.
