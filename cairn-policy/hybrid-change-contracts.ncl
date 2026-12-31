# Typed Nickel contracts for Cairn hybrid authoring (`change.ncl` and `spec.ncl`).
# Structured lifecycle state lives in Nickel; narrative prose lives in sibling
# `.adoc` (first-class AsciiDoc) or `.md` files linked via `prose_doc`.

let NonEmptyString = std.contract.from_predicate (fun value =>
  std.is_string value && std.string.length value > 0
) in

let StableId = std.contract.from_predicate (fun value =>
  std.is_string value && std.string.is_match "^[A-Za-z0-9_.-]+$" value
) in

let Strength = std.contract.from_predicate (fun value =>
  std.is_string value && (value == "MUST" || value == "SHALL" || value == "SHOULD" || value == "MAY")
) in

let CoverageClass = std.contract.from_predicate (fun value =>
  std.is_string value
  && (
    value == "positive"
    || value == "negative"
    || value == "malformed-input"
    || value == "boundary"
    || value == "regression"
  )
) in

let TaskStatus = std.contract.from_predicate (fun value =>
  std.is_string value
  && (
    value == "todo"
    || value == "in_progress"
    || value == "done"
    || value == "blocked"
    || value == "skipped"
  )
) in

let NonEmptyArray = std.contract.from_predicate (fun value =>
  std.is_array value && std.array.length value > 0
) in

let SafeProseDocPath = std.contract.from_predicate (fun value =>
  std.is_string value
  && std.string.length value > 0
  && !(std.string.is_match "^/" value)
  && !(std.string.is_match "^[A-Za-z]:" value)
  && !(std.string.is_match "\\\\" value)
  && !(std.string.is_match "//" value)
  && !(std.string.is_match "(^|/)\\.\\.(/|$)" value)
  && !(std.string.is_match "(^|/)\\.(/|$)" value)
  && (std.string.is_match "\\.adoc$" value || std.string.is_match "\\.md$" value)
) in

let OptionalProseDoc = std.contract.from_predicate (fun value =>
  value == null
  || (
    std.is_string value
    && std.string.length value > 0
    && !(std.string.is_match "^/" value)
    && !(std.string.is_match "^[A-Za-z]:" value)
    && !(std.string.is_match "\\\\" value)
    && !(std.string.is_match "//" value)
    && !(std.string.is_match "(^|/)\\.\\.(/|$)" value)
    && !(std.string.is_match "(^|/)\\.(/|$)" value)
    && (std.string.is_match "\\.adoc$" value || std.string.is_match "\\.md$" value)
  )
) in

let ChangeSchema = std.contract.from_predicate (fun value =>
  std.is_string value && value == "cairn.hybrid-change.v1"
) in

let SpecSchema = std.contract.from_predicate (fun value =>
  std.is_string value && value == "cairn.hybrid-spec.v1"
) in

let ScenarioContract = {
  id | StableId,
  given | NonEmptyArray | Array NonEmptyString,
  "when" | NonEmptyArray | Array NonEmptyString,
  "then" | NonEmptyArray | Array NonEmptyString,
} in

let RequirementContract = {
  id | StableId,
  strength | Strength,
  statement | NonEmptyString,
  scenarios | NonEmptyArray | Array ScenarioContract,
} in

let TaskContract = {
  id | StableId,
  summary | NonEmptyString | optional,
  status | TaskStatus | default = "todo",
  covers | NonEmptyArray | Array StableId,
} in

let ProbeContract = {
  id | StableId,
  requirements | NonEmptyArray | Array StableId,
  coverage_class | CoverageClass,
  evidence_role | NonEmptyString,
} in

let FootprintContract = {
  units | Array NonEmptyString | default = [],
  paths | Array NonEmptyString | default = [],
  crates | Array NonEmptyString | default = [],
  interfaces | Array NonEmptyString | default = [],
} in

let LatticeCheckContract = {
  id | StableId,
  target | NonEmptyString,
  command | Array NonEmptyString | optional,
  required | Bool | default = true,
} in

{
  Scenario = ScenarioContract,
  Requirement = RequirementContract,
  Task = TaskContract,
  Probe = ProbeContract,
  Footprint = FootprintContract,
  LatticeCheck = LatticeCheckContract,

  Change = {
    schema | ChangeSchema | default = "cairn.hybrid-change.v1",
    id | StableId,
    summary | NonEmptyString,
    profile | StableId | default = "spec-driven",
    prose_doc | OptionalProseDoc | default = null,
    depends_on | Array StableId | default = [],
    footprint | FootprintContract | default = {},
    tasks | Array TaskContract | default = [],
    requirements | Array RequirementContract | default = [],
    probes | Array ProbeContract | default = [],
    lattice_checks | Array LatticeCheckContract | default = [],
  },

  Spec = {
    schema | SpecSchema | default = "cairn.hybrid-spec.v1",
    id | StableId,
    purpose | NonEmptyString,
    prose_doc | OptionalProseDoc | default = null,
    requirements | NonEmptyArray | Array RequirementContract,
  },
}
