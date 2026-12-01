# Documentation refresh

## Context

Cairn has a large implemented CLI. Its entry page currently doubles as a command
catalog, while some guides still describe earlier behavior. The documentation
also contains traceability markers, test-enforced public contracts, and a
byte-pinned agent workflow that cannot be treated as ordinary prose.

## Decisions

### Decision: Ground instructions in source and executable examples

**Choice:** Check commands against handlers and tests, then exercise representative
flows with the built CLI. Explain planning readiness separately from completion.

**Rationale:** Shorter prose is useful only when its instructions and claims remain
correct.

### Decision: Separate onboarding from reference material

**Choice:** Keep one quick start in the README. Put receipt compatibility, source
review, architecture, collaboration backends, lifecycle operations, and evidence
publication in linked guides with a task-oriented index.

**Rationale:** First-time users can start quickly; integrators retain the exact
fields and workflows they need.

### Decision: Preserve contract coverage and historical records

**Choice:** Preserve requirement trace markers, all public receipt assertions,
generated policy, fixtures, and the pinned Hermes workflow. Move the schema-doc
test's input path to the new compatibility page without removing assertions.

**Rationale:** This changes presentation and corrects stale descriptions without
changing accepted requirements or runtime behavior.

## Verification

Build the CLI; execute the README flow in a temporary root; run the affected
native documentation tests and workflow-profile checks; audit Markdown links,
fences, command syntax, trace markers, and preserved artifacts. Record actual
results and limitations in evidence. Run this package's gates, no-op sync, and
archive through Cairn.
