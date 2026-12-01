# Workflow profiles

Select a policy-owned profile when creating a change:

```bash
cairn change create NAME --profile PROFILE --root PATH
```

The profile ID and version are stored in `metadata.json`. Selection does not come from user-global files, environment variables, agent prompts, or remote packages. Legacy changes without metadata use `spec-driven`; inspection does not write fallback metadata.

| Profile | Use when | Additional artifacts |
|---|---|---|
| `spec-driven` | The change updates accepted requirements | Proposal, delta specs, design, tasks |
| `assurance` | The change needs explicit risk, verification, and review evidence | `risk.md`, `verification.md`, `reviews/assurance.json` |
| `outcome-machine` | Completion must connect a consumer outcome to observed evidence | `outcome-machine.json` |
| `no-spec-delta` | No accepted-spec change is intended | Local acceptance criteria and classification review; no delta specs |

## Spec-driven and assurance

For `spec-driven`, write `proposal.md`, `specs/<id>/spec.md`, `design.md`, and `tasks.md`. Link tasks to `r[...]` requirements. Run proposal, design, and tasks gates, then sync delta specs and archive after completion.

`assurance` adds the artifacts above. Its `cairn.semantic-review.review-receipt.v1` receipt must approve the current proposal, delta specs, design, risk, tasks, and verification files. Refresh `reviewed_inputs` BLAKE3 hashes after edits; missing or stale review blocks tasks, sync, and archive.

## Outcome-machine

<!-- r[impl cairn.outcome_machine_profile.docs] -->

This extends `spec-driven` with `outcome-machine.json` before the design gate. Choose one route:

- `delivery`: immediate outcome, current consumer, and durable capability contribution.
- `foundation`: current consumer, target outcome, and adoption path.
- `bounded_exception`: urgent work, reason, recurrence decision, revisit trigger, and capability non-claim.

Each route names a maintenance owner, tracked inputs, checks, AI-state facts, fresh-state disposition, completion, and non-claims. Replace every `CAIRN_PLACEHOLDER` before the design gate.

Planning gates can pass with `planned` completion. Completion-sensitive validation, sync, archive, and drain readiness require `completion.status = observed` and at least one evidence reference. Fresh-state reproduction must be `observed` with evidence or `not_applicable` with a bounded rationale.

Each reference has a supported kind, safe change-local path, and 64-character BLAKE3 identity:

```json
{
  "kind": "test",
  "path": "evidence/focused-test.json",
  "blake3": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
}
```

Kinds are `test`, `proof`, `receipt`, `replay`, `observation`, and `review`. Missing, unsafe, oversized, or changed files block completion. Completion authority must remain `repository`; activity counts and generated-code volume do not establish results.

## No-spec-delta

This profile creates `proposal.md`, `design.md`, `acceptance.md`, `tasks.md`, and `reviews/no-spec-classification.json`, without `specs/`.

Set metadata:

```json
{
  "spec_effect": "none",
  "spec_effect_rationale": "Explain the bounded reason."
}
```

Define stable local criteria in `acceptance.md` as `a[change.local-criterion]` followed by the criterion. Every checkbox task must reference a known criterion. These IDs remain local to the archived change, rather than becoming accepted requirements.

The classification review must approve current proposal, design, acceptance, and tasks. A delta spec, missing rationale, malformed criterion, unlinked task, or stale review blocks progress. Valid sync is an explicit no-op: its receipt records `spec_effect = "none"`, acceptance IDs, and review hash, with no accepted-spec write. Archive reloads the inputs and rejects changes since preflight.

## Inspect and interpret

```bash
cairn workflow status CHANGE --root PATH
cairn workflow instructions ARTIFACT --change CHANGE --root PATH
```

CLI and MCP report the selected profile, version, source, effect, artifact graph, acceptance IDs, and review hashes. `--schema` asserts the workflow selection; it cannot override metadata.

Conformance establishes structural rules and review links. A no-spec profile does not prove zero behavior effect; assurance does not prove risk-analysis truth or test sufficiency; outcome-machine does not prove product value or evidence truth. None establishes correctness or release eligibility.
