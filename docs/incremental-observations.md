# Incremental agent observations

`cairn observe` provides a stateless continuation contract for three bounded
views:

- `active` — the complete active-change listing.
- `readiness CHANGE` — the selected stage, blocker, and action entries of the
  compact readiness view (full stage decisions remain detail-only).
- `context` — exact targeted-context selections for one admitted lifecycle
  artifact.

Requests return a complete view, one page, an unchanged comparison, or a
difference from an explicit prior observation. Cairn retains no session state;
reads write nothing unless `--output` is supplied.

## Grammar

```text
cairn observe active [--root PATH] [--policy PATH]
  [--page-entries N] [--page-bytes N] [--cursor HEX]
  [--prior ROOT_RELATIVE_FILE] [--mode complete|page|unchanged|difference]
  [--output ROOT_RELATIVE_FILE]

cairn observe readiness CHANGE [--root PATH] [--policy PATH]
  [--max-bytes N] [--max-entries N]
  [--page-entries N] [--page-bytes N] [--cursor HEX]
  [--prior ROOT_RELATIVE_FILE] [--mode complete|page|unchanged|difference]
  [--output ROOT_RELATIVE_FILE]

cairn observe context --scope accepted|active|archived --artifact ID
  [--root PATH] [--change NAME] [--spec ID]
  (--requirement-id ID | --task-id ID | --heading PATH)...
  [--page-entries N] [--page-bytes N] [--cursor HEX]
  [--prior ROOT_RELATIVE_FILE] [--mode complete|page|unchanged|difference]
  [--output ROOT_RELATIVE_FILE]
```

MCP exposes the same request as `cairn_observe`. It accepts a bounded inline
`prior` object or a root-relative `prior_path`; it never writes an output file.
`--output` and `prior_path` are root-relative normal paths. Cairn rejects
absolute paths, `..` components, and symbolic-link destinations or sources.

## Identity

A snapshot binds the admitted root, optional store, source manifest, lifecycle
and producer policy hashes, evidence hash, producer contract, view, selectors,
and ordering version. Cursors and unchanged comparisons bind this whole cohort.

Differences bind the same contract except source and evidence, whose drift is
the subject of comparison. A different root, policy, view, selector set, or
ordering requires a complete refresh.

The new BLAKE3 domains are:

- `cairn.incremental-observation.cohort.v1`
- `cairn.incremental-observation.contract.v1`
- `cairn.incremental-observation.entry.v1`
- `cairn.incremental-observation.snapshot.v1`
- `cairn.incremental-observation.page.v1`
- `cairn.incremental-observation.unchanged.v1`
- `cairn.incremental-observation.difference.v1`

A content digest identifies bytes. It is not authentication and does not
authorize access or mutation.

## Pages and replay

Entries are whole values ordered lexicographically by stable identity under
`lexicographic-identity-byte-order.v1`. Pages never split an entry. The page
byte budget covers the serialized `entries` array, including its brackets.

Pages report total, included, omitted, remaining, and `complete` or `partial`.
A cursor binds the cohort, snapshot, last stable identity, page contract, and
limits. Replaying it against unchanged inputs yields the same page and hash.
Consumers detect duplicate page application through `page_hash`.

A changed source, policy, evidence, view, selector, or ordering identity makes
the cursor stale. Cairn never mixes entries from two source states.

## Baselines and differences

A baseline must be a complete snapshot with valid counts, ordering, entry
hashes, cohort and contract identities, and receipt hash. Partial, malformed,
truncated, or mismatched observations are errors, not empty baselines.

Differences return added/changed current entries and removed prior identities.
Stable identities survive content edits; an identity change is removal plus
addition. `unchanged` requires matching entries and the complete cohort: source
or evidence drift changes snapshot hashes even when entries are equal.

## Authority and limits

Saved observations are disposable shell storage with no domain authority.
Fresh mutation preflight, evidence checks, and lifecycle gates still run before
any mutation. A repeated bounded read does not establish an atomic filesystem
snapshot. Observation identities do not prove source truth, secrecy,
authenticity, or future mutation authority.
