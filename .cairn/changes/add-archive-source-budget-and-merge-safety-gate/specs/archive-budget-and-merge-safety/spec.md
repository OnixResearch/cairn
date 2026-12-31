# Archive Source Budget and Merge Safety Gate Requirements

## ADDED Requirements

### Requirement: Policy-bounded archive evidence size limits and Nix source filter allowlist

r[cairn.archive_budget.evidence_size_limits] Cairn MUST validate `evidence_size_budget` policy limits (`max_archive_bytes`, `max_file_bytes`, `max_archive_files`) before archive compaction and emit a deterministic Nix `sourceFilter` allowlist excluding non-essential archive payloads from build inputs.

#### Scenario: Over-budget archive payload is rejected before compaction

- **GIVEN** a repository policy specifying `evidence_size_budget` bounds for archive bytes, single-file bytes, and archive file count
- **WHEN** archive compaction evaluates a change whose archive payload exceeds any configured bound
- **THEN** compaction MUST fail closed with a structured budget violation diagnostic without mutating accepted archives

#### Scenario: Deterministic Nix sourceFilter allowlist excludes bulky archive payloads

- **GIVEN** a repository with archived Cairn evidence payloads
- **WHEN** Cairn emits the Nix `sourceFilter` allowlist
- **THEN** the emitted allowlist MUST be byte-for-byte deterministic and exclude non-essential archive payloads from build inputs

### Requirement: Zero-write merge-safety gate for concurrent open changes and policy pin checks

r[cairn.merge_safety.zero_write_gate] `cairn check --merge-safety` MUST execute with zero filesystem writes and fail closed (exit code `1`) when two independent open changes declare overlapping path/crate footprints without an explicit dependency edge, when a footprint declaration is malformed, or when repository policy schema/tool version pins are incompatible with the running `cairn` binary.

#### Scenario: Independent open changes with overlapping footprints fail closed

- **GIVEN** two active changes in `.cairn/changes/` with overlapping declared path or crate footprints and no dependency edge between them
- **WHEN** an operator or swarm runs `cairn check --merge-safety`
- **THEN** the command MUST exit with status `1`, report the exact overlapping change pairs, and perform zero repository writes

#### Scenario: Policy version pin mismatch is rejected without mutation

- **GIVEN** a repository policy requiring a newer minimum `cairn` version than the ambient binary
- **WHEN** `cairn check --merge-safety` runs against the repository
- **THEN** the command MUST exit with status `1`, mark `policy_pin.compatible = false`, and perform zero repository writes

### Requirement: Bundled Cairn agent skill CLI parity oracle

r[cairn.merge_safety.skill_doc_oracle] Cairn MUST ship `skills/cairn/SKILL.md` verified by an automated doc-oracle test confirming that documented CLI verbs and flags remain aligned with the built `cairn` binary.

#### Scenario: Skill documentation matches shipped CLI commands

- **GIVEN** the bundled `skills/cairn/SKILL.md` document and the built `cairn` binary
- **WHEN** the CLI doc-oracle test suite runs
- **THEN** every documented command invocation MUST match the shipped CLI surface without drift
