let Contracts = import "../../cairn-policy/hybrid-change-contracts.ncl" in
({
  schema = "cairn.hybrid-change.v1",
  id = "hybrid-demo-change",
  summary = "Demonstrate typed Nickel lifecycle state paired with first-class AsciiDoc narrative prose.",
  profile = "spec-driven",
  prose_doc = "design.adoc",
  depends_on = ["bootstrap-foundation"],
  footprint = {
    units = ["crates/cairn-core"],
    paths = ["crates/cairn-core/src/verified/hybrid_authoring.rs"],
    crates = ["cairn-core", "cairn-cli"],
    interfaces = ["cairn lifecycle check-hybrid"],
  },
  requirements = [{
    id = "cairn.hybrid.fixture.valid",
    strength = "MUST",
    statement = "validate typed change.ncl state alongside linked AsciiDoc narrative prose",
    scenarios = [{
      id = "valid_hybrid_change",
      given = ["a typed change.ncl with a valid prose_doc reference"],
      "when" = ["Cairn evaluates and validates the hybrid change"],
      "then" = ["the receipt passes with zero schema or AsciiDoc lint diagnostics"],
    }],
  }],
  tasks = [{
    id = "implement-hybrid-check",
    summary = "Implement typed hybrid check and AsciiDoc lint boundary.",
    status = "in_progress",
    covers = ["cairn.hybrid.fixture.valid"],
  }],
  probes = [{
    id = "hybrid-check-probe",
    requirements = ["cairn.hybrid.fixture.valid"],
    coverage_class = "positive",
    evidence_role = "integration-test",
  }],
  lattice_checks = [{
    id = "cargo-test-hybrid",
    target = "crates/cairn-cli/tests/hybrid_authoring.rs",
    command = ["cargo", "test", "-p", "cairn-cli", "--test", "hybrid_authoring"],
    required = true,
  }],
}) | Contracts.Change
