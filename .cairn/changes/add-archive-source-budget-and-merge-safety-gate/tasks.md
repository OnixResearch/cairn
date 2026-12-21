# Tasks

## Phase 1 — Archive Size Budget & Nix Allowlist
- [ ] [serial] Add `evidence_size_budget` validation and deterministic Nix `sourceFilter` emission in `crates/cairn-cli/src/{policy.rs, readiness.rs}`. r[cairn.archive_source_budget.evidence_budget]

## Phase 2 — Zero-Write Merge-Safety Gate & Agent Skill
- [ ] [parallel] Implement zero-write `cairn check --merge-safety` (disjoint open footprint check + policy pin check) in `crates/cairn-cli/src/{check_evidence.rs, collaboration.rs}`. r[cairn.merge_safety_gate.zero_write]
- [ ] [serial] Add `skills/cairn/SKILL.md` with a golden CLI doc-oracle test and regression tests for budget, overlap, pin drift, and zero-write guarantees. r[cairn.archive_source_budget.evidence_budget] r[cairn.merge_safety_gate.zero_write]
