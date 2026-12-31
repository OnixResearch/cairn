use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::interactions::affected_invariants_for_assumption;
use super::parse::identity;
use super::types::*;
use super::{CANDIDATE_IDENTITY_DOMAIN_V1, OBLIGATION_IDENTITY_DOMAIN_V1};

fn composition_ref(composition: &CompositionCandidate) -> CompositionRef {
    CompositionRef {
        id: composition.id.clone(),
        order: composition.order.clone(),
        fixed: composition.fixed,
    }
}

fn normalize_composition_refs(refs: &[CompositionRef]) -> Vec<CompositionRef> {
    let mut sorted = refs.to_vec();
    sorted.sort();
    sorted.dedup();
    sorted
}

#[derive(Serialize)]
struct CandidateBasis<'a> {
    participants: &'a [String],
    binding: &'a BTreeMap<String, CandidateParticipant>,
    compositions: &'a [CompositionRef],
    context: &'a CaseContext,
}

pub(super) fn participant_bound(footprint: &AdmittedFootprint) -> CandidateParticipant {
    let mut requirements = BTreeMap::new();
    for (requirement_id, bound) in &footprint.requirements {
        requirements.insert(requirement_id.clone(), bound.summary(requirement_id));
    }
    CandidateParticipant {
        source_revision: footprint.change.source_revision.clone(),
        intent_revision: footprint.change.intent_revision.clone(),
        requirements,
    }
}

pub(super) fn outcome_counts(obligations: &[CompatibilityObligation]) -> OutcomeCounts {
    let mut counts = OutcomeCounts {
        conflict: 0,
        needs_joint_evidence: 0,
        supported_within_declared_scope: 0,
        unknown: 0,
    };
    for obligation in obligations {
        match obligation.outcome {
            ObligationOutcome::Conflict => counts.conflict += 1,
            ObligationOutcome::NeedsJointEvidence => counts.needs_joint_evidence += 1,
            ObligationOutcome::SupportedWithinDeclaredScope => {
                counts.supported_within_declared_scope += 1;
            }
            ObligationOutcome::Unknown => counts.unknown += 1,
        }
    }
    counts
}

pub(super) struct ObligationDraft {
    pub(super) id: String,
    pub(super) participants: Vec<String>,
    pub(super) candidate: CombinedCandidate,
    pub(super) interactions: Vec<DerivedInteraction>,
    pub(super) affected_claims: Vec<String>,
    pub(super) affected_interfaces: Vec<String>,
    pub(super) configurations: BTreeMap<String, String>,
    pub(super) affected_invariants: Vec<String>,
    pub(super) integration_conditions: Vec<IntegrationConditionStatus>,
    pub(super) required_evidence: Vec<RequiredEvidence>,
    pub(super) order_sensitive: bool,
    pub(super) commutativity_required: bool,
    pub(super) propositions: ObligationPropositions,
    pub(super) outcome: ObligationOutcome,
    pub(super) outcome_basis: String,
    pub(super) evidence: EvidenceDisposition,
    pub(super) path: Vec<ExplanationStep>,
    pub(super) fingerprint: ObligationFingerprint,
}

// r[impl cairn.concurrent_footprints.obligation]
// r[impl cairn.concurrent_footprints.explanation]
pub(super) fn build_obligation(
    admitted: &AdmittedCase,
    pair: (&str, &str),
    interactions: &[DerivedInteraction],
    gaps: &mut Vec<DeclarationGap>,
) -> Result<ObligationDraft, FootprintError> {
    let mut ordered = interactions.to_vec();
    ordered.sort_by(|left, right| left.id.cmp(&right.id));
    let interactions: &[DerivedInteraction] = &ordered;
    let pair_set: BTreeSet<String> = [pair.0.to_owned(), pair.1.to_owned()].into_iter().collect();
    let candidates: Vec<&CompositionCandidate> = admitted
        .compositions
        .iter()
        .filter(|composition| {
            pair_set
                .iter()
                .all(|participant| composition.participants.contains(participant))
        })
        .collect();
    let minimum = candidates
        .iter()
        .map(|composition| composition.participants.len())
        .min();
    let selected: Vec<&CompositionCandidate> = candidates
        .into_iter()
        .filter(|composition| Some(composition.participants.len()) == minimum)
        .collect();
    let admitted_compositions: Vec<CompositionRef> = selected
        .iter()
        .filter(|composition| composition.admitted)
        .map(|composition| composition_ref(composition))
        .collect();
    let admitted_compositions = normalize_composition_refs(&admitted_compositions);
    let participants: Vec<String> = if let Some(first) = selected.first() {
        let mut participants = first.participants.clone();
        participants.sort();
        participants
    } else {
        let mut participants = vec![pair.0.to_owned(), pair.1.to_owned()];
        participants.sort();
        participants
    };
    if admitted_compositions.is_empty() {
        gaps.push(DeclarationGap {
            kind: if selected.is_empty() {
                "composition_undeclared".into()
            } else {
                "no_admitted_composition".into()
            },
            change: pair.0.to_owned(),
            reference: pair.1.to_owned(),
            detail: format!(
                "no admitted composition covers changes {} and {}",
                pair.0, pair.1
            ),
        });
    }
    let mut binding = BTreeMap::new();
    for participant in &participants {
        let footprint = admitted.footprints.get(participant).ok_or_else(|| {
            FootprintError::InvalidInput(format!("composition names unknown change {participant}"))
        })?;
        let participant_bound = participant_bound(footprint);
        binding.insert(participant.clone(), participant_bound);
    }
    let candidate_blake3 = identity(
        CANDIDATE_IDENTITY_DOMAIN_V1,
        &CandidateBasis {
            participants: &participants,
            binding: &binding,
            compositions: &admitted_compositions,
            context: &admitted.context,
        },
    )?;
    let candidate = CombinedCandidate {
        participants: participants.clone(),
        binding,
        compositions: admitted_compositions.clone(),
        context: admitted.context.clone(),
        combined_candidate_blake3: candidate_blake3,
    };

    let mut affected_claims = BTreeSet::new();
    let mut interfaces = BTreeSet::new();
    let mut configurations: BTreeMap<String, String> = BTreeMap::new();
    let mut affected_invariants = BTreeSet::new();
    for interaction in interactions {
        affected_claims.extend(interaction.affected_claims.iter().cloned());
        for interface in &interaction.interfaces {
            interfaces.insert(interface.clone());
        }
        if let Some(interface) = interaction
            .interfaces
            .first()
            .filter(|_| interaction.kind == InteractionKind::InterfaceConfigurationMismatch)
        {
            let mut identities: Vec<String> = interaction.configurations.clone();
            identities.sort();
            if let Some(first) = identities.first() {
                configurations.insert(interface.clone(), first.clone());
            }
        }
        if let Some(invariant) = &interaction.invariant {
            affected_invariants.insert(invariant.clone());
        }
        if interaction.kind == InteractionKind::ChangedGuaranteeAffectsAssumption {
            if let (Some(assumption_id), Some(_)) =
                (&interaction.assumption, &interaction.guarantee)
            {
                for invariant in affected_invariants_for_assumption(
                    admitted,
                    &interaction.consumer_change,
                    &interaction.producer_change,
                    assumption_id,
                    &interaction.interfaces,
                ) {
                    affected_invariants.insert(invariant);
                }
            }
        }
    }
    for participant in &participants {
        let Some(footprint) = admitted.footprints.get(participant) else {
            continue;
        };
        for (interface_id, interface) in &footprint.interfaces {
            if interfaces.contains(interface_id) {
                configurations
                    .entry(interface_id.clone())
                    .or_insert_with(|| interface.configuration_blake3.clone());
            }
        }
    }
    let mut order_sensitive = false;
    for shared in interfaces.iter() {
        let mut flags = Vec::new();
        for participant in &participants {
            if let Some(footprint) = admitted.footprints.get(participant) {
                if let Some(interface) = footprint.interfaces.get(shared) {
                    flags.push(interface.order_sensitive);
                }
            }
        }
        if flags.iter().any(|flag| *flag) {
            order_sensitive = true;
        }
    }
    let distinct_orders: BTreeSet<Vec<String>> = admitted_compositions
        .iter()
        .map(|composition| composition.order.clone())
        .collect();
    if distinct_orders.len() > 1 {
        order_sensitive = true;
    }
    let single_fixed = admitted_compositions.len() == 1 && admitted_compositions[0].fixed;
    let commutativity_required = order_sensitive && !single_fixed;

    let mut integration_conditions = Vec::new();
    let mut condition_ids = BTreeSet::new();
    for invariant_id in &affected_invariants {
        for participant in &participants {
            let Some(footprint) = admitted.footprints.get(participant) else {
                continue;
            };
            let Some(invariant) = footprint.invariants.get(invariant_id) else {
                continue;
            };
            for condition in &invariant.invariant.required_conditions {
                if !condition_ids.insert(condition.id.clone()) {
                    continue;
                }
                let provided_by: Vec<String> = participants
                    .iter()
                    .filter(|candidate| {
                        admitted
                            .footprints
                            .get(*candidate)
                            .is_some_and(|footprint| {
                                footprint.provided_conditions.contains(&condition.id)
                            })
                    })
                    .cloned()
                    .collect();
                integration_conditions.push(IntegrationConditionStatus {
                    id: condition.id.clone(),
                    statement: condition.statement.clone(),
                    state: if provided_by.is_empty() {
                        "missing".into()
                    } else {
                        "provided".into()
                    },
                    provided_by,
                });
            }
        }
    }
    integration_conditions.sort_by(|left, right| left.id.cmp(&right.id));

    let required_evidence = vec![
        RequiredEvidence {
            proposition: PropositionKind::Coexistence,
            requirement: "joint-evidence.proposition.coexistence".into(),
            scope: if admitted_compositions.len() > 1 {
                "all_admitted_compositions".into()
            } else {
                "declared_composition".into()
            },
        },
        RequiredEvidence {
            proposition: PropositionKind::InvariantPreservation,
            requirement: "joint-evidence.proposition.invariant-preservation".into(),
            scope: if admitted_compositions.len() > 1 {
                "all_admitted_compositions".into()
            } else {
                "declared_composition".into()
            },
        },
        RequiredEvidence {
            proposition: PropositionKind::Commutativity,
            requirement: "joint-evidence.proposition.commutativity".into(),
            scope: if commutativity_required {
                "all_admitted_compositions".into()
            } else if order_sensitive {
                "not_required_fixed_composition".into()
            } else {
                "not_applicable".into()
            },
        },
    ];

    let interaction_ids: Vec<String> = interactions
        .iter()
        .map(|interaction| interaction.id.clone())
        .collect();
    let obligation_basis = (
        candidate.combined_candidate_blake3.clone(),
        interaction_ids.clone(),
        affected_claims.iter().cloned().collect::<Vec<String>>(),
        vec![
            PropositionKind::Coexistence,
            PropositionKind::InvariantPreservation,
            PropositionKind::Commutativity,
        ],
        affected_invariants.iter().cloned().collect::<Vec<String>>(),
        integration_conditions
            .iter()
            .map(|condition| condition.id.clone())
            .collect::<Vec<String>>(),
    );
    let obligation_id = identity(OBLIGATION_IDENTITY_DOMAIN_V1, &obligation_basis)?;

    let mut fingerprint_dependencies: BTreeMap<String, String> = BTreeMap::new();
    for interaction in interactions {
        match interaction.kind {
            InteractionKind::ChangedGuaranteeAffectsAssumption => {
                let (Some(guarantee_id), Some(assumption_id)) =
                    (&interaction.guarantee, &interaction.assumption)
                else {
                    continue;
                };
                let Some(producer) = admitted.footprints.get(&interaction.producer_change) else {
                    continue;
                };
                let Some(guarantee) = producer.guarantees.get(guarantee_id) else {
                    continue;
                };
                let current_identity = guarantee
                    .current_identity
                    .clone()
                    .unwrap_or_else(|| "removed".into());
                fingerprint_dependencies.insert(
                    format!("guarantee.{}.{}", interaction.producer_change, guarantee_id),
                    current_identity,
                );
                let Some(consumer) = admitted.footprints.get(&interaction.consumer_change) else {
                    continue;
                };
                if let Some(assumption) = consumer
                    .assumptions
                    .iter()
                    .find(|candidate| candidate.id == *assumption_id)
                {
                    fingerprint_dependencies.insert(
                        format!(
                            "assumption.{}.{}",
                            interaction.consumer_change, assumption_id
                        ),
                        assumption.consumed_identity.clone(),
                    );
                }
            }
            InteractionKind::InvalidationAffectsEvidenceBasis
            | InteractionKind::InvalidationUnderminesInvariant => {
                if let Some(invalidation_id) = &interaction.invalidation {
                    if let Some(producer) = admitted.footprints.get(&interaction.producer_change) {
                        if let Some(invalidation) = producer
                            .invalidated
                            .iter()
                            .find(|candidate| candidate.id == *invalidation_id)
                        {
                            fingerprint_dependencies.insert(
                                format!(
                                    "invalidation.{}.{}",
                                    interaction.producer_change, invalidation_id
                                ),
                                invalidation.obligation.clone(),
                            );
                        }
                    }
                }
                if let Some(basis_id) = &interaction.evidence_basis {
                    if let Some(consumer) = admitted.footprints.get(&interaction.consumer_change) {
                        if let Some(basis) = consumer
                            .evidence_basis
                            .iter()
                            .find(|candidate| candidate.id == *basis_id)
                        {
                            fingerprint_dependencies.insert(
                                format!(
                                    "evidence-basis.{}.{}",
                                    interaction.consumer_change, basis_id
                                ),
                                basis.obligations.join(","),
                            );
                        }
                    }
                }
            }
            InteractionKind::OverlappingInvariantCommitment => {
                if let Some(invariant_id) = &interaction.invariant {
                    for change in [&interaction.producer_change, &interaction.consumer_change] {
                        if let Some(invariant) = admitted
                            .footprints
                            .get(change)
                            .and_then(|footprint| footprint.invariants.get(invariant_id))
                        {
                            fingerprint_dependencies.insert(
                                format!("invariant.{change}.{invariant_id}"),
                                invariant.commitment_identity.clone(),
                            );
                        }
                    }
                }
            }
            InteractionKind::InterfaceConfigurationMismatch
            | InteractionKind::InterfaceOperationConflict => {}
        }
    }
    let mut fingerprint_configurations: BTreeMap<String, String> = BTreeMap::new();
    for interface in &interfaces {
        for participant in &participants {
            if let Some(declared) = admitted
                .footprints
                .get(participant)
                .and_then(|footprint| footprint.interfaces.get(interface))
            {
                fingerprint_configurations
                    .insert(interface.clone(), declared.configuration_blake3.clone());
                break;
            }
        }
    }
    let mut fingerprint_participants = BTreeMap::new();
    for participant in &participants {
        if let Some(footprint) = admitted.footprints.get(participant) {
            fingerprint_participants.insert(
                participant.clone(),
                footprint.change.intent_revision.clone(),
            );
        }
    }
    let mut composition_fingerprint = Vec::new();
    for composition in &admitted_compositions {
        composition_fingerprint.push(format!(
            "{}:{}:{}",
            composition.id,
            composition.order.join(">"),
            composition.fixed
        ));
    }
    let fingerprint = ObligationFingerprint {
        obligation_id: obligation_id.clone(),
        participants: fingerprint_participants,
        dependencies: fingerprint_dependencies,
        configurations: fingerprint_configurations,
        composition: composition_fingerprint,
    };

    // Evidence admission.
    let mut evidence = EvidenceDisposition {
        admitted: Vec::new(),
        rejected: Vec::new(),
        insufficient: Vec::new(),
        individual_receipts_considered: admitted
            .individual_receipts
            .iter()
            .filter(|receipt| participants.contains(&receipt.change))
            .map(|receipt| receipt.id.clone())
            .collect(),
        individual_receipts_do_not_discharge: true,
    };
    let mut coexistence = PropositionState::NotEstablished;
    let mut preservation = PropositionState::NotEstablished;
    let mut commutativity = if order_sensitive {
        PropositionState::NotEstablished
    } else {
        PropositionState::NotApplicable
    };
    let mut applicable_evidence: Vec<&JointEvidence> = admitted
        .joint_evidence
        .iter()
        .filter(|candidate_evidence| candidate_evidence.obligation == obligation_id)
        .collect();
    applicable_evidence.sort_by(|left, right| left.id.cmp(&right.id));
    for candidate_evidence in applicable_evidence {
        let mut reasons = Vec::new();
        if candidate_evidence.combined_candidate_blake3 != candidate.combined_candidate_blake3 {
            reasons.push("candidate_mismatch".to_string());
        }
        let mut evidence_participants = candidate_evidence.participants.clone();
        evidence_participants.sort();
        evidence_participants.dedup();
        if evidence_participants != participants {
            reasons.push("participants_mismatch".to_string());
        }
        if candidate_evidence.context != admitted.context {
            reasons.push("context_mismatch".to_string());
        }
        for claim in &affected_claims {
            if !candidate_evidence.affected_claims.contains(claim) {
                reasons.push(format!("affected_claim_missing:{claim}"));
            }
        }
        let declared = normalize_composition_refs(&candidate_evidence.compositions);
        let composition_matches = match candidate_evidence.scope {
            EvidenceScope::AllAdmittedCompositions => {
                !declared.is_empty() && declared == admitted_compositions
            }
            EvidenceScope::DeclaredComposition | EvidenceScope::Witness => {
                declared.len() == 1 && admitted_compositions.contains(&declared[0])
            }
        };
        if !composition_matches {
            reasons.push("composition_mismatch".to_string());
        }
        let mut seen = BTreeSet::new();
        for proposition in &candidate_evidence.propositions {
            if !seen.insert(proposition.proposition) {
                reasons.push(format!(
                    "duplicate_proposition:{}",
                    proposition.proposition.tag()
                ));
            }
        }
        if !reasons.is_empty() {
            reasons.sort();
            evidence.rejected.push(EvidenceRejection {
                id: candidate_evidence.id.clone(),
                reasons,
            });
            continue;
        }
        if candidate_evidence.scope == EvidenceScope::Witness {
            // A satisfiability witness is one model. It establishes neither
            // coexistence nor preservation over the admitted composition set.
            evidence.insufficient.push(EvidenceRejection {
                id: candidate_evidence.id.clone(),
                reasons: vec![
                    "no_required_proposition_supported".to_string(),
                    "witness_scope_insufficient".to_string(),
                ],
            });
            continue;
        }
        let covers_all = candidate_evidence.scope == EvidenceScope::AllAdmittedCompositions
            || admitted_compositions.len() == 1;
        let mut contributed = false;
        for proposition in &candidate_evidence.propositions {
            if proposition.state != PropositionState::Supported {
                continue;
            }
            match proposition.proposition {
                PropositionKind::Coexistence if covers_all => {
                    coexistence = PropositionState::Supported;
                    contributed = true;
                }
                PropositionKind::InvariantPreservation
                    if candidate_evidence.scope == EvidenceScope::AllAdmittedCompositions =>
                {
                    if admitted_compositions.len() > 1 || covers_all {
                        preservation = PropositionState::Supported;
                        contributed = true;
                    }
                }
                PropositionKind::InvariantPreservation
                    if candidate_evidence.scope == EvidenceScope::DeclaredComposition
                        && admitted_compositions.len() == 1 =>
                {
                    preservation = PropositionState::Supported;
                    contributed = true;
                }
                PropositionKind::Commutativity
                    if candidate_evidence.scope == EvidenceScope::AllAdmittedCompositions
                        && commutativity_required =>
                {
                    commutativity = PropositionState::Supported;
                    contributed = true;
                }
                _ => {}
            }
        }
        if contributed {
            evidence.admitted.push(candidate_evidence.id.clone());
        } else {
            let mut reasons = vec!["no_required_proposition_supported".to_string()];
            if candidate_evidence.scope == EvidenceScope::Witness {
                reasons.push("witness_scope_insufficient".to_string());
            }
            evidence.insufficient.push(EvidenceRejection {
                id: candidate_evidence.id.clone(),
                reasons,
            });
        }
    }

    let conflicts: Vec<&DerivedInteraction> = interactions
        .iter()
        .filter(|interaction| interaction.assessment.outcome == ObligationOutcome::Conflict)
        .collect();
    let unknowns: Vec<&DerivedInteraction> = interactions
        .iter()
        .filter(|interaction| interaction.assessment.outcome == ObligationOutcome::Unknown)
        .collect();
    let participant_unknown = participants.iter().any(|participant| {
        admitted
            .footprints
            .get(participant)
            .is_some_and(|footprint| !footprint.unknown.is_empty())
    });
    let participant_gap = gaps.iter().any(|gap| participants.contains(&gap.change));
    let discharged = coexistence == PropositionState::Supported
        && preservation == PropositionState::Supported
        && (!commutativity_required || commutativity == PropositionState::Supported);

    let (outcome, outcome_basis) = if !conflicts.is_empty() {
        (
            ObligationOutcome::Conflict,
            conflicts
                .iter()
                .map(|interaction| interaction.assessment.basis.clone())
                .collect::<Vec<String>>()
                .join("; "),
        )
    } else if participant_unknown || participant_gap || admitted_compositions.is_empty() {
        let mut reasons = Vec::new();
        if participant_unknown {
            reasons.push("a participant declares unknown scope".to_string());
        }
        if participant_gap {
            reasons.push("a participant has an unresolved declaration gap".to_string());
        }
        if admitted_compositions.is_empty() {
            reasons.push("no admitted composition names the participants".to_string());
        }
        (ObligationOutcome::Unknown, reasons.join("; "))
    } else if !unknowns.is_empty() {
        (
            ObligationOutcome::Unknown,
            unknowns
                .iter()
                .map(|interaction| interaction.assessment.basis.clone())
                .collect::<Vec<String>>()
                .join("; "),
        )
    } else if discharged {
        (
            ObligationOutcome::SupportedWithinDeclaredScope,
            format!(
                "joint evidence {} covers coexistence and invariant preservation for compositions [{}]{}",
                evidence.admitted.join(","),
                admitted_compositions
                    .iter()
                    .map(|composition| composition.id.clone())
                    .collect::<Vec<String>>()
                    .join(","),
                if commutativity_required {
                    format!(
                        " and commutativity ({})",
                        commutativity.tag()
                    )
                } else if order_sensitive {
                    " under the declared fixed composition; commutativity remains not established".into()
                } else {
                    "; commutativity is not applicable".into()
                }
            ),
        )
    } else {
        (
            ObligationOutcome::NeedsJointEvidence,
            format!(
                "coexistence={}, invariant_preservation={}, commutativity={}",
                coexistence.tag(),
                preservation.tag(),
                commutativity.tag()
            ),
        )
    };

    let mut path = Vec::new();
    let mut step = 0usize;
    for interaction in interactions {
        match interaction.kind {
            InteractionKind::ChangedGuaranteeAffectsAssumption => {
                if let (Some(guarantee), Some(assumption)) =
                    (&interaction.guarantee, &interaction.assumption)
                {
                    if let Some(producer) = admitted.footprints.get(&interaction.producer_change) {
                        if let Some(changed) = producer.guarantees.get(guarantee) {
                            step += 1;
                            path.push(ExplanationStep {
                                step,
                                kind: "guarantee_change".into(),
                                change: Some(interaction.producer_change.clone()),
                                reference: Some(guarantee.clone()),
                                detail: format!(
                                    "guarantee {} in requirement {} changed {} to {}",
                                    guarantee,
                                    changed
                                        .current_requirement
                                        .as_deref()
                                        .or(changed.previous_requirement.as_deref())
                                        .unwrap_or("unknown"),
                                    changed.previous_identity.as_deref().unwrap_or("none"),
                                    changed.current_identity.as_deref().unwrap_or("none")
                                ),
                            });
                        }
                    }
                    if let Some(consumer) = admitted.footprints.get(&interaction.consumer_change) {
                        if let Some(consumed) = consumer
                            .assumptions
                            .iter()
                            .find(|candidate| candidate.id == *assumption)
                        {
                            step += 1;
                            path.push(ExplanationStep {
                                step,
                                kind: "assumption_consumption".into(),
                                change: Some(interaction.consumer_change.clone()),
                                reference: Some(assumption.clone()),
                                detail: format!(
                                    "assumption {} in requirement {} consumes identity {} with {} dependency and meaning \"{}\"",
                                    assumption,
                                    consumed.requirement_id,
                                    consumed.consumed_identity,
                                    consumed.dependency.tag(),
                                    consumed.meaning
                                ),
                            });
                        }
                    }
                }
                if let Some(check) = &interaction.finite {
                    step += 1;
                    path.push(ExplanationStep {
                        step,
                        kind: "finite_check".into(),
                        change: Some(interaction.producer_change.clone()),
                        reference: Some(check.requirement_id.clone()),
                        detail: format!(
                            "{} worlds ({} examined, {} evaluations): previous_implies_assumption={:?}, current_implies_assumption={:?}{}",
                            check.worlds,
                            check.worlds_examined,
                            check.evaluations,
                            check.previous_implies_assumption,
                            check.current_implies_assumption,
                            if check.witness.is_some() {
                                "; a distinguishing observation table is retained"
                            } else {
                                ""
                            }
                        ),
                    });
                }
            }
            InteractionKind::InvalidationAffectsEvidenceBasis => {
                step += 1;
                path.push(ExplanationStep {
                    step,
                    kind: "invalidation".into(),
                    change: Some(interaction.producer_change.clone()),
                    reference: interaction.invalidation.clone(),
                    detail: format!(
                        "invalidation affects evidence basis {} for claims {:?}",
                        interaction.evidence_basis.as_deref().unwrap_or("none"),
                        interaction.affected_claims
                    ),
                });
            }
            InteractionKind::InvalidationUnderminesInvariant => {
                step += 1;
                path.push(ExplanationStep {
                    step,
                    kind: "invalidation".into(),
                    change: Some(interaction.producer_change.clone()),
                    reference: interaction.invariant.clone(),
                    detail: "the invalidation undermines an invariant the other change preserves"
                        .into(),
                });
            }
            InteractionKind::OverlappingInvariantCommitment => {
                step += 1;
                path.push(ExplanationStep {
                    step,
                    kind: "invariant_overlap".into(),
                    change: Some(interaction.producer_change.clone()),
                    reference: interaction.invariant.clone(),
                    detail: format!(
                        "invariant commitments overlap for interfaces {:?}",
                        interaction.interfaces
                    ),
                });
            }
            InteractionKind::InterfaceConfigurationMismatch
            | InteractionKind::InterfaceOperationConflict => {
                step += 1;
                path.push(ExplanationStep {
                    step,
                    kind: "interface_conflict".into(),
                    change: Some(interaction.producer_change.clone()),
                    reference: interaction.interfaces.first().cloned(),
                    detail: interaction.assessment.basis.clone(),
                });
            }
        }
    }
    if !admitted_compositions.is_empty() {
        step += 1;
        path.push(ExplanationStep {
            step,
            kind: "composition".into(),
            change: None,
            reference: None,
            detail: format!(
                "admitted compositions: [{}]",
                admitted_compositions
                    .iter()
                    .map(|composition| format!(
                        "{}:{}:fixed={}",
                        composition.id,
                        composition.order.join(">"),
                        composition.fixed
                    ))
                    .collect::<Vec<String>>()
                    .join(", ")
            ),
        });
    }
    let admitted_evidence = evidence.admitted.clone();
    let rejected_evidence = evidence.rejected.len() + evidence.insufficient.len();
    step += 1;
    path.push(ExplanationStep {
        step,
        kind: "evidence".into(),
        change: None,
        reference: None,
        detail: format!(
            "joint evidence admitted {:?}; rejected or insufficient {} record(s); individual receipts considered {:?} cannot discharge the combined candidate",
            admitted_evidence, rejected_evidence, evidence.individual_receipts_considered
        ),
    });
    step += 1;
    path.push(ExplanationStep {
        step,
        kind: "outcome".into(),
        change: None,
        reference: Some(obligation_id.clone()),
        detail: format!("{}: {}", outcome.tag(), outcome_basis),
    });

    Ok(ObligationDraft {
        id: obligation_id,
        participants,
        candidate,
        interactions: interactions.to_vec(),
        affected_claims: affected_claims.into_iter().collect(),
        affected_interfaces: interfaces.into_iter().collect(),
        configurations,
        affected_invariants: affected_invariants.into_iter().collect(),
        integration_conditions,
        required_evidence,
        order_sensitive,
        commutativity_required,
        propositions: ObligationPropositions {
            coexistence,
            invariant_preservation: preservation,
            commutativity,
        },
        outcome,
        outcome_basis,
        evidence,
        path,
        fingerprint,
    })
}
