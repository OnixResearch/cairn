## Phase 1: Qualified Evidence Transfer, Non-Interference & Floating Consistency Specs

- [ ] [serial] Qualify explicit `transfer.admission_rules` in `cairn-policy/revision-classification.ncl` and `cairn-core` for observable-preserving `mantle-vcs` WASM/hermetic derivations, with negative non-equivalent transform tests failing closed. r[derive.cairn_gov.evidence_transfer]
- [ ] [parallel] Integrate `concurrent-change-footprints.ncl` semantic assumption/guarantee/invalidation checks into `cairn check --merge-safety` to emit Replay-Train ordering constraints before Kiln dispatch. r[derive.cairn_gov.non_interference]
- [ ] [parallel] Wire `typed-requirement-contracts.ncl` + `consistency-analysis.ncl` (`assumptions_satisfiable`, `activation_reachable`, `guarantees_compatible`, `guarantee_constraining`) as a floating tip derivation over spec edits. r[derive.cairn_gov.floating_consistency]

## Phase 2: Typed Refinement Proof Checkers, Zero-Bloat Iroh Archives & AST-Migrating Annotations

- [ ] [serial] Register `vermilion`/`noble` Lean 4 triple-kernel and `onix_egglog` in `refinement-typed-dependencies.ncl` `proof_checkers` and emit `verified_candidate` refinement bindings. r[derive.cairn_gov.typed_refinement]
- [ ] [parallel] Bind `scoped-claim-derivations.ncl` deductive proof trees + `build-or-reuse` receipts to `cairn compact archive --profile lossless-pack` backed by Iroh CAS to eliminate archive Git bloat (`mantle#66`). r[derive.cairn_gov.iroh_archive]
- [ ] [parallel] Add AST-preserving `.qual` span migration across mechanical derivations and wire `ANNOTATION_DRIFT=DRIFT_VETO` into Wave 4's conditional Lattice `Approval` bypass. r[derive.cairn_gov.annotation_veto]

## Phase 3: Pinned WASM `cairn` Pack & Floating-Tip `cairn sync`

- [ ] [serial] Package `cairn` core validation/sync/readiness as a locked `b3:<64 hex>` Lattice WASM Operation Pack (`lattice:operation-pack/operation@1.0.0`) eliminating ambient host policy drift (`kiln#111`). r[derive.cairn_gov.wasm_cairn]
- [ ] [serial] Implement purely functional floating-tip `cairn sync` / `cairn archive` with BLAKE3 early cutoff and commutative multi-change archiving, passing `workflows/derive-world-wave5-cairn-governance.ncl`. r[derive.cairn_gov.floating_sync]
