# Developer-loop profiles

A developer-loop profile defines a small local check set, target, toolchain, latency budget, effect posture, cache policy, and outstanding full gates.

```bash
cairn developer-loop list
cairn developer-loop plan cairn-local
```

These read-only commands list profiles and produce ordered steps with a `plan_hash`; they do not run the checks. Cairn's `cairn-local` profile selects `fmt`, `validate`, and `traceability`.

## Verify externally produced results

```text
cairn developer-loop verify cairn-local \
  --receipt loop-receipt.json --subject-hash BLAKE3_SUBJECT \
  --dependency-hash BLAKE3_DEP --root .
```

Verification checks current subject, dependency, policy, target, toolchain, profile, required check results, duration, diagnostics, and posture. See [check evidence production](check-evidence-producer.md) for the supported execution path.

| Field | What verification establishes | What remains external |
|---|---|---|
| Named budget | Supplied duration fits the policy budget | Clock accuracy, future speed, other machines |
| Cache identity | BLAKE3 key binds profile, subject, dependencies, target, toolchain, policy, and checks | Cache storage, eviction, build correctness |
| Effect posture | Admitted state such as `declared`, `externally_enforced`, `observed`, `unavailable`, or `not_proven` | Actual sandboxing and effects |
| Full gates | References to checks still required | Separate current evidence for those gates |

An enforced-posture claim without enforcement evidence is rejected. A passing local receipt does not satisfy archive, release readiness, full repository checks, or proofs, and does not prove correctness or test sufficiency.

Roc inspired the focus on fast feedback; Cairn does not promise one universal latency target.

<!-- r[impl cairn.developer_loop_profiles.verification] -->
<!-- r[impl cairn.developer_loop_profiles.docs] -->
<!-- r[verify cairn.developer_loop_profiles.boundary] -->
