# Lifecycle operations

An active change lives in `.cairn/changes/<name>/`; accepted requirements live in
`.cairn/specs/`. Choose a [workflow profile](workflow-profiles.md) for the artifacts
and evidence the work requires. Start with the [tutorial](tutorials/make-a-cairn.md).

## Requirements and tasks

Requirements use a stable `r[...]` identity and a normative word: `MUST`, `SHALL`,
`SHOULD`, or `MAY`. Scenario blocks use `GIVEN`, `WHEN`, `THEN`, and optional `AND`.
For example:

```markdown
### Requirement: Semantic review CLI
r[cairn.semantic_review.semantic_review_receipts.cli] The system MUST expose semantic review receipt validation through a deterministic CLI command.

#### Scenario: Valid receipt passes
r[cairn.semantic_review.semantic_review_receipts.cli.cli.valid]
- GIVEN a valid semantic review receipt
- WHEN the operator runs `cairn review validate <receipt>`
- THEN Cairn emits a valid deterministic validation receipt
```

The form follows [EARS](https://doi.org/10.1109/RE.2009.9). Marker checks recognize
`r[...]`, `r[impl ...]`, `r[verify ...]`, `r[depends ...]`, and `r[related ...]`.
They check declared linkage, not requirement satisfaction:

```bash
cairn traceability coverage --root . --json
```

`cairn tracey coverage` remains a compatibility alias. See the
[content-bound trace index](content-bound-trace-index.md) for export and freshness.

Before, the checklist leaves ordering implicit:

```markdown
- [x] Implement the core.
- [ ] Add the CLI.
```

After, tasks name their requirements and predecessor. The `example.*`
requirements below must exist in the change or accepted specs:

```markdown
- [x] [serial] [task:core] Implement the core. r[example.core]
- [ ] [serial] [task:cli] [after:core] Add the CLI. r[example.cli]
```

Task ordering is opt-in. Add `[task:<id>]` and `[after:<task-id>]` to checkbox tasks;
when ordering is active, every task needs one unique identity. Unknown predecessors,
cycles, and work marked in progress or complete before its predecessors are done
are rejected. The
`[depends:...]` lifecycle marker does not create a task-order edge.

Changes can also declare dependencies in `metadata.json`:

```bash
cairn change depend add my-change prerequisite --root .
cairn change depend add my-change prerequisite --root . --execute
cairn change graph --root . --format mermaid
cairn change next --root .
```

Archived dependencies count as satisfied. Active dependencies block sync and
archive. Unknown changes, duplicates, self-dependencies, and cycles are rejected.

## Sync and archive

```bash
cairn sync my-change --root .
cairn sync my-change --root . --execute
cairn archive my-change --root .
CAIRN_ARCHIVE_DATE="$(date +%F)" cairn archive my-change --root . --execute
```

Both commands preview by default and recheck the selected gate before mutation.
Sync applies explicit ADDED, MODIFIED, or REMOVED requirement operations while
preserving the accepted spec's wrapper; see [delta merge](sync-delta-merge.md).
Archive moves the completed package to `.cairn/archive/`. Mutations emit a BLAKE3
manifest. A valid `no-spec-delta` sync is an explicit no-op.

`CAIRN_ARCHIVE_DATE` supplies the `YYYY-MM-DD` directory prefix. Without it or the
legacy `IRONSPEC_ARCHIVE_DATE`, Cairn uses `1970-01-01`; it does not read the wall
clock for this value. The example above lets the calling shell choose today's date.

## Structured artifacts and probes

Nickel contracts can validate structured lifecycle bundles. `cairn lifecycle
export` writes or checks canonical JSON; `render-markdown` and `import-markdown`
provide the Markdown boundary. JSON is the runtime format. Preserves remains a
future canonical candidate, and Steel is not lifecycle source.

Ordinary gates do not execute probes. Run a declared probe first and retain its
receipt:

```bash
cairn probe run --root . --probe-file "$PROBE_FILE" --out target/probe-receipt.json
cairn gate tasks my-change --root .
```

Set `PROBE_FILE` to a reviewed probe declaration. `--out` names one receipt file;
use the path specified by the gate declaration's `receipt_path`. See
[probe gates](authoritative-probe-gates.md) and [Kani receipts](kani-receipt-gates.md)
for saved-evidence rules. Inline execution is disabled: `gate ... --run-probes`
returns a blocking diagnostic. Run `probe run` separately and retain its receipt.

## Compact archived changes

Lossless compaction is separate from archive completion:

```bash
cairn compact archive --root . --profile lossless-pack --out target/compact-plan.json
cairn compact archive --root . --plan target/compact-plan.json --execute
cairn compact verify --root .
cairn compact unpack --root . --archive "$ARCHIVE_ID"
cairn compact unpack --root . --archive "$ARCHIVE_ID" --execute
```

Set `ARCHIVE_ID` to an existing archive directory name. The pack retains raw
objects under BLAKE3 identities, canonical manifests, and pointers. Its chained
ledger detects changes within the observed sequence. Only `lossless-pack` can
execute; `lossy-summary` is rejected. Verification establishes local representation
integrity, not release eligibility.

## Migrate legacy layouts

Normal commands require `.cairn/`. Preview migration from legacy `cairn/`,
`openspec/`, or `ironspec/`, then use the returned hash:

```bash
cairn migrate cairn --root .
cairn migrate cairn --root . --execute --plan-hash "$PLAN_HASH"
```

Replace `cairn` with the source layout when needed. Migration never overwrites
existing native files and rejects source, destination, action, or policy drift
between preview and execution.

<!--
r[impl cairn.structured_lifecycle.typed_authoring]
r[impl cairn.structured_lifecycle.runtime_bundle]
r[impl cairn.structured_lifecycle.markdown_projection]
r[impl cairn.structured_lifecycle.migration]
r[impl cairn.structured_lifecycle.format_strategy]
r[impl cairn.probe_execution_boundary.default_gate_no_execution]
r[impl cairn.probe_execution_boundary.explicit_probe_run]
r[impl cairn.probe_execution_boundary.gates_verify_receipts]
r[impl cairn.probe_execution_boundary.inline_probe_mode]
r[impl cairn.probe_execution_boundary.fail_closed]
r[verify cairn.structured_lifecycle.format_strategy.nickel_authoring]
r[verify cairn.structured_lifecycle.format_strategy.generated_json]
r[verify cairn.structured_lifecycle.format_strategy.preserves_candidate]
r[verify cairn.structured_lifecycle.format_strategy.steel_not_source]
r[verify cairn.structured_lifecycle.format_strategy.steel_probe_dsl]
-->

<!--
r[impl cairn.change_dependency_graph.docs.discoverability]
r[verify cairn.change_dependency_graph.docs.discoverability.local]
r[verify cairn.change_dependency_graph.docs.discoverability.boundary]
r[impl cairn.task_ordering.markers]
r[impl cairn.task_ordering.drain]
r[impl cairn.determinism.preserves_operator_docs.discoverability]
r[impl cairn.determinism.preserves_dependency_bump_runbook.discoverability]
r[impl cairn.semantic_review.semantic_review_receipts.docs]
r[impl cairn.semantic_review.semantic_review_receipts.docs.docs.non_claims]
r[impl cairn.semantic_review.semantic_review_boundary.boundary.boundary.claims]
-->

<!--
r[impl cairn.sync_archive.compaction.docs]
r[impl cairn.sync_archive.compaction.docs.chain_merkle]
r[impl cairn.sync_archive.compaction.docs.non_claims]
-->
