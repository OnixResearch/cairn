# Release-decision collaboration

Cairn represents a release decision with the `xyz.onixresearch.release-decision` profile over the shared transport-neutral collaboration machinery.

## Commands

```text
cairn release-decision create     --store DIR --decision-id ID --base-revision git_oid:OID \
                            --source-revision S --artifact-manifest M --artifact-identity A \
                            --target-label T --release-label R \
                            --proposers P --reviewers Q --approvers A --withdrawers W --invalidators I [--workspace ID] [--policy FILE] [--execute]
cairn release-decision status     --store DIR --decision-id ID
cairn release-decision evidence   --store DIR --decision-id ID --actor ACTOR --evidence-id E --schema S \
                            --verification-role R --verdict V --external-identity X [--policy FILE] [--execute]
cairn release-decision finding    --store DIR --decision-id ID --actor ACTOR --finding-id F [--blocker-class B] [--execute]
cairn release-decision vote       --store DIR --decision-id ID --actor ACTOR --kind approve|reject [--execute]
cairn release-decision withdraw|invalidate|supersede --store DIR --decision-id ID --actor ACTOR [--reason R] [--execute]
cairn release-decision conflict   --store DIR --decision-id ID
cairn release-decision export     --store DIR --decision-id ID
```

Commands with `--execute` preview the operation when that flag is absent. Evidence, finding, vote, and lifecycle commands accept an optional `--operation-id ID` to name the recorded operation. Create defaults `--workspace` to the base-revision string.

## Candidate binding

A decision binds one immutable candidate descriptor (source revision, artifact manifest, artifact identity, target label, release label). The candidate root stays separate from the decision ID, provider object ID, release label, and artifact identity. Candidate substitution fails closed; a replacement candidate requires a distinct decision ID and an explicit supersession relation.

## Roles and votes

Proposer, reviewer, approver, withdrawer, and invalidator role sets are immutable at the root. A proposer cannot approve a candidate. Every vote binds one exact review-basis root derived from the candidate, policy, required evidence, findings, and blocker dispositions.

## Evidence and blockers

Evidence links preserve verification role and claim scope; recorded-only evidence cannot satisfy a property slot. Unresolved policy-blocking findings block approval. Concurrent blocker dispositions remain visible as explicit conflicts.

## Verdicts and lifecycle

Approval requires sufficient current approve votes with no reject vote or unresolved blocker; reject requires the reverse; both present is an explicit decision conflict. Withdrawal, invalidation (preserving the prior approval and review basis), and supersession (reported per-object, not atomic) follow policy rules.

## Storage

These CLI commands read and write `<ID>.portable.json` under `--store`.
The shared core also supports the profile through the [Radicle COB adapter](radicle-cob-git-store-adoption.md); the commands above do not perform remote synchronization.

## Claim boundary

An approved release-decision receipt does not execute a release, move a tag, or deploy. It proves only the recorded neutral state, configured role checks, evidence validation summaries, review-basis and vote identities, deterministic reduction, and a bounded lifecycle fact. It does not prove artifact publication, synchronization, remote trust, source correctness, or release eligibility.
