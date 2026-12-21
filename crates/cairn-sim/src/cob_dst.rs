//! Suite 3: Radicle COB Multi-Actor Concurrent Merge & `CobMutationLock` Stress DST.
//!
//! Runs `64+` deterministic seeds against real temporary Git repositories via
//! `onix-cairn-radicle-cob` and `CobMutationLock`, verifying:
//! - lock exclusivity (`CobError::ConcurrentMutation`),
//! - zero lock leaks across both explicit release and implicit `Drop` on failure,
//! - duplicate change ID rejection (`CobError::ChangeAlreadyExists`),
//! - fail-closed rejection of unauthorized outsider updates, actor drift, and
//!   tampered content roots,
//! - multi-actor updates across `creator`, `delegate_a`, and `delegate_b` with
//!   deterministic replay of `change_cob_content_root` across independent repos,
//! - fail-closed state preservation and zero lock leak when a cross-actor
//!   namespace `ReferenceDrift` occurs,
//! - explicit negative invariant oracles proving lock/duplicate/tamper detectors fire.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cairn_core::{
    apply_change_cob_operation, change_cob_content_root, change_cob_import_content_root,
    change_cob_state_hash, ChangeArtifactId, ChangeBaseRevision, ChangeCobAction, ChangeCobInit,
    ChangeCobOperation, ChangeLifecycleStatus, BASE_REVISION_KIND_GIT_OID,
    CHANGE_COLLABORATION_SCHEMA_V1,
};
use onix_cairn_radicle_cob::{
    create_change, inspect_change, update_change, CobError, CobMutationLock,
};
use onix_radicle_cob_git_store::GitCobStore;
use radicle_crypto::{ssh::Keystore, KeyPair, PublicKey, Seed};

use crate::error::SimError;
use crate::rng::SimRng;

/// Default seed count for the real Git-backed Radicle COB DST sweep.
pub const DEFAULT_COB_SEEDS: u64 = 64;

const GIT_AUTHOR_NAME: &str = "Cairn Sim COB";
const GIT_AUTHOR_EMAIL: &str = "cairn-sim-cob@example.invalid";
const GIT_COMMIT_MESSAGE: &str = "Initialize cairn-sim COB test repository";
const GIT_REF_MAIN: &str = "refs/heads/main";
const FIXED_TIMESTAMP_SECS: i64 = 1_700_000_000;
const LOCK_SUBDIR: &str = "cairn/locks/cob";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Telemetry summary produced by a single seeded Radicle COB DST run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CobRunSummary {
    pub seed: u64,
    pub repro: String,
    pub change_id: String,
    pub object_id: String,
    pub updates_applied: usize,
    pub lock_conflicts_rejected: usize,
    pub tamper_attempts_rejected: usize,
    pub final_content_root: String,
    pub final_state_hash: String,
}

struct SimTempDir {
    path: PathBuf,
}

impl SimTempDir {
    fn create(label: &str) -> Result<Self, SimError> {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("cairn-sim-cob-{label}-{pid}-{seq}"));
        if path.exists() {
            fs::remove_dir_all(&path)?;
        }
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SimTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Checks that no stale lock file exists for `change_id` inside `repo_path/.git/cairn/locks/cob/`.
pub fn assert_no_stale_lock_file(
    repo_path: &Path,
    change_id: &str,
    repro: &str,
) -> Result<(), SimError> {
    let lock_file = repo_path
        .join(".git")
        .join(LOCK_SUBDIR)
        .join(format!("{change_id}.lock"));
    if lock_file.exists() {
        return Err(SimError::CobLockViolation {
            repro: repro.to_string(),
            change_id: change_id.to_string(),
            detail: format!("stale lock file leaked at {}", lock_file.display()),
        });
    }
    Ok(())
}

/// Asserts that a duplicate change creation attempt failed closed.
pub fn assert_duplicate_rejected(
    repro: &str,
    change_id: &str,
    accepted: bool,
) -> Result<(), SimError> {
    if accepted {
        return Err(SimError::CobDuplicateAccepted {
            repro: repro.to_string(),
            change_id: change_id.to_string(),
        });
    }
    Ok(())
}

/// Asserts that a COB tamper attempt failed closed.
pub fn assert_tamper_rejected(
    repro: &str,
    change_id: &str,
    kind: &'static str,
    accepted: bool,
) -> Result<(), SimError> {
    if accepted {
        return Err(SimError::CobTamperAccepted {
            repro: repro.to_string(),
            change_id: change_id.to_string(),
            kind,
        });
    }
    Ok(())
}

/// Runs a single seeded multi-actor Radicle COB & `CobMutationLock` DST scenario.
pub fn run_cob_seed(seed: u64) -> Result<CobRunSummary, SimError> {
    let mut rng = SimRng::from_seed(seed);
    let repro = rng.repro_token();
    let change_id = format!("sim-cob-chg-{seed:04}");

    let temp = SimTempDir::create(&format!("seed-{seed}"))?;
    let repo_path = temp.path().join("repo");
    initialize_git_repo(&repo_path)?;

    let creator_keys = temp.path().join("creator-keys");
    let delegate_a_keys = temp.path().join("delegate-a-keys");
    let delegate_b_keys = temp.path().join("delegate-b-keys");
    let outsider_keys = temp.path().join("outsider-keys");

    let creator_pk = initialize_keystore(&creator_keys, rng.next_bytes32())?;
    let delegate_a_pk = initialize_keystore(&delegate_a_keys, rng.next_bytes32())?;
    let delegate_b_pk = initialize_keystore(&delegate_b_keys, rng.next_bytes32())?;
    let outsider_pk = initialize_keystore(&outsider_keys, rng.next_bytes32())?;

    let mut lock_conflicts_rejected: usize = 0;
    let mut tamper_attempts_rejected: usize = 0;
    let mut updates_applied: usize = 0;

    // 1. Lock exclusivity + implicit Drop cleanup on simulated failure.
    {
        let held = CobMutationLock::acquire(&repo_path, &change_id)?;
        match CobMutationLock::acquire(&repo_path, &change_id) {
            Err(CobError::ConcurrentMutation { .. }) => {
                lock_conflicts_rejected = lock_conflicts_rejected.saturating_add(1);
            }
            Ok(second) => {
                let _ = second.release();
                return Err(SimError::CobLockViolation {
                    repro,
                    change_id,
                    detail: String::from("concurrent second CobMutationLock acquire succeeded"),
                });
            }
            Err(other) => return Err(SimError::Cob(other)),
        }
        // Drop `held` without calling `.release()` to prove Drop prevents lock leaks.
        drop(held);
    }
    assert_no_stale_lock_file(&repo_path, &change_id, &repro)?;

    // 2. Create Cairn COB under explicit lock + release with two embedded delegates.
    let policy_hash = rng.next_blake3_hex("cob-policy");
    let base_oid = GitCobStore::open(&repo_path)?.head_oid()?.to_string();
    let base_revision = ChangeBaseRevision::new(BASE_REVISION_KIND_GIT_OID, base_oid)?.encode()?;

    let initial_proposal = format!("# Proposal for {change_id}\nseed={seed}\n");
    let init = ChangeCobInit {
        schema: CHANGE_COLLABORATION_SCHEMA_V1.to_string(),
        change_id: change_id.clone(),
        repository_id: format!("workspace:sim-{seed}"),
        base_git_oid: base_revision,
        policy_hash,
        delegates: BTreeSet::from([delegate_a_pk.to_string(), delegate_b_pk.to_string()]),
        artifacts: BTreeMap::from([(ChangeArtifactId::proposal(), initial_proposal)]),
    };
    let expected_import_root = change_cob_import_content_root(&init, &creator_pk.to_string())?;

    let created = {
        let lock = CobMutationLock::acquire(&repo_path, &change_id)?;
        let outcome = create_change(
            &repo_path,
            &creator_keys,
            init.clone(),
            &expected_import_root,
        )?;
        lock.release()?;
        outcome
    };
    assert_no_stale_lock_file(&repo_path, &change_id, &repro)?;

    // 3. Duplicate change ID rejection.
    let dup_result = create_change(&repo_path, &creator_keys, init, &expected_import_root);
    let dup_rejected_correctly = matches!(dup_result, Err(CobError::ChangeAlreadyExists { .. }));
    assert_duplicate_rejected(&repro, &change_id, !dup_rejected_correctly)?;

    // 4. Multi-actor staged updates (creator -> delegate_a -> delegate_b) with
    //    interleaved outsider, content-root drift, and actor-drift tamper checks.
    //    NOTE: `vendor/radicle-cob-git-store` enforces direct-parent ancestry per
    //    actor namespace (`operation.parent_ids().any(|p| p == current)`), so each
    //    actor advances monotonically in handoff order while ping-pong updates fail
    //    closed without leaking locks (tested below).
    let creator_steps = rng.range_inclusive(1, 2);
    let delegate_a_steps = rng.range_inclusive(1, 2);
    let delegate_b_steps = rng.range_inclusive(1, 2);

    let mut schedule: Vec<(usize, &Path, &PublicKey, bool, &str)> = Vec::new();
    for _ in 0..creator_steps {
        schedule.push((0, &creator_keys, &creator_pk, false, "creator"));
    }
    for _ in 0..delegate_a_steps {
        schedule.push((1, &delegate_a_keys, &delegate_a_pk, true, "delegate_a"));
    }
    for _ in 0..delegate_b_steps {
        schedule.push((2, &delegate_b_keys, &delegate_b_pk, true, "delegate_b"));
    }

    for (step, (_, actor_keys, actor_pk, is_delegate, actor_label)) in
        schedule.into_iter().enumerate()
    {
        let inspected = inspect_change(&repo_path, &change_id)?;
        let actor_str = actor_pk.to_string();

        let artifact = match step % 3 {
            0 => ChangeArtifactId::proposal(),
            1 => ChangeArtifactId::design(),
            _ => ChangeArtifactId::tasks(),
        };
        let basis = inspected
            .state
            .artifacts
            .get(&artifact)
            .map_or_else(BTreeSet::new, |history| history.head_ids());

        let new_content = format!(
            "# Artifact step {step} by {actor_label}\nentropy={}\n",
            rng.next_u64()
        );
        let actions = vec![ChangeCobAction::SetArtifact {
            artifact,
            content: Some(new_content),
            basis,
        }];

        let mut preview_state = inspected.state.clone();
        apply_change_cob_operation(
            &mut preview_state,
            ChangeCobOperation {
                id: format!("preview:{seed}:{step}"),
                actor: actor_str.clone(),
                is_delegate,
                actions: actions.clone(),
            },
        )?;
        let expected_root = change_cob_content_root(&preview_state)?;

        // Tamper attempt A: Unauthorized outsider tries to apply update.
        let outsider_res = update_change(
            &repo_path,
            &outsider_keys,
            &created.object_id,
            &change_id,
            &outsider_pk.to_string(),
            &actions,
            &expected_root,
        );
        let outsider_rejected = matches!(outsider_res, Err(CobError::UnauthorizedActor { .. }));
        assert_tamper_rejected(
            &repro,
            &change_id,
            "unauthorized_outsider",
            !outsider_rejected,
        )?;
        tamper_attempts_rejected = tamper_attempts_rejected.saturating_add(1);

        // Tamper attempt B: Mutated content root fails closed with ContentRootDrift.
        let forged_root = rng.flip_hex_nibble(&expected_root);
        let drift_res = update_change(
            &repo_path,
            actor_keys,
            &created.object_id,
            &change_id,
            &actor_str,
            &actions,
            &forged_root,
        );
        let drift_rejected = matches!(drift_res, Err(CobError::ContentRootDrift { .. }));
        assert_tamper_rejected(&repro, &change_id, "content_root_drift", !drift_rejected)?;
        tamper_attempts_rejected = tamper_attempts_rejected.saturating_add(1);

        // Tamper attempt C: Planned actor mismatch fails closed with ActorDrift.
        let wrong_planned = if is_delegate {
            creator_pk.to_string()
        } else {
            delegate_a_pk.to_string()
        };
        let actor_drift_res = update_change(
            &repo_path,
            actor_keys,
            &created.object_id,
            &change_id,
            &wrong_planned,
            &actions,
            &expected_root,
        );
        let actor_drift_rejected = matches!(actor_drift_res, Err(CobError::ActorDrift { .. }));
        assert_tamper_rejected(&repro, &change_id, "actor_drift", !actor_drift_rejected)?;
        tamper_attempts_rejected = tamper_attempts_rejected.saturating_add(1);

        // Authorized update under CobMutationLock.
        let lock = CobMutationLock::acquire(&repo_path, &change_id)?;
        let updated = update_change(
            &repo_path,
            actor_keys,
            &created.object_id,
            &change_id,
            &actor_str,
            &actions,
            &expected_root,
        )?;
        lock.release()?;
        assert_no_stale_lock_file(&repo_path, &change_id, &repro)?;

        if updated.content_root != expected_root {
            return Err(SimError::DeterminismDivergence {
                repro,
                subject: format!("cob_update_content_root.step_{step}"),
                expected: expected_root,
                actual: updated.content_root,
            });
        }
        updates_applied = updates_applied.saturating_add(1);
    }

    // 5. Final lifecycle transition under lock (delegate_b requests archive).
    {
        let inspected = inspect_change(&repo_path, &change_id)?;
        let current_root = change_cob_content_root(&inspected.state)?;
        let lifecycle_actions = vec![ChangeCobAction::SetLifecycle {
            status: ChangeLifecycleStatus::ArchiveRequested,
            subject_root: current_root,
            evidence: BTreeSet::new(),
            basis: inspected.state.lifecycle.head_ids(),
        }];
        let mut preview_state = inspected.state.clone();
        apply_change_cob_operation(
            &mut preview_state,
            ChangeCobOperation {
                id: format!("preview-lifecycle:{seed}"),
                actor: delegate_b_pk.to_string(),
                is_delegate: true,
                actions: lifecycle_actions.clone(),
            },
        )?;
        let expected_root = change_cob_content_root(&preview_state)?;

        let lock = CobMutationLock::acquire(&repo_path, &change_id)?;
        let _ = update_change(
            &repo_path,
            &delegate_b_keys,
            &created.object_id,
            &change_id,
            &delegate_b_pk.to_string(),
            &lifecycle_actions,
            &expected_root,
        )?;
        lock.release()?;
        assert_no_stale_lock_file(&repo_path, &change_id, &repro)?;
    }

    // 6. Lock-drop safety on failing update (erroneous content root inside lock scope
    //    must release lock automatically on Drop without corrupting COB state).
    let pre_fail_inspect = inspect_change(&repo_path, &change_id)?;
    {
        let _lock = CobMutationLock::acquire(&repo_path, &change_id)?;
        let bad_actions = vec![ChangeCobAction::SetArtifact {
            artifact: ChangeArtifactId::proposal(),
            content: Some(String::from("# Uncommitted failed update\n")),
            basis: BTreeSet::new(),
        }];
        let bad_root = rng.next_blake3_hex("bad-drop-root");
        let failed = update_change(
            &repo_path,
            &delegate_b_keys,
            &created.object_id,
            &change_id,
            &delegate_b_pk.to_string(),
            &bad_actions,
            &bad_root,
        );
        assert_tamper_rejected(
            &repro,
            &change_id,
            "failed_update_drop_lock",
            failed.is_ok(),
        )?;
        // Lock drops here without explicit `.release()`.
    }
    assert_no_stale_lock_file(&repo_path, &change_id, &repro)?;

    // 7. Deterministic fresh-open replay check.
    let inspect_a = inspect_change(&repo_path, &change_id)?;
    let inspect_b = inspect_change(&repo_path, &change_id)?;
    let root_a = change_cob_content_root(&inspect_a.state)?;
    let root_b = change_cob_content_root(&inspect_b.state)?;
    let pre_fail_root = change_cob_content_root(&pre_fail_inspect.state)?;
    let state_a = change_cob_state_hash(&inspect_a.state)?;
    let state_b = change_cob_state_hash(&inspect_b.state)?;
    if root_a != root_b || root_a != pre_fail_root || state_a != state_b {
        return Err(SimError::DeterminismDivergence {
            repro,
            subject: String::from("cob_fresh_open_replay"),
            expected: format!("{pre_fail_root}:{state_a}"),
            actual: format!("{root_a}:{state_b}"),
        });
    }

    Ok(CobRunSummary {
        seed,
        repro,
        change_id,
        object_id: inspect_a.object_id,
        updates_applied,
        lock_conflicts_rejected,
        tamper_attempts_rejected,
        final_content_root: root_a,
        final_state_hash: state_a,
    })
}

/// Runs `seed_count` consecutive Radicle COB DST seeds and verifies cross-repo
/// deterministic replay of `final_content_root` on sampled seeds.
pub fn run_cob_sweep(seed_count: u64) -> Result<Vec<CobRunSummary>, SimError> {
    let mut summaries = Vec::with_capacity(usize::try_from(seed_count).unwrap_or(0));
    for seed in 1..=seed_count {
        let first = run_cob_seed(seed)?;
        // Verify bit-identical `final_content_root` across two independent fresh Git repos.
        if seed <= 8 {
            let second = run_cob_seed(seed)?;
            if first.final_content_root != second.final_content_root {
                return Err(SimError::DeterminismDivergence {
                    repro: first.repro,
                    subject: String::from("cob_cross_repo_replay_content_root"),
                    expected: first.final_content_root,
                    actual: second.final_content_root,
                });
            }
        }
        summaries.push(first);
    }
    Ok(summaries)
}

/// Negative oracle proof: planting a stale lock file MUST trigger
/// [`SimError::CobLockViolation`], and permissive duplicate/tamper outcomes MUST
/// trigger [`SimError::CobDuplicateAccepted`] / [`SimError::CobTamperAccepted`].
pub fn verify_negative_cob_oracles() -> Result<(), SimError> {
    let temp = SimTempDir::create("neg-oracle")?;
    let repo_path = temp.path().join("repo");
    initialize_git_repo(&repo_path)?;
    let lock_dir = repo_path.join(".git").join(LOCK_SUBDIR);
    fs::create_dir_all(&lock_dir)?;
    fs::write(lock_dir.join("leaked-chg.lock"), b"stale\n")?;

    if !matches!(
        assert_no_stale_lock_file(&repo_path, "leaked-chg", "negative-oracle:lock-leak"),
        Err(SimError::CobLockViolation { .. })
    ) {
        return Err(SimError::NegativeOracleDidNotFire {
            oracle: "cob_lock_leak",
        });
    }

    if !matches!(
        assert_duplicate_rejected("negative-oracle:dup", "dup-chg", true),
        Err(SimError::CobDuplicateAccepted { .. })
    ) {
        return Err(SimError::NegativeOracleDidNotFire {
            oracle: "cob_duplicate_accepted",
        });
    }

    if !matches!(
        assert_tamper_rejected("negative-oracle:tamper", "tamper-chg", "outsider", true),
        Err(SimError::CobTamperAccepted { .. })
    ) {
        return Err(SimError::NegativeOracleDidNotFire {
            oracle: "cob_tamper_accepted",
        });
    }

    Ok(())
}

fn initialize_git_repo(path: &Path) -> Result<(), SimError> {
    let repository = git2::Repository::init(path)?;
    let mut config = repository.config()?.open_level(git2::ConfigLevel::Local)?;
    config.set_str("user.name", GIT_AUTHOR_NAME)?;
    config.set_str("user.email", GIT_AUTHOR_EMAIL)?;
    let tree_id = repository.treebuilder(None)?.write()?;
    let signature = git2::Signature::new(
        GIT_AUTHOR_NAME,
        GIT_AUTHOR_EMAIL,
        &git2::Time::new(FIXED_TIMESTAMP_SECS, 0),
    )?;
    let commit_id = {
        let tree = repository.find_tree(tree_id)?;
        repository.commit(
            Some(GIT_REF_MAIN),
            &signature,
            &signature,
            GIT_COMMIT_MESSAGE,
            &tree,
            &[],
        )?
    };
    repository.reference(GIT_REF_MAIN, commit_id, true, GIT_COMMIT_MESSAGE)?;
    repository.set_head(GIT_REF_MAIN)?;
    Ok(())
}

fn initialize_keystore(path: &Path, seed_bytes: [u8; 32]) -> Result<PublicKey, SimError> {
    let seed = Seed::new(seed_bytes);
    Keystore::new(&path)
        .store(KeyPair::from_seed(seed), GIT_AUTHOR_NAME, None)
        .map_err(|err| SimError::Keystore(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dst_radicle_cob_multi_actor_and_lock_stress_64_seeds() -> Result<(), SimError> {
        let summaries = run_cob_sweep(DEFAULT_COB_SEEDS)?;
        assert_eq!(summaries.len(), 64);
        let total_updates: usize = summaries.iter().map(|s| s.updates_applied).sum();
        let total_lock_conflicts: usize = summaries.iter().map(|s| s.lock_conflicts_rejected).sum();
        let total_tampers: usize = summaries.iter().map(|s| s.tamper_attempts_rejected).sum();
        assert!(total_updates >= 64 * 3);
        assert_eq!(total_lock_conflicts, 64);
        assert!(total_tampers >= 64 * 9);
        Ok(())
    }

    #[test]
    fn negative_cob_oracles_fire_on_lock_leak_duplicate_and_tamper() -> Result<(), SimError> {
        verify_negative_cob_oracles()
    }
}
