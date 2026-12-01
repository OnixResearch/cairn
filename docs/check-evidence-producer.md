# Check evidence producer

## Available boundary

Cairn can plan bounded local checks, execute admitted Linux profiles, publish
results, and verify saved evidence. Passing Cargo results can feed the
[completion validator](authoritative-agent-completion.md). Local Nix results and
saved producer imports remain completion-ineligible. The active producer change
is incomplete; the distinctions below describe the implemented boundary.

## Plan and execute a local check

Author and export profiles from `contracts/check-evidence-producer.ncl`. Supply a
repository-owned completion contract and applicability input. In `projection.json`,
list a sorted, unique array of repository-relative source files, including the
required build inputs and excluding evidence/build outputs.

Observe the source, then plan the check:

```console
cairn check-evidence source --root REPOSITORY --projection projection.json
cairn check-evidence plan --root REPOSITORY \
  --contract contract.json --profiles profiles.json \
  --applicability applicability.json
```

The source receipt provides `subject_hash` and `source_projection_hash` for
applicability. A projection is an explicit selection, not proof of a complete
source closure. The plan preserves the completion contract's selected checks,
command identities, and prerequisite order; it does not inspect executables or
grant execution authority.

Create a separate empty output directory and a repository-local `cancel` file
containing exactly the single byte `0`. Execute the reviewed plan with a fresh
attempt identity:

```console
cairn check-evidence run --execute --root REPOSITORY \
  --contract contract.json --profiles profiles.json \
  --applicability applicability.json --projection projection.json \
  --plan-hash REVIEWED_HASH --attempt ATTEMPT_BLAKE3 \
  --cancel-file cancel --out OUTPUT_DIRECTORY
```

Any other cancellation content, missing file, or unreadable control requests
cancellation. The watcher polls every 10 ms; Bounded Exec owns process-group
termination and teardown. Failed or uncertain attempts are never retried
automatically.

| Input | Limit |
|---|---|
| Source projection | 4,096 files; 16 MiB per file; 64 MiB total |
| Contract, profiles, applicability | 1 MiB each |
| Producer policy | 4 MiB |

Reads use held no-follow descriptors on Linux x86_64/aarch64 and reject symlinks,
non-regular files, oversized inputs, unsupported ABIs, and missing procfs support.
Cancellation and publication readback use the same reader. Absolute policy paths
start at `/`; relative policy paths resolve from the working directory. Policy
errors omit input paths, contents, and parser details.

## Profile and observation contracts

Profiles accept only the fixed `cargo_test` and `nix_check` grammars, without
shell text or arbitrary trailing arguments.

| Profile | What it runs | Completion boundary |
|---|---|---|
| `cargo_test` | Locked offline workspace tests, all targets, explicit target/features, no default features | Requires complete passing libtest summaries and nonempty executed-test coverage. |
| `nix_check` | Offline build of a fixture-owned expression for an explicit root | Records process status; no native build-payload decoder is admitted, so even exit zero produces no passing completion row. |

A profile binds a Nix-store executable and byte identity, declared cohort,
explicit environment, working root, and bounds. The runner clears the environment,
checks executable bytes before and after each child, and uses a held repository
descriptor for the working directory. Profiles must contain no secrets. Cohort
labels do not independently attest a full tool closure.

Source is measured before execution, between attempts, and before publication.
Nonempty dependency identity sets remain blocked pending a dependency-observation
contract. Measurements do not prevent hostile same-authority changes between reads.

Cargo admission pairs `running N tests` with complete passing summaries. Ignored,
measured, and filtered tests do not count. Empty, malformed, unmatched, failing,
or truncated summaries fail; the final line needs a newline and elapsed time.
A custom harness can imitate this grammar, so admission does not prove oracle truth.

`AttemptObservation` is a non-deserializable application-port type. Receipts keep
bounded hashes, counts, statuses, and non-claims instead of raw output. Timeout,
cancellation, overflow, payload failure, source drift, and uncertain cleanup remain
non-passing. Process success does not prove sandboxing or source correctness.

## Publication and recovery

Durable File Publication provides exclusive staging, no-replace rename, payload
sync, and parent sync. `attempt.json` is published before execution to prevent
concurrent reuse and implicit retry. Native facts, observations, and `results.json`
precede the final manifest, which binds their measured hashes and attempt journal.
A publication error withholds the manifest and preserves existing destination
bytes. When possible, failed attempts retain `incomplete.json` and observed facts.

Inspect partial output before recovery. A new attempt needs a separately
authorized output directory; Cairn neither removes partial files nor finishes an
interrupted manifest automatically. Verification reports
`inspect_and_use_new_output_root` for incomplete or altered output.

```console
cairn check-evidence verify --root REPOSITORY --out OUTPUT_DIRECTORY \
  --contract contract.json --profiles profiles.json \
  --applicability applicability.json --projection projection.json \
  --plan-hash REVIEWED_HASH --attempt ATTEMPT_BLAKE3
```

Verification rechecks source, policy, artifacts, journal linkage, normalized
observations, native payload facts, and the original completion contract. Limits
are 67 artifacts, 4 MiB each, 64 MiB total. Inspect `valid`: a non-passing receipt
can accompany exit zero.

An admitted manifest establishes presented linkage and payload shape, not honest
execution. Standalone rows do not establish bundle publication, and successful
parent synchronization is not a power-loss guarantee.

## Original consumer replay

Pass current Cargo result rows to the existing completion validator:

```console
cairn agent-receipt complete --contract CONTRACT \
  --results OUTPUT_DIRECTORY/results.json --subject-hash SUBJECT
```

Developer-loop receipts use a separate schema. Its `cairn-local` profile needs
fmt, lifecycle, and traceability facts that Cargo/Nix profiles do not supply.
Produce those through the admitted loop:

```console
cairn check-evidence developer-loop --execute --root REPOSITORY \
  --profile cairn-local --subject-hash SUBJECT --out OUTPUT_DIRECTORY
```

This runs `cargo fmt --all -- --check`, `cairn validate --root .`, and
`cairn traceability coverage --root .` through Bounded Exec. It publishes a
no-replace `developer-loop-receipt.json` with output hashes, completion facts, and
a duration observation. `cairn developer-loop verify` remains the consumer.

## Native saved admission

These read-only adapters validate saved producer artifacts. None grants execution
authority or produces completion rows; each reports `completion_eligible: false`.

```console
cairn check-evidence import mantle --root SAVED_DIRECTORY \
  --request request.json --builder builder.json --observation observation.json
cairn check-evidence import octet --root SAVED_DIRECTORY --observation observation.json
cairn check-evidence import lattice --root SAVED_DIRECTORY \
  --profile profile.json --request request.json \
  --accepted accepted.json --observation observation.json
cairn check-evidence import kiln --root SAVED_DIRECTORY \
  --plan plan.json --observation observation.json
cairn check-evidence import valence --root SAVED_DIRECTORY --observation sidecar.json
```

| Adapter | Admitted contract and remaining limit |
|---|---|
| Mantle | Calls native `validate_observation` on `mantle-build-contract` types; lacks executed-test coverage and Cairn command/applicability binding. |
| Octet | Translates closed `octet-acceptance-receipt/v1` JSON, integer sizes, at most 64 rows per array; the contract does not bind full-catalog deny-all scope. |
| Lattice | Checks profile, request, accepted record, graph, controls, states, receipts, and framed identities; at most 64 nodes, edges, and log references. Skipped nodes do not establish test execution. |
| Kiln | Calls pinned `kiln-core::workflow::admit_workflow_observation` after nominal admission. Native status and CI outcome remain separate; its DTO has no non-claim field. |
| Valence | Admits the intersection of its Nickel sidecar contract and Rust validator, preserving artifact/source identities and reviewed non-claims. No binary bytes or test execution are measured. |

Unknown adapters and unreviewed extra non-claims fail admission. Native identity
checks do not authenticate producers or establish current Cairn applicability.
The Octet translation uses no Octet implementation or Cargo dependency; it pins
contract revision `890f424cd7b1b2015f39c0eb5747f1bd1e576028` and retains its
AGPL-3.0-or-later notice. See [fixture provenance](../fixtures/check-evidence/README.md)
for immutable revisions, original fixtures, and replay commands.

## Published dependency cohort and notices

| Dependency | Immutable revision | Imported scope | Public license |
|---|---|---|---|
| Bounded Exec | `29dac88ecded94457572db3fdfaaaab95fa91525` | `bounded-exec` and its core | AGPL-3.0-or-later |
| Durable File Publication | `6d5510ddb33860bf47a49b63085105c7ff88f4d5` | Published crate and Linux adapter | MIT OR Apache-2.0 |
| Mantle | `0bbab77e23ab95caa4e4184b9945cfaa5c8040e2` | `mantle-build-contract` only | AGPL-3.0-or-later |
| Kiln | `5d99f4e9bb954743443e340baece31256b4c53f1` | `kiln-core` workflow admission and nominal values | MIT OR Apache-2.0 |

Cargo and Nix acquire complete pinned sources through their published Git transports.
No producer implementation is copied. Upstream source distributions retain their license and contributor notices.
The owner-authorized reuse grant applies only to exclusively OnixResearch-owned material. It does not change public licenses or third-party rights.
`nix/check-producer-source-pins.nix` checks matching Cargo/Nix revisions and rejects a substituted revision.
The existing Octet/Slotcar compiler and check pin remains unchanged.

The Lattice native fixture helper has a separate locked Cargo graph. Its producer requires BLAKE3 1.8.3 or later; Mantle requires exactly 1.8.2.
The product JSON translator preserves the pinned Lattice framing without joining those dependency graphs.
Kiln's published source is `https://github.com/OnixResearch/kiln`.

The Nix consumer packaging adapter limits Mantle package discovery to `crates/mantle-build-contract`.
It retains the complete pinned checkout for workspace inheritance and uses Cargo's original package admission and Crane's inheritance resolver.
It compares the packaged source directory and license against the immutable input. No producer source or lint command changes.
The source-pin check also rejects changed revisions and substituted workspace inheritance metadata.
See the active change’s implementation reports for recorded verdicts and remaining work.
