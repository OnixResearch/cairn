use std::collections::{BTreeMap, BTreeSet};

use cairn_core::verified::content_bound_requirement_registry::ContentBoundRequirementRow;
use serde::Serialize;

use super::super::typed_requirement_contracts::{
    FiniteExpr, FiniteTerm, FiniteValue, NormalizedContract, SemanticContract, SemanticError,
};
use super::types::{
    ComparisonBounds, InconclusiveEvidence, RevisionBinding, RevisionClassificationError,
    RevisionContext, RevisionMapping, UnsupportedDifference,
};

pub(super) fn identity<T: Serialize>(
    domain: &str,
    value: &T,
) -> Result<String, RevisionClassificationError> {
    let value = serde_json::to_value(value)
        .map_err(|error| RevisionClassificationError::Serialization(error.to_string()))?;
    let mut hash = blake3::Hasher::new();
    hash.update(domain.as_bytes());
    hash.update(&[0]);
    hash.update(cairn_core::verified::evidence::canonical_json(&value).as_bytes());
    Ok(hash.finalize().to_hex().to_string())
}

pub(super) fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(super) fn validate_native_row(
    row: &ContentBoundRequirementRow,
) -> Result<(), RevisionClassificationError> {
    if row.requirement_id.trim().is_empty()
        || row.specification_path.trim().is_empty()
        || !digest(&row.specification_blake3)
        || !digest(&row.requirement_body_blake3)
        || !digest(&row.row_blake3)
        || row.source_span.start_byte > row.source_span.end_byte
        || row.source_span.start_line == 0
        || row.source_span.end_line < row.source_span.start_line
    {
        return Err(RevisionClassificationError::InvalidInput(
            "each side requires an exact native requirement row identity".into(),
        ));
    }
    Ok(())
}

pub(super) fn validate_context(
    context: &RevisionContext,
) -> Result<(), RevisionClassificationError> {
    if !digest(&context.subject_blake3)
        || !digest(&context.policy_blake3)
        || context.target.trim().is_empty()
        || context.environment.trim().is_empty()
    {
        return Err(RevisionClassificationError::InvalidInput(
            "explicit subject, policy, target and environment identities are required".into(),
        ));
    }
    Ok(())
}

pub(super) fn typed_error(error: SemanticError) -> RevisionClassificationError {
    match error {
        SemanticError::UnsupportedConstruct(construct) => RevisionClassificationError::Unsupported(
            format!("unsupported typed requirement construct {construct}"),
        ),
        SemanticError::UnknownProfile(profile) => RevisionClassificationError::Unsupported(
            format!("unknown typed requirement profile {profile}"),
        ),
        SemanticError::RequirementRevisionMismatch => {
            RevisionClassificationError::RevisionMismatch(
                "typed contract does not bind the supplied native requirement row".into(),
            )
        }
        SemanticError::BoundExhaustion(detail) => RevisionClassificationError::BoundExhaustion(
            format!("typed requirement contract: {detail}"),
        ),
        other => RevisionClassificationError::InvalidInput(format!(
            "typed requirement contract: {other:?}"
        )),
    }
}

pub(super) fn validate_binding(
    binding: &RevisionBinding,
    old: &NormalizedContract,
    new: &NormalizedContract,
) -> Result<(), RevisionClassificationError> {
    if binding.old_requirement_row_blake3 != old.contract.requirement.row_blake3
        || binding.new_requirement_row_blake3 != new.contract.requirement.row_blake3
        || binding.old_interpretation_blake3 != old.interpretation_blake3
        || binding.new_interpretation_blake3 != new.interpretation_blake3
        || binding.old_mapping_blake3 != old.mapping_blake3
        || binding.new_mapping_blake3 != new.mapping_blake3
        || binding.old_contract_blake3 != old.contract_blake3
        || binding.new_contract_blake3 != new.contract_blake3
    {
        return Err(RevisionClassificationError::RevisionMismatch(
            "comparison binding does not match both exact normalized requirement revisions".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Old,
    New,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MappedObservableMeta {
    arguments: Vec<String>,
    result: String,
    phase: String,
}

#[derive(Debug, Clone, Default)]
pub(super) struct SideModel {
    pub(super) domain_to_common: BTreeMap<String, String>,
    pub(super) value_to_common: BTreeMap<(String, String), String>,
    pub(super) observable_to_common: BTreeMap<String, String>,
    pub(super) mapped_domain_values: BTreeMap<String, Vec<String>>,
    pub(super) observable_meta: BTreeMap<String, MappedObservableMeta>,
}

#[derive(Debug, Clone)]
pub(super) struct CommonDomain {
    pub(super) values: Vec<String>,
    pub(super) index: BTreeMap<String, usize>,
}

#[derive(Debug, Clone)]
pub(super) struct CommonObservable {
    pub(super) arguments: Vec<String>,
    pub(super) argument_indices: Vec<BTreeMap<String, usize>>,
    pub(super) result: String,
    pub(super) result_values: Vec<String>,
    pub(super) row_count: usize,
    pub(super) row_strides: Vec<usize>,
    pub(super) offset: usize,
}

pub(super) struct CommonModel {
    pub(super) domains: BTreeMap<String, CommonDomain>,
    pub(super) observables: BTreeMap<String, CommonObservable>,
    pub(super) slot_counts: Vec<usize>,
    pub(super) world_count: u64,
    pub(super) old: SideModel,
    pub(super) new: SideModel,
}

pub(super) enum ModelBuild {
    Supported(Box<CommonModel>),
    Unsupported(UnsupportedDifference),
    Inconclusive(InconclusiveEvidence),
}

fn unsupported(code: &str, detail: impl Into<String>) -> ModelBuild {
    ModelBuild::Unsupported(UnsupportedDifference {
        code: code.into(),
        detail: detail.into(),
    })
}

pub(super) fn build_models(
    mapping: &RevisionMapping,
    old_contract: &SemanticContract,
    new_contract: &SemanticContract,
    bounds: &ComparisonBounds,
) -> ModelBuild {
    if mapping.domains.len() > bounds.max_domains {
        return ModelBuild::Inconclusive(InconclusiveEvidence {
            code: "domain_bound".into(),
            detail: "declared common domains exceed the admitted bound".into(),
        });
    }
    if mapping.observables.len() > bounds.max_observables {
        return ModelBuild::Inconclusive(InconclusiveEvidence {
            code: "observable_bound".into(),
            detail: "declared common observables exceed the admitted bound".into(),
        });
    }

    let mut common_values: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut old_domains: BTreeMap<String, String> = BTreeMap::new();
    let mut new_domains: BTreeMap<String, String> = BTreeMap::new();
    for (common, correspondence) in &mapping.domains {
        if common.trim().is_empty() {
            return unsupported("empty_domain", "common domain names must be non-empty");
        }
        if correspondence.values.is_empty() {
            return unsupported(
                "empty_domain",
                format!("common domain {common} declares no corresponding values"),
            );
        }
        if correspondence.values.len() > bounds.max_domain_values {
            return ModelBuild::Inconclusive(InconclusiveEvidence {
                code: "domain_value_bound".into(),
                detail: format!("common domain {common} exceeds the admitted value bound"),
            });
        }
        let mut values = Vec::with_capacity(correspondence.values.len());
        let mut seen = BTreeSet::new();
        for value in &correspondence.values {
            if value.common.trim().is_empty() {
                return unsupported(
                    "empty_value",
                    format!("common domain {common} declares an empty value"),
                );
            }
            if !seen.insert(value.common.clone()) {
                return unsupported(
                    "duplicate_common_value",
                    format!("common domain {common} repeats value {}", value.common),
                );
            }
            values.push(value.common.clone());
        }
        if correspondence.old_domain.is_none() && correspondence.new_domain.is_none() {
            return unsupported(
                "unused_domain",
                format!("common domain {common} names neither a prior nor a current domain"),
            );
        }
        if let Some(domain) = &correspondence.old_domain {
            let duplicate = old_domains.insert(domain.clone(), common.clone()).is_some();
            if duplicate {
                return unsupported(
                    "duplicate_old_domain",
                    format!("prior domain {domain} is mapped more than once"),
                );
            }
        }
        if let Some(domain) = &correspondence.new_domain {
            let duplicate = new_domains.insert(domain.clone(), common.clone()).is_some();
            if duplicate {
                return unsupported(
                    "duplicate_new_domain",
                    format!("current domain {domain} is mapped more than once"),
                );
            }
        }
        values.sort();
        common_values.insert(common.clone(), values);
    }

    for domain in old_contract.domains.keys() {
        if !old_domains.contains_key(domain) {
            return unsupported(
                "unmapped_domain",
                format!("prior domain {domain} has no explicit common correspondence"),
            );
        }
    }
    for domain in new_contract.domains.keys() {
        if !new_domains.contains_key(domain) {
            return unsupported(
                "unmapped_domain",
                format!("current domain {domain} has no explicit common correspondence"),
            );
        }
    }

    for domain in old_domains.keys() {
        if !old_contract.domains.contains_key(domain) {
            return unsupported(
                "unknown_domain",
                format!("prior correspondence names absent contract domain {domain}"),
            );
        }
    }
    for domain in new_domains.keys() {
        if !new_contract.domains.contains_key(domain) {
            return unsupported(
                "unknown_domain",
                format!("current correspondence names absent contract domain {domain}"),
            );
        }
    }

    let mut old_model = SideModel {
        domain_to_common: old_domains,
        ..SideModel::default()
    };
    let mut new_model = SideModel {
        domain_to_common: new_domains,
        ..SideModel::default()
    };

    for correspondence in mapping.domains.values() {
        for value in &correspondence.values {
            if value.old.is_none() && value.new.is_none() {
                return unsupported(
                    "unused_value",
                    format!(
                        "common value {} names neither a prior nor a current value",
                        value.common
                    ),
                );
            }
            for (side, named) in [
                (Side::Old, value.old.as_ref()),
                (Side::New, value.new.as_ref()),
            ] {
                let Some(local) = named else {
                    continue;
                };
                let (contract, model) = match side {
                    Side::Old => (old_contract, &mut old_model),
                    Side::New => (new_contract, &mut new_model),
                };
                let domain = match side {
                    Side::Old => correspondence.old_domain.as_ref(),
                    Side::New => correspondence.new_domain.as_ref(),
                };
                let Some(domain) = domain else {
                    return unsupported(
                        "unmapped_value",
                        format!("common value {} names an absent side domain", value.common),
                    );
                };
                let Some(local_domain) = contract.domains.get(domain) else {
                    return unsupported(
                        "unknown_domain",
                        format!("declared domain {domain} is absent from the typed contract"),
                    );
                };
                if !local_domain.values.contains(local) {
                    return unsupported(
                        "unknown_value",
                        format!("value {local} is absent from declared domain {domain}"),
                    );
                }
                if model
                    .value_to_common
                    .insert((domain.clone(), local.clone()), value.common.clone())
                    .is_some()
                {
                    return unsupported(
                        "duplicate_value_mapping",
                        format!("value {local} in domain {domain} is mapped more than once"),
                    );
                }
                if model
                    .value_to_common
                    .iter()
                    .any(|((mapped_domain, mapped_value), common)| {
                        mapped_domain == domain && mapped_value != local && common == &value.common
                    })
                {
                    return unsupported(
                        "non_injective_value_mapping",
                        format!(
                            "domain {domain} maps distinct values onto common value {}",
                            value.common
                        ),
                    );
                }
                let entry = model
                    .mapped_domain_values
                    .entry(value.common.clone())
                    .or_default();
                if !entry.iter().any(|existing| existing == &value.common) {
                    entry.push(value.common.clone());
                }
            }
        }
    }

    for (side, contract, model) in [
        (Side::Old, old_contract, &mut old_model),
        (Side::New, new_contract, &mut new_model),
    ] {
        for (domain, finite) in &contract.domains {
            let local_mapped: BTreeMap<&str, &str> = model
                .value_to_common
                .iter()
                .filter(|((mapped_domain, _), _)| mapped_domain == domain)
                .map(|((_, value), common)| (value.as_str(), common.as_str()))
                .collect();
            if local_mapped.len() != finite.values.len() {
                return unsupported(
                    "incomplete_value_mapping",
                    format!(
                        "{side:?} domain {domain} does not map every declared value exactly once"
                    ),
                );
            }
            for value in &finite.values {
                if !local_mapped.contains_key(value.as_str()) {
                    return unsupported(
                        "incomplete_value_mapping",
                        format!("{side:?} domain {domain} leaves value {value} unmapped"),
                    );
                }
            }
            let common = model.domain_to_common[domain].clone();
            model.mapped_domain_values.entry(common).or_default().sort();
        }
    }

    for (common, correspondence) in &mapping.observables {
        if common.trim().is_empty() {
            return unsupported(
                "empty_observable",
                "common observable names must be non-empty",
            );
        }
        if correspondence.arguments.len() > bounds.max_domains {
            return ModelBuild::Inconclusive(InconclusiveEvidence {
                code: "observable_arity_bound".into(),
                detail: format!("common observable {common} exceeds the admitted arity bound"),
            });
        }
        for argument in &correspondence.arguments {
            if !common_values.contains_key(argument) {
                return unsupported(
                    "unknown_common_domain",
                    format!(
                        "common observable {common} names undeclared argument domain {argument}"
                    ),
                );
            }
        }
        if !common_values.contains_key(&correspondence.result) {
            return unsupported(
                "unknown_common_domain",
                format!(
                    "common observable {common} names undeclared result domain {}",
                    correspondence.result
                ),
            );
        }
        if correspondence.old.is_none() && correspondence.new.is_none() {
            return unsupported(
                "unused_observable",
                format!("common observable {common} names neither a prior nor a current mapping"),
            );
        }
        for (side, contract, model) in [
            (Side::Old, old_contract, &mut old_model),
            (Side::New, new_contract, &mut new_model),
        ] {
            let named = match side {
                Side::Old => correspondence.old.as_ref(),
                Side::New => correspondence.new.as_ref(),
            };
            let Some(local) = named else {
                continue;
            };
            let Some(observable) = contract.observables.get(local) else {
                return unsupported(
                    "unknown_observable",
                    format!("{side:?} observable {local} is absent from the typed contract"),
                );
            };
            if observable.arguments.len() != correspondence.arguments.len() {
                return unsupported(
                    "observable_arity",
                    format!("common observable {common} changes arity for {side:?}"),
                );
            }
            for (index, argument) in observable.arguments.iter().enumerate() {
                if model.domain_to_common.get(argument) != Some(&correspondence.arguments[index]) {
                    return unsupported(
                        "observable_argument_mismatch",
                        format!(
                            "common observable {common} argument {index} has no matching domain"
                        ),
                    );
                }
            }
            if model.domain_to_common.get(&observable.result) != Some(&correspondence.result) {
                return unsupported(
                    "observable_result_mismatch",
                    format!("common observable {common} has a mismatched result domain"),
                );
            }
            if model
                .observable_to_common
                .insert(local.clone(), common.clone())
                .is_some()
            {
                return unsupported(
                    "duplicate_observable_mapping",
                    format!("{side:?} observable {local} is mapped more than once"),
                );
            }
            model.observable_meta.insert(
                common.clone(),
                MappedObservableMeta {
                    arguments: correspondence.arguments.clone(),
                    result: correspondence.result.clone(),
                    phase: observable.phase.clone(),
                },
            );
        }
    }

    for (side, contract, model) in [
        (Side::Old, old_contract, &mut old_model),
        (Side::New, new_contract, &mut new_model),
    ] {
        for observable in contract.observables.keys() {
            if !model.observable_to_common.contains_key(observable) {
                return unsupported(
                    "unmapped_observable",
                    format!("{side:?} observable {observable} has no common correspondence"),
                );
            }
        }
    }

    let mut domains = BTreeMap::new();
    for (name, values) in common_values {
        let index = values
            .iter()
            .enumerate()
            .map(|(position, value)| (value.clone(), position))
            .collect();
        domains.insert(name, CommonDomain { values, index });
    }

    let mut observables = BTreeMap::new();
    let mut slot_counts = Vec::new();
    let mut offset = 0usize;
    let mut total_worlds: u64 = 1;
    for (name, correspondence) in &mapping.observables {
        let result_domain = &domains[&correspondence.result];
        let mut argument_indices = Vec::with_capacity(correspondence.arguments.len());
        let mut row_count = 1usize;
        let mut argument_lengths = Vec::with_capacity(correspondence.arguments.len());
        for argument in &correspondence.arguments {
            let domain = &domains[argument];
            row_count = match row_count.checked_mul(domain.values.len()) {
                Some(value) => value,
                None => {
                    return ModelBuild::Inconclusive(InconclusiveEvidence {
                        code: "observable_cardinality".into(),
                        detail: format!("common observable {name} overflows the row count"),
                    })
                }
            };
            argument_lengths.push(domain.values.len());
            argument_indices.push(domain.index.clone());
        }
        let mut strides = vec![1usize; argument_lengths.len()];
        let mut stride = 1usize;
        for (position, length) in argument_lengths.iter().enumerate().rev() {
            strides[position] = stride;
            stride = match stride.checked_mul(*length) {
                Some(value) => value,
                None => {
                    return ModelBuild::Inconclusive(InconclusiveEvidence {
                        code: "observable_cardinality".into(),
                        detail: format!("common observable {name} overflows row strides"),
                    })
                }
            };
        }
        let exponent = match u32::try_from(row_count) {
            Ok(exponent) => exponent,
            Err(_) => {
                return ModelBuild::Inconclusive(InconclusiveEvidence {
                    code: "observable_cardinality".into(),
                    detail: format!("common observable {name} row count is unsupported"),
                })
            }
        };
        let choices = match (result_domain.values.len() as u64).checked_pow(exponent) {
            Some(choices) => choices,
            None => {
                return ModelBuild::Inconclusive(InconclusiveEvidence {
                    code: "world_bound".into(),
                    detail: format!("common observable {name} overflows the world count"),
                })
            }
        };
        total_worlds = match total_worlds.checked_mul(choices) {
            Some(value) => value,
            None => {
                return ModelBuild::Inconclusive(InconclusiveEvidence {
                    code: "world_bound".into(),
                    detail: "world enumeration overflows the supported count".into(),
                })
            }
        };
        if total_worlds > bounds.max_worlds {
            return ModelBuild::Inconclusive(InconclusiveEvidence {
                code: "world_bound".into(),
                detail: format!(
                    "finite world count {total_worlds} exceeds the admitted bound {}",
                    bounds.max_worlds
                ),
            });
        }
        let slots = row_count;
        let next_offset = match offset.checked_add(slots) {
            Some(next) => next,
            None => {
                return ModelBuild::Inconclusive(InconclusiveEvidence {
                    code: "world_bound".into(),
                    detail: "world slots overflow".into(),
                })
            }
        };
        if next_offset as u64 > bounds.max_steps {
            return ModelBuild::Inconclusive(InconclusiveEvidence {
                code: "world_bound".into(),
                detail: "world slot count exceeds the admitted step bound".into(),
            });
        }
        slot_counts.resize(next_offset, result_domain.values.len());
        observables.insert(
            name.clone(),
            CommonObservable {
                arguments: correspondence.arguments.clone(),
                argument_indices,
                result: correspondence.result.clone(),
                result_values: result_domain.values.clone(),
                row_count,
                row_strides: strides,
                offset,
            },
        );
        offset = next_offset;
    }

    if total_worlds == 0 {
        return ModelBuild::Inconclusive(InconclusiveEvidence {
            code: "world_bound".into(),
            detail: "world enumeration produced no assignments".into(),
        });
    }

    ModelBuild::Supported(Box::new(CommonModel {
        domains,
        observables,
        slot_counts,
        world_count: total_worlds,
        old: old_model,
        new: new_model,
    }))
}

fn translate_term(
    term: &FiniteTerm,
    side: &SideModel,
) -> Result<FiniteTerm, UnsupportedDifference> {
    match term {
        FiniteTerm::Literal { value } => {
            let common_domain =
                side.domain_to_common
                    .get(&value.domain)
                    .ok_or_else(|| UnsupportedDifference {
                        code: "unmapped_domain".into(),
                        detail: format!("domain {} has no common correspondence", value.domain),
                    })?;
            let common_value = side
                .value_to_common
                .get(&(value.domain.clone(), value.value.clone()))
                .ok_or_else(|| UnsupportedDifference {
                    code: "unmapped_value".into(),
                    detail: format!(
                        "value {} in domain {} is unmapped",
                        value.value, value.domain
                    ),
                })?;
            Ok(FiniteTerm::Literal {
                value: FiniteValue {
                    domain: common_domain.clone(),
                    value: common_value.clone(),
                },
            })
        }
        FiniteTerm::Variable { name } => Ok(FiniteTerm::Variable { name: name.clone() }),
        FiniteTerm::Observable { mapping, arguments } => {
            let common =
                side.observable_to_common
                    .get(mapping)
                    .ok_or_else(|| UnsupportedDifference {
                        code: "unmapped_observable".into(),
                        detail: format!("observable {mapping} has no common correspondence"),
                    })?;
            let arguments = arguments
                .iter()
                .map(|argument| translate_term(argument, side))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(FiniteTerm::Observable {
                mapping: common.clone(),
                arguments,
            })
        }
        FiniteTerm::Unsupported { construct } => Err(UnsupportedDifference {
            code: "unsupported_construct".into(),
            detail: format!("unsupported typed construct {construct}"),
        }),
    }
}

pub(super) fn translate_expr(
    expr: &FiniteExpr,
    side: &SideModel,
) -> Result<FiniteExpr, UnsupportedDifference> {
    match expr {
        FiniteExpr::Bool { value } => Ok(FiniteExpr::Bool { value: *value }),
        FiniteExpr::Equal { left, right } => Ok(FiniteExpr::Equal {
            left: translate_term(left, side)?,
            right: translate_term(right, side)?,
        }),
        FiniteExpr::Member { term, values } => {
            let mut translated = Vec::with_capacity(values.len());
            for value in values {
                let common_domain = side.domain_to_common.get(&value.domain).ok_or_else(|| {
                    UnsupportedDifference {
                        code: "unmapped_domain".into(),
                        detail: format!("domain {} has no common correspondence", value.domain),
                    }
                })?;
                let common_value = side
                    .value_to_common
                    .get(&(value.domain.clone(), value.value.clone()))
                    .ok_or_else(|| UnsupportedDifference {
                        code: "unmapped_value".into(),
                        detail: format!(
                            "value {} in domain {} is unmapped",
                            value.value, value.domain
                        ),
                    })?;
                translated.push(FiniteValue {
                    domain: common_domain.clone(),
                    value: common_value.clone(),
                });
            }
            Ok(FiniteExpr::Member {
                term: translate_term(term, side)?,
                values: translated,
            })
        }
        FiniteExpr::Not { expression } => Ok(FiniteExpr::Not {
            expression: Box::new(translate_expr(expression, side)?),
        }),
        FiniteExpr::And { expressions } => Ok(FiniteExpr::And {
            expressions: expressions
                .iter()
                .map(|expression| translate_expr(expression, side))
                .collect::<Result<Vec<_>, _>>()?,
        }),
        FiniteExpr::Or { expressions } => Ok(FiniteExpr::Or {
            expressions: expressions
                .iter()
                .map(|expression| translate_expr(expression, side))
                .collect::<Result<Vec<_>, _>>()?,
        }),
        FiniteExpr::Implies {
            premise,
            conclusion,
        } => Ok(FiniteExpr::Implies {
            premise: Box::new(translate_expr(premise, side)?),
            conclusion: Box::new(translate_expr(conclusion, side)?),
        }),
        FiniteExpr::Forall {
            variable,
            domain,
            expression,
        } => {
            let common =
                side.domain_to_common
                    .get(domain)
                    .ok_or_else(|| UnsupportedDifference {
                        code: "unmapped_domain".into(),
                        detail: format!("domain {domain} has no common correspondence"),
                    })?;
            Ok(FiniteExpr::Forall {
                variable: variable.clone(),
                domain: common.clone(),
                expression: Box::new(translate_expr(expression, side)?),
            })
        }
        FiniteExpr::Exists {
            variable,
            domain,
            expression,
        } => {
            let common =
                side.domain_to_common
                    .get(domain)
                    .ok_or_else(|| UnsupportedDifference {
                        code: "unmapped_domain".into(),
                        detail: format!("domain {domain} has no common correspondence"),
                    })?;
            Ok(FiniteExpr::Exists {
                variable: variable.clone(),
                domain: common.clone(),
                expression: Box::new(translate_expr(expression, side)?),
            })
        }
        FiniteExpr::Unsupported { construct } => Err(UnsupportedDifference {
            code: "unsupported_construct".into(),
            detail: format!("unsupported typed construct {construct}"),
        }),
    }
}
