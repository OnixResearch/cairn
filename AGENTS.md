# Agent Notes

## Release
- crates.io names `cairn`, `cairn-cli`, and `cairn-core` are already occupied by unrelated owners. For Rust registry publishing, use an Onix-prefixed package name or another owned namespace; keep binary name `cairn` if desired.
- `v0.1.0` is tagged at `2e6ca1f` with post-tag remote install smoke docs. Current `main` can be ahead of that tag, so generate fresh release evidence before tagging another package release.

## Cairn change completion
- Complete each Cairn change in a dedicated worktree on a unique new branch from current `origin/main`.
- Implement, validate, sync, archive, and commit the change only in that worktree.
- Push the verified change branch before you integrate it into `main`.
- Fetch `origin` again, fast-forward `main` to the verified branch, and push `main`.
- Verify that `origin/main` contains the completion commit before you remove the worktree.
- Do not open a pull request or force-push. Preserve unrelated work and report integration blockers.

## Verification
- Use `nix run path:$PWD#cairn -- policy export --check` for policy freshness. `nix develop -c cairn ...` does not put the packaged CLI on PATH and can collide with the top-level `cairn/` directory.
- `cairn init` creates empty lifecycle directories but does not materialize `.gitkeep` files; docs/examples should not list `.gitkeep` as expected output unless the command changes.
- When generated policy hash changes, refresh agent receipt fixture `replay_policy_hash`/`receipt_hash` values and plan goldens together; stale fixture hashes make `agent-receipt smoke-mcp` and `release-readiness` fail.
- For focused Cargo test replays, prefer `env RUSTC_WRAPPER= CARGO_TARGET_DIR=target nix develop -c cargo test ...`; the shared `/home/brittonr/.cargo-target` plus sccache can emit stale missing-rlib or proc-macro feature noise unrelated to the patch.

## Cross-Repo Rising-Tide Mandate

- **Never work around upstream bugs locally — fix them upstream:** Whenever an experiment, workflow, or integration uncovers a bug, missing primitive, performance bottleneck, or ergonomic gap in any of our repositories (`OnixResearch/*`, `onixcomputer/*`, `brittonr/*` — including `lattice`, `kiln`, `mneme`, `cairn`, `vein`, `octet`, `noble-lang`, `onix-core`, `OnixOS`, `rsi-lab`, and all `*-lab` repos), spawn a dedicated swarm worker (with a narrow Kiln claim) to fix it upstream in that repository with regression tests and merge to `main`, then immediately update the consuming repository and verify end-to-end.
- **No silent local workarounds:** Do not leave permanent monkey-patches or copy-pasted fallbacks in one repo for defects that belong in another owned repo; every improvement compounds across the entire ecosystem (*rising tides raise all ships*).

## Lattice-First Orchestration Mandate

- **Orchestrate multi-step & multi-lab workflows in Lattice (`*.ncl`), not Python or Bash glue:** Whenever a workflow chains two or more stages, invokes multiple `OnixResearch/*-lab` or fleet binaries, fans out parallel checks/arms, or branches on pass/fail/promotion gates, author and run it as a typed **Lattice Nickel DAG (`*.ncl`)** via `lattice` (calling compiled Rust CLIs directly from Lattice nodes, using native `Condition`, `Merge(All)`, and `Merge(First)` edges) rather than writing sequential Python or Bash orchestrator scripts.
- **Keep leaf helpers thin and atomic:** Python or shell scripts are strictly for single-node atomic compute/adapters (e.g., thin JSON formatting, GPU worker kernels, or single-stage unit logic), never for multi-stage pipeline orchestration, ad-hoc retry loops, or stringing together multiple lab tools.
- **Fix Lattice upstream when orchestration hits a gap:** If a workflow cannot be expressed cleanly in Lattice (e.g., missing node policy, timeout/resume behavior, or conditional merge edge case), apply the **Cross-Repo Rising-Tide Mandate** — fix it upstream in `OnixResearch/lattice` with regression tests and merge to `main` instead of falling back to Python/Bash orchestration.
