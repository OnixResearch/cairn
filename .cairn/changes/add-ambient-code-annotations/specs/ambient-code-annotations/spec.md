# Ambient code annotations

## ADDED Requirements

### Requirement: A portable record keeps its wire identity

r[cairn.ambient_annotations.metabox] Cairn MUST emit Metabox v1 annotation envelopes, verify lowercase BLAKE3 IDs over Qualifier-compatible MCF, preserve unknown record types and body fields losslessly, and keep wire IDs, line hashes, artifact hashes and versioned domain-separated Cairn identities distinct.

#### Scenario: An upstream record survives import and append
- GIVEN a v0.8.0 record with a normalized single-line span, nested extension keys, ordered tags and no issuer type, beside an unknown record type
- WHEN Cairn reads the log and appends a reply
- THEN the reply MUST reference the upstream ID, the existing bytes MUST remain unchanged and no opaque field may affect Cairn policy merely by its name.

#### Scenario: An invalid identity is not silently replaced
- GIVEN a record with a duplicate body key or a Cairn receipt digest substituted for its wire ID
- WHEN the log is admitted
- THEN the operation MUST identify the invalid record and refuse to append or report a valid graph.

### Requirement: Freshness binds full source lines

r[cairn.ambient_annotations.span] Cairn MUST normalize positive inclusive one-based line and optional column positions, default a missing end to start, bind readable in-range new spans to BLAKE3 of full UTF-8 lines joined by LF, and classify admitted observations as `Fresh`, `Drifted`, `Missing` or `Unbound` without searching for relocated text.

#### Scenario: Columns do not narrow the digest
- GIVEN a span selecting columns 2 through 5 on one line
- WHEN only column 8 on that line changes
- THEN review MUST report `Drifted`, whereas an edit confined to the following line MUST leave the span `Fresh`.

#### Scenario: No comparison is possible
- GIVEN an unbound annotation and a second annotation with a recorded hash
- WHEN the latter's subject disappears or its selected end passes EOF
- THEN review MUST report `Unbound` for the first and `Missing` for the second; unsafe or unreadable input MUST be a diagnostic, not an equality result.

### Requirement: Thread and supersession state is causal

r[cairn.ambient_annotations.graph] Cairn MUST reduce validated `references` and `supersedes` edges deterministically, distinguish discussion from replacement and closure, and reject new replies and resolutions against closed or superseded targets. It MUST reject dangling, cross-subject, self and cyclic edges and expose competing replacements as a conflict.

#### Scenario: Union is insensitive to order
- GIVEN a root, reply and eligible resolve plus an identical duplicate line
- WHEN two merged copies present those lines in opposite orders
- THEN the reduced thread and closing ID MUST agree, and a reply to the closed root MUST be refused naming the closing record.

#### Scenario: No arbitrary winner
- GIVEN a replaced open target or one with two competing successors
- WHEN a caller requests resolution by the old ID
- THEN Cairn MUST reject without writing, naming the live tip or sorted conflicting tips respectively.

### Requirement: Signals and declared close policy

r[cairn.ambient_annotations.signals] Cairn MUST recognize `concern`, `blocker`, `suggestion`, `comment`, `waiver`, `resolve`, `alternative`, `praise`, `pass`, `fail` and custom kinds. It MUST preserve tags and distinguish `status:needs-decision`, `status:decided`, `status:deferred`, `reason:*`, `revisit:*`, `depends-on:*` and `session:*`. Nickel-selected close rules MUST apply to imported and newly authored retirements, not just the resolve CLI.

#### Scenario: A decision cannot be closed by renaming it
- GIVEN a blocker tagged `status:needs-decision` and an agent claiming the same session or naming a fix commit
- WHEN the agent tries to replace it with a comment or resolve it
- THEN the blocker MUST remain open; only a declared human disposition can decide or defer it, and deferral MUST NOT close it.

#### Scenario: An ordinary closure records its basis
- GIVEN an open ordinary concern and an eligible self-session resolution tagged `reason:obsolete`, or a `reason:fixed` resolution naming an observed local commit
- WHEN reduced under the selected close policy
- THEN the thread MUST name the close basis and closing ID as declarations; missing required session, commit or human disposition MUST NOT be treated as authenticated authority.

### Requirement: Confined single-command append

r[cairn.ambient_annotations.append] Cairn MUST provide `annotate record|reply|resolve` as single-command append operations requiring neither a change nor a preview, and atomic `record --stdin` JSONL batches. It MUST preserve the previous stream prefix, admit the entire batch under bounded no-follow root confinement and publish all or none to one selected log.

#### Scenario: A new observation needs no workflow artifact
- GIVEN an admitted local source and no prior `.qual` file
- WHEN a user records a spanned concern
- THEN one command MUST create its colocated log with a complete line without editing policy, attributes, lifecycle files or Git state.

#### Scenario: Invalid tail cannot publish a prefix
- GIVEN valid requests followed by an unsafe path, second destination or obsolete target
- WHEN the batch is submitted under `--stdin`
- THEN no record from the batch may become visible, including after restart.

### Requirement: Read-only inspection shares one reduction

r[cairn.ambient_annotations.views] Cairn MUST expose `annotate show|threads|review`, `--format json`, global `--machine` and read-only `cairn_annotate_threads` and `cairn_annotate_review` over the same pure core. Each inspection MUST distinguish declared observations from authenticated review or proof.

#### Scenario: A handoff uses either transport
- GIVEN equal selected policy, inputs and graph
- WHEN CLI JSON, machine CLI and MCP inspect the same threads or freshness rows
- THEN the semantic payload, ordered IDs, diagnostics and non-claims MUST match independently of framing, with no side effects or MCP annotation writer.

### Requirement: Compaction declares what remains recoverable

r[cairn.ambient_annotations.compaction] Cairn MUST support bounded `compact` plans for lossless pack, `prune-superseded` with verified pack, and an explicitly irreversible `epoch` cut. Publication MUST require `--execute --plan-hash` against a freshly recomputed matching plan, preserve surviving links and opaque records, and name the recovery boundary.

#### Scenario: Prune does not break live discussion
- GIVEN a closed disconnected thread and a live thread referring to earlier observations
- WHEN a matching prune plan executes
- THEN the active graph MUST retain live ancestry, the verified pack MUST reproduce the original bytes and retired targets MUST NOT become writable.

#### Scenario: Refuse an unexpected cut
- GIVEN an epoch preview naming its loss of history
- WHEN another observation is appended before execution with the original hash
- THEN Cairn MUST reject without rewriting history; only a fresh explicit epoch plan can publish a cut that cannot be undone from the remaining log alone.

### Requirement: Pure bounded observations confer no authority

r[cairn.ambient_annotations.boundary] Cairn MUST keep admission, hashing of supplied bytes, drift, graph reduction and planning in the Octet-checked pure core. The shell MUST confine reads/writes and enforce finite budgets. An annotation MUST NOT prove correctness, authenticate an issuer, replace detached cryptographic `source-review`, or satisfy formal verification obligations.

#### Scenario: Declared praise is not verified evidence
- GIVEN a valid `pass` or `waiver` with `issuer_type:human`
- WHEN the same admitted bytes and policy replay under two checkout directories
- THEN semantic results MUST agree without ambient core I/O and neither declaration may yield a review signature, evidence credit or lifecycle permission.
