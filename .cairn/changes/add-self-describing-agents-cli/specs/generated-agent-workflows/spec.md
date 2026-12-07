# Embedded page routes and the repository pointer

## ADDED Requirements

### Requirement: Embedded page commands resolve to the shipped command catalog

r[cairn.generated_agent_workflows.page_routes] Every Cairn command that an embedded agent page names MUST resolve, by the longest command-word prefix and under the same Markdown reading that the shipped workflow command-route check uses, to an entry in the `command_catalog` of Cairn's shipped default policy. A test over the embedded pages and the shipped default policy MUST verify this for every page. The first command word of every catalog invocation MUST be a command that the shipped dispatcher admits. Policy admission MUST NOT read page text.

#### Scenario: The embedded pages name only cataloged commands

r[cairn.generated_agent_workflows.page_routes.cataloged]
- GIVEN the embedded pages and Cairn's shipped default policy
- WHEN the page-route test reads every page body
- THEN every named command MUST resolve to a catalog entry
- AND `cairn agents`, each stage of `cairn gate`, `cairn observe`, and `cairn traceability coverage` MUST resolve to entries in read-only command classes.

#### Scenario: A page naming an uncatalogued command fails the test

r[cairn.generated_agent_workflows.page_routes.refused]
- GIVEN a page that names a Cairn command absent from the catalog
- WHEN the page-route test reads it
- THEN the test MUST report the page, the line, and the command words
- AND policy admission of the shipped policy MUST still succeed.

#### Scenario: The catalog cannot name a command the binary lacks

r[cairn.generated_agent_workflows.page_routes.dispatchable]
- GIVEN a catalog invocation whose first command word the shipped dispatcher does not admit
- WHEN the catalog dispatch test runs
- THEN the test MUST fail and name the catalog entry.

### Requirement: The repository pointer is preview-first and append-only

r[cairn.generated_agent_workflows.pointer] Cairn MUST expose `cairn agent workflow pointer` with an explicit `--root`. WHEN it runs without `--execute`, it MUST observe only the policy candidate paths or the explicitly named `--target` paths beneath that root, classify each as `append`, `current`, `absent`, or a named unappendable state, and print a deterministic plan with a `plan_hash` and no file effect. WHEN it runs with `--execute` and a `--plan-hash` equal to the recomputed plan, it MUST append exactly the policy pointer line to each `append` target and change nothing else. It MUST NOT create a file, and it MUST treat a file with a line containing the policy marker as `current`.

#### Scenario: Preview proposes one line per existing file that lacks it

r[cairn.generated_agent_workflows.pointer.preview]
- GIVEN a root that contains a regular `AGENTS.md` without the marker and no other candidate file
- WHEN `cairn agent workflow pointer --root .` runs
- THEN the plan MUST list `AGENTS.md` as `append` with its prior and planned BLAKE3 identities and the appended byte count
- AND absent candidates MUST be listed as `absent` with no effect, and no file may change.

#### Scenario: Reviewed execution appends exactly the planned bytes

r[cairn.generated_agent_workflows.pointer.execute]
- GIVEN an unchanged root and the `plan_hash` from its preview
- WHEN the operator runs the same command with `--execute --plan-hash`
- THEN each `append` target MUST begin with its prior bytes and end with the pointer line and one newline
- AND the observed final identity MUST equal the planned identity.

#### Scenario: A second run changes nothing

r[cairn.generated_agent_workflows.pointer.idempotent]
- GIVEN every existing candidate already contains a line with the marker, including a line the operator reworded
- WHEN preview and reviewed execution run again
- THEN every target MUST be `current` or `absent` with zero effects
- AND execution MUST succeed with `mutated` false.

### Requirement: The pointer refuses unsafe, drifted, and ambient targets

r[cairn.generated_agent_workflows.pointer_safety] The pointer command MUST reject absolute, traversing, glob, and home-derived target paths before reading them. It MUST NOT follow symlinks, walk directories, read parent directories, consult the home directory, or infer an installed agent host from a file name. Under the project-local lock, execution MUST recheck every target and MUST write nothing when the plan hash differs, a named target is unappendable, or any observation changed. An unappendable candidate that was not named MUST be reported and skipped without blocking other targets.

#### Scenario: A changed file blocks every write

r[cairn.generated_agent_workflows.pointer_safety.drift]
- GIVEN a target whose bytes changed after the preview
- WHEN execution rechecks the plan
- THEN Cairn MUST block the whole plan with a stable diagnostic
- AND every target MUST keep its current bytes.

#### Scenario: Unsafe and unappendable named targets are refused

r[cairn.generated_agent_workflows.pointer_safety.refused]
- GIVEN a `--target` that is absolute, traversing, home-derived, absent, a symlink, not a regular file, not UTF-8, or larger than the policy bound
- WHEN the pointer command admits it
- THEN Cairn MUST refuse the plan with the named state
- AND it MUST NOT create, follow, or modify that path.

#### Scenario: A symlinked candidate is skipped, not followed

r[cairn.generated_agent_workflows.pointer_safety.candidate]
- GIVEN a root where `CLAUDE.md` is a symlink to a regular `AGENTS.md` and no target is named
- WHEN preview and reviewed execution run
- THEN `CLAUDE.md` MUST be reported as `symlink` with no effect
- AND `AGENTS.md` MUST receive the pointer line exactly once.

#### Scenario: No user-home or tool-global file is touched

r[cairn.generated_agent_workflows.pointer_safety.home]
- GIVEN an empty temporary home directory and any pointer invocation
- WHEN the command finishes
- THEN the home directory MUST still be empty
- AND the result MUST NOT claim that any agent host is installed or compatible.

### Requirement: The pointer line carries no authority

r[cairn.generated_agent_workflows.pointer_boundary] A present pointer line, a pointer plan, and a pointer execution receipt MUST NOT satisfy lifecycle gates, reviews, evidence requirements, archive readiness, or release readiness, and MUST NOT be reported as generated-workflow freshness. Existing `agent workflow` list, show, plan, check, and install results MUST keep their fields and meanings.

#### Scenario: A current pointer changes no lifecycle or freshness result

r[cairn.generated_agent_workflows.pointer_boundary.nonclaim]
- GIVEN every candidate file contains the pointer line
- WHEN Cairn evaluates gates, readiness, validation, or generated-workflow freshness
- THEN every result MUST equal the result for the same root without the pointer line.
