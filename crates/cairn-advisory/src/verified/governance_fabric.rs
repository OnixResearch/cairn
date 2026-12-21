//! Pure deterministic Wave 5 Cairn Governance Fabric engines
//! (`derive-world-cairn-governance`).
//!
//! Unifies Cairn's finite-domain governance primitives into five pure,
//! fail-closed, content-addressed derivation engines:
//! 1. Qualified cross-revision evidence transfer (`evaluate_revision_evidence_transfer`)
//! 2. Formal concurrent-footprint non-interference & Replay-Train ordering
//!    (`evaluate_concurrent_change_footprints`)
//! 3. Floating spec consistency analysis & typed refinement proof checkers
//!    (`evaluate_consistency_and_refinement`)
//! 4. Zero-bloat Iroh-CAS `scoped-claim` lossless archive packing & verification
//!    (`pack_scoped_claim_archive`, `verify_and_unpack_scoped_claim_archive`)
//! 5. AST-migrating `.qual` annotation drift veto (`evaluate_qual_annotation_drift`),
//!    repo-pinned WASM Cairn pack verification (`verify_pinned_wasm_cairn_pack`),
//!    and commutative floating-tip `cairn sync` (`compute_floating_cairn_sync_tip`).
//!
//! Performs no filesystem, environment, clock, network, or process I/O.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::refinement_typed_dependencies::{Assurance, DependencyRelation, ObligationState};
use super::requirement_consistency::{AnalysisQueryKind, AnalysisStatus};
use super::revision_classification::{RevisionClass, RevisionRelation};
use super::scoped_claim_derivations::CLAIM_SCHEMA_V1;
use cairn_core::verified::archive_compaction::LOSSLESS_PACK_PROFILE;
use cairn_core::verified::recipe_verification::{
    is_canonical_blake3_hex, RecipeDerivationMode, ReviewSurfacePartition,
};

/// Canonical `b3:` prefix for pinned BLAKE3 references.
pub const BLAKE3_REF_PREFIX: &str = "b3:";

/// Schema version for qualified cross-revision evidence transfer verdicts.
pub const REVISION_EVIDENCE_TRANSFER_SCHEMA_V1: &str = "cairn.revision-evidence-transfer.v1";

/// Schema version for concurrent-footprint non-interference verdicts.
pub const CONCURRENT_FOOTPRINT_VERDICT_SCHEMA_V1: &str = "cairn.concurrent-footprint-verdict.v1";

/// Schema version for floating consistency + typed refinement proof verdicts.
pub const CONSISTENCY_REFINEMENT_VERDICT_SCHEMA_V1: &str =
    "cairn.consistency-refinement-verdict.v1";

/// Schema version for zero-bloat Iroh-CAS lossless `scoped-claim` archive packs.
pub const SCOPED_CLAIM_ARCHIVE_PACK_SCHEMA_V1: &str = "cairn.scoped-claim-archive-pack.v1";

/// Schema version for AST-migrating `.qual` annotation drift verdicts.
pub const ANNOTATION_DRIFT_VERDICT_SCHEMA_V1: &str = "cairn.annotation-drift-verdict.v1";

/// Schema version for repo-pinned WASM Cairn Operation Pack descriptors.
pub const PINNED_WASM_CAIRN_PACK_SCHEMA_V1: &str = "cairn.pinned-wasm-cairn-pack.v1";

/// Schema version for commutative floating-tip `cairn sync` derivations.
pub const FLOATING_CAIRN_SYNC_TIP_SCHEMA_V1: &str = "cairn.floating-cairn-sync-tip.v1";

/// Required canonical Lattice WASM Operation Pack WIT interface for pinned Cairn packs.
pub const WASM_CAIRN_INTERFACE_V1: &str = "lattice:operation-pack/operation@1.0.0";

/// Canonical `ANNOTATION_DRIFT` gate flag emitted when no open `.qual` span drifted semantically.
pub const ANNOTATION_DRIFT_FLAG_CLEAN: &str = "ANNOTATION_DRIFT=CLEAN";

/// Canonical `ANNOTATION_DRIFT` gate flag emitted when an open `.qual` concern/decision drifted.
pub const ANNOTATION_DRIFT_FLAG_VETO: &str = "ANNOTATION_DRIFT=DRIFT_VETO";

/// Domain-separation prefix for `RevisionEvidenceTransferV1` attestations.
pub const REVISION_EVIDENCE_TRANSFER_ATTESTATION_DOMAIN_V1: &str =
    "cairn.revision-evidence-transfer.attestation.v1";

/// Domain-separation prefix for `ConcurrentFootprintVerdictV1` digests.
pub const CONCURRENT_FOOTPRINT_VERDICT_DOMAIN_V1: &str =
    "cairn.concurrent-footprint-verdict.digest.v1";

/// Domain-separation prefix for `ConsistencyRefinementVerdictV1` digests.
pub const CONSISTENCY_REFINEMENT_VERDICT_DOMAIN_V1: &str =
    "cairn.consistency-refinement-verdict.digest.v1";

/// Domain-separation prefix for `ScopedClaimArchivePackV1` root digests.
pub const SCOPED_CLAIM_ARCHIVE_PACK_DOMAIN_V1: &str = "cairn.scoped-claim-archive-pack.root.v1";

/// Domain-separation prefix for `AnnotationDriftVerdictV1` digests.
pub const ANNOTATION_DRIFT_VERDICT_DOMAIN_V1: &str = "cairn.annotation-drift-verdict.digest.v1";

/// Domain-separation prefix for `FloatingCairnSyncTipV1` digests.
pub const FLOATING_CAIRN_SYNC_TIP_DOMAIN_V1: &str = "cairn.floating-cairn-sync-tip.digest.v1";

/// Domain-separation prefix for canonical floating-sync spec tree digests.
pub const FLOATING_SPEC_TREE_DOMAIN_V1: &str = "cairn.floating-cairn-sync.spec-tree.v1";

const ASCII_CONTROL_END_EXCLUSIVE: u8 = 32;
const ASCII_DELETE: u8 = 127;

const MANDATORY_QUERIES: [AnalysisQueryKind; 4] = [
    AnalysisQueryKind::AssumptionsSatisfiable,
    AnalysisQueryKind::ActivationReachable,
    AnalysisQueryKind::GuaranteesCompatible,
    AnalysisQueryKind::GuaranteeConstraining,
];

/// Returns `true` iff `value` is a canonical `b3:<64 lowercase hex>` pinned BLAKE3 reference.
#[must_use]
pub fn is_pinned_blake3_ref(value: &str) -> bool {
    value
        .strip_prefix(BLAKE3_REF_PREFIX)
        .is_some_and(is_canonical_blake3_hex)
}

/// Outcome of qualified cross-revision evidence transfer.
// r[impl derive.cairn_gov.evidence_transfer]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceTransferDecision {
    Transferred,
    Invalidated,
}

impl EvidenceTransferDecision {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Transferred => "transferred",
            Self::Invalidated => "invalidated",
        }
    }
}

/// Verification receipt class eligible for qualified cross-revision transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferredReceiptKind {
    Octet,
    Test,
    NobleProof,
}

impl TransferredReceiptKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Octet => "octet",
            Self::Test => "test",
            Self::NobleProof => "noble_proof",
        }
    }
}

/// Canonical reference to a verification receipt bound to a revision transfer decision.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferredReceiptRef {
    pub kind: TransferredReceiptKind,
    pub check_id: String,
    pub receipt_digest: String,
}

/// Qualification receipt proving a WASM/hermetic rebase preserves observables in a projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualifiedTransformReceipt {
    pub rule_id: String,
    pub wasm_pack_digest: String,
    pub preserved_observables: BTreeSet<String>,
    pub sensitivity_projection: BTreeSet<String>,
}

/// Single existing verification receipt considered for qualified cross-revision transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferableEvidenceReceipt {
    pub kind: TransferredReceiptKind,
    pub check_id: String,
    pub receipt_digest: String,
    pub source_tree_id: String,
    pub required_observables: BTreeSet<String>,
}

/// Input bundle for [`evaluate_revision_evidence_transfer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionEvidenceTransferInput {
    pub source_tree_id: String,
    pub rebased_tree_id: String,
    pub revision_class: RevisionClass,
    pub revision_relation: RevisionRelation,
    pub derivation_mode: RecipeDerivationMode,
    pub qualification: Option<QualifiedTransformReceipt>,
    pub admitted_transfer_rules: BTreeSet<String>,
    pub receipts: Vec<TransferableEvidenceReceipt>,
}

/// Canonical `cairn.revision-evidence-transfer.v1` wire verdict.
// r[impl derive.cairn_gov.evidence_transfer]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionEvidenceTransferV1 {
    pub schema_version: String,
    pub source_tree_id: String,
    pub rebased_tree_id: String,
    pub qualification_rule: String,
    pub wasm_pack_digest: String,
    pub observable_preserving: bool,
    pub decision: EvidenceTransferDecision,
    pub transferred_receipts: Vec<TransferredReceiptRef>,
    pub invalidated_receipts: Vec<TransferredReceiptRef>,
    pub reason: String,
    pub attestation_digest: String,
}

/// Semantic interface footprint declared by an open Cairn change.
// r[impl derive.cairn_gov.non_interference]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSemanticFootprint {
    pub change_id: String,
    pub touched_files: BTreeSet<String>,
    pub assumed_interfaces: BTreeMap<String, String>,
    pub guaranteed_interfaces: BTreeMap<String, String>,
    pub invalidated_interfaces: BTreeSet<String>,
}

/// Deterministic Replay-Train ordering edge emitted on concurrent-change semantic invalidation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayTrainOrderingEdgeV1 {
    pub before_change_id: String,
    pub after_change_id: String,
    pub invalidated_interface: String,
    pub reason: String,
}

/// Canonical `cairn.concurrent-footprint-verdict.v1` wire verdict.
// r[impl derive.cairn_gov.non_interference]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConcurrentFootprintVerdictV1 {
    NonInterfering {
        schema_version: String,
        evaluated_changes: Vec<String>,
        verdict_digest: String,
    },
    SemanticInvalidation {
        schema_version: String,
        evaluated_changes: Vec<String>,
        insert_replay_edges: Vec<ReplayTrainOrderingEdgeV1>,
        verdict_digest: String,
    },
}

/// Single floating consistency-analysis query outcome.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsistencyQueryResultV1 {
    pub query: String,
    pub status: String,
}

/// Registered proof checker admitted for typed refinement verification.
// r[impl derive.cairn_gov.typed_refinement]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofCheckerKindV1 {
    NobleLean4TripleKernel,
    OnixEgglog,
}

impl ProofCheckerKindV1 {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NobleLean4TripleKernel => "noble_lean4_triple_kernel",
            Self::OnixEgglog => "onix_egglog",
        }
    }
}

/// Input obligation evaluated by [`evaluate_consistency_and_refinement`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefinementProofObligation {
    pub edge_id: String,
    pub relation: DependencyRelation,
    pub assurance: Assurance,
    pub obligation_state: ObligationState,
    pub proof_checker: ProofCheckerKindV1,
    pub obligation_digest: String,
    pub proof_receipt_digest: Option<String>,
    pub checker_verified: bool,
}

/// Input bundle for [`evaluate_consistency_and_refinement`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsistencyRefinementInput {
    pub spec_tree_digest: String,
    pub query_outcomes: BTreeMap<AnalysisQueryKind, AnalysisStatus>,
    pub registered_proof_checkers: BTreeSet<ProofCheckerKindV1>,
    pub refinement_obligations: Vec<RefinementProofObligation>,
}

/// Proof-carrying typed refinement dependency binding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefinementProofBindingV1 {
    pub edge_id: String,
    pub relation: String,
    pub proof_checker: ProofCheckerKindV1,
    pub obligation_digest: String,
    pub proof_receipt_digest: String,
    pub verified: bool,
}

/// Canonical `cairn.consistency-refinement-verdict.v1` wire verdict.
// r[impl derive.cairn_gov.floating_consistency]
// r[impl derive.cairn_gov.typed_refinement]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsistencyRefinementVerdictV1 {
    pub schema_version: String,
    pub spec_tree_digest: String,
    pub consistency_passed: bool,
    pub query_results: Vec<ConsistencyQueryResultV1>,
    pub refinement_bindings: Vec<RefinementProofBindingV1>,
    pub all_obligations_verified: bool,
    pub admitted: bool,
    pub blocking_reasons: Vec<String>,
    pub verdict_digest: String,
}

/// Deduplicated BLAKE3 chunk descriptor backed by Iroh CAS.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchiveChunkRefV1 {
    pub chunk_digest: String,
    pub byte_length: u64,
    pub iroh_blob_ref: String,
}

/// Archived deductive `cairn.scoped-claim.v1` entry in a lossless archive pack.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchivedScopedClaimEntryV1 {
    pub claim_id: String,
    pub claim_schema: String,
    pub receipt_digest: String,
    pub chunk_digests: Vec<String>,
    pub payload_digest: String,
    pub payload_bytes: u64,
}

/// Canonical `cairn.scoped-claim-archive-pack.v1` lossless Iroh-CAS archive manifest.
// r[impl derive.cairn_gov.iroh_archive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopedClaimArchivePackV1 {
    pub schema_version: String,
    pub profile: String,
    pub change_id: String,
    pub entries: Vec<ArchivedScopedClaimEntryV1>,
    pub dedup_chunks: Vec<ArchiveChunkRefV1>,
    pub uncompressed_bytes: u64,
    pub deduplicated_bytes: u64,
    pub pack_root_digest: String,
}

/// Input payload representing one deductive `cairn.scoped-claim.v1` proof tree to archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopedClaimArchivePayload {
    pub claim_id: String,
    pub claim_schema: String,
    pub receipt_digest: String,
    pub canonical_payload: Vec<u8>,
}

/// Result of lossless BLAKE3 chunk-deduplicated archive packing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedScopedClaimArchive {
    pub manifest: ScopedClaimArchivePackV1,
    pub iroh_cas_chunks: BTreeMap<String, Vec<u8>>,
}

/// Gate verdict status for AST-migrating `.qual` annotation drift detection.
// r[impl derive.cairn_gov.annotation_veto]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationDriftStatus {
    Clean,
    DriftVeto,
}

impl AnnotationDriftStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::DriftVeto => "drift_veto",
        }
    }

    #[must_use]
    pub const fn as_gate_flag(self) -> &'static str {
        match self {
            Self::Clean => ANNOTATION_DRIFT_FLAG_CLEAN,
            Self::DriftVeto => ANNOTATION_DRIFT_FLAG_VETO,
        }
    }
}

/// Ambient `.qual` annotation category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualAnnotationKindV1 {
    Concern,
    Decision,
    Note,
}

impl QualAnnotationKindV1 {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Concern => "concern",
            Self::Decision => "decision",
            Self::Note => "note",
        }
    }

    #[must_use]
    pub const fn vetoes_approval_bypass(self) -> bool {
        match self {
            Self::Concern | Self::Decision => true,
            Self::Note => false,
        }
    }
}

/// Input observation for AST-migrated `.qual` span drift evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualAnnotationMigrationInput {
    pub annotation_id: String,
    pub kind: QualAnnotationKindV1,
    pub open: bool,
    pub file_path: String,
    pub original_byte_start: u64,
    pub original_byte_end: u64,
    pub migrated_byte_start: u64,
    pub migrated_byte_end: u64,
    pub original_ast_digest: String,
    pub migrated_ast_digest: String,
}

/// Migrated span observation for a single `.qual` annotation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualSpanDriftEntryV1 {
    pub annotation_id: String,
    pub kind: QualAnnotationKindV1,
    pub file_path: String,
    pub original_byte_start: u64,
    pub original_byte_end: u64,
    pub migrated_byte_start: u64,
    pub migrated_byte_end: u64,
    pub semantic_content_changed: bool,
    pub open: bool,
}

/// Canonical `cairn.annotation-drift-verdict.v1` wire verdict.
// r[impl derive.cairn_gov.annotation_veto]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnnotationDriftVerdictV1 {
    pub schema_version: String,
    pub candidate_tree_id: String,
    pub status: AnnotationDriftStatus,
    pub approval_bypass_allowed: bool,
    pub vetoing_annotation_ids: Vec<String>,
    pub migrated_annotations: Vec<QualSpanDriftEntryV1>,
    pub verdict_digest: String,
}

/// Execution source for Cairn governance invocations.
// r[impl derive.cairn_gov.wasm_cairn]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CairnInvocationSourceV1 {
    PinnedWasmPack,
    AmbientPathBinary,
}

/// Canonical `cairn.pinned-wasm-cairn-pack.v1` repo-pinned WASM pack identity.
// r[impl derive.cairn_gov.wasm_cairn]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedWasmCairnPackV1 {
    pub schema_version: String,
    pub repo_id: String,
    pub pack_digest: String,
    pub interface_id: String,
    pub invocation_source: CairnInvocationSourceV1,
    pub policy_schema_digest: String,
    pub allow_ambient_fallback: bool,
}

/// Archived spec delta reduced by floating-tip `cairn sync`.
// r[impl derive.cairn_gov.floating_sync]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchivedSpecChangeDelta {
    pub change_id: String,
    /// `spec_path -> (requirement_id -> canonical requirement text)`
    pub added_requirements: BTreeMap<String, BTreeMap<String, String>>,
    /// `spec_path -> set of removed requirement_ids`
    pub removed_requirements: BTreeMap<String, BTreeSet<String>>,
}

/// Canonical `cairn.floating-cairn-sync-tip.v1` commutative floating-tip spec derivation digest.
// r[impl derive.cairn_gov.floating_sync]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloatingCairnSyncTipV1 {
    pub schema_version: String,
    pub base_specs_digest: String,
    pub archived_change_ids: Vec<String>,
    pub early_cutoff_reused: bool,
    pub accepted_specs_digest: String,
    pub tip_digest: String,
}

/// Full deterministic output of [`compute_floating_cairn_sync_tip`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloatingCairnSyncResult {
    pub tip: FloatingCairnSyncTipV1,
    pub materialized_specs: BTreeMap<String, Vec<u8>>,
}

/// Fail-closed errors emitted by the Wave 5 Cairn Governance Fabric engines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GovernanceFabricError {
    #[error("unsupported schema: expected `{expected}`, found `{found}`")]
    UnsupportedSchema {
        expected: &'static str,
        found: String,
    },
    #[error("field `{field}` is not a canonical 64-hex lowercase BLAKE3 digest")]
    InvalidDigest { field: &'static str },
    #[error("field `{field}` is not a canonical `b3:<64 lowercase hex>` pinned pack reference")]
    InvalidPinnedPackRef { field: &'static str },
    #[error("field `{field}` is empty or contains disallowed control bytes")]
    InvalidIdentifier { field: &'static str },
    #[error("empty input supplied for `{field}`")]
    EmptyInput { field: &'static str },
    #[error("duplicate identifier `{id}` in `{field}`")]
    DuplicateIdentifier { field: &'static str, id: String },
    #[error("receipt `{check_id}` source_tree_id `{found}` does not match `{expected}`")]
    ReceiptSourceTreeMismatch {
        check_id: String,
        expected: String,
        found: String,
    },
    #[error("cyclic semantic invalidation detected across changes: {cycle_changes:?}")]
    CyclicSemanticInvalidation { cycle_changes: Vec<String> },
    #[error(
        "concurrent changes `{first_change}` and `{second_change}` both modify file `{file_path}`"
    )]
    OverlappingTouchedFiles {
        file_path: String,
        first_change: String,
        second_change: String,
    },
    #[error(
        "conflicting guaranteed interface `{interface}` between `{first_change}` (`{first_signature}`) and `{second_change}` (`{second_signature}`)"
    )]
    ConflictingGuaranteedInterface {
        interface: String,
        first_change: String,
        first_signature: String,
        second_change: String,
        second_signature: String,
    },
    #[error("chunk size must be greater than zero")]
    InvalidChunkSize,
    #[error("missing Iroh CAS chunk `{chunk_digest}` during lossless archive verification")]
    MissingArchiveChunk { chunk_digest: String },
    #[error("unreferenced Iroh CAS chunk `{chunk_digest}` in archive pack manifest")]
    UnreferencedArchiveChunk { chunk_digest: String },
    #[error("corrupted Iroh CAS chunk `{chunk_digest}`: recomputed digest `{actual}`")]
    CorruptedArchiveChunk {
        chunk_digest: String,
        actual: String,
    },
    #[error("byte accounting overflow while summing `{field}`")]
    ByteAccountingOverflow { field: &'static str },
    #[error("byte accounting mismatch for `{field}`: expected {expected}, found {actual}")]
    ByteAccountingMismatch {
        field: &'static str,
        expected: u64,
        actual: u64,
    },
    #[error("entries in `{field}` are not in canonical sorted order")]
    NonCanonicalOrder { field: &'static str },
    #[error("governance fabric policy invariant violated: {detail}")]
    InvalidPolicyInvariant { detail: &'static str },
    #[error(
        "reconstructed payload mismatch for claim `{claim_id}`: expected `{expected}`, found `{actual}`"
    )]
    ArchivePayloadMismatch {
        claim_id: String,
        expected: String,
        actual: String,
    },
    #[error("pack root digest mismatch: expected `{expected}`, found `{actual}`")]
    PackRootDigestMismatch { expected: String, actual: String },
    #[error("invalid byte span for annotation `{annotation_id}`: start {start} > end {end}")]
    InvalidAnnotationSpan {
        annotation_id: String,
        start: u64,
        end: u64,
    },
    #[error(
        "ambient `$PATH` cairn binary invocation or fallback is strictly forbidden; pin a `b3:<64 hex>` WASM pack"
    )]
    AmbientCairnInvocationForbidden,
    #[error("unsupported WASM cairn interface `{found}`; expected `{WASM_CAIRN_INTERFACE_V1}`")]
    UnsupportedWasmInterface { found: String },
    #[error(
        "conflicting spec requirement `{requirement_id}` in `{spec_path}` between changes `{first_change}` and `{second_change}`"
    )]
    SpecDeltaConflict {
        spec_path: String,
        requirement_id: String,
        first_change: String,
        second_change: String,
    },
}

/// Engine 1 (legacy): Deprecated wrapper that fails closed with an empty trusted policy set.
///
/// # Security
///
/// Never trust `input.admitted_transfer_rules` as a policy authority. This legacy entrypoint
/// always evaluates against an empty trusted policy set (`&BTreeSet::new()`) so untrusted
/// inputs cannot self-admit qualification rules. Migrate all callers to
/// [`evaluate_revision_evidence_transfer_with_policy`] with a caller-supplied trusted policy set.
// r[impl derive.cairn_gov.evidence_transfer]
#[deprecated(
    note = "use evaluate_revision_evidence_transfer_with_policy with caller-supplied trusted policy rules"
)]
pub fn evaluate_revision_evidence_transfer(
    input: &RevisionEvidenceTransferInput,
) -> Result<RevisionEvidenceTransferV1, GovernanceFabricError> {
    let empty_trusted_policy = BTreeSet::new();
    evaluate_revision_evidence_transfer_with_policy(input, &empty_trusted_policy)
}

/// Engine 1 (policy-separated): Evaluates qualified cross-revision evidence transfer
/// against an explicit caller-supplied `trusted_policy_rules` set so untrusted inputs
/// cannot self-admit transfer qualification rules.
// r[impl derive.cairn_gov.evidence_transfer]
pub fn evaluate_revision_evidence_transfer_with_policy(
    input: &RevisionEvidenceTransferInput,
    trusted_policy_rules: &BTreeSet<String>,
) -> Result<RevisionEvidenceTransferV1, GovernanceFabricError> {
    require_hex64("source_tree_id", &input.source_tree_id)?;
    require_hex64("rebased_tree_id", &input.rebased_tree_id)?;
    if input.receipts.is_empty() {
        return Err(GovernanceFabricError::EmptyInput { field: "receipts" });
    }

    let mut canonical_refs = Vec::with_capacity(input.receipts.len());
    let mut seen = BTreeSet::new();
    for receipt in &input.receipts {
        require_non_empty_text("receipts.check_id", &receipt.check_id)?;
        require_hex64("receipts.receipt_digest", &receipt.receipt_digest)?;
        require_hex64("receipts.source_tree_id", &receipt.source_tree_id)?;
        if receipt.source_tree_id != input.source_tree_id {
            return Err(GovernanceFabricError::ReceiptSourceTreeMismatch {
                check_id: receipt.check_id.clone(),
                expected: input.source_tree_id.clone(),
                found: receipt.source_tree_id.clone(),
            });
        }
        if !seen.insert((
            receipt.kind,
            receipt.check_id.clone(),
            receipt.receipt_digest.clone(),
        )) {
            return Err(GovernanceFabricError::DuplicateIdentifier {
                field: "receipts",
                id: receipt.check_id.clone(),
            });
        }
        canonical_refs.push(TransferredReceiptRef {
            kind: receipt.kind,
            check_id: receipt.check_id.clone(),
            receipt_digest: receipt.receipt_digest.clone(),
        });
    }
    canonical_refs.sort();

    let mut invalidation_reason: Option<String> = None;
    let mut qualification_rule = String::new();
    let mut wasm_pack_digest = String::new();

    if let Some(qual) = &input.qualification {
        if !is_pinned_blake3_ref(&qual.wasm_pack_digest) {
            return Err(GovernanceFabricError::InvalidPinnedPackRef {
                field: "qualification.wasm_pack_digest",
            });
        }
        qualification_rule = qual.rule_id.clone();
        wasm_pack_digest = qual.wasm_pack_digest.clone();
    }

    if input.derivation_mode != RecipeDerivationMode::HermeticRecipe {
        invalidation_reason = Some(format!(
            "derivation mode `{}` is not hermetic; evidence transfer denied fail-closed",
            input.derivation_mode.as_str()
        ));
    } else if !matches!(
        input.revision_class,
        RevisionClass::Editorial | RevisionClass::Clarifying
    ) || input.revision_relation != RevisionRelation::Equivalent
    {
        invalidation_reason = Some(format!(
            "revision classification `{}` / relation `{}` is not observable-equivalent",
            input.revision_class.tag(),
            input.revision_relation.tag()
        ));
    } else if let Some(qual) = &input.qualification {
        if qual.rule_id.trim().is_empty()
            || !trusted_policy_rules.contains(&qual.rule_id)
            || !input.admitted_transfer_rules.contains(&qual.rule_id)
        {
            invalidation_reason = Some(format!(
                "transfer qualification rule `{}` is not explicitly admitted by trusted policy (default-off)",
                qual.rule_id
            ));
        } else if qual.sensitivity_projection.is_empty()
            || !qual
                .sensitivity_projection
                .is_subset(&qual.preserved_observables)
        {
            invalidation_reason = Some(
                "wasm pack transform does not preserve every observable in sensitivity projection"
                    .to_string(),
            );
        } else {
            for receipt in &input.receipts {
                if receipt.required_observables.is_empty()
                    || !receipt
                        .required_observables
                        .is_subset(&qual.preserved_observables)
                    || !receipt
                        .required_observables
                        .is_subset(&qual.sensitivity_projection)
                {
                    invalidation_reason = Some(format!(
                        "receipt `{}` requires observables outside the qualified preserved projection",
                        receipt.check_id
                    ));
                    break;
                }
            }
        }
    } else {
        invalidation_reason = Some(
            "unqualified derivation without explicit observable-preserving WASM pack receipt"
                .to_string(),
        );
    }

    let mut verdict = match invalidation_reason {
        None => RevisionEvidenceTransferV1 {
            schema_version: REVISION_EVIDENCE_TRANSFER_SCHEMA_V1.to_string(),
            source_tree_id: input.source_tree_id.clone(),
            rebased_tree_id: input.rebased_tree_id.clone(),
            qualification_rule,
            wasm_pack_digest,
            observable_preserving: true,
            decision: EvidenceTransferDecision::Transferred,
            transferred_receipts: canonical_refs,
            invalidated_receipts: Vec::new(),
            reason: "qualified observable-preserving wasm pack rebase transferred receipts"
                .to_string(),
            attestation_digest: String::new(),
        },
        Some(reason) => RevisionEvidenceTransferV1 {
            schema_version: REVISION_EVIDENCE_TRANSFER_SCHEMA_V1.to_string(),
            source_tree_id: input.source_tree_id.clone(),
            rebased_tree_id: input.rebased_tree_id.clone(),
            qualification_rule,
            wasm_pack_digest,
            observable_preserving: false,
            decision: EvidenceTransferDecision::Invalidated,
            transferred_receipts: Vec::new(),
            invalidated_receipts: canonical_refs,
            reason,
            attestation_digest: String::new(),
        },
    };
    verdict.attestation_digest = compute_revision_evidence_transfer_attestation(&verdict);
    Ok(verdict)
}

/// Engine 2: Evaluates formal concurrent-footprint non-interference across open Cairns.
///
/// Disjoint file paths never falsely imply semantic independence: whenever change `A`
/// invalidates or alters an interface assumed by change `B`, emits a deterministic
/// Replay-Train ordering edge `A -> B`. Fails closed on mutual invalidation cycles.
// r[impl derive.cairn_gov.non_interference]
pub fn evaluate_concurrent_change_footprints(
    changes: &[ChangeSemanticFootprint],
) -> Result<ConcurrentFootprintVerdictV1, GovernanceFabricError> {
    if changes.is_empty() {
        return Err(GovernanceFabricError::EmptyInput { field: "changes" });
    }

    let mut ordered: BTreeMap<&str, &ChangeSemanticFootprint> = BTreeMap::new();
    for change in changes {
        require_non_empty_text("changes.change_id", &change.change_id)?;
        if ordered.insert(change.change_id.as_str(), change).is_some() {
            return Err(GovernanceFabricError::DuplicateIdentifier {
                field: "changes",
                id: change.change_id.clone(),
            });
        }
    }

    let evaluated_changes: Vec<String> = ordered.keys().map(|id| (*id).to_string()).collect();
    let mut edge_map: BTreeMap<(String, String, String), ReplayTrainOrderingEdgeV1> =
        BTreeMap::new();

    for (id_a, change_a) in &ordered {
        for (id_b, change_b) in &ordered {
            if id_a == id_b {
                continue;
            }
            for (iface, assumed_sig) in &change_b.assumed_interfaces {
                if change_a.invalidated_interfaces.contains(iface) {
                    let key = ((*id_a).to_string(), (*id_b).to_string(), iface.clone());
                    edge_map
                        .entry(key)
                        .or_insert_with(|| ReplayTrainOrderingEdgeV1 {
                            before_change_id: (*id_a).to_string(),
                            after_change_id: (*id_b).to_string(),
                            invalidated_interface: iface.clone(),
                            reason: format!(
                            "change `{id_a}` invalidates interface `{iface}` assumed by `{id_b}`"
                        ),
                        });
                } else if let Some(new_sig) = change_a.guaranteed_interfaces.get(iface) {
                    if new_sig != assumed_sig {
                        let key = ((*id_a).to_string(), (*id_b).to_string(), iface.clone());
                        edge_map.entry(key).or_insert_with(|| ReplayTrainOrderingEdgeV1 {
                            before_change_id: (*id_a).to_string(),
                            after_change_id: (*id_b).to_string(),
                            invalidated_interface: iface.clone(),
                            reason: format!(
                                "change `{id_a}` changes guaranteed interface `{iface}` (`{new_sig}`) assumed by `{id_b}` as `{assumed_sig}`"
                            ),
                        });
                    }
                }
            }

            if id_a < id_b {
                if let Some(overlap_file) = change_a
                    .touched_files
                    .intersection(&change_b.touched_files)
                    .next()
                {
                    return Err(GovernanceFabricError::OverlappingTouchedFiles {
                        file_path: overlap_file.clone(),
                        first_change: (*id_a).to_string(),
                        second_change: (*id_b).to_string(),
                    });
                }
                for (iface, sig_a) in &change_a.guaranteed_interfaces {
                    if let Some(sig_b) = change_b.guaranteed_interfaces.get(iface) {
                        if sig_a != sig_b {
                            return Err(GovernanceFabricError::ConflictingGuaranteedInterface {
                                interface: iface.clone(),
                                first_change: (*id_a).to_string(),
                                first_signature: sig_a.clone(),
                                second_change: (*id_b).to_string(),
                                second_signature: sig_b.clone(),
                            });
                        }
                    }
                }
            }
        }
    }

    let insert_replay_edges: Vec<ReplayTrainOrderingEdgeV1> = edge_map.into_values().collect();
    if insert_replay_edges.is_empty() {
        let mut verdict = ConcurrentFootprintVerdictV1::NonInterfering {
            schema_version: CONCURRENT_FOOTPRINT_VERDICT_SCHEMA_V1.to_string(),
            evaluated_changes,
            verdict_digest: String::new(),
        };
        let digest = compute_concurrent_footprint_verdict_digest(&verdict);
        if let ConcurrentFootprintVerdictV1::NonInterfering { verdict_digest, .. } = &mut verdict {
            *verdict_digest = digest;
        }
        return Ok(verdict);
    }

    detect_ordering_cycle(&evaluated_changes, &insert_replay_edges)?;

    let mut verdict = ConcurrentFootprintVerdictV1::SemanticInvalidation {
        schema_version: CONCURRENT_FOOTPRINT_VERDICT_SCHEMA_V1.to_string(),
        evaluated_changes,
        insert_replay_edges,
        verdict_digest: String::new(),
    };
    let digest = compute_concurrent_footprint_verdict_digest(&verdict);
    if let ConcurrentFootprintVerdictV1::SemanticInvalidation { verdict_digest, .. } = &mut verdict
    {
        *verdict_digest = digest;
    }
    Ok(verdict)
}

/// Engine 3: Evaluates floating spec consistency queries and typed refinement proof bindings.
///
/// Requires all four floating consistency queries (`assumptions_satisfiable`,
/// `activation_reachable`, `guarantees_compatible`, `guarantee_constraining`) to be
/// `AnalysisStatus::Consistent`, and every typed refinement obligation (`verified_candidate`,
/// `verified_specification`, `candidate_input`, `semantic`) to be backed by a registered
/// Lean 4 / Egglog proof checker with a valid proof receipt. Fails closed otherwise.
// r[impl derive.cairn_gov.floating_consistency]
// r[impl derive.cairn_gov.typed_refinement]
pub fn evaluate_consistency_and_refinement(
    input: &ConsistencyRefinementInput,
) -> Result<ConsistencyRefinementVerdictV1, GovernanceFabricError> {
    require_hex64("spec_tree_digest", &input.spec_tree_digest)?;

    let mut blocking_reasons = Vec::new();
    let mut query_results = Vec::with_capacity(MANDATORY_QUERIES.len());
    let mut consistency_passed = true;

    for query in MANDATORY_QUERIES {
        match input.query_outcomes.get(&query) {
            Some(status) => {
                query_results.push(ConsistencyQueryResultV1 {
                    query: query.tag().to_string(),
                    status: status.tag().to_string(),
                });
                if *status != AnalysisStatus::Consistent {
                    consistency_passed = false;
                    blocking_reasons.push(format!(
                        "consistency query `{}` reported `{}`",
                        query.tag(),
                        status.tag()
                    ));
                }
            }
            None => {
                consistency_passed = false;
                query_results.push(ConsistencyQueryResultV1 {
                    query: query.tag().to_string(),
                    status: "missing".to_string(),
                });
                blocking_reasons.push(format!(
                    "mandatory consistency query `{}` is missing",
                    query.tag()
                ));
            }
        }
    }

    for (query, status) in &input.query_outcomes {
        if MANDATORY_QUERIES.contains(query) {
            continue;
        }
        query_results.push(ConsistencyQueryResultV1 {
            query: query.tag().to_string(),
            status: status.tag().to_string(),
        });
        if *status != AnalysisStatus::Consistent {
            consistency_passed = false;
            blocking_reasons.push(format!(
                "consistency query `{}` reported `{}`",
                query.tag(),
                status.tag()
            ));
        }
    }

    let mut seen_edges = BTreeSet::new();
    let mut refinement_bindings = Vec::with_capacity(input.refinement_obligations.len());
    let mut all_obligations_verified = !input.refinement_obligations.is_empty();
    if input.refinement_obligations.is_empty() {
        blocking_reasons.push("no typed refinement obligations provided".to_string());
    }

    let mut sorted_obligations: Vec<&RefinementProofObligation> =
        input.refinement_obligations.iter().collect();
    sorted_obligations.sort_by(|left, right| left.edge_id.cmp(&right.edge_id));

    for obligation in sorted_obligations {
        require_non_empty_text("refinement_obligations.edge_id", &obligation.edge_id)?;
        require_hex64(
            "refinement_obligations.obligation_digest",
            &obligation.obligation_digest,
        )?;
        if !seen_edges.insert(obligation.edge_id.as_str()) {
            return Err(GovernanceFabricError::DuplicateIdentifier {
                field: "refinement_obligations",
                id: obligation.edge_id.clone(),
            });
        }

        let mut obligation_ok = true;
        let requires_checked_proof = matches!(
            obligation.relation,
            DependencyRelation::VerifiedCandidate | DependencyRelation::VerifiedSpecification
        );
        let is_typed_refinement_edge = matches!(
            obligation.relation,
            DependencyRelation::VerifiedSpecification
                | DependencyRelation::VerifiedCandidate
                | DependencyRelation::CandidateInput
                | DependencyRelation::Semantic
        );

        if !is_typed_refinement_edge {
            obligation_ok = false;
            blocking_reasons.push(format!(
                "refinement edge `{}` uses non-refinement relation `{}`",
                obligation.edge_id,
                obligation.relation.tag()
            ));
        }
        if !input
            .registered_proof_checkers
            .contains(&obligation.proof_checker)
        {
            obligation_ok = false;
            blocking_reasons.push(format!(
                "refinement edge `{}` references unregistered proof checker `{}`",
                obligation.edge_id,
                obligation.proof_checker.as_str()
            ));
        }
        if requires_checked_proof && obligation.assurance != Assurance::CheckedProof {
            obligation_ok = false;
            blocking_reasons.push(format!(
                "refinement edge `{}` (`{}`) requires CheckedProof assurance",
                obligation.edge_id,
                obligation.relation.tag()
            ));
        }
        if obligation.obligation_state != ObligationState::Supported {
            obligation_ok = false;
            blocking_reasons.push(format!(
                "refinement edge `{}` is not supported (state: `{}`)",
                obligation.edge_id,
                obligation.obligation_state.tag()
            ));
        }
        if !obligation.checker_verified {
            obligation_ok = false;
            blocking_reasons.push(format!(
                "refinement edge `{}` failed proof-checker verification",
                obligation.edge_id
            ));
        }

        let receipt_digest = match &obligation.proof_receipt_digest {
            Some(digest) if is_canonical_blake3_hex(digest) => digest.clone(),
            Some(_) => {
                return Err(GovernanceFabricError::InvalidDigest {
                    field: "refinement_obligations.proof_receipt_digest",
                });
            }
            None => {
                obligation_ok = false;
                blocking_reasons.push(format!(
                    "refinement edge `{}` is missing proof_receipt_digest",
                    obligation.edge_id
                ));
                String::new()
            }
        };

        if !obligation_ok {
            all_obligations_verified = false;
        }
        refinement_bindings.push(RefinementProofBindingV1 {
            edge_id: obligation.edge_id.clone(),
            relation: obligation.relation.tag().to_string(),
            proof_checker: obligation.proof_checker,
            obligation_digest: obligation.obligation_digest.clone(),
            proof_receipt_digest: receipt_digest,
            verified: obligation_ok,
        });
    }

    let admitted = consistency_passed && all_obligations_verified && blocking_reasons.is_empty();
    let mut verdict = ConsistencyRefinementVerdictV1 {
        schema_version: CONSISTENCY_REFINEMENT_VERDICT_SCHEMA_V1.to_string(),
        spec_tree_digest: input.spec_tree_digest.clone(),
        consistency_passed,
        query_results,
        refinement_bindings,
        all_obligations_verified,
        admitted,
        blocking_reasons,
        verdict_digest: String::new(),
    };
    verdict.verdict_digest = compute_consistency_refinement_verdict_digest(&verdict);
    Ok(verdict)
}

/// Engine 4a: Packs deductive `cairn.scoped-claim.v1` proof trees losslessly with
/// BLAKE3 chunk deduplication for zero-bloat Iroh-CAS archive persistence.
// r[impl derive.cairn_gov.iroh_archive]
pub fn pack_scoped_claim_archive(
    change_id: &str,
    chunk_size: usize,
    claims: &[ScopedClaimArchivePayload],
) -> Result<PackedScopedClaimArchive, GovernanceFabricError> {
    require_non_empty_text("change_id", change_id)?;
    if chunk_size == 0 {
        return Err(GovernanceFabricError::InvalidChunkSize);
    }
    if claims.is_empty() {
        return Err(GovernanceFabricError::EmptyInput { field: "claims" });
    }

    let mut ordered_claims: BTreeMap<&str, &ScopedClaimArchivePayload> = BTreeMap::new();
    for claim in claims {
        require_hex64("claims.claim_id", &claim.claim_id)?;
        require_schema(&claim.claim_schema, CLAIM_SCHEMA_V1)?;
        require_hex64("claims.receipt_digest", &claim.receipt_digest)?;
        if ordered_claims
            .insert(claim.claim_id.as_str(), claim)
            .is_some()
        {
            return Err(GovernanceFabricError::DuplicateIdentifier {
                field: "claims",
                id: claim.claim_id.clone(),
            });
        }
    }

    let mut iroh_cas_chunks: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut entries = Vec::with_capacity(ordered_claims.len());
    let mut uncompressed_bytes: u64 = 0;

    for claim in ordered_claims.values() {
        let mut chunk_digests = Vec::new();
        for chunk in claim.canonical_payload.chunks(chunk_size) {
            let chunk_digest = blake3::hash(chunk).to_hex().to_string();
            iroh_cas_chunks
                .entry(chunk_digest.clone())
                .or_insert_with(|| chunk.to_vec());
            chunk_digests.push(chunk_digest);
        }
        let payload_digest = blake3::hash(&claim.canonical_payload).to_hex().to_string();
        let payload_bytes = u64::try_from(claim.canonical_payload.len()).map_err(|_| {
            GovernanceFabricError::ByteAccountingOverflow {
                field: "entries.payload_bytes",
            }
        })?;
        uncompressed_bytes = uncompressed_bytes.checked_add(payload_bytes).ok_or(
            GovernanceFabricError::ByteAccountingOverflow {
                field: "uncompressed_bytes",
            },
        )?;

        entries.push(ArchivedScopedClaimEntryV1 {
            claim_id: claim.claim_id.clone(),
            claim_schema: claim.claim_schema.clone(),
            receipt_digest: claim.receipt_digest.clone(),
            chunk_digests,
            payload_digest,
            payload_bytes,
        });
    }

    let mut dedup_chunks = Vec::with_capacity(iroh_cas_chunks.len());
    let mut deduplicated_bytes: u64 = 0;
    for (chunk_digest, bytes) in &iroh_cas_chunks {
        let byte_length = u64::try_from(bytes.len()).map_err(|_| {
            GovernanceFabricError::ByteAccountingOverflow {
                field: "dedup_chunks.byte_length",
            }
        })?;
        deduplicated_bytes = deduplicated_bytes.checked_add(byte_length).ok_or(
            GovernanceFabricError::ByteAccountingOverflow {
                field: "deduplicated_bytes",
            },
        )?;
        dedup_chunks.push(ArchiveChunkRefV1 {
            chunk_digest: chunk_digest.clone(),
            byte_length,
            iroh_blob_ref: format!("{BLAKE3_REF_PREFIX}{chunk_digest}"),
        });
    }

    let mut manifest = ScopedClaimArchivePackV1 {
        schema_version: SCOPED_CLAIM_ARCHIVE_PACK_SCHEMA_V1.to_string(),
        profile: LOSSLESS_PACK_PROFILE.to_string(),
        change_id: change_id.to_string(),
        entries,
        dedup_chunks,
        uncompressed_bytes,
        deduplicated_bytes,
        pack_root_digest: String::new(),
    };
    manifest.pack_root_digest = compute_scoped_claim_archive_pack_root(&manifest);

    Ok(PackedScopedClaimArchive {
        manifest,
        iroh_cas_chunks,
    })
}

/// Validates a [`ScopedClaimArchivePackV1`] manifest fail-closed: enforces canonical
/// ordering, duplicate rejection, checked byte accounting (zero saturating overflow),
/// exact `referenced_chunks == dedup_chunks`, and `pack_root_digest` integrity.
// r[impl derive.cairn_gov.iroh_archive]
pub fn validate_scoped_claim_archive_pack(
    manifest: &ScopedClaimArchivePackV1,
) -> Result<(), GovernanceFabricError> {
    require_schema(
        &manifest.schema_version,
        SCOPED_CLAIM_ARCHIVE_PACK_SCHEMA_V1,
    )?;
    if manifest.profile != LOSSLESS_PACK_PROFILE {
        return Err(GovernanceFabricError::UnsupportedSchema {
            expected: LOSSLESS_PACK_PROFILE,
            found: manifest.profile.clone(),
        });
    }
    require_non_empty_text("change_id", &manifest.change_id)?;
    require_hex64("pack_root_digest", &manifest.pack_root_digest)?;
    if manifest.entries.is_empty() {
        return Err(GovernanceFabricError::EmptyInput { field: "entries" });
    }

    let mut chunk_sizes: BTreeMap<&str, u64> = BTreeMap::new();
    let mut prev_chunk: Option<&str> = None;
    let mut sum_dedup: u64 = 0;
    for chunk in &manifest.dedup_chunks {
        require_hex64("dedup_chunks.chunk_digest", &chunk.chunk_digest)?;
        if !is_pinned_blake3_ref(&chunk.iroh_blob_ref) {
            return Err(GovernanceFabricError::InvalidPinnedPackRef {
                field: "dedup_chunks.iroh_blob_ref",
            });
        }
        let expected_blob_ref = format!("{BLAKE3_REF_PREFIX}{}", chunk.chunk_digest);
        if chunk.iroh_blob_ref != expected_blob_ref {
            return Err(GovernanceFabricError::InvalidPolicyInvariant {
                detail: "iroh_blob_ref must equal b3:<chunk_digest>",
            });
        }
        if let Some(prev) = prev_chunk {
            if chunk.chunk_digest.as_str() == prev {
                return Err(GovernanceFabricError::DuplicateIdentifier {
                    field: "dedup_chunks",
                    id: chunk.chunk_digest.clone(),
                });
            }
            if chunk.chunk_digest.as_str() < prev {
                return Err(GovernanceFabricError::NonCanonicalOrder {
                    field: "dedup_chunks",
                });
            }
        }
        prev_chunk = Some(chunk.chunk_digest.as_str());
        chunk_sizes.insert(chunk.chunk_digest.as_str(), chunk.byte_length);
        sum_dedup = sum_dedup.checked_add(chunk.byte_length).ok_or(
            GovernanceFabricError::ByteAccountingOverflow {
                field: "deduplicated_bytes",
            },
        )?;
    }

    if manifest.deduplicated_bytes != sum_dedup {
        return Err(GovernanceFabricError::ByteAccountingMismatch {
            field: "deduplicated_bytes",
            expected: sum_dedup,
            actual: manifest.deduplicated_bytes,
        });
    }

    let mut prev_claim: Option<&str> = None;
    let mut sum_uncompressed: u64 = 0;
    let mut referenced_chunks: BTreeSet<&str> = BTreeSet::new();
    for entry in &manifest.entries {
        require_hex64("entries.claim_id", &entry.claim_id)?;
        require_schema(&entry.claim_schema, CLAIM_SCHEMA_V1)?;
        require_hex64("entries.receipt_digest", &entry.receipt_digest)?;
        require_hex64("entries.payload_digest", &entry.payload_digest)?;
        if let Some(prev) = prev_claim {
            if entry.claim_id.as_str() == prev {
                return Err(GovernanceFabricError::DuplicateIdentifier {
                    field: "entries",
                    id: entry.claim_id.clone(),
                });
            }
            if entry.claim_id.as_str() < prev {
                return Err(GovernanceFabricError::NonCanonicalOrder { field: "entries" });
            }
        }
        prev_claim = Some(entry.claim_id.as_str());

        let mut entry_bytes: u64 = 0;
        for chunk_digest in &entry.chunk_digests {
            require_hex64("entries.chunk_digests", chunk_digest)?;
            let Some(size) = chunk_sizes.get(chunk_digest.as_str()) else {
                return Err(GovernanceFabricError::MissingArchiveChunk {
                    chunk_digest: chunk_digest.clone(),
                });
            };
            referenced_chunks.insert(chunk_digest.as_str());
            entry_bytes = entry_bytes.checked_add(*size).ok_or(
                GovernanceFabricError::ByteAccountingOverflow {
                    field: "entries.payload_bytes",
                },
            )?;
        }
        if entry.payload_bytes != entry_bytes {
            return Err(GovernanceFabricError::ByteAccountingMismatch {
                field: "entries.payload_bytes",
                expected: entry_bytes,
                actual: entry.payload_bytes,
            });
        }
        sum_uncompressed = sum_uncompressed.checked_add(entry.payload_bytes).ok_or(
            GovernanceFabricError::ByteAccountingOverflow {
                field: "uncompressed_bytes",
            },
        )?;
    }

    for chunk_digest in chunk_sizes.keys() {
        if !referenced_chunks.contains(chunk_digest) {
            return Err(GovernanceFabricError::UnreferencedArchiveChunk {
                chunk_digest: (*chunk_digest).to_string(),
            });
        }
    }

    if manifest.uncompressed_bytes != sum_uncompressed {
        return Err(GovernanceFabricError::ByteAccountingMismatch {
            field: "uncompressed_bytes",
            expected: sum_uncompressed,
            actual: manifest.uncompressed_bytes,
        });
    }

    let expected_root = compute_scoped_claim_archive_pack_root(manifest);
    if manifest.pack_root_digest != expected_root {
        return Err(GovernanceFabricError::PackRootDigestMismatch {
            expected: expected_root,
            actual: manifest.pack_root_digest.clone(),
        });
    }
    Ok(())
}

/// Engine 4b: Verifies a [`ScopedClaimArchivePackV1`] manifest and Iroh-CAS chunks
/// fail-closed, reconstructing every claim's exact canonical payload bytes.
// r[impl derive.cairn_gov.iroh_archive]
pub fn verify_and_unpack_scoped_claim_archive(
    manifest: &ScopedClaimArchivePackV1,
    iroh_cas_chunks: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Vec<u8>>, GovernanceFabricError> {
    validate_scoped_claim_archive_pack(manifest)?;

    for chunk_ref in &manifest.dedup_chunks {
        let Some(bytes) = iroh_cas_chunks.get(&chunk_ref.chunk_digest) else {
            return Err(GovernanceFabricError::MissingArchiveChunk {
                chunk_digest: chunk_ref.chunk_digest.clone(),
            });
        };
        let actual_len = u64::try_from(bytes.len()).map_err(|_| {
            GovernanceFabricError::ByteAccountingOverflow {
                field: "dedup_chunks.byte_length",
            }
        })?;
        if actual_len != chunk_ref.byte_length {
            return Err(GovernanceFabricError::ByteAccountingMismatch {
                field: "dedup_chunks.byte_length",
                expected: chunk_ref.byte_length,
                actual: actual_len,
            });
        }
        let recomputed = blake3::hash(bytes).to_hex().to_string();
        if recomputed != chunk_ref.chunk_digest {
            return Err(GovernanceFabricError::CorruptedArchiveChunk {
                chunk_digest: chunk_ref.chunk_digest.clone(),
                actual: recomputed,
            });
        }
    }

    let mut unpacked = BTreeMap::new();
    for entry in &manifest.entries {
        let mut payload = Vec::new();
        for chunk_digest in &entry.chunk_digests {
            let Some(bytes) = iroh_cas_chunks.get(chunk_digest) else {
                return Err(GovernanceFabricError::MissingArchiveChunk {
                    chunk_digest: chunk_digest.clone(),
                });
            };
            let recomputed = blake3::hash(bytes).to_hex().to_string();
            if recomputed != *chunk_digest {
                return Err(GovernanceFabricError::CorruptedArchiveChunk {
                    chunk_digest: chunk_digest.clone(),
                    actual: recomputed,
                });
            }
            payload.extend_from_slice(bytes);
        }
        let actual_payload_len = u64::try_from(payload.len()).map_err(|_| {
            GovernanceFabricError::ByteAccountingOverflow {
                field: "entries.payload_bytes",
            }
        })?;
        if actual_payload_len != entry.payload_bytes {
            return Err(GovernanceFabricError::ByteAccountingMismatch {
                field: "entries.payload_bytes",
                expected: entry.payload_bytes,
                actual: actual_payload_len,
            });
        }
        let actual_digest = blake3::hash(&payload).to_hex().to_string();
        if actual_digest != entry.payload_digest {
            return Err(GovernanceFabricError::ArchivePayloadMismatch {
                claim_id: entry.claim_id.clone(),
                expected: entry.payload_digest.clone(),
                actual: actual_digest,
            });
        }
        if unpacked.insert(entry.claim_id.clone(), payload).is_some() {
            return Err(GovernanceFabricError::DuplicateIdentifier {
                field: "entries",
                id: entry.claim_id.clone(),
            });
        }
    }

    Ok(unpacked)
}

/// Engine 5a: Evaluates AST-migrating `.qual` annotation drift across a candidate delta.
///
/// Mechanical span offset shifts with invariant AST digests never cause false drift.
/// Any open `concern` or `decision` whose AST digest changed emits
/// `AnnotationDriftStatus::DriftVeto` (`ANNOTATION_DRIFT=DRIFT_VETO`), strictly
/// overriding `ReviewSurfacePartition::VerifiedDerived` approval bypass.
// r[impl derive.cairn_gov.annotation_veto]
pub fn evaluate_qual_annotation_drift(
    candidate_tree_id: &str,
    review_partition: ReviewSurfacePartition,
    derivation_mode: RecipeDerivationMode,
    annotations: &[QualAnnotationMigrationInput],
) -> Result<AnnotationDriftVerdictV1, GovernanceFabricError> {
    require_hex64("candidate_tree_id", candidate_tree_id)?;

    let mut seen_ids = BTreeSet::new();
    let mut migrated_annotations = Vec::with_capacity(annotations.len());
    let mut vetoing_set = BTreeSet::new();

    for ann in annotations {
        require_non_empty_text("annotations.annotation_id", &ann.annotation_id)?;
        require_non_empty_text("annotations.file_path", &ann.file_path)?;
        require_hex64("annotations.original_ast_digest", &ann.original_ast_digest)?;
        require_hex64("annotations.migrated_ast_digest", &ann.migrated_ast_digest)?;
        if ann.original_byte_start > ann.original_byte_end {
            return Err(GovernanceFabricError::InvalidAnnotationSpan {
                annotation_id: ann.annotation_id.clone(),
                start: ann.original_byte_start,
                end: ann.original_byte_end,
            });
        }
        if ann.migrated_byte_start > ann.migrated_byte_end {
            return Err(GovernanceFabricError::InvalidAnnotationSpan {
                annotation_id: ann.annotation_id.clone(),
                start: ann.migrated_byte_start,
                end: ann.migrated_byte_end,
            });
        }
        if !seen_ids.insert(ann.annotation_id.as_str()) {
            return Err(GovernanceFabricError::DuplicateIdentifier {
                field: "annotations",
                id: ann.annotation_id.clone(),
            });
        }

        let semantic_content_changed = ann.original_ast_digest != ann.migrated_ast_digest;
        if ann.open && semantic_content_changed && ann.kind.vetoes_approval_bypass() {
            vetoing_set.insert(ann.annotation_id.clone());
        }

        migrated_annotations.push(QualSpanDriftEntryV1 {
            annotation_id: ann.annotation_id.clone(),
            kind: ann.kind,
            file_path: ann.file_path.clone(),
            original_byte_start: ann.original_byte_start,
            original_byte_end: ann.original_byte_end,
            migrated_byte_start: ann.migrated_byte_start,
            migrated_byte_end: ann.migrated_byte_end,
            semantic_content_changed,
            open: ann.open,
        });
    }

    migrated_annotations.sort();
    let vetoing_annotation_ids: Vec<String> = vetoing_set.into_iter().collect();

    let (status, approval_bypass_allowed) = if !vetoing_annotation_ids.is_empty() {
        (AnnotationDriftStatus::DriftVeto, false)
    } else {
        let bypass_allowed = review_partition == ReviewSurfacePartition::VerifiedDerived
            && derivation_mode == RecipeDerivationMode::HermeticRecipe;
        (AnnotationDriftStatus::Clean, bypass_allowed)
    };

    let mut verdict = AnnotationDriftVerdictV1 {
        schema_version: ANNOTATION_DRIFT_VERDICT_SCHEMA_V1.to_string(),
        candidate_tree_id: candidate_tree_id.to_string(),
        status,
        approval_bypass_allowed,
        vetoing_annotation_ids,
        migrated_annotations,
        verdict_digest: String::new(),
    };
    verdict.verdict_digest = compute_annotation_drift_verdict_digest(&verdict);
    Ok(verdict)
}

/// Engine 5b: Verifies a repo-pinned `b3:<64 hex>` WASM Cairn Operation Pack descriptor,
/// rejecting ambient `$PATH` binaries, ambient fallbacks, or unpinned references.
// r[impl derive.cairn_gov.wasm_cairn]
pub fn verify_pinned_wasm_cairn_pack(
    pack: &PinnedWasmCairnPackV1,
) -> Result<(), GovernanceFabricError> {
    require_schema(&pack.schema_version, PINNED_WASM_CAIRN_PACK_SCHEMA_V1)?;
    require_non_empty_text("repo_id", &pack.repo_id)?;
    if pack.invocation_source != CairnInvocationSourceV1::PinnedWasmPack
        || pack.allow_ambient_fallback
    {
        return Err(GovernanceFabricError::AmbientCairnInvocationForbidden);
    }
    if !is_pinned_blake3_ref(&pack.pack_digest) {
        return Err(GovernanceFabricError::InvalidPinnedPackRef {
            field: "pack_digest",
        });
    }
    if pack.interface_id != WASM_CAIRN_INTERFACE_V1 {
        return Err(GovernanceFabricError::UnsupportedWasmInterface {
            found: pack.interface_id.clone(),
        });
    }
    require_hex64("policy_schema_digest", &pack.policy_schema_digest)?;
    Ok(())
}

/// Engine 5c: Purely functional commutative floating-tip `cairn sync` derivation
/// `(base_specs, archived_deltas) -> (FloatingCairnSyncTipV1, materialized_specs)`.
///
/// Produces bit-identical `accepted_specs_digest`, `tip_digest`, and materialized specs
/// regardless of archived delta merge order `(A, B)` vs `(B, A)`, with BLAKE3 early cutoff.
// r[impl derive.cairn_gov.floating_sync]
pub fn compute_floating_cairn_sync_tip(
    base_specs: &BTreeMap<String, Vec<u8>>,
    archived_deltas: &[ArchivedSpecChangeDelta],
    previous_accepted_specs_digest: Option<&str>,
) -> Result<FloatingCairnSyncResult, GovernanceFabricError> {
    if let Some(prev) = previous_accepted_specs_digest {
        require_hex64("previous_accepted_specs_digest", prev)?;
    }

    let base_specs_digest = compute_spec_tree_digest(base_specs);

    let mut ordered_deltas: BTreeMap<&str, &ArchivedSpecChangeDelta> = BTreeMap::new();
    for delta in archived_deltas {
        require_non_empty_text("archived_deltas.change_id", &delta.change_id)?;
        if ordered_deltas
            .insert(delta.change_id.as_str(), delta)
            .is_some()
        {
            return Err(GovernanceFabricError::DuplicateIdentifier {
                field: "archived_deltas",
                id: delta.change_id.clone(),
            });
        }
    }

    let archived_change_ids: Vec<String> =
        ordered_deltas.keys().map(|id| (*id).to_string()).collect();

    let mut all_paths: BTreeSet<String> = base_specs.keys().cloned().collect();
    let mut merged_additions: BTreeMap<String, BTreeMap<String, (String, String)>> =
        BTreeMap::new();
    let mut merged_removals: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();

    for (change_id, delta) in &ordered_deltas {
        for (spec_path, reqs) in &delta.added_requirements {
            require_non_empty_text("archived_deltas.spec_path", spec_path)?;
            all_paths.insert(spec_path.clone());
            let spec_reqs = merged_additions.entry(spec_path.clone()).or_default();
            for (req_id, req_text) in reqs {
                require_non_empty_text("archived_deltas.requirement_id", req_id)?;
                if let Some((first_change, existing_text)) = spec_reqs.get(req_id) {
                    if existing_text != req_text {
                        return Err(GovernanceFabricError::SpecDeltaConflict {
                            spec_path: spec_path.clone(),
                            requirement_id: req_id.clone(),
                            first_change: first_change.clone(),
                            second_change: (*change_id).to_string(),
                        });
                    }
                } else {
                    spec_reqs.insert(req_id.clone(), ((*change_id).to_string(), req_text.clone()));
                }
            }
        }
        for (spec_path, removed) in &delta.removed_requirements {
            require_non_empty_text("archived_deltas.spec_path", spec_path)?;
            all_paths.insert(spec_path.clone());
            let target = merged_removals.entry(spec_path.clone()).or_default();
            for req_id in removed {
                require_non_empty_text("archived_deltas.removed_requirement_id", req_id)?;
                target
                    .entry(req_id.clone())
                    .or_insert_with(|| (*change_id).to_string());
            }
        }
    }

    // Fail closed whenever (added ∩ removed) != ∅ for the same (spec_path, requirement_id).
    for (spec_path, added_reqs) in &merged_additions {
        if let Some(removed_reqs) = merged_removals.get(spec_path) {
            for (req_id, (adder_change, _)) in added_reqs {
                if let Some(remover_change) = removed_reqs.get(req_id) {
                    let (first_change, second_change) = if adder_change <= remover_change {
                        (adder_change.clone(), remover_change.clone())
                    } else {
                        (remover_change.clone(), adder_change.clone())
                    };
                    return Err(GovernanceFabricError::SpecDeltaConflict {
                        spec_path: spec_path.clone(),
                        requirement_id: req_id.clone(),
                        first_change,
                        second_change,
                    });
                }
            }
        }
    }

    let mut materialized_specs = BTreeMap::new();
    for spec_path in all_paths {
        let base_bytes = base_specs.get(&spec_path).cloned().unwrap_or_default();
        let mut buf = match merged_removals.get(&spec_path) {
            Some(removals) if !removals.is_empty() => {
                remove_requirements_from_base_spec(&base_bytes, removals)
            }
            _ => base_bytes,
        };
        if let Some(reqs) = merged_additions.get(&spec_path) {
            for (req_id, (_, req_text)) in reqs {
                if !buf.is_empty() && !buf.ends_with(b"\n") {
                    buf.push(b'\n');
                }
                buf.extend_from_slice(format!("r[{req_id}] {req_text}\n").as_bytes());
            }
        }
        materialized_specs.insert(spec_path, buf);
    }

    let accepted_specs_digest = compute_spec_tree_digest(&materialized_specs);
    let early_cutoff_reused =
        previous_accepted_specs_digest.is_some_and(|prev| prev == accepted_specs_digest);

    let mut tip = FloatingCairnSyncTipV1 {
        schema_version: FLOATING_CAIRN_SYNC_TIP_SCHEMA_V1.to_string(),
        base_specs_digest,
        archived_change_ids,
        early_cutoff_reused,
        accepted_specs_digest,
        tip_digest: String::new(),
    };
    tip.tip_digest = compute_floating_cairn_sync_tip_digest(&tip);

    Ok(FloatingCairnSyncResult {
        tip,
        materialized_specs,
    })
}

/// Computes the canonical BLAKE3 attestation digest for [`RevisionEvidenceTransferV1`].
#[must_use]
pub fn compute_revision_evidence_transfer_attestation(
    verdict: &RevisionEvidenceTransferV1,
) -> String {
    let mut hasher = blake3::Hasher::new();
    update_str(
        &mut hasher,
        REVISION_EVIDENCE_TRANSFER_ATTESTATION_DOMAIN_V1,
    );
    update_str(&mut hasher, &verdict.schema_version);
    update_str(&mut hasher, &verdict.source_tree_id);
    update_str(&mut hasher, &verdict.rebased_tree_id);
    update_str(&mut hasher, &verdict.qualification_rule);
    update_str(&mut hasher, &verdict.wasm_pack_digest);
    hasher.update(&[u8::from(verdict.observable_preserving)]);
    update_str(&mut hasher, verdict.decision.as_str());

    update_len(&mut hasher, verdict.transferred_receipts.len());
    for receipt in &verdict.transferred_receipts {
        update_str(&mut hasher, receipt.kind.as_str());
        update_str(&mut hasher, &receipt.check_id);
        update_str(&mut hasher, &receipt.receipt_digest);
    }

    update_len(&mut hasher, verdict.invalidated_receipts.len());
    for receipt in &verdict.invalidated_receipts {
        update_str(&mut hasher, receipt.kind.as_str());
        update_str(&mut hasher, &receipt.check_id);
        update_str(&mut hasher, &receipt.receipt_digest);
    }

    update_str(&mut hasher, &verdict.reason);
    hasher.finalize().to_hex().to_string()
}

/// Computes the canonical BLAKE3 verdict digest for [`ConcurrentFootprintVerdictV1`].
#[must_use]
pub fn compute_concurrent_footprint_verdict_digest(
    verdict: &ConcurrentFootprintVerdictV1,
) -> String {
    let mut hasher = blake3::Hasher::new();
    update_str(&mut hasher, CONCURRENT_FOOTPRINT_VERDICT_DOMAIN_V1);
    match verdict {
        ConcurrentFootprintVerdictV1::NonInterfering {
            schema_version,
            evaluated_changes,
            ..
        } => {
            update_str(&mut hasher, schema_version);
            update_str(&mut hasher, "non_interfering");
            update_len(&mut hasher, evaluated_changes.len());
            for change in evaluated_changes {
                update_str(&mut hasher, change);
            }
            update_len(&mut hasher, 0);
        }
        ConcurrentFootprintVerdictV1::SemanticInvalidation {
            schema_version,
            evaluated_changes,
            insert_replay_edges,
            ..
        } => {
            update_str(&mut hasher, schema_version);
            update_str(&mut hasher, "semantic_invalidation");
            update_len(&mut hasher, evaluated_changes.len());
            for change in evaluated_changes {
                update_str(&mut hasher, change);
            }
            update_len(&mut hasher, insert_replay_edges.len());
            for edge in insert_replay_edges {
                update_str(&mut hasher, &edge.before_change_id);
                update_str(&mut hasher, &edge.after_change_id);
                update_str(&mut hasher, &edge.invalidated_interface);
                update_str(&mut hasher, &edge.reason);
            }
        }
    }
    hasher.finalize().to_hex().to_string()
}

/// Computes the canonical BLAKE3 verdict digest for [`ConsistencyRefinementVerdictV1`].
#[must_use]
pub fn compute_consistency_refinement_verdict_digest(
    verdict: &ConsistencyRefinementVerdictV1,
) -> String {
    let mut hasher = blake3::Hasher::new();
    update_str(&mut hasher, CONSISTENCY_REFINEMENT_VERDICT_DOMAIN_V1);
    update_str(&mut hasher, &verdict.schema_version);
    update_str(&mut hasher, &verdict.spec_tree_digest);
    hasher.update(&[u8::from(verdict.consistency_passed)]);

    update_len(&mut hasher, verdict.query_results.len());
    for qr in &verdict.query_results {
        update_str(&mut hasher, &qr.query);
        update_str(&mut hasher, &qr.status);
    }

    update_len(&mut hasher, verdict.refinement_bindings.len());
    for binding in &verdict.refinement_bindings {
        update_str(&mut hasher, &binding.edge_id);
        update_str(&mut hasher, &binding.relation);
        update_str(&mut hasher, binding.proof_checker.as_str());
        update_str(&mut hasher, &binding.obligation_digest);
        update_str(&mut hasher, &binding.proof_receipt_digest);
        hasher.update(&[u8::from(binding.verified)]);
    }

    hasher.update(&[u8::from(verdict.all_obligations_verified)]);
    hasher.update(&[u8::from(verdict.admitted)]);
    update_len(&mut hasher, verdict.blocking_reasons.len());
    for reason in &verdict.blocking_reasons {
        update_str(&mut hasher, reason);
    }

    hasher.finalize().to_hex().to_string()
}

/// Computes the canonical BLAKE3 root digest for [`ScopedClaimArchivePackV1`].
#[must_use]
pub fn compute_scoped_claim_archive_pack_root(pack: &ScopedClaimArchivePackV1) -> String {
    let mut hasher = blake3::Hasher::new();
    update_str(&mut hasher, SCOPED_CLAIM_ARCHIVE_PACK_DOMAIN_V1);
    update_str(&mut hasher, &pack.schema_version);
    update_str(&mut hasher, &pack.profile);
    update_str(&mut hasher, &pack.change_id);

    update_len(&mut hasher, pack.entries.len());
    for entry in &pack.entries {
        update_str(&mut hasher, &entry.claim_id);
        update_str(&mut hasher, &entry.claim_schema);
        update_str(&mut hasher, &entry.receipt_digest);
        update_len(&mut hasher, entry.chunk_digests.len());
        for chunk in &entry.chunk_digests {
            update_str(&mut hasher, chunk);
        }
        update_str(&mut hasher, &entry.payload_digest);
        hasher.update(&entry.payload_bytes.to_le_bytes());
    }

    update_len(&mut hasher, pack.dedup_chunks.len());
    for chunk in &pack.dedup_chunks {
        update_str(&mut hasher, &chunk.chunk_digest);
        hasher.update(&chunk.byte_length.to_le_bytes());
        update_str(&mut hasher, &chunk.iroh_blob_ref);
    }

    hasher.update(&pack.uncompressed_bytes.to_le_bytes());
    hasher.update(&pack.deduplicated_bytes.to_le_bytes());
    hasher.finalize().to_hex().to_string()
}

/// Computes the canonical BLAKE3 verdict digest for [`AnnotationDriftVerdictV1`].
#[must_use]
pub fn compute_annotation_drift_verdict_digest(verdict: &AnnotationDriftVerdictV1) -> String {
    let mut hasher = blake3::Hasher::new();
    update_str(&mut hasher, ANNOTATION_DRIFT_VERDICT_DOMAIN_V1);
    update_str(&mut hasher, &verdict.schema_version);
    update_str(&mut hasher, &verdict.candidate_tree_id);
    update_str(&mut hasher, verdict.status.as_str());
    hasher.update(&[u8::from(verdict.approval_bypass_allowed)]);

    update_len(&mut hasher, verdict.vetoing_annotation_ids.len());
    for id in &verdict.vetoing_annotation_ids {
        update_str(&mut hasher, id);
    }

    update_len(&mut hasher, verdict.migrated_annotations.len());
    for entry in &verdict.migrated_annotations {
        update_str(&mut hasher, &entry.annotation_id);
        update_str(&mut hasher, entry.kind.as_str());
        update_str(&mut hasher, &entry.file_path);
        hasher.update(&entry.original_byte_start.to_le_bytes());
        hasher.update(&entry.original_byte_end.to_le_bytes());
        hasher.update(&entry.migrated_byte_start.to_le_bytes());
        hasher.update(&entry.migrated_byte_end.to_le_bytes());
        hasher.update(&[u8::from(entry.semantic_content_changed)]);
        hasher.update(&[u8::from(entry.open)]);
    }

    hasher.finalize().to_hex().to_string()
}

/// Computes the canonical BLAKE3 digest for [`FloatingCairnSyncTipV1`].
#[must_use]
pub fn compute_floating_cairn_sync_tip_digest(tip: &FloatingCairnSyncTipV1) -> String {
    let mut hasher = blake3::Hasher::new();
    update_str(&mut hasher, FLOATING_CAIRN_SYNC_TIP_DOMAIN_V1);
    update_str(&mut hasher, &tip.schema_version);
    update_str(&mut hasher, &tip.base_specs_digest);

    update_len(&mut hasher, tip.archived_change_ids.len());
    for change_id in &tip.archived_change_ids {
        update_str(&mut hasher, change_id);
    }

    update_str(&mut hasher, &tip.accepted_specs_digest);
    hasher.finalize().to_hex().to_string()
}

fn remove_requirements_from_base_spec(
    base_bytes: &[u8],
    removals: &BTreeMap<String, String>,
) -> Vec<u8> {
    let Ok(text) = core::str::from_utf8(base_bytes) else {
        return base_bytes.to_vec();
    };
    let mut output = String::with_capacity(text.len());
    for segment in text.split_inclusive('\n') {
        let line = segment.trim_end_matches(['\r', '\n']);
        let is_removed = removals
            .keys()
            .any(|req_id| line_declares_requirement(line, req_id));
        if !is_removed {
            output.push_str(segment);
        }
    }
    output.into_bytes()
}

fn line_declares_requirement(line: &str, req_id: &str) -> bool {
    let marker = format!("r[{req_id}]");
    let trimmed = line.trim_start();
    trimmed == marker
        || trimmed.starts_with(&format!("{marker} "))
        || trimmed.starts_with(&format!("{marker}\t"))
        || trimmed.starts_with(&format!("{marker}:"))
        || line.contains(&format!(" {marker}"))
}

fn compute_spec_tree_digest(specs: &BTreeMap<String, Vec<u8>>) -> String {
    let mut hasher = blake3::Hasher::new();
    update_str(&mut hasher, FLOATING_SPEC_TREE_DOMAIN_V1);
    update_len(&mut hasher, specs.len());
    for (path, bytes) in specs {
        update_str(&mut hasher, path);
        update_len(&mut hasher, bytes.len());
        hasher.update(bytes);
    }
    hasher.finalize().to_hex().to_string()
}

fn detect_ordering_cycle(
    nodes: &[String],
    edges: &[ReplayTrainOrderingEdgeV1],
) -> Result<(), GovernanceFabricError> {
    let mut indegree: BTreeMap<&str, usize> = nodes.iter().map(|n| (n.as_str(), 0)).collect();
    let mut adj: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();

    for edge in edges {
        let added = adj
            .entry(edge.before_change_id.as_str())
            .or_default()
            .insert(edge.after_change_id.as_str());
        if added {
            if let Some(count) = indegree.get_mut(edge.after_change_id.as_str()) {
                *count += 1;
            }
        }
    }

    let mut ready: BTreeSet<&str> = indegree
        .iter()
        .filter_map(|(node, deg)| (*deg == 0).then_some(*node))
        .collect();
    let mut visited = 0usize;

    while let Some(next) = ready.pop_first() {
        visited += 1;
        if let Some(neighbors) = adj.get(next) {
            for neighbor in neighbors {
                if let Some(deg) = indegree.get_mut(neighbor) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(*neighbor);
                    }
                }
            }
        }
    }

    if visited != nodes.len() {
        let cycle_changes: Vec<String> = indegree
            .into_iter()
            .filter_map(|(node, deg)| (deg > 0).then_some(node.to_string()))
            .collect();
        return Err(GovernanceFabricError::CyclicSemanticInvalidation { cycle_changes });
    }
    Ok(())
}

fn require_schema(actual: &str, expected: &'static str) -> Result<(), GovernanceFabricError> {
    if actual == expected {
        Ok(())
    } else {
        Err(GovernanceFabricError::UnsupportedSchema {
            expected,
            found: actual.to_string(),
        })
    }
}

fn require_hex64(field: &'static str, value: &str) -> Result<(), GovernanceFabricError> {
    if is_canonical_blake3_hex(value) {
        Ok(())
    } else {
        Err(GovernanceFabricError::InvalidDigest { field })
    }
}

fn require_non_empty_text(field: &'static str, value: &str) -> Result<(), GovernanceFabricError> {
    if !value.is_empty()
        && value.trim() == value
        && !value
            .bytes()
            .any(|byte| byte < ASCII_CONTROL_END_EXCLUSIVE || byte == ASCII_DELETE)
    {
        Ok(())
    } else {
        Err(GovernanceFabricError::InvalidIdentifier { field })
    }
}

fn update_len(hasher: &mut blake3::Hasher, value: usize) {
    let len = u64::try_from(value).unwrap_or(0);
    hasher.update(&len.to_le_bytes());
}

fn update_str(hasher: &mut blake3::Hasher, value: &str) {
    update_len(hasher, value.len());
    hasher.update(value.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex64(ch: char) -> String {
        std::iter::repeat_n(ch, 64).collect()
    }

    fn pinned_b3(ch: char) -> String {
        format!("{BLAKE3_REF_PREFIX}{}", hex64(ch))
    }

    fn sample_receipts(source_tree_id: &str) -> Vec<TransferableEvidenceReceipt> {
        vec![
            TransferableEvidenceReceipt {
                kind: TransferredReceiptKind::Octet,
                check_id: "octet.verified_purity".to_string(),
                receipt_digest: hex64('3'),
                source_tree_id: source_tree_id.to_string(),
                required_observables: BTreeSet::from(["ast.hir".to_string()]),
            },
            TransferableEvidenceReceipt {
                kind: TransferredReceiptKind::Test,
                check_id: "cargo.test.unit".to_string(),
                receipt_digest: hex64('4'),
                source_tree_id: source_tree_id.to_string(),
                required_observables: BTreeSet::from(["ast.hir".to_string(), "abi.v1".to_string()]),
            },
            TransferableEvidenceReceipt {
                kind: TransferredReceiptKind::NobleProof,
                check_id: "noble.lean4.kernel".to_string(),
                receipt_digest: hex64('5'),
                source_tree_id: source_tree_id.to_string(),
                required_observables: BTreeSet::from(["ast.hir".to_string()]),
            },
        ]
    }

    #[test]
    fn revision_classification_qualified_transfer_preserves_octet_test_noble_receipts() {
        let src = hex64('1');
        let rebased = hex64('2');
        let input = RevisionEvidenceTransferInput {
            source_tree_id: src.clone(),
            rebased_tree_id: rebased.clone(),
            revision_class: RevisionClass::Editorial,
            revision_relation: RevisionRelation::Equivalent,
            derivation_mode: RecipeDerivationMode::HermeticRecipe,
            qualification: Some(QualifiedTransformReceipt {
                rule_id: "mantle.wasm.rustfmt.observable-preserving.v1".to_string(),
                wasm_pack_digest: pinned_b3('a'),
                preserved_observables: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                    "symbols".to_string(),
                ]),
                sensitivity_projection: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
            }),
            admitted_transfer_rules: BTreeSet::from([
                "mantle.wasm.rustfmt.observable-preserving.v1".to_string(),
            ]),
            receipts: sample_receipts(&src),
        };

        let trusted_policy_rules =
            BTreeSet::from(["mantle.wasm.rustfmt.observable-preserving.v1".to_string()]);
        let verdict =
            evaluate_revision_evidence_transfer_with_policy(&input, &trusted_policy_rules)
                .expect("transfer succeeds");
        assert_eq!(verdict.decision, EvidenceTransferDecision::Transferred);
        assert!(verdict.observable_preserving);
        assert_eq!(verdict.transferred_receipts.len(), 3);
        assert!(verdict.invalidated_receipts.is_empty());
        assert_eq!(verdict.rebased_tree_id, rebased);
        assert_eq!(
            verdict.attestation_digest,
            compute_revision_evidence_transfer_attestation(&verdict)
        );
    }

    #[test]
    fn revision_classification_unqualified_or_semantic_change_invalidates_receipts_fail_closed() {
        let src = hex64('1');
        let rebased = hex64('2');
        let trusted_policy_rules =
            BTreeSet::from(["mantle.wasm.rustfmt.observable-preserving.v1".to_string()]);

        // Case A: semantic strengthening fails closed and invalidates all receipts.
        let semantic_input = RevisionEvidenceTransferInput {
            source_tree_id: src.clone(),
            rebased_tree_id: rebased.clone(),
            revision_class: RevisionClass::Strengthening,
            revision_relation: RevisionRelation::Stronger,
            derivation_mode: RecipeDerivationMode::HermeticRecipe,
            qualification: Some(QualifiedTransformReceipt {
                rule_id: "mantle.wasm.rustfmt.observable-preserving.v1".to_string(),
                wasm_pack_digest: pinned_b3('a'),
                preserved_observables: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
                sensitivity_projection: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
            }),
            admitted_transfer_rules: BTreeSet::from([
                "mantle.wasm.rustfmt.observable-preserving.v1".to_string(),
            ]),
            receipts: sample_receipts(&src),
        };
        let semantic_verdict =
            evaluate_revision_evidence_transfer_with_policy(&semantic_input, &trusted_policy_rules)
                .expect("evaluates fail-closed");
        assert_eq!(
            semantic_verdict.decision,
            EvidenceTransferDecision::Invalidated
        );
        assert!(!semantic_verdict.observable_preserving);
        assert!(semantic_verdict.transferred_receipts.is_empty());
        assert_eq!(semantic_verdict.invalidated_receipts.len(), 3);

        // Case B: default-off when rule is not explicitly admitted.
        let unadmitted_input = RevisionEvidenceTransferInput {
            source_tree_id: src.clone(),
            rebased_tree_id: rebased.clone(),
            revision_class: RevisionClass::Editorial,
            revision_relation: RevisionRelation::Equivalent,
            derivation_mode: RecipeDerivationMode::HermeticRecipe,
            qualification: Some(QualifiedTransformReceipt {
                rule_id: "mantle.wasm.unqualified.v1".to_string(),
                wasm_pack_digest: pinned_b3('b'),
                preserved_observables: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
                sensitivity_projection: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
            }),
            admitted_transfer_rules: BTreeSet::new(),
            receipts: sample_receipts(&src),
        };
        let unadmitted = evaluate_revision_evidence_transfer_with_policy(
            &unadmitted_input,
            &trusted_policy_rules,
        )
        .expect("unadmitted rule invalidates");
        assert_eq!(unadmitted.decision, EvidenceTransferDecision::Invalidated);
        assert!(unadmitted.transferred_receipts.is_empty());
        assert_eq!(unadmitted.invalidated_receipts.len(), 3);

        // Case C: hand-edited PijulResidual never transfers receipts.
        let residual_input = RevisionEvidenceTransferInput {
            source_tree_id: src.clone(),
            rebased_tree_id: rebased,
            revision_class: RevisionClass::Editorial,
            revision_relation: RevisionRelation::Equivalent,
            derivation_mode: RecipeDerivationMode::PijulResidual,
            qualification: None,
            admitted_transfer_rules: BTreeSet::new(),
            receipts: sample_receipts(&src),
        };
        let residual =
            evaluate_revision_evidence_transfer_with_policy(&residual_input, &trusted_policy_rules)
                .expect("residual invalidates");
        assert_eq!(residual.decision, EvidenceTransferDecision::Invalidated);
        assert!(residual.transferred_receipts.is_empty());

        // Case D: partial observable projection fails closed (receipt needs `abi.v1`, transform only preserves `ast.hir`).
        let partial_input = RevisionEvidenceTransferInput {
            source_tree_id: src.clone(),
            rebased_tree_id: hex64('2'),
            revision_class: RevisionClass::Editorial,
            revision_relation: RevisionRelation::Equivalent,
            derivation_mode: RecipeDerivationMode::HermeticRecipe,
            qualification: Some(QualifiedTransformReceipt {
                rule_id: "mantle.wasm.rustfmt.observable-preserving.v1".to_string(),
                wasm_pack_digest: pinned_b3('a'),
                preserved_observables: BTreeSet::from(["ast.hir".to_string()]),
                sensitivity_projection: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
            }),
            admitted_transfer_rules: BTreeSet::from([
                "mantle.wasm.rustfmt.observable-preserving.v1".to_string(),
            ]),
            receipts: sample_receipts(&src),
        };
        let partial =
            evaluate_revision_evidence_transfer_with_policy(&partial_input, &trusted_policy_rules)
                .expect("partial projection invalidates");
        assert_eq!(partial.decision, EvidenceTransferDecision::Invalidated);
        assert!(partial.transferred_receipts.is_empty());
    }

    #[test]
    #[allow(deprecated)]
    fn legacy_evaluate_revision_evidence_transfer_fails_closed_against_self_admission() {
        let src = hex64('1');
        let rebased = hex64('2');
        let self_admitted = RevisionEvidenceTransferInput {
            source_tree_id: src.clone(),
            rebased_tree_id: rebased,
            revision_class: RevisionClass::Editorial,
            revision_relation: RevisionRelation::Equivalent,
            derivation_mode: RecipeDerivationMode::HermeticRecipe,
            qualification: Some(QualifiedTransformReceipt {
                rule_id: "mantle.wasm.rustfmt.observable-preserving.v1".to_string(),
                wasm_pack_digest: pinned_b3('a'),
                preserved_observables: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
                sensitivity_projection: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
            }),
            admitted_transfer_rules: BTreeSet::from([
                "mantle.wasm.rustfmt.observable-preserving.v1".to_string(),
            ]),
            receipts: sample_receipts(&src),
        };
        let verdict =
            evaluate_revision_evidence_transfer(&self_admitted).expect("evaluates fail-closed");
        assert_eq!(verdict.decision, EvidenceTransferDecision::Invalidated);
        assert!(!verdict.observable_preserving);
        assert!(verdict.transferred_receipts.is_empty());
        assert_eq!(verdict.invalidated_receipts.len(), 3);
    }

    #[test]
    fn concurrent_change_disjoint_files_with_interface_invalidation_emits_replay_edges() {
        let change_rename = ChangeSemanticFootprint {
            change_id: "change-rename-api".to_string(),
            touched_files: BTreeSet::from(["crates/api/src/types.rs".to_string()]),
            assumed_interfaces: BTreeMap::new(),
            guaranteed_interfaces: BTreeMap::from([(
                "api::GateRequestV1".to_string(),
                "v2-renamed".to_string(),
            )]),
            invalidated_interfaces: BTreeSet::from(["api::GateRequestV1".to_string()]),
        };
        let change_caller = ChangeSemanticFootprint {
            change_id: "change-new-caller".to_string(),
            touched_files: BTreeSet::from(["crates/worker/src/caller.rs".to_string()]),
            assumed_interfaces: BTreeMap::from([(
                "api::GateRequestV1".to_string(),
                "v1-original".to_string(),
            )]),
            guaranteed_interfaces: BTreeMap::new(),
            invalidated_interfaces: BTreeSet::new(),
        };

        // Completely disjoint files, yet semantic invalidation must be detected regardless of input order.
        let verdict_ab =
            evaluate_concurrent_change_footprints(&[change_rename.clone(), change_caller.clone()])
                .expect("evaluates");
        let verdict_ba = evaluate_concurrent_change_footprints(&[change_caller, change_rename])
            .expect("evaluates");
        assert_eq!(verdict_ab, verdict_ba);

        match verdict_ab {
            ConcurrentFootprintVerdictV1::SemanticInvalidation {
                insert_replay_edges,
                ..
            } => {
                assert_eq!(insert_replay_edges.len(), 1);
                let edge = &insert_replay_edges[0];
                assert_eq!(edge.before_change_id, "change-rename-api");
                assert_eq!(edge.after_change_id, "change-new-caller");
                assert_eq!(edge.invalidated_interface, "api::GateRequestV1");
            }
            ConcurrentFootprintVerdictV1::NonInterfering { .. } => {
                panic!("expected SemanticInvalidation for interface break across disjoint files");
            }
        }
    }

    #[test]
    fn concurrent_change_non_interfering_and_cyclic_invalidation_fail_closed() {
        let independent_a = ChangeSemanticFootprint {
            change_id: "change-alpha".to_string(),
            touched_files: BTreeSet::from(["src/alpha.rs".to_string()]),
            assumed_interfaces: BTreeMap::from([("iface.core".to_string(), "v1".to_string())]),
            guaranteed_interfaces: BTreeMap::from([("iface.alpha".to_string(), "v1".to_string())]),
            invalidated_interfaces: BTreeSet::new(),
        };
        let independent_b = ChangeSemanticFootprint {
            change_id: "change-beta".to_string(),
            touched_files: BTreeSet::from(["src/beta.rs".to_string()]),
            assumed_interfaces: BTreeMap::from([("iface.core".to_string(), "v1".to_string())]),
            guaranteed_interfaces: BTreeMap::from([("iface.beta".to_string(), "v1".to_string())]),
            invalidated_interfaces: BTreeSet::new(),
        };

        let verdict = evaluate_concurrent_change_footprints(&[independent_a, independent_b])
            .expect("non-interfering");
        assert!(matches!(
            verdict,
            ConcurrentFootprintVerdictV1::NonInterfering { .. }
        ));

        // Mutual invalidation cycle fails closed.
        let cycle_a = ChangeSemanticFootprint {
            change_id: "cycle-a".to_string(),
            touched_files: BTreeSet::from(["src/a.rs".to_string()]),
            assumed_interfaces: BTreeMap::from([("iface.b".to_string(), "v1".to_string())]),
            guaranteed_interfaces: BTreeMap::new(),
            invalidated_interfaces: BTreeSet::from(["iface.a".to_string()]),
        };
        let cycle_b = ChangeSemanticFootprint {
            change_id: "cycle-b".to_string(),
            touched_files: BTreeSet::from(["src/b.rs".to_string()]),
            assumed_interfaces: BTreeMap::from([("iface.a".to_string(), "v1".to_string())]),
            guaranteed_interfaces: BTreeMap::new(),
            invalidated_interfaces: BTreeSet::from(["iface.b".to_string()]),
        };

        let err = evaluate_concurrent_change_footprints(&[cycle_a, cycle_b])
            .expect_err("mutual invalidation cycle must fail closed");
        assert!(matches!(
            err,
            GovernanceFabricError::CyclicSemanticInvalidation { .. }
        ));
    }

    #[test]
    fn consistency_and_typed_requirement_refinement_admits_verified_lean4_and_egglog() {
        let input = ConsistencyRefinementInput {
            spec_tree_digest: hex64('a'),
            query_outcomes: BTreeMap::from([
                (
                    AnalysisQueryKind::AssumptionsSatisfiable,
                    AnalysisStatus::Consistent,
                ),
                (
                    AnalysisQueryKind::ActivationReachable,
                    AnalysisStatus::Consistent,
                ),
                (
                    AnalysisQueryKind::GuaranteesCompatible,
                    AnalysisStatus::Consistent,
                ),
                (
                    AnalysisQueryKind::GuaranteeConstraining,
                    AnalysisStatus::Consistent,
                ),
            ]),
            registered_proof_checkers: BTreeSet::from([
                ProofCheckerKindV1::NobleLean4TripleKernel,
                ProofCheckerKindV1::OnixEgglog,
            ]),
            refinement_obligations: vec![
                RefinementProofObligation {
                    edge_id: "edge-lean4".to_string(),
                    relation: DependencyRelation::VerifiedCandidate,
                    assurance: Assurance::CheckedProof,
                    obligation_state: ObligationState::Supported,
                    proof_checker: ProofCheckerKindV1::NobleLean4TripleKernel,
                    obligation_digest: hex64('1'),
                    proof_receipt_digest: Some(hex64('2')),
                    checker_verified: true,
                },
                RefinementProofObligation {
                    edge_id: "edge-egglog".to_string(),
                    relation: DependencyRelation::VerifiedSpecification,
                    assurance: Assurance::CheckedProof,
                    obligation_state: ObligationState::Supported,
                    proof_checker: ProofCheckerKindV1::OnixEgglog,
                    obligation_digest: hex64('3'),
                    proof_receipt_digest: Some(hex64('4')),
                    checker_verified: true,
                },
            ],
        };

        let verdict = evaluate_consistency_and_refinement(&input).expect("evaluates");
        assert!(verdict.consistency_passed);
        assert!(verdict.all_obligations_verified);
        assert!(verdict.admitted);
        assert!(verdict.blocking_reasons.is_empty());
        assert_eq!(verdict.refinement_bindings.len(), 2);
    }

    #[test]
    fn consistency_inconsistent_and_unverified_refinement_fail_closed() {
        let input = ConsistencyRefinementInput {
            spec_tree_digest: hex64('b'),
            query_outcomes: BTreeMap::from([
                (
                    AnalysisQueryKind::AssumptionsSatisfiable,
                    AnalysisStatus::Consistent,
                ),
                (
                    AnalysisQueryKind::ActivationReachable,
                    AnalysisStatus::Vacuous,
                ),
                (
                    AnalysisQueryKind::GuaranteesCompatible,
                    AnalysisStatus::Inconsistent,
                ),
                (
                    AnalysisQueryKind::GuaranteeConstraining,
                    AnalysisStatus::Consistent,
                ),
            ]),
            registered_proof_checkers: BTreeSet::from([ProofCheckerKindV1::OnixEgglog]),
            refinement_obligations: vec![RefinementProofObligation {
                edge_id: "edge-unverified".to_string(),
                relation: DependencyRelation::VerifiedCandidate,
                assurance: Assurance::Reviewed,
                obligation_state: ObligationState::Pending,
                proof_checker: ProofCheckerKindV1::NobleLean4TripleKernel,
                obligation_digest: hex64('1'),
                proof_receipt_digest: None,
                checker_verified: false,
            }],
        };

        let verdict = evaluate_consistency_and_refinement(&input).expect("evaluates fail-closed");
        assert!(!verdict.consistency_passed);
        assert!(!verdict.all_obligations_verified);
        assert!(!verdict.admitted);
        assert!(verdict.blocking_reasons.len() >= 5);
    }

    #[test]
    fn scoped_claim_compact_lossless_archive_pack_dedups_and_round_trips() {
        let shared_block = b"cairn.scoped-claim.v1::deductive-proof-node-payload-0123456789abcdef";
        let mut payload_a = Vec::new();
        payload_a.extend_from_slice(shared_block);
        payload_a.extend_from_slice(b"::leaf-alpha");

        let mut payload_b = Vec::new();
        payload_b.extend_from_slice(shared_block);
        payload_b.extend_from_slice(b"::leaf-beta!");

        let claims = vec![
            ScopedClaimArchivePayload {
                claim_id: hex64('a'),
                claim_schema: CLAIM_SCHEMA_V1.to_string(),
                receipt_digest: hex64('1'),
                canonical_payload: payload_a.clone(),
            },
            ScopedClaimArchivePayload {
                claim_id: hex64('b'),
                claim_schema: CLAIM_SCHEMA_V1.to_string(),
                receipt_digest: hex64('2'),
                canonical_payload: payload_b.clone(),
            },
        ];

        let packed =
            pack_scoped_claim_archive("derive-world-cairn-governance", shared_block.len(), &claims)
                .expect("packs losslessly");

        // Shared first chunk is deduplicated across both claims in Iroh CAS.
        assert_eq!(packed.manifest.profile, LOSSLESS_PACK_PROFILE);
        assert!(packed.manifest.deduplicated_bytes < packed.manifest.uncompressed_bytes);
        assert_eq!(packed.manifest.dedup_chunks.len(), 3);
        for chunk_ref in &packed.manifest.dedup_chunks {
            assert!(is_pinned_blake3_ref(&chunk_ref.iroh_blob_ref));
        }

        let unpacked =
            verify_and_unpack_scoped_claim_archive(&packed.manifest, &packed.iroh_cas_chunks)
                .expect("exact lossless round-trip");
        assert_eq!(unpacked.get(&hex64('a')), Some(&payload_a));
        assert_eq!(unpacked.get(&hex64('b')), Some(&payload_b));
    }

    #[test]
    fn scoped_claim_compact_archive_detects_tampered_or_missing_iroh_chunk() {
        let claim = ScopedClaimArchivePayload {
            claim_id: hex64('c'),
            claim_schema: CLAIM_SCHEMA_V1.to_string(),
            receipt_digest: hex64('9'),
            canonical_payload: b"immutable deductive scoped-claim proof tree bytes".to_vec(),
        };
        let packed = pack_scoped_claim_archive("change-1", 16, &[claim]).expect("packs");

        // Tamper one byte in Iroh CAS -> fails closed with CorruptedArchiveChunk.
        let mut tampered_chunks = packed.iroh_cas_chunks.clone();
        let first_key = tampered_chunks
            .keys()
            .next()
            .expect("non-empty chunks")
            .clone();
        if let Some(bytes) = tampered_chunks.get_mut(&first_key) {
            bytes[0] ^= 0xff;
        }
        let err = verify_and_unpack_scoped_claim_archive(&packed.manifest, &tampered_chunks)
            .expect_err("tampered chunk must fail closed");
        assert!(matches!(
            err,
            GovernanceFabricError::CorruptedArchiveChunk { .. }
        ));

        // Missing chunk -> fails closed with MissingArchiveChunk.
        let mut missing_chunks = packed.iroh_cas_chunks;
        missing_chunks.remove(&first_key);
        let missing_err = verify_and_unpack_scoped_claim_archive(&packed.manifest, &missing_chunks)
            .expect_err("missing chunk must fail closed");
        assert!(matches!(
            missing_err,
            GovernanceFabricError::MissingArchiveChunk { .. }
        ));
    }

    #[test]
    fn qual_annotation_drift_migrates_cleanly_and_vetoes_verified_derived_bypass() {
        let candidate_tree = hex64('e');

        // Mechanical AST/WASM shift: byte offsets changed, AST digest unchanged -> Clean & bypass allowed.
        let mechanical_shift = QualAnnotationMigrationInput {
            annotation_id: "qual-concern-1".to_string(),
            kind: QualAnnotationKindV1::Concern,
            open: true,
            file_path: "crates/cairn-core/src/verified/policy.rs".to_string(),
            original_byte_start: 100,
            original_byte_end: 200,
            migrated_byte_start: 140,
            migrated_byte_end: 240,
            original_ast_digest: hex64('7'),
            migrated_ast_digest: hex64('7'),
        };
        let clean = evaluate_qual_annotation_drift(
            &candidate_tree,
            ReviewSurfacePartition::VerifiedDerived,
            RecipeDerivationMode::HermeticRecipe,
            &[mechanical_shift],
        )
        .expect("evaluates clean");
        assert_eq!(clean.status, AnnotationDriftStatus::Clean);
        assert_eq!(clean.status.as_gate_flag(), ANNOTATION_DRIFT_FLAG_CLEAN);
        assert!(clean.approval_bypass_allowed);
        assert!(clean.vetoing_annotation_ids.is_empty());

        // Semantic mutation inside open concern span -> DriftVeto overrides VerifiedDerived bypass!
        let semantic_edit = QualAnnotationMigrationInput {
            annotation_id: "qual-concern-1".to_string(),
            kind: QualAnnotationKindV1::Concern,
            open: true,
            file_path: "crates/cairn-core/src/verified/policy.rs".to_string(),
            original_byte_start: 100,
            original_byte_end: 200,
            migrated_byte_start: 100,
            migrated_byte_end: 215,
            original_ast_digest: hex64('7'),
            migrated_ast_digest: hex64('8'),
        };
        let veto = evaluate_qual_annotation_drift(
            &candidate_tree,
            ReviewSurfacePartition::VerifiedDerived,
            RecipeDerivationMode::HermeticRecipe,
            &[semantic_edit],
        )
        .expect("evaluates drift veto");
        assert_eq!(veto.status, AnnotationDriftStatus::DriftVeto);
        assert_eq!(veto.status.as_gate_flag(), ANNOTATION_DRIFT_FLAG_VETO);
        assert!(!veto.approval_bypass_allowed);
        assert_eq!(
            veto.vetoing_annotation_ids,
            vec!["qual-concern-1".to_string()]
        );

        // Clean annotations on IrreducibleDelta still require manual approval (bypass false).
        let residual_clean = evaluate_qual_annotation_drift(
            &candidate_tree,
            ReviewSurfacePartition::IrreducibleDelta,
            RecipeDerivationMode::PijulResidual,
            &[],
        )
        .expect("evaluates residual clean");
        assert_eq!(residual_clean.status, AnnotationDriftStatus::Clean);
        assert!(!residual_clean.approval_bypass_allowed);
    }

    #[test]
    fn pinned_wasm_cairn_pack_forbids_ambient_path_and_unpinned_digests() {
        let valid = PinnedWasmCairnPackV1 {
            schema_version: PINNED_WASM_CAIRN_PACK_SCHEMA_V1.to_string(),
            repo_id: "OnixResearch/cairn".to_string(),
            pack_digest: pinned_b3('f'),
            interface_id: WASM_CAIRN_INTERFACE_V1.to_string(),
            invocation_source: CairnInvocationSourceV1::PinnedWasmPack,
            policy_schema_digest: hex64('a'),
            allow_ambient_fallback: false,
        };
        assert_eq!(verify_pinned_wasm_cairn_pack(&valid), Ok(()));

        let mut ambient = valid.clone();
        ambient.invocation_source = CairnInvocationSourceV1::AmbientPathBinary;
        assert_eq!(
            verify_pinned_wasm_cairn_pack(&ambient),
            Err(GovernanceFabricError::AmbientCairnInvocationForbidden)
        );

        let mut fallback = valid.clone();
        fallback.allow_ambient_fallback = true;
        assert_eq!(
            verify_pinned_wasm_cairn_pack(&fallback),
            Err(GovernanceFabricError::AmbientCairnInvocationForbidden)
        );

        let mut unpinned = valid;
        unpinned.pack_digest = "cairn:latest".to_string();
        assert_eq!(
            verify_pinned_wasm_cairn_pack(&unpinned),
            Err(GovernanceFabricError::InvalidPinnedPackRef {
                field: "pack_digest",
            })
        );
    }

    #[test]
    fn floating_cairn_sync_tip_is_commutative_with_blake3_early_cutoff() {
        let base_specs = BTreeMap::from([(
            "specs/governance/spec.md".to_string(),
            b"# Governance Base Spec\n".to_vec(),
        )]);

        let delta_a = ArchivedSpecChangeDelta {
            change_id: "change-a".to_string(),
            added_requirements: BTreeMap::from([(
                "specs/governance/spec.md".to_string(),
                BTreeMap::from([(
                    "derive.cairn_gov.evidence_transfer".to_string(),
                    "Qualified evidence transfer must preserve observables.".to_string(),
                )]),
            )]),
            removed_requirements: BTreeMap::new(),
        };
        let delta_b = ArchivedSpecChangeDelta {
            change_id: "change-b".to_string(),
            added_requirements: BTreeMap::from([
                (
                    "specs/governance/spec.md".to_string(),
                    BTreeMap::from([(
                        "derive.cairn_gov.floating_sync".to_string(),
                        "Floating sync must be order-independent.".to_string(),
                    )]),
                ),
                (
                    "specs/archive/spec.md".to_string(),
                    BTreeMap::from([(
                        "derive.cairn_gov.iroh_archive".to_string(),
                        "Archives persist lossless BLAKE3 manifests.".to_string(),
                    )]),
                ),
            ]),
            removed_requirements: BTreeMap::new(),
        };

        let result_ab =
            compute_floating_cairn_sync_tip(&base_specs, &[delta_a.clone(), delta_b.clone()], None)
                .expect("sync (A, B)");
        let result_ba =
            compute_floating_cairn_sync_tip(&base_specs, &[delta_b.clone(), delta_a.clone()], None)
                .expect("sync (B, A)");

        // Strict commutativity: bit-identical digests and materialized specs for (A, B) vs (B, A).
        assert_eq!(
            result_ab.tip.accepted_specs_digest,
            result_ba.tip.accepted_specs_digest
        );
        assert_eq!(result_ab.tip.tip_digest, result_ba.tip.tip_digest);
        assert_eq!(
            result_ab.tip.archived_change_ids,
            result_ba.tip.archived_change_ids
        );
        assert_eq!(result_ab.materialized_specs, result_ba.materialized_specs);
        assert!(!result_ab.tip.early_cutoff_reused);

        // Re-running with previous accepted_specs_digest triggers BLAKE3 early cutoff.
        let cutoff = compute_floating_cairn_sync_tip(
            &base_specs,
            &[delta_b, delta_a.clone()],
            Some(&result_ab.tip.accepted_specs_digest),
        )
        .expect("early cutoff");
        assert!(cutoff.tip.early_cutoff_reused);
        assert_eq!(
            cutoff.tip.accepted_specs_digest,
            result_ab.tip.accepted_specs_digest
        );

        // Conflicting writes to the exact same (spec_path, requirement_id) fail closed.
        let conflicting = ArchivedSpecChangeDelta {
            change_id: "change-conflict".to_string(),
            added_requirements: BTreeMap::from([(
                "specs/governance/spec.md".to_string(),
                BTreeMap::from([(
                    "derive.cairn_gov.evidence_transfer".to_string(),
                    "Different conflicting requirement wording.".to_string(),
                )]),
            )]),
            removed_requirements: BTreeMap::new(),
        };
        let conflict_err =
            compute_floating_cairn_sync_tip(&base_specs, &[delta_a, conflicting], None)
                .expect_err("conflicting requirement text must fail closed");
        assert!(matches!(
            conflict_err,
            GovernanceFabricError::SpecDeltaConflict { .. }
        ));
    }

    #[test]
    fn floating_sync_removes_base_requirements_rejects_add_remove_conflict_and_ignores_cutoff_flag()
    {
        let base_specs = BTreeMap::from([(
            "specs/auth/spec.md".to_string(),
            b"# Auth Spec\nr[auth.legacy] Legacy token check.\nr[auth.strict] Strict check.\n"
                .to_vec(),
        )]);

        let remove_legacy = ArchivedSpecChangeDelta {
            change_id: "change-remove".to_string(),
            added_requirements: BTreeMap::new(),
            removed_requirements: BTreeMap::from([(
                "specs/auth/spec.md".to_string(),
                BTreeSet::from(["auth.legacy".to_string()]),
            )]),
        };
        let cold = compute_floating_cairn_sync_tip(
            &base_specs,
            std::slice::from_ref(&remove_legacy),
            None,
        )
        .expect("removal succeeds");
        let rendered = String::from_utf8(
            cold.materialized_specs
                .get("specs/auth/spec.md")
                .cloned()
                .unwrap_or_default(),
        )
        .expect("utf8");
        assert!(!rendered.contains("r[auth.legacy]"));
        assert!(rendered.contains("r[auth.strict]"));

        // Early-cutoff cache flag MUST NOT perturb content-addressed tip_digest.
        let warm = compute_floating_cairn_sync_tip(
            &base_specs,
            std::slice::from_ref(&remove_legacy),
            Some(&cold.tip.accepted_specs_digest),
        )
        .expect("warm cutoff succeeds");
        assert!(!cold.tip.early_cutoff_reused);
        assert!(warm.tip.early_cutoff_reused);
        assert_eq!(cold.tip.tip_digest, warm.tip.tip_digest);

        // Concurrent add + remove of same requirement fails closed with SpecDeltaConflict.
        let add_legacy = ArchivedSpecChangeDelta {
            change_id: "change-add".to_string(),
            added_requirements: BTreeMap::from([(
                "specs/auth/spec.md".to_string(),
                BTreeMap::from([("auth.legacy".to_string(), "Re-added.".to_string())]),
            )]),
            removed_requirements: BTreeMap::new(),
        };
        let err_ab = compute_floating_cairn_sync_tip(
            &base_specs,
            &[add_legacy.clone(), remove_legacy.clone()],
            None,
        )
        .expect_err("add/remove conflict");
        let err_ba =
            compute_floating_cairn_sync_tip(&base_specs, &[remove_legacy, add_legacy], None)
                .expect_err("add/remove conflict reversed");
        assert_eq!(err_ab, err_ba);
        assert!(matches!(
            err_ab,
            GovernanceFabricError::SpecDeltaConflict { .. }
        ));
    }

    #[test]
    fn evidence_transfer_with_policy_rejects_untrusted_self_admitted_rules() {
        let src = hex64('1');
        let rebased = hex64('2');
        let input = RevisionEvidenceTransferInput {
            source_tree_id: src.clone(),
            rebased_tree_id: rebased,
            revision_class: RevisionClass::Editorial,
            revision_relation: RevisionRelation::Equivalent,
            derivation_mode: RecipeDerivationMode::HermeticRecipe,
            qualification: Some(QualifiedTransformReceipt {
                rule_id: "attacker.self_admitted.v1".to_string(),
                wasm_pack_digest: pinned_b3('a'),
                preserved_observables: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
                sensitivity_projection: BTreeSet::from([
                    "ast.hir".to_string(),
                    "abi.v1".to_string(),
                ]),
            }),
            admitted_transfer_rules: BTreeSet::from(["attacker.self_admitted.v1".to_string()]),
            receipts: sample_receipts(&src),
        };
        let trusted_policy_rules =
            BTreeSet::from(["mantle.wasm.rustfmt.observable-preserving.v1".to_string()]);
        let verdict =
            evaluate_revision_evidence_transfer_with_policy(&input, &trusted_policy_rules)
                .expect("evaluates fail-closed");
        assert_eq!(verdict.decision, EvidenceTransferDecision::Invalidated);
        assert!(verdict.transferred_receipts.is_empty());
        assert_eq!(verdict.invalidated_receipts.len(), 3);
    }

    #[test]
    fn concurrent_footprints_reject_overlapping_files_and_conflicting_guarantees() {
        let a = ChangeSemanticFootprint {
            change_id: "change-a".to_string(),
            touched_files: BTreeSet::from(["src/shared.rs".to_string()]),
            assumed_interfaces: BTreeMap::new(),
            guaranteed_interfaces: BTreeMap::new(),
            invalidated_interfaces: BTreeSet::new(),
        };
        let b = ChangeSemanticFootprint {
            change_id: "change-b".to_string(),
            touched_files: BTreeSet::from(["src/shared.rs".to_string()]),
            assumed_interfaces: BTreeMap::new(),
            guaranteed_interfaces: BTreeMap::new(),
            invalidated_interfaces: BTreeSet::new(),
        };
        let overlap_err = evaluate_concurrent_change_footprints(&[a, b])
            .expect_err("overlapping touched_files must fail closed");
        assert!(matches!(
            overlap_err,
            GovernanceFabricError::OverlappingTouchedFiles { .. }
        ));

        let g1 = ChangeSemanticFootprint {
            change_id: "change-1".to_string(),
            touched_files: BTreeSet::from(["src/a.rs".to_string()]),
            assumed_interfaces: BTreeMap::new(),
            guaranteed_interfaces: BTreeMap::from([(
                "api::Protocol".to_string(),
                "v2-alpha".to_string(),
            )]),
            invalidated_interfaces: BTreeSet::new(),
        };
        let g2 = ChangeSemanticFootprint {
            change_id: "change-2".to_string(),
            touched_files: BTreeSet::from(["src/b.rs".to_string()]),
            assumed_interfaces: BTreeMap::new(),
            guaranteed_interfaces: BTreeMap::from([(
                "api::Protocol".to_string(),
                "v2-beta".to_string(),
            )]),
            invalidated_interfaces: BTreeSet::new(),
        };
        let conflict_err = evaluate_concurrent_change_footprints(&[g1, g2])
            .expect_err("conflicting guaranteed_interfaces must be an explicit conflict");
        assert!(matches!(
            conflict_err,
            GovernanceFabricError::ConflictingGuaranteedInterface { .. }
        ));
    }

    #[test]
    fn archive_pack_verification_rejects_overflow_orphans_duplicates_and_length_mismatch() {
        let claim = ScopedClaimArchivePayload {
            claim_id: hex64('c'),
            claim_schema: CLAIM_SCHEMA_V1.to_string(),
            receipt_digest: hex64('9'),
            canonical_payload: b"lossless-payload".to_vec(),
        };
        let packed = pack_scoped_claim_archive("change-1", 16, &[claim]).expect("packs");

        // 1. Duplicate claim_id rejected.
        let mut dup = packed.manifest.clone();
        dup.entries.push(dup.entries[0].clone());
        dup.uncompressed_bytes *= 2;
        dup.pack_root_digest = compute_scoped_claim_archive_pack_root(&dup);
        assert!(matches!(
            verify_and_unpack_scoped_claim_archive(&dup, &packed.iroh_cas_chunks),
            Err(GovernanceFabricError::DuplicateIdentifier { .. })
        ));

        // 2. Unreferenced orphan chunk rejected.
        let mut orphan = packed.manifest.clone();
        let orphan_bytes = b"orphan".to_vec();
        let orphan_digest = blake3::hash(&orphan_bytes).to_hex().to_string();
        orphan.dedup_chunks.push(ArchiveChunkRefV1 {
            chunk_digest: orphan_digest.clone(),
            byte_length: 6,
            iroh_blob_ref: format!("{BLAKE3_REF_PREFIX}{orphan_digest}"),
        });
        orphan
            .dedup_chunks
            .sort_by(|l, r| l.chunk_digest.cmp(&r.chunk_digest));
        orphan.deduplicated_bytes += 6;
        orphan.pack_root_digest = compute_scoped_claim_archive_pack_root(&orphan);
        let mut chunks_with_orphan = packed.iroh_cas_chunks.clone();
        chunks_with_orphan.insert(orphan_digest, orphan_bytes);
        assert!(matches!(
            verify_and_unpack_scoped_claim_archive(&orphan, &chunks_with_orphan),
            Err(GovernanceFabricError::UnreferencedArchiveChunk { .. })
        ));

        // 3. u64 overflow in dedup_chunks rejected (never saturates).
        let mut overflow = packed.manifest.clone();
        overflow.dedup_chunks.push(ArchiveChunkRefV1 {
            chunk_digest: hex64('f'),
            byte_length: u64::MAX,
            iroh_blob_ref: pinned_b3('f'),
        });
        overflow
            .dedup_chunks
            .sort_by(|l, r| l.chunk_digest.cmp(&r.chunk_digest));
        overflow.deduplicated_bytes = u64::MAX;
        overflow.pack_root_digest = compute_scoped_claim_archive_pack_root(&overflow);
        assert_eq!(
            validate_scoped_claim_archive_pack(&overflow),
            Err(GovernanceFabricError::ByteAccountingOverflow {
                field: "deduplicated_bytes",
            })
        );

        // 4. Chunk byte_length mismatch against actual CAS bytes rejected.
        let mut bad_len = packed.manifest.clone();
        bad_len.dedup_chunks[0].byte_length = 999;
        bad_len.deduplicated_bytes = 999;
        bad_len.entries[0].payload_bytes = 999;
        bad_len.uncompressed_bytes = 999;
        bad_len.pack_root_digest = compute_scoped_claim_archive_pack_root(&bad_len);
        assert!(matches!(
            verify_and_unpack_scoped_claim_archive(&bad_len, &packed.iroh_cas_chunks),
            Err(GovernanceFabricError::ByteAccountingMismatch {
                field: "dedup_chunks.byte_length",
                ..
            })
        ));
    }
}
