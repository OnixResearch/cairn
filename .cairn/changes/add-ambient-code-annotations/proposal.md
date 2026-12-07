# Why

A reviewer notices that a parser drops its last field. The parser is not in the current diff. Filing a change just to record the line is expensive; a chat message loses both the line and the reason to look again. A local annotation should cost one command and survive the next handoff.

# What Changes

Add `cairn annotate record concern src/parser.rs:42 "Last field is dropped"`. It appends a Qualifier-compatible observation beside the source. `review` compares the originally selected lines, not the commit date; `threads` explains which observation is still live. Replies, replacements and closures add lines. Only maintenance operations require previews.

# Impact

Current consumers: maintainers reading code outside a PR and agents handing off an unresolved observation or a rejected alternative. Capability payload: a second reviewer can find that exact concern after a merge, see whether its lines have changed and reply without a server, change package or evidence file. Cairn core/CLI maintainers own the reader, writer and read-only MCP views; [Metabox](https://qualifier.dev/metabox/) owns the wire identity. One repository changes; no coordinated consumer rollout.

# Repeatability evidence

Retain pinned Qualifier v0.8.0 input lines and expected IDs, explicit timestamps, source bytes and expected derived rows. Replay before/after an edit outside the span, an edit on the line, a removal, and a union merge in either order. Check that a bad last batch item and a stale compaction preview leave the original log intact. These are implementation acceptance cases, not results claimed by this proposal.

# Out of Scope

No readiness policy, saved probes, obligatory annotations, remote store, reputation score or evidence of correctness. A `waiver` does not waive a Cairn requirement. Detached source review, signing and formal verification keep their existing authority.
