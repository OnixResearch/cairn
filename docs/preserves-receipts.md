# Preserves receipt workflow

Use Preserves to inspect canonical receipt bytes and detect dependency or conversion drift. Stored and public receipts keep their JSON contracts.

## Boundary

Use JSON `receipt_hash` for agent receipts, bundles, manifests, replay, and release
evidence. `agent-receipt validate` keeps that contract. Preserves inspection
computes BLAKE3 over packed canonical Preserves bytes; checked-in corpus hashes
make changes reviewable.

## Inspect an agent receipt Preserves hash

Run:

```sh
nix run .#cairn -- agent-receipt preserves-hash fixtures/agent-receipts/positive.json
```

The command is read-only. It emits a deterministic inspection receipt containing:

- `command = "agent-receipt preserves-hash"`
- `path`
- `input_hash`
- `bounded_read_limit`
- `valid` / `verdict` / `issues`
- `agent_receipt_preserves_hash`
- the inspection receipt's own JSON `receipt_hash`

Keep `agent_receipt_preserves_hash` separate from stored agent-run receipt hashes.
Read the current value from the command; the source test owns its golden value.

## Check the canonicalization corpus

Run the corpus update rail in dry-run mode:

```sh
nix run .#cairn -- preserves-corpus update --path fixtures/preserves-canonicalization/corpus.json
```

Corpus reads are bounded to 16 MiB and must not be symlinks.

Dry-run is the default. A clean corpus exits 0 with `valid: true`, `stale_count: 0`, and `mutated: false`. If Preserves, serde conversion, or fixture content changes make any `expected_hash` stale, the dry-run exits nonzero and reports the stale cases without writing the file.

For intentional drift, review the dependency/content change first, then run the explicit mutation rail:

```sh
nix run .#cairn -- preserves-corpus update --path fixtures/preserves-canonicalization/corpus.json --execute
```

`--execute` rewrites only stale `expected_hash` strings in case order, preserving case ids, descriptions, values, ordering, and formatting where practical. Commit the corpus diff together with the reviewed change that caused the drift.

## Compare receipt field drift

Run:

```sh
nix run .#cairn -- receipt-preserves-diff --baseline old.json --candidate new.json
```

Receipt comparison inputs are bounded to 16 MiB and must not be symlinks. Add `--policy FILE` to select an explicit reviewed policy. The command is read-only: it reports field drift, source IDs from the policy-owned receipt source map, and the policy identity used for the comparison. Any drift exits nonzero without mutating either input.

## CI guard expectations

Nix checks make accidental Preserves drift fail closed:

```sh
nix build path:$PWD#checks.x86_64-linux.preserves-corpus-fresh --no-link -L
nix build path:$PWD#checks.x86_64-linux.preserves-corpus-stale-detects-drift --no-link -L
```

- `preserves-corpus-fresh` runs the dry-run update command against the checked-in corpus and expects no stale hashes.
- `preserves-corpus-stale-detects-drift` deliberately corrupts one expected hash and proves the dry-run command fails without mutation.

During a Preserves dependency bump, CI should either remain green with a clean no-op corpus check, or the reviewed change should include an intentional `--execute` corpus hash update plus the associated focused tests. Use the dedicated dependency-bump runbook in [`preserves-dependency-bumps.md`](preserves-dependency-bumps.md) for the exact checklist.

## Non-claims

- Preserves is not a replacement for JSON public/stored receipt schemas.
- CI never runs `--execute` automatically.
- Preserves inspection receipts do not grant additional trust beyond the checked input receipt and the current Cairn policy/evidence chain.
- Receipt field drift reports structural differences and source IDs only; it does not prove semantic equivalence, source correctness, or release eligibility.
- Secret-bearing values should never be placed in fixtures or inspection receipts; use bounded metadata and hashes instead.

r[impl cairn.determinism.preserves_operator_docs.workflow]
r[impl cairn.determinism.preserves_operator_docs.discoverability]
r[impl cairn.determinism.preserves_operator_docs.validation]
