use std::collections::{BTreeMap, BTreeSet};

use super::interactions::derive_interactions;
use super::obligations::{build_obligation, outcome_counts};
use super::parse::{admit_case, identity};
use super::types::*;
use super::{CONCURRENT_FOOTPRINTS_BOUNDARY, FOOTPRINTS_PRODUCER, REPORT_SCHEMA_V1};

struct MapDiff {
    missing: Vec<String>,
    changed: Vec<String>,
    added: Vec<String>,
}

impl MapDiff {
    fn is_empty(&self) -> bool {
        self.missing.is_empty() && self.changed.is_empty() && self.added.is_empty()
    }
}

fn map_diff(prior: &BTreeMap<String, String>, current: &BTreeMap<String, String>) -> MapDiff {
    let mut missing = Vec::new();
    let mut changed = Vec::new();
    let mut added = Vec::new();
    for (key, value) in prior {
        match current.get(key) {
            None => missing.push(key.clone()),
            Some(other) if other != value => changed.push(key.clone()),
            Some(_) => {}
        }
    }
    for key in current.keys() {
        if !prior.contains_key(key) {
            added.push(key.clone());
        }
    }
    missing.sort();
    changed.sort();
    added.sort();
    MapDiff {
        missing,
        changed,
        added,
    }
}

fn record_map_diff(
    field: &str,
    reason: &str,
    prior: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
    reasons: &mut Vec<String>,
    details: &mut Vec<String>,
) {
    let diff = map_diff(prior, current);
    if !diff.is_empty() {
        reasons.push(reason.into());
        details.push(format!(
            "{field} missing {:?}, changed {:?}, added {:?}",
            diff.missing, diff.changed, diff.added
        ));
    }
}

// r[impl cairn.concurrent_footprints.invalidation]
fn prior_applicability(
    admitted: &AdmittedCase,
    obligations: &[CompatibilityObligation],
) -> Vec<PriorApplicability> {
    let mut prior: Vec<ObligationFingerprint> = admitted.prior_obligations.clone();
    prior.sort_by(|left, right| left.obligation_id.cmp(&right.obligation_id));
    let mut out = Vec::new();
    for prior_obligation in prior {
        let Some(current) = obligations
            .iter()
            .find(|obligation| obligation.id == prior_obligation.obligation_id)
        else {
            out.push(PriorApplicability {
                obligation_id: prior_obligation.obligation_id,
                applicable: false,
                reasons: vec!["obligation_absent".into()],
                detail: "no current obligation carries this identity".into(),
            });
            continue;
        };
        let mut reasons = Vec::new();
        let mut details = Vec::new();
        record_map_diff(
            "participants",
            "participants_changed",
            &prior_obligation.participants,
            &current.fingerprint.participants,
            &mut reasons,
            &mut details,
        );
        record_map_diff(
            "dependencies",
            "dependencies_changed",
            &prior_obligation.dependencies,
            &current.fingerprint.dependencies,
            &mut reasons,
            &mut details,
        );
        record_map_diff(
            "configurations",
            "configuration_changed",
            &prior_obligation.configurations,
            &current.fingerprint.configurations,
            &mut reasons,
            &mut details,
        );
        if prior_obligation.composition != current.fingerprint.composition {
            reasons.push("composition_changed".into());
            details.push(format!(
                "composition {:?} became {:?}",
                prior_obligation.composition, current.fingerprint.composition
            ));
        }
        out.push(PriorApplicability {
            obligation_id: prior_obligation.obligation_id,
            applicable: reasons.is_empty(),
            reasons,
            detail: if details.is_empty() {
                "participants, dependencies, configurations and composition are unchanged".into()
            } else {
                details.join("; ")
            },
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

/// Analyze declared footprints and derive compatibility obligations.
///
/// The result is advisory. It never refreshes receipts, transfers evidence,
/// resolves a native obligation or changes a lifecycle decision.
// r[impl cairn.concurrent_footprints.footprint]
// r[impl cairn.concurrent_footprints.derivation]
// r[impl cairn.concurrent_footprints.obligation]
// r[impl cairn.concurrent_footprints.outcomes]
// r[impl cairn.concurrent_footprints.explanation]
// r[impl cairn.concurrent_footprints.invalidation]
pub fn analyze_concurrent_changes(
    policy: &FootprintPolicy,
    case: &ConcurrentChangeCase,
) -> Result<CompatibilityReport, FootprintError> {
    policy.admit()?;
    let admitted = admit_case(policy, case)?;
    let mut gaps = admitted.gaps.clone();
    let mut usage = ExplorationUsage {
        worlds: 0,
        evaluations: 0,
        complete: true,
        bound_exhausted: Vec::new(),
    };
    let pair_interactions = derive_interactions(policy, &case.profile, &admitted, &mut usage);

    let mut obligation_ids = BTreeSet::new();
    let mut obligations = Vec::new();
    for (pair, interactions) in &pair_interactions {
        let draft = build_obligation(
            &admitted,
            (pair.0.as_str(), pair.1.as_str()),
            interactions,
            &mut gaps,
        )?;
        if !obligation_ids.insert(draft.id.clone()) {
            return Err(FootprintError::InvalidInput(format!(
                "derived two obligations with the same identity {}",
                draft.id
            )));
        }
        obligations.push(CompatibilityObligation {
            id: draft.id.clone(),
            participants: draft.participants.clone(),
            candidate: draft.candidate.clone(),
            interaction_ids: draft
                .interactions
                .iter()
                .map(|interaction| interaction.id.clone())
                .collect(),
            context: admitted.context.clone(),
            affected_claims: draft.affected_claims.clone(),
            affected_interfaces: draft.affected_interfaces.clone(),
            configurations: draft.configurations.clone(),
            affected_invariants: draft.affected_invariants.clone(),
            integration_conditions: draft.integration_conditions.clone(),
            required_evidence: draft.required_evidence.clone(),
            propositions: draft.propositions.clone(),
            outcome: draft.outcome,
            outcome_basis: draft.outcome_basis.clone(),
            order_sensitive: draft.order_sensitive,
            commutativity_required: draft.commutativity_required,
            evidence: draft.evidence.clone(),
            path: draft.path.clone(),
            fingerprint: draft.fingerprint.clone(),
        });
    }
    obligations.sort_by(|left, right| left.id.cmp(&right.id));

    let interactions: Vec<DerivedInteraction> = pair_interactions
        .values()
        .flat_map(|interactions| interactions.iter().cloned())
        .collect();
    let mut interactions = interactions;
    interactions.sort_by(|left, right| left.id.cmp(&right.id));

    let mut unmatched_joint_evidence = Vec::new();
    let mutual_obligation_ids: BTreeSet<String> = obligations
        .iter()
        .map(|obligation| obligation.id.clone())
        .collect();
    for evidence in &admitted.joint_evidence {
        if !mutual_obligation_ids.contains(&evidence.obligation) {
            unmatched_joint_evidence.push(EvidenceRejection {
                id: evidence.id.clone(),
                reasons: vec!["unknown_obligation".into()],
            });
        }
    }
    unmatched_joint_evidence.sort_by(|left, right| left.id.cmp(&right.id));

    let mut compositions: Vec<CompositionSummary> = admitted
        .compositions
        .iter()
        .map(|composition| CompositionSummary {
            id: composition.id.clone(),
            participants: composition.participants.clone(),
            order: composition.order.clone(),
            fixed: composition.fixed,
            admitted: composition.admitted,
        })
        .collect();
    compositions.sort_by(|left, right| left.id.cmp(&right.id));

    let mut individual_receipts: Vec<IndividualReceiptStatus> = admitted
        .individual_receipts
        .iter()
        .map(|receipt| {
            let change_known = admitted.footprints.contains_key(&receipt.change);
            let requirement_known =
                admitted
                    .footprints
                    .get(&receipt.change)
                    .is_some_and(|footprint| {
                        footprint.requirements.contains_key(&receipt.requirement_id)
                    });
            IndividualReceiptStatus {
                id: receipt.id.clone(),
                change: receipt.change.clone(),
                claim: receipt.claim.clone(),
                change_known,
                requirement_known,
                discharges_combined_obligation: false,
            }
        })
        .collect();
    individual_receipts.sort_by(|left, right| left.id.cmp(&right.id));

    let mut footprints: Vec<FootprintSummary> = admitted
        .footprints
        .values()
        .map(|footprint| {
            let mut requirements: Vec<BoundRequirementSummary> = footprint
                .requirements
                .iter()
                .map(|(requirement_id, bound)| bound.summary(requirement_id))
                .collect();
            requirements.sort_by(|left, right| left.requirement_id.cmp(&right.requirement_id));
            FootprintSummary {
                change: footprint.change.change_id.clone(),
                source_revision: footprint.change.source_revision.clone(),
                intent_revision: footprint.change.intent_revision.clone(),
                requirements,
                assumptions: footprint.assumptions.len(),
                guarantees: footprint.guarantees.len(),
                invariants: footprint.invariants.len(),
                invalidated: footprint.invalidated.len(),
                interfaces: footprint.interfaces.len(),
                unknown: footprint.unknown.len(),
                complete: footprint.unknown.is_empty()
                    && !gaps
                        .iter()
                        .any(|gap| gap.change == footprint.change.change_id),
            }
        })
        .collect();
    footprints.sort_by(|left, right| left.change.cmp(&right.change));

    let mut scoped_unknown = Vec::new();
    for footprint in admitted.footprints.values() {
        for unknown in &footprint.unknown {
            scoped_unknown.push(ScopedUnknown {
                change: footprint.change.change_id.clone(),
                scope: unknown.scope.clone(),
                kind: unknown.kind,
                detail: unknown.detail.clone(),
            });
        }
    }
    scoped_unknown.sort_by(|left, right| {
        (left.change.clone(), left.scope.clone()).cmp(&(right.change.clone(), right.scope.clone()))
    });
    gaps.sort_by(|left, right| {
        (
            left.change.clone(),
            left.kind.clone(),
            left.reference.clone(),
        )
            .cmp(&(
                right.change.clone(),
                right.kind.clone(),
                right.reference.clone(),
            ))
    });
    usage.complete = usage.bound_exhausted.is_empty();
    let prior_applicability = prior_applicability(&admitted, &obligations);
    let outcomes = outcome_counts(&obligations);
    let declaration_complete = gaps.is_empty() && scoped_unknown.is_empty();
    let mut report = CompatibilityReport {
        schema: REPORT_SCHEMA_V1.into(),
        advisory: true,
        producer: FOOTPRINTS_PRODUCER.into(),
        policy_blake3: admitted.policy_blake3.clone(),
        input_blake3: admitted.input_blake3.clone(),
        report_blake3: String::new(),
        context: admitted.context.clone(),
        footprints,
        declaration_complete,
        gaps,
        interactions,
        obligations,
        outcomes,
        individual_receipts,
        individual_receipts_do_not_discharge: true,
        unmatched_joint_evidence,
        compositions,
        prior_applicability,
        exploration: usage,
        scoped_unknown,
        independent_reports: vec![
            "textual_collaboration_conflict_resolution".into(),
            "verification_impact".into(),
        ],
        boundary: CONCURRENT_FOOTPRINTS_BOUNDARY.into(),
    };
    report.report_blake3.clear();
    let report_blake3 = identity(REPORT_SCHEMA_V1, &report)?;
    report.report_blake3 = report_blake3;
    Ok(report)
}
