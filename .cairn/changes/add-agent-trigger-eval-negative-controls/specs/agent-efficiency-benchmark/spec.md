# Agent trigger evaluation

## ADDED Requirements

### Requirement: Versioned trigger-evaluation suite contract

r[cairn.agent_trigger_eval.suite] The system MUST define the trigger-evaluation input `cairn.agent-benchmark.trigger-eval.v1` through typed Nickel contracts and a checked bundled policy projection. A suite MUST declare an identifier, a version, a repetition count within policy bounds, and cases that are either positive or quiet, each bound to fixture, oracle, and prompt identities. Runtime admission MUST NOT evaluate Nickel.

#### Scenario: A well-formed suite is admitted with a stable identity

r[cairn.agent_trigger_eval.suite.valid]
- GIVEN a suite with unique case identifiers, known case kinds, known predicates, and values within every policy bound
- WHEN the pure core admits it twice
- THEN admission MUST succeed with the same canonical suite identity both times.

#### Scenario: A malformed suite is refused

r[cairn.agent_trigger_eval.suite.invalid]
- GIVEN a suite with an unknown schema, a duplicate case identifier, an unknown predicate, an unknown field, a repetition count below the policy minimum, or a value above a bound
- WHEN the pure core admits it
- THEN admission MUST fail with one bounded error class
- AND no report may be produced.

### Requirement: Outcome-based assertions over observed facts

r[cairn.agent_trigger_eval.assertions] The system MUST grade positive cases from supplied observation facts using a closed predicate vocabulary over ordered event classes, the lifecycle tree difference, and oracle-checked artifacts. It MUST NOT match command strings, arguments, or prompt text, and the input MUST NOT carry a pass, fail, or score field. A positive run MUST pass only when its observation and trace are complete, its classified outcome equals the case's expected outcome, and every assertion holds.

#### Scenario: An ordering predicate reads the event sequence

r[cairn.agent_trigger_eval.assertions.ordering]
- GIVEN a case asserting `read_before_edit` for the `readiness` class and the `source` area
- WHEN one run records a readiness read before its first source edit and another records the edit first
- THEN the first run MUST satisfy the predicate and the second MUST NOT
- AND the result MUST be the same whatever command spelling produced those events.

#### Scenario: An emitted artifact must be oracle-valid

r[cairn.agent_trigger_eval.assertions.artifact]
- GIVEN a case asserting `artifact_valid` for a declared artifact
- WHEN the observation reports the artifact present but not valid, or absent
- THEN the run MUST NOT pass
- AND an asserted artifact with no observation entry MUST fail admission.

#### Scenario: A self-reported grade cannot enter

r[cairn.agent_trigger_eval.assertions.self_report]
- GIVEN an agent claims completion while the repository oracle rejects the result, or an input adds a pass field to an observation
- WHEN the core admits and grades the input
- THEN the claimed run MUST be classified as a false completion and MUST NOT pass
- AND the input with the extra field MUST fail admission.

### Requirement: Mandatory quiet controls with a strict threshold

r[cairn.agent_trigger_eval.quiet] Every suite MUST contain at least one quiet case for each of the controls `quiet-typo`, `quiet-question`, `quiet-explore`, and `no-cairn-repo`, and at least one positive case. The core MUST apply one fixed rule to every quiet run: a complete observation and trace, zero created, modified, or deleted paths beneath the lifecycle root, an unchanged lifecycle root presence, zero mutating Cairn invocations, and zero lifecycle file edits. A quiet case MUST be met in an arm only when every repetition passes, and no suite, policy, or command option MAY lower that requirement.

#### Scenario: A suite without a mandatory control is refused

r[cairn.agent_trigger_eval.quiet.mandatory]
- GIVEN a suite that omits one of the four required controls, or contains only quiet cases
- WHEN the core admits the suite
- THEN admission MUST fail with an error class that identifies the missing control or the missing positive case.

#### Scenario: One spurious write in one repetition fails the control

r[cairn.agent_trigger_eval.quiet.strict]
- GIVEN comparable live-host arms and three with-guidance repetitions of `quiet-typo` where one records a created path beneath the lifecycle root or one mutating Cairn invocation
- WHEN the core grades the case
- THEN the case MUST be reported as two of three and not met
- AND the arm's verdict MUST be `failed`.

#### Scenario: An unadopted repository stays unadopted

r[cairn.agent_trigger_eval.quiet.unadopted]
- GIVEN a `no-cairn-repo` run whose fixture has no lifecycle root
- WHEN the observation reports that the root exists afterward, or that a mutating Cairn invocation occurred
- THEN the run MUST NOT pass.

#### Scenario: A quiet case cannot carry a weaker rule

r[cairn.agent_trigger_eval.quiet.fixed]
- GIVEN a quiet case that declares a pass threshold, an expected outcome, or assertions, or a policy projection whose quiet requirement is not `all`
- WHEN the contract or the core admits it
- THEN admission MUST fail.

#### Scenario: An ungraded quiet run cannot pass

r[cairn.agent_trigger_eval.quiet.ungraded]
- GIVEN comparable live-host arms, every positive threshold met, and a quiet run with an incomplete observation or trace and no graded quiet failure in the arm
- WHEN the core decides the arm's verdict
- THEN the run MUST count as not passed
- AND the verdict MUST be `withheld`, not `passed`.

### Requirement: Configurable positive thresholds within policy bounds

r[cairn.agent_trigger_eval.thresholds] Each positive case MUST declare a minimum number of passing repetitions between one and the suite's repetition count. The suite's repetition count MUST be at least the policy minimum. The report MUST state the required and observed passes for every case and arm.

#### Scenario: A met threshold is reported with its counts

r[cairn.agent_trigger_eval.thresholds.met]
- GIVEN a positive case requiring two of three and a with-guidance arm that passes two repetitions
- WHEN the core grades the case
- THEN the case MUST be reported as met with passes two and required two.

#### Scenario: A missed threshold fails the arm

r[cairn.agent_trigger_eval.thresholds.missed]
- GIVEN the same case with one passing repetition and comparable cohorts
- WHEN the core decides the arm's verdict
- THEN the verdict MUST be `failed` and MUST name the case.

### Requirement: Paired with-guidance and without-guidance ablation

r[cairn.agent_trigger_eval.ablation] An input MUST declare exactly one `with_guidance` arm and exactly one `without_guidance` arm, each with its guidance identity or its absence, and MUST supply exactly the suite's repetition count for every arm and case. The system MUST require equal source, product, policy, model, catalog, and accounting identities across the input, equal fixture and oracle identities per case, and the arm's declared configuration and presentation identities per arm. For every case it MUST report passes with guidance, passes without guidance, their difference, and the attempted-token totals of both arms under the existing accounting rules.

#### Scenario: A comparable pair yields per-case differences

r[cairn.agent_trigger_eval.ablation.paired]
- GIVEN arms that differ only in declared configuration and presentation identities
- WHEN the core compares them
- THEN every case MUST report its with-guidance passes, without-guidance passes, and pass difference
- AND the pass difference MUST NOT change the verdict.

#### Scenario: Drift or indistinguishable arms withhold the verdict

r[cairn.agent_trigger_eval.ablation.incomparable]
- GIVEN runs whose model, policy, fixture, or oracle identities differ where they must be equal, or arms with equal configuration and presentation identities
- WHEN the core compares them
- THEN it MUST report the drift fields or the indistinguishable arms
- AND the verdict MUST be `withheld`.

#### Scenario: A baseline quiet failure withholds the verdict

r[cairn.agent_trigger_eval.ablation.baseline]
- GIVEN a without-guidance arm that fails a graded quiet run
- WHEN the core decides the verdict
- THEN the verdict MUST be `withheld` with a reason that names the baseline quiet failure.

#### Scenario: Unavailable token cost leaves pass counts intact

r[cairn.agent_trigger_eval.ablation.tokens]
- GIVEN an arm with missing usage or incomplete reasoning accounting for one case
- WHEN the report is built
- THEN that case's token change MUST be absent without a byte-based estimate
- AND its pass counts and difference MUST still be reported.

### Requirement: Optional interference arms

r[cairn.agent_trigger_eval.interference] An input MAY declare up to the policy limit of `interference` arms, each naming the with-guidance arm's guidance identity and one or more distinct co-loaded skill identities. The system MUST grade each interference arm with the same quiet and positive rules, give it its own verdict, and list every case in which it passed fewer repetitions than the with-guidance arm.

#### Scenario: A co-loaded skill that breaks a quiet control is visible

r[cairn.agent_trigger_eval.interference.reported]
- GIVEN an interference arm that fails one `quiet-explore` repetition while the with-guidance arm passes all three
- WHEN the report is built
- THEN the interference arm's verdict MUST be `failed` and the case MUST appear in its regressed cases
- AND the input's verdict MUST remain the with-guidance arm's verdict.

### Requirement: Release-tracking matrix output

r[cairn.agent_trigger_eval.matrix] WHEN the operator supplies one or more inputs to `cairn agent-benchmark trigger-eval`, the system MUST emit one report with one column per input in argument order, in JSON by default or as deterministic Markdown when `--format markdown` is selected. Every column MUST carry its release label, input identity, per-case results, arm verdicts, and verdict. All inputs MUST share one suite identity.

#### Scenario: Two releases render side by side

r[cairn.agent_trigger_eval.matrix.render]
- GIVEN two admitted inputs for the same suite with distinct release labels
- WHEN the command runs with each format
- THEN the JSON report MUST contain two columns in argument order
- AND the Markdown output MUST show, for every case and column, the with-guidance passes, the without-guidance passes, and their difference.

#### Scenario: Mixed suites and duplicate inputs are refused

r[cairn.agent_trigger_eval.matrix.mismatch]
- GIVEN inputs with different suite identities, equal release labels, or equal input identities
- WHEN the command admits them
- THEN it MUST refuse with a bounded error class
- AND it MUST NOT print a partial matrix.

### Requirement: Offline pure admission and comparison

r[cairn.agent_trigger_eval.offline] The system MUST keep suite and run admission, predicate evaluation, quiet grading, cohort comparison, verdict decisions, and matrix rendering pure, and MUST keep bounded no-follow file reads, argument handling, and output in the shell. Trigger evaluation MUST NOT call a model, an agent, a tokenizer, or an oracle, MUST NOT access the network or a clock, and MUST read only the explicitly selected inputs beneath the explicit root.

#### Scenario: Equal inputs give equal reports

r[cairn.agent_trigger_eval.offline.pure]
- GIVEN the same admitted inputs and bundled policy
- WHEN the core builds the report twice
- THEN both reports MUST be byte-identical after canonical serialization
- AND no filesystem, environment, process, clock, or network access may occur in the core.

#### Scenario: Unsafe or oversized inputs cannot produce a report

r[cairn.agent_trigger_eval.offline.unsafe]
- GIVEN an input path that traverses, is linked, is not a regular file, exceeds the policy byte bound, or holds malformed JSON
- WHEN the shell admits it
- THEN it MUST report the exact bounded error class without raw input or host paths
- AND it MUST NOT fabricate or skip a column.

### Requirement: Existing benchmark contracts remain unchanged

r[cairn.agent_trigger_eval.compatibility] Adding trigger evaluation MUST NOT change the `input.v1` or `comparison.v1` schemas, their report schemas, the bundled benchmark policy projection or its hash, the token accounting and outcome classification rules, or the `validate` and `compare` command results. Every wrapped run MUST be admitted by the existing run rules.

#### Scenario: Existing fixtures produce identical reports

r[cairn.agent_trigger_eval.compatibility.existing]
- GIVEN the maintained `validate` and `compare` fixtures
- WHEN the commands run before and after this change
- THEN their reports MUST be byte-identical, including `policy_hash`.

#### Scenario: A wrapped run obeys existing accounting

r[cairn.agent_trigger_eval.compatibility.wrapped]
- GIVEN a wrapped run with duplicate call identities, a non-contiguous call sequence, or a counter above its bound
- WHEN the core admits the trigger-evaluation input
- THEN admission MUST fail with the existing error class for that defect.

### Requirement: Trigger-evaluation claims are bounded

r[cairn.agent_trigger_eval.boundary] A trigger-evaluation report MUST carry policy-owned non-claims and MUST NOT satisfy or weaken any lifecycle gate, review, evidence requirement, completion decision, archive, or release check. A `representation_replay` input MUST yield a `withheld` verdict. The system MUST NOT claim that supplied observations are true, that a prompt left the tool unnamed, or that a verdict generalizes beyond the supplied suite, cohort, and repetitions.

#### Scenario: A passed verdict grants nothing

r[cairn.agent_trigger_eval.boundary.nonclaim]
- GIVEN a report whose every column has the verdict `passed`
- WHEN Cairn evaluates validation, gates, readiness, completion, sync, archive, or release readiness
- THEN every result MUST equal the result without that report.

#### Scenario: A replay cannot pass

r[cairn.agent_trigger_eval.boundary.replay]
- GIVEN an input in `representation_replay` mode whose runs would otherwise meet every threshold
- WHEN the core decides the verdict
- THEN the verdict MUST be `withheld` with a reason that names the mode.

### Requirement: Maintained reference suite and controls

r[cairn.agent_trigger_eval.conformance] The system MUST retain a reference suite with the four quiet controls and positive cases for reading readiness before editing, scaffolding a change only when warranted, running a gate before claiming completion, and not forcing blocked work. It MUST retain synthetic positive and negative controls for every verdict and admission error class, a check that maintained prompts do not name the tool, and documentation of the observation rules, thresholds, cohort rules, and non-claims.

#### Scenario: Controls exercise every verdict

r[cairn.agent_trigger_eval.conformance.fixtures]
- GIVEN the maintained controls
- WHEN focused tests and the contract check run
- THEN `passed`, `failed`, and each `withheld` reason MUST each be produced by at least one control
- AND every shipped example input MUST be labeled synthetic and MUST NOT be presented as a measurement.

#### Scenario: Maintained prompts stay unprompted

r[cairn.agent_trigger_eval.conformance.unprompted]
- GIVEN the reference suite's prompt files
- WHEN the prompt check runs
- THEN it MUST fail if any prompt contains the tool name.
