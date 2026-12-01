# Content-bound trace index

Export requirement-to-source marker links as a deterministic JSON index, then
check whether they still match the repository. The index uses the content-bound
requirement registry and records declared linkage, not requirement satisfaction.

## Export an index

First, export a current requirement registry:

```bash
cairn requirement-registry export \
  --root . \
  --repository-id onixresearch/cairn \
  --revision-kind git \
  --revision "$(git rev-parse HEAD)" \
  --out target/requirement-registry.json
```

The revision is declared metadata; it does not attest the working tree. Then
export the trace index:

```bash
cairn traceability export \
  --root . \
  --registry target/requirement-registry.json \
  --out target/trace-index.json
```

The command first verifies the registry against the current accepted specifications and policy bytes.
The command then scans the evidence roots from the selected traceability profile.
The output path must not exist.

The index binds the selected profile, policy, registry, sorted requirements,
source paths and file hashes, marker roles and hashes, half-open byte spans,
domain-separated links, and non-claims. Line numbers are display hints. Link
identity uses source path, file BLAKE3, and byte span, so moved or copied markers
change the link set.

## Verify current content

Use the same registry and selected profile when you verify the index:

```bash
cairn traceability verify \
  --root . \
  --registry target/requirement-registry.json \
  --index target/trace-index.json
```

Verification rebuilds the index from current bounded inputs.
It rejects policy drift, requirement-registry drift, changed files, moved selected markers, copied selected markers, and changed selected links.
It also rejects unsafe paths, duplicate source paths, invalid hashes, and noncanonical order.

The index includes only markers that resolve to rows in its supplied content-bound registry.
It ignores other valid markers during selected-index construction.
Run `cairn traceability coverage --root .` to reject dangling references across the complete accepted marker corpus.

## Query one requirement

Query a saved index with an exact requirement ID:

```bash
cairn traceability show cairn.trace_index.query \
  --index target/trace-index.json
```

The result contains one content-bound requirement row and its sorted declared links.
An unknown requirement ID produces a deterministic issue and a failing exit status.

`show` validates the saved artifact, but it does not compare the artifact with a repository.
Run `traceability verify` when current-root freshness is required.

## Assurance and anchors

Nickel selects `assurance_level = "declared"` and
`anchor_kind = "exact_marker_bytes"`. This records marker linkage, not AST-resolved
symbols, executed tests, or proof results.

## Use the normal evidence bundle

Export and verify Cairn's portable evidence bundle:

```bash
cairn evidence export --root . --out target/cairn-evidence/
cairn evidence verify --root . --bundle target/cairn-evidence/
```

Each export includes:

- `requirement-registry.json`.
- `trace-index.json`.
- `trace-index-verification.json`.

The evidence manifest records typed roles for all three artifacts. It binds the index to the exact registry BLAKE3. It also binds the verification receipt to the exact index BLAKE3.

Evidence verification checks artifact hashes and closed schemas. It also reruns trace-index verification against the supplied current root. Source changes after export make verification fail.

Generic evidence workflows preserve all three artifacts. These workflows include import, republish, indexing, registry selection, mirror verification, and local fetch.

The registry uses deterministic local evidence-scope labels. These labels do not claim remote repository identity or revision authenticity.

## Inspect Cairn's maintained live proof

Build the repository-scale check:

```bash
nix build .#checks.x86_64-linux.trace-index-live-proof --print-out-paths
```

The output contains:

- `requirement-registry.json` and its export receipt.
- `trace-index.json` and its export receipt.
- the current-root verification receipt.
- the exact-query receipt for `cairn.trace_index.query`.
- a failing stale-source verification receipt.

The Nix output binds one source snapshot and uses the packaged Cairn binary.
The stale receipt is retained as expected negative evidence.

## Claim boundary

A verified current index establishes canonical identity, freshness, and declared
marker linkage. It does not establish requirement satisfaction, implementation or
behavioral correctness, test adequacy, proof soundness, lifecycle readiness, or
release eligibility.

## Design references

The current implementation is in
[content_bound_trace_index.rs](../crates/cairn-core/src/verified/content_bound_trace_index.rs),
with registry admission in
[content_bound_requirement_registry.rs](../crates/cairn-core/src/verified/content_bound_requirement_registry.rs).
Cairn-owned content identities use BLAKE3; source occurrences bind exact bytes
and positions.

<!-- r[impl cairn.trace_index.docs] -->
