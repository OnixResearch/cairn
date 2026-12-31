let Contracts = import "../../cairn-policy/hybrid-change-contracts.ncl" in
({
  schema = "cairn.hybrid-change.v1",
  id = "unknown-field-change",
  summary = "Negative fixture with an unexpected unknown field.",
  bogus_field = "should fail contract",
}) | Contracts.Change
