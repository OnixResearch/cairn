# Why

A change owner preparing a parser fix needs to know whether someone is waiting for a decision on that parser, not whether there is an unrelated concern elsewhere in the tree. Reading every review thread on each readiness call is costly; treating every comment as a failing check is worse.

# What Changes

Project the admitted open annotations onto a selected change footprint, or an explicitly selected repository scope. An explicit probe run produces a bounded saved result. Opted-in readiness views identify blockers, decision requests, changed spans and reconsideration conditions without running a probe. Nickel, not the author of a `.qual` line, selects whether a declared check is advisory or required.

# Impact

Current consumers: change owners using `readiness` and agents resuming `observe readiness`. Capability payload: before sync of a parser change, show the open blocker whose recorded lines changed and the exact receipt to refresh. A release team can require that narrow check without changing what counts as completion evidence. No setup or extra artifact for a project that leaves the feature off. One repository; the saved-probe and readiness maintainers own the adapter, not another review service.

# Repeatability evidence

Replay one saved declaration across identical roots, then change just a selected line, append a resolve, move a footprint boundary and change policy. Check the stale/refresh path and unchanged results on an unrelated out-of-scope edit. Compare advisory and required runs with identical annotation facts. Verify that a passing projection cannot heal a failing completion validator.

# Out of Scope

Depends on `add-ambient-code-annotations` for wire admission, graph state and freshness. No duplicate parser, lifecycle stage, score, tag language, automatic receipt creation, remote dependency scan, scheduler or authority transfer. An empty result does not prove review coverage.
