# Cairn utility work

This index connects five original change packages to their current operator guides. Native lifecycle records own completion state; this page is not completion evidence or a second task system.

| Change | Useful outcome | Current guide |
|---|---|---|
| `make-consumer-bootstrap-repeatable` | Install checked policy and local guidance without manual copying | [Consumer bootstrap](consumer-bootstrap-preview.md) |
| `unify-change-readiness-and-next-actions` | Inspect blockers and next actions in one report | [Change readiness](change-readiness.md) |
| `produce-check-evidence-with-stack-adapters` | Plan/run admitted checks and publish bound evidence | [Check evidence](check-evidence-producer.md) |
| `derive-change-verification-guidance` | See which declared checks a source change affects | [Verification guidance](verification-impact.md) |
| `expose-cross-repository-adoption-gaps` | Distinguish upstream delivery from consumer adoption | [Adoption report](adoption-report.md) |

The original packages used `spec-driven`. Bootstrap, readiness, and evidence production could start independently; verification guidance followed readiness and the evidence producer, and adoption reporting followed readiness. Metadata owns hard dependencies; priority alone does not create an edge.

## Original component review

These immutable revisions were review starting points, not the current dependency lockfile or automatic admission decisions. Use Cargo and Nix pins for current builds; [bootstrap dependency admission](bootstrap-dependencies.md) records that consumer's selected sources.

| Component | Source and immutable revision | Selected boundary |
|---|---|---|
| Nickel Export | `https://github.com/OnixResearch/nickel-export`, `257fafc1c746f1faf156207043a4c826bfb16d49` | Existing Cairn Nix pin. Declared input, evaluator, output, and freshness identities |
| Cap Root | `rad:z3cWBCK7VPbEmbL5MAvKJWKjCE745`, `8991e2572578c16e590c2f1c0915db6c46c5d9cb` | Lexical relative-path and leaf admission. Cairn retains directory capabilities and no-follow I/O |
| Durable File Publication | `rad:z3tAR4For7qw8ZirkJzoDw1VNDDLM`, `951c27f59003cea9bfdb40ed4d89653d50fada1f` | One-file publication. Cairn retains installation transactions, recovery, and ownership |
| Bounded Exec | `rad:z2CpqLFpdP36fZXYUK5ZNWxMibpCo`, `29dac88ecded94457572db3fdfaaaab95fa91525` | Child-process limits and teardown, through its published Git source |
| Kiln | `rad:z2wsvXm5S2sJGvuV1k5JHiwi1PbKE`, `5d99f4e9bb954743443e340baece31256b4c53f1` | CI candidate, attempt, provider, and result meaning. Cairn does not create another CI scheduler |
| Lattice | `https://github.com/OnixResearch/lattice`, `70496e67c7fd4a8b05914161a8e09de2759bebc8` | `lattice-workflow-contract` and workflow observations through Kiln-owned execution |
| Mantle | `https://github.com/OnixResearch/mantle`, `0bbab77e23ab95caa4e4184b9945cfaa5c8040e2` | `mantle-build-contract` and bounded build observations. Builds do not substitute for tests |
| Octet | `https://github.com/OnixResearch/octet`, `890f424cd7b1b2015f39c0eb5747f1bd1e576028` | Source-analysis and checked-path evidence under the selected exact scope |
| Valence | `https://github.com/OnixResearch/valence`, `e40c76b4d2070a29636e00c85c0dff93f03dba2f` | Evidence identity, roles, linkage, spans, and non-claims |
| Workspace dependency tools | Workspace root commit `22515fb7bc01d378312053d389d4bbdd55637a50` | `stack-deps` audit/reconciliation and `stack-doctor` saved observations. No source import into Cairn |


Workspace dependency tools remain external producers whose identities belong in supplied receipts. Sibling checkout paths are research locators, never product dependencies. New adoption requires published source review, matching Cargo/Nix revisions, notices, and consumer conformance evidence. Owner-authorized reuse of exclusively owned source does not change public licenses or cover third-party material.

## Boundaries retained by the program

Reuse Cairn's existing lifecycle models and Valence's evidence linkage where applicable. Kiln owns CI state; Lattice owns execution. This work adds no scheduler, worker placement, retries, daemon, or runtime Nickel evaluation to ordinary lifecycle commands. CLI and MCP expose the reports; future views consume the same receipts.

The original review deferred `schema-identity-core` (`dace0c70eef55baaaa1af2c9162a7f64d629299a`), Choregraph, and Campaign adoption. Bootstrap needed explicit compatibility, while Cairn already owned the required dependency model.

Separate plans named `gate-compiler-bound-code-evidence` (`plan/rust-content-identity`) and `require-candidate-bound-rust-assurance` (`plan/rust-assurance-6b781b9`) were excluded from this program's dependencies. Their branch names do not establish current integration or APIs.

## Verify utility

Retain positive and negative fixtures, exact source/cohort identities, commands, and observations. Planning gates establish document conformance, not implementation success.

The initial pilots use Cairn itself, a disposable Kiln consumer, and saved Cairn-to-Octet/Octet-to-Lattice adoption observations. They do not mutate those remote repositories. Measure first-use success, time to a correct next action, manual receipt edits, command errors, and stale-evidence rejection. Task, archive, and generated-file counts do not establish utility. Repository owners retain implementation, integration, and release decisions.
