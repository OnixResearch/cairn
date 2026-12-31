let Contracts = import "../../cairn-policy/hybrid-change-contracts.ncl" in
({
  schema = "cairn.hybrid-change.v1",
  id = "bad-prose-path",
  summary = "Negative fixture with unsafe parent traversal prose_doc.",
  prose_doc = "../outside.adoc",
}) | Contracts.Change
