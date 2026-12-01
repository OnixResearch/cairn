# Make a Cairn

Create a local lifecycle, turn a request into a reviewable change, and inspect its gates. Install the [packaged CLI](../../README.md#install) first; the commands below use `cairn` on `PATH`.

## Initialize a repository

```bash
export REPO=$(mktemp -d)
cairn init --root "$REPO"
```

This creates empty `.cairn/specs/`, `.cairn/changes/`, and `.cairn/archive/` directories. It does not install project policy or guidance; see [consumer bootstrap](../consumer-bootstrap-preview.md) for that. Legacy `cairn/`, `openspec/`, and `ironspec/` trees require explicit migration.

An optional onboarding template adds a quickstart document:

```bash
cairn template list --root "$REPO"
cairn template apply generic-cli --root "$REPO"
cairn template apply generic-cli --root "$REPO" --execute
```

Available templates are `agent-workflow`, `generic-cli`, `rust-nix`, `docs-lifecycle`, and `release-evidence`. Review the preview before adding `--execute`. Templates do not create accepted specifications.

## Before and after: a request becomes a change package

**Before:** the only input is “Add a friendly start path for first-time users.”

```bash
cairn scaffold change add-friendly-start --root "$REPO" \
  --request "Add a friendly start path for first-time users."
cairn scaffold change add-friendly-start --root "$REPO" \
  --request "Add a friendly start path for first-time users." --execute
```

**After:** Cairn writes these files under `.cairn/changes/add-friendly-start/`:

| File | Generated starting point | Your next edit |
|---|---|---|
| `proposal.md` | Request under `Why`, change summary, impact | Name the user problem and affected files |
| `design.md` | Context, a default decision, risks | Explain the actual design and tradeoffs |
| `tasks.md` | Four unchecked tasks linked to generated requirements | Replace generic tasks with concrete implementation and verification work |
| `specs/developer-experience/spec.md` | Three requirements and scenarios | Define the behavior and failure cases this change must satisfy |

The scaffold uses fixed templates; it does not infer a design or call a model. Its matching structure and references can pass planning gates while the content still needs review. Use `--domain NAME` to change the default specification directory, or [choose a workflow profile](../workflow-profiles.md) with `change create` instead.

## Inspect the work

```bash
cairn validate --root "$REPO"
cairn gate proposal add-friendly-start --root "$REPO"
cairn gate design add-friendly-start --root "$REPO"
cairn gate tasks add-friendly-start --root "$REPO"
cairn readiness add-friendly-start --root "$REPO" --format summary
```

Gate receipts identify the verdict, issues, policy, inputs, and receipt. A planning gate passing does not mean the feature is implemented. Readiness reports completion as unavailable without explicit execution evidence; see [change readiness](../change-readiness.md).

For instructions on a blocked artifact:

```bash
cairn workflow instructions tasks --change add-friendly-start --root "$REPO"
```

## Complete, sync, and archive

Implement the reviewed plan, run the repository's checks, and record actual results before marking tasks complete. Then preview specification promotion and archive:

```bash
cairn sync add-friendly-start --root "$REPO"
cairn archive add-friendly-start --root "$REPO"
```

After resolving blockers and reviewing the plans:

```bash
cairn sync add-friendly-start --root "$REPO" --execute
CAIRN_ARCHIVE_DATE=$(date +%F) cairn archive add-friendly-start --root "$REPO" --execute
```

Both commands default to previews and recheck before mutation. Blocked plans do not become executable by adding `--execute`. Sync promotes reviewed delta specs; archive moves the completed change into `.cairn/archive/`.

For a source-checkout version of this demo, see [the copy/paste example](../../examples/make-a-cairn/README.md).
