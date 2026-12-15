# Wave 5: Formal Specification & Proof-Carrying Governance Fabric Specification Delta

## Purpose

Turn Cairn's finite-domain reasoning policies, refinement chains, deductive scoped-claim trees, ambient `.qual` annotations, and `cairn sync`/`archive` lifecycle into purely functional derivations over `mantle-vcs` and Lattice Wave 4.

## ADDED Requirements

### Requirement: Observable-preserving derivations support qualified cross-revision evidence transfer

r[derive.cairn_gov.evidence_transfer] `cairn-policy/revision-classification.ncl` MUST allow evidence transfer across distinct `tree_id`s ONLY when an admitted `transfer.admission_rules` qualification proves the derivation preserves all observables of the check's sensitivity projection; unqualified or behavior-changing derivations MUST fail closed.

### Requirement: Pre-dispatch footprint analysis detects semantic interference across disjoint files

r[derive.cairn_gov.non_interference] `cairn check --merge-safety` MUST evaluate `concurrent-change-footprints.ncl` assumption/guarantee/invalidation interference across concurrent open Cairns and emit deterministic Replay-Train ordering constraints when one change invalidates another's interface assumption.

### Requirement: Spec edits pass finite-model consistency analysis as a floating tip derivation

r[derive.cairn_gov.floating_consistency] Every edit to accepted or delta specs with typed requirement contracts MUST pass `assumptions_satisfiable`, `activation_reachable`, `guarantees_compatible`, and `guarantee_constraining` (`consistency-analysis.ncl`) before change admission.

### Requirement: Typed refinement chains bind verified candidates and proof checkers

r[derive.cairn_gov.typed_refinement] `refinement-typed-dependencies.ncl` MUST support `verified_specification`, `verified_candidate`, `candidate_input`, and `semantic` edges verified by registered `proof_checkers` (`noble`/Lean 4 triple-kernel and `onix_egglog`).

### Requirement: Archives store compact deductive scoped-claim trees backed by Iroh CAS

r[derive.cairn_gov.iroh_archive] Archived changes MUST persist only compact `cairn.scoped-claim.v1` deductive proof trees, `build-or-reuse` receipt digests, and lossless-pack BLAKE3 manifests inside Git while resolving bulk evidence from Iroh CAS and verifying via `cairn compact verify`.

### Requirement: AST-migrating annotations veto Approval bypass only on semantic span edits

r[derive.cairn_gov.annotation_veto] Mechanical AST/WASM derivations MUST migrate `.qual` annotation spans without false drift, whereas any `irreducible_delta` or `fod_inference` mutation inside an open `concern`/`decision` span MUST emit `ANNOTATION_DRIFT=DRIFT_VETO` and force Wave 4's durable `Approval` checkpoint to suspend.

### Requirement: Pinned WASM `cairn` packs eliminate policy drift and enable floating-tip `cairn sync`

r[derive.cairn_gov.wasm_cairn] Repositories MUST be able to execute `cairn` validation and readiness via a pinned `b3:<64 hex>` Lattice WASM Operation Pack so ambient host binaries cannot cause schema drift (`kiln#111`).

r[derive.cairn_gov.floating_sync] `cairn sync` MUST operate as a pure, commutative floating-tip derivation `(base_specs_tree, archived_change_deltas) -> accepted_specs_tree` with BLAKE3 early cutoff and zero `.cairn/specs/` merge conflicts across concurrent archives.
