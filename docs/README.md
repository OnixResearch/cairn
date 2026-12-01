# Cairn documentation

Start with the [README](../README.md) for installation and a working change draft,
then follow the [tutorial](tutorials/make-a-cairn.md). These guides describe current
`main`; tagged releases may expose fewer commands.

## Plan and complete a change

| Task | Guide |
|---|---|
| Understand proposal, design, tasks, sync, and archive | [Lifecycle operations](lifecycle.md) |
| Choose spec-driven, assurance, outcome-machine, or no-spec-delta work | [Workflow profiles](workflow-profiles.md) |
| Inspect required artifacts and their state | [Artifact workflow](artifact-workflow.md) |
| Find blockers and distinguish planning from completion | [Change readiness](change-readiness.md) |
| Select an implementable task | [Implementation readiness](implementation-ready.md), [selected work](selected-work.md) |
| Apply requirement additions, modifications, and removals | [Delta merge](sync-delta-merge.md) |
| Track dependencies across repositories | [Cross-repo dependencies](cross-repo-change-dependencies.md) |
| Inspect work as a board, map, or graph | [Lifecycle views](lifecycle-views.md) |
| Move planning outside the checkout or open a workset | [Lifecycle stores](lifecycle-stores.md) |

## Agents and local checks

| Task | Guide |
|---|---|
| Connect an MCP client | [MCP server](cairn-mcp.md) |
| Consume CLI results | [Machine outcomes](cli-machine-contract.md), [gate interchange](gate-interchange.md) |
| Install project-local agent instructions | [Generated workflows](generated-agent-workflows.md) |
| Declare and retrieve bounded context | [Agent guidance](agent-guidance-context.md), [incremental observations](incremental-observations.md) |
| Bootstrap a consumer repository | [Bootstrap preview and apply](consumer-bootstrap-preview.md), [dependency boundary](bootstrap-dependencies.md) |
| Define and verify a fast check loop | [Developer-loop profiles](developer-loop-profiles.md) |
| Choose checks and prepare evidence | [Verification guidance](verification-impact.md), [check-evidence producer](check-evidence-producer.md) |
| Check prose without rewriting it | [Prose checks](prose-check.md) |
| Measure saved agent runs | [Offline benchmark](agent-benchmark.md) |
| Read the maintained workflow source | [Hermes workflow](hermes/cairn-workflow-skill.md) |

## Requirements and assurance

| Topic | Guide |
|---|---|
| Stable requirement identities and freshness | [Requirement registry](requirement-id-registry.md), [trace index](content-bound-trace-index.md) |
| Finite requirement semantics | [Typed contracts](typed-requirement-contracts.md) |
| Target levels, evidence binding, and convergence | [Convergence](convergence.md) |
| Reasoning laws and qualification | [Reasoning kernel](reasoning-kernel-laws.md) |
| Structural substance checks | [Lifecycle substance](lifecycle-substance.md) |
| Saved probe and bounded-checker results | [Probe gates](authoritative-probe-gates.md), [Kani](kani-receipt-gates.md), [state-machine receipts](state-machine-receipts.md) |
| Small readiness fixtures | [Formal proof](formal-proof-readiness-fixture.md), [Trellis](trellis-proof-readiness.md), [electrical circuits](electrical-circuit-primitives.md) |
| Upstream comparison and retained evidence | [Buoy comparison](buoy-traceability-comparison.md) |

## Evidence and releases

| Topic | Guide |
|---|---|
| Receipt inspection, replay, and evidence commands | [Agent-run receipts](agent-run-receipts.md) |
| Repository-owned completion decisions | [Authoritative completion](authoritative-agent-completion.md), [replayable completion](replayable-completion.md) |
| Stable public fields | [Receipt compatibility](receipt-compatibility.md) |
| Detached signed source reviews | [Source review](source-review.md) |
| Producer keys and typed evidence links | [Authenticated evidence](authenticated-evidence-readiness.md), [evidence chains](evidence-chain-readiness.md) |
| Carry and index evidence | [Publication](evidence-publication.md), [global registry](global-registry.md) |
| Canonical Preserves identities | [Receipt workflow](preserves-receipts.md), [dependency updates](preserves-dependency-bumps.md) |
| Hash and role separation | [Hash policy](hash-algorithm-policy.md), [nominal identities](nominal-evidence-identities.md), [function-address readiness](function-address-preserves-readiness.md) |
| Durable release execution records | [Release-run ledgers](release-run-ledgers.md) |
| Record draft provenance | [AI-assisted drafts](ai-assisted-draft-provenance.md) |
| Check recorded package support | [aarch64 boundary](aarch64-release-support.md), [post-tag smoke results](post-tag-remote-install-smoke.md) |

## Collaboration

- [Change backends](collaboration-backends.md): portable JSON and local signed COB objects.
- [RFDs](rfd-collaboration.md) and [ADRs](adr-collaboration.md): proposals and architecture decisions.
- [Verification obligations](verification-obligation.md), [release decisions](release-decision.md), and [policy exceptions](policy-exception.md): explicit decision records.

## Implementation and maintenance

- [Architecture](architecture.md), [Nickel export](standalone-nickel-export.md), and [contributing](../CONTRIBUTING.md).
- [Bounded-tree adoption](bounded-tree-adoption.md), [COB storage adoption](radicle-cob-git-store-adoption.md), and [Oxide lifecycle patterns](oxide-lifecycle-patterns.md).
- [Steel orchestration](steel-orchestration.md), [workspace contracts](workspace-contract-matrix.md), and [toolchain profiles](toolchain-profile-matrix.md).
- [Adoption reports](adoption-report.md), [repository remote](git-remote.md), and [licensing](licensing.md).

## Plans and historical records

[Utility program](cairn-utility-program.md), [agent-efficiency roadmap](agent-efficiency-roadmap.md),
[planning evidence](agent-efficiency-planning-evidence.md), [launch plan](gtm/launch.md),
and [maintainability inventory](maintainability-hotspots.md) retain their planning or
measurement scope. They are not a substitute for current command behavior.
[Release evidence](release-evidence/) records historical revisions.
