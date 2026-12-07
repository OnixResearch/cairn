# CLI machine contract

Use machine mode when an agent or script needs a stable transport envelope:

```text
cairn --machine <command> [args]
```

The default CLI does not use this envelope. MCP keeps its JSON-RPC framing.

## Envelope

A controlled invocation writes one JSON object to stdout.

```json
{
  "schema_version": "cairn.cli-machine.v1",
  "ok": true,
  "command": "status",
  "exit_class": "success",
  "result": {},
  "diagnostics": [],
  "non_claims": []
}
```

The envelope always has these fields:

- `schema_version` identifies the transport schema.
- `ok` reports transport completion only.
- `command` identifies the admitted command.
- `exit_class` gives the stable process class.
- `result` contains the unchanged command result. It is `null` after a controlled transport failure.
- `diagnostics` contains sorted, policy-owned diagnostic values.
- `non_claims` states the policy-owned evidence boundary.

A diagnostic has `code`, `severity`, `message`, and `target`. It can also have `fix`.

Use `code` and `exit_class` for decisions. Do not parse `message` text.

## Results and process status

`ok` reports transport completion. A result with `valid: false`, `blocked: true`,
or another failing verdict can still have `ok: true`. Inspect the nested result
and the process status; JSON output does not convert a nonzero status to success.

For example, an abridged result can be:

```json
{"ok": true, "result": {"valid": false, "verdict": "FAIL"}}
```

A wrapper that previously treated `ok` as “work complete” must also inspect the
command's nested verdict. See [completion handling](authoritative-agent-completion.md).

The generated policy owns the numeric statuses for `success`,
`invalid_arguments`, `not_found`, `policy_error`, `blocked`, and `internal_error`.

## Argument admission

Cairn admits only each command's documented options and positional grammar. Unknown options, missing or empty option values, duplicate single-use options, and unexpected positional arguments fail before command planning or mutation.

## Controlled failures

Controlled failures during argument admission, dispatch, policy/root/path
selection, planning, output capture, or serialization return `ok: false`,
`result: null`, sorted diagnostics, and a nonzero status. Stderr stays empty;
child stderr is not copied into the envelope.

An invalid machine policy cannot define its own failure envelope. It produces
no JSON and writes only `error: cairn.cli.policy_error` to stderr.

## Compatibility

The machine shell runs the same Cairn command through a bounded child-process boundary.

It parses one default JSON result and nests that value without modification. Cairn does not recalculate nested receipt hashes.

Human help, MCP, interactive output, and alternate formats are incompatible with
machine mode. Otherwise, commands that default to one JSON result are admissible,
including `source-review`, `adoption`, `check-evidence`, `verification-impact`,
and `setup`.

For traceability coverage, include `--json` in a machine invocation.

For embedded agent orientation, `cairn --machine agents [topic]` nests the `cairn.agents.page.v1` page object in `result` (selecting JSON automatically; `--format markdown` and `--list` are refused as `cairn.cli.incompatible_option`). Unknown topics or invalid arguments return `ok: false`, `exit_class: "invalid_arguments"`, `cairn.cli.invocation_preparation_failed`, empty stderr, and exit status `2`. If an older binary lacks `agents`, handle `cairn.cli.unknown_command` cleanly.

These examples are incompatible:

```text
cairn --machine mcp
cairn --machine view graph --format mermaid
cairn --machine view graph --interactive
cairn --machine policy export
cairn --machine traceability coverage
cairn --machine source-review signing-request --raw
```

The default forms keep their existing stdout, stderr, fields, and framing.

## Privacy

Diagnostics use fixed policy messages and bounded targets. They omit raw errors,
environment values, usernames, credentials, file contents, backtraces, and process
output. Unrecognized commands use the label `unknown`. Nested receipts retain
their existing privacy rules.

## Agent handling

Use this sequence:

1. Run Cairn with an external timeout and signal supervisor.
2. Read stdout as one JSON object.
3. Check `schema_version` before other fields.
4. Use `ok`, `exit_class`, and diagnostic `code` values for transport decisions.
5. If `result` is present, inspect its lifecycle verdict separately.
6. Preserve and inspect the process status.
7. Treat missing output as a host or pre-boundary failure.

Do not infer success from JSON presence alone. Do not infer lifecycle validity from `ok`.

## Claim boundary

An envelope records one typed outcome at Cairn's controlled output boundary. It
does not establish nested evidence truth, command correctness, mutation safety,
process reliability, or host integrity.

It does not prove lifecycle readiness or release eligibility.

No envelope is guaranteed after host termination, process kill, memory exhaustion,
a pre-boundary panic, broken stdout, or failure before Cairn starts. External
supervisors own timeouts, signals, and missing-output handling.

<!--
r[verify cairn.cli_machine_contract.docs.complete]
r[verify cairn.cli_machine_contract.boundary.host]
r[verify cairn.cli_machine_contract.boundary.nonclaim]
-->
