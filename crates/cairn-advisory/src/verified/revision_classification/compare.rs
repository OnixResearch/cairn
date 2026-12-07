use std::collections::BTreeMap;

use super::super::scoped_claim_derivations::claim_identity;
use super::super::typed_requirement_contracts::{
    admit_correspondence_review, normalize_contract, NormalizedContract, SemanticContract,
};
use super::eval::{search_worlds, SearchOutcome};
use super::parse::{
    build_models, digest, identity, translate_expr, typed_error, validate_binding,
    validate_context, validate_native_row, CommonModel, ModelBuild,
};
use super::types::*;
use super::{
    REQUIREMENT_REVISION_REPORT_SCHEMA_V1, REQUIREMENT_REVISION_REQUEST_SCHEMA_V1,
    REVISION_CLASSIFICATION_BOUNDARY, REVISION_CLASSIFIER_PRODUCER,
};

pub(super) fn revision_relation(
    complete: bool,
    new_to_old_violated: bool,
    old_to_new_violated: bool,
) -> RevisionRelation {
    if new_to_old_violated && old_to_new_violated {
        RevisionRelation::Incomparable
    } else if !complete {
        RevisionRelation::Unknown
    } else if !new_to_old_violated && !old_to_new_violated {
        RevisionRelation::Equivalent
    } else if !new_to_old_violated {
        RevisionRelation::Stronger
    } else {
        RevisionRelation::Weaker
    }
}

fn formula_relation(
    complete: bool,
    new_to_old_violated: bool,
    old_to_new_violated: bool,
) -> FormulaRelation {
    if new_to_old_violated && old_to_new_violated {
        FormulaRelation::Incomparable
    } else if !complete {
        FormulaRelation::Unknown
    } else if !new_to_old_violated && !old_to_new_violated {
        FormulaRelation::Equivalent
    } else if !new_to_old_violated {
        FormulaRelation::Strengthened
    } else {
        FormulaRelation::Weakened
    }
}

pub(super) fn classify_requirement(
    relation: RevisionRelation,
    structural: &StructuralDelta,
) -> RevisionClass {
    match relation {
        RevisionRelation::Equivalent if structural.editorial_eligible => RevisionClass::Editorial,
        RevisionRelation::Equivalent => RevisionClass::Clarifying,
        RevisionRelation::Stronger => RevisionClass::Strengthening,
        RevisionRelation::Weaker => RevisionClass::Weakening,
        RevisionRelation::Incomparable => RevisionClass::Incompatible,
        RevisionRelation::Unknown => RevisionClass::Undetermined,
    }
}

fn structural_delta(
    old_contract: &SemanticContract,
    new_contract: &SemanticContract,
    model: &CommonModel,
) -> Result<StructuralDelta, UnsupportedDifference> {
    let old_assumptions = old_contract
        .assumptions
        .iter()
        .map(|expression| translate_expr(expression, &model.old))
        .collect::<Result<Vec<_>, _>>()?;
    let new_assumptions = new_contract
        .assumptions
        .iter()
        .map(|expression| translate_expr(expression, &model.new))
        .collect::<Result<Vec<_>, _>>()?;
    let old_activation = translate_expr(&old_contract.activation, &model.old)?;
    let new_activation = translate_expr(&new_contract.activation, &model.new)?;
    let old_guarantee = translate_expr(&old_contract.guarantee, &model.old)?;
    let new_guarantee = translate_expr(&new_contract.guarantee, &model.new)?;

    let assumptions_changed = old_assumptions != new_assumptions;
    let activation_changed = old_activation != new_activation;
    let guarantee_changed = old_guarantee != new_guarantee;
    let domains_changed = model.old.mapped_domain_values != model.new.mapped_domain_values;
    let observables_changed = model.old.observable_meta != model.new.observable_meta;
    let profile_bounds_changed = false;
    let statement_changed = activation_changed || guarantee_changed;
    let mut details = Vec::new();
    if assumptions_changed {
        details.push("assumptions changed".to_string());
    }
    if activation_changed {
        details.push("activation changed".to_string());
    }
    if guarantee_changed {
        details.push("guarantee changed".to_string());
    }
    if domains_changed {
        details.push("finite domains changed".to_string());
    }
    if observables_changed {
        details.push("observable structure changed".to_string());
    }
    if profile_bounds_changed {
        details.push("semantics profile bounds changed".to_string());
    }
    Ok(StructuralDelta {
        determined: true,
        statement_changed,
        assumptions_changed,
        activation_changed,
        guarantee_changed,
        domains_changed,
        observables_changed,
        profile_bounds_changed,
        editorial_eligible: details.is_empty(),
        details,
    })
}

fn unsatisfied_structural_delta() -> StructuralDelta {
    StructuralDelta {
        determined: false,
        statement_changed: false,
        assumptions_changed: false,
        activation_changed: false,
        guarantee_changed: false,
        domains_changed: false,
        observables_changed: false,
        profile_bounds_changed: false,
        editorial_eligible: false,
        details: vec![
            "the declared correspondence is not supported; no structural comparison ran".into(),
        ],
    }
}

fn assumption_guarantee_delta(
    outcome: &SearchOutcome,
    relation: RevisionRelation,
    guarantee_structurally_equal: bool,
) -> AssumptionGuaranteeDelta {
    let assumptions = formula_relation(
        outcome.complete,
        outcome.assumptions_new_to_old_violated,
        outcome.assumptions_old_to_new_violated,
    );
    let activation = formula_relation(
        outcome.complete,
        outcome.activation_new_to_old_violated,
        outcome.activation_old_to_new_violated,
    );
    let guarantee = formula_relation(
        outcome.complete,
        outcome.guarantee_new_to_old_violated,
        outcome.guarantee_old_to_new_violated,
    );
    let note = if assumptions == FormulaRelation::Strengthened && guarantee_structurally_equal {
        "stronger environmental assumptions reduce the implementation obligation even though the guarantee is unchanged"
    } else if assumptions == FormulaRelation::Weakened && guarantee_structurally_equal {
        "weaker environmental assumptions enlarge the implementation obligation even though the guarantee is unchanged"
    } else {
        "assumptions, activation and guarantee changes are reported separately from the overall obligation relation"
    };
    AssumptionGuaranteeDelta {
        assumptions,
        activation,
        guarantee,
        obligation: relation,
        guarantee_structurally_equal,
        note: note.into(),
    }
}

fn implication_result(
    direction: &str,
    premise: &str,
    conclusion: &str,
    outcome: &SearchOutcome,
    witness: &Option<ImplicationWitness>,
) -> ImplicationResult {
    let (holds, complete, reason) = if witness.is_some() {
        (
            Some(false),
            true,
            format!(
                "{premise} does not imply {conclusion}; the retained witness replays this counterexample"
            ),
        )
    } else if outcome.complete {
        (
            Some(true),
            true,
            format!("{premise} implies {conclusion} at every assignment in the declared finite universe"),
        )
    } else {
        (
            None,
            false,
            format!(
                "the finite search stopped before proving or refuting {premise} implies {conclusion}"
            ),
        )
    };
    ImplicationResult {
        direction: direction.into(),
        premise: premise.into(),
        conclusion: conclusion.into(),
        holds,
        complete,
        witness: witness.as_ref().cloned(),
        reason,
    }
}

fn search_basis(
    model: &CommonModel,
    outcome: &SearchOutcome,
    relation: RevisionRelation,
    bounds: &ComparisonBounds,
) -> RevisionSearchBasis {
    let common_domains = model
        .domains
        .iter()
        .map(|(name, domain)| (name.clone(), domain.values.clone()))
        .collect();
    let common_observables = model
        .observables
        .iter()
        .map(|(name, observable)| {
            (
                name.clone(),
                CommonObservableReport {
                    arguments: observable.arguments.clone(),
                    result: observable.result.clone(),
                },
            )
        })
        .collect();
    let conclusive = relation != RevisionRelation::Unknown;
    let basis = if outcome.complete {
        "all finite observation worlds were checked under the declared correspondence".to_string()
    } else if conclusive {
        "both failed implication directions have replayable witnesses; the bound stopped further enumeration".to_string()
    } else {
        "the declared world or step bound was exhausted before a complete implication search"
            .to_string()
    };
    RevisionSearchBasis {
        common_domains,
        common_observables,
        world_count: model.world_count,
        worlds_checked: outcome.worlds_checked,
        steps: outcome.steps,
        max_worlds: bounds.max_worlds,
        max_steps: bounds.max_steps,
        complete: outcome.complete,
        conclusive,
        basis,
    }
}

fn correspondence_status(
    inputs: &CorrespondenceInputs,
    old: &NormalizedContract,
    new: &NormalizedContract,
) -> Result<CorrespondenceStatus, RevisionClassificationError> {
    let old_review = match &inputs.old {
        Some(review) => Some(
            admit_correspondence_review(old, review, &inputs.authorized_reviewers).map_err(
                |error| {
                    RevisionClassificationError::InvalidCorrespondence(format!(
                        "prior correspondence review rejected: {error:?}"
                    ))
                },
            )?,
        ),
        None => None,
    };
    let new_review = match &inputs.new {
        Some(review) => Some(
            admit_correspondence_review(new, review, &inputs.authorized_reviewers).map_err(
                |error| {
                    RevisionClassificationError::InvalidCorrespondence(format!(
                        "current correspondence review rejected: {error:?}"
                    ))
                },
            )?,
        ),
        None => None,
    };
    Ok(CorrespondenceStatus {
        old: if old_review.is_some() {
            "admitted_declaration".into()
        } else {
            "not_admitted".into()
        },
        new: if new_review.is_some() {
            "admitted_declaration".into()
        } else {
            "not_admitted".into()
        },
        old_review_blake3: old_review,
        new_review_blake3: new_review,
        authorized_reviewers: inputs.authorized_reviewers.clone(),
        authenticity: "review declarations are not signatures; retained artifact existence, reviewer authenticity and review quality remain external trust".into(),
    })
}

fn evidence_reuse_decisions(
    request: &RequirementRevisionRequest,
    old: &NormalizedContract,
    new: &NormalizedContract,
    classification: RevisionClass,
) -> Result<Vec<EvidenceReuseDecision>, RevisionClassificationError> {
    let mut decisions = Vec::with_capacity(request.retained_evidence.len());
    let new_obligation = format!(
        "{}@{}",
        new.contract.requirement.requirement_id, new.contract_blake3
    );
    for evidence in &request.retained_evidence {
        if !digest(&evidence.evidence_blake3) || !digest(&evidence.receipt_blake3) {
            return Err(RevisionClassificationError::InvalidInput(
                "retained evidence and receipt identities must be BLAKE3 digests".into(),
            ));
        }
        let claim_id = claim_identity(&evidence.claim).map_err(|error| {
            RevisionClassificationError::InvalidInput(format!(
                "retained claim identity rejected: {error:?}"
            ))
        })?;
        let old_binding = evidence.claim.requirement == old.contract.requirement
            && evidence.claim.interpretation_blake3 == old.interpretation_blake3
            && evidence.claim.contract_blake3 == old.contract_blake3;
        let applicability_current = evidence.claim.context.subject_blake3
            == request.context.subject_blake3
            && evidence.claim.context.policy_blake3 == request.context.policy_blake3
            && evidence.claim.context.target == request.context.target
            && evidence.claim.context.environment == request.context.environment;
        let (decision, reason) = if !old_binding {
            (
                ReuseDecision::NotReusable,
                "claim is bound to a different requirement or contract revision".to_string(),
            )
        } else if !applicability_current {
            (
                ReuseDecision::NotReusable,
                "claim subject, policy, target or environment is not current".to_string(),
            )
        } else {
            match classification {
                RevisionClass::Editorial | RevisionClass::Clarifying => (
                    ReuseDecision::Reusable,
                    "the revisions are semantically equivalent, so the retained payload may seed a fresh derivation after re-admission; the old receipt is not current and automated transfer is disabled".to_string(),
                ),
                RevisionClass::Strengthening => (
                    ReuseDecision::NotReusable,
                    "the new obligation strengthens the old one; stale evidence cannot cross a strengthening change".to_string(),
                ),
                RevisionClass::Weakening => (
                    ReuseDecision::NotReusable,
                    "the new obligation weakens the old one; old evidence is not silently promoted and the scope change must be reviewed".to_string(),
                ),
                RevisionClass::Incompatible => (
                    ReuseDecision::NotReusable,
                    "the revisions are incompatible; no retained evidence is reusable".to_string(),
                ),
                RevisionClass::Undetermined => (
                    ReuseDecision::NotReusable,
                    "the revision relation is undetermined; no retained evidence is reusable".to_string(),
                ),
            }
        };
        decisions.push(EvidenceReuseDecision {
            evidence_blake3: evidence.evidence_blake3.clone(),
            receipt_blake3: evidence.receipt_blake3.clone(),
            claim_id,
            claim_kind: evidence.claim.kind.tag().to_string(),
            proposition: evidence.claim.proposition.tag().to_string(),
            new_obligation: new_obligation.clone(),
            decision,
            old_receipt_current: false,
            applicability_current,
            requires_new_derivation: decision == ReuseDecision::Reusable,
            transfer_allowed: false,
            reason,
        });
    }
    Ok(decisions)
}

pub(super) fn transfer_status(policy: &RevisionClassificationPolicy) -> TransferPolicyStatus {
    TransferPolicyStatus {
        enabled: policy.transfer.enabled,
        admission_rules: policy.transfer.admission_rules.clone(),
        automated_transfer: "disabled_until_separately_qualified".into(),
    }
}

fn finish_requirement_report(
    mut report: RequirementComparisonReport,
) -> Result<RequirementComparisonReport, RevisionClassificationError> {
    report.report_blake3.clear();
    report.report_blake3 = identity("cairn.requirement-revision-report.v1", &report)?;
    Ok(report)
}

/// Compare two exact native requirement contract revisions under a finite
/// correspondence. The result is advisory and never refreshes evidence.
// r[impl cairn.revision_classification.requirement_relation]
// r[impl cairn.revision_classification.assumption_guarantee]
// r[impl cairn.revision_classification.evidence_reuse]
pub fn compare_requirement_revisions(
    policy: &RevisionClassificationPolicy,
    request: &RequirementRevisionRequest,
) -> Result<RequirementComparisonReport, RevisionClassificationError> {
    policy.admit()?;
    if request.schema != REQUIREMENT_REVISION_REQUEST_SCHEMA_V1 {
        return Err(RevisionClassificationError::Unsupported(format!(
            "unsupported requirement revision request schema {}",
            request.schema
        )));
    }
    if request.retained_evidence.len() > policy.comparison.max_evidence {
        return Err(RevisionClassificationError::BoundExhaustion(format!(
            "retained evidence {} exceeds the admitted bound {}",
            request.retained_evidence.len(),
            policy.comparison.max_evidence
        )));
    }
    validate_context(&request.context)?;
    validate_native_row(&request.old_native_requirement)?;
    validate_native_row(&request.new_native_requirement)?;
    let old = normalize_contract(
        &request.profile,
        &request.old_native_requirement,
        &request.old_contract,
    )
    .map_err(typed_error)?;
    let new = normalize_contract(
        &request.profile,
        &request.new_native_requirement,
        &request.new_contract,
    )
    .map_err(typed_error)?;
    validate_binding(&request.binding, &old, &new)?;
    let correspondence = correspondence_status(&request.correspondence, &old, &new)?;
    let input_blake3 = identity("cairn.requirement-revision-input.v1", request)?;
    let policy_blake3 = identity("cairn.revision-classification-policy.v1", policy)?;
    let old_bound = BoundContract {
        normalized: old.clone(),
        profile: request.profile.clone(),
        correspondence_blake3: correspondence.old_review_blake3.clone(),
    };
    let new_bound = BoundContract {
        normalized: new.clone(),
        profile: request.profile.clone(),
        correspondence_blake3: correspondence.new_review_blake3.clone(),
    };

    let build = build_models(
        &request.mapping,
        &old.contract,
        &new.contract,
        &policy.comparison,
    );
    match build {
        ModelBuild::Unsupported(unsupported) => {
            let classification = RevisionClass::Incompatible;
            let relation = RevisionRelation::Unknown;
            let evidence_reuse = evidence_reuse_decisions(request, &old, &new, classification)?;
            let implications = vec![
                ImplicationResult {
                    direction: "new_implies_old".into(),
                    premise: "new".into(),
                    conclusion: "old".into(),
                    holds: None,
                    complete: false,
                    witness: None,
                    reason: unsupported.detail.clone(),
                },
                ImplicationResult {
                    direction: "old_implies_new".into(),
                    premise: "old".into(),
                    conclusion: "new".into(),
                    holds: None,
                    complete: false,
                    witness: None,
                    reason: unsupported.detail.clone(),
                },
            ];
            finish_requirement_report(RequirementComparisonReport {
                schema: REQUIREMENT_REVISION_REPORT_SCHEMA_V1.into(),
                advisory: true,
                producer: REVISION_CLASSIFIER_PRODUCER.into(),
                classification_policy_blake3: policy_blake3.clone(),
                classification,
                relation,
                reason: unsupported.detail.clone(),
                old: old_bound,
                new: new_bound,
                binding: request.binding.clone(),
                context: request.context.clone(),
                mapping: request.mapping.clone(),
                structural: Some(unsatisfied_structural_delta()),
                assumption_guarantee: None,
                implications,
                search: None,
                evidence_reuse,
                correspondence,
                transfer: transfer_status(policy),
                unsupported: Some(unsupported),
                inconclusive: None,
                input_blake3,
                report_blake3: String::new(),
                boundary: REVISION_CLASSIFICATION_BOUNDARY.into(),
            })
        }
        ModelBuild::Inconclusive(inconclusive) => {
            let classification = RevisionClass::Undetermined;
            let relation = RevisionRelation::Unknown;
            let evidence_reuse = evidence_reuse_decisions(request, &old, &new, classification)?;
            let search = RevisionSearchBasis {
                common_domains: BTreeMap::new(),
                common_observables: BTreeMap::new(),
                world_count: 0,
                worlds_checked: 0,
                steps: 0,
                max_worlds: policy.comparison.max_worlds,
                max_steps: policy.comparison.max_steps,
                complete: false,
                conclusive: false,
                basis: inconclusive.detail.clone(),
            };
            finish_requirement_report(RequirementComparisonReport {
                schema: REQUIREMENT_REVISION_REPORT_SCHEMA_V1.into(),
                advisory: true,
                producer: REVISION_CLASSIFIER_PRODUCER.into(),
                classification_policy_blake3: policy_blake3.clone(),
                classification,
                relation,
                reason: inconclusive.detail.clone(),
                old: old_bound,
                new: new_bound,
                binding: request.binding.clone(),
                context: request.context.clone(),
                mapping: request.mapping.clone(),
                structural: None,
                assumption_guarantee: None,
                implications: vec![
                    ImplicationResult {
                        direction: "new_implies_old".into(),
                        premise: "new".into(),
                        conclusion: "old".into(),
                        holds: None,
                        complete: false,
                        witness: None,
                        reason: inconclusive.detail.clone(),
                    },
                    ImplicationResult {
                        direction: "old_implies_new".into(),
                        premise: "old".into(),
                        conclusion: "new".into(),
                        holds: None,
                        complete: false,
                        witness: None,
                        reason: inconclusive.detail.clone(),
                    },
                ],
                search: Some(search),
                evidence_reuse,
                correspondence,
                transfer: transfer_status(policy),
                unsupported: None,
                inconclusive: Some(inconclusive),
                input_blake3,
                report_blake3: String::new(),
                boundary: REVISION_CLASSIFICATION_BOUNDARY.into(),
            })
        }
        ModelBuild::Supported(model) => {
            let outcome = search_worlds(&model, &old.contract, &new.contract, &policy.comparison)?;
            let relation = revision_relation(
                outcome.complete,
                outcome.obligation_new_to_old_violated,
                outcome.obligation_old_to_new_violated,
            );
            let structural = match structural_delta(&old.contract, &new.contract, &model) {
                Ok(structural) => structural,
                Err(unsupported) => {
                    let classification = RevisionClass::Incompatible;
                    let evidence_reuse =
                        evidence_reuse_decisions(request, &old, &new, classification)?;
                    return finish_requirement_report(RequirementComparisonReport {
                        schema: REQUIREMENT_REVISION_REPORT_SCHEMA_V1.into(),
                        advisory: true,
                        producer: REVISION_CLASSIFIER_PRODUCER.into(),
                        classification_policy_blake3: policy_blake3.clone(),
                        classification,
                        relation: RevisionRelation::Unknown,
                        reason: unsupported.detail.clone(),
                        old: old_bound,
                        new: new_bound,
                        binding: request.binding.clone(),
                        context: request.context.clone(),
                        mapping: request.mapping.clone(),
                        structural: Some(unsatisfied_structural_delta()),
                        assumption_guarantee: None,
                        implications: Vec::new(),
                        search: None,
                        evidence_reuse,
                        correspondence,
                        transfer: transfer_status(policy),
                        unsupported: Some(unsupported),
                        inconclusive: None,
                        input_blake3,
                        report_blake3: String::new(),
                        boundary: REVISION_CLASSIFICATION_BOUNDARY.into(),
                    });
                }
            };
            let classification = classify_requirement(relation, &structural);
            let evidence_reuse = evidence_reuse_decisions(request, &old, &new, classification)?;
            let assumptions =
                assumption_guarantee_delta(&outcome, relation, !structural.guarantee_changed);
            let implications = vec![
                implication_result(
                    "new_implies_old",
                    "new",
                    "old",
                    &outcome,
                    &outcome.new_to_old_witness,
                ),
                implication_result(
                    "old_implies_new",
                    "old",
                    "new",
                    &outcome,
                    &outcome.old_to_new_witness,
                ),
            ];
            let search = search_basis(&model, &outcome, relation, &policy.comparison);
            let reason = match relation {
                RevisionRelation::Equivalent if structural.editorial_eligible => {
                    "the exact typed obligation is unchanged; only revision-bound prose or metadata differs"
                }
                RevisionRelation::Equivalent => {
                    "both obligations imply each other, but the finite structure differs"
                }
                RevisionRelation::Stronger => {
                    "the new obligation implies the old obligation and not conversely"
                }
                RevisionRelation::Weaker => {
                    "the old obligation implies the new obligation and not conversely"
                }
                RevisionRelation::Incomparable => {
                    "each direction has a replayable distinguishing witness"
                }
                RevisionRelation::Unknown => {
                    "the declared finite search did not establish either implication direction"
                }
            };
            finish_requirement_report(RequirementComparisonReport {
                schema: REQUIREMENT_REVISION_REPORT_SCHEMA_V1.into(),
                advisory: true,
                producer: REVISION_CLASSIFIER_PRODUCER.into(),
                classification_policy_blake3: policy_blake3.clone(),
                classification,
                relation,
                reason: reason.into(),
                old: old_bound,
                new: new_bound,
                binding: request.binding.clone(),
                context: request.context.clone(),
                mapping: request.mapping.clone(),
                structural: Some(structural),
                assumption_guarantee: Some(assumptions),
                implications,
                search: Some(search),
                evidence_reuse,
                correspondence,
                transfer: transfer_status(policy),
                unsupported: None,
                inconclusive: if relation == RevisionRelation::Unknown {
                    Some(InconclusiveEvidence {
                        code: "search_bound".into(),
                        detail: "the finite implication search stopped before a conclusion".into(),
                    })
                } else {
                    None
                },
                input_blake3,
                report_blake3: String::new(),
                boundary: REVISION_CLASSIFICATION_BOUNDARY.into(),
            })
        }
    }
}
