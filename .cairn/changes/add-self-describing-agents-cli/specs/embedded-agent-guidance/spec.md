# Embedded agent guidance

## ADDED Requirements

### Requirement: The agents command prints embedded pages

r[cairn.agents_cli.command] WHEN an operator or agent invokes `cairn agents [topic]`, Cairn MUST print the selected hand-written page from bytes embedded in the running binary and exit with status 0. The bare invocation MUST select the orientation page. Default-mode output MUST be the page body without frontmatter, ending in one newline, with empty stderr. The command MUST NOT require a project root, a lifecycle policy, an installed workflow, an environment variable, or network access, and the command MUST NOT write any file.

#### Scenario: Bare invocation prints the orientation

r[cairn.agents_cli.command.orientation]
- GIVEN a built Cairn binary
- WHEN `cairn agents` runs
- THEN stdout MUST be the orientation page with its rendered topic index
- AND the process MUST exit with status 0 and empty stderr.

#### Scenario: A named topic prints its page

r[cairn.agents_cli.command.topic]
- GIVEN the topic `readiness` exists in the embedded registry
- WHEN `cairn agents readiness` runs
- THEN stdout MUST equal that page's embedded body
- AND `--format json` MUST print one `cairn.agents.page.v1` value whose `markdown` field holds the same body.

#### Scenario: First contact needs no project state

r[cairn.agents_cli.command.first_contact]
- GIVEN an empty working directory, no `.cairn` directory, an unreadable selected policy path, and an empty home directory
- WHEN `cairn agents` and `cairn agents concepts` run
- THEN both MUST exit with status 0 and print the same bytes as in an adopted repository
- AND the home directory and working directory MUST remain unchanged.

### Requirement: Unknown topics and invalid arguments exit with status 2

r[cairn.agents_cli.unknown_topic] IF the topic argument names no embedded topic, THEN Cairn MUST exit with status 2, print nothing on stdout, and print exactly `cairn agents: no such topic '<unknown>'. Available: <topics>` followed by one newline on stderr, where `<topics>` is every topic name in ascending byte order joined by a comma and one space. The echoed argument MUST be bounded to the policy echo limit, and bytes outside printable ASCII MUST be replaced. IF the arguments are otherwise invalid, THEN Cairn MUST exit with status 2 and print one usage line on stderr.

#### Scenario: An unknown topic lists the available topics

r[cairn.agents_cli.unknown_topic.listed]
- GIVEN the embedded topics are `concepts`, `conventions`, `gate`, `machine-mode`, `observe`, `pitfalls`, `readiness`, `traceability`, and `workflows`
- WHEN `cairn agents nosuch` runs
- THEN stderr MUST be `cairn agents: no such topic 'nosuch'. Available: concepts, conventions, gate, machine-mode, observe, pitfalls, readiness, traceability, workflows` and a newline
- AND stdout MUST be empty and the status MUST be 2.

#### Scenario: A hostile argument is echoed within bounds

r[cairn.agents_cli.unknown_topic.bounded]
- GIVEN a topic argument longer than the echo limit or containing control or non-ASCII bytes
- WHEN `cairn agents` receives it
- THEN the echoed text MUST contain at most the limit's bytes of printable ASCII followed by a truncation marker when shortened
- AND the status MUST be 2.

#### Scenario: Extra or malformed arguments print usage

r[cairn.agents_cli.unknown_topic.usage]
- GIVEN a second positional argument, an unknown option, or a `--format` value other than `markdown` or `json`
- WHEN `cairn agents` admits its arguments
- THEN stderr MUST be `cairn agents: usage: cairn agents [topic] [--format markdown|json]` and a newline
- AND stdout MUST be empty and the status MUST be 2.

### Requirement: Help announces the agents command first

r[cairn.agents_cli.help] `cairn --help` MUST contain a section titled `For AI agents:` that appears before `commands:` and lists `agents [topic]` with a one-line description. Adding the section MUST NOT change the bytes of any existing command line.

#### Scenario: The section precedes the command list

r[cairn.agents_cli.help.section]
- GIVEN the usage text of the built binary
- WHEN a reader scans from the top
- THEN the `For AI agents:` section MUST appear before `commands:`
- AND every command line present before this change MUST still be present with identical bytes.

### Requirement: The orientation states when to use Cairn and when not to

r[cairn.agents_cli.orientation] The orientation page MUST state what Cairn is, when a change, an RFD, or an ADR is the right instrument, when Cairn MUST NOT be used, and the core invariants, and it MUST end with a topic index rendered from the registry in ascending name order. The rendered orientation MUST fit the policy orientation bound.

#### Scenario: The orientation carries the mandatory sections

r[cairn.agents_cli.orientation.sections]
- GIVEN the embedded orientation page and the policy list of required orientation sections
- WHEN registry admission runs
- THEN every required section heading MUST be present
- AND the rendered topic index MUST list every topic exactly once with its frontmatter summary, in ascending name order.

#### Scenario: A bound cannot remove a mandatory section

r[cairn.agents_cli.orientation.bound]
- GIVEN an orientation bound smaller than the rendered orientation
- WHEN registry admission runs
- THEN admission MUST fail
- AND it MUST NOT truncate the page or drop the section that says when not to use Cairn.

### Requirement: Topic pages carry judgment for a fixed initial set

r[cairn.agents_cli.topics] The embedded registry MUST include the topics `concepts`, `conventions`, `gate`, `machine-mode`, `observe`, `pitfalls`, `readiness`, `traceability`, and `workflows`. Each page MUST be hand-written guidance about when to run a command, how to read its result, and what the result does not prove. Pages MUST direct the agent to current product results and MUST NOT reproduce the usage listing, the workflow catalog, gate decision logic, or captured command output.

#### Scenario: Every required topic is present

r[cairn.agents_cli.topics.required]
- GIVEN the policy list of required topics
- WHEN registry admission runs over the embedded pages
- THEN each required topic MUST resolve to exactly one page
- AND a registry that lacks one MUST fail admission with a diagnostic naming the missing topic.

#### Scenario: Pages route to exact instructions

r[cairn.agents_cli.topics.routes]
- GIVEN the `workflows` page describes how work proceeds through a change
- WHEN an agent needs the exact current route for one artifact
- THEN the page MUST direct it to the entry guide and stage instruction commands
- AND the page MUST NOT restate those commands' decision rules.

### Requirement: The page registry is embedded and admitted by one pure function

r[cairn.agents_cli.registry] Cairn MUST embed every page at compile time from a Markdown file whose frontmatter contains exactly `name`, `summary`, `sees_also`, and `since`. One pure admission function MUST check the frontmatter grammar, unique names, the name pattern, required topics, `sees_also` targets, that `since` is not later than the CLI version, text encoding, and every policy bound. That function MUST run in the test suite, in a build check, and before each page lookup.

#### Scenario: A valid registry yields deterministic identities

r[cairn.agents_cli.registry.valid]
- GIVEN embedded pages that satisfy every admission rule
- WHEN admission runs twice
- THEN it MUST return the same sorted topic index, per-page BLAKE3 identities, and registry BLAKE3 identity
- AND `cli_version` in the page value MUST equal the version of the binary that embeds the pages.

#### Scenario: An invalid page fails the build check

r[cairn.agents_cli.registry.invalid]
- GIVEN a page with a missing or extra frontmatter key, a duplicate name, a `sees_also` target that does not exist, a `since` later than the CLI version, a control character, or a size above its bound
- WHEN admission runs
- THEN it MUST fail with a bounded diagnostic naming the page and the rule
- AND no page from that registry may be printed.

#### Scenario: A page file cannot be left out

r[cairn.agents_cli.registry.complete]
- GIVEN a Markdown file in the page directory that the embedded table omits, or a table entry whose file is absent
- WHEN the workspace is built and tested
- THEN the build or the registry test MUST fail.

### Requirement: Page bounds and non-claims are Nickel-owned

r[cairn.agents_cli.policy] Cairn MUST define the convention version, required topics, required orientation sections, page and echo bounds, pointer line, pointer candidates, and non-claims in a typed Nickel policy exported to a checked JSON projection that the binary bundles. Runtime MUST NOT evaluate Nickel, and the projection MUST NOT be part of the lifecycle policy that a project selects.

#### Scenario: The projection is fresh and bounded

r[cairn.agents_cli.policy.valid]
- GIVEN the Nickel source and its exported projection
- WHEN the freshness check and policy admission run
- THEN the projection MUST equal a new export of the source
- AND every bound MUST lie within the contract ceilings.

#### Scenario: A drifted or out-of-range projection is rejected

r[cairn.agents_cli.policy.invalid]
- GIVEN a projection that differs from its source, names an unknown schema, omits a non-claim, or sets a bound outside its ceiling
- WHEN the check or admission runs
- THEN it MUST fail before any page is admitted.

### Requirement: Machine mode nests the page value

r[cairn.agents_cli.machine] WHEN `cairn --machine agents [topic]` runs, Cairn MUST emit one machine envelope whose `result` is the same `cairn.agents.page.v1` value that `--format json` prints. IF the topic is unknown or the arguments are invalid, THEN the envelope MUST have `ok` false, `result` null, exit class `invalid_arguments`, an existing diagnostic code, empty controlled stderr, and process status 2.

#### Scenario: A machine page result is one envelope

r[cairn.agents_cli.machine.page]
- GIVEN a loadable machine-contract policy
- WHEN `cairn --machine agents readiness` runs
- THEN stdout MUST contain exactly one envelope with `ok` true and the page value as `result`
- AND the nested `page_blake3` MUST equal the value from `cairn agents readiness --format json`.

#### Scenario: A machine unknown topic is an argument failure

r[cairn.agents_cli.machine.unknown]
- GIVEN a loadable machine-contract policy
- WHEN `cairn --machine agents nosuch` runs
- THEN the envelope MUST report `invalid_arguments` with `ok` false
- AND the process status MUST be 2 with empty controlled stderr.

### Requirement: Every printed example executes

r[cairn.agents_cli.examples] Cairn MUST test every fenced `sh` example that the built binary prints from its pages. Each example MUST be one concrete `cairn` invocation without shell syntax or placeholders, MUST run by direct process execution in a disposable copy of a maintained fixture repository with a cleared environment and an empty home directory, and MUST exit with status 0 unless a repository-owned exception row declares another status for that exact page and argument list. A page named after a cataloged command MUST contain at least one example of that command.

#### Scenario: Current examples pass in a fresh fixture

r[cairn.agents_cli.examples.current]
- GIVEN the pages printed by the built binary and the maintained fixture repository
- WHEN the example oracle runs
- THEN every example MUST produce its declared status
- AND the home directory MUST remain empty and the fixture source MUST remain unchanged.

#### Scenario: A stale or unrunnable example fails the oracle

r[cairn.agents_cli.examples.stale]
- GIVEN an example that names a removed command or option, contains a placeholder, a pipe, a redirect, or a substitution, or exits with an undeclared status
- WHEN the example oracle runs
- THEN it MUST fail and name the page, the example, and the reason.

#### Scenario: An exception row cannot outlive its example

r[cairn.agents_cli.examples.exception]
- GIVEN an exception row whose page and argument list match no printed example
- WHEN the example oracle runs
- THEN it MUST fail.

### Requirement: Page lookup and pointer planning preserve the functional-core boundary

r[cairn.agents_cli.functional_boundary] Cairn MUST keep frontmatter parsing, registry admission, topic lookup, diagnostic lines, page value construction, pointer classification, planned bytes, and plan identity pure. The CLI MUST own argument reading, output streams, exit status, file observation, locking, and writes.

#### Scenario: Lookup is deterministic and effect-free

r[cairn.agents_cli.functional_boundary.pure]
- GIVEN the embedded sources, the bundled policy, and a topic argument
- WHEN the core admits the registry and resolves the topic
- THEN the result MUST be deterministic without filesystem, environment, process, clock, or network access.

#### Scenario: The shell performs one bounded write path

r[cairn.agents_cli.functional_boundary.shell]
- GIVEN the core returns a page or a diagnostic line
- WHEN the shell finishes the invocation
- THEN it MUST write the page to stdout or the line to stderr, never both
- AND it MUST set the exit status the contract defines.

### Requirement: Embedded guidance remains non-authoritative

r[cairn.agents_cli.boundary] Embedded pages, page identities, a passing example oracle, and a passing page-route test MUST NOT satisfy or weaken lifecycle gates, readiness, reviews, evidence requirements, sync, archive, or release readiness. The page value MUST carry the policy non-claims, and the orientation MUST state that pages grant no authority.

#### Scenario: Reading a page changes no lifecycle result

r[cairn.agents_cli.boundary.nonclaim]
- GIVEN an agent has printed every page and reports that it followed them
- WHEN Cairn evaluates validation, gates, readiness, sync, archive, or release readiness
- THEN every result MUST equal the result without those page reads.

#### Scenario: The command performs no external execution

r[cairn.agents_cli.boundary.effects]
- GIVEN any valid or invalid `cairn agents` invocation
- WHEN it runs
- THEN it MUST NOT call a model, a network endpoint, a package manager, or a shell interpreter
- AND it MUST NOT install a skill or plugin.

### Requirement: Agents CLI verification and documentation are complete

r[cairn.agents_cli.verification] The change MUST include positive and negative core, CLI, machine, registry, policy, example, first-contact, and claim-boundary tests, and MUST document the command, its exit contract, the page format, the bounds, the example oracle, and the non-claims.

#### Scenario: Positive and negative suites close the contract

r[cairn.agents_cli.verification.suites]
- GIVEN valid pages and malformed, duplicate, dangling, oversized, uncatalogued, and unrunnable fixtures
- WHEN focused tests and repository lifecycle checks run
- THEN valid cases MUST produce deterministic pages and identities
- AND invalid cases MUST fail with stable diagnostics.

#### Scenario: An agent can handle every documented outcome

r[cairn.agents_cli.verification.docs]
- GIVEN an agent or operator reads the documentation
- WHEN it meets status 0, status 2, a machine failure envelope, or a missing command in an older binary
- THEN the documentation MUST define the handling for each case.
