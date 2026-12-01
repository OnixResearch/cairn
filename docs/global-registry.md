# Global registry

Use the global registry to discover related changes, requirements, and evidence
across an installation or workspace. It is an explicitly selected, rebuildable
catalog; original lifecycle artifacts and producer-owned evidence remain
authoritative.

## Import and query

Import previews by default. Review the candidate snapshot before adding
`--execute`:

```text
cairn registry import --scope workspace:onix --adapter portable-json.v1 \
  --store registry.json --ingest cairn.canonical-records.v1 \
  --input candidates.json --expected-snapshot PRIOR_BLAKE3
```

The receipt reports observed, expected, and candidate hashes, scope, adapters,
issues, and mutation state. If omitted, `--expected-snapshot` binds the observed
hash; commit rechecks it. A stale writer cannot replace the last snapshot.

```bash
cairn registry query --scope workspace:onix --adapter portable-json.v1 \
  --registry registry.json --id change:alpha
cairn registry query --scope workspace:onix --adapter portable-json.v1 \
  --registry registry.json --tag operator:channel=dev
cairn registry graph --scope workspace:onix --adapter portable-json.v1 \
  --registry registry.json --profile change-dependencies \
  --start change:alpha --direction descendants
```

Tag selectors are intersected after sorting. Query hashes bind selectors,
selected IDs, results, and receipt to one snapshot. Dependency, requirement,
and evidence-derivation graph profiles reject missing endpoints, duplicates,
self-edges, and cycles, reporting a bounded witness and stable topological
order. The `references` profile permits cycles.

Export a local redb cache to portable JSON for recovery or exchange:

```bash
cairn registry export --scope workspace:onix --adapter redb.v1 \
  --registry registry.redb --output registry.json --execute
cairn registry verify --registry registry.json
```

## Snapshot and adapters

`cairn.global-registry-snapshot.v1` contains `scope_id`, source provenance and
BLAKE3 identities, typed nodes, separate tag assignments, directed edges,
adapter metadata, and `snapshot_hash`. Collections are sorted and deduplicated
before hashing. Conflicting IDs, malformed hashes, missing provenance or
endpoints, unsafe references, empty non-claims, self-edges, reserved-tag misuse,
and unsupported vocabulary ownership block storage.

Ingest adapters translate source records. Storage adapters accept a complete
validated snapshot without reinterpreting source semantics.

| Ingest adapter | Source |
| --- | --- |
| `cairn.canonical-records.v1` | Canonical registry records |
| `cairn.evidence-index.v1` | Cairn evidence index |
| `cairn.requirement-registry.v1` | Requirement registry |
| `cairn.change-graph.v1` | Change graph |
| `cairn.cross-repo-dependencies.v1` | Dependency receipts |
| `valence.evidence-ir.v1` | Valence-owned identity, roles, and graph vocabulary |

| Storage adapter | Use |
| --- | --- |
| `memory.v1` | Non-persistent conformance adapter |
| `portable-json.v1` | Offline interchange and recovery; atomic replacement |
| `redb.v1` | Transactional local cache; requires `redb-registry` |

redb updates all tables in one transaction. Unsupported schemas or interrupted
transactions preserve the last canonical snapshot. Export reconstructs the
portable identity independently of table order. The cache file itself is not
a stable protocol or evidence artifact.

Portable exports omit backend-private IDs, table layout, locks, credentials,
raw environment values, and absolute host paths.

## Authority boundaries

`operator` tags are annotations; `evidence` tags retain source labels.
`cairn.policy` and `cairn.system` require Cairn policy provenance. Tags never
change node/edge identity or grant gate authority.

`status`, `validate`, stage gates, sync, archive, release readiness,
evidence-registry, requirement-registry, and change-graph do not consult global
registry files, XDG state, or `CAIRN_GLOBAL_REGISTRY`. Membership cannot satisfy
a cross-repository dependency. A future consumer must take explicit
snapshot-bound input and rerun its domain validator.

Catalog membership and graph/query results establish recorded identity and
linkage only. They do not establish evidence truth, requirement satisfaction,
implementation correctness, verifier soundness, trust, lifecycle readiness, or
release eligibility.
