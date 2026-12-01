# Cairn bounded-tree adoption

Archive compaction uses vendored `bounded-tree` path admission at the immutable
Radicle revision below.

## Pinned dependency

- Repository: `rad:zqhtZvsteJhxCJE96dMAZSZ9y1PX` (project `bounded-tree`, default branch `main`).
- Immutable Radicle revision: `43d3d0be7eb9ad86f815d323a0bf92553d5606f7`.
- Published branch: `cairn/establish-bounded-tree-20260803`; delegate signed-refs revision `7c2202e166b4b53b10504a9cc8e4527ebd8332c9`.
- Repository archive BLAKE3: `18174a3bf0bfaee664034f96ecc0a64f81077b5b1384e91d7fe6644df9171e31`.
- Rust source archive BLAKE3 (crates, Cargo.toml, Cargo.lock): `94cd9558691dcaf6f0a024989ee48d27a8d85f899cd2d7cbfd0a0143771e0792`.

The reviewed crates are copied to `vendor/bounded-tree-core` and
`vendor/bounded-tree-cap`; builds need no sibling checkout or GitHub fallback.

## Scope

`bounded_tree_core::RelativePath` admits repository-relative paths only when
every byte component is valid. A malformed member emits a bounded-path issue
and scanning continues. Cairn retains its regular-file policy,
`archive_compaction.*` issue identifiers, and deterministic ordering.

Depth, file-count, per-file, total-byte, symlink, and special-file policy remain Cairn-owned constants in the CLI shell (`cairn-policy`). Filesystem traversal and bounded byte loading remain in `cairn-cli`. `cairn-core` still receives owned loaded values only; it has no dependency on `bounded-tree-core` or `bounded-tree-cap`.

## Parity gate

Parity fixtures compare the shared scan with the prior implementation:

- accepted archive inputs are identical and deterministically ordered;
- symlink, special-file, unreadable, and limit diagnostics keep their stable identifiers and order.


## Evidence boundary

Scan receipts bind the dependency and observed paths. They do not establish
archive truth, review completeness, or release eligibility.

## Rollback

Restore the pre-adoption dependency and scan source together:

1. Remove `bounded-tree-core` and `bounded-tree-cap` from `crates/cairn-cli/Cargo.toml` and the workspace dependency table, and remove only `vendor/bounded-tree-core/` and `vendor/bounded-tree-cap/`.
2. Restore the pre-adoption `scan.rs` (which contains the original local archive scan without `bounded_tree_core::RelativePath` admission).
