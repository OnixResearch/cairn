# Consumer bootstrap

`cairn setup` installs checked policy and generated project-local guidance. Install the CLI separately.

## Plan, apply, check

Both roots must exist; the consumer root may be empty. Use the exact CLI artifact declared by the source bundle.

```text
cairn setup plan --root CONSUMER --source-root SOURCES --bundle bundle.json
cairn setup apply --root CONSUMER --source-root SOURCES --bundle bundle.json
cairn setup apply --root CONSUMER --source-root SOURCES --bundle bundle.json --execute --plan-hash HASH
cairn setup check --root CONSUMER
cairn validate --root CONSUMER
cairn doctor --root CONSUMER
```

Review paths, ownership, identities, and guidance findings, then replace `HASH` with the exact preview `plan_hash`. Without `--execute`, apply writes nothing. `artifact_plan_hash` is not an execution token.

The plan binds the root device/inode, sources, prior selection, desired manifest, and workflow plan. Apply takes `.cairn-bootstrap.lock`, reopens the root without following links, and rechecks the plan. Drift blocks publication. The lock coordinates Cairn writers; it does not constrain other processes.

## Source bundle

Author with `contracts/consumer-bootstrap.ncl` and export JSON. `fixtures/consumer-bootstrap/source-bundle.ncl` is a shape example with fixture identities, not a usable installation identity. The apply tests in `crates/cairn-cli/tests/bootstrap_preview/apply.rs` construct identities for their built CLI; saved export observations do not prove evaluator execution.

| Bundle field | Content |
|---|---|
| `cohort` | Tool, policy, export, evaluator, source, workflow, compatibility, bounds |
| `export_request` | One saved Nickel Export request |
| `export_manifest` | Saved manifest for exactly one JSON policy export |
| `workflow_source` | Checked local guidance declaration |
| `policy_locator` | Checked policy destination |
| `artifacts` | Explicit source-to-destination mappings |

Example guidance declaration:

```json
{"schema":"cairn.bootstrap-guidance.v1","adapter":"agent-skills","destination":".agents/skills"}
```

Its maintained source is `fixtures/consumer-bootstrap/guidance.ncl`. The [generated-workflow planner](generated-agent-workflows.md) owns rendering and freshness; bootstrap includes its files in the manifest and plan identity.

Locators are bounded relative paths; bootstrap metadata and stage names are reserved. The policy mapping must contain the export output's exact bytes and admit the selected workflow profile. Cohort bounds include generated guidance and retained generations.

Cohort identities are bare BLAKE3 strings:

| Identity | Hashed bytes |
|---|---|
| `tool` | Running CLI artifact |
| `policy` | Export output |
| `export` | Saved manifest |
| `evaluator` | Descriptor serialized with `serde_json::to_vec` |
| `source` | Root export source |
| `workflow` | Guidance declaration |
| `managed_locators` | Artifact destination bytes in mapping order |

Cairn rebuilds and compares manifest identities. Ordinary runtime commands do not evaluate Nickel, fetch sources, or search home directories. Matching identities do not prove policy correctness.

## Policy selection and upgrades

Validation, doctor, gates, sync, and archive prefer explicit `--policy PATH`. Invalid explicit selection fails without fallback. Otherwise `.cairn/bootstrap/selection.json` binds the complete manifest and selected policy beneath the root. Only an absent declaration permits the existing working-directory default. Other command families and MCP retain their own loaders.

For upgrades, prepare a pinned bundle whose `upgrade_from` includes the installed cohort. Plan, review, apply, and check again. Changed selected policy needs a new generation locator; Cairn rejects replacement before the final pointer switch. Old generations remain owned and checked, without automatic pruning or consumer-policy migration.

Consumer-owned files outside the manifest remain untouched. Modified, missing-managed, unmanaged, or symlinked guidance blocks replacement and requires reconciliation.

## Interrupted publication

Apply writes `.cairn/bootstrap/prepared.json`, publishes managed files, publishes the complete manifest, then switches the selection pointer. It removes prepared state and releases the lock only after successful publication. Each file uses the pinned Durable File Publication adapter with required parent synchronization.

```text
cairn setup recover --root CONSUMER
```

Recovery only diagnoses. It does not resume, roll back, delete, or retry synchronization. Prepared state or a retained lock yields `bootstrap.recovery.manual_repair`, `valid: false`, and `blocked: true`.

Stop competing writers and preserve the lock, prepared record, bundle, manifest, and generations. Compare recorded identities with observed files, then restore an independently checked generation through the repository's recovery procedure. Do not remove a lock just because apply returned an error. Visible renamed files do not establish durable completion; unknown synchronization and failed cleanup remain blocked.

## Bounds and limits

Source reads share 64 MiB, including repeats. Ordinary artifacts allow 16 MiB each; bundle/request reads allow 64 KiB. CLI identity uses a separate 512 MiB streaming bound. Publication targets Linux and does not substitute weaker mechanics on unsupported platforms. See [dependency contracts](bootstrap-dependencies.md).

`init` still creates directories only. A root without policy can retain a policy-selection failure; an explicit valid policy resolves that case. Legacy layouts require migration.

Apply records local publication observations. Setup check establishes current identities and guidance freshness, not historical durability, policy correctness, or release eligibility.
