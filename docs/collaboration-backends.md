# Collaboration backends

Cairn's change collaboration state uses BLAKE3 identities over lifecycle content.
Choose `portable-json.v1` for a local JSON file or `radicle-cob.v1` for signed
objects in an explicit Git repository. Neither adapter runs a Radicle node or
transports data between peers.

## Portable JSON

Set `REPO` to a repository containing active change `my-change` and `STORE` to the
JSON store path. Import previews by default:

```bash
cairn collaboration import my-change \
  --backend portable-json.v1 --store "$STORE" \
  --workspace example/workspace --base-revision opaque:review-one \
  --actor operator-label --root "$REPO"
```

Review the receipt, then repeat with `--execute` to write the store. Inspect it or
preview an update after editing the local change:

```bash
cairn collaboration status my-change \
  --backend portable-json.v1 --store "$STORE" --root "$REPO"
cairn collaboration update my-change \
  --backend portable-json.v1 --store "$STORE" \
  --actor operator-label --root "$REPO"
cairn collaboration conflicts my-change \
  --backend portable-json.v1 --store "$STORE" --root "$REPO"
```

Update, checkout, and resolve are also preview-first. For a conflict, inspect the
current heads, then pass explicit `--choose-head ARTIFACT=REVISION` choices to
`collaboration resolve`. Resolution requires a complete choice for current
conflicts; `--show-head ARTIFACT=REVISION` on `conflicts` displays a selected head.

Actor and workspace labels are declarations, not signatures or remote authority.

## Signed COB objects

Set `GIT_REPOSITORY` and `KEYSTORE` to the local Git repository and SSH keystore.
The repository needs local `user.name` and `user.email`; those display values do
not grant authority.

```bash
cairn collaboration import my-change \
  --backend radicle-cob.v1 --git-repository "$GIT_REPOSITORY" \
  --keystore "$KEYSTORE" --workspace example/workspace --root "$REPO"
cairn collaboration status my-change \
  --backend radicle-cob.v1 --git-repository "$GIT_REPOSITORY" --root "$REPO"
cairn collaboration update my-change \
  --backend radicle-cob.v1 --git-repository "$GIT_REPOSITORY" \
  --keystore "$KEYSTORE" --root "$REPO"
```

Import and update above are previews; use `--execute` after review. Explicit
`--delegate PUBLIC_KEY` values select delegates during import.

The pinned [vendored storage package](radicle-cob-git-store-adoption.md) supplies
local COB Git storage and signer loading. Cairn owns the reducers, authority
rules, locks, and receipts. The adapter does not discover peers, seed, announce,
fetch, or sync through a Radicle runtime. External Git transport is separate.

Run the format compatibility check from a Cairn checkout:

```bash
nix build path:$PWD#checks.x86_64-linux.radicle-cob-format-compatibility --no-link -L
```

Receipts cover local state, selected authority facts, and provider mutation
results. They do not establish remote delivery or agreement. The
[RFD](rfd-collaboration.md), [ADR](adr-collaboration.md),
[verification-obligation](verification-obligation.md),
[release-decision](release-decision.md), and [policy-exception](policy-exception.md)
commands have their own document workflows.

<!--
r[impl cairn.collaboration_backend.semantic_core]
r[impl cairn.collaboration_resolution.inspection]
r[impl cairn.collaboration_resolution.plan]
r[impl cairn.collaboration_resolution.portable_execution]
r[verify cairn.collaboration_resolution.portable_execution.success]
r[verify cairn.collaboration_resolution.portable_execution.blocked]
r[impl cairn.collaboration_update.portable_execution]
r[verify cairn.collaboration_update.portable_execution.success]
r[verify cairn.collaboration_update.portable_execution.blocked]
r[impl cairn.collaboration_backend.portable_state]
r[impl cairn.collaboration_backend.portable_shell]
r[impl cairn.collaboration_backend.cli]
r[impl cairn.collaboration_backend.receipts]
r[verify cairn.collaboration_backend.non_claims.provider]
r[impl cairn.radicle_cob_only.store]
r[verify cairn.radicle_cob_only.store.roundtrip]
r[verify cairn.radicle_cob_only.store.negative]
r[impl cairn.radicle_cob_only.authority]
r[verify cairn.radicle_cob_only.authority.allowed]
r[verify cairn.radicle_cob_only.authority.denied]
r[verify cairn.radicle_cob_only.authority.bounded]
r[impl cairn.radicle_cob_only.cli]
r[verify cairn.radicle_cob_only.cli.explicit]
r[verify cairn.radicle_cob_only.cli.reject_runtime]
r[impl cairn.cob_interop.boundary]
r[verify cairn.cob_interop.boundary.offline]
r[impl cairn.radicle_cob_only.no_runtime]
r[verify cairn.radicle_cob_only.no_runtime.sync]
r[verify cairn.radicle_cob_only.no_runtime.artifacts]
r[impl cairn.radicle_cob_only.compatibility]
r[verify cairn.radicle_cob_only.compatibility.legacy]
r[verify cairn.radicle_cob_only.compatibility.git_refs]
r[verify cairn.radicle_cob_only.compatibility.signatures]
r[verify cairn.radicle_cob_only.compatibility.malformed]
r[impl cairn.radicle_cob_only.dependencies]
r[verify cairn.radicle_cob_only.dependencies.excludes_runtime]
r[impl cairn.radicle_cob_only.docs]
r[impl cairn.collaboration_resolution.receipts]
r[verify cairn.collaboration_resolution.receipts.modes]
r[verify cairn.collaboration_resolution.non_claims.local]
r[impl cairn.collaboration_update.plan]
r[verify cairn.collaboration_update.plan.exact]
r[verify cairn.collaboration_update.plan.noop]
r[verify cairn.collaboration_update.plan.blocked]
r[impl cairn.collaboration_update.receipts]
r[verify cairn.collaboration_update.receipts.modes]
r[verify cairn.collaboration_update.non_claims.local]
-->
