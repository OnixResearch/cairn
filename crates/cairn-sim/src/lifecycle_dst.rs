//! Suite 1: Multi-Agent Concurrent Change Lifecycle & DAG DST.
//!
//! Simulates 3–5 concurrent agents creating changes, declaring `depends_on` and
//! `external_depends_on`, progressing tasks, racing `sync` and `archive`,
//! injecting out-of-order arrivals and simulated crash/restarts, and checking
//! DAG acyclicity, blocked-archive/sync rejection, and canonical graph digest
//! determinism across `100+` seeds plus explicit negative invariant oracles.

use std::collections::{BTreeMap, BTreeSet};

use cairn_core::{
    build_archive_plan_with_dependency_blockers, build_change_dependency_graph,
    build_sync_plan_with_dependency_blockers, change_metadata_with_dependencies,
    dependency_blockers_for_change, next_ready_change, plan_change_dependency_edit,
    render_change_dependency_graph_dot, render_change_dependency_graph_mermaid,
    validate_external_dependency_ref, ChangeDependencyEditAction, ChangeDependencyGraph,
    ChangeMetadata, ChangeStatus, TaskCounts, DEPENDENCY_ISSUE_CYCLE,
};
use serde::{Deserialize, Serialize};

use crate::error::SimError;
use crate::rng::SimRng;

/// Default seed count for the lifecycle DST sweep.
pub const DEFAULT_LIFECYCLE_SEEDS: u64 = 128;

/// Serializable snapshot of a simulated multi-agent change lifecycle world.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleWorldSnapshot {
    pub active: BTreeMap<String, SimChangeRecord>,
    pub archived: BTreeSet<String>,
    pub next_change_seq: usize,
}

/// Serializable representation of a simulated active change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimChangeRecord {
    pub name: String,
    pub owner_agent: usize,
    pub has_proposal: bool,
    pub has_design: bool,
    pub has_tasks: bool,
    pub has_delta_spec: bool,
    pub todo: usize,
    pub in_progress: usize,
    pub done: usize,
    pub unmarked: usize,
    pub depends_on: Vec<String>,
    pub external_depends_on: Vec<String>,
    pub synced: bool,
}

impl SimChangeRecord {
    fn to_change_status(&self) -> ChangeStatus {
        let delta_specs = if self.has_delta_spec {
            vec![format!(
                ".cairn/changes/{}/specs/{}/spec.md",
                self.name, self.name
            )]
        } else {
            Vec::new()
        };
        let total = self
            .done
            .saturating_add(self.in_progress)
            .saturating_add(self.todo)
            .saturating_add(self.unmarked);
        let task_counts = if self.has_tasks {
            Some(TaskCounts {
                total,
                done: self.done,
                in_progress: self.in_progress,
                todo: self.todo,
                unmarked: self.unmarked,
            })
        } else {
            None
        };
        ChangeStatus {
            name: self.name.clone(),
            path: format!(".cairn/changes/{}", self.name),
            has_proposal: self.has_proposal,
            has_design: self.has_design,
            has_tasks: self.has_tasks,
            delta_specs,
            executable_contracts: Vec::new(),
            task_counts,
            metadata: ChangeMetadata {
                groups: vec![String::from("current")],
                target_date: None,
                status: Some(String::from("current")),
                depends_on: self.depends_on.clone(),
                external_depends_on: self.external_depends_on.clone(),
                cross_repo_dependencies: Vec::new(),
            },
            metadata_issues: Vec::new(),
        }
    }

    const fn is_task_complete(&self) -> bool {
        self.has_proposal
            && self.has_tasks
            && self.has_delta_spec
            && self.todo == 0
            && self.in_progress == 0
            && self.unmarked == 0
    }
}

/// Telemetry summary produced by a single seeded lifecycle simulation run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleRunSummary {
    pub seed: u64,
    pub repro: String,
    pub agent_count: usize,
    pub steps_executed: usize,
    pub changes_created: usize,
    pub changes_archived: usize,
    pub invalid_dependency_edits_rejected: usize,
    pub blocked_archive_races_caught: usize,
    pub crash_restarts_replayed: usize,
    pub final_graph_digest: String,
}

impl LifecycleWorldSnapshot {
    fn new() -> Self {
        Self {
            active: BTreeMap::new(),
            archived: BTreeSet::new(),
            next_change_seq: 0,
        }
    }

    fn active_statuses(&self) -> Vec<ChangeStatus> {
        self.active
            .values()
            .map(SimChangeRecord::to_change_status)
            .collect()
    }

    fn archived_names(&self) -> Vec<String> {
        self.archived.iter().cloned().collect()
    }
}

/// Computes a canonical BLAKE3 digest over a [`ChangeDependencyGraph`] and its
/// deterministic Mermaid and DOT projections.
#[must_use]
pub fn graph_canonical_digest(graph: &ChangeDependencyGraph) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"cairn-sim.lifecycle-graph.v1\0");
    hasher.update(&[u8::from(graph.valid)]);
    hasher.update(&u64::try_from(graph.nodes.len()).unwrap_or(0).to_le_bytes());
    for node in &graph.nodes {
        update_str(&mut hasher, &node.name);
        hasher.update(&[u8::from(node.dependency_ready)]);
        update_str_slice(&mut hasher, &node.dependencies);
        update_str_slice(&mut hasher, &node.external_dependencies);
        update_str_slice(&mut hasher, &node.satisfied_dependencies);
        update_str_slice(&mut hasher, &node.blocked_by);
        update_str_slice(&mut hasher, &node.blocks);
    }
    update_str_slice(&mut hasher, &graph.drain_order);
    hasher.update(&u64::try_from(graph.issues.len()).unwrap_or(0).to_le_bytes());
    for issue in &graph.issues {
        update_str(&mut hasher, &issue.change);
        update_str(&mut hasher, &issue.code);
        update_str(&mut hasher, &issue.message);
    }
    update_str(&mut hasher, &render_change_dependency_graph_mermaid(graph));
    update_str(&mut hasher, &render_change_dependency_graph_dot(graph));
    hasher.finalize().to_hex().to_string()
}

/// Verifies every lifecycle invariant on `world` at `step`.
pub fn verify_lifecycle_invariants(
    world: &LifecycleWorldSnapshot,
    repro: &str,
    step: usize,
) -> Result<String, SimError> {
    let active_statuses = world.active_statuses();
    let archived_names = world.archived_names();
    let graph = build_change_dependency_graph(&active_statuses, &archived_names);

    // Invariant 1: Zero cycle admission in active graph.
    if let Some(cycle_issue) = graph
        .issues
        .iter()
        .find(|issue| issue.code == DEPENDENCY_ISSUE_CYCLE)
    {
        return Err(SimError::CycleAdmitted {
            repro: repro.to_string(),
            step,
            detail: cycle_issue.message.clone(),
        });
    }
    if !graph.valid {
        let joined = graph
            .issues
            .iter()
            .map(|issue| format!("{}:{}", issue.change, issue.code))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(SimError::CycleAdmitted {
            repro: repro.to_string(),
            step,
            detail: format!("graph invalid with issues: {joined}"),
        });
    }
    if graph.drain_order.len() != active_statuses.len() {
        return Err(SimError::CycleAdmitted {
            repro: repro.to_string(),
            step,
            detail: format!(
                "drain_order length {} != active length {}",
                graph.drain_order.len(),
                active_statuses.len()
            ),
        });
    }

    // Invariant 2: Next-ready selection must be truly unblocked.
    let next_ready = next_ready_change(&graph);
    if let Some(ready_name) = &next_ready.ready {
        let Some(node) = graph.nodes.iter().find(|n| &n.name == ready_name) else {
            return Err(SimError::InvalidNextReady {
                repro: repro.to_string(),
                step,
                change: ready_name.clone(),
                detail: String::from("selected change not present in graph nodes"),
            });
        };
        if !node.dependency_ready || !node.blocked_by.is_empty() {
            return Err(SimError::InvalidNextReady {
                repro: repro.to_string(),
                step,
                change: ready_name.clone(),
                detail: format!("selected change has active blockers: {:?}", node.blocked_by),
            });
        }
    }

    // Invariant 3: Incomplete or blocked changes must NEVER admit archive or unblocked sync.
    for status in &active_statuses {
        let blockers = dependency_blockers_for_change(&graph, &status.name);
        let sync_plan = build_sync_plan_with_dependency_blockers(status, &blockers);
        if !blockers.is_empty() && (!sync_plan.blocked || !sync_plan.actions.is_empty()) {
            return Err(SimError::BlockedSyncAdmitted {
                repro: repro.to_string(),
                step,
                change: status.name.clone(),
                detail: format!("blockers={blockers:?} but sync_plan.blocked=false"),
            });
        }

        let archive_plan = build_archive_plan_with_dependency_blockers(status, &blockers);
        let record = world.active.get(&status.name);
        let must_block = !blockers.is_empty() || record.is_none_or(|rec| !rec.is_task_complete());
        if must_block && (!archive_plan.blocked || !archive_plan.actions.is_empty()) {
            return Err(SimError::PrematureArchiveAdmitted {
                repro: repro.to_string(),
                step,
                change: status.name.clone(),
                detail: format!(
                    "expected archive blocked (blockers={blockers:?}), got blocked={}",
                    archive_plan.blocked
                ),
            });
        }
    }

    // Invariant 4: Order-independence under reversed input arrival order.
    let mut reversed_active = active_statuses;
    reversed_active.reverse();
    let mut reversed_archived = archived_names;
    reversed_archived.reverse();
    let reversed_graph = build_change_dependency_graph(&reversed_active, &reversed_archived);
    let forward_digest = graph_canonical_digest(&graph);
    let reversed_digest = graph_canonical_digest(&reversed_graph);
    verify_digest_determinism(
        repro,
        "change_dependency_graph.order_invariance",
        &forward_digest,
        &reversed_digest,
    )?;

    Ok(forward_digest)
}

/// Checks whether archiving `record` given `blockers` would violate the archive-safety oracle.
pub fn verify_archive_admission_oracle(
    record: &SimChangeRecord,
    blockers: &[String],
    admitted: bool,
    repro: &str,
    step: usize,
) -> Result<(), SimError> {
    let eligible = record.is_task_complete() && blockers.is_empty();
    if admitted && !eligible {
        return Err(SimError::PrematureArchiveAdmitted {
            repro: repro.to_string(),
            step,
            change: record.name.clone(),
            detail: format!(
                "task_complete={} blockers={blockers:?} yet archive was admitted",
                record.is_task_complete()
            ),
        });
    }
    Ok(())
}

/// Verifies that two canonical digests match, returning [`SimError::DeterminismDivergence`] otherwise.
pub fn verify_digest_determinism(
    repro: &str,
    subject: &str,
    expected: &str,
    actual: &str,
) -> Result<(), SimError> {
    if expected != actual {
        return Err(SimError::DeterminismDivergence {
            repro: repro.to_string(),
            subject: subject.to_string(),
            expected: expected.to_string(),
            actual: actual.to_string(),
        });
    }
    Ok(())
}

/// Runs a single seeded multi-agent concurrent lifecycle & DAG DST scenario.
pub fn run_lifecycle_seed(seed: u64) -> Result<LifecycleRunSummary, SimError> {
    let mut rng = SimRng::from_seed(seed);
    let repro = rng.repro_token();
    let agent_count = rng.range_inclusive(3, 5);
    let total_steps = rng.range_inclusive(28, 48);

    let mut world = LifecycleWorldSnapshot::new();
    let mut changes_created: usize = 0;
    let mut changes_archived: usize = 0;
    let mut invalid_dependency_edits_rejected: usize = 0;
    let mut blocked_archive_races_caught: usize = 0;
    let mut crash_restarts_replayed: usize = 0;

    // Seed initial changes from distinct agents so DAG edges can form immediately.
    for agent_id in 0..agent_count {
        create_sim_change(&mut world, &mut rng, agent_id);
        changes_created = changes_created.saturating_add(1);
    }

    for step in 0..total_steps {
        let agent_id = rng.next_usize(agent_count);
        let op = rng.next_usize(100);

        if op < 16 && world.active.len() < 12 {
            create_sim_change(&mut world, &mut rng, agent_id);
            changes_created = changes_created.saturating_add(1);
        } else if op < 42 {
            // Attempt to add or remove a dependency (including adversarial cycle/self attempts).
            let rejected = attempt_dependency_mutation(&mut world, &mut rng);
            if rejected {
                invalid_dependency_edits_rejected =
                    invalid_dependency_edits_rejected.saturating_add(1);
            }
        } else if op < 52 {
            // Attach valid external_depends_on and test malformed external ref rejection.
            attempt_external_dependency_op(&mut world, &mut rng, &repro)?;
        } else if op < 74 {
            // Progress tasks / complete missing artifacts on a chosen active change.
            advance_random_change_progress(&mut world, &mut rng);
        } else if op < 92 {
            // Race sync & archive against active blockers and incomplete tasks.
            let (archived_now, blocked_now) =
                attempt_sync_and_archive_race(&mut world, &mut rng, &repro, step)?;
            if archived_now {
                changes_archived = changes_archived.saturating_add(1);
            }
            if blocked_now {
                blocked_archive_races_caught = blocked_archive_races_caught.saturating_add(1);
            }
        } else {
            // Simulated crash / restart: serialize snapshot, reload fresh, assert exact digest.
            let pre_digest = verify_lifecycle_invariants(&world, &repro, step)?;
            let persisted = serde_json::to_string(&world)?;
            world = serde_json::from_str(&persisted)?;
            let post_digest = verify_lifecycle_invariants(&world, &repro, step)?;
            verify_digest_determinism(
                &repro,
                "crash_restart_graph_digest",
                &pre_digest,
                &post_digest,
            )?;
            crash_restarts_replayed = crash_restarts_replayed.saturating_add(1);
        }

        verify_lifecycle_invariants(&world, &repro, step)?;
    }

    let final_graph_digest = verify_lifecycle_invariants(&world, &repro, total_steps)?;

    Ok(LifecycleRunSummary {
        seed,
        repro,
        agent_count,
        steps_executed: total_steps,
        changes_created,
        changes_archived,
        invalid_dependency_edits_rejected,
        blocked_archive_races_caught,
        crash_restarts_replayed,
        final_graph_digest,
    })
}

/// Runs `seed_count` consecutive lifecycle DST seeds and verifies exact replay determinism
/// for every seed.
pub fn run_lifecycle_sweep(seed_count: u64) -> Result<Vec<LifecycleRunSummary>, SimError> {
    let mut summaries = Vec::with_capacity(usize::try_from(seed_count).unwrap_or(0));
    for seed in 1..=seed_count {
        let first = run_lifecycle_seed(seed)?;
        let second = run_lifecycle_seed(seed)?;
        verify_digest_determinism(
            &first.repro,
            "lifecycle_seed_replay",
            &first.final_graph_digest,
            &second.final_graph_digest,
        )?;
        summaries.push(first);
    }
    Ok(summaries)
}

/// Negative oracle proof: intentionally injecting a dependency cycle MUST trigger
/// [`SimError::CycleAdmitted`].
pub fn verify_negative_cycle_oracle() -> Result<(), SimError> {
    let mut world = LifecycleWorldSnapshot::new();
    let rec_a = SimChangeRecord {
        name: String::from("corrupt-alpha"),
        owner_agent: 0,
        has_proposal: true,
        has_design: true,
        has_tasks: true,
        has_delta_spec: true,
        todo: 0,
        in_progress: 0,
        done: 1,
        unmarked: 0,
        depends_on: vec![String::from("corrupt-beta")],
        external_depends_on: Vec::new(),
        synced: false,
    };
    let rec_b = SimChangeRecord {
        name: String::from("corrupt-beta"),
        owner_agent: 1,
        has_proposal: true,
        has_design: true,
        has_tasks: true,
        has_delta_spec: true,
        todo: 0,
        in_progress: 0,
        done: 1,
        unmarked: 0,
        depends_on: vec![String::from("corrupt-alpha")],
        external_depends_on: Vec::new(),
        synced: false,
    };
    world.active.insert(rec_a.name.clone(), rec_a);
    world.active.insert(rec_b.name.clone(), rec_b);

    match verify_lifecycle_invariants(&world, "negative-oracle:cycle", 0) {
        Err(SimError::CycleAdmitted { .. }) => Ok(()),
        Ok(_) | Err(_) => Err(SimError::NegativeOracleDidNotFire {
            oracle: "cycle_admission",
        }),
    }
}

/// Negative oracle proof: admitting archive on an incomplete or dependency-blocked
/// change MUST trigger [`SimError::PrematureArchiveAdmitted`].
pub fn verify_negative_premature_archive_oracle() -> Result<(), SimError> {
    let incomplete = SimChangeRecord {
        name: String::from("incomplete-chg"),
        owner_agent: 0,
        has_proposal: true,
        has_design: true,
        has_tasks: true,
        has_delta_spec: true,
        todo: 2,
        in_progress: 0,
        done: 1,
        unmarked: 0,
        depends_on: Vec::new(),
        external_depends_on: Vec::new(),
        synced: false,
    };
    let caught_incomplete = matches!(
        verify_archive_admission_oracle(&incomplete, &[], true, "negative-oracle:incomplete", 0),
        Err(SimError::PrematureArchiveAdmitted { .. })
    );
    if !caught_incomplete {
        return Err(SimError::NegativeOracleDidNotFire {
            oracle: "premature_archive_incomplete",
        });
    }

    let complete_but_blocked = SimChangeRecord {
        todo: 0,
        ..incomplete
    };
    let blockers = vec![String::from("incomplete-chg: unsatisfied dependency")];
    let caught_blocked = matches!(
        verify_archive_admission_oracle(
            &complete_but_blocked,
            &blockers,
            true,
            "negative-oracle:blocked",
            0
        ),
        Err(SimError::PrematureArchiveAdmitted { .. })
    );
    if !caught_blocked {
        return Err(SimError::NegativeOracleDidNotFire {
            oracle: "premature_archive_blocked",
        });
    }
    Ok(())
}

/// Negative oracle proof: diverging replay digests MUST trigger [`SimError::DeterminismDivergence`].
pub fn verify_negative_determinism_oracle() -> Result<(), SimError> {
    let mut rng = SimRng::from_seed(0xdead_beef);
    let original = rng.next_blake3_hex("determinism-oracle");
    let corrupted = rng.flip_hex_nibble(&original);
    match verify_digest_determinism(
        "negative-oracle:determinism",
        "digest",
        &original,
        &corrupted,
    ) {
        Err(SimError::DeterminismDivergence { .. }) => Ok(()),
        Ok(_) | Err(_) => Err(SimError::NegativeOracleDidNotFire {
            oracle: "determinism_divergence",
        }),
    }
}

fn create_sim_change(world: &mut LifecycleWorldSnapshot, rng: &mut SimRng, agent_id: usize) {
    let seq = world.next_change_seq;
    world.next_change_seq = world.next_change_seq.saturating_add(1);
    let name = format!("agent-{agent_id}-chg-{seq:03}");
    let todo = rng.range_inclusive(1, 3);
    let record = SimChangeRecord {
        name: name.clone(),
        owner_agent: agent_id,
        has_proposal: true,
        has_design: rng.chance(3, 4),
        has_tasks: true,
        has_delta_spec: rng.chance(4, 5),
        todo,
        in_progress: usize::from(rng.chance(1, 3)),
        done: 0,
        unmarked: 0,
        depends_on: Vec::new(),
        external_depends_on: Vec::new(),
        synced: false,
    };
    world.active.insert(name, record);
}

fn attempt_dependency_mutation(world: &mut LifecycleWorldSnapshot, rng: &mut SimRng) -> bool {
    let active_names: Vec<String> = world.active.keys().cloned().collect();
    if active_names.is_empty() {
        return false;
    }

    let target_name = active_names[rng.next_usize(active_names.len())].clone();
    let mut candidate_pool = active_names;
    candidate_pool.extend(world.archived.iter().cloned());
    // Occasionally inject an unknown dependency name to exercise rejection.
    if rng.chance(1, 10) {
        candidate_pool.push(String::from("nonexistent-change-id"));
    }
    rng.shuffle(&mut candidate_pool);
    let dep_name = candidate_pool[0].clone();

    let mut statuses = world.active_statuses();
    rng.shuffle(&mut statuses);
    let archived = world.archived_names();

    let action = if rng.chance(3, 4) {
        ChangeDependencyEditAction::Add
    } else {
        ChangeDependencyEditAction::Remove
    };

    let plan = plan_change_dependency_edit(&statuses, &archived, &target_name, &dep_name, action);
    if plan.valid {
        if let Some(record) = world.active.get_mut(&target_name) {
            let status = record.to_change_status();
            let updated_meta = change_metadata_with_dependencies(&status, plan.after);
            record.depends_on = updated_meta.depends_on;
        }
        false
    } else {
        !plan.issues.is_empty()
    }
}

fn attempt_external_dependency_op(
    world: &mut LifecycleWorldSnapshot,
    rng: &mut SimRng,
    repro: &str,
) -> Result<(), SimError> {
    let active_names: Vec<String> = world.active.keys().cloned().collect();
    if active_names.is_empty() {
        return Ok(());
    }
    let target = &active_names[rng.next_usize(active_names.len())];
    let repo_idx = rng.next_usize(4);
    let ext_idx = rng.next_usize(6);
    let valid_ref = format!("onix/repo-{repo_idx}:ext-change-{ext_idx}");
    if let Err(err) = validate_external_dependency_ref(&valid_ref) {
        return Err(SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "external_dependency_ref",
            detail: err,
        });
    }
    if let Some(record) = world.active.get_mut(target) {
        if !record.external_depends_on.contains(&valid_ref) {
            record.external_depends_on.push(valid_ref);
            record.external_depends_on.sort();
        }
    }

    // Exercise malformed external reference rejection fail-closed.
    let malformed_refs = [
        "",
        "missing-colon/repo",
        "bad/repo/extra:chg",
        "onix/repo:a:b",
    ];
    let bad = malformed_refs[rng.next_usize(malformed_refs.len())];
    if validate_external_dependency_ref(bad).is_ok() {
        return Err(SimError::ForgeryAccepted {
            repro: repro.to_string(),
            target: "external_dependency_ref",
            mutation: format!("malformed:{bad}"),
        });
    }
    Ok(())
}

fn advance_random_change_progress(world: &mut LifecycleWorldSnapshot, rng: &mut SimRng) {
    let active_names: Vec<String> = world.active.keys().cloned().collect();
    if active_names.is_empty() {
        return;
    }
    let target = &active_names[rng.next_usize(active_names.len())];
    if let Some(record) = world.active.get_mut(target) {
        if !record.has_delta_spec {
            record.has_delta_spec = true;
        } else if record.todo > 0 {
            record.todo -= 1;
            record.in_progress = record.in_progress.saturating_add(1);
        } else if record.in_progress > 0 {
            record.in_progress -= 1;
            record.done = record.done.saturating_add(1);
        } else if record.unmarked > 0 {
            record.unmarked -= 1;
            record.done = record.done.saturating_add(1);
        }
    }
}

fn attempt_sync_and_archive_race(
    world: &mut LifecycleWorldSnapshot,
    rng: &mut SimRng,
    repro: &str,
    step: usize,
) -> Result<(bool, bool), SimError> {
    let active_names: Vec<String> = world.active.keys().cloned().collect();
    if active_names.is_empty() {
        return Ok((false, false));
    }

    let mut statuses = world.active_statuses();
    rng.shuffle(&mut statuses);
    let archived = world.archived_names();
    let graph = build_change_dependency_graph(&statuses, &archived);

    let target = active_names[rng.next_usize(active_names.len())].clone();
    let Some(record) = world.active.get(&target).cloned() else {
        return Ok((false, false));
    };
    let status = record.to_change_status();
    let blockers = dependency_blockers_for_change(&graph, &target);

    let sync_plan = build_sync_plan_with_dependency_blockers(&status, &blockers);
    if !sync_plan.blocked {
        if let Some(mut_rec) = world.active.get_mut(&target) {
            mut_rec.synced = true;
        }
    }

    let archive_plan = build_archive_plan_with_dependency_blockers(&status, &blockers);
    let admitted = !archive_plan.blocked;
    verify_archive_admission_oracle(&record, &blockers, admitted, repro, step)?;

    if admitted {
        world.active.remove(&target);
        world.archived.insert(target);
        Ok((true, false))
    } else {
        Ok((false, true))
    }
}

fn update_str(hasher: &mut blake3::Hasher, value: &str) {
    hasher.update(&u64::try_from(value.len()).unwrap_or(0).to_le_bytes());
    hasher.update(value.as_bytes());
}

fn update_str_slice(hasher: &mut blake3::Hasher, values: &[String]) {
    hasher.update(&u64::try_from(values.len()).unwrap_or(0).to_le_bytes());
    for value in values {
        update_str(hasher, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dst_lifecycle_multi_agent_128_seeds() -> Result<(), SimError> {
        let summaries = run_lifecycle_sweep(DEFAULT_LIFECYCLE_SEEDS)?;
        assert_eq!(summaries.len(), 128);
        let total_rejected: usize = summaries
            .iter()
            .map(|s| s.invalid_dependency_edits_rejected)
            .sum();
        let total_blocked_races: usize = summaries
            .iter()
            .map(|s| s.blocked_archive_races_caught)
            .sum();
        let total_archived: usize = summaries.iter().map(|s| s.changes_archived).sum();
        let total_restarts: usize = summaries.iter().map(|s| s.crash_restarts_replayed).sum();
        assert!(
            total_rejected > 0,
            "must exercise dependency cycle/self rejection"
        );
        assert!(
            total_blocked_races > 0,
            "must exercise blocked archive races"
        );
        assert!(
            total_archived > 0,
            "must exercise valid completions & archives"
        );
        assert!(total_restarts > 0, "must exercise crash/restart replays");
        Ok(())
    }

    #[test]
    fn negative_oracles_fire_on_corrupted_lifecycle_invariants() -> Result<(), SimError> {
        verify_negative_cycle_oracle()?;
        verify_negative_premature_archive_oracle()?;
        verify_negative_determinism_oracle()?;
        Ok(())
    }
}
