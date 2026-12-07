# Annotation drift readiness probe

## ADDED Requirements

### Requirement: Scope is explicit and content-bound

r[cairn.annotation_drift.scope] Cairn MUST select exact normalized subject paths from a named change's admitted footprint and current registry/trace-index links, or explicitly select repository scope within admitted roots. It MUST bind the selector and scope identities and reject unsafe, unknown or incomplete scope rather than silently scanning more paths or reporting no findings.

#### Scenario: Similar names are not an intersection
- GIVEN a footprint linked to `src/p.rs`, with open blockers on `src/p.rs` and `src/p.rs.old`
- WHEN the change-scoped probe runs
- THEN only the first subject MUST contribute; an explicit repository scope covering both files MUST include both.

#### Scenario: A missing mapping is not an empty footprint
- GIVEN a selected requirement with no admitted path mapping or a stale trace index
- WHEN selecting the change footprint
- THEN the result MUST be unavailable with a scope diagnostic, never a clean or repository-wide fallback.

### Requirement: Project live observations once

r[cairn.annotation_drift.projection] Cairn MUST project the prerequisite's admitted open tips and freshness values in pure deterministic core logic into ordered per-ID findings for unresolved blockers, `status:needs-decision`, `Drifted` spans, `alternative` and `revisit:*`. It MUST exclude closed and superseded observations from findings and keep literal revisit conditions distinct from evidence that a trigger fired.

#### Scenario: Several findings describe one tip
- GIVEN an open drifted blocker requesting a decision, an open alternative tagged `revisit:when-format-changes`, and a closed blocker
- WHEN selected observations are projected
- THEN the first tip MUST appear once with three reasons, the alternative MUST carry a declared reconsideration prompt and the closed blocker MUST contribute no open count.

#### Scenario: An unknown comparison is not drift
- GIVEN a missing hashed span and a second tip without a recorded hash
- WHEN the projection classifies those rows
- THEN it MUST preserve `Missing` and `Unbound` respectively without reporting either as `Drifted`.

### Requirement: Use the existing saved-probe authority boundary

r[cairn.annotation_drift.receipt] Cairn MUST route explicit `cairn probe run` and `cairn annotate probe-receipt` for the same authorized declaration to the same saved-probe producer. The receipt MUST bind declaration, command, requirements, policy, lifecycle, selected inventory, current comparison observations, projection, coverage, assertions and normalized status. A consumer MUST reject stale, malformed, substituted or incomplete evidence without executing the probe.

#### Scenario: An empty inventory changes after capture
- GIVEN a successful saved empty scan and a newly added in-scope sidecar
- WHEN the saved receipt is inspected against the current scope
- THEN its inventory binding MUST fail even if the new sidecar contains no blocker; no receipt may be created by inspection.

#### Scenario: A self-consistent lie is insufficient
- GIVEN counts and receipt hash have been rewritten together to erase an in-scope blocker
- WHEN verifying the projection from current normalized inputs
- THEN replay MUST reject the mismatch; a wrapper PASS alone MUST NOT satisfy a declared assertion.

### Requirement: Opt-in policy selects severity

r[cairn.annotation_drift.policy] Checked Nickel policy MUST own per-profile modes `off`, `advisory` and `required` with absence equivalent to off. Only explicit required predicates for any open blocker or for a blocker that is itself `Drifted` MAY make a matching observation fail the declared check. Required evidence MUST fail closed on unavailable or non-passing results.

#### Scenario: Routine review is not a new gate
- GIVEN an unconfigured project with no receipt and a `.qual` log
- WHEN readiness runs
- THEN it MUST perform no annotation discovery and preserve legacy decisions and receipt semantics; advisory opt-in alone MUST NOT change a stage verdict even when the receipt is missing.

#### Scenario: The selected predicate matters
- GIVEN assurance opts into `drifted_blocker`, with one fresh blocker and a drifted non-blocker
- WHEN the policy evaluates a current complete projection
- THEN neither row MUST cause this predicate to fail; if the blocker itself drifts it MUST fail, while policy selecting any open blocker MUST fail even for the fresh blocker.

### Requirement: Readiness and observation compose without executing

r[cairn.annotation_drift.readiness] Cairn MUST expose the same scoped result, receipt identity, staleness diagnostics and refresh action in `readiness CHANGE`, `observe readiness CHANGE` and their read-only machine views. It MUST preserve existing stage decisions, bind enabled evidence into the observation cohort and route required failures through existing authoritative gate and mutation preflights without inline execution.

#### Scenario: Only a dedicated assertion can pass
- GIVEN a current passing required probe and an unrelated failing completion result
- WHEN readiness and observe inspect the change
- THEN both MUST retain the completion failure; the annotation receipt can satisfy only its own declaration and MUST NOT authorize sync, archive or release.

#### Scenario: Staleness survives transport and blocks required mutation
- GIVEN a previously passing required receipt and a changed in-scope log
- WHEN a resumed observation or governed mutation preflight reads the change
- THEN the observation MUST NOT report unchanged and the mutation MUST be refused with a saved-evidence diagnostic and no writes or probe execution.

### Requirement: Inspection is bounded and replayable

r[cairn.annotation_drift.replay] Cairn MUST consume normalized values in the Octet-checked pure core, use bounded root-confined no-follow shell adapters, and preserve existing saved-gate size and traversal budgets. Equivalent inputs MUST yield identical projection and saved receipt identities independent of checkout path. Results MUST state their limits: declared local observations, not authenticated review, correctness, proof, lifecycle completion or release authority.

#### Scenario: Reproduction does not depend on checkout location
- GIVEN byte-identical scope, declaration, evidence, policy and subject inputs in two local checkouts
- WHEN the explicit probe runs in different directory enumeration orders via either CLI spelling
- THEN the canonical projection, ordered reasons, assertions, receipt hash and non-claims MUST match.

#### Scenario: A failed read cannot become zero findings
- GIVEN a symlinked sidecar, exhausted traversal budget or a saved gate receipt larger than 64 KiB
- WHEN the enabled check observes its inputs
- THEN it MUST report the bounded failure without following the link, truncating to a pass or disclosing source text.
