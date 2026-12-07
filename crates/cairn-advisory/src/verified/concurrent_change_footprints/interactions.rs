use std::collections::{BTreeMap, BTreeSet};

use super::super::typed_requirement_contracts::SemanticProfile;
use super::finite::{finite_guarantee_check, CheckOutcome};
use super::parse::identity;
use super::types::*;
use super::INTERACTION_IDENTITY_DOMAIN_V1;

struct InteractionIdInput<'a> {
    kind: InteractionKind,
    producer: &'a str,
    consumer: &'a str,
    guarantee: Option<&'a str>,
    assumption: Option<&'a str>,
    invalidation: Option<&'a str>,
    evidence_basis: Option<&'a str>,
    invariant: Option<&'a str>,
}

fn interaction_id(input: &InteractionIdInput<'_>) -> Result<String, FootprintError> {
    identity(
        INTERACTION_IDENTITY_DOMAIN_V1,
        &(
            input.kind.tag(),
            input.producer,
            input.consumer,
            input.guarantee,
            input.assumption,
            input.invalidation,
            input.evidence_basis,
            input.invariant,
        ),
    )
}

fn guarantee_assessment(
    policy: &FootprintPolicy,
    profile: &SemanticProfile,
    admitted: &AdmittedCase,
    resolved: &ResolvedAssumption,
    usage: &mut ExplorationUsage,
) -> (InteractionAssessment, Option<FiniteCheck>) {
    let guarantee = &resolved.guarantee;
    if guarantee.guarantee.change == GuaranteeChange::Removed {
        return (
            InteractionAssessment {
                outcome: ObligationOutcome::Conflict,
                basis: format!(
                    "consumed guarantee {} was removed by change {}",
                    guarantee.guarantee.id, resolved.producer
                ),
            },
            None,
        );
    }
    if resolved.assumption.dependency == AssumptionDependency::Strict
        && matches!(
            guarantee.guarantee.change,
            GuaranteeChange::Weakened | GuaranteeChange::Replaced
        )
    {
        return (
            InteractionAssessment {
                outcome: ObligationOutcome::Conflict,
                basis: format!(
                    "strict assumption {} names the previous guarantee identity and change {} declared it {}",
                    resolved.assumption.id,
                    resolved.producer,
                    guarantee.guarantee.change.tag()
                ),
            },
            None,
        );
    }
    if guarantee.guarantee.change == GuaranteeChange::Unknown
        || guarantee
            .guarantee
            .unknown
            .as_deref()
            .is_some_and(|unknown| !unknown.trim().is_empty())
    {
        return (
            InteractionAssessment {
                outcome: ObligationOutcome::Unknown,
                basis: format!(
                    "change {} declares unknown guarantee behaviour for {}",
                    resolved.producer, guarantee.guarantee.id
                ),
            },
            None,
        );
    }
    match finite_guarantee_check(policy, profile, admitted, resolved, usage) {
        CheckOutcome::Check(check) => {
            let check = *check;
            let assessment = match (
                check.previous_implies_assumption,
                check.current_implies_assumption,
            ) {
                (Some(true), Some(false)) => InteractionAssessment {
                    outcome: ObligationOutcome::Conflict,
                    basis: format!(
                        "the previous guarantee established assumption {} over the declared finite universe and the current guarantee does not",
                        resolved.assumption.id
                    ),
                },
                (Some(true), Some(true)) => InteractionAssessment {
                    outcome: ObligationOutcome::NeedsJointEvidence,
                    basis: format!(
                        "the current guarantee still establishes assumption {} over the declared finite universe; joint evidence is still required for the exact combined candidate",
                        resolved.assumption.id
                    ),
                },
                (Some(false), _) => InteractionAssessment {
                    outcome: ObligationOutcome::Unknown,
                    basis: format!(
                        "assumption {} did not follow from the previous guarantee either, so the change cannot be credited or blamed for the gap",
                        resolved.assumption.id
                    ),
                },
                _ => InteractionAssessment {
                    outcome: ObligationOutcome::Unknown,
                    basis: format!(
                        "bounded finite exploration did not establish a definite relation for assumption {}",
                        resolved.assumption.id
                    ),
                },
            };
            (assessment, Some(check))
        }
        CheckOutcome::Unavailable(reason) => {
            let assessment = match guarantee.guarantee.change {
                GuaranteeChange::Strengthened => InteractionAssessment {
                    outcome: ObligationOutcome::NeedsJointEvidence,
                    basis: format!(
                        "strengthening of guarantee {} is declared but unverified; {reason}",
                        guarantee.guarantee.id
                    ),
                },
                GuaranteeChange::Weakened | GuaranteeChange::Replaced => InteractionAssessment {
                    outcome: ObligationOutcome::NeedsJointEvidence,
                    basis: format!(
                        "monotone assumption {} may survive a declared {} guarantee change; {reason}",
                        resolved.assumption.id,
                        guarantee.guarantee.change.tag()
                    ),
                },
                _ => InteractionAssessment {
                    outcome: ObligationOutcome::Unknown,
                    basis: format!(
                        "no finite relation and no admitted interpretation for guarantee {}; {reason}",
                        guarantee.guarantee.id
                    ),
                },
            };
            (assessment, None)
        }
        CheckOutcome::Unsupported(reason) => (
            InteractionAssessment {
                outcome: ObligationOutcome::Unknown,
                basis: format!(
                    "unsupported finite interpretation for guarantee {}: {reason}",
                    guarantee.guarantee.id
                ),
            },
            None,
        ),
        CheckOutcome::Bound(reason) => (
            InteractionAssessment {
                outcome: ObligationOutcome::Unknown,
                basis: format!(
                    "bounded finite exploration could not complete for guarantee {}: {reason}",
                    guarantee.guarantee.id
                ),
            },
            None,
        ),
    }
}

pub(super) fn affected_invariants_for_assumption(
    admitted: &AdmittedCase,
    consumer: &str,
    producer: &str,
    assumption_id: &str,
    interfaces: &[String],
) -> Vec<String> {
    let mut ids = BTreeSet::new();
    for change in [consumer, producer] {
        if let Some(footprint) = admitted.footprints.get(change) {
            for invariant in footprint.invariants.values() {
                let declared = &invariant.invariant;
                let named = declared
                    .under_assumptions
                    .iter()
                    .any(|assumption| assumption == assumption_id);
                let shared = declared.under_assumptions.is_empty()
                    && declared
                        .interfaces
                        .iter()
                        .any(|interface| interfaces.contains(interface));
                if named || shared {
                    ids.insert(declared.id.clone());
                }
            }
        }
    }
    ids.into_iter().collect()
}

// r[impl cairn.concurrent_footprints.derivation]
pub(super) fn derive_interactions(
    policy: &FootprintPolicy,
    profile: &SemanticProfile,
    admitted: &AdmittedCase,
    usage: &mut ExplorationUsage,
) -> BTreeMap<(String, String), Vec<DerivedInteraction>> {
    let mut pairs: BTreeMap<(String, String), Vec<DerivedInteraction>> = BTreeMap::new();
    let mut push = |interaction: DerivedInteraction| {
        let mut participants = [
            interaction.producer_change.clone(),
            interaction.consumer_change.clone(),
        ];
        participants.sort();
        let key = (participants[0].clone(), participants[1].clone());
        pairs.entry(key).or_default().push(interaction);
    };

    for resolved in &admitted.resolved_assumptions {
        if !resolved.consumed_previous {
            continue;
        }
        let mut interfaces: Vec<String> = resolved.guarantee.guarantee.interfaces.clone();
        interfaces.sort();
        interfaces.dedup();
        let (assessment, finite) = guarantee_assessment(policy, profile, admitted, resolved, usage);
        let mut affected_claims = resolved.guarantee.guarantee.affected_claims.clone();
        affected_claims.extend(resolved.assumption.evidence_basis.iter().cloned());
        affected_claims.sort();
        affected_claims.dedup();
        let mut configurations = resolved.guarantee.guarantee.configurations.clone();
        configurations.extend(resolved.assumption.configurations.iter().cloned());
        configurations.sort();
        configurations.dedup();
        let id = interaction_id(&InteractionIdInput {
            kind: InteractionKind::ChangedGuaranteeAffectsAssumption,
            producer: &resolved.producer,
            consumer: &resolved.consumer,
            guarantee: Some(resolved.guarantee.guarantee.id.as_str()),
            assumption: Some(resolved.assumption.id.as_str()),
            invalidation: None,
            evidence_basis: None,
            invariant: None,
        })
        .expect("static interaction identity is serializable");
        push(DerivedInteraction {
            id,
            kind: InteractionKind::ChangedGuaranteeAffectsAssumption,
            producer_change: resolved.producer.clone(),
            consumer_change: resolved.consumer.clone(),
            guarantee: Some(resolved.guarantee.guarantee.id.clone()),
            assumption: Some(resolved.assumption.id.clone()),
            invalidation: None,
            evidence_basis: None,
            invariant: None,
            interfaces,
            configurations,
            affected_claims,
            assessment,
            finite,
        });
    }

    let mut change_ids: Vec<String> = admitted.footprints.keys().cloned().collect();
    change_ids.sort();
    let mut invalidation_pairs = BTreeSet::new();
    for producer in &change_ids {
        let Some(producer_footprint) = admitted.footprints.get(producer) else {
            continue;
        };
        for invalidation in &producer_footprint.invalidated {
            for consumer in &change_ids {
                if consumer == producer {
                    continue;
                }
                let Some(consumer_footprint) = admitted.footprints.get(consumer) else {
                    continue;
                };
                for basis in &consumer_footprint.evidence_basis {
                    if !basis
                        .obligations
                        .iter()
                        .any(|obligation| obligation == &invalidation.obligation)
                    {
                        continue;
                    }
                    invalidation_pairs.insert((
                        producer.clone(),
                        consumer.clone(),
                        invalidation.id.clone(),
                        basis.id.clone(),
                    ));
                }
            }
        }
    }
    for (producer, consumer, invalidation_id, basis_id) in invalidation_pairs {
        let producer_footprint = &admitted.footprints[&producer];
        let consumer_footprint = &admitted.footprints[&consumer];
        let invalidation = producer_footprint
            .invalidated
            .iter()
            .find(|candidate| candidate.id == invalidation_id)
            .expect("invalidation was indexed from this footprint");
        let basis = consumer_footprint
            .evidence_basis
            .iter()
            .find(|candidate| candidate.id == basis_id)
            .expect("evidence basis was indexed from this footprint");
        let mut interfaces = invalidation.interfaces.clone();
        interfaces.sort();
        interfaces.dedup();
        let mut affected_claims = basis.claims.clone();
        affected_claims.sort();
        affected_claims.dedup();
        let mut configurations = invalidation.configurations.clone();
        configurations.extend(basis.configurations.iter().cloned());
        configurations.sort();
        configurations.dedup();
        let id = interaction_id(&InteractionIdInput {
            kind: InteractionKind::InvalidationAffectsEvidenceBasis,
            producer: &producer,
            consumer: &consumer,
            guarantee: None,
            assumption: None,
            invalidation: Some(invalidation.id.as_str()),
            evidence_basis: Some(basis.id.as_str()),
            invariant: None,
        })
        .expect("static interaction identity is serializable");
        push(DerivedInteraction {
            id,
            kind: InteractionKind::InvalidationAffectsEvidenceBasis,
            producer_change: producer.clone(),
            consumer_change: consumer.clone(),
            guarantee: None,
            assumption: None,
            invalidation: Some(invalidation.id.clone()),
            evidence_basis: Some(basis.id.clone()),
            invariant: None,
            interfaces,
            configurations,
            affected_claims,
            assessment: InteractionAssessment {
                outcome: ObligationOutcome::NeedsJointEvidence,
                basis: format!(
                    "change {} invalidates obligation {}, which is part of evidence basis {} for change {}; the affected claims need joint evidence for the exact combined candidate",
                    producer, invalidation.obligation, basis.id, consumer
                ),
            },
            finite: None,
        });
    }

    for (index, producer) in change_ids.iter().enumerate() {
        for consumer in change_ids.iter().skip(index + 1) {
            let producer_footprint = &admitted.footprints[producer];
            let consumer_footprint = &admitted.footprints[consumer];
            for producer_invariant in producer_footprint.invariants.values() {
                for consumer_invariant in consumer_footprint.invariants.values() {
                    let same_id =
                        producer_invariant.invariant.id == consumer_invariant.invariant.id;
                    let same_commitment = producer_invariant.commitment_identity
                        == consumer_invariant.commitment_identity;
                    if !same_id && !same_commitment {
                        continue;
                    }
                    let mut interfaces = producer_invariant.invariant.interfaces.clone();
                    interfaces.extend(consumer_invariant.invariant.interfaces.iter().cloned());
                    interfaces.sort();
                    interfaces.dedup();
                    let mut configurations = producer_invariant.invariant.configurations.clone();
                    configurations
                        .extend(consumer_invariant.invariant.configurations.iter().cloned());
                    configurations.sort();
                    configurations.dedup();
                    let id = interaction_id(&InteractionIdInput {
                        kind: InteractionKind::OverlappingInvariantCommitment,
                        producer,
                        consumer,
                        guarantee: None,
                        assumption: None,
                        invalidation: None,
                        evidence_basis: None,
                        invariant: Some(producer_invariant.invariant.id.as_str()),
                    })
                    .expect("static interaction identity is serializable");
                    push(DerivedInteraction {
                        id,
                        kind: InteractionKind::OverlappingInvariantCommitment,
                        producer_change: producer.clone(),
                        consumer_change: consumer.clone(),
                        guarantee: None,
                        assumption: None,
                        invalidation: None,
                        evidence_basis: None,
                        invariant: Some(producer_invariant.invariant.id.clone()),
                        interfaces,
                        configurations,
                        affected_claims: Vec::new(),
                        assessment: InteractionAssessment {
                            outcome: ObligationOutcome::NeedsJointEvidence,
                            basis: if producer_invariant.commitment_identity
                                == consumer_invariant.commitment_identity
                            {
                                format!(
                                    "both changes commit to invariant {} with the same declared identity; joint assessment is still required because an identical commitment is a declaration, not proof",
                                    producer_invariant.invariant.id
                                )
                            } else {
                                format!(
                                    "both changes commit to invariant {} with different declared commitments; joint assessment is required",
                                    producer_invariant.invariant.id
                                )
                            },
                        },
                        finite: None,
                    });
                }
            }
            for invalidation in &producer_footprint.invalidated {
                for invariant in consumer_footprint.invariants.values() {
                    if invariant.invariant.id != invalidation.obligation {
                        continue;
                    }
                    let mut interfaces = invalidation.interfaces.clone();
                    interfaces.extend(invariant.invariant.interfaces.iter().cloned());
                    interfaces.sort();
                    interfaces.dedup();
                    let id = interaction_id(&InteractionIdInput {
                        kind: InteractionKind::InvalidationUnderminesInvariant,
                        producer,
                        consumer,
                        guarantee: None,
                        assumption: None,
                        invalidation: Some(invalidation.id.as_str()),
                        evidence_basis: None,
                        invariant: Some(invariant.invariant.id.as_str()),
                    })
                    .expect("static interaction identity is serializable");
                    push(DerivedInteraction {
                        id,
                        kind: InteractionKind::InvalidationUnderminesInvariant,
                        producer_change: producer.clone(),
                        consumer_change: consumer.clone(),
                        guarantee: None,
                        assumption: None,
                        invalidation: Some(invalidation.id.clone()),
                        evidence_basis: None,
                        invariant: Some(invariant.invariant.id.clone()),
                        interfaces,
                        configurations: invalidation.configurations.clone(),
                        affected_claims: Vec::new(),
                        assessment: InteractionAssessment {
                            outcome: ObligationOutcome::Conflict,
                            basis: format!(
                                "change {} invalidates obligation {}, which change {} declares as a preserved invariant",
                                producer, invalidation.obligation, consumer
                            ),
                        },
                        finite: None,
                    });
                }
            }
            for invalidation in &consumer_footprint.invalidated {
                for invariant in producer_footprint.invariants.values() {
                    if invariant.invariant.id != invalidation.obligation {
                        continue;
                    }
                    let mut interfaces = invalidation.interfaces.clone();
                    interfaces.extend(invariant.invariant.interfaces.iter().cloned());
                    interfaces.sort();
                    interfaces.dedup();
                    let id = interaction_id(&InteractionIdInput {
                        kind: InteractionKind::InvalidationUnderminesInvariant,
                        producer: consumer,
                        consumer: producer,
                        guarantee: None,
                        assumption: None,
                        invalidation: Some(invalidation.id.as_str()),
                        evidence_basis: None,
                        invariant: Some(invariant.invariant.id.as_str()),
                    })
                    .expect("static interaction identity is serializable");
                    push(DerivedInteraction {
                        id,
                        kind: InteractionKind::InvalidationUnderminesInvariant,
                        producer_change: consumer.clone(),
                        consumer_change: producer.clone(),
                        guarantee: None,
                        assumption: None,
                        invalidation: Some(invalidation.id.clone()),
                        evidence_basis: None,
                        invariant: Some(invariant.invariant.id.clone()),
                        interfaces,
                        configurations: invalidation.configurations.clone(),
                        affected_claims: Vec::new(),
                        assessment: InteractionAssessment {
                            outcome: ObligationOutcome::Conflict,
                            basis: format!(
                                "change {} invalidates obligation {}, which change {} declares as a preserved invariant",
                                consumer, invalidation.obligation, producer
                            ),
                        },
                        finite: None,
                    });
                }
            }
            let producer_interfaces = &producer_footprint.interfaces;
            let consumer_interfaces = &consumer_footprint.interfaces;
            for (interface_id, producer_interface) in producer_interfaces {
                let Some(consumer_interface) = consumer_interfaces.get(interface_id) else {
                    continue;
                };
                if producer_interface.configuration_blake3
                    != consumer_interface.configuration_blake3
                {
                    let id = interaction_id(&InteractionIdInput {
                        kind: InteractionKind::InterfaceConfigurationMismatch,
                        producer,
                        consumer,
                        guarantee: None,
                        assumption: None,
                        invalidation: None,
                        evidence_basis: None,
                        invariant: Some(interface_id.as_str()),
                    })
                    .expect("static interaction identity is serializable");
                    push(DerivedInteraction {
                        id,
                        kind: InteractionKind::InterfaceConfigurationMismatch,
                        producer_change: producer.clone(),
                        consumer_change: consumer.clone(),
                        guarantee: None,
                        assumption: None,
                        invalidation: None,
                        evidence_basis: None,
                        invariant: None,
                        interfaces: vec![interface_id.clone()],
                        configurations: vec![
                            producer_interface.configuration_blake3.clone(),
                            consumer_interface.configuration_blake3.clone(),
                        ],
                        affected_claims: Vec::new(),
                        assessment: InteractionAssessment {
                            outcome: ObligationOutcome::Conflict,
                            basis: format!(
                                "both changes declare interface {interface_id} with different configuration identities"
                            ),
                        },
                        finite: None,
                    });
                }
                let operation_conflict = matches!(
                    (
                        producer_interface.change_kind,
                        consumer_interface.change_kind
                    ),
                    (InterfaceChange::Remove, InterfaceChange::Add)
                        | (InterfaceChange::Remove, InterfaceChange::Modify)
                        | (InterfaceChange::Add, InterfaceChange::Remove)
                        | (InterfaceChange::Modify, InterfaceChange::Remove)
                );
                if operation_conflict {
                    let id = interaction_id(&InteractionIdInput {
                        kind: InteractionKind::InterfaceOperationConflict,
                        producer,
                        consumer,
                        guarantee: None,
                        assumption: None,
                        invalidation: None,
                        evidence_basis: None,
                        invariant: Some(interface_id.as_str()),
                    })
                    .expect("static interaction identity is serializable");
                    push(DerivedInteraction {
                        id,
                        kind: InteractionKind::InterfaceOperationConflict,
                        producer_change: producer.clone(),
                        consumer_change: consumer.clone(),
                        guarantee: None,
                        assumption: None,
                        invalidation: None,
                        evidence_basis: None,
                        invariant: None,
                        interfaces: vec![interface_id.clone()],
                        configurations: Vec::new(),
                        affected_claims: Vec::new(),
                        assessment: InteractionAssessment {
                            outcome: ObligationOutcome::Conflict,
                            basis: format!(
                                "one change removes interface {interface_id} while the other keeps or adds it"
                            ),
                        },
                        finite: None,
                    });
                }
            }
        }
    }

    pairs
}
