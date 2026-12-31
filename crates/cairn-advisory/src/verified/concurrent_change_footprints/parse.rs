use std::collections::{BTreeMap, BTreeSet};

use cairn_core::verified::evidence::canonical_json;
use serde::Serialize;

use super::super::typed_requirement_contracts::{
    normalize_contract, SemanticError, SemanticProfile,
};
use super::types::*;
use super::{
    CASE_SCHEMA_V1, FOOTPRINT_SCHEMA_V1, GUARANTEE_IDENTITY_DOMAIN_V1, INPUT_IDENTITY_DOMAIN_V1,
    INVARIANT_IDENTITY_DOMAIN_V1, POLICY_SCHEMA_V1,
};

pub(super) fn identity<T: Serialize>(domain: &str, value: &T) -> Result<String, FootprintError> {
    let value = serde_json::to_value(value)
        .map_err(|error| FootprintError::Serialization(error.to_string()))?;
    let mut hash = blake3::Hasher::new();
    hash.update(domain.as_bytes());
    hash.update(&[0]);
    hash.update(canonical_json(&value).as_bytes());
    Ok(hash.finalize().to_hex().to_string())
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn require_text(field: &str, value: &str) -> Result<(), FootprintError> {
    if value.trim().is_empty() {
        Err(FootprintError::InvalidInput(format!(
            "{field} must be non-empty"
        )))
    } else {
        Ok(())
    }
}

fn require_digest(field: &str, value: &str) -> Result<(), FootprintError> {
    if digest(value) {
        Ok(())
    } else {
        Err(FootprintError::InvalidInput(format!(
            "{field} must be a lowercase BLAKE3 digest"
        )))
    }
}

pub(super) fn typed_error(
    error: super::super::typed_requirement_contracts::SemanticError,
) -> FootprintError {
    match error {
        SemanticError::RequirementRevisionMismatch => FootprintError::RevisionMismatch(
            "contract requirement row differs from the named native revision".into(),
        ),
        SemanticError::BoundExhaustion(detail) => FootprintError::BoundExhaustion(detail),
        other => FootprintError::InvalidInput(format!("{other:?}")),
    }
}

pub(super) fn statement_identity(
    domain: &str,
    row_blake3: &str,
    declaration: &str,
    form: &StatementForm,
) -> Result<String, FootprintError> {
    match form {
        StatementForm::Finite { expression } => {
            identity(domain, &(row_blake3, declaration, "finite", expression))
        }
        StatementForm::Informal { statement } => {
            require_text("informal statement", statement)?;
            // Informal guarantees and invariants reuse the refinement statement
            // identities from #7 so a consumer can recompute them without a
            // second registry.
            let identity = if domain == GUARANTEE_IDENTITY_DOMAIN_V1 {
                super::super::refinement_typed_dependencies::guarantee_statement_identity(
                    row_blake3, statement,
                )
            } else {
                super::super::refinement_typed_dependencies::assumption_statement_identity(
                    declaration,
                    statement,
                )
            };
            identity.map_err(|error| {
                FootprintError::InvalidInput(format!("refinement statement identity: {error:?}"))
            })
        }
    }
}

/// Exact identity a consumer must name when it consumes a guarantee
/// declaration. A finite declaration binds the native requirement row, the
/// declaration id and the expression. An informal declaration reuses the
/// refinement guarantee statement identity over the requirement row and
/// proposition.
// r[impl cairn.concurrent_footprints.footprint]
pub fn footprint_guarantee_identity(
    requirement_row_blake3: &str,
    guarantee_id: &str,
    form: &StatementForm,
) -> Result<String, FootprintError> {
    require_digest("guarantee requirement row", requirement_row_blake3)?;
    require_text("guarantee id", guarantee_id)?;
    statement_identity(
        GUARANTEE_IDENTITY_DOMAIN_V1,
        requirement_row_blake3,
        guarantee_id,
        form,
    )
}

/// Exact identity of a declared invariant commitment.
// r[impl cairn.concurrent_footprints.footprint]
pub fn invariant_statement_identity(
    requirement_row_blake3: &str,
    invariant_id: &str,
    form: &StatementForm,
) -> Result<String, FootprintError> {
    require_digest("invariant requirement row", requirement_row_blake3)?;
    require_text("invariant id", invariant_id)?;
    statement_identity(
        INVARIANT_IDENTITY_DOMAIN_V1,
        requirement_row_blake3,
        invariant_id,
        form,
    )
}

fn validate_context(context: &CaseContext) -> Result<(), FootprintError> {
    require_digest("context subject", &context.subject_blake3)?;
    require_digest("context policy", &context.policy_blake3)?;
    require_text("context target", &context.target)?;
    require_text("context environment", &context.environment)?;
    for (interface, configuration) in &context.configurations {
        require_text("context configuration interface", interface)?;
        require_digest("context configuration identity", configuration)?;
    }
    Ok(())
}

fn admit_revision(
    profile: &SemanticProfile,
    revision: &FootprintRevision,
) -> Result<BoundRequirement, FootprintError> {
    let row = &revision.requirement;
    if row.requirement_id.trim().is_empty()
        || row.specification_path.trim().is_empty()
        || !digest(&row.specification_blake3)
        || !digest(&row.requirement_body_blake3)
        || !digest(&row.row_blake3)
        || row.source_span.start_byte > row.source_span.end_byte
        || row.source_span.start_line == 0
        || row.source_span.end_line < row.source_span.start_line
    {
        return Err(FootprintError::InvalidInput(
            "each footprint revision requires an exact native requirement row identity".into(),
        ));
    }
    let normalized = normalize_contract(profile, row, &revision.contract).map_err(typed_error)?;
    if normalized.interpretation_blake3 != revision.interpretation_blake3
        || normalized.mapping_blake3 != revision.mapping_blake3
        || normalized.contract_blake3 != revision.contract_blake3
    {
        return Err(FootprintError::RevisionMismatch(format!(
            "footprint revision {} does not match its declared interpretation, mapping or contract identity",
            row.requirement_id
        )));
    }
    Ok(BoundRequirement {
        requirement: row.clone(),
        contract: revision.contract.clone(),
        interpretation_blake3: normalized.interpretation_blake3,
        mapping_blake3: normalized.mapping_blake3,
        contract_blake3: normalized.contract_blake3,
    })
}

fn admit_guarantee(
    footprint: &AdmittedFootprint,
    guarantee: ChangedGuarantee,
) -> Result<AdmittedGuarantee, FootprintError> {
    require_text("guarantee id", &guarantee.id)?;
    let mut previous_identity = None;
    let mut current_identity = None;
    let mut previous_requirement = None;
    let mut current_requirement = None;
    let mut previous_finite = None;
    let mut current_finite = None;
    if let Some(statement) = &guarantee.previous {
        let bound = footprint
            .requirements
            .get(&statement.requirement_id)
            .ok_or_else(|| {
                FootprintError::InvalidInput(format!(
                    "guarantee {} names an unknown requirement {}",
                    guarantee.id, statement.requirement_id
                ))
            })?;
        previous_identity = Some(statement_identity(
            GUARANTEE_IDENTITY_DOMAIN_V1,
            &bound.requirement.row_blake3,
            &guarantee.id,
            &statement.form,
        )?);
        previous_requirement = Some(statement.requirement_id.clone());
        if let StatementForm::Finite { expression } = &statement.form {
            previous_finite = Some(expression.clone());
        }
    }
    if let Some(statement) = &guarantee.current {
        let bound = footprint
            .requirements
            .get(&statement.requirement_id)
            .ok_or_else(|| {
                FootprintError::InvalidInput(format!(
                    "guarantee {} names an unknown requirement {}",
                    guarantee.id, statement.requirement_id
                ))
            })?;
        current_identity = Some(statement_identity(
            GUARANTEE_IDENTITY_DOMAIN_V1,
            &bound.requirement.row_blake3,
            &guarantee.id,
            &statement.form,
        )?);
        current_requirement = Some(statement.requirement_id.clone());
        if let StatementForm::Finite { expression } = &statement.form {
            current_finite = Some(expression.clone());
        }
    }
    match guarantee.change {
        GuaranteeChange::Removed => {
            if previous_identity.is_none() || current_identity.is_some() {
                return Err(FootprintError::InvalidInput(format!(
                    "removed guarantee {} must name a previous statement and no current statement",
                    guarantee.id
                )));
            }
        }
        GuaranteeChange::Preserved => {
            if previous_identity.is_none() || previous_identity != current_identity {
                return Err(FootprintError::InvalidInput(format!(
                    "preserved guarantee {} must retain one exact statement identity",
                    guarantee.id
                )));
            }
        }
        GuaranteeChange::Strengthened
        | GuaranteeChange::Weakened
        | GuaranteeChange::Replaced
        | GuaranteeChange::Unknown => {
            if previous_identity.is_none() || current_identity.is_none() {
                return Err(FootprintError::InvalidInput(format!(
                    "guarantee {} change {} requires previous and current statements",
                    guarantee.id,
                    guarantee.change.tag()
                )));
            }
            if guarantee.change != GuaranteeChange::Unknown && previous_identity == current_identity
            {
                return Err(FootprintError::InvalidInput(format!(
                    "guarantee {} declares {} but keeps one statement identity",
                    guarantee.id,
                    guarantee.change.tag()
                )));
            }
        }
    }
    for claim in &guarantee.affected_claims {
        require_text("guarantee affected claim", claim)?;
    }
    for interface in &guarantee.interfaces {
        require_text("guarantee interface", interface)?;
    }
    for configuration in &guarantee.configurations {
        require_digest("guarantee configuration identity", configuration)?;
    }
    Ok(AdmittedGuarantee {
        guarantee,
        previous_identity,
        current_identity,
        previous_requirement,
        current_requirement,
        previous_finite,
        current_finite,
    })
}

fn admit_invariant(
    footprint: &AdmittedFootprint,
    invariant: PreservedInvariant,
) -> Result<AdmittedInvariant, FootprintError> {
    require_text("invariant id", &invariant.id)?;
    let bound = footprint
        .requirements
        .get(&invariant.requirement_id)
        .ok_or_else(|| {
            FootprintError::InvalidInput(format!(
                "invariant {} names an unknown requirement {}",
                invariant.id, invariant.requirement_id
            ))
        })?;
    let commitment_identity = statement_identity(
        INVARIANT_IDENTITY_DOMAIN_V1,
        &bound.requirement.row_blake3,
        &invariant.id,
        &invariant.commitment,
    )?;
    for assumption in &invariant.under_assumptions {
        require_text("invariant assumption reference", assumption)?;
    }
    for condition in &invariant.required_conditions {
        require_text("invariant condition id", &condition.id)?;
        require_text("invariant condition statement", &condition.statement)?;
    }
    for interface in &invariant.interfaces {
        require_text("invariant interface", interface)?;
    }
    for configuration in &invariant.configurations {
        require_digest("invariant configuration identity", configuration)?;
    }
    Ok(AdmittedInvariant {
        invariant,
        commitment_identity,
    })
}

fn admit_footprint(
    policy: &FootprintPolicy,
    profile: &SemanticProfile,
    footprint: &ChangeFootprint,
) -> Result<AdmittedFootprint, FootprintError> {
    if footprint.schema != FOOTPRINT_SCHEMA_V1 {
        return Err(FootprintError::Unsupported(format!(
            "unsupported change footprint schema {}",
            footprint.schema
        )));
    }
    require_text("change id", &footprint.change.change_id)?;
    require_text("change source revision", &footprint.change.source_revision)?;
    require_text("change intent revision", &footprint.change.intent_revision)?;
    let bounds = &policy.bounds;
    if footprint.revisions.len() > bounds.max_revisions
        || footprint.assumptions.len() > bounds.max_assumptions
        || footprint.guarantees.len() > bounds.max_guarantees
        || footprint.invariants.len() > bounds.max_invariants
        || footprint.invalidated.len() > bounds.max_invalidations
        || footprint.interfaces.len() > bounds.max_interfaces
        || footprint.unknown.len() > bounds.max_unknown
    {
        return Err(FootprintError::BoundExhaustion(format!(
            "change footprint {} exceeds an admitted declaration bound",
            footprint.change.change_id
        )));
    }
    let mut requirements = BTreeMap::new();
    for revision in &footprint.revisions {
        let bound = admit_revision(profile, revision)?;
        let requirement_id = revision.requirement.requirement_id.clone();
        if requirements.insert(requirement_id.clone(), bound).is_some() {
            return Err(FootprintError::InvalidInput(format!(
                "change footprint {} declares requirement {requirement_id} twice",
                footprint.change.change_id
            )));
        }
    }
    let mut admitted = AdmittedFootprint {
        change: footprint.change.clone(),
        requirements,
        guarantees: BTreeMap::new(),
        assumptions: Vec::new(),
        invariants: BTreeMap::new(),
        invalidated: Vec::new(),
        evidence_basis: Vec::new(),
        interfaces: BTreeMap::new(),
        provided_conditions: BTreeSet::new(),
        unknown: footprint.unknown.clone(),
    };
    for guarantee in &footprint.guarantees {
        let admitted_guarantee = admit_guarantee(&admitted, guarantee.clone())?;
        if admitted
            .guarantees
            .insert(guarantee.id.clone(), admitted_guarantee)
            .is_some()
        {
            return Err(FootprintError::InvalidInput(format!(
                "change footprint {} declares guarantee {} twice",
                footprint.change.change_id, guarantee.id
            )));
        }
    }
    let mut assumption_ids = BTreeSet::new();
    for assumption in &footprint.assumptions {
        require_text("assumption id", &assumption.id)?;
        require_text("assumption meaning", &assumption.meaning)?;
        require_digest(
            "assumption consumed identity",
            &assumption.consumed_identity,
        )?;
        if !assumption_ids.insert(assumption.id.clone()) {
            return Err(FootprintError::InvalidInput(format!(
                "change footprint {} declares assumption {} twice",
                footprint.change.change_id, assumption.id
            )));
        }
        if !admitted
            .requirements
            .contains_key(&assumption.requirement_id)
        {
            return Err(FootprintError::InvalidInput(format!(
                "assumption {} names an unknown requirement {}",
                assumption.id, assumption.requirement_id
            )));
        }
        for basis in &assumption.evidence_basis {
            require_text("assumption evidence basis reference", basis)?;
        }
        for configuration in &assumption.configurations {
            require_digest("assumption configuration identity", configuration)?;
        }
        admitted.assumptions.push(assumption.clone());
    }
    for invariant in &footprint.invariants {
        let admitted_invariant = admit_invariant(&admitted, invariant.clone())?;
        if admitted
            .invariants
            .insert(invariant.id.clone(), admitted_invariant)
            .is_some()
        {
            return Err(FootprintError::InvalidInput(format!(
                "change footprint {} declares invariant {} twice",
                footprint.change.change_id, invariant.id
            )));
        }
    }
    for invariant in admitted.invariants.values() {
        for assumption in &invariant.invariant.under_assumptions {
            if !assumption_ids.contains(assumption) {
                return Err(FootprintError::InvalidInput(format!(
                    "invariant {} names an unknown local assumption {}",
                    invariant.invariant.id, assumption
                )));
            }
        }
    }
    let mut invalidation_ids = BTreeSet::new();
    for invalidation in &footprint.invalidated {
        require_text("invalidation id", &invalidation.id)?;
        require_text("invalidated obligation", &invalidation.obligation)?;
        require_text("invalidation reason", &invalidation.reason)?;
        if !admitted
            .requirements
            .contains_key(&invalidation.requirement_id)
        {
            return Err(FootprintError::InvalidInput(format!(
                "invalidation {} names an unknown requirement {}",
                invalidation.id, invalidation.requirement_id
            )));
        }
        if !invalidation_ids.insert(invalidation.id.clone()) {
            return Err(FootprintError::InvalidInput(format!(
                "change footprint {} declares invalidation {} twice",
                footprint.change.change_id, invalidation.id
            )));
        }
        for configuration in &invalidation.configurations {
            require_digest("invalidation configuration identity", configuration)?;
        }
        admitted.invalidated.push(invalidation.clone());
    }
    for basis in &footprint.evidence_basis {
        require_text("evidence basis id", &basis.id)?;
        if !admitted.requirements.contains_key(&basis.requirement_id) {
            return Err(FootprintError::InvalidInput(format!(
                "evidence basis {} names an unknown requirement {}",
                basis.id, basis.requirement_id
            )));
        }
        for obligation in &basis.obligations {
            require_text("evidence basis obligation", obligation)?;
        }
        for claim in &basis.claims {
            require_text("evidence basis claim", claim)?;
        }
        for configuration in &basis.configurations {
            require_digest("evidence basis configuration identity", configuration)?;
        }
        if admitted
            .evidence_basis
            .iter()
            .any(|existing| existing.id == basis.id)
        {
            return Err(FootprintError::InvalidInput(format!(
                "change footprint {} declares evidence basis {} twice",
                footprint.change.change_id, basis.id
            )));
        }
        admitted.evidence_basis.push(basis.clone());
    }
    for interface in &footprint.interfaces {
        require_text("interface id", &interface.id)?;
        require_digest(
            "interface configuration identity",
            &interface.configuration_blake3,
        )?;
        require_text("interface operation", &interface.operation)?;
        if admitted
            .interfaces
            .insert(interface.id.clone(), interface.clone())
            .is_some()
        {
            return Err(FootprintError::InvalidInput(format!(
                "change footprint {} declares interface {} twice",
                footprint.change.change_id, interface.id
            )));
        }
    }
    for condition in &footprint.provided_conditions {
        require_text("provided integration condition", condition)?;
        admitted.provided_conditions.insert(condition.clone());
    }
    for unknown in &footprint.unknown {
        require_text("unknown scope", &unknown.scope)?;
        require_text("unknown detail", &unknown.detail)?;
    }
    Ok(admitted)
}

pub(super) fn admit_case(
    policy: &FootprintPolicy,
    case: &ConcurrentChangeCase,
) -> Result<AdmittedCase, FootprintError> {
    if case.schema != CASE_SCHEMA_V1 {
        return Err(FootprintError::Unsupported(format!(
            "unsupported concurrent change case schema {}",
            case.schema
        )));
    }
    validate_context(&case.context)?;
    if case.changes.len() > policy.bounds.max_changes {
        return Err(FootprintError::BoundExhaustion(format!(
            "change count {} exceeds the admitted bound {}",
            case.changes.len(),
            policy.bounds.max_changes
        )));
    }
    if case.compositions.len() > policy.bounds.max_compositions
        || case.joint_evidence.len() > policy.bounds.max_evidence
        || case.individual_receipts.len() > policy.bounds.max_evidence
        || case.prior_obligations.len() > policy.bounds.max_evidence
    {
        return Err(FootprintError::BoundExhaustion(
            "case composition, evidence or prior-obligation count exceeds an admitted bound".into(),
        ));
    }
    let mut footprints = BTreeMap::new();
    for footprint in &case.changes {
        let admitted = admit_footprint(policy, &case.profile, footprint)?;
        let change_id = admitted.change.change_id.clone();
        if footprints.insert(change_id.clone(), admitted).is_some() {
            return Err(FootprintError::InvalidInput(format!(
                "concurrent change case declares change {change_id} twice"
            )));
        }
    }
    for (change_id, footprint) in &footprints {
        for (interface_id, interface) in &footprint.interfaces {
            if let Some(declared) = case.context.configurations.get(interface_id) {
                if declared != &interface.configuration_blake3 {
                    return Err(FootprintError::InvalidInput(format!(
                        "change {change_id} interface {interface_id} configuration identity differs from the case context"
                    )));
                }
            }
        }
    }
    let mut composition_ids = BTreeSet::new();
    for composition in &case.compositions {
        require_text("composition id", &composition.id)?;
        if !composition_ids.insert(composition.id.clone()) {
            return Err(FootprintError::InvalidInput(format!(
                "concurrent change case declares composition {} twice",
                composition.id
            )));
        }
        if composition.participants.is_empty()
            || composition.participants.len() != composition.order.len()
        {
            return Err(FootprintError::InvalidInput(format!(
                "composition {} must name participants and an order of equal non-zero length",
                composition.id
            )));
        }
        let participants: BTreeSet<&String> = composition.participants.iter().collect();
        let order: BTreeSet<&String> = composition.order.iter().collect();
        if participants.len() != composition.participants.len()
            || order.len() != composition.order.len()
            || participants != order
        {
            return Err(FootprintError::InvalidInput(format!(
                "composition {} order is not a permutation of its participants",
                composition.id
            )));
        }
        for participant in &composition.participants {
            if !footprints.contains_key(participant) {
                return Err(FootprintError::InvalidInput(format!(
                    "composition {} names unknown change {}",
                    composition.id, participant
                )));
            }
        }
    }
    let mut evidence_ids = BTreeSet::new();
    for evidence in &case.joint_evidence {
        require_text("joint evidence id", &evidence.id)?;
        require_text("joint evidence obligation", &evidence.obligation)?;
        require_digest(
            "joint evidence candidate identity",
            &evidence.combined_candidate_blake3,
        )?;
        require_digest("joint evidence artifact", &evidence.artifact_blake3)?;
        if !evidence_ids.insert(evidence.id.clone()) {
            return Err(FootprintError::InvalidInput(format!(
                "concurrent change case declares joint evidence {} twice",
                evidence.id
            )));
        }
        validate_context(&evidence.context)?;
        for participant in &evidence.participants {
            if !footprints.contains_key(participant) {
                return Err(FootprintError::InvalidInput(format!(
                    "joint evidence {} names unknown change {}",
                    evidence.id, participant
                )));
            }
        }
        for composition in &evidence.compositions {
            require_text("joint evidence composition id", &composition.id)?;
            if composition.order.is_empty() {
                return Err(FootprintError::InvalidInput(format!(
                    "joint evidence {} names an empty composition order",
                    evidence.id
                )));
            }
        }
    }
    let mut receipt_ids = BTreeSet::new();
    for receipt in &case.individual_receipts {
        require_text("individual receipt id", &receipt.id)?;
        require_text("individual receipt change", &receipt.change)?;
        require_text("individual receipt claim", &receipt.claim)?;
        require_digest("individual receipt evidence", &receipt.evidence_blake3)?;
        require_digest("individual receipt identity", &receipt.receipt_blake3)?;
        if !receipt_ids.insert(receipt.id.clone()) {
            return Err(FootprintError::InvalidInput(format!(
                "concurrent change case declares individual receipt {} twice",
                receipt.id
            )));
        }
    }
    let mut prior_ids = BTreeSet::new();
    for prior in &case.prior_obligations {
        require_text("prior obligation id", &prior.obligation_id)?;
        if !prior_ids.insert(prior.obligation_id.clone()) {
            return Err(FootprintError::InvalidInput(format!(
                "concurrent change case declares prior obligation {} twice",
                prior.obligation_id
            )));
        }
        for revision in prior.participants.values() {
            require_text("prior participant revision", revision)?;
        }
        for identity in prior.dependencies.values() {
            require_text("prior dependency identity", identity)?;
        }
        for identity in prior.configurations.values() {
            require_digest("prior configuration identity", identity)?;
        }
        for composition in &prior.composition {
            require_text("prior composition reference", composition)?;
        }
    }

    let mut gaps = Vec::new();
    let mut resolved_assumptions = Vec::new();
    let mut change_ids: Vec<String> = footprints.keys().cloned().collect();
    change_ids.sort();
    for consumer in &change_ids {
        let footprint = &footprints[consumer];
        for assumption in &footprint.assumptions {
            if assumption.consumed_change == *consumer {
                return Err(FootprintError::InvalidInput(format!(
                    "assumption {} must consume another change, not {consumer}",
                    assumption.id
                )));
            }
            let Some(producer_footprint) = footprints.get(&assumption.consumed_change) else {
                gaps.push(DeclarationGap {
                    kind: "unresolved_change".into(),
                    change: consumer.clone(),
                    reference: assumption.consumed_change.clone(),
                    detail: format!(
                        "assumption {} consumes a change that is not declared in this case",
                        assumption.id
                    ),
                });
                continue;
            };
            let Some(guarantee) = producer_footprint
                .guarantees
                .get(&assumption.consumed_guarantee)
            else {
                gaps.push(DeclarationGap {
                    kind: "unresolved_guarantee".into(),
                    change: consumer.clone(),
                    reference: format!(
                        "{}.{}",
                        assumption.consumed_change, assumption.consumed_guarantee
                    ),
                    detail: format!(
                        "assumption {} consumes a guarantee that change {} does not declare",
                        assumption.id, assumption.consumed_change
                    ),
                });
                continue;
            };
            let consumed_previous = if guarantee.current_identity.as_deref()
                == Some(assumption.consumed_identity.as_str())
            {
                false
            } else if guarantee.previous_identity.as_deref()
                == Some(assumption.consumed_identity.as_str())
            {
                true
            } else {
                gaps.push(DeclarationGap {
                    kind: "unresolved_consumed_identity".into(),
                    change: consumer.clone(),
                    reference: assumption.consumed_identity.clone(),
                    detail: format!(
                        "assumption {} names an identity that guarantee {} never declared",
                        assumption.id, assumption.consumed_guarantee
                    ),
                });
                continue;
            };
            resolved_assumptions.push(ResolvedAssumption {
                consumer: consumer.clone(),
                producer: assumption.consumed_change.clone(),
                assumption: assumption.clone(),
                guarantee: guarantee.clone(),
                consumed_previous,
            });
        }
    }
    let policy_blake3 = identity(POLICY_SCHEMA_V1, policy)?;
    let input_blake3 = identity(INPUT_IDENTITY_DOMAIN_V1, case)?;
    Ok(AdmittedCase {
        policy_blake3,
        input_blake3,
        context: case.context.clone(),
        footprints,
        compositions: case.compositions.clone(),
        joint_evidence: case.joint_evidence.clone(),
        individual_receipts: case.individual_receipts.clone(),
        prior_obligations: case.prior_obligations.clone(),
        resolved_assumptions,
        gaps,
    })
}
