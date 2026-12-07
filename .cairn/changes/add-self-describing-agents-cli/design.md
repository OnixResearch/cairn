# Self-describing agents CLI design

## Context

Cairn already gives agents three guidance surfaces, each with a different owner:

| Surface | Owner | Reaches the agent when |
|---|---|---|
| Generated workflows and entry guide | Lifecycle policy, rendered per adapter | An operator installed them into the project |
| `cairn context`, `cairn workflow instructions` | Project declarations and policy | The agent already knows to ask |
| `cairn --help` | CLI usage text | Always, but it lists flags only |

Nothing is available on first contact that carries judgment. This design adds that one
surface and keeps the others authoritative for what they already own. Pages route to the
entry guide and stage instructions for exact current routes; they do not restate the
workflow catalog, gate decision logic, or command output, so the accepted rule that
rendered text directs the agent to current product results stays intact.

The 2026-11-18 guidance change put ambient instruction discovery and rewriting of
`AGENTS.md` out of scope for generated-workflow installation. That boundary stays:
`agent workflow plan`, `check`, and `install` still read nothing outside the declared
destination. The pointer helper below is a separate explicit command with its own
closed scope.

## Decisions

### Decision: Follow AGENTS-CLI 0.1 exactly for the command shape

**Choice:** `cairn agents [topic] [--format markdown|json]`.

| Invocation | stdout | stderr | Status |
|---|---|---|---|
| `cairn agents` | Orientation page body plus the rendered topic index | empty | 0 |
| `cairn agents <topic>` | That page's body | empty | 0 |
| `cairn agents <unknown>` | empty | `cairn agents: no such topic '<unknown>'. Available: <topics>` and a newline | 2 |
| Extra positional, unknown option, or bad `--format` value | empty | `cairn agents: usage: cairn agents [topic] [--format markdown|json]` and a newline | 2 |

`<topics>` is every topic name in ascending byte order joined by a comma and one space.
`<unknown>` echoes at most 64 bytes of the argument; bytes outside printable ASCII are
replaced by `?`, and a longer argument ends with the existing
`...(truncated, N bytes)` suffix. Topic names match `^[a-z][a-z0-9-]{0,31}$`. The
orientation page has the reserved name `index`; it is not a topic and is not listed.

Markdown output is the page body without frontmatter, ending in one newline.
`--format json` prints the typed page value:

```json
{
  "schema": "cairn.agents.page.v1",
  "convention": "agents-cli/0.1",
  "cli_version": "<CLI version>",
  "topic": "readiness",
  "summary": "<frontmatter summary>",
  "since": "<frontmatter since>",
  "sees_also": ["gate", "observe", "workflows"],
  "topics": [{ "name": "concepts", "summary": "<summary>" }],
  "markdown": "<page body>",
  "page_blake3": "<64 lowercase hex>",
  "registry_blake3": "<64 lowercase hex>",
  "non_claims": ["<policy-owned non-claims>"]
}
```

For the bare invocation `topic` is `index`. `topics` is always the full sorted index, so
a JSON consumer can discover pages from any page.

**Rationale:** The convention's value is that an agent already knows it. Status 2 and
the exact stderr sentence are the parts other tools' agents rely on, so Cairn does not
route this command through its generic `error:` path with status 1. The echo bound
follows the 64-byte identifier rule from the 2026-11-22 change.

### Decision: Announce the command at the top of help

**Choice:** `cairn --help` gains three lines between the `--version` hint and
`commands:`:

```text
For AI agents:
  agents [topic] [--format markdown|json]  # start here: embedded orientation and judgment pages; no setup, policy, or network

commands:
```

Every existing line keeps its bytes. The existing test that each machine-admitted
command appears in usage text covers `agents`.

**Rationale:** An agent reads the first screen of help. The section costs three lines
against 203.

### Decision: Hand-written pages, embedded at compile time, admitted by one pure function

**Choice:** Pages live in `crates/cairn-core/agents/pages/<name>.md`. Each starts with a
closed frontmatter block: exactly these four keys, in this order.

```text
---
name: readiness
summary: When to ask for readiness, how to read blockers, and what it never proves.
sees_also: gate, observe, workflows
since: 0.3.0
---
```

`sees_also` is a comma-separated list of zero to four other topic names. `since` is the
`MAJOR.MINOR.PATCH` CLI version that first shipped the page; the value above is an
example, and the initial pages carry the version of the release that first ships them.
The frontmatter is not YAML; any other key, order, or shape fails admission.

`crates/cairn-core/src/verified/agents_cli/embedded.rs` lists every page with
`include_str!`, so a missing or renamed file fails compilation and the bytes ship in the
binary. One pure function admits the table:

```text
admit_registry(policy, sources, cli_version) -> Registry | issues
```

It checks the frontmatter grammar, unique names, the name pattern, that every policy
`required_topics` entry and the `index` page exist, that the `index` body contains
every policy `required_orientation_sections` heading, that every `sees_also` target
exists and is not the page itself, that `since` is not later than `cli_version`, UTF-8
without control characters other than newline, and every policy bound. It derives the
sorted topic index, per-page BLAKE3, and a registry BLAKE3 over the canonical list of
names and page hashes.

The same function runs in three places: a core unit test, the
`checks.<system>.agents-cli-contracts` flake check, and each `cairn agents` invocation.
A test also compares the directory listing with the embedded table so no page file is
left out. The runtime call costs one pass over at most about 100 KiB. If it ever failed
in a released binary the shell would print `cairn agents: embedded registry invalid`
and exit 70; the test and flake check make that unreachable for a built release.

The orientation's topic index is the one rendered part: a `## Topics` heading followed
by one list item per topic, holding the command `cairn agents <name>` in a code span
and then the frontmatter summary. It cannot disagree with the registry, and the
orientation bound applies to the rendered output.

**Rationale:** Compile-time inclusion gives the version lock. Reusing one admission
function avoids a build script, generated Rust source, and a second validator. Pages sit
in `cairn-core`, which is `MIT OR Apache-2.0`, because their text is copied into agent
contexts and the pointer line into consumer files.

### Decision: Bounds and non-claims come from a standalone Nickel projection

**Choice:** Add `contracts/agents-cli.ncl` and `cairn-policy/agents-cli.ncl`, exported
to `cairn-policy/generated/agents-cli.json` and bundled with `include_str!`, following
the `agent-benchmark` precedent.

```nickel
let Contract = import "../contracts/agents-cli.ncl" in
{
  schema = "cairn.agents-cli.policy.v1",
  convention = "agents-cli/0.1",
  required_topics = [
    "concepts", "conventions", "gate", "machine-mode", "observe",
    "pitfalls", "readiness", "traceability", "workflows",
  ],
  required_orientation_sections = [
    "What Cairn is", "When to use Cairn", "When not to use Cairn", "Invariants",
  ],
  bounds = {
    max_topics = 16,
    max_orientation_bytes = 4096,
    max_page_bytes = 6144,
    max_summary_bytes = 96,
    max_sees_also = 4,
    max_examples_per_page = 4,
    max_echo_bytes = 64,
  },
  pointer = {
    line = "Before using Cairn in this repository, run `cairn agents` and follow the orientation it prints.",
    marker = "`cairn agents`",
    candidates = ["AGENTS.md", "CLAUDE.md", "GEMINI.md", ".cursorrules", ".github/copilot-instructions.md"],
    max_targets = 8,
    max_target_bytes = 262144,
  },
  non_claims = [
    "Embedded pages convey operator judgment and command conventions; they grant no authority.",
    "Printing or reading a page does not show that an agent followed it.",
    "Pages do not satisfy or replace gates, readiness, reviews, evidence, sync, archive, or release checks.",
    "Pages describe the CLI version that embeds them, not project policy or installed workflows.",
    "A passing example oracle covers Cairn's maintained fixture, not another repository.",
  ],
} | Contract.Policy
```

The contract fixes ceilings (for example `max_page_bytes` at most 16384) and a floor of
1024 for `max_orientation_bytes`, so a bound cannot be set below the mandatory sections.
Rust admission repeats the ceilings and pins the schema.

**Rationale:** `cairn agents` must work where no project policy exists or where the
selected policy is broken, so it cannot depend on the lifecycle policy that
`--policy` and `CAIRN_POLICY` select. Page bounds are a property of the Cairn build, not
of a consumer project. A standalone projection also keeps page-bound edits out of the
lifecycle policy hash.

### Decision: Machine mode nests the same value and reuses an existing diagnostic

**Choice:** `agents` joins the machine-admitted commands. `cairn --machine agents
[topic]` nests the value that `--format json` prints; the dispatcher selects the JSON
presentation for this command, and `--format markdown` with `--machine` is refused by
the existing `cairn.cli.incompatible_option` rule. An unknown topic or invalid
arguments produce one failure envelope with `exit_class` `invalid_arguments`, the
existing code `cairn.cli.invocation_preparation_failed`, status 2, and empty stderr.

Machine mode keeps its existing dependency on a loadable machine-contract policy. The
no-policy guarantee applies to the default mode.

**Rationale:** Both modes exit 2, so a caller needs one rule. A new diagnostic code
would change the machine-contract policy for no change in the agent's next step, which
is to read `topics` from `cairn --machine agents`.

### Decision: Page commands resolve against the shipped command catalog

**Choice:** Generalize the test-only scanner in
`generated_agent_workflow/command_routes.rs` to take named text fields, and add a core
test that reads every embedded page body. Each named command (the lowercase word
`cairn` followed by command words, read as Markdown exactly as the accepted
command-route requirement defines) must resolve by longest command-word prefix to an
entry in the shipped default policy's `command_catalog`. Pages have no allowed-class
list, so the class is not restricted; the violation report names the page, line,
command words, and reason.

The default policy gains the entries the initial pages name. The test decides the final
set; the planned set is:

| ID | Class | Invocation |
|---|---|---|
| `agents` | `guidance` (new, read) | `cairn agents <topic>` |
| `gate-stage` | `gate` | `cairn gate <stage> <change> --root PATH` |
| `observe` | `context` | `cairn observe <view> --root PATH` |
| `traceability-coverage` | `traceability` | `cairn traceability coverage --root PATH` |
| `agent-workflow-show` | `workflow-inspect` | `cairn agent workflow show <id>` |
| `agent-workflow-pointer` | `guidance-pointer` (new, mutation) | `cairn agent workflow pointer --root PATH` |
| `sync` | `sync-execute` | `cairn sync <change> --root PATH` |
| `archive` | `archive-execute` | `cairn archive <change> --root PATH` |

Admission bounds catalog length with `max_command_classes`, so
`GeneratedWorkflowMaxCommandClasses` rises from 16 to 32. No descriptor gains a class,
no descriptor text changes, and no policy field is added. A second test asserts that
the first command word of every catalog invocation is a command the shipped dispatcher
admits, so the catalog cannot name a command the binary lacks.

Policy admission still does not read page text or descriptor text.

**Rationale:** One catalog and one scanner already define which commands Cairn tells
agents to run and whether each is a read or a mutation. A second list for pages would
drift from it.

### Decision: Execute every example the binary prints

**Choice:** `crates/cairn-cli/tests/agents_cli.rs` asks the built binary for every page
with `--format json`, so it tests the bytes that ship. In each page it takes fenced
blocks whose info string is `sh`. Each non-empty line that does not start with `#` is
one example and must:

- start with the word `cairn`;
- split into arguments by spaces and single quotes only, with no pipe, redirect,
  substitution, variable, command separator, or line continuation;
- contain no placeholder (`<...>` or an all-uppercase word);
- stay within `max_examples_per_page`.

The test copies `fixtures/agents-cli/repo` to a fresh directory under `target/`, runs
each example by spawning the built binary directly with the remaining arguments, a
cleared environment, an empty temporary `HOME`, the shipped policy path, and a
wall-clock limit. The expected status is 0 unless
`fixtures/agents-cli/examples.json` lists the exact page and arguments with another
status. An exception row that matches no printed example fails the test, as does an
example that violates a rule above. A page whose name is the first command word of a
catalog entry (`gate`, `observe`, `readiness`, `traceability`) must contain at least
one example of that command. After the run the test asserts that `HOME` is empty and
the fixture source tree is unchanged.

Fences with another info string and inline code are route-checked, not executed, and
may use placeholders.

**Rationale:** The 2026-11-18 design refused to run arbitrary commands from Markdown.
These are not arbitrary: they are Cairn's own pages, bound to a reviewed fixture, run
without a shell, inside a disposable root. The exception table stays empty except for
examples that document a failure.

### Decision: The pointer is a separate preview-first command

**Choice:** `cairn agent workflow pointer --root PATH [--target RELATIVE_PATH]...
[--execute --plan-hash HASH]`.

Without `--target`, the shell observes each policy `candidates` path under the explicit
root. With `--target`, it observes only the named paths. It never walks directories,
reads parent directories, expands globs, follows symlinks, or consults `HOME`. Each
observation is classified by pure code:

| State | Meaning | Candidate mode | `--target` mode |
|---|---|---|---|
| `append` | Regular UTF-8 file within bound, no line containing the marker | Planned effect | Planned effect |
| `current` | Some line already contains the marker | No effect | No effect |
| `absent` | No file | Skipped; never created | Blocker |
| `symlink`, `non-regular`, `oversize`, `non-utf8` | Not appendable | Reported, skipped | Blocker |
| `unsafe-path` | Absolute, traversing, glob, or home-derived | Not applicable | Refused before any read |

The planned bytes for an `append` target are a newline if the file does not end with
one, then the policy line, then a newline. The preview prints:

```json
{
  "schema": "cairn.agent-workflow-pointer.v1",
  "command": "agent workflow pointer",
  "mode": "preview",
  "mutated": false,
  "line": "<policy pointer line>",
  "targets": [
    { "path": "AGENTS.md", "selection": "candidate", "state": "append",
      "prior_blake3": "<64 hex>", "planned_blake3": "<64 hex>", "appended_bytes": 96 },
    { "path": "CLAUDE.md", "selection": "candidate", "state": "symlink" },
    { "path": "GEMINI.md", "selection": "candidate", "state": "absent" }
  ],
  "effects": 1,
  "blockers": [],
  "plan_hash": "<64 hex>",
  "policy_hash": "<64 hex>",
  "non_claims": ["<policy-owned non-claims>"]
}
```

`plan_hash` is BLAKE3 over the canonical schema, policy hash, line, and sorted targets;
`policy_hash` identifies the bundled agents-cli projection, not the lifecycle policy.
`--execute` requires `--plan-hash`. Under the existing project-local lock the shell
re-observes every target, recomputes the plan, and compares hashes. On a match it
replaces each `append` target atomically through capability-relative no-follow paths,
checks that the new content begins with the prior bytes, and verifies the planned
BLAKE3. A mismatch, a blocker, or a failed recheck writes nothing. A plan with zero
effects executes as a successful no-op with `mutated` false.

There is no manifest. The marker is the record, so a second run finds `current`, a line
the operator reworded still counts, and an interrupted multi-file run is repaired by
previewing again. Cairn never removes or edits the line.

**Rationale:** A symlinked `CLAUDE.md` that points to `AGENTS.md` is common, so
candidate mode skips it instead of blocking the plan; a target the operator named is
held to a stricter rule. `cairn init` stays unchanged because it is the retained
low-level command and has no preview. Observing a file name is not tool detection: the
result says nothing about which host is installed or compatible.

## Functional core and shell

Pure, in `crates/cairn-core/src/verified/agents_cli/`: frontmatter parsing, registry
admission, topic lookup, the unknown-topic and usage lines, the page value, policy
admission, pointer classification, planned bytes, plan identity, and recheck
comparison. These take values and return values: no filesystem, environment, clock,
process, or network.

Shell, in `crates/cairn-cli/src/`: an early `agents` dispatch that resolves no root and
loads no lifecycle policy, argument reading, stdout and stderr writes, the exit status,
the machine child invocation, pointer observation through `CapabilityRoot`, the lock,
atomic replacement, and post-write verification.

## Anti-ceremony principles

- First contact needs one command and nothing else: no install, root, policy, network,
  or environment variable.
- The orientation fits in 4 KiB and each topic in 6 KiB. A page that outgrows its bound
  is split or cut, not given a larger bound by default.
- One admission function and one catalog. No build script, manifest, second catalog,
  or new machine diagnostic.
- The pointer is one line in files that already exist. It adds no file, no manifest,
  and no freshness state to maintain.
- The example exception table lists only documented failures.

## Page outline

The orientation states, in this order: what Cairn is (a lifecycle for requirement
changes with checked evidence); use a change when behavior or a requirement in this
repository will change; use an RFD when the question is still open and needs
discussion before a requirement exists; use an ADR when a decision is made and needs
approvers and a supersession record; do not use Cairn for typo, formatting, or comment
fixes, for questions, for exploration, or in a repository without `.cairn/` unless the
operator asks; the invariants (preview before `--execute`, explicit roots, no user-home
writes, envelope success is transport only, checked tasks and agent statements are not
evidence); and the rendered topic index.

Each topic page gives judgment a flag list cannot: when to run the command, how to read
its result, what it does not prove, and the mistakes agents make with it.

## Alternatives rejected

- Generating pages from usage text or policy produces a flag dump and duplicates the
  entry guide.
- Loading pages from `share/` at runtime breaks the version lock and fails where the
  share path is missing.
- A `build.rs` registry generator adds a build mechanism the workspace does not have
  and hides the registry in generated source.
- Putting page bounds in the lifecycle policy ties first contact to project policy.
- Resolving page commands against usage text alone would create a second notion of
  which commands agents are sent to, without read or mutation classes.
- `cairn init --agents-pointer` would add a write without preview to the low-level
  command.
- A new machine diagnostic for unknown topics changes the machine contract for no
  benefit.

## Tests and evidence

- Core: registry admission positive and negative cases; exact unknown-topic and usage
  lines, including an over-long and a non-printable argument; sorted index; page value
  identities; policy ceilings; pointer classification for every state and both
  selection modes; plan-hash sensitivity to line, policy, target set, and prior bytes.
- Core: the page-route test over the shipped policy, plus a negative control page that
  names an uncatalogued command.
- CLI: help section placement and unchanged command lines; bare and topic output; status
  2 contracts; first contact in an empty directory with an unreadable policy path;
  machine success and failure envelopes; the example oracle; pointer preview, execution,
  no-op rerun, drift between preview and execution, and every refusal; empty `HOME`
  after every case.
- Policy: projection freshness for `agents-cli.json`, a deliberate-drift control,
  refreshed policy-hash fixtures and goldens, and `policy export --check`.

## Risks and trade-offs

- A page edit that names a new command needs a catalog entry, which changes the
  lifecycle policy hash and marks installed guides `stale-source`. Pages should name few
  commands; the route test makes the cost visible at review.
- Lowercase `cairn` followed by an ordinary word in page prose reads as a command and
  fails the route test. Authors capitalize the product name.
- The Nix source filter must include the page files, or the package build fails at
  `include_str!`. The flake check covers this.
- Hand-written judgment can be wrong while every check passes. Review owns that.
- An agent may ignore the pointer line or never run `cairn agents`.

## Non-claims

Embedded pages convey operator judgment and command conventions. They do not grant
authority, select or approve a mutation, prove that an agent read or followed them, or
substitute for gates, readiness, reviews, evidence, sync, archive, or release checks.
A current pointer line shows only that the marker is present in that file. A passing
route test and example oracle show that named commands are cataloged and that
maintained examples ran in Cairn's fixture; they do not show that the guidance is
correct or sufficient for another repository.
