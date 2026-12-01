# Documentation verification

The source base is `c081e185d828ee047b48d1630d6775a0938dc7ce`. The change was
implemented and checked in the dedicated `docs/refresh-guides` worktree.

## Passed checks

- Built `cairn-cli` with `--locked --features redb-registry` using Rust 1.100.1.
- Ran 54 native tests covering public install/policy behavior, Preserves docs,
  generated agent workflows, stable receipt fields, machine outcomes, agent
  guidance, and workflow profiles. Target names and exact filters are in
  `checks.json`; retained logs contain the results with trailing blank lines removed.
- `cargo fmt --all -- --check` passed.
- `target/debug/cairn policy export --check` reported the generated policy fresh.
  This used Nickel revision `1320a983e6c3d1e2fb53dd2464b084b4903b1426` and
  nickel-export revision `257fafc1c746f1faf156207043a4c826bfb16d49`, matching the
  repository pins.
- Executed the README's init/scaffold/inspection flow in a fresh temporary root.
  Preview did not mutate; execution created the draft; planning gates passed.
  Readiness reported completion unavailable and sync/archive blocked, as documented.
- Audited changed Markdown and inbound links from tracked Markdown, parsed shell
  and JSON examples, and preserved all 364 explicit documentation trace markers.
- Kept all 23 public receipt-field assertions. The test now reads the dedicated
  compatibility reference.
- Verified no changes to runtime source, accepted specs, generated policy, source
  pins/locks, fixtures, historical release evidence, licensing grants, or the
  byte-pinned Hermes workflow.

Independent reviews checked onboarding, architecture/collaboration, evidence
claims, and the relocated reference pages against implementation. Follow-up
corrections include task-gate-only saved probes, the 64 KiB saved-probe bound,
and disabled inline probe execution.

## Limits

The full Nix flake check was not run. Nix is absent, and its installer cannot
create `/nix` without root access; `sudo` is unavailable. Native Cargo checks
and a source-pinned policy export are recorded separately, not as a Nix gate pass.

The first broad agent-guidance test attempt lacked Nickel tools. Installing the
repository-pinned sources resolved that environment failure; all eight tests
passed on replay. No test or policy condition was relaxed.

Repository-wide `cairn validate` reports 22 issues in the existing
`add-archive-source-budget-and-merge-safety-gate` and
`add-capability-payload-budget-gate` drafts. Validation against a clean archive of
the base revision reports exactly the same issues, change issues, findings, and
spec/evidence diagnostics. Missing concurrency markers, requirement references,
and delta-spec substance predate this change. They were not repaired or waived.
This documentation package's proposal, design, and tasks gates all return `PASS`;
its executed sync is unblocked with `spec_effect=none`, `mutated=false`, and no
accepted-spec actions. Baseline and current validation receipts are retained.

These results support this documentation change. They do not certify the full
release, every CLI command, or all supported platforms. Native lifecycle receipts
record this package's separate gate, no-op sync, and archive results.
