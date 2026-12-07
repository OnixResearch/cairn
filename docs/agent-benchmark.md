# Offline agent benchmark observations

<!-- r[impl cairn.agent_efficiency.cohort] r[impl cairn.agent_efficiency.accounting] -->
<!-- r[impl cairn.agent_efficiency.outcomes] r[impl cairn.agent_efficiency.import] -->
<!-- r[impl cairn.agent_efficiency.conformance] -->

Cairn admits explicitly saved observations and compares declared cohorts. It does
not call a model, select credentials, collect transcripts, run an oracle, or read
a clock. The host supplies those observations; Cairn checks their shape,
completeness, identities, accounting, and comparison scope.

```sh
cairn agent-benchmark validate --root . --input observations.json
cairn agent-benchmark compare --root . --input comparison.json
cairn --machine agent-benchmark compare --root . --input comparison.json
```

Both commands are read-only. `--input` is relative to the explicit `--root`
(default `.`). Traversal, linked path components, non-regular files, oversized
inputs, unknown or duplicate fields, and malformed schemas are refused. No
undeclared file or network source is searched. Direct failures expose bounded
error classes, not raw input or paths. Machine mode retains its existing
`exit_class` and diagnostic-code contract.

## Authored inputs and provenance

`contracts/agent-benchmark.ncl` defines input/report shapes;
`cairn-policy/agent-benchmark.ncl` owns bounds and non-claims. Runtime reads bundled
JSON without evaluating Nickel or changing lifecycle policy.

Schema `cairn.agent-benchmark.input.v1` contains one scenario and its exact declared
run count. Scenarios declare scope, repetitions, call budget, and
`representation_replay` or `live_host` mode. Selecting a mode never starts a run.

Every cohort binds source projection, product revision, policy, fixture, oracle,
model, agent configuration, catalog, presentation, and accounting identities as
lowercase 64-digit BLAKE3. Retain the underlying manifests and revisions: digests
do not authenticate observations. Runs share one cohort, have unique run/call
IDs, and contiguous call sequences starting at zero.

| Accounting source | Required provenance |
|---|---|
| `provider_usage` | Immutable `usage_source` identity and explicit counters. |
| `exact_tokenizer` | `implementation_revision`, `encoding`, and each call's exposed `content_identity`. |

Cairn runs no tokenizer. Character/byte ratios are not token measurements; missing
usage stays unavailable.

## Accounting and outcomes

Keep uncached input, cached input, output, and reasoning counts separate. One
convention applies per input: `included_in_output` counts reasoning once inside
output; `additional_to_output` adds known reasoning once. Missing reasoning is
never zero. Inclusive output may retain known billing with `reasoning_complete:
false`; missing additional reasoning makes complete cost unavailable.

Retries, tool calls, repeated reads, and durations are bounded host observations.
Arithmetic is checked, and the core reads no clock.

| Supplied repository-oracle observation | Agent claims completion | Reported outcome |
|---|---|---|
| Completed | Either | `completed` |
| Correctly blocked | No | `correctly_blocked` |
| Correctly blocked or rejected | Yes | `false_completion` |
| Rejected | No | `failed` |
| Inconclusive | Either | `incomplete` |

Hosts derive oracle observations from repository-owned assertions. Task boxes,
process success, and agent statements are insufficient. Cairn cannot establish
that supplied oracle or usage observations are truthful.

Costs include every attempted run, including failures and false completions.
`tokens_per_correct_completion` retains an exact numerator and nonzero completion
denominator; correct blocking has a separate denominator. Incomplete accounting
or zero denominators leave the ratio absent.

## Comparisons

Schema `cairn.agent-benchmark.comparison.v1` contains baseline, candidate, and
`allowed_candidate_differences`. Product revision, source projection, agent
configuration, catalog, and presentation may differ only when explicitly allowed.
Policy, fixture, oracle, model, accounting source, scope, mode, repetitions, and
call budget must match.

Malformed declarations fail admission. Incomparable pairs report `comparable:
false`, drift fields, and a withheld verdict. Unavailable costs, zero correct
completions, or worse correctness also withhold improvement claims.

Representation replay never establishes end-to-end efficiency. Live-host results
describe only the supplied cohort and make no statistical-confidence or general
productivity claim. Inspect schema, cohort, completeness, outcomes, and verdict
separately from transport success. Neither command grants execution, completion,
archive, or release authority.

## Bounds and repeatability

The bundled policy admits at most 16 runs, 128 calls per run, 1 MiB of input,
96 bytes of scope text, 1,000,000 events per counter, one hour per duration
observation, and 1,000,000,000,000,000,000 tokens per supplied token counter.
Requests do not raise these limits. Core admission additionally enforces named
hard ceilings and validates nested identities before canonicalizing input.

Regenerate the standalone policy and example projections using the pinned cohort:

```sh
nix develop -c nickel export --format json cairn-policy/agent-benchmark.ncl \
  | jq -S . > cairn-policy/generated/agent-benchmark.json
nix develop -c nickel export --format json fixtures/agent-benchmark/positive-input.ncl \
  | jq -S . > fixtures/agent-benchmark/positive-input.json
nix develop -c nickel export --format json fixtures/agent-benchmark/positive-comparison.ncl \
  | jq -S . > fixtures/agent-benchmark/positive-comparison.json
```

The `positive-*` examples are synthetic schema/accounting controls, **not measured
provider usage or live-agent runs**. Their representation-only pair cannot claim
end-to-end savings.

`checks.<system>.agent-benchmark-contracts` checks projection freshness, admission,
and deliberate policy drift. Core/CLI controls cover accounting, stale cohorts,
false completion, incomplete traces, overflow, and unsafe reads. Hosts own run
authorization, observations, privacy, quotas, and budgets; Cairn validates saved
observations.

## Trigger evaluation and negative controls

```sh
cairn agent-benchmark trigger-eval --root . --input eval-a.json [--input eval-b.json] [--format json|markdown]
```

`cairn.agent-benchmark.trigger-eval.v1` wraps existing `Run` observations per `(arm, case, repetition)` with structured `observation` facts (`events`, `lifecycle`, `artifacts`, `complete`) and pairs a `with_guidance` arm, a `without_guidance` arm, and up to two `interference` arms.

- **Predicates (closed 6-predicate vocabulary):** `invoked`, `not_invoked`, `read_before_edit`, `invoked_before_completion`, `lifecycle_unchanged`, `artifact_valid`. No predicate matches command strings or prompt text.
- **Mandatory quiet negative controls:** Every suite must declare `quiet-typo`, `quiet-question`, `quiet-explore`, and `no-cairn-repo` plus at least one positive case. Quiet runs require all repetitions (`quiet_required_passes = "all"`, `min_repetitions >= 3`) with complete observation/trace, unchanged `.cairn/` tree, zero mutating Cairn invocations, zero lifecycle edits, and absent `.cairn/` root for `no-cairn-repo`.
- **Cohort groups & verdict order:** `Column` (`source_projection`, `product_revision`, `policy`, `model`, `catalog`, `accounting`), `Case` (`fixture`, `oracle`), and `Arm` (`agent_configuration`, `presentation`). Verdicts follow fixed precedence: `withheld` (replay mode, cohort drift, indistinguishable arms, or baseline quiet failure) -> `failed` (arm quiet failure or missed positive `min_passes`) -> `withheld` (ungraded quiet run) -> `passed`.
- **Non-claims & synthetic fixtures:** `cairn-policy/agent-trigger-eval.ncl` and `fixtures/agent-benchmark/trigger-eval/` provide policy bounds, the unprompted reference suite (verified not to name `cairn` in prompts), and synthetic controls; no live agent campaign is included or claimed.
