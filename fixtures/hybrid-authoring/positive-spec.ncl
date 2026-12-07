let Contracts = import "../../cairn-policy/hybrid-change-contracts.ncl" in
({
  schema = "cairn.hybrid-spec.v1",
  id = "hybrid-authoring-spec",
  purpose = "Define typed hybrid spec contracts paired with AsciiDoc narrative notes.",
  prose_doc = "spec-notes.adoc",
  requirements = [{
    id = "cairn.hybrid.spec.contract",
    strength = "MUST",
    statement = "enforce typed Nickel contracts for hybrid spec documents",
    scenarios = [{
      id = "valid_hybrid_spec",
      given = ["a typed spec.ncl document"],
      "when" = ["Cairn evaluates and renders it to AsciiDoc"],
      "then" = ["deterministic AsciiDoc output is produced"],
    }],
  }],
}) | Contracts.Spec
