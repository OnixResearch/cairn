//! Advisory semantic revision classification.
//!
//! This module compares two exact native requirement revisions, or two declared
//! acceptance-policy fragments, under an explicit finite correspondence. It
//! reports whether the new obligation is editorial, clarifying, stronger,
//! weaker, incompatible, or undetermined. It never transfers evidence, never
//! marks an old receipt current, and never mutates lifecycle state.

pub const REVISION_CLASSIFICATION_POLICY_SCHEMA_V1: &str =
    "cairn.revision-classification-policy.v1";
pub const REQUIREMENT_REVISION_REQUEST_SCHEMA_V1: &str = "cairn.requirement-revision-comparison.v1";
pub const POLICY_REVISION_REQUEST_SCHEMA_V1: &str = "cairn.policy-revision-comparison.v1";
pub const REQUIREMENT_REVISION_REPORT_SCHEMA_V1: &str = "cairn.requirement-revision-report.v1";
pub const POLICY_REVISION_REPORT_SCHEMA_V1: &str = "cairn.policy-revision-report.v1";
pub const ACCEPTANCE_FRAGMENT_SCHEMA_V1: &str = "cairn.acceptance-fragment.v1";
pub const EVIDENCE_TRANSFER_SCHEMA_V1: &str = "cairn.evidence-transfer-request.v1";
pub const SUPPORTED_POLICY_FRAGMENT_V1: &str =
    "named-required-checks.evidence-roles.assumption-sets.v1";
pub const REVISION_CLASSIFIER_PRODUCER: &str = "cairn.revision-classifier.v1";
pub const TRANSFER_DISABLED_REASON: &str =
    "automated evidence transfer is disabled until its admission rules and consumers are separately qualified";
// r[impl cairn.revision_classification.inspection]
pub const REVISION_CLASSIFICATION_BOUNDARY: &str = "Advisory semantic comparison only: classification does not discharge any obligation, omit required checks, authorize release, transfer or refresh evidence, or change any native completion, readiness, verification-role or gate decision. A finite implication result covers only the declared common domains, observable correspondence, assumptions and bounds. Original evidence applicability validators remain authoritative, and an old receipt stays stale after every requirement revision, including a semantically equivalent edit.";

const MAX_DOMAINS_CEILING: usize = 64;
const MAX_OBSERVABLES_CEILING: usize = 64;
const MAX_DOMAIN_VALUES_CEILING: usize = 256;
const MAX_WORLDS_CEILING: u64 = 1_048_576;
const MAX_STEPS_CEILING: u64 = 10_000_000;
const MAX_EVIDENCE_CEILING: usize = 1_024;
const MAX_POLICY_CHECKS_CEILING: usize = 128;
const MAX_POLICY_ROLES_CEILING: usize = 64;
const MAX_POLICY_ASSUMPTIONS_CEILING: usize = 64;
const MAX_POLICY_ASSUMPTION_SETS_CEILING: usize = 4_096;
const MAX_POLICY_ACCEPTED_CEILING: u64 = 10_000_000;

mod compare;
mod eval;
mod parse;
mod policy_revisions;
mod types;

pub use compare::compare_requirement_revisions;
pub use eval::{
    replay_requirement_witness, RequirementWitnessReplayRequest, RevisionWitnessReplay,
};
pub use policy_revisions::{
    candidate_accepted, compare_policy_revisions, plan_evidence_transfer, replay_policy_witness,
    PolicyWitnessReplay,
};
pub use types::*;

#[cfg(test)]
mod tests;
