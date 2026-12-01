# ADR document collaboration

Cairn represents an Architecture Decision Record (ADR) with the `xyz.onixresearch.adr` profile over the shared transport-neutral document core.

## Commands

```text
cairn adr import   --store DIR --document-id ID --base-revision git_oid:OID \
             --authors A --reviewers R --approvers Q --publishers P \
             --decision decision.md [--workspace ID] [--policy FILE] [--execute]
cairn adr status   --store DIR --document-id ID
cairn adr update   --store DIR --document-id ID --actor ACTOR --text T [--execute]
cairn adr accept   --store DIR --document-id ID --actor APPROVER [--execute]
cairn adr deprecate --store DIR --document-id ID --actor ACTOR [--execute]
cairn adr supersede --store DIR --document-id ID --actor ACTOR --replaces ADR_ID [--execute]
cairn adr conflict --store DIR --document-id ID
cairn adr resolve  --store DIR --document-id ID --actor ACTOR --text T [--execute]
cairn adr number   --store DIR --document-id ID --number N --registry SNAPSHOT_ID --publisher ACTOR
cairn adr publish  --store DIR --document-id ID --out DIR
```

Commands with `--execute` preview the operation when that flag is absent. Mutation commands accept an optional `--operation-id ID` to name the recorded operation. Import defaults `--workspace` to `workspace:adr`. The decision file is bounded to 4 MiB and must not be a symlink.

## Roles and immutability

Author, reviewer, approver, and publisher role sets are immutable at the root. An approver performs acceptance. Once a decision is accepted its source artifacts are frozen: any later artifact edit is rejected as an `ImmutableDecision`.

## Identity and numbering

The ADR document ID is independent of any provider object ID. `number` returns a set-once numbering plan bound to an explicit local registry snapshot. `publish` returns a materialization plan. Neither command writes its plan, accepts `--execute`, contacts a remote, or establishes global uniqueness.

## Lineage and supersession

Typed links record supersession, reciprocal lineage expectations, RFD origin, related decisions, and implementation evidence. Superseding an ADR does not claim cross-object atomicity.

## Storage

These CLI commands read and write `<ID>.portable.json` under `--store`.
The shared core also supports the profile through the [Radicle COB adapter](radicle-cob-git-store-adoption.md); the commands above do not perform remote synchronization.

## Claim boundary

A passing ADR receipt proves only the recorded neutral state, selected local backend observations, configured role checks, deterministic reduction, and a bounded materialization plan. It does not prove remote publication, synchronization, global number uniqueness, semantic review quality, link truth, source correctness, or release eligibility.
