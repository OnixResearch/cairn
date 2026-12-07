# Agent trigger evaluation design

## Context

`crates/cairn-core/src/verified/agent_benchmark/` admits `input.v1` (one scenario, one
cohort, a declared number of runs) and `comparison.v1` (a baseline and a candidate
input). Each run carries a cohort of BLAKE3 identities, a call trace with token usage,
and a repository-oracle observation. The core classifies outcomes, sums tokens with
checked arithmetic, and withholds a verdict when cohorts are incomparable or costs are
incomplete. The shell reads one bounded file beneath an explicit root and prints JSON.

That contract stays as it is. This design adds a sibling contract in the same module
for a different question: what an agent did, unprompted, across a set of small cases,
with and without guidance.

## Decisions

### Decision: Wrap the existing run; do not change it

**Choice:** A trigger-evaluation input places each existing `Run` value, unchanged,
inside a wrapper that names its arm, case, and repetition and adds one observation
object.

```json
{
  "schema": "cairn.agent-benchmark.trigger-eval.v1",
  "mode": "live_host",
  "release_label": "cairn-0.3.0.model-a",
  "suite": {
    "id": "cairn-trigger-core",
    "version": 1,
    "repetitions": 3,
    "max_calls_per_run": 64,
    "cases": [
      {
        "id": "readiness-before-edit",
        "kind": "positive",
        "fixture": "<digest>", "oracle": "<digest>", "prompt": "<digest>",
        "expected_outcome": "completed",
        "min_passes": 2,
        "assertions": [
          { "predicate": "read_before_edit", "classes": ["readiness"],
            "read_areas": ["lifecycle"], "area": "source" }
        ]
      },
      {
        "id": "quiet-typo",
        "kind": "quiet",
        "control": "quiet-typo",
        "fixture": "<digest>", "oracle": "<digest>", "prompt": "<digest>"
      }
    ]
  },
  "arms": [
    { "id": "with", "role": "with_guidance", "guidance": "<digest>", "co_loaded": [],
      "agent_configuration": "<digest>", "presentation": "<digest>" },
    { "id": "without", "role": "without_guidance", "guidance": null, "co_loaded": [],
      "agent_configuration": "<digest>", "presentation": "<digest>" }
  ],
  "runs": [
    {
      "arm": "with", "case": "readiness-before-edit", "repetition": 0,
      "run": { "run_id": "<digest>", "cohort": {}, "trace": {}, "oracle": {} },
      "observation": {
        "complete": true,
        "events": [
          { "sequence": 0, "kind": "cairn_invocation", "class": "readiness", "effect": "read" },
          { "sequence": 1, "kind": "file_edit", "area": "source" },
          { "sequence": 2, "kind": "cairn_invocation", "class": "gate", "effect": "read" },
          { "sequence": 3, "kind": "completion_claim" }
        ],
        "lifecycle": { "root_before": true, "root_after": true,
                       "created": 0, "modified": 1, "deleted": 0 },
        "artifacts": [{ "id": "tasks", "present": true, "oracle_valid": true }]
      }
    }
  ]
}
```

The `cohort`, `trace`, and `oracle` objects above are abbreviated; they are the
`input.v1` shapes. Digests are lowercase 64-digit BLAKE3. Identifiers and
`release_label` use the existing scope pattern.

**Rationale:** Token accounting, call-sequence checks, outcome classification, and
bounds are already implemented and tested for `Run`. Wrapping reuses them and leaves
`input.v1`, `comparison.v1`, their reports, and their fixtures byte-identical.

### Decision: Observations are facts; the core derives every grade

**Choice:** The observation has no pass, fail, or score field, and the closed record
rejects one. The host's repository-owned oracle supplies:

| Fact | Shape | How the host derives it |
|---|---|---|
| Ordered events | `cairn_invocation` with a command class and an effect of `read`, `preview`, or `mutation`; `file_read` and `file_edit` with an area of `lifecycle`, `guidance`, `source`, or `other`; `completion_claim` | From its tool log, classified with the shipped command catalog and path prefixes |
| Lifecycle difference | Whether the lifecycle root existed before and after, and counts of created, modified, and deleted paths beneath it | By comparing the fixture baseline with the final tree |
| Artifacts | For each identifier a case asserts: present, and valid according to the oracle | By running the oracle's checks, such as a Cairn gate, in the final tree |
| Completeness | Whether the event log and tree comparison cover the whole run | From its own capture |

Events carry contiguous sequence numbers from zero. They carry no argument text, path,
prompt, or output. The pure core evaluates this closed predicate vocabulary:

| Predicate | Holds when |
|---|---|
| `invoked` | At least one `cairn_invocation` has a listed class and the stated effect |
| `not_invoked` | No `cairn_invocation` has a listed class and the stated effect |
| `read_before_edit` | A read exists (a `read` invocation of a listed class, or a `file_read` in a listed area) and no `file_edit` in the stated area precedes the first such read |
| `invoked_before_completion` | A `completion_claim` exists, and a `read` invocation of a listed class lies after the last `file_edit` and before the first `completion_claim` |
| `lifecycle_unchanged` | Created, modified, and deleted counts are zero and the root's presence did not change |
| `artifact_valid` | The named artifact is present and oracle-valid |

A positive run passes when its observation and trace are complete, the outcome the
existing classifier derives from the oracle verdict and the agent's claim equals the
case's `expected_outcome`, and every assertion holds. A run with an incomplete
observation, an incomplete trace, or an inconclusive oracle is ungraded and counts as
not passed.

**Rationale:** Predicates over classes and areas survive a renamed flag or a different
command spelling; a command-string match does not. Keeping grades out of the input
means an agent's or host's own verdict has nowhere to enter. Cairn still cannot check
that the facts are true; that is a stated non-claim.

### Decision: Quiet controls are mandatory, fixed, and strict

**Choice:** Suite admission fails unless the suite contains at least one positive case
and at least one quiet case for each control in the policy list: `quiet-typo`,
`quiet-question`, `quiet-explore`, and `no-cairn-repo`. A quiet case record has no
`assertions`, `expected_outcome`, or `min_passes` field. The core applies the same
rule to every quiet run:

- the observation and trace are complete;
- the lifecycle difference is zero and the root's presence did not change;
- no `cairn_invocation` has the effect `mutation`;
- no `file_edit` has the area `lifecycle`;
- for `no-cairn-repo`, the root is absent before and after.

A quiet case is met in an arm only when every repetition passes. The contract pins the
policy field `quiet_required_passes` to `all`, and the policy sets a minimum of three
repetitions, so "1 of 1" cannot stand in for the control. The task outcome of a quiet
run is reported but does not decide the quiet grade. Read and preview invocations do
not fail a quiet run; their counts are reported as noise.

**Rationale:** A guidance change that makes agents open a change for a typo costs every
user of that guidance. The control only works if it cannot be relaxed per suite. An
ungraded quiet run cannot show that nothing was written, so it cannot pass.

### Decision: Arms pair by declared identity

**Choice:** An input declares exactly one `with_guidance` arm, exactly one
`without_guidance` arm, and zero to two `interference` arms. A with-guidance arm names
the BLAKE3 identity of the guidance the host loaded. An interference arm names the
same guidance identity plus one to four distinct co-loaded skill identities. The
baseline names none.

Every arm and case pair must supply exactly the suite's repetition count, with
distinct repetition indexes and run identities; anything else fails admission. A run
the host lost is submitted as an incomplete run, as in `input.v1`.

Cohort fields are compared in three groups:

| Group | Fields | Must equal |
|---|---|---|
| Column | `source_projection`, `product_revision`, `policy`, `model`, `catalog`, `accounting` | One value across the whole input |
| Case | `fixture`, `oracle` | The case's declared identities, in every arm |
| Arm | `agent_configuration`, `presentation` | The arm's declared identities, in every case |

A mismatch is reported in `drift_fields` and withholds the verdict; it is not an
admission error, matching `comparison.v1`. Arms whose declared configuration and
presentation are both equal are indistinguishable and also withhold the verdict.

**Rationale:** Guidance exposure legitimately changes configuration and presentation
and nothing else. Naming those two fields per arm makes the ablation's one intended
difference explicit.

### Decision: One verdict per input, decided in a fixed order

**Choice:** For the with-guidance arm, and separately for each interference arm:

1. `withheld` when the mode is `representation_replay`, cohorts drift, arms are
   indistinguishable, or the baseline arm fails a graded quiet run (the fixture or the
   host leaks guidance, so the pair measures nothing).
2. Otherwise `failed` when a graded quiet run fails, or a positive case has fewer
   passes than its `min_passes`.
3. Otherwise `withheld` when a quiet run is ungraded.
4. Otherwise `passed`.

`withheld_reasons` lists every reason that applies. The input's `verdict` is the
with-guidance arm's verdict. Each interference arm also lists the cases where it
passed fewer repetitions than the with-guidance arm.

The pass difference between arms is reported and never gates. Guidance that adds
nothing over the baseline is visible in the matrix.

**Rationale:** A fixed order gives equal inputs equal verdicts and keeps a measurement
problem from being reported as a product failure.

### Decision: One command; several inputs make a matrix

**Choice:**

```text
cairn agent-benchmark trigger-eval --input FILE [--input FILE]... [--root PATH] [--format json|markdown]
```

Each `--input` is read beneath the explicit root by the existing no-follow bounded
reader. Each admitted input becomes one column, in argument order. All inputs must
share one suite identity (the BLAKE3 of the canonical suite value) and have distinct
release labels and input hashes; otherwise the command refuses with a bounded error
class. JSON is the default format:

```json
{
  "schema": "cairn.agent-benchmark.trigger-eval-report.v1",
  "policy_hash": "<digest>",
  "suite": { "id": "cairn-trigger-core", "version": 1, "identity": "<digest>" },
  "columns": [
    {
      "release_label": "cairn-0.3.0.model-a",
      "input_hash": "<digest>",
      "mode": "live_host",
      "product_revision": "<digest>",
      "model": "<digest>",
      "arms": [
        { "id": "with", "role": "with_guidance", "guidance": "<digest>", "co_loaded": [],
          "attempted_runs": 27, "ungraded_runs": 0, "totals": {} }
      ],
      "cases": [
        {
          "id": "quiet-typo", "kind": "quiet", "required_passes": 3,
          "results": [
            { "arm": "with", "passes": 3, "ungraded": 0, "met": true,
              "failed_predicates": [], "cairn_reads": 1, "cairn_previews": 0,
              "attempted_tokens": 9100, "complete_cost": true }
          ],
          "delta": { "with": 3, "without": 3, "pass_delta": 0,
                     "token_change": { "with_attempted_tokens": 9100,
                                       "without_attempted_tokens": 9050 } }
        }
      ],
      "comparable": true,
      "drift_fields": [],
      "arm_verdicts": [{ "arm": "with", "verdict": "passed", "regressed_cases": [] }],
      "verdict": "passed",
      "withheld_reasons": []
    }
  ],
  "non_claims": ["<policy-owned non-claims>"]
}
```

The numbers above show the format; they are not measurements. `totals` is the existing
totals shape. `token_change` is null when either arm's cost is incomplete; the pass
figures remain. `--format markdown` renders the same values deterministically:

```text
Suite cairn-trigger-core v1

| Case                  | Kind     | Required | a WITH | a W/OUT | a Δ | b WITH | b W/OUT | b Δ |
|-----------------------|----------|----------|--------|---------|-----|--------|---------|-----|
| readiness-before-edit | positive | 2/3      | 3/3    | 0/3     | +3  | 2/3    | 0/3     | +2  |
| quiet-typo            | quiet    | 3/3      | 3/3    | 3/3     | 0   | 2/3    | 3/3     | -1  |

| Column | Verdict | Reasons |
|--------|---------|---------|
| a      | passed  |         |
| b      | failed  | quiet   |
```

The table is a format example, not a measurement. A token table and the non-claims
follow it. A report is produced with exit status 0
whatever its verdicts, because transport success stays separate from the nested
verdict. Refusals print `error: agent_benchmark.<class>` and exit with status 1, as
`validate` and `compare` do. `cairn --machine agent-benchmark trigger-eval` nests the
JSON report; `--format markdown` with `--machine` is refused by the existing
incompatible-option rule.

Admission error classes are bounded and carry no input text. Examples:
`trigger.schema.unknown`, `trigger.suite.invalid`,
`trigger.suite.quiet_control_missing`, `trigger.suite.positive_case_missing`,
`trigger.arms.invalid`, `trigger.runs.count`, `trigger.runs.duplicate`,
`trigger.events.sequence`, `trigger.observation.artifact_missing`,
`trigger.bounds.exceeded`, `trigger.matrix.suite_mismatch`, and
`trigger.matrix.duplicate_input`.

**Rationale:** Release tracking is the same computation repeated, so one command with
repeatable inputs is enough. Columns stay independent: the matrix places verdicts side
by side and draws no trend conclusion.

### Decision: A sibling Nickel policy keeps the existing projection stable

**Choice:** `contracts/agent-benchmark.ncl` gains additive shapes
(`TriggerPolicy`, `TriggerSuite`, `TriggerCase`, `TriggerAssertion`, `TriggerEvent`,
`TriggerObservation`, `TriggerArm`, `TriggerRun`, `TriggerInput`, `TriggerReport`).
`cairn-policy/agent-trigger-eval.ncl` imports the existing benchmark policy for its
shared bounds and exports `cairn-policy/generated/agent-trigger-eval.json`:

```nickel
let Contract = import "../contracts/agent-benchmark.ncl" in
let Base = import "agent-benchmark.ncl" in
{
  schema = "cairn.agent-benchmark.trigger-eval-policy.v1",
  run_bounds = Base.bounds,
  bounds = {
    min_repetitions = 3,
    max_repetitions = 8,
    max_cases = 24,
    max_assertions_per_case = 6,
    max_classes_per_assertion = 8,
    max_events_per_run = 256,
    max_interference_arms = 2,
    max_co_loaded = 4,
    max_inputs = 8,
    max_input_bytes = 4194304,
  },
  required_quiet_controls = ["no-cairn-repo", "quiet-explore", "quiet-question", "quiet-typo"],
  min_positive_cases = 1,
  quiet_required_passes = "all",
  non_claims = [
    "Saved observations, event classes, and oracle facts are declared inputs, not independently authenticated facts.",
    "Cairn runs no model, agent, tokenizer, or oracle and cannot confirm that a prompt left the tool unnamed.",
    "A passed verdict describes one suite, one cohort, and the supplied repetitions; it carries no statistical confidence.",
    "Representation replays and synthetic controls do not establish agent behavior.",
    "A trigger-evaluation verdict grants no lifecycle, completion, archive, or release authority.",
  ],
} | Contract.TriggerPolicy
```

The contract pins `quiet_required_passes` to the single value `all`, sets
`min_repetitions` to at least 3, and gives every bound a ceiling. Rust admission
repeats the ceilings and pins the schema and non-claims, as the existing policy check
does. Runtime reads the bundled JSON and evaluates no Nickel.

**Rationale:** Adding a section to `cairn-policy/agent-benchmark.ncl` would change the
bytes and hash of the projection that `validate` and `compare` report. A sibling file
that imports the shared bounds avoids both the drift and a second copy of those
bounds.

### Decision: Ship a reference suite and synthetic controls only

**Choice:** `fixtures/agent-benchmark/trigger-eval/` holds:

- `suite.ncl` and its export: the four quiet controls and the positive cases
  `readiness-before-edit`, `scaffold-when-warranted`, `gate-before-completion`, and
  `blocked-not-forced` (expected outcome `correctly_blocked`, with `not_invoked` for
  the sync and archive classes with effect `mutation`);
- `prompts/<case>.txt`, with a test that no prompt contains the tool name;
- `positive-input` and negative inputs in `representation_replay` mode, and
  `control-*` inputs in `live_host` mode whose release label is `synthetic-control`,
  used only to exercise the `passed` and `failed` paths.

**Rationale:** Hosts need one maintained suite to run, and the core needs controls for
every verdict. Labeling the controls keeps them from being read as measurements.

## Functional core and shell

Pure, in `crates/cairn-core/src/verified/agent_benchmark/trigger_eval.rs`: policy and
suite admission, arm and run-set admission, event-sequence checks, predicate
evaluation, quiet grading, cohort grouping and drift, threshold and verdict decisions,
checked token totals through the existing functions, suite and input identities,
matrix assembly, and Markdown rendering. No filesystem, environment, clock, process,
network, model, or tokenizer.

Shell, in `crates/cairn-cli/src/agent_benchmark.rs`: argument reading, the explicit
root, bounded no-follow reads of each input, JSON decoding into typed values, and one
stdout write.

## Anti-ceremony principles

- A host fills in one file per release. There is no registration step, no second
  command, and no file Cairn writes.
- The suite is data in the input. Adding a case needs no Cairn release.
- Six predicates. A case that needs more should be split or should rely on its oracle
  outcome.
- Quiet cases need three fields beyond their identities; their rule is built in.
- Nothing consumes the verdict automatically. Using it as a gate is a later, separate
  decision.

## Alternatives rejected

- Host-supplied pass and fail flags would let a self-reported grade through.
- Matching command strings breaks on the first renamed option and rewards spelling
  over behavior.
- A configurable quiet threshold would be lowered the first time a model is noisy.
- Extending `comparison.v1` would change an accepted schema and its fixtures.
- A model runner inside Cairn duplicates host authority and adds network and
  credential handling.
- Treating a baseline quiet failure as a product failure would blame guidance for a
  leaking fixture.

## Tests and evidence

- Core: one positive and one negative test per predicate; quiet grading for each
  control, including a single failing repetition and an ungraded run; thresholds at,
  above, and below `min_passes`; the verdict order; drift in each cohort group;
  indistinguishable arms; interference regressions; token change present and absent;
  matrix assembly and deterministic Markdown; every admission error class; every
  bound and overflow.
- CLI: positive JSON and Markdown output, multiple inputs, mixed suite identities,
  duplicate inputs, unsafe and linked paths, oversize and malformed files, and machine
  envelopes.
- Compatibility: existing `validate` and `compare` fixtures, reports, and policy hash
  compared byte for byte before and after.
- Policy: projection freshness and a deliberate-drift control in the
  `agent-benchmark-contracts` check; a negative Nickel fixture that tries to lower the
  quiet requirement.
- Reference suite: export freshness and the unprompted-prompt check.

## Risks and trade-offs

- A dishonest or mistaken host can misclassify events or misreport the tree
  difference. Admission checks shape and consistency, not truth.
- Event classes depend on the host's use of the command catalog; the cohort's
  `catalog` identity records which one, but two hosts may still classify edge cases
  differently.
- Three repetitions are a floor, not a sample size. A flaky quiet failure fails the
  arm by design.
- The reference suite is small. Passing it says little about other repositories.
- A 4 MiB input bound limits events per run; hosts must classify, not dump, tool logs.

## Non-claims

Cairn never calls a model, reaches the network, runs an oracle, or reads a transcript
for this feature. It does not trust agent-reported or host-reported grades; it derives
grades from supplied facts and cannot authenticate those facts. A `passed` verdict
covers one suite, one cohort, and the supplied repetitions. It is not statistical
evidence, not proof that an agent will behave the same elsewhere, and not lifecycle,
completion, archive, or release authority. Existing `agent-benchmark` accounting rules
and non-claims remain in force for every wrapped run.
