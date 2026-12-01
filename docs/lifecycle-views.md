# Cairn lifecycle views

Inspect the same lifecycle snapshot as a **kanban** board, **mindmap** of
containment, or **graph** of typed links. Edit the underlying lifecycle files
and rerun the view; all three are read-only.

## Static commands

JSON is the default deterministic automation format:

```bash
cairn view kanban --root .
cairn view mindmap --root .
cairn view graph --root .
```

Human-readable exports are explicit:

```bash
cairn view kanban --root . --format markdown
cairn view mindmap --root . --format mermaid
cairn view graph --root . --format mermaid
cairn view graph --root . --format dot
```

Unsupported format/view pairs fail; kanban does not support DOT.

JSON includes `input_hash` and `receipt_hash`; text exports include them in
comments. Output collections are sorted before hashing.

## Kanban classification

Each active change appears exactly once:

- `blocked`: explicit blocked metadata, active dependency blockers, dependency issues, or metadata diagnostics;
- `ready_to_archive`: required artifacts are present, dependencies are satisfied, and all marked tasks are complete;
- `in_progress`: task work has started or metadata status is `current`;
- `planned`: metadata is `planned`/`deferred` or tasks are not authored;
- `ready`: dependencies are satisfied and task work has not started.

Blockers take precedence. Cards preserve task counts, declared dependencies, active blockers, metadata status, and the reasons for their classification.

## Interactive terminal mode

Interactive mode is opt-in and requires terminal stdin and stdout:

```bash
cairn view kanban --root . --interactive
cairn view mindmap --root . --interactive
cairn view graph --root . --interactive
```

Controls:

- `q` or `Esc`: quit;
- arrow keys: pan graph and mindmap canvases;
- `+` / `-`: zoom;
- `0`: reset zoom;
- `Tab`: select the next graph node.

Mindmap and graph use the pinned Subwayrat `rat-nodegraph` component; the board
uses Ratatui. Widget editing actions are ignored. Selection, pan, zoom, layout,
and other display state are excluded from receipt hashes and never change
lifecycle files.

## Semantic and privacy boundaries

Compatibility Markdown tasks receive snapshot-scoped deterministic ordinal IDs. Reordering source tasks can change those compatibility IDs; authored structured lifecycle IDs remain preferred for durable identity.

Source artifact nodes contain bounded repository-relative paths and source line numbers, not source contents. Cross-repository graph nodes require explicit future receipt inputs; views do not inspect sibling repositories or fetch network state.

A passing view receipt proves only that Cairn deterministically projected the presented lifecycle facts and declared links. It is not proof of requirement satisfaction, implementation correctness, verification soundness, lifecycle readiness, or release eligibility.

<!--
r[impl cairn.lifecycle_views.docs]
r[verify cairn.lifecycle_views.docs.boundary]
r[impl cairn.developer_experience.onboarding_templates.quickstart]
r[impl cairn.developer_experience.onboarding_template_catalog_expansion.docs]
r[impl cairn.developer_experience.prompt_to_change_scaffold.docs]
r[impl cairn.developer_experience.reverse_spec_discovery.docs]
r[impl cairn.developer_experience.reverse_spec_directory_inventory.docs]
-->
