use std::collections::{BTreeMap, BTreeSet};

use cairn_core::verified::content_bound_requirement_registry::ContentBoundRequirementRow;
use serde::{Deserialize, Serialize};

use super::super::typed_requirement_contracts::{
    normalize_contract, FiniteExpr, FiniteTerm, SemanticContract, SemanticProfile,
};
use super::parse::{
    build_models, identity, typed_error, validate_native_row, CommonModel, ModelBuild, SideModel,
};
use super::types::{
    ComparisonBounds, ImplicationWitness, RevisionClassificationError,
    RevisionClassificationPolicy, RevisionMapping, SideTruths, WitnessRow, WitnessValue,
    WitnessWorld,
};

#[derive(Debug)]
enum EvalFailure {
    Budget,
    Internal(String),
}

#[derive(Debug, Clone, Copy)]
struct EvaluatedSide {
    assumptions_hold: bool,
    activated: bool,
    guarantee_holds: bool,
    obligation_holds: bool,
}

struct EvalBudget {
    used: u64,
    maximum: u64,
}

impl EvalBudget {
    fn tick(&mut self) -> Result<(), EvalFailure> {
        if self.used >= self.maximum {
            return Err(EvalFailure::Budget);
        }
        self.used += 1;
        Ok(())
    }
}

struct EvalContext<'a> {
    model: &'a CommonModel,
    side: &'a SideModel,
    variables: &'a mut BTreeMap<String, (String, String)>,
    world: &'a [usize],
    budget: &'a mut EvalBudget,
}

struct QuantifierSpec<'a> {
    variable: &'a str,
    domain: &'a str,
    expression: &'a FiniteExpr,
    universal: bool,
}

struct WitnessSideInput<'a> {
    label: &'a str,
    evaluated: EvaluatedSide,
    assumptions: &'a [bool],
}

pub struct RequirementWitnessReplayRequest<'a> {
    pub policy: &'a RevisionClassificationPolicy,
    pub profile: &'a SemanticProfile,
    pub old_native_requirement: &'a ContentBoundRequirementRow,
    pub old_contract: &'a SemanticContract,
    pub new_native_requirement: &'a ContentBoundRequirementRow,
    pub new_contract: &'a SemanticContract,
    pub mapping: &'a RevisionMapping,
    pub witness: &'a ImplicationWitness,
}

fn eval_term(
    ctx: &mut EvalContext<'_>,
    term: &FiniteTerm,
) -> Result<(String, String), EvalFailure> {
    ctx.budget.tick()?;
    match term {
        FiniteTerm::Literal { value } => {
            let domain = ctx
                .side
                .domain_to_common
                .get(&value.domain)
                .ok_or_else(|| EvalFailure::Internal("literal domain is unmapped".into()))?;
            let common = ctx
                .side
                .value_to_common
                .get(&(value.domain.clone(), value.value.clone()))
                .ok_or_else(|| EvalFailure::Internal("literal value is unmapped".into()))?;
            Ok((domain.clone(), common.clone()))
        }
        FiniteTerm::Variable { name } => ctx
            .variables
            .get(name)
            .cloned()
            .ok_or_else(|| EvalFailure::Internal(format!("unbound variable {name}"))),
        FiniteTerm::Observable { mapping, arguments } => {
            let common = ctx
                .side
                .observable_to_common
                .get(mapping)
                .ok_or_else(|| EvalFailure::Internal("observable is unmapped".into()))?;
            let observable = ctx
                .model
                .observables
                .get(common)
                .ok_or_else(|| EvalFailure::Internal("common observable is absent".into()))?;
            let mut row = 0usize;
            for (index, argument) in arguments.iter().enumerate() {
                let value = eval_term(ctx, argument)?;
                if observable.arguments.get(index) != Some(&value.0) {
                    return Err(EvalFailure::Internal(
                        "observable argument domain mismatch".into(),
                    ));
                }
                let position = observable
                    .argument_indices
                    .get(index)
                    .and_then(|index| index.get(&value.1))
                    .ok_or_else(|| {
                        EvalFailure::Internal("observable argument value is out of domain".into())
                    })?;
                row = row
                    .checked_add(*position * observable.row_strides[index])
                    .ok_or_else(|| EvalFailure::Internal("observable row overflows".into()))?;
            }
            let slot = observable
                .offset
                .checked_add(row)
                .ok_or_else(|| EvalFailure::Internal("observable slot overflows".into()))?;
            let result_index = *ctx
                .world
                .get(slot)
                .ok_or_else(|| EvalFailure::Internal("world slot is absent".into()))?;
            let value = observable
                .result_values
                .get(result_index)
                .ok_or_else(|| EvalFailure::Internal("world result is out of domain".into()))?;
            Ok((observable.result.clone(), value.clone()))
        }
        FiniteTerm::Unsupported { construct } => Err(EvalFailure::Internal(format!(
            "unsupported typed construct {construct}"
        ))),
    }
}

fn eval_quantifier(
    ctx: &mut EvalContext<'_>,
    spec: QuantifierSpec<'_>,
) -> Result<bool, EvalFailure> {
    let common_domain = ctx
        .side
        .domain_to_common
        .get(spec.domain)
        .ok_or_else(|| EvalFailure::Internal("quantifier domain is unmapped".into()))?;
    let values = ctx
        .model
        .domains
        .get(common_domain)
        .ok_or_else(|| EvalFailure::Internal("common quantifier domain is absent".into()))?;
    let previous = ctx.variables.insert(
        spec.variable.to_string(),
        (common_domain.clone(), String::new()),
    );
    let mut outcome = spec.universal;
    for value in &values.values {
        ctx.variables.insert(
            spec.variable.to_string(),
            (common_domain.clone(), value.clone()),
        );
        let result = eval_expr(ctx, spec.expression)?;
        if result != spec.universal {
            outcome = result;
            break;
        }
    }
    match previous {
        Some(previous) => {
            ctx.variables.insert(spec.variable.to_string(), previous);
        }
        None => {
            ctx.variables.remove(spec.variable);
        }
    }
    Ok(outcome)
}

fn eval_expr(ctx: &mut EvalContext<'_>, expression: &FiniteExpr) -> Result<bool, EvalFailure> {
    ctx.budget.tick()?;
    match expression {
        FiniteExpr::Bool { value } => Ok(*value),
        FiniteExpr::Equal { left, right } => {
            let left = eval_term(ctx, left)?;
            let right = eval_term(ctx, right)?;
            if left.0 != right.0 {
                return Err(EvalFailure::Internal(
                    "equality crosses nominal domains".into(),
                ));
            }
            Ok(left.1 == right.1)
        }
        FiniteExpr::Member { term, values } => {
            let term = eval_term(ctx, term)?;
            for value in values {
                let domain = ctx
                    .side
                    .domain_to_common
                    .get(&value.domain)
                    .ok_or_else(|| EvalFailure::Internal("member domain is unmapped".into()))?;
                let common = ctx
                    .side
                    .value_to_common
                    .get(&(value.domain.clone(), value.value.clone()))
                    .ok_or_else(|| EvalFailure::Internal("member value is unmapped".into()))?;
                if domain == &term.0 && common == &term.1 {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        FiniteExpr::Not { expression } => Ok(!eval_expr(ctx, expression)?),
        FiniteExpr::And { expressions } => {
            for expression in expressions {
                if !eval_expr(ctx, expression)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        FiniteExpr::Or { expressions } => {
            for expression in expressions {
                if eval_expr(ctx, expression)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        FiniteExpr::Implies {
            premise,
            conclusion,
        } => Ok(!eval_expr(ctx, premise)? || eval_expr(ctx, conclusion)?),
        FiniteExpr::Forall {
            variable,
            domain,
            expression,
        } => eval_quantifier(
            ctx,
            QuantifierSpec {
                variable,
                domain,
                expression,
                universal: true,
            },
        ),
        FiniteExpr::Exists {
            variable,
            domain,
            expression,
        } => eval_quantifier(
            ctx,
            QuantifierSpec {
                variable,
                domain,
                expression,
                universal: false,
            },
        ),
        FiniteExpr::Unsupported { construct } => Err(EvalFailure::Internal(format!(
            "unsupported typed construct {construct}"
        ))),
    }
}

fn eval_side(
    ctx: &mut EvalContext<'_>,
    contract: &SemanticContract,
    assumption_values: &mut Vec<bool>,
) -> Result<EvaluatedSide, EvalFailure> {
    ctx.variables.clear();
    assumption_values.clear();
    for assumption in &contract.assumptions {
        assumption_values.push(eval_expr(ctx, assumption)?);
    }
    let assumptions_hold = assumption_values.iter().all(|value| *value);
    let activated = eval_expr(ctx, &contract.activation)?;
    let guarantee_holds = eval_expr(ctx, &contract.guarantee)?;
    Ok(EvaluatedSide {
        assumptions_hold,
        activated,
        guarantee_holds,
        obligation_holds: !assumptions_hold || !activated || guarantee_holds,
    })
}

fn materialize_world(model: &CommonModel, world: &[usize]) -> WitnessWorld {
    let mut observables = BTreeMap::new();
    for (name, observable) in &model.observables {
        let mut rows = Vec::with_capacity(observable.row_count);
        for row_index in 0..observable.row_count {
            let mut remaining = row_index;
            let mut arguments = Vec::with_capacity(observable.arguments.len());
            for (position, domain) in observable.arguments.iter().enumerate() {
                let stride = observable.row_strides[position];
                let value_index = if stride == 0 { 0 } else { remaining / stride };
                remaining %= stride.max(1);
                let values = &model.domains[domain].values;
                arguments.push(WitnessValue {
                    domain: domain.clone(),
                    value: values[value_index].clone(),
                });
            }
            let result_index = world[observable.offset + row_index];
            rows.push(WitnessRow {
                arguments,
                value: WitnessValue {
                    domain: observable.result.clone(),
                    value: observable.result_values[result_index].clone(),
                },
            });
        }
        observables.insert(name.clone(), rows);
    }
    WitnessWorld { observables }
}

fn side_truths(side: EvaluatedSide, assumption_values: &[bool]) -> SideTruths {
    SideTruths {
        assumption_values: assumption_values.to_vec(),
        assumptions_hold: side.assumptions_hold,
        activated: side.activated,
        guarantee_holds: side.guarantee_holds,
        obligation_holds: side.obligation_holds,
    }
}

fn make_witness(
    model: &CommonModel,
    world: &[usize],
    premise: WitnessSideInput<'_>,
    conclusion: WitnessSideInput<'_>,
) -> Result<ImplicationWitness, RevisionClassificationError> {
    let world = materialize_world(model, world);
    let world_blake3 = identity("cairn.revision-witness-world.v1", &world)?;
    let explanation = format!(
        "{} obligation holds while {} obligation is false in this complete finite observation world; assumptions, activation and guarantee values are reported separately",
        premise.label, conclusion.label
    );
    Ok(ImplicationWitness {
        premise_side: premise.label.into(),
        conclusion_side: conclusion.label.into(),
        world,
        premise: side_truths(premise.evaluated, premise.assumptions),
        conclusion: side_truths(conclusion.evaluated, conclusion.assumptions),
        world_blake3,
        explanation,
    })
}

pub(super) struct SearchOutcome {
    pub(super) complete: bool,
    pub(super) worlds_checked: u64,
    pub(super) steps: u64,
    pub(super) obligation_new_to_old_violated: bool,
    pub(super) obligation_old_to_new_violated: bool,
    pub(super) assumptions_new_to_old_violated: bool,
    pub(super) assumptions_old_to_new_violated: bool,
    pub(super) activation_new_to_old_violated: bool,
    pub(super) activation_old_to_new_violated: bool,
    pub(super) guarantee_new_to_old_violated: bool,
    pub(super) guarantee_old_to_new_violated: bool,
    pub(super) new_to_old_witness: Option<ImplicationWitness>,
    pub(super) old_to_new_witness: Option<ImplicationWitness>,
}

pub(super) fn search_worlds(
    model: &CommonModel,
    old_contract: &SemanticContract,
    new_contract: &SemanticContract,
    bounds: &ComparisonBounds,
) -> Result<SearchOutcome, RevisionClassificationError> {
    let mut outcome = SearchOutcome {
        complete: false,
        worlds_checked: 0,
        steps: 0,
        obligation_new_to_old_violated: false,
        obligation_old_to_new_violated: false,
        assumptions_new_to_old_violated: false,
        assumptions_old_to_new_violated: false,
        activation_new_to_old_violated: false,
        activation_old_to_new_violated: false,
        guarantee_new_to_old_violated: false,
        guarantee_old_to_new_violated: false,
        new_to_old_witness: None,
        old_to_new_witness: None,
    };
    let mut world = vec![0usize; model.slot_counts.len()];
    let mut budget = EvalBudget {
        used: 0,
        maximum: bounds.max_steps,
    };
    let mut variables = BTreeMap::new();
    let mut old_assumptions = Vec::new();
    let mut new_assumptions = Vec::new();
    let mut completed = false;
    'worlds: loop {
        if budget.tick().is_err() {
            break;
        }
        let mut old_ctx = EvalContext {
            model,
            side: &model.old,
            variables: &mut variables,
            world: &world,
            budget: &mut budget,
        };
        let old = match eval_side(&mut old_ctx, old_contract, &mut old_assumptions) {
            Ok(value) => value,
            Err(EvalFailure::Budget) => break,
            Err(EvalFailure::Internal(detail)) => {
                return Err(RevisionClassificationError::InvalidInput(detail))
            }
        };
        let mut new_ctx = EvalContext {
            model,
            side: &model.new,
            variables: &mut variables,
            world: &world,
            budget: &mut budget,
        };
        let new = match eval_side(&mut new_ctx, new_contract, &mut new_assumptions) {
            Ok(value) => value,
            Err(EvalFailure::Budget) => break,
            Err(EvalFailure::Internal(detail)) => {
                return Err(RevisionClassificationError::InvalidInput(detail))
            }
        };
        outcome.worlds_checked += 1;
        if new.obligation_holds && !old.obligation_holds {
            outcome.obligation_new_to_old_violated = true;
            if outcome.new_to_old_witness.is_none() {
                outcome.new_to_old_witness = Some(make_witness(
                    model,
                    &world,
                    WitnessSideInput {
                        label: "new",
                        evaluated: new,
                        assumptions: &new_assumptions,
                    },
                    WitnessSideInput {
                        label: "old",
                        evaluated: old,
                        assumptions: &old_assumptions,
                    },
                )?);
            }
        }
        if old.obligation_holds && !new.obligation_holds {
            outcome.obligation_old_to_new_violated = true;
            if outcome.old_to_new_witness.is_none() {
                outcome.old_to_new_witness = Some(make_witness(
                    model,
                    &world,
                    WitnessSideInput {
                        label: "old",
                        evaluated: old,
                        assumptions: &old_assumptions,
                    },
                    WitnessSideInput {
                        label: "new",
                        evaluated: new,
                        assumptions: &new_assumptions,
                    },
                )?);
            }
        }
        if new.assumptions_hold && !old.assumptions_hold {
            outcome.assumptions_new_to_old_violated = true;
        }
        if old.assumptions_hold && !new.assumptions_hold {
            outcome.assumptions_old_to_new_violated = true;
        }
        if new.activated && !old.activated {
            outcome.activation_new_to_old_violated = true;
        }
        if old.activated && !new.activated {
            outcome.activation_old_to_new_violated = true;
        }
        if new.guarantee_holds && !old.guarantee_holds {
            outcome.guarantee_new_to_old_violated = true;
        }
        if old.guarantee_holds && !new.guarantee_holds {
            outcome.guarantee_old_to_new_violated = true;
        }

        let mut index = world.len();
        loop {
            if index == 0 {
                completed = true;
                break 'worlds;
            }
            index -= 1;
            if budget.tick().is_err() {
                break 'worlds;
            }
            world[index] += 1;
            if world[index] < model.slot_counts[index] {
                break;
            }
            world[index] = 0;
        }
    }
    outcome.complete = completed;
    outcome.steps = budget.used;
    Ok(outcome)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionWitnessReplay {
    pub premise: SideTruths,
    pub conclusion: SideTruths,
    pub distinguishing: bool,
}

fn world_from_witness(
    model: &CommonModel,
    witness: &WitnessWorld,
) -> Result<Vec<usize>, RevisionClassificationError> {
    if witness.observables.len() != model.observables.len()
        || witness
            .observables
            .keys()
            .any(|name| !model.observables.contains_key(name))
    {
        return Err(RevisionClassificationError::InvalidInput(
            "witness observable set does not match the declared common correspondence".into(),
        ));
    }
    let mut world = vec![usize::MAX; model.slot_counts.len()];
    for (name, observable) in &model.observables {
        let rows = witness.observables.get(name).ok_or_else(|| {
            RevisionClassificationError::InvalidInput(format!(
                "witness is missing observable {name}"
            ))
        })?;
        if rows.len() != observable.row_count {
            return Err(RevisionClassificationError::InvalidInput(format!(
                "witness table {name} is not total"
            )));
        }
        let mut seen = BTreeSet::new();
        for row in rows {
            if row.arguments.len() != observable.arguments.len() {
                return Err(RevisionClassificationError::InvalidInput(format!(
                    "witness row arity differs for {name}"
                )));
            }
            let mut row_index = 0usize;
            for (position, argument) in row.arguments.iter().enumerate() {
                if argument.domain != observable.arguments[position] {
                    return Err(RevisionClassificationError::InvalidInput(format!(
                        "witness argument domain differs for {name}"
                    )));
                }
                let value_index = model.domains[&argument.domain]
                    .index
                    .get(&argument.value)
                    .ok_or_else(|| {
                        RevisionClassificationError::InvalidInput(format!(
                            "witness argument value {} is outside its domain",
                            argument.value
                        ))
                    })?;
                row_index = row_index
                    .checked_add(*value_index * observable.row_strides[position])
                    .ok_or_else(|| {
                        RevisionClassificationError::InvalidInput(
                            "witness row index overflows".into(),
                        )
                    })?;
            }
            if !seen.insert(row_index) {
                return Err(RevisionClassificationError::InvalidInput(format!(
                    "witness table {name} repeats an argument tuple"
                )));
            }
            if row.value.domain != observable.result {
                return Err(RevisionClassificationError::InvalidInput(format!(
                    "witness result domain differs for {name}"
                )));
            }
            let result_index = *model.domains[&observable.result]
                .index
                .get(&row.value.value)
                .ok_or_else(|| {
                    RevisionClassificationError::InvalidInput(format!(
                        "witness result value {} is outside its domain",
                        row.value.value
                    ))
                })?;
            world[observable.offset + row_index] = result_index;
        }
    }
    if world.contains(&usize::MAX) {
        return Err(RevisionClassificationError::InvalidInput(
            "witness does not cover every observation slot".into(),
        ));
    }
    Ok(world)
}

/// Re-evaluate a retained implication witness against the same exact revisions
/// and declared correspondence. This is the replay check for reported witnesses.
// r[impl cairn.revision_classification.requirement_relation]
pub fn replay_requirement_witness(
    request: &RequirementWitnessReplayRequest<'_>,
) -> Result<RevisionWitnessReplay, RevisionClassificationError> {
    let policy = request.policy;
    let profile = request.profile;
    let old_native_requirement = request.old_native_requirement;
    let old_contract = request.old_contract;
    let new_native_requirement = request.new_native_requirement;
    let new_contract = request.new_contract;
    let mapping = request.mapping;
    let witness = request.witness;

    policy.admit()?;
    validate_native_row(old_native_requirement)?;
    validate_native_row(new_native_requirement)?;
    let old =
        normalize_contract(profile, old_native_requirement, old_contract).map_err(typed_error)?;
    let new =
        normalize_contract(profile, new_native_requirement, new_contract).map_err(typed_error)?;
    let model = match build_models(mapping, &old.contract, &new.contract, &policy.comparison) {
        ModelBuild::Supported(model) => model,
        ModelBuild::Unsupported(unsupported) => {
            return Err(RevisionClassificationError::Unsupported(format!(
                "{}: {}",
                unsupported.code, unsupported.detail
            )))
        }
        ModelBuild::Inconclusive(inconclusive) => {
            return Err(RevisionClassificationError::BoundExhaustion(format!(
                "{}: {}",
                inconclusive.code, inconclusive.detail
            )))
        }
    };
    if identity("cairn.revision-witness-world.v1", &witness.world)? != witness.world_blake3 {
        return Err(RevisionClassificationError::InvalidInput(
            "witness world identity does not match its retained content".into(),
        ));
    }
    let world = world_from_witness(&model, &witness.world)?;
    let mut budget = EvalBudget {
        used: 0,
        maximum: policy.comparison.max_steps,
    };
    let mut variables = BTreeMap::new();
    let mut old_assumptions = Vec::new();
    let mut new_assumptions = Vec::new();
    let mut old_ctx = EvalContext {
        model: &model,
        side: &model.old,
        variables: &mut variables,
        world: &world,
        budget: &mut budget,
    };
    let old_side =
        eval_side(&mut old_ctx, &old.contract, &mut old_assumptions).map_err(|failure| {
            match failure {
                EvalFailure::Budget => RevisionClassificationError::BoundExhaustion(
                    "witness replay exhausted the admitted step bound".into(),
                ),
                EvalFailure::Internal(detail) => RevisionClassificationError::InvalidInput(detail),
            }
        })?;
    let mut new_ctx = EvalContext {
        model: &model,
        side: &model.new,
        variables: &mut variables,
        world: &world,
        budget: &mut budget,
    };
    let new_side =
        eval_side(&mut new_ctx, &new.contract, &mut new_assumptions).map_err(|failure| {
            match failure {
                EvalFailure::Budget => RevisionClassificationError::BoundExhaustion(
                    "witness replay exhausted the admitted step bound".into(),
                ),
                EvalFailure::Internal(detail) => RevisionClassificationError::InvalidInput(detail),
            }
        })?;
    let (premise, conclusion) = match (
        witness.premise_side.as_str(),
        witness.conclusion_side.as_str(),
    ) {
        ("new", "old") => (
            side_truths(new_side, &new_assumptions),
            side_truths(old_side, &old_assumptions),
        ),
        ("old", "new") => (
            side_truths(old_side, &old_assumptions),
            side_truths(new_side, &new_assumptions),
        ),
        _ => {
            return Err(RevisionClassificationError::InvalidInput(
                "witness names an unknown premise or conclusion side".into(),
            ))
        }
    };
    if premise != witness.premise || conclusion != witness.conclusion {
        return Err(RevisionClassificationError::InvalidInput(
            "witness truth annotations do not replay against the declared revisions".into(),
        ));
    }
    let distinguishing = premise.obligation_holds && !conclusion.obligation_holds;
    Ok(RevisionWitnessReplay {
        premise,
        conclusion,
        distinguishing,
    })
}
