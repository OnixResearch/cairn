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
