# Assurance targets and convergence

`cairn convergence inspect` reports which requirements lack current evidence at
their declared assurance level for one committed revision. Nickel authors the
targets, Mantle realizes the evidence job, Octet judges the evidence, and Cairn
checks the saved records' bindings. Inspection is read-only and advisory.

## Declare targets

Author a Nickel targets file with
[`contracts/assurance-targets.ncl`](../contracts/assurance-targets.ncl) and check
in its JSON export, `cairn.assurance-targets.v1`. Each contract covers one spec
file; each target binds all six fields of a requirement-registry row.

| Field | Meaning |
| --- | --- |
| `assurance` | `reviewed`, `bounded_check`, or `checked_proof`; never `unassessed`. |
| `claim` | Statement to check; becomes the Octet clause statement. |
| `informal_remainder` | What the claim leaves uncovered. |
| `evidence_job` | Owner-authored job path and ID; required unless `reviewed`. |
| `checked_scope`, `evidence_ids`, `evidence_classes`, `provider`, `negative_controls` | Admissible evidence for the claim. |

Targets contain no source, tool, artifact, or policy hashes. A producer writes
those identities in a separate `cairn.assurance-target-sources.v1` record from
the realized output.

Derive requirement and specification bindings from a checked-in registry:

```nickel
let Cairn = import "path/to/cairn/contracts/assurance-targets.ncl" in
let registry = import "./requirement-registry.json" in
{
  contract_id = "octet.requirements.example",
  specification =
    Cairn.specification_from_registry registry
      "octet.aeneas_lean_proof_rail.theorem_adequacy",
  targets = [
    {
      requirement =
        Cairn.requirement_from_registry registry
          "octet.aeneas_lean_proof_rail.theorem_adequacy",
      assurance = "checked_proof",
      # ...claim, informal_remainder, evidence_job and the evidence fields
    },
  ],
  assumptions = [],
  exclusions = [],
  non_claims = [],
} | Cairn.TargetsFile
```

This is a binding example, not a complete targets file. The helpers require
`cairn.content-bound-requirement-registry.v1` and exactly one matching ID.
`requirement_from_registry` returns its six fields;
`specification_from_registry` returns `{path, blake3}`. Rust rechecks both
against the registry, including manually copied rows.

The generated sources also list each reviewed specification's path and plain
BLAKE3 of its exact bytes. Compute this digest with a tool such as `b3sum`; do
not copy the registry's domain-separated `specification_blake3`. Projection
requires exactly one matching entry and copies it to
`reviewed_specification` for Octet to verify.

Nickel's `project` and `cairn_core::assurance_targets` map targets to
`octet-requirement-contract/v1`: `checked_proof` becomes `formal_proof`,
`bounded_check` becomes `empirical_check`, and `reviewed` produces no clause.
Convergence recomputes this projection and compares it with the supplied
contract. Policy bounds and schemas live in
[`cairn-policy/assurance-targets.ncl`](../cairn-policy/assurance-targets.ncl).

Producer admission selects `schemas.producer_jobs` by `job.json`'s
case-insensitive `owner`. The current mapping is `octet` →
`octet-mantle-producer-job/v1` and `trellis` →
`trellis-mantle-producer-job/v1`.

| Invalid job | Diagnostic | Evaluator state |
| --- | --- | --- |
| Missing owner | `convergence.missing_producer_owner` | `incomplete` |
| Unadmitted owner | `convergence.unknown_producer_owner` | `unsupported` |
| Schema differs from owner's entry | `convergence.producer_schema_mismatch` | `stale` |

The job ID must also match the target's `evidence_job.job_id`.

## Inspect convergence

```bash
cairn convergence inspect --case case.json --root CONSUMER_CHECKOUT
```

Use a checkout at the registry revision. Optional `--policy FILE` selects an
assurance-targets policy. A `cairn.convergence-case.v1` file names:

- the registry, exported targets, generated sources, trusted signer names,
  and trusted builder fingerprints;
- per contract: the Octet contract, decision, evidence bundle, bridge handoff,
  consumed producer output, Mantle realization receipt, and output store-info;
- `original_realization_receipt` when a version 2 `reused` root links to an
  earlier receipt.

Relative paths resolve from the case file's directory. Octet's `--source-root`
and Cairn's `--root` must point at the consumer checkout used to recompute the
reviewed specification's plain digest.

Proof decks are read inside `producer_output`. An absolute deck path must
start with that resolved directory plus `/`. Retained fixtures may supply
`producer_output_locator`, the original absolute output path; its final
component must match the retained output directory. Cairn reads the remainder
inside the retained directory. Parent traversal, symlinks, and other absolute
locators are rejected with `convergence.proof_deck_outside_output`.

Malformed, missing, oversized, or unadmitted inputs and invalid options exit 1.
An admitted case prints `cairn.convergence.v1` and exits 0 even when rows are
stale, failed, or incomplete: consumers must inspect the receipt. Inspection
starts no process, uses no network, and writes no files.

| Input | Maximum bytes |
| --- | ---: |
| Ordinary document | 1,048,576 |
| Handoff `tool-closure.derivation-json.json` | 268,435,456 |
| Mantle realization receipt | 16,777,216 |

The latter limits match Mantle's producer bounds. Equality is admitted; one
byte over emits `convergence.unreadable_input`.

## MCP

```bash
cairn mcp --call cairn_convergence_inspect \
  '{"case":"case.json","root":".","policy":"policy.json"}'
```

`case` is required; `root` and `policy` have CLI meanings. The tool uses the
same read path and returns the same receipt, including `receipt_blake3`, in
`structuredContent`. Invalid arguments are rejected before reads; an
unadmitted schema returns `status: "rejected"`. Discovery profiles `full`,
`inspect`, `author`, and `verify` include it.

## States

Every registry row appears in registry order:

| State | Condition |
| --- | --- |
| `untargeted` | No target. |
| `not_projected` | A `reviewed` target with a valid row binding. |
| `current` | All bindings hold and Octet passes the clause. |
| `unrealized` | No complete Mantle realization with an admitted signer is supplied. |
| `stale` | A binding differs. |
| `failed` | Octet fails the clause. |
| `unsupported` | Octet reports unsupported, or a value is outside the admitted vocabulary. |
| `incomplete` | Missing input or an incomplete Octet result. |

When multiple conditions apply, precedence is `incomplete`, `unsupported`,
`unrealized`, `stale`, then `failed`.

A `current` target requires these bindings:

1. Registry verification against `--root`, revision kind `git`, and revision
   equality with the bridge's `packaging.source_revision` and `source-revision`.
2. Exact target row, contract specification, recomputed projection, and plain
   digest of the accepted specification named by `reviewed_specification`.
3. The decision's `contract_blake3`, `evidence_blake3`, and
   `reviewed_specification`; evidence naming the same contract.
4. Matching job ID and BLAKE3 identities for the handoff's job, tool graph, and
   receipt bytes (`producer_job_identity`, `tool_graph_identity`,
   `receipt_identity`).
5. An admitted `proof_acceptance` relay: `not-evaluated-by-mantle` or
   `externally-reported-by-octet`. Acceptance-shaped alternatives such as
   `accepted-by-mantle` are unsupported.
6. Producer receipt/profile bytes matching the handoff copies, and an accepted
   Octet proof card naming that receipt's BLAKE3.
7. A complete realization receipt and matching output/NAR hash, with a
   store-info signature entry bearing a trusted key name.
8. A passing Octet aggregate and a `passed` target clause.

Only the Octet decision supplies acceptance. Mantle success, cache hits,
`proof_acceptance`, and `externally_reported_outcome` do not.

### Realization and reuse

Version 1 binds the unit whose `node_id` is `nix:` plus the handoff root
derivation's filename and whose output is the directory the bridge consumed.
Version 2 binds the matching `roots` entry, admits `built` or `reused`, and
requires signer role `builder` plus a fingerprint in `trusted_builder_keys`.

For a reused root, `original_realization_receipt` must be version 2, record
the linked `receipt_blake3`, and contain a `built` root for the same derivation,
output, path, NAR hash, and signer fingerprint. Failure emits
`convergence.reuse_link_invalid`. Untrusted fingerprints block both built and
reused roots.

For current rows, `bound.root_derivation` is the frozen handoff root,
`bound.node_id` is its foreign identity, and `bound.target_derivation` is
Mantle's translated derivation. `bound.realization_route` copies
`cache_policy.realization_route` or is null.

| Receipt/route | `bound.root_disposition` |
| --- | --- |
| Version 2 | Recorded `built` or `reused` |
| Version 1, `cache-only-preserve-v1` | `preserved` |
| Version 1, `cache-inputs-build-roots-v1` | `built` |
| Other version 1 route | null |

`bound.original_receipt_blake3` is the linked original digest for reused roots
and null otherwise. A preserved output was not built or executed by Mantle.

## Completeness

- `targets_current`: at least one target, every target `current` or
  `not_projected`, and no `unbound_target_issues`.
- `coverage_complete`: no `untargeted` registry row.
- `complete`: both conditions above hold.

`unbound_target_issues` retains unconsumed binding problems, sorted by code
and field path, including targets absent from the registry. Declaring only a
few passing targets cannot make the whole repository complete.

Identical inputs produce byte-identical receipts. `receipt_blake3` hashes the
canonical receipt with that field removed.

## Retained pilot corpus

[`fixtures/convergence/pilot/`](../fixtures/convergence/pilot/) retains the real
Octet case at `d5b34c2d…`; `SOURCE.md` records its exact bytes. One checked-proof
target is current while the remaining rows are untargeted:
`targets_current=true`, `coverage_complete=false`, `complete=false`.

Its `cache-only-preserve-v1` receipt records Mantle preserving an output that
Nix built and whose proof Nix executed. It is not evidence of fresh Mantle
proof execution.

`pilot-negatives/` stores declarative binding mutations and expected exits,
states, and issue codes. Tests materialize temporary copies without modifying
the retained corpus. `pilot-v2/` covers built/reused roots, missing or altered
original receipts, differing NAR hashes/dispositions/signers, untrusted
builders, and a failing Octet decision after reuse.

## Claim boundary

A current target means supplied records bind to declared targets at one
revision. Cairn neither reruns their producers nor authenticates the records:
it compares recorded builder fingerprints, trusted key names, and reuse links.
It does not verify signature bytes or recompute an original receipt's recorded
`receipt_blake3`.

The result does not establish code correctness, evidence truth, verifier or
exporter soundness, full requirement meaning, fresh verification of reused
outputs, or release eligibility. `informal_remainder` records meaning outside
the claim. Gate verdicts, readiness states, verification roles, and
`implementation-ready` output keep their existing meanings.
