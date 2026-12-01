# Bootstrap dependency admission

Bootstrap reuses the components below for bounded, ownership-aware installation. Cairn retains installation policy, locks, transactions, recovery, and receipts; its disposable consumer fixtures check the integration.

## Consumed sources

| Package | Consumed source | Reviewed revision | Notices |
|---|---|---|---|
| `cap-root-core` | `https://github.com/OnixResearch/cap-root` | `b1911e42295887c399e17cad29ce298c2847f59d` | `LICENSE`, AGPL-3.0-or-later |
| `durable-file-publication` | `https://github.com/OnixResearch/durable-file-publication` | `6d5510ddb33860bf47a49b63085105c7ff88f4d5` | `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, and referenced provenance |
| `nickel-export-core` | `https://github.com/OnixResearch/nickel-export` | `257fafc1c746f1faf156207043a4c826bfb16d49` | Existing unchanged dependency and notices |

Cap Root and Durable File Publication use reviewed public snapshot commits; their provenance retains canonical Radicle identities. Cargo and Nix use these pins without sibling-path dependencies and retain notices. The CLI installs licenses, publication notices, and provenance under `share/licenses/cairn/`.

Owner authorization covers these dependencies without changing public licenses or third-party rights. The CLI remains AGPL-3.0-or-later; the functional core does not import Cap Root or the publication shell.

## Contracts

Cap Root supplies lexical path/leaf admission through `RootRelativePath` and `AdmissionMode`. Cairn owns root opening, no-follow I/O, and filesystem authority.

Durable File Publication supplies `publish_one_file`, `PublicationIo`, and `StageNameSource` over an open Linux directory handle. Cairn must handle failed cleanup and distinguish `CommittedDurabilityUnknown` from durable completion. The component does not supply project locks, manifests, recovery, or multi-file atomicity.

Nickel Export retains its existing pin and adapter in `crates/cairn-cli/src/nickel_export_boundary.rs`.
Normal lifecycle commands must consume checked JSON without evaluator fallback.

## Repeatability checks

From the Cairn checkout, run:

```text
nix build path:$PWD#checks.x86_64-linux.bootstrap-source-pin --no-link -L
nix build path:$PWD#packages.x86_64-linux.cairn.cargoDeps --no-link -L
env RUSTC_WRAPPER= CARGO_TARGET_DIR=target nix develop --option min-free 0 -c cargo test -p cairn-cli --test bootstrap_publication_contract --test consumer_bootstrap_controls
```

`nix/bootstrap-source-pin.nix` binds Cargo declarations, lock entries, Nix inputs, exact revisions, NAR identities, and Cargo source hashes.
Its negative cases reject revision mismatch, floating references, sibling paths, missing packages, and content-hash mismatch.
The existing `nickel-export-cutover` gate retains the export boundary checks.

The consumer tests cover accepted and rejected lexical paths, synchronized publication, no-replace conflicts, symlink targets, interrupted writes, failed cleanup, and unknown durability.
These tests establish mechanism conformance only. They do not establish installed-consumer setup, recovery success, source correctness, or release eligibility.
