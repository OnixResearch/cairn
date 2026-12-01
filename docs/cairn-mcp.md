# Cairn MCP server

`cairn mcp` serves Cairn tools over stdio JSON-RPC. Read and planning tools return structured receipts; mutation tools require startup with `--allow-mutations`.

## Start and inspect

```sh
cairn mcp
cairn mcp --describe
cairn mcp --call cairn_status '{"root":"fixtures/basic"}'
```

From a source checkout, use `nix run path:$PWD#cairn -- mcp`. For a mutation-capable authoring session:

```sh
cairn mcp --tool-profile author --allow-mutations
```

## Choose a tool profile

Profiles restrict listing and dispatch for the whole session. Restart to select another profile; a missing-tool call cannot expand authority.

| Profile | Available work |
|---|---|
| `full` (default) | Entire catalog, with mutation tools still capability-gated |
| `inspect` | Read status, content, context, workflow, diagnostics, graph, readiness, and implementation selection |
| `author` | Inspect plus validation, gates, dry-run plans, and separately enabled authoring mutations |
| `verify` | Validation, gates, receipts, completion, readiness, verification impact, adoption, drain, implementation selection, and sync/archive plans; no authoring or migration |

Every profile retains doctor, gate context, and descriptor lookup. Authoring retains mutation previews; verification retains sync/archive previews. `cairn-policy/mcp-discovery.ncl` owns membership, order, and bounds. Runtime reads checked JSON and rejects invalid policy or unknown profiles at startup.

```sh
cairn mcp --tool-profile inspect --describe
cairn mcp --tool-profile inspect --describe-tool cairn_status
cairn mcp --tool-profile inspect --call cairn_tool_describe '{"name":"cairn_status"}'
```

`--describe` includes `tool_profile` and `catalog_identity`. `--describe-tool` returns one exact descriptor. `cairn_tool_describe` accepts only a nonempty `name`; it does not read project files or execute the described tool. Unknown, excluded, or capability-filtered names return `tool_unavailable`.

## Tool entry points

Use descriptor lookup for the current strict schema. Required selectors are lifecycle IDs, not arbitrary filesystem paths.

| Job | Tools / guide |
|---|---|
| Read lifecycle content | `cairn_status`, `cairn_list_content`, `cairn_read_spec`, `cairn_change_show` |
| Diagnose and validate | `cairn_doctor`, `cairn_validate`, `cairn_gate`, `cairn_gate_context` |
| Author from policy | `cairn_context`, `cairn_workflow_status`, `cairn_workflow_instructions`; [guidance](agent-guidance-context.md) |
| Find blockers | `cairn_readiness`, `cairn_drain_plan`; [readiness](change-readiness.md) |
| Select work | `cairn_implementation_ready`, `cairn_selected_work`; [selection](selected-work.md) |
| Reuse observations | `cairn_observe`; [incremental observations](incremental-observations.md) |
| Validate agent evidence | `cairn_agent_receipt_validate`; [agent receipts](agent-run-receipts.md) |
| Inspect convergence | `cairn_convergence_inspect`; [convergence](convergence.md) |
| Preview mutation | `cairn_sync_plan`, `cairn_archive_plan`, `cairn_migrate_plan` |

Read tools advertise `readOnlyHint=true`, `destructiveHint=false`. Schemas reject unknown fields and wrong types before product observation. Gate stages are `proposal`, `design`, and `tasks`; migration sources are `cairn`, `openspec`, and `ironspec`. Agent receipt validation takes either a `path` (optional `root`) or inline `receipt`.

`cairn_drain_plan` is advisory: it can recommend sync/archive execution without performing it. Its optional `view: readiness` selects the additive readiness projection and explicit `evidence_manifest`; the default receipt remains unchanged. Missing evidence stays unavailable. `cairn_implementation_ready` returns task/change selectors and blockers, with `limit` 1–1000 (default 100); truncated enumeration is `incomplete_limit`, never empty or complete.

## Mutation guard

Without `--allow-mutations`, `cairn_init`, `cairn_change_create`, `cairn_sync_execute`, `cairn_archive_execute`, and `cairn_migrate_execute` return capability denial with `mutated=false`, even for malformed arguments or profile nonmembers.

When enabled, these tools advertise `readOnlyHint=false`, `destructiveHint=true`. Init accepts optional root/policy; change creation requires `change`; sync/archive execution require `change`; migration execution requires `source` and reviewed `plan_hash`. Inspect descriptors for all options. Execution uses the same preflight and receipts as CLI mutation paths; a profile never bypasses them.

Selectors reject absolute, dot-prefixed, parent-traversal, and backslash-traversal values. Returned spec text and agent receipt inputs are bounded to 64 KiB. The CLI owns transport, filesystem access, and process I/O; the core remains transport-independent.

## Paged discovery

Unpaged `tools/list` remains the default. Enable paging only for hosts that follow `nextCursor`:

```sh
cairn mcp --tool-profile verify --paged-tools
```

Request the first page with no params or `{}`. Continue with `params: {"cursor":"<returned nextCursor>"}` until `nextCursor` is absent. Do not add a custom `limit` or method.

| Bound | Current value |
|---|---:|
| Descriptors per page | 8 |
| Serialized page, including wrapper and cursor | 131072 bytes |
| One descriptor | 65536 bytes |
| Tool name / cursor | 128 / 256 bytes |

Cursors bind policy, schemas, annotations, profile, mutation capability, order, and next position. Catalog drift rejects continuation; identical restarts admit it. Cursors are not credentials. Pages never silently omit a descriptor or add an empty terminal page.

Unknown fields, non-object params (including `null`), malformed/oversized cursors, invalid positions, or cursors without paging produce invalid params (`-32602`). Discovery unavailability uses `-32000` with `error.data.code = tool_unavailable`, the requested tool, `allowed: false`, and `mutated: false`.

## Response profiles

Tool calls return `content`, the full `structuredContent` receipt, and `isError`. The default `legacy` profile duplicates the full receipt in text for text-only hosts. Hosts that consume structured content can select:

```sh
cairn mcp --response-profile structured-summary
cairn mcp --response-profile structured-summary --call cairn_readiness '{"root":"fixtures/basic","change":"demo"}'
```

This keeps the structured payload, hashes, schemas, errors, and capability checks unchanged. Text becomes a bounded status summary referring to `structuredContent`, without raw diagnostics, source, or paths. Unknown families remain unclassified; oversized summaries use an omission fallback. The structured payload is not truncated.

Profiles are startup options and also apply to `--call`; they are not tool arguments. Unknown, repeated, or unsupported options fail before dispatch. Use legacy when the host ignores structured content. Successful transport never establishes lifecycle readiness or execution authority.

## Smoke checks and release evidence

From a Cairn checkout:

```sh
cairn agent-receipt smoke-mcp --root .
cairn release-readiness --root .
```

The smoke verifies receipt-tool discovery/schema, a positive agent receipt, malformed gate rejection, and default mutation denial. It records check results and schema, validation, agent-receipt, and receipt hashes.

Release readiness combines lifecycle validation, traceability, MCP smoke, optional stack/function-address evidence, and the required external gate list. Listing gates does not run them. Consumer policy may set `release_readiness_policy.required_external_commands` to a nonempty list of unique nonblank commands. Invalid or unloadable selected policy fails explicitly without falling back.

Cairn checks supplied evidence against lifecycle policy; Valence owns provenance semantics, Mantle build/release binding, Octet extraction, and Kamacite portable receipts. Function-address inputs accept lowercase bare or `b3:` BLAKE3, validate declared schema versions, and reject role/domain mismatches. See [function-address readiness](function-address-preserves-readiness.md) and [authenticated evidence](authenticated-evidence-readiness.md). None of these receipts proves source correctness or release eligibility.

For discovery-policy edits:

```sh
nickel export --format json cairn-policy/mcp-discovery.ncl > cairn-policy/generated/mcp-discovery.json
nix build .#checks.x86_64-linux.mcp-discovery-policy-fresh --no-link
```

## Minimal JSON-RPC session

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"cairn_validate","arguments":{"root":"fixtures/basic"}}}
```

Paging, smaller profiles, and single-payload responses have representation fixtures, not a live host productivity campaign. Measure exposed schemas, discovery calls, restarts, failures, tokens, and correct outcomes before claiming savings.

<!--
r[verify cairn.supersede.mcp_agent_smoke_receipts.docs]
r[verify cairn.supersede.release_readiness_bundle.docs]
r[verify release_evidence.consumer_gate_selection]
r[verify cairn.stack_provenance_gates.boundary.visible]
r[verify cairn.stack_provenance_gates.function_address_digest_normalization.contract]
r[verify cairn.stack_provenance_gates.function_address_input_schema.contract]
r[verify cairn.mcp_discovery.conformance]
r[verify cairn.mcp_discovery.authority]
r[verify cairn.supersede.mcp_server.strict_schemas.docs]
r[verify cairn.supersede.agent_receipt_validation_surface.mcp]
r[verify cairn.mcp_drain_all.plan.read_only]
r[verify cairn.mcp_drain_all.plan.readiness]
r[verify cairn.mcp_drain_all.plan.next_actions]
r[verify cairn.mcp_drain_all.plan.mutation_boundary]
r[verify cairn.agent_workflow_readiness.compatibility]
r[verify cairn.agent_workflow_readiness.shared]
r[verify cairn.agent_workflow_readiness.order]
-->

<!-- r[verify cairn.supersede.mcp_server.verification.docs] -->
