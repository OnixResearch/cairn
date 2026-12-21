use std::collections::{BTreeMap, BTreeSet};

use cairn_core::verified::content_bound_requirement_registry::ContentBoundRequirementRow;
use serde::{Deserialize, Serialize};

use super::super::scoped_claim_derivations::ScopedClaim;
use super::super::typed_requirement_contracts::{
    CorrespondenceReview, NormalizedContract, SemanticContract, SemanticProfile,
};
use super::{
    MAX_DOMAINS_CEILING, MAX_DOMAIN_VALUES_CEILING, MAX_EVIDENCE_CEILING, MAX_OBSERVABLES_CEILING,
    MAX_POLICY_ACCEPTED_CEILING, MAX_POLICY_ASSUMPTIONS_CEILING,
    MAX_POLICY_ASSUMPTION_SETS_CEILING, MAX_POLICY_CHECKS_CEILING, MAX_POLICY_ROLES_CEILING,
    MAX_STEPS_CEILING, MAX_WORLDS_CEILING, REVISION_CLASSIFICATION_POLICY_SCHEMA_V1,
    TRANSFER_DISABLED_REASON,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", content = "detail", rename_all = "snake_case")]
pub enum RevisionClassificationError {
    Unsupported(String),
    InvalidInput(String),
    RevisionMismatch(String),
    InvalidCorrespondence(String),
    InvalidPolicy(String),
    BoundExhaustion(String),
    Serialization(String),
}

impl RevisionClassificationError {
    #[must_use]
    pub fn outcome(&self) -> &'static str {
        match self {
            Self::Unsupported(_) => "unsupported",
            Self::InvalidInput(_) => "invalid_input",
            Self::RevisionMismatch(_) => "revision_mismatch",
            Self::InvalidCorrespondence(_) => "invalid_correspondence",
            Self::InvalidPolicy(_) => "invalid_policy",
            Self::BoundExhaustion(_) => "bound_exhaustion",
            Self::Serialization(_) => "serialization",
        }
    }
}

impl std::fmt::Display for RevisionClassificationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {self:?}", self.outcome())
    }
}

impl std::error::Error for RevisionClassificationError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionClassificationPolicy {
    pub schema: String,
    pub comparison: ComparisonBounds,
    pub policy_fragment: PolicyFragmentBounds,
    pub transfer: TransferPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComparisonBounds {
    pub max_domains: usize,
    pub max_observables: usize,
    pub max_domain_values: usize,
    pub max_worlds: u64,
    pub max_steps: u64,
    pub max_evidence: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyFragmentBounds {
    pub max_checks: usize,
    pub max_roles: usize,
    pub max_assumptions: usize,
    pub max_assumption_sets: usize,
    pub max_accepted: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferPolicy {
    pub enabled: bool,
    pub admission_rules: Vec<String>,
}

impl RevisionClassificationPolicy {
    // r[impl cairn.revision_classification.bounds]
    pub fn admit(&self) -> Result<(), RevisionClassificationError> {
        if self.schema != REVISION_CLASSIFICATION_POLICY_SCHEMA_V1 {
            return Err(RevisionClassificationError::Unsupported(format!(
                "unsupported revision classification policy schema {}",
                self.schema
            )));
        }
        let comparison = &self.comparison;
        if comparison.max_domains == 0
            || comparison.max_domains > MAX_DOMAINS_CEILING
            || comparison.max_observables == 0
            || comparison.max_observables > MAX_OBSERVABLES_CEILING
            || comparison.max_domain_values == 0
            || comparison.max_domain_values > MAX_DOMAIN_VALUES_CEILING
            || comparison.max_worlds == 0
            || comparison.max_worlds > MAX_WORLDS_CEILING
            || comparison.max_steps == 0
            || comparison.max_steps > MAX_STEPS_CEILING
            || comparison.max_evidence == 0
            || comparison.max_evidence > MAX_EVIDENCE_CEILING
        {
            return Err(RevisionClassificationError::BoundExhaustion(
                "comparison bounds are outside supported implementation ceilings".into(),
            ));
        }
        let fragment = &self.policy_fragment;
        if fragment.max_checks == 0
            || fragment.max_checks > MAX_POLICY_CHECKS_CEILING
            || fragment.max_roles == 0
            || fragment.max_roles > MAX_POLICY_ROLES_CEILING
            || fragment.max_assumptions == 0
            || fragment.max_assumptions > MAX_POLICY_ASSUMPTIONS_CEILING
            || fragment.max_assumption_sets == 0
            || fragment.max_assumption_sets > MAX_POLICY_ASSUMPTION_SETS_CEILING
            || fragment.max_accepted == 0
            || fragment.max_accepted > MAX_POLICY_ACCEPTED_CEILING
        {
            return Err(RevisionClassificationError::BoundExhaustion(
                "policy fragment bounds are outside supported implementation ceilings".into(),
            ));
        }
        // r[impl cairn.revision_classification.transfer_disabled]
        if self.transfer.enabled {
            return Err(RevisionClassificationError::Unsupported(
                TRANSFER_DISABLED_REASON.into(),
            ));
        }
        let mut rules = BTreeSet::new();
        for rule in &self.transfer.admission_rules {
            if rule.trim().is_empty() {
                return Err(RevisionClassificationError::InvalidPolicy(
                    "transfer admission rule identifiers must be non-empty".into(),
                ));
            }
            if !rules.insert(rule.as_str()) {
                return Err(RevisionClassificationError::InvalidPolicy(format!(
                    "duplicate transfer admission rule {rule}"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionBinding {
    pub old_requirement_row_blake3: String,
    pub new_requirement_row_blake3: String,
    pub old_interpretation_blake3: String,
    pub new_interpretation_blake3: String,
    pub old_mapping_blake3: String,
    pub new_mapping_blake3: String,
    pub old_contract_blake3: String,
    pub new_contract_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionContext {
    pub subject_blake3: String,
    pub policy_blake3: String,
    pub target: String,
    pub environment: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueCorrespondence {
    pub common: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainCorrespondence {
    pub old_domain: Option<String>,
    pub new_domain: Option<String>,
    pub values: Vec<ValueCorrespondence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservableCorrespondence {
    pub old: Option<String>,
    pub new: Option<String>,
    pub arguments: Vec<String>,
    pub result: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionMapping {
    pub domains: BTreeMap<String, DomainCorrespondence>,
    pub observables: BTreeMap<String, ObservableCorrespondence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrespondenceInputs {
    pub old: Option<CorrespondenceReview>,
    pub new: Option<CorrespondenceReview>,
    pub authorized_reviewers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetainedEvidence {
    pub evidence_blake3: String,
    pub receipt_blake3: String,
    pub claim: ScopedClaim,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementRevisionRequest {
    pub schema: String,
    pub profile: SemanticProfile,
    pub old_native_requirement: ContentBoundRequirementRow,
    pub new_native_requirement: ContentBoundRequirementRow,
    pub old_contract: SemanticContract,
    pub new_contract: SemanticContract,
    pub binding: RevisionBinding,
    pub context: RevisionContext,
    pub mapping: RevisionMapping,
    pub correspondence: CorrespondenceInputs,
    pub retained_evidence: Vec<RetainedEvidence>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisionClass {
    Editorial,
    Clarifying,
    Strengthening,
    Weakening,
    Incompatible,
    Undetermined,
}

impl RevisionClass {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Editorial => "editorial",
            Self::Clarifying => "clarifying",
            Self::Strengthening => "strengthening",
            Self::Weakening => "weakening",
            Self::Incompatible => "incompatible",
            Self::Undetermined => "undetermined",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisionRelation {
    Equivalent,
    Stronger,
    Weaker,
    Incomparable,
    Unknown,
}

impl RevisionRelation {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Equivalent => "equivalent",
            Self::Stronger => "stronger",
            Self::Weaker => "weaker",
            Self::Incomparable => "incomparable",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormulaRelation {
    Equivalent,
    Strengthened,
    Weakened,
    Incomparable,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetRelation {
    Equivalent,
    Tightened,
    Widened,
    Incomparable,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReuseDecision {
    Reusable,
    NotReusable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnsupportedDifference {
    pub code: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InconclusiveEvidence {
    pub code: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundContract {
    pub normalized: NormalizedContract,
    pub profile: SemanticProfile,
    pub correspondence_blake3: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructuralDelta {
    pub determined: bool,
    pub statement_changed: bool,
    pub assumptions_changed: bool,
    pub activation_changed: bool,
    pub guarantee_changed: bool,
    pub domains_changed: bool,
    pub observables_changed: bool,
    pub profile_bounds_changed: bool,
    pub editorial_eligible: bool,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessValue {
    pub domain: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessRow {
    pub arguments: Vec<WitnessValue>,
    pub value: WitnessValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessWorld {
    pub observables: BTreeMap<String, Vec<WitnessRow>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SideTruths {
    pub assumption_values: Vec<bool>,
    pub assumptions_hold: bool,
    pub activated: bool,
    pub guarantee_holds: bool,
    pub obligation_holds: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImplicationWitness {
    pub premise_side: String,
    pub conclusion_side: String,
    pub world: WitnessWorld,
    pub premise: SideTruths,
    pub conclusion: SideTruths,
    pub world_blake3: String,
    pub explanation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImplicationResult {
    pub direction: String,
    pub premise: String,
    pub conclusion: String,
    pub holds: Option<bool>,
    pub complete: bool,
    pub witness: Option<ImplicationWitness>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommonObservableReport {
    pub arguments: Vec<String>,
    pub result: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionSearchBasis {
    pub common_domains: BTreeMap<String, Vec<String>>,
    pub common_observables: BTreeMap<String, CommonObservableReport>,
    pub world_count: u64,
    pub worlds_checked: u64,
    pub steps: u64,
    pub max_worlds: u64,
    pub max_steps: u64,
    pub complete: bool,
    pub conclusive: bool,
    pub basis: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssumptionGuaranteeDelta {
    pub assumptions: FormulaRelation,
    pub activation: FormulaRelation,
    pub guarantee: FormulaRelation,
    pub obligation: RevisionRelation,
    pub guarantee_structurally_equal: bool,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceReuseDecision {
    pub evidence_blake3: String,
    pub receipt_blake3: String,
    pub claim_id: String,
    pub claim_kind: String,
    pub proposition: String,
    pub new_obligation: String,
    pub decision: ReuseDecision,
    pub old_receipt_current: bool,
    pub applicability_current: bool,
    pub requires_new_derivation: bool,
    pub transfer_allowed: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrespondenceStatus {
    pub old: String,
    pub new: String,
    pub old_review_blake3: Option<String>,
    pub new_review_blake3: Option<String>,
    pub authorized_reviewers: Vec<String>,
    pub authenticity: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferPolicyStatus {
    pub enabled: bool,
    pub admission_rules: Vec<String>,
    pub automated_transfer: String,
}

// r[impl cairn.revision_classification.conformance]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementComparisonReport {
    pub schema: String,
    pub advisory: bool,
    pub producer: String,
    pub classification_policy_blake3: String,
    pub classification: RevisionClass,
    pub relation: RevisionRelation,
    pub reason: String,
    pub old: BoundContract,
    pub new: BoundContract,
    pub binding: RevisionBinding,
    pub context: RevisionContext,
    pub mapping: RevisionMapping,
    pub structural: Option<StructuralDelta>,
    pub assumption_guarantee: Option<AssumptionGuaranteeDelta>,
    pub implications: Vec<ImplicationResult>,
    pub search: Option<RevisionSearchBasis>,
    pub evidence_reuse: Vec<EvidenceReuseDecision>,
    pub correspondence: CorrespondenceStatus,
    pub transfer: TransferPolicyStatus,
    pub unsupported: Option<UnsupportedDifference>,
    pub inconclusive: Option<InconclusiveEvidence>,
    pub input_blake3: String,
    pub report_blake3: String,
    pub boundary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceUniverse {
    pub checks: BTreeSet<String>,
    pub evidence_roles: BTreeSet<String>,
    pub assumptions: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptanceFragment {
    pub schema: String,
    pub fragment: String,
    pub required_checks: BTreeSet<String>,
    pub evidence_roles: BTreeSet<String>,
    pub assumption_sets: Vec<BTreeSet<String>>,
    pub universe: EvidenceUniverse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyRevisionBinding {
    pub old_policy_blake3: String,
    pub new_policy_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyRevisionRequest {
    pub schema: String,
    pub binding: PolicyRevisionBinding,
    pub old: AcceptanceFragment,
    pub new: AcceptanceFragment,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceCandidate {
    pub checks: Vec<String>,
    pub evidence_role: String,
    pub assumptions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetInclusion {
    pub direction: String,
    pub holds: bool,
    pub vacuous: bool,
    pub witness: Option<EvidenceCandidate>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyFragmentReport {
    pub fragment_blake3: String,
    pub required_checks: Vec<String>,
    pub evidence_roles: Vec<String>,
    pub assumption_sets: Vec<Vec<String>>,
    pub accepted_count: Option<u64>,
    pub feasible: bool,
    pub accepted_empty: bool,
    pub count_within_bound: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceUniverseReport {
    pub checks: Vec<String>,
    pub evidence_roles: Vec<String>,
    pub assumptions: Vec<String>,
    pub candidate_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyFeasibility {
    pub old_feasible: bool,
    pub new_feasible: bool,
    pub old_accepted_empty: bool,
    pub new_accepted_empty: bool,
    pub vacuous_inclusion: bool,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyStructuralDelta {
    pub determined: bool,
    pub required_checks_changed: bool,
    pub evidence_roles_changed: bool,
    pub assumption_sets_changed: bool,
    pub universe_changed: bool,
    pub editorial_eligible: bool,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyComparisonReport {
    pub schema: String,
    pub advisory: bool,
    pub producer: String,
    pub classification_policy_blake3: String,
    pub classification: RevisionClass,
    pub relation: SetRelation,
    pub reason: String,
    pub supported_fragment: String,
    pub binding: PolicyRevisionBinding,
    pub universe: EvidenceUniverseReport,
    pub old: PolicyFragmentReport,
    pub new: PolicyFragmentReport,
    pub inclusion: Vec<SetInclusion>,
    pub feasibility: PolicyFeasibility,
    pub structural: PolicyStructuralDelta,
    pub unsupported: Option<UnsupportedDifference>,
    pub inconclusive: Option<InconclusiveEvidence>,
    pub input_blake3: String,
    pub report_blake3: String,
    pub boundary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceTransferRequest {
    pub schema: String,
    pub evidence_blake3: String,
    pub old_claim_blake3: String,
    pub new_claim_blake3: String,
    pub comparison_report_blake3: String,
    pub subject_blake3: String,
    pub environment: String,
    pub assumptions: BTreeSet<String>,
}

/// Future transfer record shape. It is intentionally not produced by this
/// implementation: transfer requires a new derivation and separate qualification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceTransferRecord {
    pub schema: String,
    pub evidence_blake3: String,
    pub old_claim_blake3: String,
    pub new_claim_blake3: String,
    pub comparison_report_blake3: String,
    pub subject_blake3: String,
    pub environment: String,
    pub assumptions: BTreeSet<String>,
    pub record_blake3: String,
}
