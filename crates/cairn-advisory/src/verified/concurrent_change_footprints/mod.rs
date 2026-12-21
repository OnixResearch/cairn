//! Advisory concurrent-change compatibility obligations from semantic footprints.
//!
//! A change footprint names exact source and intent revisions, the typed
//! requirement revisions it changes or consumes, the guarantees it changes, the
//! assumptions it consumes, the invariants it commits to, the obligations it
//! invalidates, the interfaces and configurations it touches, and the scope it
//! explicitly does not know. The analyzer derives interactions between two
//! declared footprints and emits one compatibility obligation for the exact
//! combined candidate.
//!
//! This module is deliberately not an authority. A derived obligation is a
//! review surface: it never resolves a native requirement, refreshes evidence,
//! transfers a receipt, authorizes a merge or release, or changes any gate,
//! readiness, verification-role, collaboration-resolution or
//! verification-impact decision. Individual receipts remain individually
//! scoped, and a finite implication result covers only the declared finite
//! universe and admitted bounds.
// r[impl cairn.concurrent_footprints.footprint]

pub const FOOTPRINT_SCHEMA_V1: &str = "cairn.change-footprint.v1";
pub const CASE_SCHEMA_V1: &str = "cairn.concurrent-change-case.v1";
pub const POLICY_SCHEMA_V1: &str = "cairn.concurrent-change-footprints-policy.v1";
pub const REPORT_SCHEMA_V1: &str = "cairn.concurrent-change-footprints-report.v1";
pub const FOOTPRINTS_PRODUCER: &str = "cairn.concurrent-footprints.v1";
// r[impl cairn.concurrent_footprints.independence]
pub const CONCURRENT_FOOTPRINTS_BOUNDARY: &str = "Advisory concurrent-change compatibility analysis only: a derived interaction is a declared-footprint inference, not behavioral independence, implementation correctness or merge permission. A finite implication result covers only one declared finite universe, admitted observable tables and policy bounds. A satisfiability witness is one model; it establishes no preservation over all admitted compositions. Individual receipts stay individually scoped and never discharge a combined-candidate obligation. Invariant preservation never implies commutativity. Textual collaboration conflict resolution, verification-impact, native applicability validators, readiness states, gates and lifecycle decisions retain their own authority and remain independently usable.";

const MAX_CHANGES_CEILING: usize = 64;
const MAX_REVISIONS_CEILING: usize = 256;
const MAX_ASSUMPTIONS_CEILING: usize = 512;
const MAX_GUARANTEES_CEILING: usize = 512;
const MAX_INVARIANTS_CEILING: usize = 512;
const MAX_INVALIDATIONS_CEILING: usize = 512;
const MAX_INTERFACES_CEILING: usize = 512;
const MAX_UNKNOWN_CEILING: usize = 64;
const MAX_COMPOSITIONS_CEILING: usize = 64;
const MAX_EVIDENCE_CEILING: usize = 1024;
const MAX_CONDITIONS_CEILING: usize = 256;
const MAX_DOMAIN_VALUES_CEILING: usize = 256;
const MAX_WORLDS_CEILING: u64 = 1_048_576;
const MAX_STEPS_CEILING: u64 = 10_000_000;
const MAX_DEPTH_CEILING: usize = 64;

const GUARANTEE_IDENTITY_DOMAIN_V1: &str = "cairn.concurrent-footprint-guarantee.v1";
const INVARIANT_IDENTITY_DOMAIN_V1: &str = "cairn.concurrent-footprint-invariant.v1";
const INTERACTION_IDENTITY_DOMAIN_V1: &str = "cairn.compatibility-interaction.v1";
const CANDIDATE_IDENTITY_DOMAIN_V1: &str = "cairn.combined-change-candidate.v1";
const OBLIGATION_IDENTITY_DOMAIN_V1: &str = "cairn.compatibility-obligation.v1";
const INPUT_IDENTITY_DOMAIN_V1: &str = "cairn.concurrent-change-input.v1";

mod eval;
mod finite;
mod interactions;
mod obligations;
mod parse;
mod types;

pub use eval::analyze_concurrent_changes;
pub use parse::{footprint_guarantee_identity, invariant_statement_identity};
pub use types::*;

// r[impl cairn.concurrent_footprints.conformance]
#[cfg(test)]
mod tests;
