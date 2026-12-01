# Release and launch checklist

Use this checklist for a new release. The original launch plan targeted `v0.2.0`; it is not evidence that publication or announcements occurred. Confirm the current version and release state before choosing a new tag.

## What to demonstrate

Cairn turns repository work into proposal, design, tasks, and specs, checks policy-owned gates, and emits receipts bound to the selected inputs and policy.

Show the [README demo](../../README.md) from a fresh directory, then inspect a gate receipt and `cairn --machine validate`. Explain the user problem through those results: reviewers can see what was checked and which blockers remain. A passing lifecycle gate does not prove code correctness or authorize release.

Useful evidence includes:

- Installed `--version` and `--help` output.
- A fresh init/scaffold/gate/readiness transcript.
- A receipt showing `valid`, `issues`, `policy_hash`, `input_hash`, and `receipt_hash`.
- A machine outcome showing `schema_version` and `exit_class`.
- A real consumer integration, including failed or unavailable checks.

Use the current [license boundary](../licensing.md) and [platform support](../aarch64-release-support.md). Do not turn package availability into a platform-validation claim.

## Before tagging

- Reconcile `Cargo.toml`, `Cargo.lock`, the Nix package, and `CHANGELOG.md`.
- Verify dependency URLs fetch anonymously and clean-machine install/demo commands work.
- Review README, contributor instructions, reporting channels, and release notes.
- Run the repository gates and retain exact source, platform, commands, results, and skipped checks.
- Review release readiness; a listed external gate has not necessarily run.

```bash
cargo fmt --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
nix run path:$PWD#cairn -- policy export --check
nix run path:$PWD#cairn -- validate --root .
nix run path:$PWD#cairn -- release-readiness --root .
nix flake check path:$PWD -L
```

`release-evidence index` rejects a dirty worktree. Commit the reviewed candidate before creating its indexed payload. Label local or credentialed runs accurately; do not claim aarch64 validation without a builder receipt.

## Publication and follow-up

After the maintainer selects a verified tag, the release workflow checks the tag, builds, runs a foreign-working-directory smoke, and creates the GitHub release. Verify the tagged public install from a clean home directory before announcing it. See [post-tag smoke](../post-tag-remote-install-smoke.md).

Lead announcements with the working demo, installation link, and evidence limits. GitHub release notes are the primary record; adapt any Nix, Rust, Radicle, or general developer-community post to its audience. Publish only observed performance, adoption, or security claims.

Track where external users stop: installation, init, scaffold, gates, readiness, CI, or release evidence. Useful adoption signals are concrete blockers, committed consumer lifecycles, receipt integrations, and repeat use. Stars, commits, archives, and generated-file counts do not establish utility.

This checklist does not authorize a tag, announcement, upload, or registry publication, and does not establish release eligibility.
