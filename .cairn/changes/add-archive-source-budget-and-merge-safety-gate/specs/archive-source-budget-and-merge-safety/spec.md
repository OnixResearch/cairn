# Archive source budget and zero-write merge-safety gate requirements

## ADDED Requirements

### Requirement: Archive evidence size budget and deterministic Nix sourceFilter allowlist

r[cairn.archive_source_budget.evidence_budget] Cairn MUST validate policy-defined `evidence_size_budget` limits (`max_archive_bytes`, `max_file_bytes`, `max_archive_files`) before archive compaction and MUST emit a deterministic Nix `sourceFilter` allowlist excluding non-essential archive payloads from build inputs.

#### Scenario: Over-budget archive fails closed before compaction

- **GIVEN** a repository policy declaring `evidence_size_budget` limits and an archive payload exceeding `max_archive_bytes`, `max_file_bytes`, or `max_archive_files`
- **WHEN** `cairn validate` or archive readiness evaluates the repository
- **THEN** validation SHALL fail closed with a structured budget violation diagnostic and emit no partial archive

#### Scenario: Compliant archive emits deterministic Nix sourceFilter allowlist

- **GIVEN** a repository whose `.cairn/archive/` payload satisfies `evidence_size_budget`
- **WHEN** Cairn emits the Nix `sourceFilter` allowlist
- **THEN** the emitted allowlist SHALL be byte-for-byte deterministic and exclude non-essential archive payloads from Nix store copies

### Requirement: Zero-write merge-safety gate, policy pin check, and agent skill parity

r[cairn.merge_safety_gate.zero_write] `cairn check --merge-safety` MUST execute with zero filesystem writes, fail closed with exit code `1` when independent concurrent open Cairns claim overlapping file or crate footprints without an explicit dependency edge, reject policy/tool version pin drift, and keep bundled `skills/cairn/SKILL.md` aligned with live CLI subcommands.

#### Scenario: Overlapping open Cairn footprints fail closed without writing

- **GIVEN** two concurrent active `.cairn/changes/*` entries declaring overlapping file or crate footprints without a dependency edge
- **WHEN** `cairn check --merge-safety` runs
- **THEN** it SHALL exit with code `1`, name the exact overlapping change pair and scope, and perform zero writes to the repository

#### Scenario: Disjoint open Cairns with matching policy pin and skill pass cleanly

- **GIVEN** concurrent active changes with disjoint footprints, a matching repository policy schema/tool pin, and a golden-checked `skills/cairn/SKILL.md`
- **WHEN** `cairn check --merge-safety` runs
- **THEN** it SHALL exit with code `0` and perform zero writes to the repository
