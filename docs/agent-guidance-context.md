# Agent guidance context

Load declared project facts and advisory text for local agent work. Cairn reads checked project configuration, rather than scanning for prompt files.

| Class | Source | Authority |
|---|---|---|
| `policy_constraint` | Generated policy | Command-enforced artifact constraint |
| `project_fact` | Declared local file | Information for authoring |
| `advisory_guidance` | Declared inline text | Unenforced advice |

Results use that order. Project configuration cannot create policy constraints or alter authorization, gates, profiles, evidence, or release decisions. Validation, gate, sync, archive, evidence, and release commands ignore advisory prose when deciding authority.

## Declare project context

Add these fields to `.cairn/project.ncl`:

```nickel
{
  schema = "cairn.lifecycle-store-project-source.v1",
  lifecycle_store = null,
  references = [],

  context_refs = [
    {
      id = "project-overview",
      source_root = "project",
      path = "docs/project-overview.md",
      required = true,
      priority = 10,
      authority = "project_fact",
      profiles = ["assurance"],
      artifacts = ["tasks"],
      operations = ["context", "workflow-instructions"],
    },
  ],

  artifact_guidance = [
    {
      id = "task-evidence",
      text = "Keep task evidence local and bounded.",
      priority = 20,
      authority = "advisory_guidance",
      profiles = ["assurance"],
      artifacts = ["tasks"],
    },
  ],

  operation_guidance = [
    {
      id = "context-use",
      text = "Treat project guidance as advisory input.",
      priority = 30,
      authority = "advisory_guidance",
      operations = ["context"],
    },
  ],

  non_claims = [
    "a project pointer selects one declared store but does not grant lifecycle authority",
    "a direct reference provides read-only discovery and does not satisfy dependencies, gates, evidence, or requirements",
    "reference indexing does not prove truth, freshness, ownership, implementation, or satisfaction",
    "project configuration does not authorize transitive reference traversal or transport",
    "project facts and advisory guidance do not override generated policy or command authorization",
    "project context checks do not prove truth, secrecy, semantic consistency, agent compliance, or release eligibility",
  ],
}
```

Export after source edits:

```console
cairn config export --kind project --root . --execute
cairn config export --kind project --root . --check
```

Normal commands read `.cairn/project.json` without evaluating Nickel and reject a stale source/projection pair.

## Select and inspect

```console
cairn context --root . --profile assurance --artifact tasks
cairn context --root . --operation context
cairn workflow instructions tasks --change my-change --root .
```

Context references select one UTF-8 file beneath `source_root = project` or `lifecycle`. Safe relative paths are required; absolute paths, traversal, symlinks, globs, URLs, environment expansion, command syntax, invalid encoding, and oversized text are rejected. Reads use directory capabilities, without an ambient fallback.

A missing required file invalidates the selection. A missing optional file stays visible without invalidating it. Empty profile/artifact/operation selector lists match every admitted request in that class. Unknown selectors fail before reading files; repeated selectors are deduplicated. Ordering uses authority, priority, source root, path, and ID.

The read-only result includes selected entries, source status, byte lengths and BLAKE3 hashes, diagnostics, policy/project identities, and local and portable result identities. It does not run declared commands or satisfy a gate.

## MCP and portable output

`cairn_context` accepts `root`, `policy`, `profile`, `artifact`, and `operation`; `cairn_workflow_instructions` adds artifact instructions. Unknown fields and wrong types fail. Both use the CLI's selection core, so entries and guidance identities agree across transports.

The local result can contain declared raw text, bound by `local_result_hash`. `portable_evidence` omits raw text and absolute paths, retaining relative paths, source identities, selectors, authority classes, policy, and project identity. Equivalent inputs produce the same portable identity across safe checkout paths. Admission rejects added `text` or `absolute_path` fields.

Declare only text agents may read. Path, encoding, size, and portable-omission checks do not prove that text is secret-free or safe to disclose. Cairn does not read undeclared files or expand a file into a directory search.

All three guidance collections are optional. Old project projections load with empty declarations, and empty guidance adds no object to existing context/workflow receipts. Valid output establishes selected bytes and deterministic labels, not their truth, agent compliance, implementation correctness, or release eligibility.

## Read one lifecycle section

For exact source retrieval rather than project guidance:

```text
cairn context read --root . --scope accepted --artifact specs \
  --spec SPEC_ID --requirement-id REQUIREMENT_ID
cairn context read --root . --scope active --change CHANGE \
  --artifact tasks --task-id TASK_ID
cairn context read --root . --scope active --change CHANGE \
  --artifact design --heading Context
```

Supply exactly one requirement ID, authored task ID, or heading path (repeat `--heading` for nested headings). Scope is `accepted`, `active`, or `archived`; change scopes require `--change`. `--expected-source-blake3 HASH` rejects stale bytes before disclosure. The equivalent MCP tool is `cairn_context_read`.

These results contain selected lifecycle text, source/selection hashes, constraints, and declared links. Project facts and advisory text remain separate through the returned guidance route. For pages and comparisons, use [incremental observations](incremental-observations.md).
