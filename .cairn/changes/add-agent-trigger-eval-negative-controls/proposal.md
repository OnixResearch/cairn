# Add agent trigger evaluation with negative controls

## Why

`cairn agent-benchmark` answers one question: for a task an agent was told to do, how
many tokens did each correct completion cost? It cannot answer the three questions
that decide whether Cairn's agent guidance is worth loading:

- Does an agent reach for Cairn at the right moment when the prompt does not mention
  it? The current scenario has one scope and one oracle verdict per run; it has no
  notion of what the agent did first.
- Does guidance make an agent write lifecycle artifacts for work that needs none? The
  outcome classes (`completed`, `correctly_blocked`, `false_completion`, `failed`,
  `incomplete`) cannot express "fixed the typo and correctly left `.cairn/` alone".
- Is the behavior caused by the guidance? A `comparison.v1` pair may differ in agent
  configuration and presentation, but its only verdict is a token verdict.

The accepted requirement `cairn.agent_entry_guidance.conformance` already asks for
guidance to be compared "under positive and negative scenario oracles", and the
archived guidance change records that no live host campaign was run. There is no
contract a host could fill in to run one.

Qualifier (`empathic/qualifier` 0.8.0) shows a working shape: unprompted trigger cases
graded by outcome, mandatory "quiet" cases that must pass every repetition, and paired
runs with and without the plugin tracked across releases. This change adapts that shape
to Cairn's offline boundary: hosts run agents and repository-owned oracles; Cairn
admits the saved observations and derives every grade itself.

## What Changes

- Add the input schema `cairn.agent-benchmark.trigger-eval.v1` to
  `contracts/agent-benchmark.ncl`: a versioned suite of cases, declared arms, and one
  wrapped existing run observation per arm, case, and repetition.
- Positive cases declare an expected oracle outcome, a pass threshold, and assertions
  from a closed predicate vocabulary over observed facts: ordered event classes
  (`read_before_edit`, `invoked_before_completion`, `invoked`, `not_invoked`), the
  lifecycle tree difference (`lifecycle_unchanged`), and oracle-checked artifacts
  (`artifact_valid`). No predicate matches a command string.
- Quiet cases are mandatory. A suite must contain the controls `quiet-typo`,
  `quiet-question`, `quiet-explore`, and `no-cairn-repo`. Their assertions are fixed by
  the core: zero `.cairn/` mutations, zero mutating Cairn invocations, and an unchanged
  lifecycle root. Every repetition must pass; no field can lower that.
- Arms are `with_guidance`, `without_guidance`, and optional `interference` arms that
  co-load declared external skills. The report gives per-case passes for each arm
  (`WITH`, `W/OUT`, `Δ`), token totals under the existing accounting rules, and a
  verdict of `passed`, `failed`, or `withheld`.
- Add `cairn agent-benchmark trigger-eval --input FILE [--input FILE]... [--root PATH]
  [--format json|markdown]`. Several inputs with one suite identity render a
  release-tracking matrix, one column per input.
- Add `cairn-policy/agent-trigger-eval.ncl` and its checked projection for bounds, the
  required quiet controls, the minimum repetition count, and non-claims. The existing
  benchmark policy projection keeps its bytes and hash.
- Ship a reference suite, its prompts, and synthetic positive and negative controls
  under `fixtures/agent-benchmark/trigger-eval/`.

## Impact

Current consumers: maintainers of Cairn's generated workflows and agent guidance, and
hosts that can run an agent against a fixture, such as Kiln or a local harness.
Immediate outcome: a host can submit saved runs and learn, per case, whether guidance
changed behavior and whether any quiet control failed.
Durable contribution: a negative control for every future guidance change, and a
matrix that shows regressions across model and tool releases.
Maintenance owner: Cairn verification maintainers for the contract, core, and reference
suite; host owners for run authorization, observation capture, and oracles.

Expected surfaces:

- `contracts/agent-benchmark.ncl` (additive shapes), `cairn-policy/agent-trigger-eval.ncl`,
  `cairn-policy/generated/agent-trigger-eval.json`.
- `crates/cairn-core/src/verified/agent_benchmark/` (a `trigger_eval` module that reuses
  the existing run admission, outcome classification, and checked totals).
- `crates/cairn-cli/src/agent_benchmark.rs`, usage text, and
  `crates/cairn-cli/tests/agent_benchmark.rs`.
- `fixtures/agent-benchmark/trigger-eval/`, `docs/agent-benchmark.md`,
  `docs/agent-efficiency-roadmap.md`, `CHANGELOG.md`, and the
  `agent-benchmark-contracts` flake check.

Compatibility: `input.v1`, `comparison.v1`, both report schemas, the bundled benchmark
policy, and the `validate` and `compare` commands are unchanged. The lifecycle policy
is not touched, so no policy-hash fixture changes.

## Repeatability evidence

- Core tests build each verdict from values: a passing suite, one spurious lifecycle
  write in one quiet repetition, a mutating invocation in `no-cairn-repo`, a positive
  case below its threshold, an agent that claims success while its oracle rejects, an
  ungraded quiet run, cohort drift between arms, indistinguishable arms, and a baseline
  quiet failure.
- Admission controls cover a suite without each mandatory control, a quiet case that
  tries to carry a threshold, an unknown predicate, a command-string field, duplicate
  run identities, a missing repetition, non-contiguous event sequences, an asserted
  artifact with no observation, and every bound.
- CLI controls reuse the existing unsafe-path, oversize, malformed, and linked-file
  cases and add mixed suite identities and duplicate inputs.
- The reference suite's prompts are checked for the absence of the tool name, so the
  maintained cases stay unprompted.
- Shipped example inputs use `representation_replay` and synthetic values. Their
  verdict is `withheld` by construction, and the documentation says so.
- No live agent campaign is part of this change. Any later campaign is a separately
  authorized host run whose saved observations this contract admits.

## Out of Scope

- Running a model, an agent, a tokenizer, or an oracle; network access; reading
  transcripts; or collecting observations from undeclared locations.
- Trusting an agent's own grade, a host-supplied pass or fail flag, or a task checkbox.
- Matching command spelling, arguments, or prompt text.
- A CI gate, lifecycle gate, or release gate that consumes the verdict.
- Statistical confidence, cross-model generalization, or a claim that the reference
  suite covers agent behavior in other repositories.
- Changing token accounting, outcome classification, or cohort rules for the existing
  `validate` and `compare` commands.

## Capability payload

A maintainer who changes agent guidance can hand a host one suite, receive saved runs,
and read one matrix that answers: did the with-guidance arm trigger Cairn where it
should, did every quiet control stay quiet in every repetition, and what did the
guidance add over no guidance in passes and tokens? The measured defect this closes is
recorded in the archived guidance change: no host campaign was run, so the accepted
conformance requirement for positive and negative scenario oracles has no admitted
evidence format.
