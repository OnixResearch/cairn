# Generated agent workflows

Generate project-local agent instructions from checked policy. The workflow catalog contains `explore`, `propose`, `apply`, `verify`, `drain`, and `archive`, plus a compact entry guide; `explore` and `verify` remain read-only.

<!-- r[impl cairn.generated_agent_workflows.docs] -->
<!-- r[impl cairn.generated_agent_workflows.docs.install] -->

## Inspect and install

```bash
cairn agent workflow list --policy cairn-policy/generated/cairn-policy.json
cairn agent workflow show explore --policy cairn-policy/generated/cairn-policy.json
cairn agent workflow show entry --adapter agent-skills
cairn agent workflow install --root . --adapter agent-skills --destination .agents/skills
```

Review the preview's paths, freshness, blockers, identities, and `plan_hash`. Then execute that unchanged plan:

```text
cairn agent workflow install --root . --adapter agent-skills \
  --destination .agents/skills --execute --plan-hash PLAN_HASH
```

| Adapter | Example destination | Generated path |
|---|---|---|
| `agent-skills` | `.agents/skills` | `cairn-<workflow>/SKILL.md` |
| `claude` | `.claude/commands` | `cairn-<workflow>.md` |
| `codex` | `.codex/prompts` | `cairn-<workflow>.md` |

Supply an explicit root and safe project-relative destination. Cairn rejects absolute, traversal, glob, and home-directory paths; it does not detect installed hosts or write user-global configuration. Adapters change presentation only.

Installation takes a project-local lock, rechecks policy and destination observations, writes files through capability-relative paths with atomic replacement, and publishes the manifest last. A changed plan is rejected.

## Freshness and ownership

```bash
cairn agent workflow check --root . --adapter agent-skills --destination .agents/skills
```

States are `current`, `missing`, `stale-source`, `modified`, `unmanaged-conflict`, `unsupported-version`, and `symlink-conflict`. A stale generated file can be replaced only when its bytes match the prior manifest. Modified, unmanaged, symlinked, and unexpectedly missing managed files block an update.

Cairn does not delete obsolete generated files. It lists manifest-owned `removal_candidates` for separate review. The adapter manifest retains generator versions, policy/catalog identities, relative paths, generated and prior hashes, and these removal candidates.

## How instructions select commands

`apply`, `verify`, `drain`, and `archive` start diagnosis with readiness, then route authoring to the exact artifact instructions:

```bash
cairn readiness CHANGE
cairn drain-plan --view readiness
cairn workflow instructions ARTIFACT --change CHANGE
```

Rendered guidance has no `--execute` argument. It retains required tests, completion inputs, review evidence, and mutation preflight.

Descriptors reference command catalog IDs through `immediate_action_commands`. Policy admission requires each ID to exist and its command class to be allowed by that workflow. The renderer expands the references into command text. Admission does not scan free prose; legacy prose-only policies still load. Shipped-policy tests separately check rendered command references. Diagnostic identifiers are capped at 64 bytes, with a truncation suffix.

Commands consume checked JSON without runtime Nickel evaluation. Receipts omit host root paths, environment values, prompts, model output, credentials, and user-global configuration. Generated instructions guide an agent; they do not prove compliance, gate success, correctness, or release eligibility.

## Self-describing `cairn agents` (AGENTS-CLI 0.1)

For first-contact orientation before or without installing generated workflows, run:

```bash
cairn agents
cairn agents <topic> [--format markdown|json]
```

- Bare `cairn agents` prints the embedded orientation page and sorted topic index (`concepts`, `conventions`, `gate`, `machine-mode`, `observe`, `pitfalls`, `readiness`, `traceability`, `workflows`), requiring no project root, lifecycle policy, environment variable, or network access.
- Unknown topics exit with status `2` and print `cairn agents: no such topic '<unknown>'. Available: <topics>` on stderr. Invalid arguments exit with status `2` and print `cairn agents: usage: cairn agents [topic] [--format markdown|json]`.
- Page bounds (`max_orientation_bytes = 4096`, `max_page_bytes = 6144`, `max_summary_bytes = 96`, `max_examples_per_page = 4`, `max_echo_bytes = 64`), pointer rules, and non-claims live in the standalone Nickel projection `cairn-policy/agents-cli.ncl` (`cairn-policy/generated/agents-cli.json`).
- Every fenced `sh` example in embedded pages is verified by the executable-examples oracle in `crates/cairn-cli/tests/agents_cli.rs` against `fixtures/agents-cli/repo`.

## Repository pointer helper

To add a single pointer line (`Before using Cairn in this repository, run \`cairn agents\` and follow the orientation it prints.`) to existing repository instruction files without creating files or following symlinks:

```bash
cairn agent workflow pointer --root .
cairn agent workflow pointer --root . --execute --plan-hash PLAN_HASH
```

The pointer helper is preview-first, append-only, skips symlinked candidates, rejects unsafe/unappendable `--target` paths, never touches user-home files, and carries no lifecycle or gate authority.
