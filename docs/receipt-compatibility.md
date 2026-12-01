# Receipt compatibility

Stable public gate fields include `change`, `stage`, `verdict`, `valid`, issues, and receipt hashes.
CLI gates also report `policy_selection` with the exact source, locator, and BLAKE3 identity. This field does not certify installation.

Stable public lifecycle
receipt fields include the command result, actions, policy identity, and receipt identity. The sync receipts also include `delta_specs`.

Stable public migration receipt
fields include `plan_hash`, source facts, and destination facts. The contract keeps `source_hash` and `destination_hash` fields.

Stable public determinism replay fields include case results, selected cases, selected groups, and receipt identities. Mismatch entries expose stable `case`, `comparison`, `field_path`, `class` fields.

Replay groups are policy-owned named suites. Receipts include `available_groups`, `selected_groups`, `entropy_inventory`, `entropy_assumptions`, `entropy_policy_hash`, and `environment_attestation`.

The attestation includes `attestation_hash`. It does not expose raw environment values, usernames, or host paths.

Stable public replay verification fields come from `cairn determinism verify-receipt <receipt.json> --root .`.

Stable public agent evidence bundle verification fields come from `cairn agent-receipt verify-bundle <bundle.json> --root .`.

Rejected
entropy failures disclose source names and handling but never environment values.

Stable public agent receipt validation fields include `current_replay_policy_hash`, `required_replay_group`, `required_replay_cases`, `replay_evidence`, and `replay_selected_groups`.

Run the agent suite with `cairn determinism replay --group agent`.


See [machine outcomes](cli-machine-contract.md) for the CLI envelope and
[agent receipts](agent-run-receipts.md) for inspection versus completion.

<!--
r[verify cairn.runtime_evidence.docs.claims]
r[verify cairn.runtime_evidence.docs.compatibility]
r[verify cairn.release_evidence.lifecycle_receipt_core.docs]
r[verify cairn.preserves_evidence_ingest.docs]
r[verify cairn.preserves_evidence_ingest.docs.non_claims]
r[verify cairn.stack_provenance_gates.evidence_chain_readiness.validation]
r[verify cairn.ast_grep_gate.shell_boundary]
-->
