let Contracts = import "../../cairn-policy/hybrid-change-contracts.ncl" in
({
  schema = "cairn.hybrid-change.v1",
  id = "malformed id with spaces",
  summary = "Negative fixture with malformed id.",
}) | Contracts.Change
