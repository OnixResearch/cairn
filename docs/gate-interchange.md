# Gate interchange contract

`cairn-gate-contract` publishes a versioned boundary for consumers that run Cairn gates through their own process shells.

The contract is `no_std + alloc`. It contains no filesystem, process, network, clock, credential, persistence, or provider behavior.

<!-- r[impl cairn.gate_interchange.boundary] -->

## Contract parts

<!-- r[verify cairn.gate_interchange.contract.scenario.pinned] -->

Version one defines:

- `cairn.gate-request.v1`;
- `cairn.gate-result.v1`;
- `cairn.native-gate-observation.v1`;
- `cairn.cli-machine.v1` as the selected transport envelope;
- `cairn.cli-machine-diagnostic.v1` as the selected diagnostic shape;
- `cairn.policy-schema.v1` as the policy cohort;
- `cairn.gate-receipt.v1` as the native receipt cohort.

The Rust source is in `crates/cairn-gate-contract`. The reviewable shape contract is in `contracts/cairn-gate-contract.ncl`.

## Request binding

A request uses tagged, length-prefixed BLAKE3 framing over candidate/root,
pipeline revision, policy, sorted unique evidence, provider profile, effect,
idempotency key, change/stage, Cairn revision, executable identity, and
machine/diagnostic/policy/native-receipt schemas. Changing any field changes the
request identity.

## Result binding

A result binds the request, applicability facts, tool cohort, native change/stage,
verdict/validity, gate-input/policy/receipt identities, bounded findings, and
required non-claims. Admission recomputes both identities and rejects drift in
applicability, target, policy, cohort, or schema.

A pass requires `valid=true` and no findings. A block requires `valid=false` and
at least one finding.

## Shell workflow

A consumer shell uses this sequence:

1. Pin one immutable Cairn revision and contract revision.
2. Verify the executable BLAKE3 identity before execution.
3. Build and admit one gate request.
4. Run `cairn --machine gate <stage> <change> --root <path> --policy <path>` with explicit limits.
5. Check the machine schema, process status, transport outcome, and diagnostic codes.
6. Map one complete native gate receipt into `NativeGateObservation`.
7. Build and admit the bound gate result.
8. Preserve the native receipt and outer result identities.

The consumer must apply deadlines, output limits, cancellation, and process teardown. Cairn's machine envelope does not supervise the host process.

## Unknown outcomes

<!-- r[verify cairn.gate_interchange.reconciliation.scenario.unknown] -->

Timeout, cancellation, missing output, malformed output, ambiguous termination, or a failed executable preflight does not produce a gate result.

The consumer keeps the outcome as timeout, cancellation, provider failure, or unknown. It must not invent a pass or block. A retry needs the consumer's explicit deterministic rerun policy.

## Authority boundary

Cairn owns native gate meaning; the contract binds external requests and results.
Consumers own candidate/evidence truth, repository and policy paths, executable
verification, supervision, persistence, idempotency, retries, reconciliation,
gate composition, and merge/publication/release decisions.

## Non-claims

<!-- r[verify cairn.gate_interchange.boundary.scenario.scope] -->

An admitted result does not prove that candidate facts describe the evaluated filesystem. It does not prove source correctness, test completeness, process reliability, deployment success, or future applicability.

A passing result does not authorize merge, publication, lifecycle mutation, or release execution.

## Fixtures and checks

`fixtures/cairn-gate-contract/producer/fixtures-v1.json` contains one request, one passing result, and one blocked result.

Run focused checks with:

```bash
cargo test -p cairn-gate-contract --all-targets
cargo clippy -p cairn-gate-contract --all-targets -- -D warnings
cargo check -p cairn-gate-contract --lib --target wasm32-unknown-unknown
nickel export --format json fixtures/cairn-gate-contract/positive/request.ncl
```

The Nix checks also regenerate the producer fixture and reject drift. Negative Nickel fixtures reject an unsupported schema, malformed identity, and non-canonical evidence order.
