use std::collections::{BTreeMap, BTreeSet};

use cairn_core::verified::content_bound_requirement_registry::ContentBoundRequirementRow;
use serde::{Deserialize, Serialize};

use super::super::typed_requirement_contracts::{
    FiniteExpr, ObservableRow, SemanticContract, SemanticProfile,
};
use super::{
    MAX_ASSUMPTIONS_CEILING, MAX_CHANGES_CEILING, MAX_COMPOSITIONS_CEILING, MAX_CONDITIONS_CEILING,
    MAX_DEPTH_CEILING, MAX_DOMAIN_VALUES_CEILING, MAX_EVIDENCE_CEILING, MAX_GUARANTEES_CEILING,
    MAX_INTERFACES_CEILING, MAX_INVALIDATIONS_CEILING, MAX_INVARIANTS_CEILING,
    MAX_REVISIONS_CEILING, MAX_STEPS_CEILING, MAX_UNKNOWN_CEILING, MAX_WORLDS_CEILING,
    POLICY_SCHEMA_V1,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", content = "detail", rename_all = "snake_case")]
pub enum FootprintError {
    Unsupported(String),
    InvalidInput(String),
    RevisionMismatch(String),
    BoundExhaustion(String),
    Serialization(String),
}

impl FootprintError {
    #[must_use]
    pub fn outcome(&self) -> &'static str {
        match self {
            Self::Unsupported(_) => "unsupported",
            Self::InvalidInput(_) => "invalid_input",
            Self::RevisionMismatch(_) => "revision_mismatch",
            Self::BoundExhaustion(_) => "bound_exhaustion",
            Self::Serialization(_) => "serialization",
        }
    }
}

impl std::fmt::Display for FootprintError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {self:?}", self.outcome())
    }
}

impl std::error::Error for FootprintError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintPolicy {
    pub schema: String,
    pub bounds: FootprintBounds,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintBounds {
    pub max_changes: usize,
    pub max_revisions: usize,
    pub max_assumptions: usize,
    pub max_guarantees: usize,
    pub max_invariants: usize,
    pub max_invalidations: usize,
    pub max_interfaces: usize,
    pub max_unknown: usize,
    pub max_compositions: usize,
    pub max_evidence: usize,
    pub max_conditions: usize,
    pub max_domain_values: usize,
    pub max_worlds: u64,
    pub max_steps: u64,
    pub max_depth: usize,
}

impl FootprintPolicy {
    // r[impl cairn.concurrent_footprints.bounds]
    pub fn admit(&self) -> Result<(), FootprintError> {
        if self.schema != POLICY_SCHEMA_V1 {
            return Err(FootprintError::Unsupported(format!(
                "unsupported concurrent change footprints policy schema {}",
                self.schema
            )));
        }
        let bounds = &self.bounds;
        let within = bounds.max_changes > 0
            && bounds.max_changes <= MAX_CHANGES_CEILING
            && bounds.max_revisions > 0
            && bounds.max_revisions <= MAX_REVISIONS_CEILING
            && bounds.max_assumptions > 0
            && bounds.max_assumptions <= MAX_ASSUMPTIONS_CEILING
            && bounds.max_guarantees > 0
            && bounds.max_guarantees <= MAX_GUARANTEES_CEILING
            && bounds.max_invariants > 0
            && bounds.max_invariants <= MAX_INVARIANTS_CEILING
            && bounds.max_invalidations > 0
            && bounds.max_invalidations <= MAX_INVALIDATIONS_CEILING
            && bounds.max_interfaces > 0
            && bounds.max_interfaces <= MAX_INTERFACES_CEILING
            && bounds.max_unknown > 0
            && bounds.max_unknown <= MAX_UNKNOWN_CEILING
            && bounds.max_compositions > 0
            && bounds.max_compositions <= MAX_COMPOSITIONS_CEILING
            && bounds.max_evidence > 0
            && bounds.max_evidence <= MAX_EVIDENCE_CEILING
            && bounds.max_conditions > 0
            && bounds.max_conditions <= MAX_CONDITIONS_CEILING
            && bounds.max_domain_values > 0
            && bounds.max_domain_values <= MAX_DOMAIN_VALUES_CEILING
            && bounds.max_worlds > 0
            && bounds.max_worlds <= MAX_WORLDS_CEILING
            && bounds.max_steps > 0
            && bounds.max_steps <= MAX_STEPS_CEILING
            && bounds.max_depth > 0
            && bounds.max_depth <= MAX_DEPTH_CEILING;
        if !within {
            return Err(FootprintError::BoundExhaustion(
                "concurrent change footprints policy bounds are empty or exceed the implementation ceilings"
                    .into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeIdentity {
    pub change_id: String,
    pub source_revision: String,
    pub intent_revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum StatementForm {
    Finite { expression: FiniteExpr },
    Informal { statement: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuaranteeStatement {
    pub requirement_id: String,
    pub form: StatementForm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuaranteeChange {
    Strengthened,
    Weakened,
    Replaced,
    Removed,
    Preserved,
    Unknown,
}

impl GuaranteeChange {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Strengthened => "strengthened",
            Self::Weakened => "weakened",
            Self::Replaced => "replaced",
            Self::Removed => "removed",
            Self::Preserved => "preserved",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangedGuarantee {
    pub id: String,
    pub previous: Option<GuaranteeStatement>,
    pub current: Option<GuaranteeStatement>,
    pub change: GuaranteeChange,
    pub affected_claims: Vec<String>,
    pub interfaces: Vec<String>,
    pub configurations: Vec<String>,
    pub unknown: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssumptionDependency {
    Strict,
    Monotone,
}

impl AssumptionDependency {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Monotone => "monotone",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumedAssumption {
    pub id: String,
    pub requirement_id: String,
    pub consumed_change: String,
    pub consumed_guarantee: String,
    pub consumed_identity: String,
    pub dependency: AssumptionDependency,
    pub meaning: String,
    pub finite_predicate: Option<FiniteExpr>,
    pub evidence_basis: Vec<String>,
    pub configurations: Vec<String>,
    pub unknown: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntegrationCondition {
    pub id: String,
    pub statement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreservedInvariant {
    pub id: String,
    pub requirement_id: String,
    pub commitment: StatementForm,
    pub interfaces: Vec<String>,
    pub configurations: Vec<String>,
    pub under_assumptions: Vec<String>,
    pub required_conditions: Vec<IntegrationCondition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvalidatedObligation {
    pub id: String,
    pub requirement_id: String,
    pub obligation: String,
    pub interfaces: Vec<String>,
    pub configurations: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceBasis {
    pub id: String,
    pub requirement_id: String,
    pub obligations: Vec<String>,
    pub claims: Vec<String>,
    pub assumptions: Vec<String>,
    pub configurations: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterfaceChange {
    Add,
    Modify,
    Remove,
    Unknown,
}

impl InterfaceChange {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Modify => "modify",
            Self::Remove => "remove",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AffectedInterface {
    pub id: String,
    pub configuration_blake3: String,
    pub change_kind: InterfaceChange,
    pub operation: String,
    pub order_sensitive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownKind {
    IncompleteFootprint,
    UnsupportedInterpretation,
    InformalBehavior,
    BoundedExploration,
    Other,
}

impl UnknownKind {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::IncompleteFootprint => "incomplete_footprint",
            Self::UnsupportedInterpretation => "unsupported_interpretation",
            Self::InformalBehavior => "informal_behavior",
            Self::BoundedExploration => "bounded_exploration",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnknownScope {
    pub scope: String,
    pub kind: UnknownKind,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintRevision {
    pub requirement: ContentBoundRequirementRow,
    pub contract: SemanticContract,
    pub interpretation_blake3: String,
    pub mapping_blake3: String,
    pub contract_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeFootprint {
    pub schema: String,
    pub change: ChangeIdentity,
    pub revisions: Vec<FootprintRevision>,
    pub assumptions: Vec<ConsumedAssumption>,
    pub guarantees: Vec<ChangedGuarantee>,
    pub invariants: Vec<PreservedInvariant>,
    pub invalidated: Vec<InvalidatedObligation>,
    pub interfaces: Vec<AffectedInterface>,
    pub evidence_basis: Vec<EvidenceBasis>,
    pub provided_conditions: Vec<String>,
    pub unknown: Vec<UnknownScope>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseContext {
    pub subject_blake3: String,
    pub policy_blake3: String,
    pub target: String,
    pub environment: String,
    pub configurations: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompositionCandidate {
    pub id: String,
    pub participants: Vec<String>,
    pub order: Vec<String>,
    pub fixed: bool,
    pub admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompositionRef {
    pub id: String,
    pub order: Vec<String>,
    pub fixed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssuranceScope {
    Reviewed,
    BoundedCheck,
    CheckedProof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceScope {
    Witness,
    DeclaredComposition,
    AllAdmittedCompositions,
}

impl EvidenceScope {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Witness => "witness",
            Self::DeclaredComposition => "declared_composition",
            Self::AllAdmittedCompositions => "all_admitted_compositions",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropositionKind {
    Coexistence,
    InvariantPreservation,
    Commutativity,
}

impl PropositionKind {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Coexistence => "coexistence",
            Self::InvariantPreservation => "invariant_preservation",
            Self::Commutativity => "commutativity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropositionState {
    Supported,
    NotSupported,
    NotEstablished,
    NotApplicable,
    Unknown,
}

impl PropositionState {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Supported => "supported",
            Self::NotSupported => "not_supported",
            Self::NotEstablished => "not_established",
            Self::NotApplicable => "not_applicable",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropositionEvidence {
    pub proposition: PropositionKind,
    pub state: PropositionState,
    pub basis: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JointEvidence {
    pub id: String,
    pub obligation: String,
    pub combined_candidate_blake3: String,
    pub participants: Vec<String>,
    pub compositions: Vec<CompositionRef>,
    pub context: CaseContext,
    pub affected_claims: Vec<String>,
    pub propositions: Vec<PropositionEvidence>,
    pub assurance: AssuranceScope,
    pub scope: EvidenceScope,
    pub artifact_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndividualReceipt {
    pub id: String,
    pub change: String,
    pub claim: String,
    pub requirement_id: String,
    pub evidence_blake3: String,
    pub receipt_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationFingerprint {
    pub obligation_id: String,
    pub participants: BTreeMap<String, String>,
    pub dependencies: BTreeMap<String, String>,
    pub configurations: BTreeMap<String, String>,
    pub composition: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConcurrentChangeCase {
    pub schema: String,
    pub profile: SemanticProfile,
    pub context: CaseContext,
    pub changes: Vec<ChangeFootprint>,
    pub compositions: Vec<CompositionCandidate>,
    pub joint_evidence: Vec<JointEvidence>,
    pub individual_receipts: Vec<IndividualReceipt>,
    pub prior_obligations: Vec<ObligationFingerprint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationOutcome {
    Conflict,
    NeedsJointEvidence,
    SupportedWithinDeclaredScope,
    Unknown,
}

impl ObligationOutcome {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Conflict => "conflict",
            Self::NeedsJointEvidence => "needs_joint_evidence",
            Self::SupportedWithinDeclaredScope => "supported_within_declared_scope",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionKind {
    ChangedGuaranteeAffectsAssumption,
    InvalidationAffectsEvidenceBasis,
    InvalidationUnderminesInvariant,
    OverlappingInvariantCommitment,
    InterfaceConfigurationMismatch,
    InterfaceOperationConflict,
}

impl InteractionKind {
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::ChangedGuaranteeAffectsAssumption => "changed_guarantee_affects_assumption",
            Self::InvalidationAffectsEvidenceBasis => "invalidation_affects_evidence_basis",
            Self::InvalidationUnderminesInvariant => "invalidation_undermines_invariant",
            Self::OverlappingInvariantCommitment => "overlapping_invariant_commitment",
            Self::InterfaceConfigurationMismatch => "interface_configuration_mismatch",
            Self::InterfaceOperationConflict => "interface_operation_conflict",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FiniteWitness {
    pub observables: BTreeMap<String, Vec<ObservableRow>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FiniteCheck {
    pub requirement_id: String,
    pub worlds: u64,
    pub worlds_examined: u64,
    pub evaluations: u64,
    pub complete: bool,
    pub stopped_early: bool,
    pub previous_implies_assumption: Option<bool>,
    pub current_implies_assumption: Option<bool>,
    pub witness: Option<FiniteWitness>,
    pub basis: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionAssessment {
    pub outcome: ObligationOutcome,
    pub basis: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedInteraction {
    pub id: String,
    pub kind: InteractionKind,
    pub producer_change: String,
    pub consumer_change: String,
    pub guarantee: Option<String>,
    pub assumption: Option<String>,
    pub invalidation: Option<String>,
    pub evidence_basis: Option<String>,
    pub invariant: Option<String>,
    pub interfaces: Vec<String>,
    pub configurations: Vec<String>,
    pub affected_claims: Vec<String>,
    pub assessment: InteractionAssessment,
    pub finite: Option<FiniteCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarationGap {
    pub kind: String,
    pub change: String,
    pub reference: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopedUnknown {
    pub change: String,
    pub scope: String,
    pub kind: UnknownKind,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundRequirementSummary {
    pub requirement_id: String,
    pub requirement_row_blake3: String,
    pub interpretation_blake3: String,
    pub mapping_blake3: String,
    pub contract_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintSummary {
    pub change: String,
    pub source_revision: String,
    pub intent_revision: String,
    pub requirements: Vec<BoundRequirementSummary>,
    pub assumptions: usize,
    pub guarantees: usize,
    pub invariants: usize,
    pub invalidated: usize,
    pub interfaces: usize,
    pub unknown: usize,
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandidateParticipant {
    pub source_revision: String,
    pub intent_revision: String,
    pub requirements: BTreeMap<String, BoundRequirementSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CombinedCandidate {
    pub participants: Vec<String>,
    pub binding: BTreeMap<String, CandidateParticipant>,
    pub compositions: Vec<CompositionRef>,
    pub context: CaseContext,
    pub combined_candidate_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntegrationConditionStatus {
    pub id: String,
    pub statement: String,
    pub state: String,
    pub provided_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequiredEvidence {
    pub proposition: PropositionKind,
    pub requirement: String,
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationPropositions {
    pub coexistence: PropositionState,
    pub invariant_preservation: PropositionState,
    pub commutativity: PropositionState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceRejection {
    pub id: String,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceDisposition {
    pub admitted: Vec<String>,
    pub rejected: Vec<EvidenceRejection>,
    pub insufficient: Vec<EvidenceRejection>,
    pub individual_receipts_considered: Vec<String>,
    pub individual_receipts_do_not_discharge: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExplanationStep {
    pub step: usize,
    pub kind: String,
    pub change: Option<String>,
    pub reference: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompatibilityObligation {
    pub id: String,
    pub participants: Vec<String>,
    pub candidate: CombinedCandidate,
    pub interaction_ids: Vec<String>,
    pub context: CaseContext,
    pub affected_claims: Vec<String>,
    pub affected_interfaces: Vec<String>,
    pub configurations: BTreeMap<String, String>,
    pub affected_invariants: Vec<String>,
    pub integration_conditions: Vec<IntegrationConditionStatus>,
    pub required_evidence: Vec<RequiredEvidence>,
    pub propositions: ObligationPropositions,
    pub outcome: ObligationOutcome,
    pub outcome_basis: String,
    pub order_sensitive: bool,
    pub commutativity_required: bool,
    pub evidence: EvidenceDisposition,
    pub path: Vec<ExplanationStep>,
    pub fingerprint: ObligationFingerprint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndividualReceiptStatus {
    pub id: String,
    pub change: String,
    pub claim: String,
    pub change_known: bool,
    pub requirement_known: bool,
    pub discharges_combined_obligation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompositionSummary {
    pub id: String,
    pub participants: Vec<String>,
    pub order: Vec<String>,
    pub fixed: bool,
    pub admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriorApplicability {
    pub obligation_id: String,
    pub applicable: bool,
    pub reasons: Vec<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ExplorationUsage {
    pub worlds: u64,
    pub evaluations: u64,
    pub complete: bool,
    pub bound_exhausted: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutcomeCounts {
    pub conflict: usize,
    pub needs_joint_evidence: usize,
    pub supported_within_declared_scope: usize,
    pub unknown: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompatibilityReport {
    pub schema: String,
    pub advisory: bool,
    pub producer: String,
    pub policy_blake3: String,
    pub input_blake3: String,
    pub report_blake3: String,
    pub context: CaseContext,
    pub footprints: Vec<FootprintSummary>,
    pub declaration_complete: bool,
    pub gaps: Vec<DeclarationGap>,
    pub interactions: Vec<DerivedInteraction>,
    pub obligations: Vec<CompatibilityObligation>,
    pub outcomes: OutcomeCounts,
    pub individual_receipts: Vec<IndividualReceiptStatus>,
    pub individual_receipts_do_not_discharge: bool,
    pub unmatched_joint_evidence: Vec<EvidenceRejection>,
    pub compositions: Vec<CompositionSummary>,
    pub prior_applicability: Vec<PriorApplicability>,
    pub exploration: ExplorationUsage,
    pub scoped_unknown: Vec<ScopedUnknown>,
    pub independent_reports: Vec<String>,
    pub boundary: String,
}

// ---------------------------------------------------------------------------
// Admission
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(super) struct BoundRequirement {
    pub(super) requirement: ContentBoundRequirementRow,
    pub(super) contract: SemanticContract,
    pub(super) interpretation_blake3: String,
    pub(super) mapping_blake3: String,
    pub(super) contract_blake3: String,
}

impl BoundRequirement {
    pub(super) fn summary(&self, requirement_id: &str) -> BoundRequirementSummary {
        BoundRequirementSummary {
            requirement_id: requirement_id.to_owned(),
            requirement_row_blake3: self.requirement.row_blake3.clone(),
            interpretation_blake3: self.interpretation_blake3.clone(),
            mapping_blake3: self.mapping_blake3.clone(),
            contract_blake3: self.contract_blake3.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct AdmittedGuarantee {
    pub(super) guarantee: ChangedGuarantee,
    pub(super) previous_identity: Option<String>,
    pub(super) current_identity: Option<String>,
    pub(super) previous_requirement: Option<String>,
    pub(super) current_requirement: Option<String>,
    pub(super) previous_finite: Option<FiniteExpr>,
    pub(super) current_finite: Option<FiniteExpr>,
}

#[derive(Debug, Clone)]
pub(super) struct AdmittedInvariant {
    pub(super) invariant: PreservedInvariant,
    pub(super) commitment_identity: String,
}

#[derive(Debug, Clone)]
pub(super) struct AdmittedFootprint {
    pub(super) change: ChangeIdentity,
    pub(super) requirements: BTreeMap<String, BoundRequirement>,
    pub(super) guarantees: BTreeMap<String, AdmittedGuarantee>,
    pub(super) assumptions: Vec<ConsumedAssumption>,
    pub(super) invariants: BTreeMap<String, AdmittedInvariant>,
    pub(super) invalidated: Vec<InvalidatedObligation>,
    pub(super) evidence_basis: Vec<EvidenceBasis>,
    pub(super) interfaces: BTreeMap<String, AffectedInterface>,
    pub(super) provided_conditions: BTreeSet<String>,
    pub(super) unknown: Vec<UnknownScope>,
}

#[derive(Debug, Clone)]
pub(super) struct ResolvedAssumption {
    pub(super) consumer: String,
    pub(super) producer: String,
    pub(super) assumption: ConsumedAssumption,
    pub(super) guarantee: AdmittedGuarantee,
    pub(super) consumed_previous: bool,
}

#[derive(Debug, Clone)]
pub(super) struct AdmittedCase {
    pub(super) policy_blake3: String,
    pub(super) input_blake3: String,
    pub(super) context: CaseContext,
    pub(super) footprints: BTreeMap<String, AdmittedFootprint>,
    pub(super) compositions: Vec<CompositionCandidate>,
    pub(super) joint_evidence: Vec<JointEvidence>,
    pub(super) individual_receipts: Vec<IndividualReceipt>,
    pub(super) prior_obligations: Vec<ObligationFingerprint>,
    pub(super) resolved_assumptions: Vec<ResolvedAssumption>,
    pub(super) gaps: Vec<DeclarationGap>,
}
