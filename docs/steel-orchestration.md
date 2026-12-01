# Steel orchestration

Steel is an optional orchestration interface, disabled by the default policy.
Rust and Nickel retain lifecycle validation and mutation authority. The current
Steel shell reports `effects_executed: false` even when a profile is enabled.

r[impl cairn.lifecycle_orchestration.steel_lifecycle_orchestration.operator_docs]

## Inspect the default

From the Cairn checkout:

```bash
nix run path:$PWD#cairn -- steel-orchestration receipt --root .
nix run path:$PWD#cairn -- steel-orchestration default-gate --root .
```

For a Cargo development build:

```bash
nix develop -c cargo run -p cairn-cli --bin cairn -- steel-orchestration receipt --root .
```

Under the checked-in policy, `receipt` passes with these fields:

```json
{
  "outcome": "disabled",
  "mode": "disabled",
  "profile_id": "disabled.lifecycle.default",
  "steel_enabled": false,
  "steel_runtime_available": false,
  "effects_executed": false,
  "fallback_reason": "policy_disabled",
  "valid": true,
  "verdict": "PASS"
}
```

`default-gate` fails with `steel_policy_disabled` and
`profile_not_default_candidate`, `default_candidate: false`, and
`verdict: "FAIL"`. Adding evidence hashes cannot bypass a disabled profile.

r[verify cairn.lifecycle_orchestration.steel_lifecycle_orchestration.operator_docs]

## Select a default-capable profile

Policy must select mode `selected_default` or `broad_default`, include fallback
modes, and require the promotion evidence. Supply real receipt hashes for each
role; the syntax is:

```text
cairn steel-orchestration default-gate --root . \
  --policy selected-default-policy.json --profile selected.lifecycle.closeout \
  --equivalence-receipt-hash EQUIVALENCE_HASH \
  --fallback-receipt-hash FALLBACK_HASH \
  --ci-reproducibility-receipt-hash CI_HASH \
  --diagnostics-receipt-hash DIAGNOSTICS_HASH
```

Hashes must be lowercase 64-character hexadecimal values. A valid profile with
complete evidence hashes can pass; absent evidence produces
`missing_promotion_evidence`. Well-formed placeholder hashes are not reviewed
production evidence.

## Receipt fields

| Field | Meaning |
| --- | --- |
| `schema_version` | Receipt family and version |
| `profile_id`, `mode` | Selected policy profile |
| `steel_enabled` | Policy enables the interface |
| `steel_runtime_available` | A reviewed script/envelope is available |
| `effects_executed` | Currently always `false` in the Steel shell |
| `issues` | Denial, fallback, malformed policy, or missing evidence |
| `receipt_hash` | Canonical BLAKE3 with this field excluded |

Receipts redact credentials, host secrets, private provider payloads, and raw
environment values. They retain identities, hashes, and safe summaries.

Steel does not replace `validate`, `gate`, `sync`, `archive`, traceability,
policy export, or release readiness. A passing orchestration receipt grants no
ambient filesystem, process, network, mutation, or evidence-writing authority.
