use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::parse::{digest, identity};
use super::types::*;
use super::{
    ACCEPTANCE_FRAGMENT_SCHEMA_V1, EVIDENCE_TRANSFER_SCHEMA_V1, POLICY_REVISION_REPORT_SCHEMA_V1,
    POLICY_REVISION_REQUEST_SCHEMA_V1, REVISION_CLASSIFICATION_BOUNDARY,
    REVISION_CLASSIFIER_PRODUCER, SUPPORTED_POLICY_FRAGMENT_V1, TRANSFER_DISABLED_REASON,
};

fn validate_fragment(fragment: &AcceptanceFragment) -> Result<(), RevisionClassificationError> {
    if fragment.schema != ACCEPTANCE_FRAGMENT_SCHEMA_V1 {
        return Err(RevisionClassificationError::InvalidPolicy(format!(
            "unsupported acceptance fragment schema {}",
            fragment.schema
        )));
    }
    for (label, names) in [
        ("check", &fragment.universe.checks),
        ("evidence role", &fragment.universe.evidence_roles),
        ("assumption", &fragment.universe.assumptions),
    ] {
        for name in names {
            if name.trim().is_empty() {
                return Err(RevisionClassificationError::InvalidPolicy(format!(
                    "{label} names must be non-empty"
                )));
            }
        }
    }
    for check in &fragment.required_checks {
        if !fragment.universe.checks.contains(check) {
            return Err(RevisionClassificationError::InvalidPolicy(format!(
                "required check {check} is outside the declared accepted-evidence universe"
            )));
        }
    }
    for role in &fragment.evidence_roles {
        if !fragment.universe.evidence_roles.contains(role) {
            return Err(RevisionClassificationError::InvalidPolicy(format!(
                "evidence role {role} is outside the declared accepted-evidence universe"
            )));
        }
    }
    for assumptions in &fragment.assumption_sets {
        for assumption in assumptions {
            if !fragment.universe.assumptions.contains(assumption) {
                return Err(RevisionClassificationError::InvalidPolicy(format!(
                    "assumption {assumption} is outside the declared accepted-evidence universe"
                )));
            }
        }
    }
    Ok(())
}

fn normalized_fragment(
    fragment: &AcceptanceFragment,
) -> Result<AcceptanceFragment, RevisionClassificationError> {
    validate_fragment(fragment)?;
    let mut normalized = fragment.clone();
    normalized.assumption_sets.sort();
    if normalized
        .assumption_sets
        .windows(2)
        .any(|window| window[0] == window[1])
    {
        return Err(RevisionClassificationError::InvalidPolicy(
            "acceptance fragment repeats an allowed assumption set".into(),
        ));
    }
    Ok(normalized)
}

fn fragment_feasible(fragment: &AcceptanceFragment) -> bool {
    !fragment.evidence_roles.is_empty() && !fragment.assumption_sets.is_empty()
}

fn accepted_count(fragment: &AcceptanceFragment, maximum: u64) -> Option<u64> {
    if !fragment_feasible(fragment) {
        return Some(0);
    }
    let free_checks = fragment
        .universe
        .checks
        .len()
        .checked_sub(fragment.required_checks.len())?;
    let check_choices = 1u64.checked_shl(u32::try_from(free_checks).ok()?)?;
    let roles = u64::try_from(fragment.evidence_roles.len()).ok()?;
    let sets = u64::try_from(fragment.assumption_sets.len()).ok()?;
    let count = check_choices.checked_mul(roles)?.checked_mul(sets)?;
    (count <= maximum).then_some(count)
}

fn universe_candidate_count(universe: &EvidenceUniverse, maximum: u64) -> Option<u64> {
    let checks = 1u64.checked_shl(u32::try_from(universe.checks.len()).ok()?)?;
    let assumptions = 1u64.checked_shl(u32::try_from(universe.assumptions.len()).ok()?)?;
    let roles = u64::try_from(universe.evidence_roles.len()).ok()?;
    let count = checks.checked_mul(roles)?.checked_mul(assumptions)?;
    (count <= maximum).then_some(count)
}

fn first_candidate(fragment: &AcceptanceFragment) -> Option<EvidenceCandidate> {
    if !fragment_feasible(fragment) {
        return None;
    }
    Some(EvidenceCandidate {
        checks: fragment.required_checks.iter().cloned().collect(),
        evidence_role: fragment.evidence_roles.iter().next()?.clone(),
        assumptions: fragment.assumption_sets.first()?.iter().cloned().collect(),
    })
}

/// Replays one policy-set witness against the declared fragment.
// r[impl cairn.revision_classification.policy_fragment]
pub fn candidate_accepted(fragment: &AcceptanceFragment, candidate: &EvidenceCandidate) -> bool {
    let unique_checks: BTreeSet<&String> = candidate.checks.iter().collect();
    let unique_assumptions: BTreeSet<&String> = candidate.assumptions.iter().collect();
    if unique_checks.len() != candidate.checks.len()
        || unique_assumptions.len() != candidate.assumptions.len()
    {
        return false;
    }
    if candidate
        .checks
        .iter()
        .any(|check| !fragment.universe.checks.contains(check))
        || candidate
            .assumptions
            .iter()
            .any(|assumption| !fragment.universe.assumptions.contains(assumption))
    {
        return false;
    }
    if !fragment
        .required_checks
        .iter()
        .all(|check| candidate.checks.contains(check))
    {
        return false;
    }
    if !fragment.evidence_roles.contains(&candidate.evidence_role) {
        return false;
    }
    fragment.assumption_sets.iter().any(|allowed| {
        allowed.len() == candidate.assumptions.len()
            && allowed
                .iter()
                .all(|assumption| candidate.assumptions.contains(assumption))
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyWitnessReplay {
    pub premise_accepted: bool,
    pub conclusion_accepted: bool,
    pub distinguishing: bool,
}

/// Replays one containment witness against both declared acceptance fragments.
// r[impl cairn.revision_classification.policy_fragment]
pub fn replay_policy_witness(
    premise: &AcceptanceFragment,
    conclusion: &AcceptanceFragment,
    witness: &EvidenceCandidate,
) -> Result<PolicyWitnessReplay, RevisionClassificationError> {
    for fragment in [premise, conclusion] {
        if fragment.fragment != SUPPORTED_POLICY_FRAGMENT_V1 {
            return Err(RevisionClassificationError::Unsupported(format!(
                "unsupported acceptance fragment {}",
                fragment.fragment
            )));
        }
    }
    validate_fragment(premise)?;
    validate_fragment(conclusion)?;
    let premise_accepted = candidate_accepted(premise, witness);
    let conclusion_accepted = candidate_accepted(conclusion, witness);
    Ok(PolicyWitnessReplay {
        premise_accepted,
        conclusion_accepted,
        distinguishing: premise_accepted && !conclusion_accepted,
    })
}

fn set_inclusion(
    premise: &AcceptanceFragment,
    conclusion: &AcceptanceFragment,
    direction: &str,
) -> SetInclusion {
    let premise_feasible = fragment_feasible(premise);
    let conclusion_feasible = fragment_feasible(conclusion);
    if !premise_feasible {
        return SetInclusion {
            direction: direction.into(),
            holds: true,
            vacuous: true,
            witness: None,
            reason: "the premise acceptance set is empty, so containment is vacuous".into(),
        };
    }
    if !conclusion_feasible {
        return SetInclusion {
            direction: direction.into(),
            holds: false,
            vacuous: false,
            witness: first_candidate(premise),
            reason: "the conclusion acceptance set is empty and the premise set is not".into(),
        };
    }
    if !premise.evidence_roles.is_subset(&conclusion.evidence_roles) {
        let role = premise
            .evidence_roles
            .difference(&conclusion.evidence_roles)
            .next()
            .cloned()
            .unwrap_or_default();
        return SetInclusion {
            direction: direction.into(),
            holds: false,
            vacuous: false,
            witness: Some(EvidenceCandidate {
                checks: premise.required_checks.iter().cloned().collect(),
                evidence_role: role.clone(),
                assumptions: premise
                    .assumption_sets
                    .first()
                    .map(|set| set.iter().cloned().collect())
                    .unwrap_or_default(),
            }),
            reason: format!(
                "evidence role {role} is accepted by the premise and rejected by the conclusion"
            ),
        };
    }
    if let Some(assumptions) = premise
        .assumption_sets
        .iter()
        .find(|assumptions| !conclusion.assumption_sets.contains(*assumptions))
    {
        return SetInclusion {
            direction: direction.into(),
            holds: false,
            vacuous: false,
            witness: Some(EvidenceCandidate {
                checks: premise.required_checks.iter().cloned().collect(),
                evidence_role: premise
                    .evidence_roles
                    .iter()
                    .next()
                    .cloned()
                    .unwrap_or_default(),
                assumptions: assumptions.iter().cloned().collect(),
            }),
            reason: "an allowed assumption set is accepted by the premise and rejected by the conclusion".into(),
        };
    }
    if let Some(check) = conclusion
        .required_checks
        .difference(&premise.required_checks)
        .next()
    {
        return SetInclusion {
            direction: direction.into(),
            holds: false,
            vacuous: false,
            witness: Some(EvidenceCandidate {
                checks: premise.required_checks.iter().cloned().collect(),
                evidence_role: premise
                    .evidence_roles
                    .iter()
                    .next()
                    .cloned()
                    .unwrap_or_default(),
                assumptions: premise
                    .assumption_sets
                    .first()
                    .map(|set| set.iter().cloned().collect())
                    .unwrap_or_default(),
            }),
            reason: format!("required check {check} narrows the conclusion but not the premise"),
        };
    }
    SetInclusion {
        direction: direction.into(),
        holds: true,
        vacuous: false,
        witness: None,
        reason: "every accepted evidence candidate in the premise is accepted by the conclusion"
            .into(),
    }
}

fn policy_fragment_report(
    fragment: &AcceptanceFragment,
    maximum: u64,
) -> Result<PolicyFragmentReport, RevisionClassificationError> {
    let feasible = fragment_feasible(fragment);
    let accepted_count = accepted_count(fragment, maximum);
    Ok(PolicyFragmentReport {
        fragment_blake3: identity("cairn.acceptance-fragment.v1", fragment)?,
        required_checks: fragment.required_checks.iter().cloned().collect(),
        evidence_roles: fragment.evidence_roles.iter().cloned().collect(),
        assumption_sets: fragment
            .assumption_sets
            .iter()
            .map(|set| set.iter().cloned().collect())
            .collect(),
        accepted_count,
        feasible,
        accepted_empty: !feasible,
        count_within_bound: accepted_count.is_some(),
    })
}

fn policy_universe_report(universe: &EvidenceUniverse, maximum: u64) -> EvidenceUniverseReport {
    EvidenceUniverseReport {
        checks: universe.checks.iter().cloned().collect(),
        evidence_roles: universe.evidence_roles.iter().cloned().collect(),
        assumptions: universe.assumptions.iter().cloned().collect(),
        candidate_count: universe_candidate_count(universe, maximum),
    }
}

fn policy_structural_delta(
    old: &AcceptanceFragment,
    new: &AcceptanceFragment,
) -> PolicyStructuralDelta {
    let required_checks_changed = old.required_checks != new.required_checks;
    let evidence_roles_changed = old.evidence_roles != new.evidence_roles;
    let assumption_sets_changed = old.assumption_sets != new.assumption_sets;
    let universe_changed = old.universe != new.universe;
    let mut details = Vec::new();
    if required_checks_changed {
        details.push("required check set changed".to_string());
    }
    if evidence_roles_changed {
        details.push("admissible evidence roles changed".to_string());
    }
    if assumption_sets_changed {
        details.push("allowed assumption sets changed".to_string());
    }
    if universe_changed {
        details.push("accepted-evidence universe changed".to_string());
    }
    PolicyStructuralDelta {
        determined: true,
        required_checks_changed,
        evidence_roles_changed,
        assumption_sets_changed,
        universe_changed,
        editorial_eligible: details.is_empty(),
        details,
    }
}

fn unsatisfied_policy_structural_delta(detail: &str) -> PolicyStructuralDelta {
    PolicyStructuralDelta {
        determined: false,
        required_checks_changed: false,
        evidence_roles_changed: false,
        assumption_sets_changed: false,
        universe_changed: false,
        editorial_eligible: false,
        details: vec![detail.to_string()],
    }
}

fn classify_policy(relation: SetRelation, structural: &PolicyStructuralDelta) -> RevisionClass {
    match relation {
        SetRelation::Equivalent if structural.editorial_eligible => RevisionClass::Editorial,
        SetRelation::Equivalent => RevisionClass::Clarifying,
        SetRelation::Tightened => RevisionClass::Strengthening,
        SetRelation::Widened => RevisionClass::Weakening,
        SetRelation::Incomparable => RevisionClass::Incompatible,
        SetRelation::Unknown => RevisionClass::Undetermined,
    }
}

fn policy_feasibility(
    inclusion: &[SetInclusion],
    old: &AcceptanceFragment,
    new: &AcceptanceFragment,
) -> PolicyFeasibility {
    let vacuous_inclusion = inclusion.iter().any(|result| result.vacuous);
    let note = if !fragment_feasible(old) || !fragment_feasible(new) {
        "an empty acceptance set is visible independently of the containment ordering; containment involving it is vacuous"
    } else {
        "feasibility and accepted-set cardinality are reported separately from the containment ordering"
    };
    PolicyFeasibility {
        old_feasible: fragment_feasible(old),
        new_feasible: fragment_feasible(new),
        old_accepted_empty: !fragment_feasible(old),
        new_accepted_empty: !fragment_feasible(new),
        vacuous_inclusion,
        note: note.into(),
    }
}

fn finish_policy_report(
    mut report: PolicyComparisonReport,
) -> Result<PolicyComparisonReport, RevisionClassificationError> {
    report.report_blake3.clear();
    report.report_blake3 = identity("cairn.policy-revision-report.v1", &report)?;
    Ok(report)
}

/// Compare two declared acceptance-policy fragments. Only the supported named
/// required-check, evidence-role and assumption-set fragment is interpreted.
// r[impl cairn.revision_classification.policy_fragment]
pub fn compare_policy_revisions(
    policy: &RevisionClassificationPolicy,
    request: &PolicyRevisionRequest,
) -> Result<PolicyComparisonReport, RevisionClassificationError> {
    policy.admit()?;
    if request.schema != POLICY_REVISION_REQUEST_SCHEMA_V1 {
        return Err(RevisionClassificationError::Unsupported(format!(
            "unsupported policy revision request schema {}",
            request.schema
        )));
    }
    if !digest(&request.binding.old_policy_blake3) || !digest(&request.binding.new_policy_blake3) {
        return Err(RevisionClassificationError::InvalidInput(
            "policy revision identities must be BLAKE3 digests".into(),
        ));
    }
    let old = normalized_fragment(&request.old)?;
    let new = normalized_fragment(&request.new)?;
    let input_blake3 = identity("cairn.policy-revision-input.v1", request)?;
    let policy_blake3 = identity("cairn.revision-classification-policy.v1", policy)?;
    let old_report = policy_fragment_report(&old, policy.policy_fragment.max_accepted)?;
    let new_report = policy_fragment_report(&new, policy.policy_fragment.max_accepted)?;
    let universe = policy_universe_report(&old.universe, policy.policy_fragment.max_accepted);

    if old.fragment != SUPPORTED_POLICY_FRAGMENT_V1 || new.fragment != SUPPORTED_POLICY_FRAGMENT_V1
    {
        let unsupported = UnsupportedDifference {
            code: "unsupported_fragment".into(),
            detail: "only the named required-check, evidence-role and assumption-set acceptance fragment is supported".into(),
        };
        return finish_policy_report(PolicyComparisonReport {
            schema: POLICY_REVISION_REPORT_SCHEMA_V1.into(),
            advisory: true,
            producer: REVISION_CLASSIFIER_PRODUCER.into(),
            classification_policy_blake3: policy_blake3.clone(),
            classification: RevisionClass::Incompatible,
            relation: SetRelation::Unknown,
            reason: unsupported.detail.clone(),
            supported_fragment: SUPPORTED_POLICY_FRAGMENT_V1.into(),
            binding: request.binding.clone(),
            universe,
            old: old_report,
            new: new_report,
            inclusion: Vec::new(),
            feasibility: policy_feasibility(&[], &old, &new),
            structural: unsatisfied_policy_structural_delta(&unsupported.detail),
            unsupported: Some(unsupported),
            inconclusive: None,
            input_blake3,
            report_blake3: String::new(),
            boundary: REVISION_CLASSIFICATION_BOUNDARY.into(),
        });
    }
    if old.universe != new.universe {
        let unsupported = UnsupportedDifference {
            code: "universe_mismatch".into(),
            detail: "the two fragments declare different accepted-evidence universes, so containment is not comparable".into(),
        };
        return finish_policy_report(PolicyComparisonReport {
            schema: POLICY_REVISION_REPORT_SCHEMA_V1.into(),
            advisory: true,
            producer: REVISION_CLASSIFIER_PRODUCER.into(),
            classification_policy_blake3: policy_blake3.clone(),
            classification: RevisionClass::Incompatible,
            relation: SetRelation::Unknown,
            reason: unsupported.detail.clone(),
            supported_fragment: SUPPORTED_POLICY_FRAGMENT_V1.into(),
            binding: request.binding.clone(),
            universe,
            old: old_report,
            new: new_report,
            inclusion: Vec::new(),
            feasibility: policy_feasibility(&[], &old, &new),
            structural: unsatisfied_policy_structural_delta(&unsupported.detail),
            unsupported: Some(unsupported),
            inconclusive: None,
            input_blake3,
            report_blake3: String::new(),
            boundary: REVISION_CLASSIFICATION_BOUNDARY.into(),
        });
    }
    if old.universe.checks.len() > policy.policy_fragment.max_checks
        || old.universe.evidence_roles.len() > policy.policy_fragment.max_roles
        || old.universe.assumptions.len() > policy.policy_fragment.max_assumptions
        || old.assumption_sets.len() > policy.policy_fragment.max_assumption_sets
        || new.assumption_sets.len() > policy.policy_fragment.max_assumption_sets
    {
        let inconclusive = InconclusiveEvidence {
            code: "fragment_bound".into(),
            detail: "the declared accepted-evidence universe or assumption-set list exceeds the admitted bound".into(),
        };
        return finish_policy_report(PolicyComparisonReport {
            schema: POLICY_REVISION_REPORT_SCHEMA_V1.into(),
            advisory: true,
            producer: REVISION_CLASSIFIER_PRODUCER.into(),
            classification_policy_blake3: policy_blake3.clone(),
            classification: RevisionClass::Undetermined,
            relation: SetRelation::Unknown,
            reason: inconclusive.detail.clone(),
            supported_fragment: SUPPORTED_POLICY_FRAGMENT_V1.into(),
            binding: request.binding.clone(),
            universe,
            old: old_report,
            new: new_report,
            inclusion: Vec::new(),
            feasibility: policy_feasibility(&[], &old, &new),
            structural: policy_structural_delta(&old, &new),
            unsupported: None,
            inconclusive: Some(inconclusive),
            input_blake3,
            report_blake3: String::new(),
            boundary: REVISION_CLASSIFICATION_BOUNDARY.into(),
        });
    }

    let inclusion = vec![
        set_inclusion(&new, &old, "new_accepted_subset_of_old"),
        set_inclusion(&old, &new, "old_accepted_subset_of_new"),
    ];
    let new_to_old = inclusion[0].holds;
    let old_to_new = inclusion[1].holds;
    let relation = match (new_to_old, old_to_new) {
        (true, true) => SetRelation::Equivalent,
        (true, false) => SetRelation::Tightened,
        (false, true) => SetRelation::Widened,
        (false, false) => SetRelation::Incomparable,
    };
    let structural = policy_structural_delta(&old, &new);
    let classification = classify_policy(relation, &structural);
    let feasibility = policy_feasibility(&inclusion, &old, &new);
    let reason = match relation {
        SetRelation::Equivalent if structural.editorial_eligible => {
            "the declared acceptance structure is unchanged"
        }
        SetRelation::Equivalent => {
            "both acceptance sets contain each other, but their declared structure differs"
        }
        SetRelation::Tightened => {
            "the new acceptance set is a strict subset of the old acceptance set; the gate is strengthened"
        }
        SetRelation::Widened => {
            "the old acceptance set is a strict subset of the new acceptance set; the gate is weakened"
        }
        SetRelation::Incomparable => {
            "neither acceptance set contains the other; a replayable candidate distinguishes each direction"
        }
        SetRelation::Unknown => "the declared fragment bound prevented a complete comparison",
    };
    finish_policy_report(PolicyComparisonReport {
        schema: POLICY_REVISION_REPORT_SCHEMA_V1.into(),
        advisory: true,
        producer: REVISION_CLASSIFIER_PRODUCER.into(),
        classification_policy_blake3: policy_blake3.clone(),
        classification,
        relation,
        reason: reason.into(),
        supported_fragment: SUPPORTED_POLICY_FRAGMENT_V1.into(),
        binding: request.binding.clone(),
        universe,
        old: old_report,
        new: new_report,
        inclusion,
        feasibility,
        structural,
        unsupported: None,
        inconclusive: None,
        input_blake3,
        report_blake3: String::new(),
        boundary: REVISION_CLASSIFICATION_BOUNDARY.into(),
    })
}

/// Future transfer admission entry point. It validates the declared record but
/// always refuses while automated transfer is unqualified.
// r[impl cairn.revision_classification.transfer_disabled]
pub fn plan_evidence_transfer(
    policy: &RevisionClassificationPolicy,
    comparison: &RequirementComparisonReport,
    request: &EvidenceTransferRequest,
) -> Result<EvidenceTransferRecord, RevisionClassificationError> {
    policy.admit()?;
    if request.schema != EVIDENCE_TRANSFER_SCHEMA_V1 {
        return Err(RevisionClassificationError::Unsupported(format!(
            "unsupported evidence transfer request schema {}",
            request.schema
        )));
    }
    if !digest(&request.evidence_blake3)
        || !digest(&request.old_claim_blake3)
        || !digest(&request.new_claim_blake3)
        || !digest(&request.comparison_report_blake3)
        || !digest(&request.subject_blake3)
        || request.environment.trim().is_empty()
    {
        return Err(RevisionClassificationError::InvalidInput(
            "transfer request requires exact evidence, claim, comparison, subject and environment identities".into(),
        ));
    }
    if request.comparison_report_blake3 != comparison.report_blake3 {
        return Err(RevisionClassificationError::InvalidInput(
            "transfer request names a different comparison report".into(),
        ));
    }
    if request.subject_blake3 != comparison.context.subject_blake3
        || request.environment != comparison.context.environment
    {
        return Err(RevisionClassificationError::InvalidInput(
            "transfer request subject or environment is not current for this comparison".into(),
        ));
    }
    Err(RevisionClassificationError::Unsupported(
        TRANSFER_DISABLED_REASON.into(),
    ))
}
