## Formal Specification & Proof-Carrying Governance Fabric (Wave 5)

```text
Spec Edit (specs/*/spec.md + typed-requirement-contracts.ncl)
  --[floating tip: consistency-analysis (250k states)]--> proves compatible, reachable, constraining
  --[concurrent-change-footprints (262k worlds)]--------> proves non-interference OR emits Replay-Train order
  --[pinned WASM cairn pack (b3:...)]-------------------> zero host binary/policy drift (kills kiln#111)
  --[AST-migrating .qual spans + drift probe]-----------> vetoes Wave 4 Approval bypass on semantic edit
  --[revision-classification qualified transfer]--------> transfers verified receipts across equivalent rebases
  --[scoped-claim-derivations + Iroh lossless-pack]-----> compact KB archive proof tree (kills mantle#66)
  --[floating tip: commutative cairn sync]--------------> zero .cairn/specs/ merge conflicts
```

### Key Formal Guarantees & Non-Claims
1. **Qualified Evidence Transfer (`revision-classification.ncl`)**: Transfer rules remain default-off and require explicit qualification receipts proving the derivation's WASM/hermetic transform leaves every observable in the target check's sensitivity projection invariant. Unqualified transforms never transfer evidence.
2. **Semantic Non-Interference (`concurrent-change-footprints.ncl`)**: Disjoint file paths no longer falsely imply semantic independence; interface invalidations generate explicit Replay-Train sequencing edges.
3. **AST-Migrating `.qual` Annotations**: Mechanical WASM/Egglog transforms update span line/byte offsets deterministically without changing semantic content digests; any edit modifying logic inside an open `concern`/`decision` span emits `ANNOTATION_DRIFT=DRIFT_VETO` to block Wave 4's Approval fast-path.
4. **Zero-Bloat Iroh-CAS Archives**: `.cairn/archive/` commits contain only canonical `cairn.scoped-claim.v1` deductive proof trees, `build-or-reuse` receipt digests, and lossless-pack BLAKE3 manifests; bulk logs/traces resolve lazily from Iroh CAS and verify via `cairn compact verify`.
5. **Pinned WASM `cairn` + Floating `cairn sync`**: Every repo pins its exact `cairn` WASM pack digest (`b3:<64 hex>`), and `cairn sync` reduces archived change deltas onto `.cairn/specs/` deterministically with BLAKE3 early cutoff.
