# Standalone AGENTS-CLI 0.1 projection: intentionally not merged into lifecycle policy.
let Contract = import "../contracts/agents-cli.ncl" in
{
  schema = "cairn.agents-cli.policy.v1",
  convention = "agents-cli/0.1",
  required_topics = [
    "concepts",
    "conventions",
    "gate",
    "machine-mode",
    "observe",
    "pitfalls",
    "readiness",
    "traceability",
    "workflows",
  ],
  required_orientation_sections = [
    "What Cairn is",
    "When to use Cairn",
    "When not to use Cairn",
    "Invariants",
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
    candidates = [
      "AGENTS.md",
      "CLAUDE.md",
      "GEMINI.md",
      ".cursorrules",
      ".github/copilot-instructions.md",
    ],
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
