# Context

`add-ambient-code-annotations` supplies admitted Metabox IDs, eligible open tips and `Fresh|Drifted|Missing|Unbound` rows. This adapter consumes those values. A declaration chooses a scope; the selected Nickel policy decides which facts, if any, count against **that declaration**. A saved result never promotes an annotation to signed review, a proved requirement or a completed task.

# Decisions

## Select subjects, not directories mentioned in prose

Two explicit selectors: `change` binds the named change and its declared footprint revision; `repository` binds the declared local repository label and the selected profile's allowed source roots. Repository scope is available without a change for inspection; attaching its result to readiness still requires a declaration for that change and matching scope. Never broaden `change` to `repository` on lookup failure.

For change scope, admit the native concurrent-change footprint for its source/intent revisions. Join its changed/consumed native requirement rows to the current registry and verified trace index; take the union of their exact repository-relative source paths. Carry forward the footprint and trace/registry identities. The footprint's interface names are **not** paths. Unknown scope, unmapped selected requirements or stale index means `scope_unavailable`, not disjoint. An explicitly empty, complete selection is distinct from an absent mapping. Use the existing traceability profile's path admission; match files by exact component sequence, never a string prefix. The intersection unit is the **file**: a trace marker's half-open byte range is not an annotation's one-based line range. In repository mode enumerate admitted sidecars under selected roots including sidecars whose subject file disappeared. Exclude Git internals, lifecycle/evidence outputs and pack storage; selector exclusions are part of scope identity.

For each selected subject admit its per-file sidecar and its parent's directory log. Reduce whole selected logs with the substrate's graph rules, filter by exact subject and open disposition, deduplicate equal wire IDs. Do not chase tag references or opaque URI subjects. Conflicting state across selected stores is unavailable, not an invitation to choose the quieter log. Path confinement applies to sidecars, footprint, index, policy, declaration, receipt and subject through the same root capability; no linked parents/leaves, outside-root reads, command interpolation or network fetches. Use readiness's shared byte/entry budgets across both observations. Exceeded limits, unsupported graph states, malformed logs and changed cohorts have typed failures; a failed scan is not zero blockers.

## Pure projection

Under `crates/cairn-core/src/verified/`, project in-memory scoped tips to rows ordered by `(subject, metabox_id)`. One row may carry several ordered reasons: `open_blocker`, `needs_decision`, `drifted_span`, `alternative`, `revisit`. Count each ID once per reason; never sum those counts as a thread total. Include kind, thread ID, tip ID, normalized span, freshness and trigger disposition. Missing and Unbound stay explicit on selected open rows; neither matches `Drifted`. Preserve alternatives even without a trigger. Report `revisit:<condition>` as a declared prompt to reconsider, not an assertion that the condition happened; display bounded escaped text in local detail, retain only condition digests in saved summaries. No AI inference or executable expressions. Replies neither resolve a blocker nor inherit its severity. Closed/superseded records supply graph context only.

The Octet-checked core receives explicit policy, normalized scope, graph and line observations; no clock, environment, filesystem, processes or Git discovery. Shell owns confined traversal, two-pass cohort checks, hashing artifact bytes and optional receipt publication. Do not introduce another graph reader or readiness finalizer.

## One producer, two CLI spellings

An explicit `cairn probe run --root . --probe-file DECL --out RECEIPT` selects a policy-authorized local `annotation-drift` producer; `cairn annotate probe-receipt --root . --probe-file DECL [--out RECEIPT]` routes to the same runner and command identity, not an alternate trusted receipt signer. Without `--out` print the receipt. Use the existing declared receipt path and safe output rules. Neither path edits `.qual`, source, declarations or lifecycle state. No execution during readiness, observe, gate, sync or archive.

Add a versioned typed result to the existing saved-probe contract; do not put JSON inside a Metabox body or reinterpret `body.id`/`issuer_type` as evidence. Sketch of the bound payload (fields listed in groups):

- `schema = cairn.annotation-drift.v1`; change/repo selector, source/intent and scope identities, policy/profile and producer contract.
- `input_hash`: domain `cairn.annotation-drift-input.v1`, NUL, compact recursively key-sorted JSON of selector, footprint/registry/index identities when selected, sorted inventory (relative log path and exact BLAKE3, including absence), selected subjects and comparison digests/missing dispositions, close-policy inputs including commit observations. Enumeration membership is bound: newly created logs invalidate an old empty result. No self-reference to the output receipt. In repository mode bind normalized discovered inventory, not checkout path or directory iteration order.
- `projection_hash`: distinct `cairn.annotation-drift.v1` domain, NUL and canonical ordered payload excluding its hash; counts, complete disposition, compact matching IDs/reasons and non-claims. Persist only bounded, safe facts; do not embed lines, summaries, issuer URIs, raw stdout or private paths. If the complete saved representation cannot fit, return an explicit non-pass, not a truncated PASS.
- Outer saved receipt: original declaration/command/probe ID, exact requirement IDs, fixture/output and lifecycle bundle identities, policy hash, coverage class, status, assertion results, `valid`, `verdict` and recomputed receipt hash. Wire IDs inside rows remain v0.8.0 MCF IDs, **not** the projection or receipt hash. Validate closed schemas, length, order and duplicate keys. Keep the existing gate bound of 64 KiB per declaration and receipt, at most 64 declarations; direct probe input remains at most 1 MiB.

On use re-observe membership and content under the selected scope and replay the pure projection/expected assertions. Compare the bound inputs, projection and outcome to the saved receipt as well as existing declaration, command, requirement, policy and receipt checks. No trust in self-hashed caller counts. A stale receipt gives an explicit refresh action naming DECL and RECEIPT; it is not refreshed inline. Two matching reads detect observed drift, not an atomic snapshot; no cache grants admission to a later mutation.

## Nickel selects the consequence

A new optional section in the checked policy, exported to `cairn-policy/generated/cairn-policy.json` (no runtime Nickel):

```text
annotation_drift = { version = 1, default_mode = "off", profiles = {
  "spec-driven" = { mode = "advisory", block_on = [] },
  assurance = { mode = "required", block_on = ["drifted_blocker"] }
} }
```

These entries illustrate an **opted-in** project, not shipped profile defaults. Absent section/profile = off. Closed enum for `block_on`: `open_blocker` (any open blocker) or `drifted_blocker` (same row is an open blocker AND Drifted). Reject unknown modes, empty required predicate set and blocking predicates in advisory mode. No rule for numbers of comments, praise, `waiver`, needs-decision or revisit text. No policy selection from a tag.

| Mode | Existing readiness/task-gate composition |
|---|---|
| Off | No discovery, declaration requirement, extra read, field or changed legacy receipt preimage for unconfigured repositories. |
| Advisory | Observe an explicitly selected saved advisory result outside the required-probe list. Surface findings or `unavailable` in the advisory view only. No change to stage validity, verdict or mutation eligibility. |
| Required | Policy requires one matching authoritative task probe declaration and receipt. Missing/invalid selection blocks. Fail the declared assertion when any selected blocking predicate matches. No finding is a pass only for that assertion on a complete, current scan. |

Only a current hash-consistent saved result with `status_class=success`, `status_matches=true`, `valid=true`, `verdict=PASS` and all required assertions passing can remove this probe's blocker. Every other status remains non-passing. Route normalized issues through the existing pure gate finalizer and the same CLI/MCP mutation preflight (`mutated=false` on failure). Advisory selection never weakens an independently declared authoritative probe. No eighth readiness stage.

`cairn readiness CHANGE` and `cairn observe readiness CHANGE` share the report and machine semantics with existing read-only MCP readiness. Bind an enabled projection and its disposition to the evidence cohort. New facts or staleness change observation identity; paged or resumed output cannot reuse a cursor across cohorts. Machine `ok` remains transport status. Distinguish `unavailable` observation from a current failed assertion (`blocked`); preserve stage-local reasons and existing completion, sync and archive decisions.

# Verification and limits

Replay off/advisory/required against disjoint subjects, an empty in-scope inventory followed by a new blocker, source and policy drift, tampered counts, malformed/oversized sidecars and symlinks. Compare direct and alias receipts across roots; compare full readiness with resumed observe output, and verify that failed required evidence prevents mutation without inline execution. A matching receipt establishes a bounded assertion over declared local observations, not external freshness, complete review, correctness, identity, detached source review, formal verification, lifecycle completion or release eligibility.
