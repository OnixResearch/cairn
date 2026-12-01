# Evidence bundles and publication

Cairn can export, verify, and materialize local evidence trees. Network transport,
credentials, tags, and remote release publication belong to the caller.

## Export and carry a bundle

```bash
cairn evidence export --root . --out target/cairn-evidence/
cairn evidence verify --root . --bundle target/cairn-evidence/
cairn evidence import --root . --bundle target/cairn-evidence/ \
  --into target/cairn-imported-evidence/
cairn evidence republish --root . --imported target/cairn-imported-evidence/ \
  --out target/cairn-republished-evidence/
```

A normal export includes `requirement-registry.json`, `trace-index.json`, and
`trace-index-verification.json`. The manifest binds the trace index to its exact
registry; verification also compares the saved index with the current root.
Import and republish preserve these artifacts.

For indexing, selection, mirror verification, and local fetch planning, see the
[evidence-registry workflow](agent-run-receipts.md#first-class-evidence-export).
The [global registry](global-registry.md) is a separate rebuildable catalog.
[Requirement IDs](requirement-id-registry.md) and the
[content-bound trace index](content-bound-trace-index.md) describe bundle linkage.

## Index release evidence

Start from a clean current revision and write the index beside its artifacts:

```bash
cairn release-evidence index --root . \
  --out target/release-evidence-current-head/index.md \
  --artifact-dir target/release-evidence-current-head
cairn release-evidence check-index --root . \
  --index target/release-evidence-current-head/index.md --mode current-head
```

Materialize a local publication tree, then preview retention:

```bash
cairn release-evidence publish --root . \
  --index target/release-evidence-current-head/index.md \
  --artifact-dir target/release-evidence-current-head \
  --publish-dir target/cairn-published
cairn release-evidence retention-plan --root . \
  --publish-root target/cairn-published --keep-latest 3 \
  --out target/retention-plan.json
cairn release-evidence rotate --root . --plan target/retention-plan.json
```

Inspect the rotation plan before adding `--execute`. These operations do not
upload releases or delete remote evidence. See [agent-run receipts](agent-run-receipts.md)
for agent receipt fields and replay evidence.

## Interpretation

Trace artifacts establish declared linkage and freshness, not requirement
satisfaction. Receipt validation does not establish the truth of opaque tool
payloads. Signed manifests require independent verification against the caller's
trust policy; a transported file does not establish remote trust.

See [authenticated evidence](authenticated-evidence-readiness.md),
[authoritative completion](authoritative-agent-completion.md), and
[receipt compatibility](receipt-compatibility.md) for their separate admission
rules. Historical release results stay under [release evidence](release-evidence/).

<!-- r[impl cairn.trace_index.evidence_bundle.docs] -->

<!--
r[cairn.supersede.fetch_execute_policy_docs.docs.flow]
r[cairn.supersede.fetch_execute_policy_docs.docs.non_claims]
r[verify cairn.supersede.signed_evidence_manifest.docs]
r[verify cairn.supersede.evidence_manifest_generate.docs]
r[verify cairn.supersede.determinism_coverage_release_evidence.release]
r[verify cairn.supersede.determinism_coverage_release_evidence.bundle_manifest]
r[verify cairn.supersede.determinism_coverage_release_evidence.docs]
r[verify cairn.supersede.determinism_coverage_release_evidence.archive]
r[impl release_evidence.automated_current_head_index.operator_docs]
r[verify release_evidence.automated_current_head_index.operator_docs]
r[verify release_evidence.automated_current_head_index.operator_docs.non_claims]
r[impl release_evidence.publish_materialization.operator_docs]
r[verify release_evidence.publish_materialization.operator_docs]
r[verify release_evidence.publish_materialization.operator_docs.non_claims]
r[impl release_evidence.retention_rotation.operator_docs]
r[verify release_evidence.retention_rotation.operator_docs]
r[verify release_evidence.retention_rotation.operator_docs.non_claims]
r[verify release_evidence.current_head_staleness_guard.operator_docs]
r[verify release_evidence.current_head_staleness_guard.archive_ready]
r[verify release_evidence.current_head_evidence_index.behavior_preserved.focused_checks]
r[impl release_evidence.current_head_staleness_guard.operator_docs]
-->
