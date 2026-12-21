use std::collections::BTreeMap;

use super::super::typed_requirement_contracts::{
    FiniteDomain, FiniteExpr, FiniteTerm, FiniteValue, ObservableMapping, ObservableRow,
    SemanticProfile,
};
use super::types::*;

type Tables = BTreeMap<String, BTreeMap<Vec<FiniteValue>, FiniteValue>>;

fn cartesian(
    arguments: &[(String, Vec<String>)],
    max_worlds: u64,
) -> Result<Vec<Vec<FiniteValue>>, String> {
    let mut out: Vec<Vec<FiniteValue>> = vec![Vec::new()];
    for (domain, values) in arguments {
        let next_len = (out.len() as u64)
            .checked_mul(values.len() as u64)
            .ok_or_else(|| "bound: observable argument tuple count overflow".to_string())?;
        if next_len > max_worlds {
            return Err("bound: observable argument tuple count".into());
        }
        let next_cap = usize::try_from(next_len)
            .map_err(|_| "bound: observable argument tuple count overflow".to_string())?;
        let mut next = Vec::with_capacity(next_cap);
        for prefix in &out {
            for value in values {
                let mut tuple = prefix.clone();
                tuple.push(FiniteValue {
                    domain: domain.clone(),
                    value: value.clone(),
                });
                next.push(tuple);
            }
        }
        out = next;
    }
    Ok(out)
}

struct Universe {
    names: Vec<String>,
    tuples: BTreeMap<String, Vec<Vec<FiniteValue>>>,
    results: BTreeMap<String, Vec<String>>,
    result_domains: BTreeMap<String, String>,
    worlds: u64,
}

fn build_universe(
    domains: &BTreeMap<String, FiniteDomain>,
    observables: &BTreeMap<String, ObservableMapping>,
    max_domain_values: usize,
    max_worlds: u64,
) -> Result<Universe, String> {
    let mut names: Vec<String> = observables.keys().cloned().collect();
    names.sort();
    let mut tuples = BTreeMap::new();
    let mut results = BTreeMap::new();
    let mut result_domains = BTreeMap::new();
    let mut worlds: u64 = 1;
    for name in &names {
        let mapping = &observables[name];
        let mut arguments = Vec::new();
        for argument in &mapping.arguments {
            let domain = domains
                .get(argument)
                .ok_or_else(|| format!("unsupported: unknown argument domain {argument}"))?;
            if domain.values.is_empty() || domain.values.len() > max_domain_values {
                return Err("bound: observable argument domain".into());
            }
            let mut values = domain.values.clone();
            values.sort();
            values.dedup();
            arguments.push((argument.clone(), values));
        }
        let result_domain = domains
            .get(&mapping.result)
            .ok_or_else(|| format!("unsupported: unknown result domain {}", mapping.result))?;
        if result_domain.values.is_empty() || result_domain.values.len() > max_domain_values {
            return Err("bound: observable result domain".into());
        }
        let mut result_values = result_domain.values.clone();
        result_values.sort();
        result_values.dedup();
        let tuple_list = cartesian(&arguments, max_worlds)?;
        let tuple_count = tuple_list.len() as u64;
        let result_count = result_values.len() as u64;
        let table_worlds = if tuple_count == 0 || result_count == 1 {
            1
        } else {
            let mut product = 1u64;
            let mut exponent = tuple_count;
            while exponent > 0 {
                product = product
                    .checked_mul(result_count)
                    .ok_or_else(|| "bound: observable world count overflow".to_string())?;
                if product > max_worlds {
                    return Err("bound: observable world count".into());
                }
                exponent -= 1;
            }
            product
        };
        worlds = worlds
            .checked_mul(table_worlds)
            .ok_or_else(|| "bound: world count overflow".to_string())?;
        if worlds > max_worlds {
            return Err("bound: world count".into());
        }
        tuples.insert(name.clone(), tuple_list);
        results.insert(name.clone(), result_values);
        result_domains.insert(name.clone(), mapping.result.clone());
    }
    Ok(Universe {
        names,
        tuples,
        results,
        result_domains,
        worlds,
    })
}

struct TypeCheckCtx<'a> {
    domains: &'a BTreeMap<String, FiniteDomain>,
    observables: &'a BTreeMap<String, ObservableMapping>,
    scope: BTreeMap<String, String>,
    profile: &'a SemanticProfile,
    max_depth: usize,
    nodes: usize,
}

fn type_check_term(
    ctx: &mut TypeCheckCtx<'_>,
    term: &FiniteTerm,
    depth: usize,
) -> Result<String, String> {
    ctx.nodes += 1;
    if ctx.nodes > ctx.profile.max_nodes {
        return Err("bound: finite term node count".into());
    }
    if depth > ctx.max_depth {
        return Err("bound: finite term depth".into());
    }
    match term {
        FiniteTerm::Literal { value } => {
            let domain = ctx
                .domains
                .get(&value.domain)
                .ok_or_else(|| format!("unsupported: unknown literal domain {}", value.domain))?;
            if !domain.values.contains(&value.value) {
                return Err(format!(
                    "ill_typed: literal {} is absent from domain {}",
                    value.value, value.domain
                ));
            }
            Ok(value.domain.clone())
        }
        FiniteTerm::Variable { name } => ctx
            .scope
            .get(name)
            .cloned()
            .ok_or_else(|| format!("ill_typed: unbound variable {name}")),
        FiniteTerm::Observable { mapping, arguments } => {
            let declared = ctx
                .observables
                .get(mapping)
                .ok_or_else(|| format!("unsupported: unknown observable {mapping}"))?;
            if declared.arguments.len() != arguments.len() {
                return Err(format!("ill_typed: observable {mapping} arity mismatch"));
            }
            for (position, argument) in arguments.iter().enumerate() {
                let argument_domain = type_check_term(ctx, argument, depth + 1)?;
                if argument_domain != declared.arguments[position] {
                    return Err(format!(
                        "ill_typed: observable {mapping} argument {position} domain mismatch"
                    ));
                }
            }
            if !ctx.domains.contains_key(&declared.result) {
                return Err(format!(
                    "unsupported: observable {mapping} result domain {}",
                    declared.result
                ));
            }
            Ok(declared.result.clone())
        }
        FiniteTerm::Unsupported { construct } => {
            Err(format!("unsupported: term construct {construct}"))
        }
    }
}

fn type_check_expr(
    ctx: &mut TypeCheckCtx<'_>,
    expression: &FiniteExpr,
    depth: usize,
) -> Result<String, String> {
    ctx.nodes += 1;
    if ctx.nodes > ctx.profile.max_nodes {
        return Err("bound: finite expression node count".into());
    }
    if depth > ctx.max_depth {
        return Err("bound: finite expression depth".into());
    }
    match expression {
        FiniteExpr::Bool { .. } => Ok("bool".into()),
        FiniteExpr::Equal { left, right } => {
            let left_domain = type_check_term(ctx, left, depth + 1)?;
            let right_domain = type_check_term(ctx, right, depth + 1)?;
            if left_domain != right_domain {
                return Err(format!(
                    "ill_typed: equality compares {left_domain} with {right_domain}"
                ));
            }
            Ok("bool".into())
        }
        FiniteExpr::Member { term, values } => {
            let term_domain = type_check_term(ctx, term, depth + 1)?;
            for value in values {
                if value.domain != term_domain {
                    return Err(format!(
                        "ill_typed: membership value {} uses domain {} not {term_domain}",
                        value.value, value.domain
                    ));
                }
                let domain = ctx
                    .domains
                    .get(&value.domain)
                    .ok_or_else(|| format!("unsupported: membership domain {}", value.domain))?;
                if !domain.values.contains(&value.value) {
                    return Err(format!(
                        "ill_typed: membership value {} is absent from domain {}",
                        value.value, value.domain
                    ));
                }
            }
            Ok("bool".into())
        }
        FiniteExpr::Not { expression } => {
            let domain = type_check_expr(ctx, expression, depth + 1)?;
            if domain != "bool" {
                return Err("ill_typed: negation of a non-boolean expression".into());
            }
            Ok("bool".into())
        }
        FiniteExpr::And { expressions } | FiniteExpr::Or { expressions } => {
            for expression in expressions {
                let domain = type_check_expr(ctx, expression, depth + 1)?;
                if domain != "bool" {
                    return Err(
                        "ill_typed: conjunction or disjunction of a non-boolean expression".into(),
                    );
                }
            }
            Ok("bool".into())
        }
        FiniteExpr::Implies {
            premise,
            conclusion,
        } => {
            for expression in [premise, conclusion] {
                let domain = type_check_expr(ctx, expression, depth + 1)?;
                if domain != "bool" {
                    return Err("ill_typed: implication of a non-boolean expression".into());
                }
            }
            Ok("bool".into())
        }
        FiniteExpr::Forall {
            variable,
            domain,
            expression,
        }
        | FiniteExpr::Exists {
            variable,
            domain,
            expression,
        } => {
            if !ctx.domains.contains_key(domain) {
                return Err(format!("unsupported: unknown quantifier domain {domain}"));
            }
            let previous = ctx.scope.insert(variable.clone(), domain.clone());
            let result = type_check_expr(ctx, expression, depth + 1);
            match previous {
                Some(value) => {
                    ctx.scope.insert(variable.clone(), value);
                }
                None => {
                    ctx.scope.remove(variable);
                }
            }
            let child = result?;
            if child != "bool" {
                return Err("ill_typed: quantified body is not boolean".into());
            }
            Ok("bool".into())
        }
        FiniteExpr::Unsupported { construct } => {
            Err(format!("unsupported: expression construct {construct}"))
        }
    }
}

fn type_check_finite(
    expression: &FiniteExpr,
    domains: &BTreeMap<String, FiniteDomain>,
    observables: &BTreeMap<String, ObservableMapping>,
    profile: &SemanticProfile,
    max_depth: usize,
) -> Result<(), String> {
    let mut ctx = TypeCheckCtx {
        domains,
        observables,
        scope: BTreeMap::new(),
        profile,
        max_depth,
        nodes: 0,
    };
    let domain = type_check_expr(&mut ctx, expression, 0)?;
    if domain != "bool" {
        return Err("ill_typed: a finite obligation must be boolean".into());
    }
    Ok(())
}

fn eval_term(
    term: &FiniteTerm,
    tables: &Tables,
    scope: &BTreeMap<String, FiniteValue>,
) -> Result<FiniteValue, String> {
    match term {
        FiniteTerm::Literal { value } => Ok(value.clone()),
        FiniteTerm::Variable { name } => scope
            .get(name)
            .cloned()
            .ok_or_else(|| format!("ill_typed: unbound variable {name}")),
        FiniteTerm::Observable { mapping, arguments } => {
            let mut values = Vec::with_capacity(arguments.len());
            for argument in arguments {
                values.push(eval_term(argument, tables, scope)?);
            }
            let table = tables
                .get(mapping)
                .ok_or_else(|| format!("missing_observation: {mapping}"))?;
            table
                .get(&values)
                .cloned()
                .ok_or_else(|| format!("missing_observation: {mapping} argument tuple"))
        }
        FiniteTerm::Unsupported { construct } => {
            Err(format!("unsupported: term construct {construct}"))
        }
    }
}

fn eval_expr(
    expression: &FiniteExpr,
    tables: &Tables,
    domains: &BTreeMap<String, FiniteDomain>,
    scope: &mut BTreeMap<String, FiniteValue>,
) -> Result<bool, String> {
    match expression {
        FiniteExpr::Bool { value } => Ok(*value),
        FiniteExpr::Equal { left, right } => {
            let left = eval_term(left, tables, scope)?;
            let right = eval_term(right, tables, scope)?;
            Ok(left == right)
        }
        FiniteExpr::Member { term, values } => {
            let value = eval_term(term, tables, scope)?;
            Ok(values.contains(&value))
        }
        FiniteExpr::Not { expression } => Ok(!eval_expr(expression, tables, domains, scope)?),
        FiniteExpr::And { expressions } => {
            for expression in expressions {
                if !eval_expr(expression, tables, domains, scope)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        FiniteExpr::Or { expressions } => {
            for expression in expressions {
                if eval_expr(expression, tables, domains, scope)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        FiniteExpr::Implies {
            premise,
            conclusion,
        } => {
            if !eval_expr(premise, tables, domains, scope)? {
                return Ok(true);
            }
            eval_expr(conclusion, tables, domains, scope)
        }
        FiniteExpr::Forall {
            variable,
            domain,
            expression,
        } => {
            let values = domains
                .get(domain)
                .ok_or_else(|| format!("unsupported: unknown quantifier domain {domain}"))?
                .values
                .clone();
            let mut result = true;
            for value in values {
                let previous = scope.insert(
                    variable.clone(),
                    FiniteValue {
                        domain: domain.clone(),
                        value,
                    },
                );
                let child = eval_expr(expression, tables, domains, scope);
                match previous {
                    Some(value) => {
                        scope.insert(variable.clone(), value);
                    }
                    None => {
                        scope.remove(variable);
                    }
                }
                if !child? {
                    result = false;
                    break;
                }
            }
            Ok(result)
        }
        FiniteExpr::Exists {
            variable,
            domain,
            expression,
        } => {
            let values = domains
                .get(domain)
                .ok_or_else(|| format!("unsupported: unknown quantifier domain {domain}"))?
                .values
                .clone();
            let mut result = false;
            for value in values {
                let previous = scope.insert(
                    variable.clone(),
                    FiniteValue {
                        domain: domain.clone(),
                        value,
                    },
                );
                let child = eval_expr(expression, tables, domains, scope);
                match previous {
                    Some(value) => {
                        scope.insert(variable.clone(), value);
                    }
                    None => {
                        scope.remove(variable);
                    }
                }
                if child? {
                    result = true;
                    break;
                }
            }
            Ok(result)
        }
        FiniteExpr::Unsupported { construct } => {
            Err(format!("unsupported: expression construct {construct}"))
        }
    }
}

fn witness_from(tables: &Tables) -> FiniteWitness {
    let mut observables = BTreeMap::new();
    for (name, rows) in tables {
        let mut list: Vec<ObservableRow> = rows
            .iter()
            .map(|(arguments, value)| ObservableRow {
                arguments: arguments.clone(),
                value: value.clone(),
            })
            .collect();
        list.sort_by(|left, right| left.arguments.cmp(&right.arguments));
        observables.insert(name.clone(), list);
    }
    FiniteWitness { observables }
}

struct Exploration<'a> {
    universe: &'a Universe,
    domains: &'a BTreeMap<String, FiniteDomain>,
    previous: &'a FiniteExpr,
    current: &'a FiniteExpr,
    predicate: &'a FiniteExpr,
    max_steps: u64,
    evaluations: u64,
    worlds_examined: u64,
    previous_ok: bool,
    current_ok: bool,
    witness: Option<FiniteWitness>,
    stopped: bool,
    problem: Option<String>,
}

impl Exploration<'_> {
    fn run(&mut self) -> Result<(), String> {
        let mut tables = BTreeMap::new();
        self.assign_observable(0, &mut tables)
    }

    fn assign_observable(&mut self, index: usize, tables: &mut Tables) -> Result<(), String> {
        if self.stopped {
            return Ok(());
        }
        if index == self.universe.names.len() {
            return self.observe(tables);
        }
        let name = self.universe.names[index].clone();
        self.assign_tuple(&name, 0, tables, index)
    }

    fn assign_tuple(
        &mut self,
        name: &str,
        tuple_index: usize,
        tables: &mut Tables,
        observable_index: usize,
    ) -> Result<(), String> {
        if self.stopped {
            return Ok(());
        }
        let tuples = self.universe.tuples.get(name).cloned().unwrap_or_default();
        let results = self.universe.results.get(name).cloned().unwrap_or_default();
        if tuple_index == tuples.len() {
            return self.assign_observable(observable_index + 1, tables);
        }
        let tuple = tuples[tuple_index].clone();
        let result_domain = self.result_domain(name);
        for result in &results {
            tables.entry(name.to_owned()).or_default().insert(
                tuple.clone(),
                FiniteValue {
                    domain: result_domain.clone(),
                    value: result.clone(),
                },
            );
            self.assign_tuple(name, tuple_index + 1, tables, observable_index)?;
            if self.stopped {
                return Ok(());
            }
        }
        Ok(())
    }

    fn result_domain(&self, name: &str) -> String {
        self.universe
            .result_domains
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    fn observe(&mut self, tables: &Tables) -> Result<(), String> {
        self.evaluations = self.evaluations.saturating_add(3);
        if self.evaluations > self.max_steps {
            return Err("bound: finite exploration evaluation steps".into());
        }
        self.worlds_examined = self.worlds_examined.saturating_add(1);
        let mut predicate_scope = BTreeMap::new();
        let predicate_holds =
            match eval_expr(self.predicate, tables, self.domains, &mut predicate_scope) {
                Ok(value) => value,
                Err(error) => {
                    self.problem = Some(error);
                    self.stopped = true;
                    return Ok(());
                }
            };
        if predicate_holds {
            return Ok(());
        }
        let mut previous_scope = BTreeMap::new();
        let previous_holds =
            match eval_expr(self.previous, tables, self.domains, &mut previous_scope) {
                Ok(value) => value,
                Err(error) => {
                    self.problem = Some(error);
                    self.stopped = true;
                    return Ok(());
                }
            };
        if previous_holds {
            self.previous_ok = false;
        }
        let mut current_scope = BTreeMap::new();
        let current_holds = match eval_expr(self.current, tables, self.domains, &mut current_scope)
        {
            Ok(value) => value,
            Err(error) => {
                self.problem = Some(error);
                self.stopped = true;
                return Ok(());
            }
        };
        if current_holds {
            self.current_ok = false;
            if self.witness.is_none() {
                self.witness = Some(witness_from(tables));
            }
        }
        if !self.previous_ok && !self.current_ok {
            self.stopped = true;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Interaction derivation
// ---------------------------------------------------------------------------

pub(super) enum CheckOutcome {
    Check(Box<FiniteCheck>),
    Unavailable(String),
    Unsupported(String),
    Bound(String),
}

// r[impl cairn.concurrent_footprints.bounds]
pub(super) fn finite_guarantee_check(
    policy: &FootprintPolicy,
    profile: &SemanticProfile,
    admitted: &AdmittedCase,
    resolved: &ResolvedAssumption,
    usage: &mut ExplorationUsage,
) -> CheckOutcome {
    let guarantee = &resolved.guarantee;
    let (Some(previous_finite), Some(current_finite), Some(predicate)) = (
        guarantee.previous_finite.as_ref(),
        guarantee.current_finite.as_ref(),
        resolved.assumption.finite_predicate.as_ref(),
    ) else {
        return CheckOutcome::Unavailable(
            "declaration does not supply finite previous, current and assumption expressions"
                .into(),
        );
    };
    let (Some(previous_requirement), Some(current_requirement)) = (
        guarantee.previous_requirement.as_ref(),
        guarantee.current_requirement.as_ref(),
    ) else {
        return CheckOutcome::Unavailable(
            "guarantee statements do not name requirement revisions".into(),
        );
    };
    if previous_requirement != current_requirement {
        return CheckOutcome::Unavailable(
            "changed guarantee statements span different requirement revisions".into(),
        );
    }
    let Some(bound) = admitted
        .footprints
        .get(&resolved.producer)
        .and_then(|footprint| footprint.requirements.get(previous_requirement))
    else {
        return CheckOutcome::Unavailable(
            "changed guarantee names a requirement outside the producer footprint".into(),
        );
    };
    let domains = &bound.contract.domains;
    let observables = &bound.contract.observables;
    let max_depth = profile.max_depth.min(policy.bounds.max_depth);
    for (label, expression) in [
        ("previous guarantee", previous_finite),
        ("current guarantee", current_finite),
        ("consumer assumption", predicate),
    ] {
        if let Err(error) = type_check_finite(expression, domains, observables, profile, max_depth)
        {
            if error.starts_with("unsupported:") || error.starts_with("ill_typed:") {
                return CheckOutcome::Unsupported(format!("{label}: {error}"));
            }
            let detail = format!("{label}: {error}");
            usage.bound_exhausted.push(detail.clone());
            return CheckOutcome::Bound(detail);
        }
    }
    let universe = match build_universe(
        domains,
        observables,
        policy.bounds.max_domain_values,
        policy.bounds.max_worlds,
    ) {
        Ok(universe) => universe,
        Err(error) => {
            if error.starts_with("unsupported:") {
                return CheckOutcome::Unsupported(error);
            }
            let detail = format!("requirement {}: {error}", bound.requirement.requirement_id);
            usage.bound_exhausted.push(detail.clone());
            return CheckOutcome::Bound(detail);
        }
    };
    usage.worlds = usage.worlds.saturating_add(universe.worlds);
    let mut exploration = Exploration {
        universe: &universe,
        domains,
        previous: previous_finite,
        current: current_finite,
        predicate,
        max_steps: policy.bounds.max_steps,
        evaluations: 0,
        worlds_examined: 0,
        previous_ok: true,
        current_ok: true,
        witness: None,
        stopped: false,
        problem: None,
    };
    let result = exploration.run();
    if let Err(error) = result {
        usage.bound_exhausted.push(format!(
            "requirement {}: {error}",
            bound.requirement.requirement_id
        ));
        return CheckOutcome::Bound(error);
    }
    if let Some(problem) = exploration.problem {
        return CheckOutcome::Unsupported(problem);
    }
    usage.evaluations = usage.evaluations.saturating_add(exploration.evaluations);
    let complete = exploration.worlds_examined == universe.worlds;
    CheckOutcome::Check(Box::new(FiniteCheck {
        requirement_id: bound.requirement.requirement_id.clone(),
        worlds: universe.worlds,
        worlds_examined: exploration.worlds_examined,
        evaluations: exploration.evaluations,
        complete,
        stopped_early: exploration.stopped,
        previous_implies_assumption: Some(exploration.previous_ok),
        current_implies_assumption: Some(exploration.current_ok),
        witness: exploration.witness,
        basis: if complete {
            "all declared finite observation worlds were examined".into()
        } else {
            "exploration stopped after both implication directions were decided by a witness".into()
        },
    }))
}
