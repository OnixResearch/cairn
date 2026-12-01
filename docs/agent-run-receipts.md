# Agent-run receipts

Agent-run receipts record plans, side effects, verification metadata, and replay identities. The v1 envelope is now a legacy inspection format. Use [authoritative agent completion](authoritative-agent-completion.md) for repository-owned completion checks. r[verify cairn.supersede.agent_run_receipts.schema]

## Canonical envelope

A receipt is canonical JSON with these required fields:

- `schema_version`: currently `cairn.agent_run_receipt.v1`
- `task_id`: stable task/run identifier chosen by the wrapper
- `agent_identity`: bounded model/provider/wrapper metadata
- `input_hash`: BLAKE3 hash of the captured prompt/input manifest
- `plan_hash`: BLAKE3 hash of the pre-mutation plan, or the explicit no-mutation plan constant for read-only runs
- `tool_manifest`: bounded list of tools available or used by the wrapper
- `mutation_manifest`: files, lifecycle actions, network writes, secret accesses, deploys, or other side effects
- `verification_manifest`: producer-declared checks and artifact evidence
- `nondeterminism_manifest`: captured and forbidden entropy sources
- `replay_evidence`: deterministic replay preflight evidence for Cairn tool surfaces
- `verdict`: wrapper verdict such as `success`
- `receipt_hash`: BLAKE3 hash of the canonical receipt with `receipt_hash` excluded

Receipts should store bounded summaries, manifests, and hashes rather than raw transcripts or full tool logs. Secret-bearing values should be redacted and represented by metadata or content hashes. r[verify cairn.supersede.agent_run_receipts.schema.bounded_content]

## Plan before mutation

Record intended files, lifecycle actions, external writes, deploys, secret access,
verification commands, and rollback boundaries before side effects. The receipt's
`plan_hash` must identify that plan, and `mutation_manifest` must stay within it.
A non-empty side-effect manifest cannot use the no-mutation plan constant.

<!--
r[verify cairn.supersede.agent_run_receipts.plan_link]
-->

## Nondeterminism manifest

Classify entropy as `clock`, `network`, `model_provider`, `environment`, `random`,
`remote_api`, or `external_artifact`. Each captured entry needs bounded metadata
or a content hash. Entries in `forbidden_uncaptured` fail validation.

<!--
r[verify cairn.supersede.agent_run_receipts.nondeterminism]
-->

## Replay evidence

Agent receipts must bind completion claims to replay-checked Cairn surfaces. The
`replay_evidence` object contains:

- `replay_receipt_hash`: BLAKE3 hash from a passing `cairn determinism replay` receipt
- `replay_policy_hash`: BLAKE3 hash of the generated policy used by replay
- `replay_selected_cases`: replay case ids covered by the evidence
- `replay_selected_groups`: replay group ids covered by the evidence; wrappers should include `agent`
- `replay_verdict`: must be `pass`
- `replay_environment_attestation_hash`: optional BLAKE3 hash from the replay receipt's `environment_attestation.attestation_hash`
- `replay_artifact_path`: optional display-only path for local operators

## First-class evidence export

Export the canonical evidence directory:

```sh
nix run .#cairn -- evidence export --root . --out target/cairn-evidence/
nix run .#cairn -- evidence verify --root . --bundle target/cairn-evidence/
```

The bundle contains coverage, agent replay and verification, release readiness,
agent receipt and bundle, manifest and verification, and export receipts. It also
includes the [requirement registry and trace index](content-bound-trace-index.md#use-the-normal-evidence-bundle).
The export receipt records relative artifact paths, BLAKE3 hashes, linked receipt
identities, and issues from nested checks.

`verify` rehashes declared files, rejects unsafe or missing paths, validates roles,
and reruns the nested validators. Inspect the returned verdict: exporting files
alone does not establish completion or release readiness. Stack-provenance checks
validate supplied Valence/Mantle evidence against lifecycle policy; they do not
prove source, verifier, build, Trellis, or Octet correctness.

Import a verified bundle, then republish it without regenerating local replay:

```sh
nix run .#cairn -- evidence import --root . --bundle target/cairn-evidence/ --into target/cairn-imported-evidence/
nix run .#cairn -- evidence republish --root . --imported target/cairn-imported-evidence/ --out target/cairn-republished-evidence/
```

Import rejects failed verification, undeclared files, and unsafe paths. Republish
verifies the import receipt and rehashes its artifacts. Both copy only declared
files, preserve roles and relative paths, and emit linked receipts with artifact
hashes and deterministic issue codes. Display fields use `<bundle>`, `<into>`,
`<imported>`, and `<out>` instead of host paths.

Optional runtime roles are `runtime-chain`, `witness-checkpoint`, and
`runtime-evidence`. A chain establishes presented-sequence integrity; an
independently held checkpoint establishes only its witnessed prefix. Imported
Halo/AARM hashes remain adapter metadata alongside Cairn's BLAKE3 identities.
Capture origin remains explicit. Neither telemetry nor wrapper assertions become
boundary-captured evidence, and these records do not prove agent correctness,
policy enforcement, witness authority, or completeness without an independent
checkpoint.

Build and verify an artifact index:

```sh
nix run .#cairn -- evidence index --root . --bundle target/cairn-republished-evidence/ --out target/cairn-evidence-index.json
nix run .#cairn -- evidence index verify --root . --index target/cairn-evidence-index.json
```

Indexes support exported, imported, and republished bundles. They bind bundle
kind, receipt chain, available policy identity, and artifact roles, paths, and
hashes. Verification recomputes the catalog from the referenced bundle.

Build a registry with stable release labels:

```sh
nix run .#cairn -- evidence registry build --root . \
  --index target/cairn-evidence-index.json \
  --out target/cairn-evidence-registry.json \
  --channel stable --release 2026-05-19 --platform x86_64-linux \
  --compatibility-class current
nix run .#cairn -- evidence registry verify --root . --registry target/cairn-evidence-registry.json
nix run .#cairn -- evidence registry mirror-verify --root . \
  --registry target/cairn-evidence-registry.json --mirror target
```

Registry verification recomputes indexes and rejects missing, duplicate, stale,
tampered, unsafe, or conflicting entries and labels. Mirror verification follows
safe `index_relative` references in an offline directory; it neither copies files
nor performs network I/O.

Select one entry or plan a local fetch:

```sh
nix run .#cairn -- evidence registry select --root . \
  --registry target/cairn-evidence-registry.json \
  --channel stable --release 2026-05-19 --platform x86_64-linux \
  --bundle-kind republished --out target/selected-cairn-evidence-index.json
nix run .#cairn -- evidence registry fetch-plan --root . \
  --registry target/cairn-evidence-registry.json \
  --channel stable --platform x86_64-linux \
  --out target/cairn-evidence-fetch-plan.json
nix run .#cairn -- evidence registry fetch-execute --root . \
  --plan target/cairn-evidence-fetch-plan.json \
  --source target/cairn-republished-evidence/ --out target/cairn-fetch-cache/
```

Selection requires exactly one verified match. Selectors include stable labels,
bundle kind, policy and receipt hashes, and artifact roles/hashes. Fetch plans
contain sorted safe paths, artifact hashes, and receipt-chain identities.
Execution copies from an explicit local source and checks BLAKE3 before and after
copying. It rejects unverified plans and unsafe paths. It provides no network
transport, credential handling, or remote trust validation.

<!--
r[verify cairn.stack_provenance_gates.boundary.visible]
r[verify cairn.runtime_evidence.docs.claims]
r[verify cairn.runtime_evidence.docs.compatibility]
r[cairn.supersede.fetch_execute_policy_docs.docs.flow]
r[cairn.supersede.fetch_execute_policy_docs.docs.non_claims]
r[verify cairn.supersede.evidence_registry_consume.select]
r[verify cairn.supersede.evidence_registry_consume.fetch_plan]
r[verify cairn.supersede.evidence_registry_consume.policy]
r[verify cairn.supersede.evidence_registry_consume.docs]
r[verify cairn.supersede.evidence_registry_consume.verify]
r[verify cairn.supersede.evidence_registry_rail.build]
r[verify cairn.supersede.evidence_registry_rail.verify]
r[verify cairn.supersede.registry_mirror_verification.command]
r[verify cairn.supersede.registry_mirror_verification.receipt]
r[verify cairn.supersede.registry_mirror_verification.failures]
r[verify cairn.supersede.registry_mirror_verification.docs]
r[verify cairn.supersede.evidence_registry_rail.failures]
r[verify cairn.supersede.evidence_registry_rail.gates]
r[verify cairn.supersede.evidence_registry_rail.archive]
r[verify cairn.supersede.evidence_export_bundle.docs]
r[verify cairn.supersede.evidence_bundle_verify_command.docs]
r[verify cairn.supersede.evidence_export_bundle.archive]
-->

## Preserves receipt inspection

Use JSON `receipt_hash` for stored/public receipts. The read-only
`agent-receipt preserves-hash` command supports canonicalization inspection and
drift checks. See [Preserves receipts](preserves-receipts.md).

<!--
r[impl cairn.determinism.preserves_operator_docs.discoverability]
-->

## Manual replay and publication flow

Use this route when a wrapper assembles its own evidence. For the standard
artifact set, prefer `evidence export` above.

```sh
mkdir -p target
nix run .#cairn -- determinism coverage-audit --root . > target/coverage-audit.json
nix run .#cairn -- determinism replay --root . --group agent --format summary --out target/replay.json
nix run .#cairn -- determinism verify-receipt target/replay.json --root . > target/replay-verify.json
```

`coverage-audit` checks the policy's `determinism_surface_inventory` against
required replay cases/groups and reports covered/missing surfaces, inventory and
policy hashes, and stable issues. Missing coverage fails.

Replay verifies Cairn tool surfaces, not the wrapper's work. Validation requires
the current `replay_policy_hash`, selected `agent` group, its expanded cases, and
passing verdict. Missing, stale, failed, or insufficient evidence returns named
`replay_evidence.*` issues. `verify-receipt` recomputes replay identity and the
environment attestation hash, checks policy and coverage, and omits raw environment
values.

Replay copies fixtures to temporary directories, excluding `target`, `.git`,
`.pi`, and root Nix `result*` symlinks. Other symlinks fail. Successful cases remove
their temporary copies.

After creating the agent receipt and any required release evidence, author a
bundle descriptor with `agent_receipt_path`, `replay_receipt_path`,
`replay_verification_path`, optional `release_readiness_path`, and optional
`coverage_audit_path`. Optional `agent_receipt_hash`, `replay_receipt_hash`,
`replay_verification_receipt_hash`, `release_readiness_receipt_hash`, and
`coverage_audit_receipt_hash` pin expected identities.
Verify it before publication:

```sh
nix run .#cairn -- agent-receipt verify-bundle target/bundle.json --root .
```

The verifier combines receipt validation, replay verification, required group
coverage, and environment-attestation linkage. Bundle and manifest reads are
bounded and reject symlinks. Relative verification paths resolve under `--root`;
absolute paths are used as supplied.

Generate the outer manifest from saved artifacts, then verify it:

```sh
nix run .#cairn -- evidence-manifest generate \
  --bundle target/bundle.json \
  --agent-receipt target/agent-receipt.json \
  --replay target/replay.json \
  --replay-verification target/replay-verify.json \
  --coverage-audit target/coverage-audit.json \
  --out target/manifest.json --root .
nix run .#cairn -- evidence-manifest verify target/manifest.json --root .
```

Add saved release and registry artifacts with `--release-readiness`, `--registry`,
`--registry-verification`, `--registry-selection`, and `--registry-fetch-plan` as
needed. Generate inputs and `--out` resolve from the working directory. Artifact
paths are stored relative to the manifest's parent when possible, otherwise
absolute.

Each manifest artifact has `role`, `path`, `hash`, and optional `schema`. Roles
include `agent_evidence_bundle`, `agent_receipt`, `replay_receipt`,
`replay_verification`, `release_readiness`, `coverage_audit`, `evidence_registry`,
`evidence_registry_verification`, `evidence_registry_selection`, and
`evidence_registry_fetch_plan`. Verification checks hashes and role validators.
Optional `signer` and `anchor` objects are hashed public metadata; this manifest
boundary does not validate signatures, private keys, remote anchors, or timestamp
authorities.

<!--
r[verify cairn.supersede.determinism_surface_coverage_audit.docs]
r[verify cairn.supersede.signed_evidence_manifest.docs]
r[verify cairn.supersede.evidence_manifest_generate.docs]
r[verify cairn.supersede.agent_evidence_bundle_verification.docs]
r[verify cairn.supersede.registry_manifest_binding.policy]
r[verify cairn.supersede.agent_receipt_replay_evidence.docs]
r[verify cairn.supersede.agent_receipt_replay_group_coverage.docs]
r[verify cairn.supersede.determinism_replay.groups.docs]
r[verify cairn.supersede.determinism_coverage_release_evidence.docs]
r[verify cairn.supersede.determinism_coverage_release_evidence.archive]
r[verify cairn.supersede.replay_environment_attestation.docs]
r[verify cairn.supersede.replay_receipt_verification.docs]
-->

## Completion gate

The legacy pure helpers `agent_run_receipt_hash`, `agent_run_receipt_issues`, and
`evaluate_agent_run_completion` check envelope fields, hashes, plan linkage,
verification metadata, replay shape, and nondeterminism. They do not make a
producer-authored v1 receipt authoritative.

For completion, use `agent-receipt complete` with a current repository-owned
contract, saved results for every required check, and the exact final-subject
hash. See [the completion flow](authoritative-agent-completion.md#cli-flow).

<!--
r[verify cairn.supersede.agent_run_receipts.completion_gate]
-->

## CLI and MCP validation

Use the read-only CLI validation surface to replay a stored receipt without linking to `cairn-core`:

```sh
nix run .#cairn -- agent-receipt validate fixtures/agent-receipts/positive.json
```

The command emits `valid`, `verdict`, `issues`, receipt identities, and `input_hash`. A valid legacy receipt reports `verdict: "INSPECTED"`, `classification: "legacy_unscoped"`, and `authoritative_completion: false`. Inspect the result: process exit zero also covers failing receipts. Malformed JSON, missing files, and inputs over 64 KiB are command errors. r[verify cairn.supersede.agent_receipt_validation_surface.cli] r[verify cairn.supersede.agent_receipt_validation_surface.docs]

MCP clients can call `cairn_agent_receipt_validate` with either a bounded repository-relative `path` plus optional `root`, or an inline `receipt` object. The tool is listed in the default read-only catalog and returns the same structured validation payload under `structuredContent`. r[verify cairn.supersede.agent_receipt_validation_surface.mcp]

## Replay fixtures

Keep captured inputs, tools, plans, mutations, verification metadata, and entropy
manifests alongside expected receipts. Repeated construction must be byte-stable.
Negative controls cover missing plans or verification, uncaptured entropy, and
out-of-plan mutation.

<!--
r[verify cairn.supersede.agent_run_receipts.replay]
-->

<!--
r[verify cairn.supersede.replay_receipt_verification.docs]
r[verify cairn.release_evidence.cap_std_boundary.docs]
r[verify cairn.supersede.agent_run_receipts.schema]
r[verify cairn.supersede.agent_receipt_replay_evidence.docs]
r[verify cairn.supersede.agent_receipt_replay_group_coverage.docs]
r[verify cairn.supersede.agent_evidence_bundle_verification.docs]
r[verify cairn.supersede.agent_run_receipts.completion_gate]
-->
