# Agent efficiency work

The original plan started at `cb0be66e0e992c0f4070956bb9d451d8a8fe7573` to reduce repeated reads, duplicate MCP output, and diagnosis overhead without weakening gates. Its [planning receipts](agent-efficiency-planning-evidence.md) establish planning conformance only.

Current source exposes the features below. Availability does not establish a measured end-to-end token reduction; consult each guide for supported inputs and limits.

| Change package | Operator surface | Original prerequisite |
|---|---|---|
| `measure-agent-lifecycle-token-cost` | [Saved-run accounting and correctness oracles](agent-benchmark.md) | None |
| `reduce-duplicate-mcp-receipts` | [MCP `structured-summary` responses](cairn-mcp.md#response-profiles) | Measurement |
| `add-compact-agent-readiness` | [Agent readiness view and exact details](change-readiness.md#compact-agent-view-and-exact-details) | Measurement |
| `adopt-readiness-in-agent-workflows` | [Readiness-backed drain](change-readiness.md#readiness-backed-drain-view) and [workflow guidance](generated-agent-workflows.md) | Compact readiness |
| `add-targeted-lifecycle-context-reads` | [Targeted context reads](agent-guidance-context.md) | Measurement |
| `add-incremental-agent-observations` | [Pages, unchanged responses, and differences](incremental-observations.md) | Targeted reads and compact readiness |
| `keep-agent-guidance-current` | [Project-local guidance and freshness checks](generated-agent-workflows.md) | Readiness adoption |
| `add-task-scoped-mcp-discovery` | [Task-specific catalogs and descriptor lookup](cairn-mcp.md#choose-a-tool-profile) | Measurement |

Native change metadata owns dependencies and completion state. This table is an index, not another task system.

## Compatibility rules

Keep default full receipts, hashes, and text-only compatibility unless a consumer explicitly selects another representation. Report omitted counts and continuation state; retain complete diagnostics through identity-bound retrieval. Missing evidence, stale inputs, unsafe paths, invalid requests, and denied mutations must remain visible.

Transport success, summaries, cached observations, checked tasks, and agent statements do not establish completion. Pure decisions belong in the core; file access, output, and process effects belong in the shell. Host execution, credentials, quotas, and transcript capture remain external.

## Measure useful outcomes

Pair runs with the same model, tokenizer/usage source, agent configuration, catalog, source, policy, fixture, and completion criteria. Repository-owned oracles distinguish successful, correctly blocked, falsely completed, failed, and incomplete runs.

Account for uncached input, cached input, output, available reasoning tokens, tool calls, repeated reads, retries, and elapsed time. Missing provider/tokenizer data makes token results unavailable; bytes remain bytes.

Representation replays measure representation cost. Live host comparisons require their own authorization and budget. A smaller response alone does not establish faster or more successful work.

Fresh implementation evidence belongs with the change: focused tests, policy freshness, formatting, workspace tests, Clippy, lifecycle validation, traceability, and Nix checks. Planning receipts cannot substitute for it.
