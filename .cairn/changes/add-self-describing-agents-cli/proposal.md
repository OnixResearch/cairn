# Add a self-describing `cairn agents` command

## Why

An agent that meets Cairn for the first time has one built-in source: `cairn --help`.
In 0.2.1 that is 203 usage lines (19,046 bytes) of flags. It does not say what Cairn is,
when a change is warranted, or when to leave Cairn alone.

The judgment exists, but not where a first-contact agent finds it:

- Generated workflows and the entry guide are exact and policy-derived, but they reach an
  agent only after an operator runs `cairn agent workflow install` with an adapter and a
  destination. They carry routes, not judgment about when to start.
- `docs/` is not part of the installed binary and is not locked to its version. The
  2026-11-18 guidance audit already found installed copies describing a layout that the
  running CLI rejects.
- The maintained example fixture (`fixtures/generated-agent-guidance/examples.json`)
  compares invocation strings with the command catalog. No example is executed, so an
  example can name a real command and still fail when run.

Qualifier (`empathic/qualifier` 0.8.0) solves the same problem with AGENTS-CLI 0.1: a
`<tool> agents [topic]` subcommand that prints hand-written, version-locked pages from
the binary, announced at the top of `--help`, with a fixed unknown-topic contract and a
check that executes every example. Cairn has the pieces to adopt the convention without
a second guidance system: a command catalog, a Markdown command scanner, preview-first
project-local installation, and a machine envelope.

## What Changes

- Add `cairn agents [topic] [--format markdown|json]`, conforming to AGENTS-CLI 0.1.
  Bare `cairn agents` prints a bounded orientation page: what Cairn is, when to use a
  change, an RFD, or an ADR, when not to use Cairn, the core invariants, and a
  lexicographically ordered topic index. `cairn agents <topic>` prints one judgment page.
- Ship the initial topics `concepts`, `conventions`, `gate`, `machine-mode`, `observe`,
  `pitfalls`, `readiness`, `traceability`, and `workflows`.
- An unknown topic exits with status 2, prints nothing on stdout, and prints exactly
  `cairn agents: no such topic '<unknown>'. Available: <sorted, comma-separated topics>`
  on stderr.
- `cairn --machine agents [topic]` returns the same typed page value in the existing
  machine envelope. An unknown topic is an `invalid_arguments` failure with status 2.
- Add a `For AI agents:` section to `cairn --help`, above `commands:`. Existing command
  lines keep their bytes.
- Embed pages at compile time from frontmatter-tagged Markdown (`name`, `summary`,
  `sees_also`, `since`). One pure admission function checks the registry in tests, in a
  flake check, and at lookup. Bounds, required topics, the pointer line, and non-claims
  come from a typed Nickel policy exported to JSON; no Nickel runs at runtime.
- Extend the 2026-11-22 command-route check to page text: every Cairn command a page
  names must resolve to an entry in the shipped command catalog. Add catalog entries for
  the commands the pages name.
- Add an executable-example oracle: every fenced `sh` example printed by the built
  binary runs, without a shell, in a disposable copy of a maintained fixture repository
  and must produce its declared outcome.
- Add `cairn agent workflow pointer --root PATH [--target RELATIVE_PATH]...
  [--execute --plan-hash HASH]`. The preview observes a closed list of project-relative
  agent instruction files and proposes one appended pointer line per existing file that
  lacks it. Execution requires the reviewed plan hash, appends only, and never creates a
  file.

## Impact

Current consumers: any coding agent invoking the `cairn` binary, and operators of
repositories that keep `AGENTS.md`, `CLAUDE.md`, or similar files.
Immediate outcome: one command, available with no installation, policy, project root, or
network, tells an agent whether and how to use Cairn.
Durable contribution: guidance that cannot drift from the binary that prints it, and
examples that fail the build when they stop working.
Maintenance owner: Cairn generated-workflow and CLI maintainers. A page edit is a
reviewed source change.

Expected surfaces:

- `contracts/agents-cli.ncl`, `cairn-policy/agents-cli.ncl`,
  `cairn-policy/generated/agents-cli.json` (new standalone projection).
- `cairn-policy/default.ncl` and `cairn-policy/generated/cairn-policy.json`: new command
  catalog entries, two command classes, and a raised catalog bound. No policy field is
  added. The policy hash and command-catalog identity change, so installed generated
  guides report `stale-source` until re-installed, as after the 2026-11-22 change.
- `crates/cairn-core/agents/pages/*.md` and
  `crates/cairn-core/src/verified/agents_cli/` (registry admission, lookup, diagnostics,
  pointer planning).
- `crates/cairn-core/src/verified/generated_agent_workflow/command_routes.rs` (test-only
  scanner gains a second text source).
- `crates/cairn-cli/src/` (`agents` shell, pointer shell, usage text, machine dispatch),
  `crates/cairn-cli/tests/agents_cli.rs`, `fixtures/agents-cli/`.
- `docs/generated-agent-workflows.md`, `docs/cli-machine-contract.md`, `README.md`,
  `CHANGELOG.md`, and policy-hash fixtures and goldens.

Compatibility: no existing command, receipt, MCP tool, or machine diagnostic changes.
`cairn --help` gains three lines before `commands:`. Default-mode `cairn agents` owns its
exit status (0 or 2) instead of the generic `error:` path with status 1; no other
command's exit behavior changes.

## Repeatability evidence

- The registry test admits the embedded pages and rejects mutated copies: a missing
  field, a duplicate name, a dangling `sees_also`, an oversized page, a missing required
  topic, and a `since` later than the CLI version.
- The page-route test runs the existing scanner over every embedded page and fails on a
  page that names an uncatalogued command. A negative control injects one.
- The example oracle starts from the built binary's own output, copies
  `fixtures/agents-cli/repo` to a fresh directory, and runs each example with a cleared
  environment and an empty `HOME`. It then asserts that `HOME` is still empty and the
  fixture source is unchanged.
- First-contact controls run `cairn agents` in an empty directory with an unreadable
  policy path and require status 0 and identical bytes.
- Pointer controls cover preview, reviewed execution, a second no-op run, a changed
  file between preview and execution, a symlinked target, an absent target, an
  oversized target, and absolute, traversing, and home-derived paths.
- The standalone projection has a freshness check against its Nickel source.

## Out of Scope

- Installing skills or plugins, writing user-home or tool-global configuration, or
  detecting which agent hosts are installed.
- Creating agent instruction files, rewriting or reordering existing ones, or removing
  a pointer line.
- Generating pages from usage text or policy. The entry guide already owns generated
  routes; pages are written by hand.
- An MCP tool for pages, localization, or pages supplied by consumer policy.
- Measuring whether agents follow the pages. That belongs to the agent benchmark and to
  the separate trigger-evaluation change.
- New authority. Pages, the pointer line, and the example oracle do not satisfy or
  weaken any gate, review, evidence requirement, or release check.

## Capability payload

A coding agent that has never seen Cairn runs `cairn agents` in any directory and
receives, in at most 4 KiB, the decision it lacks today: whether the task in front of it
warrants a Cairn change, and which single command to run next. The measured defect this
removes is stale or absent first-contact guidance: the 0.2.1 help output has no
agent-facing section, and copied guides have already drifted from the CLI.
