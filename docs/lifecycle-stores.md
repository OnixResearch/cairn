# Lifecycle stores, references, and worksets

Use a lifecycle store when several code repositories share planning documents,
or when lifecycle files live outside the code checkout. Each store is an ordinary
repository with a native `.cairn/` root and a machine-local name.

The interaction model draws on the OpenSpec stores beta guide. Cairn uses its
own layout, Nickel configuration, commands, and receipts.

## Store layout

```text
.cairn-store/store.ncl
.cairn-store/store.json
.cairn/specs/
.cairn/changes/
.cairn/archive/
```

`store.ncl` defines the store ID, optional remote hint, and required non-claims.
Its checked JSON projection binds those fields, the schema, and the Nickel
source's BLAKE3 identity. Runtime lifecycle commands read JSON; they do not
start Nickel.

After editing typed configuration, preview, apply, and check the export:

```bash
cairn config export --kind store --root PATH
cairn config export --kind store --root PATH --execute
cairn config export --kind store --root PATH --check
```

Execution rechecks source and destination before atomically replacing only
`.cairn-store/store.json`. `--check` is read-only and fails on drift.

## Set up and register

Preview each mutation, review its paths and identities, then repeat with
`--execute`:

```bash
cairn store setup shared-planning --path /srv/cairn/shared-planning
cairn store setup shared-planning --path /srv/cairn/shared-planning --execute
cairn store register /srv/cairn/shared-planning --id shared-planning
cairn store register /srv/cairn/shared-planning --id shared-planning --execute
```

Setup accepts `--remote VALUE` as an informational hint. It creates the native
layout and identity files without initializing Git, committing, or contacting
a remote. Unsafe or conflicting destinations block setup.

Registration maps an ID to one normalized local checkout path. It validates
the typed source, JSON freshness, native root, exact store identity, path
safety, and locator conflicts. Duplicate IDs or paths, symlinks, stale plans,
and changed identities are rejected before replacement.

```bash
cairn store list
cairn store show shared-planning
cairn store doctor shared-planning
cairn store doctor
```

`list` is sorted; `show` reports the mapping and identity. `store doctor`
reports path safety, root presence, projection freshness, identity drift,
conflicts, and manual repairs. It does not repair entries itself.

## Select a lifecycle root

Supported commands accept either `--root PATH` or `--lifecycle-store ID`.
Supplying both fails before lifecycle content is read. Existing `--store PATH`
flags retain their command-specific meaning.

Resolution order is:

1. An explicit root or lifecycle-store selector.
2. The nearest native `.cairn/` root inside the current VCS boundary.
3. The nearest checked `.cairn/project.json` pointer inside that boundary.
4. The current directory through the classic fallback.

Without a VCS boundary, implicit discovery inspects only the current directory.
A native root wins over a pointer; the pointer is reported as stale. There is
no machine-wide default store, and root selection does not consult the global
registry. Receipts report the resolution source and selected identity.

Before registration, callers need the checkout path:

```bash
cairn spec show retry-policy --root /srv/cairn/shared-planning
```

After registration, the same local store has a stable name:

```bash
cairn spec show retry-policy --lifecycle-store shared-planning
```

Other machines register that ID at their own paths. Registration supplies a
locator, not authority over the store's content.

## Project pointers and references

A code repository can declare one external lifecycle-store pointer and direct
read-only references in `.cairn/project.ncl`. The checked runtime projection is
`.cairn/project.json`. Keep machine paths out of both: machines resolve store
IDs through their own locators.

```bash
cairn config export --kind project --root PATH
cairn config export --kind project --root PATH --execute
cairn config export --kind project --root PATH --check
```

A pointer selects an external store only when no native root exists; receipts
report `project_pointer`. Missing, malformed, stale, duplicate, self-referential,
or unsafe configuration is rejected.

References expose accepted-spec metadata from directly referenced stores.
They do not include active changes, traverse further references, or satisfy
local requirements, dependencies, evidence checks, gates, sync, archive, or
release readiness.

## Context and health

```bash
cairn context --root PATH
cairn context --lifecycle-store ID
cairn doctor --root PATH
cairn doctor --lifecycle-store ID
```

`context` returns a sorted index of the root, resolution source, store/project
identities, direct-reference health, spec titles and purpose summaries. Each
spec includes an exact fetch command:

```text
cairn spec show <spec-id> --lifecycle-store <store-id>
```

`doctor` adds root findings and manual repair actions. A healthy reference
includes its observed identity and spec index; a missing reference names its
store ID. An optional remote hint may produce a quoted clone suggestion.
Neither command runs transport or changes repository or local state.

## Repair local state

For a moved checkout, remove the old locator row and register the new path:

```bash
cairn store unregister ID
cairn store unregister ID --execute
cairn store register NEW_PATH --id ID
cairn store register NEW_PATH --id ID --execute
```

Unregister deletes only the locator row. It leaves repository files and Git
state intact. For a missing store, clone it outside Cairn and register the
checkout. For a stale projection, edit the `.ncl` source, export with
`--execute`, verify with `--check`, then rerun the failed command.

Local files are `<data-dir>/cairn/stores/registry.json` and
`<data-dir>/cairn/worksets/state.json`. Mutations use an exclusive lock, expected
prior BLAKE3 state hash, and atomic replacement. Use commands instead of
editing these files or generated projections by hand. Neither file is the
[global registry](global-registry.md).

## Worksets

A workset is a personal ordered group of folders with one primary member and
a policy-known opener. It helps open related checkouts together; it does not
select roots or change lifecycle meaning.

```bash
cairn workset create shared-change \
  --member /srv/cairn/shared-planning \
  --member /srv/code/service-a --opener code-new-window
```

Review members, primary member, opener, actions, and identities, then repeat
with `--execute`. Inspection, opening, and removal use:

```bash
cairn workset list
cairn workset show shared-change
cairn workset open shared-change
cairn workset open shared-change --execute
cairn workset remove shared-change
cairn workset remove shared-change --execute
```

Opening previews exact argv and artifacts before launch. Execution rechecks
members, paths, policy, and plan identities. `--opener ID` selects another
policy-known opener. The default policy offers `code-new-window` (`code
--new-window`) and `zed`; the executable must be installed. Local state cannot
contain arbitrary shell text. Removal
deletes the workset row without deleting, closing, or unregistering members.

## Receipt boundaries

Full receipt hashes bind local paths. Portable hashes omit absolute host paths
while retaining semantic IDs, identities, policies, actions, member labels,
references, and required non-claims. Equivalent stores on different machines
can therefore share a portable hash while their full hashes differ.

These receipts report local observations and configuration. They do not prove
content truth, remote freshness or ownership, implementation correctness,
review completeness, editor state, saved work, or release eligibility. A
pointer grants no trust; a reference imports no lifecycle authority. Locator
and workset receipts are not release evidence by default.

<!--
r[impl cairn.lifecycle_stores.docs]
r[related cairn.lifecycle_stores.identity]
r[related cairn.lifecycle_stores.locator]
r[related cairn.lifecycle_stores.commands]
r[related cairn.lifecycle_stores.root_resolution]
r[related cairn.lifecycle_stores.root_cli]
r[related cairn.lifecycle_stores.project_config]
r[related cairn.lifecycle_stores.references]
r[related cairn.lifecycle_stores.context]
r[related cairn.lifecycle_stores.transport_boundary]
r[related cairn.lifecycle_stores.worksets]
r[related cairn.lifecycle_stores.receipts]
r[related cairn.lifecycle_stores.boundary]
r[related cairn.lifecycle_stores.functional_boundary]
-->
