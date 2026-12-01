# Architecture

Cairn evaluates repository artifacts against explicit policy, then emits a
receipt. The decision code does not read files, run commands, or call a model.
The CLI supplies those inputs and performs authorized writes.

| Component | Owns |
|---|---|
| [`cairn-core`](../crates/cairn-core) | Parsing, validation, plans, gates, and receipt calculations |
| [`cairn-cli`](../crates/cairn-cli) | Arguments, bounded file access, process execution, output, and mutation |
| [`cairn-gate-contract`](../crates/cairn-gate-contract) | Portable gate interchange types and checks |
| [`cairn-radicle-cob`](../crates/cairn-radicle-cob) | Cairn's local signed COB adapter |
| [`cairn-policy`](../cairn-policy) | Nickel policy source and generated JSON used at runtime |

## Policy and receipts

Policy defines stages, required artifacts, profiles, bounds, and evidence rules.
Export it with the pinned tooling and check freshness before accepting a policy
change:

```bash
nix run path:$PWD#cairn -- policy export --check
```

See [Nickel export](standalone-nickel-export.md) for the evaluator boundary.
Ordinary lifecycle gates read the checked JSON projection without evaluating Nickel.
A project can select its own checked policy through
[bootstrap](consumer-bootstrap-preview.md), and `--policy PATH` is an explicit
override.

The CLI reads a bounded snapshot. The core computes input and policy identities,
evaluates the snapshot, and returns issues and a verdict. Mutation commands
recheck blockers before applying a plan. Receipts bind that result to its inputs;
[stable fields](receipt-compatibility.md) are part of the public contract.

BLAKE3 is the default for Cairn-owned identities. Interoperability formats retain
the algorithms their protocols require; see [hash policy](hash-algorithm-policy.md).

## What the evidence establishes

A gate checks the policy rules implemented for its inputs. Traceability checks
syntax and declared linkage. A saved tool receipt describes an observed result.
None of these alone establishes implementation correctness or review quality.
[Authoritative completion](authoritative-agent-completion.md) requires its own
repository-owned contract and admitted results.

Cairn can refuse its own mutations. CI or operator policy must enforce the checks
against edits made outside Cairn. Models, signing keys, remote transport, and
release publication remain outside the pure core.

## References

These are design or implementation references for particular surfaces:

- [EARS](https://doi.org/10.1109/RE.2009.9): requirement phrasing.
- [Subwayrat](https://github.com/brittonr/subwayrat): terminal viewer components.
- [Oxide Steno](https://github.com/oxidecomputer/steno), [RFD API](https://github.com/oxidecomputer/rfd-api), [RFD site](https://github.com/oxidecomputer/rfd-site), [Expectorate](https://github.com/oxidecomputer/expectorate), [bundle-cat](https://github.com/oxidecomputer/bundle-cat), and [support-bundle-viewer](https://github.com/oxidecomputer/support-bundle-viewer): [lifecycle patterns](oxide-lifecycle-patterns.md).
- [dpub](https://github.com/joweeba/dpub) and [tla2](https://github.com/joweeba/tla2): publication-ledger and state-machine receipt models.
- [Radicle COB](https://crates.io/crates/radicle-cob): signed Git-backed object format; see the [vendored storage boundary](radicle-cob-git-store-adoption.md).
- [OpenSpec stores](https://github.com/Fission-AI/OpenSpec/blob/main/docs/stores-beta/user-guide.md): standalone planning-store, context, and workset interaction model.
- [Ambient](https://github.com/OnixResearch/ambient) and [Unison](https://github.com/unisonweb/unison): content identity, naming, snapshots, and dependency models.

A reference does not transfer another project's correctness or authority claims
into Cairn. [Trellis readiness](trellis-proof-readiness.md) records the separate
proof-fixture boundary.
