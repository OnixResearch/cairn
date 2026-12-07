//! Bounded, no-follow shell for `cairn agent workflow pointer`.

use std::{
    error::Error,
    io,
    path::{Path, PathBuf},
};

use cairn_core::{
    blake3_hex, build_pointer_plan, validate_named_pointer_targets, verify_pointer_recheck,
    AgentsCliPolicy, PointerObservedKind, PointerSelection, PointerTargetObservation,
    PointerTargetState,
};

use crate::support::{print_json, CapabilityRoot, CapabilityRootKind};

use super::{
    execute::AgentWorkflowLock, observe::has_symlink_component, options::AgentWorkflowOptions,
};

pub(super) fn run_pointer(options: &AgentWorkflowOptions) -> Result<(), Box<dyn Error>> {
    let root_path = options.root.as_deref().ok_or("root is unavailable")?;
    let policy = AgentsCliPolicy::bundled().map_err(|issue| issue.message)?;
    let policy_hash = policy.policy_hash();

    let (selection, target_paths) = if options.targets.is_empty() {
        (
            PointerSelection::Candidate,
            policy.pointer.candidates.clone(),
        )
    } else {
        let validated =
            validate_named_pointer_targets(&options.targets, policy.pointer.max_targets)?;
        (PointerSelection::Named, validated)
    };

    let root = CapabilityRoot::open(CapabilityRootKind::Repository, root_path)?;
    let observations = observe_targets(&root, &policy, selection, &target_paths)?;
    let preview = build_pointer_plan(
        &policy.pointer,
        &policy_hash,
        &policy.non_claims,
        &observations,
    );

    if !options.execute {
        if !preview.blockers.is_empty() {
            print_json(serde_json::to_value(&preview)?)?;
            return Err(format!(
                "agent workflow pointer blocked: {}",
                preview.blockers.join(", ")
            )
            .into());
        }
        return print_json(serde_json::to_value(&preview)?);
    }

    let expected_hash = options
        .plan_hash
        .as_deref()
        .ok_or("--execute requires --plan-hash from a current preview")?;

    if !preview.blockers.is_empty() {
        return Err(format!(
            "agent workflow pointer blocked: {}",
            preview.blockers.join(", ")
        )
        .into());
    }

    let _lock = acquire_optional_project_lock(&root)?;
    let current_observations = observe_targets(&root, &policy, selection, &target_paths)?;
    let mut current = build_pointer_plan(
        &policy.pointer,
        &policy_hash,
        &policy.non_claims,
        &current_observations,
    );
    verify_pointer_recheck(expected_hash, &current)?;

    let mut mutated = false;
    for target in &current.targets {
        if target.state != PointerTargetState::Append {
            continue;
        }
        let Some(planned_bytes) = target.planned_content.as_deref() else {
            return Err(format!("missing planned content for {}", target.path).into());
        };
        let Some(planned_blake3) = target.planned_blake3.as_deref() else {
            return Err(format!("missing planned blake3 for {}", target.path).into());
        };
        let Some(prior_blake3) = target.prior_blake3.as_deref() else {
            return Err(format!("missing prior blake3 for {}", target.path).into());
        };
        append_target_atomically(
            &root,
            Path::new(&target.path),
            prior_blake3,
            planned_blake3,
            planned_bytes,
            policy.pointer.max_target_bytes,
        )?;
        mutated = true;
    }

    current.mode = "execute".to_string();
    current.mutated = mutated;
    print_json(serde_json::to_value(&current)?)
}

fn acquire_optional_project_lock<'a>(
    root: &'a CapabilityRoot,
) -> Result<Option<AgentWorkflowLock<'a>>, Box<dyn Error>> {
    match root.symlink_metadata(Path::new(".cairn")) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
            Ok(Some(AgentWorkflowLock::acquire(root)?))
        }
        Ok(_) => Err(".cairn must be a regular project-local directory".into()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn observe_targets(
    root: &CapabilityRoot,
    policy: &AgentsCliPolicy,
    selection: PointerSelection,
    paths: &[String],
) -> Result<Vec<PointerTargetObservation>, Box<dyn Error>> {
    let mut out = Vec::with_capacity(paths.len());
    let max_bytes = u64::try_from(policy.pointer.max_target_bytes)?;
    for path in paths {
        let rel = Path::new(path);
        let observed = observe_single_target(root, rel, max_bytes)?;
        out.push(PointerTargetObservation {
            path: path.clone(),
            selection,
            observed,
        });
    }
    Ok(out)
}

fn observe_single_target(
    root: &CapabilityRoot,
    relative: &Path,
    max_bytes: u64,
) -> Result<PointerObservedKind, Box<dyn Error>> {
    match has_symlink_component(root, relative) {
        Ok(true) => return Ok(PointerObservedKind::Symlink),
        Ok(false) => {}
        Err(err) => return Err(err),
    }
    let metadata = match root.metadata_nofollow(relative) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(PointerObservedKind::Absent);
        }
        Err(err) => return Err(err.into()),
    };
    if metadata.file_type().is_symlink() {
        return Ok(PointerObservedKind::Symlink);
    }
    if !metadata.is_file() {
        return Ok(PointerObservedKind::NonRegular);
    }
    if metadata.len() > max_bytes {
        return Ok(PointerObservedKind::Oversize);
    }
    let bytes = match root.read_bounded(relative, max_bytes) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::FileTooLarge => {
            return Ok(PointerObservedKind::Oversize);
        }
        Err(err) => return Err(err.into()),
    };
    match String::from_utf8(bytes) {
        Ok(text) => Ok(PointerObservedKind::Regular(text)),
        Err(_) => Ok(PointerObservedKind::NonUtf8),
    }
}

fn append_target_atomically(
    root: &CapabilityRoot,
    relative: &Path,
    expected_prior_blake3: &str,
    expected_planned_blake3: &str,
    planned_bytes: &[u8],
    max_target_bytes: usize,
) -> Result<(), Box<dyn Error>> {
    let max_bytes = u64::try_from(max_target_bytes)?;
    if has_symlink_component(root, relative)? {
        return Err(format!("symlink refused for {}", relative.display()).into());
    }
    let prior_meta = root.metadata_nofollow(relative)?;
    if prior_meta.file_type().is_symlink() || !prior_meta.is_file() {
        return Err(format!("non-regular target refused for {}", relative.display()).into());
    }
    #[cfg(unix)]
    let prior_mode = {
        use cap_std::fs::PermissionsExt;
        prior_meta.permissions().mode()
    };
    let prior_bytes = root.read_bounded(relative, max_bytes)?;
    if blake3_hex(&prior_bytes) != expected_prior_blake3 {
        return Err(format!("target {} drifted before write", relative.display()).into());
    }
    if !planned_bytes.starts_with(&prior_bytes) {
        return Err(format!(
            "planned content for {} does not begin with prior bytes",
            relative.display()
        )
        .into());
    }
    let tmp_path = temp_pointer_path(relative, expected_planned_blake3);
    #[cfg(unix)]
    root.write_new_with_mode(&tmp_path, planned_bytes, prior_mode)?;
    #[cfg(not(unix))]
    root.write_new(&tmp_path, planned_bytes)?;
    if let Err(err) = root.rename(&tmp_path, root, relative) {
        let _ = root.remove_file(&tmp_path);
        return Err(err.into());
    }
    let verified = root.read_bounded(relative, max_bytes.saturating_add(1024))?;
    if !verified.starts_with(&prior_bytes) || blake3_hex(&verified) != expected_planned_blake3 {
        return Err(format!("post-write verification failed for {}", relative.display()).into());
    }
    Ok(())
}

fn temp_pointer_path(relative: &Path, hash: &str) -> PathBuf {
    let prefix = &hash[..16.min(hash.len())];
    let file_name = relative
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("pointer");
    let temp_name = format!(".{file_name}.cairn-pointer-{prefix}.tmp");
    match relative.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(temp_name),
        _ => PathBuf::from(temp_name),
    }
}
