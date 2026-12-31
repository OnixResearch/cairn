# Tasks

## Phase 1 — Archive Size Budget & Nix Allowlist
- [ ] [serial] [task:budget] Add `evidence_size_budget` validation and deterministic Nix `sourceFilter` emission in `crates/cairn-cli/src/{policy.rs, readiness.rs}`. r[cairn.archive_budget.evidence_size_limits]

## Phase 2 — Zero-Write Merge-Safety Gate & Agent Skill
- [ ] [serial] [task:merge-safety] [after:budget] Implement zero-write `cairn check --merge-safety` (disjoint open footprint check + policy pin check) in `crates/cairn-cli/src/{check_evidence.rs, collaboration.rs}`. r[cairn.merge_safety.zero_write_gate]
- [ ] [parallel] [task:skill-oracle] [after:merge-safety] Add `skills/cairn/SKILL.md` with a golden CLI doc-oracle test and regression tests for budget, overlap, pin drift, and zero-write guarantees. r[cairn.merge_safety.skill_doc_oracle] r[cairn.archive_budget.evidence_size_limits] r[cairn.merge_safety.zero_write_gate]
