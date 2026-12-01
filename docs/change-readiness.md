# Change readiness

`cairn readiness CHANGE` reports artifact, proposal, design, tasks, completion, sync, and archive states in one read-only call. It does not run checks or mutate lifecycle files.

```bash
cairn readiness demo --root fixtures/basic
cairn readiness demo --root fixtures/basic --format summary
cairn --machine readiness demo --root fixtures/basic
cairn mcp --call cairn_readiness '{"change":"demo","root":"fixtures/basic"}'
cairn drain-plan --root fixtures/basic --view readiness
```

JSON is the default. CLI and MCP share the semantic report and receipt identity. Machine-envelope `ok: true` means successful transport, not lifecycle readiness. `drain-plan` without `--view` retains its legacy receipt.

## Read the result

| State | Meaning |
|---|---|
| `ready` | The stage's existing validator accepted the observation |
| `blocked` | A prerequisite or validator rejected progress |
| `unavailable` | Missing, unreadable, unsafe, inconsistent, or unsupported observation |
| `not_applicable` | Explicitly excluded by the supplied observation; not inferred for completion |

`valid` describes report consistency; `classification` combines lifecycle states. A consistent report can still be blocked. Identity conflicts set `valid: false` and make all stages unavailable. Original decisions remain in `stages[].decision`.

Actions suggest artifact repair, evidence refresh, dependency waits, or existing mutation previews. They are advisory. Known equivalent repairs share an action; unknown diagnostics remain `unresolved` without invented commands. Saved-probe actions name the admitted receipt or declaration path. Preview `argv` preserves explicit root, policy, and evidence selections and never includes `--execute`.

## Supply completion evidence

```text
cairn readiness CHANGE --root REPO \
  --contract contract.json --results results.json --subject-hash HASH
```

Supply all three selectors. Paths are root-relative regular files, reject symlinks, and share a 16 MiB limit. The subject hash is caller-supplied; Cairn does not measure a source-code identity here. The completion validator checks subject, policy, contract, and results. An `authoritative` classification does not override a failed verdict or invalid result.

Without these inputs, completion remains unavailable and mutation previews remain blocked as required. Artifact presence and checked tasks cannot replace execution evidence.

Repeated `--cross-repo-evidence FILE` options supply `cairn.cross-repo-receipt-summary.v1` summaries (MCP: `cross_repo_evidence` array). This route accepts at most 64 root-relative files of 64 KiB each. It does not discover bundles or fetch repositories. Unsafe, missing, oversized, or malformed evidence makes affected mutation observations unavailable.

## Compact agent view and exact details

`--view agent` selects bounded JSON; `--view full` is the default. Agent output retains the full receipt hash, original `readiness_policy_hash`, and separate `view_policy_hash`. `--max-bytes` and `--max-entries` may lower policy limits. `complete: false` means details remain omitted; omitted selectors retain stable order.

Retrieve one detail with all three options:

```text
cairn readiness CHANGE --root REPO \
  --detail-kind blocker --detail-id ID --expected-receipt FULL_RECEIPT_HASH
```

Detail kinds are `blocker`, `action`, and `stage`. The shell rebuilds the full report and refuses stale hashes or unknown selectors. MCP accepts the equivalent `detail` object. Agent and detail output require JSON, not `--format summary`.

Byte limits count compact standalone CLI JSON plus its final LF, excluding machine/MCP framing. An envelope that cannot fit fails; Cairn does not truncate stage states or actions to make it fit. Neither compact output nor detail retrieval authorizes mutation.

## Readiness-backed drain view

`cairn drain-plan --view readiness` returns `cairn.drain-readiness.v1`: a readiness report per active change, dependency and ready-task order, and advisory actions. An unarchived dependency blocks implementation selection and sync/archive previews even if local stages pass.

Evidence is explicit and keyed by exact active change identifiers:

```json
{
  "schema": "cairn.workflow-readiness-manifest.v1",
  "changes": [{
    "change": "example",
    "contract": "contract.json",
    "results": "results.json",
    "subject_hash": "<subject-hash>",
    "cross_repo_evidence": ["upstream.json"]
  }]
}
```

Select it with `--evidence-manifest FILE` (MCP: `evidence_manifest`). Policy lives in `cairn-policy/workflow-readiness.ncl`. Duplicate or unknown changes, unsafe paths, partial selectors, unknown fields, schema drift, and exceeded bounds fail with `workflow_readiness.manifest.*` diagnostics. Missing selectors remain unavailable. The adapter neither discovers evidence nor executes selected actions.

## Observation limits

| Resource | Bound |
|---|---|
| Stages / blockers / target length | 7 / 512 / 4096 bytes |
| Semantic observation | 16 MiB |
| Lifecycle source file / total | 1 MiB / 16 MiB |
| Each traversal | 16,384 entries, 64 relative components |
| Shared request across both observation passes | 64 MiB, 65,536 entries |
| Policy | 16 MiB, no linked parents or leaves |
| Saved probes | 64 declarations, 64 KiB per declaration or receipt |

All readers retain their smaller local limits, and failed reads consume bytes already read. The drain view shares one request budget across changes; exhaustion can make later observations unavailable.

The shell repeats observations and rejects cohort differences. This detects observed drift but is not an atomic filesystem snapshot. Mutation observations bind exact validation-source bytes, including accepted specs outside merge targets. Stage-local failures preserve independently admitted earlier gates and completion decisions; a sync-only merge failure does not discard archive, and an unavailable dependency scan is never treated as empty.

## Evidence and boundaries

Core readiness/workflow tests and CLI `readiness`, `readiness_completion`, `readiness_isolation`, and `readiness_drain` tests compare reports with their original validators, including stale subjects, missing results, symlinks, failed profiles, and saved-probe errors. The Nix `readiness-policy-fresh` check covers policy and contract freshness.

The basic fixture replaces three gate diagnostic calls plus a separate completion diagnostic with one report. This is command-count evidence, not a latency or productivity benchmark. Legacy receipts remain unchanged; fixture parity does not justify switching every consumer's default.

Readiness reports selected observations. It does not prove evidence truth, implementation correctness, release eligibility, or future mutation authority.

<!-- r[impl cairn.unified_readiness.transport] r[impl cairn.unified_readiness.actions] -->
