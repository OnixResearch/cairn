# Electrical circuit primitive receipts

Validate a saved circuit representation:

```bash
cairn evidence circuit-primitive validate fixtures/electrical-circuit-primitives/positive-rc-filter.json
```

The Rust core checks JSON and returns validity, verdict, issues, computed graph
hash, and receipt hash. It does not simulate a circuit.

## Checked fields

| Area | Required representation |
| --- | --- |
| Topology | Nodes, nets, terminals, measurement points, and an explicit `reference_node` naming a declared node |
| Components | Closed vocabulary of passive components, declared sources, switches, and model primitives; required terminal bindings |
| Models | Provenance and caveats for behavioral, vendor, and semiconductor models |
| Values | Normalized numeric value, SI dimension, display unit, and normalization version |
| Identity | Graph/source hashes, normalization metadata, tool identity, and caveats |
| Non-claims | Explicit limits covering simulation, analog equivalence, safety, compliance, layout, and manufacturability |

Portable graph hashes exclude display-only host paths and hash fields while
retaining primitive content. Missing bindings or required non-claims fail
validation. The generated policy advertises the schema, validation command,
graph-hash field/material, and required non-claims.

Fixtures in `fixtures/electrical-circuit-primitives/` include
`positive-rc-filter.json`, `missing-terminal.json`, and `safety-overclaim.json`.
A passing receipt validates the declared representation; it does not establish
physical equivalence, electrical safety, regulatory compliance, layout
correctness, or manufacturability.

<!--
r[impl electrical_circuit_primitives.topology]
r[impl electrical_circuit_primitives.topology.reference_node]
r[impl electrical_circuit_primitives.topology.connection_arity]
r[impl electrical_circuit_primitives.components]
r[impl electrical_circuit_primitives.components.passive_primitives]
r[impl electrical_circuit_primitives.components.model_caveats]
r[impl electrical_circuit_primitives.units]
r[impl electrical_circuit_primitives.units.dimensioned_values]
r[impl electrical_circuit_primitives.receipts]
r[impl electrical_circuit_primitives.receipts.portable_hashes]
r[impl electrical_circuit_primitives.non_claims]
r[impl electrical_circuit_primitives.non_claims.no_safety_claim]
r[impl electrical_circuit_primitive_receipts.validator]
r[impl electrical_circuit_primitive_receipts.validator.core]
r[impl electrical_circuit_primitive_receipts.validator_cli]
r[impl electrical_circuit_primitive_receipts.validator.cli]
r[impl electrical_circuit_primitive_receipts.fixtures]
r[impl electrical_circuit_primitive_receipts.fixtures.positive]
r[impl electrical_circuit_primitive_receipts.fixtures.negative]
r[impl electrical_circuit_primitive_receipts.policy]
r[impl electrical_circuit_primitive_receipts.policy.family]
-->
