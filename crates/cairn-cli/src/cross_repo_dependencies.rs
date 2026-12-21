use std::{
    error::Error,
    path::{Component, Path, PathBuf},
};

use cairn_core::{
    canonical_json_hash, dependency_blocker_messages, evaluate_cross_repo_dependencies,
    CrossRepoDependencyReport, CrossRepoReceiptSummary,
};
use serde_json::{json, Value};

use crate::support::{CapabilityRoot, CapabilityRootKind};

const KIBIBYTE_BYTES: u64 = 1024;
const MAX_EVIDENCE_FILE_KIBIBYTES: u64 = 64;
const MAX_EVIDENCE_FILE_BYTES: u64 = MAX_EVIDENCE_FILE_KIBIBYTES * KIBIBYTE_BYTES;
const MAX_EVIDENCE_FILES: usize = 64;
const MAX_EVIDENCE_WALK_DEPTH: usize = 16;
const MAX_EVIDENCE_WALK_ENTRIES: usize = 1024;
const SUMMARY_SCHEMA: &str = "cairn.cross-repo-receipt-summary.v1";

#[derive(Debug, Default)]
pub(crate) struct LoadedCrossRepoEvidence {
    pub(crate) summaries: Vec<CrossRepoReceiptSummary>,
    pub(crate) issues: Vec<String>,
}

pub(crate) fn evidence_paths_from_json(input: &Value) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let Some(value) = input.get("cross_repo_evidence") else {
        return Ok(Vec::new());
    };
    let items = value
        .as_array()
        .ok_or("cross_repo_evidence must be an array of explicit paths")?;
    items
        .iter()
        .map(|item| {
            let text = item
                .as_str()
                .ok_or_else(|| "cross_repo_evidence entries must be paths".to_string())?;
            if text.is_empty() || text.contains('\0') {
                return Err("cross_repo_evidence entry must be a non-empty valid path".into());
            }
            Ok(PathBuf::from(text))
        })
        .collect()
}

pub(crate) fn load_cross_repo_evidence(root: &Path, inputs: &[PathBuf]) -> LoadedCrossRepoEvidence {
    // r[impl cairn.cross_repo_change_dependencies.shell]
    let mut paths = Vec::new();
    let mut issues = Vec::new();
    for input in inputs {
        let path = resolve_input(root, input);
        if is_filesystem_root(&path) {
            issues.push(
                "cross_repo_dependency.evidence_bundle_unreadable: refusing to walk filesystem root"
                    .to_string(),
            );
            continue;
        }
        match CapabilityRoot::open_nofollow(CapabilityRootKind::EvidenceBundle, &path) {
            Ok(cap_dir) => match collect_json_files(&cap_dir, &path) {
                Ok(mut discovered) => paths.append(&mut discovered),
                Err(error) => issues.push(format!(
                    "cross_repo_dependency.evidence_bundle_unreadable: {}",
                    error
                )),
            },
            Err(error)
                if error.kind() == std::io::ErrorKind::NotADirectory
                    || error.raw_os_error() == Some(20) =>
            {
                paths.push(path);
            }
            Err(_) => {
                // Could be a regular file, missing file, or symlink; let load_summary inspect nofollow.
                paths.push(path);
            }
        }
    }
    paths.sort();
    paths.dedup();
    if paths.len() > MAX_EVIDENCE_FILES {
        return LoadedCrossRepoEvidence {
            summaries: Vec::new(),
            issues: vec![format!(
                "cross_repo_dependency.evidence_file_bound: {} files exceeds {}",
                paths.len(),
                MAX_EVIDENCE_FILES
            )],
        };
    }
    let mut summaries = Vec::new();
    for path in paths {
        match load_summary(root, &path) {
            Ok(summary) => summaries.push(summary),
            Err(error) => issues.push(error.to_string()),
        }
    }
    summaries.sort_by(|left, right| {
        (
            &left.repo,
            &left.change,
            &left.receipt_kind,
            &left.receipt_hash,
        )
            .cmp(&(
                &right.repo,
                &right.change,
                &right.receipt_kind,
                &right.receipt_hash,
            ))
    });
    LoadedCrossRepoEvidence { summaries, issues }
}

/// Readiness admits only explicit repository-relative summary files, not bundle discovery.
pub(crate) fn load_readiness_cross_repo_evidence_with_budget(
    root: &Path,
    input: &Value,
    budget: Option<&crate::support::observation_budget::ObservationBudget>,
) -> Result<Vec<CrossRepoReceiptSummary>, Box<dyn Error>> {
    let paths = evidence_paths_from_json(input)?;
    if paths.len() > MAX_EVIDENCE_FILES {
        return Err("cross_repo_dependency.evidence_file_bound".into());
    }
    let capability = crate::support::CapabilityRoot::open_nofollow(
        crate::support::CapabilityRootKind::Scan,
        root,
    )?
    .with_budget(budget);
    let mut paths = paths;
    paths.sort();
    paths.dedup();
    let mut summaries = Vec::new();
    for path in paths {
        let bytes = capability.read_bounded(&path, MAX_EVIDENCE_FILE_BYTES)?;
        let value = serde_json::from_slice(&bytes)?;
        summaries.push(summarize_value(root, &root.join(path), &value)?);
    }
    Ok(summaries)
}

pub(crate) fn evaluate_change_cross_repo_dependencies(
    change: &cairn_core::ChangeStatus,
    evidence: &[CrossRepoReceiptSummary],
    policy_hash: &str,
) -> CrossRepoDependencyReport {
    evaluate_cross_repo_dependencies(
        &change.metadata.cross_repo_dependencies,
        evidence,
        policy_hash,
    )
}

pub(crate) fn cross_repo_reports(
    changes: &[cairn_core::ChangeStatus],
    evidence: &[CrossRepoReceiptSummary],
    policy_hash: &str,
) -> Vec<(String, CrossRepoDependencyReport)> {
    changes
        .iter()
        .filter(|change| !change.metadata.cross_repo_dependencies.is_empty())
        .map(|change| {
            (
                change.name.clone(),
                evaluate_change_cross_repo_dependencies(change, evidence, policy_hash),
            )
        })
        .collect()
}

pub(crate) fn cross_repo_blockers(
    change: &cairn_core::ChangeStatus,
    evidence: &[CrossRepoReceiptSummary],
    policy_hash: &str,
) -> Vec<String> {
    dependency_blocker_messages(&evaluate_change_cross_repo_dependencies(
        change,
        evidence,
        policy_hash,
    ))
}

pub(crate) fn reports_json(reports: &[(String, CrossRepoDependencyReport)]) -> Vec<Value> {
    reports
        .iter()
        .map(|(change, report)| {
            json!({
                "change": change,
                "report": report.to_json(),
            })
        })
        .collect()
}

fn resolve_input(root: &Path, input: &Path) -> PathBuf {
    if input.is_absolute() {
        input.to_path_buf()
    } else {
        root.join(input)
    }
}

fn is_filesystem_root(path: &Path) -> bool {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        if canonical.parent().is_none() {
            return true;
        }
    }
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut depth = 0usize;
    for component in absolute.components() {
        match component {
            Component::Normal(_) => depth = depth.saturating_add(1),
            Component::ParentDir => depth = depth.saturating_sub(1),
            Component::RootDir | Component::Prefix(_) | Component::CurDir => {}
        }
    }
    depth == 0
}

fn collect_json_files(
    cap_dir: &CapabilityRoot,
    display_root: &Path,
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut pending = vec![(PathBuf::from("."), 0usize)];
    let mut files = Vec::new();
    let mut visited = 0usize;
    while let Some((rel_dir, depth)) = pending.pop() {
        if depth > MAX_EVIDENCE_WALK_DEPTH {
            return Err("cross-repo evidence directory exceeds maximum walk depth".into());
        }
        let entries = cap_dir.entries_bounded(&rel_dir, MAX_EVIDENCE_WALK_ENTRIES)?;
        for entry in entries {
            visited = visited.saturating_add(1);
            if visited > MAX_EVIDENCE_WALK_ENTRIES {
                return Err("cross-repo evidence directory exceeds maximum entry bound".into());
            }
            let file_type = entry.file_type();
            let child_rel = if rel_dir == Path::new(".") {
                PathBuf::from(entry.file_name())
            } else {
                rel_dir.join(entry.file_name())
            };
            let display_child = display_root.join(&child_rel);
            if file_type.is_symlink() {
                return Err(format!(
                    "cross-repo evidence path is a symlink: {}",
                    display_child.display()
                )
                .into());
            }
            if file_type.is_dir() {
                pending.push((child_rel, depth + 1));
            } else if file_type.is_file()
                && child_rel.extension().and_then(|value| value.to_str()) == Some("json")
            {
                files.push(display_child);
                if files.len() > MAX_EVIDENCE_FILES {
                    return Err(format!(
                        "cross_repo_dependency.evidence_file_bound: exceeds {}",
                        MAX_EVIDENCE_FILES
                    )
                    .into());
                }
            }
        }
    }
    files.sort();
    Ok(files)
}

fn load_summary(root: &Path, path: &Path) -> Result<CrossRepoReceiptSummary, Box<dyn Error>> {
    let (parent, leaf) =
        CapabilityRoot::open_file_parent(CapabilityRootKind::EvidenceBundle, path, false).map_err(
            |error| {
                if error.kind() == std::io::ErrorKind::PermissionDenied {
                    format!(
                        "cross_repo_dependency.evidence_symlink_rejected: {}",
                        safe_artifact_ref(root, path)
                    )
                } else {
                    error.to_string()
                }
            },
        )?;
    let meta = parent.metadata_nofollow(&leaf)?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "cross_repo_dependency.evidence_symlink_rejected: {}",
            path.file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("<evidence>")
        )
        .into());
    }
    if meta.len() > MAX_EVIDENCE_FILE_BYTES {
        return Err(format!(
            "cross_repo_dependency.evidence_file_too_large: {}",
            safe_artifact_ref(root, path)
        )
        .into());
    }
    let bytes = parent
        .read_bounded(&leaf, MAX_EVIDENCE_FILE_BYTES)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::InvalidData {
                format!(
                    "cross_repo_dependency.evidence_file_too_large: {}",
                    safe_artifact_ref(root, path)
                )
            } else {
                error.to_string()
            }
        })?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "cross_repo_dependency.evidence_malformed: {}: {error}",
            safe_artifact_ref(root, path)
        )
    })?;
    summarize_value(root, path, &value)
}

fn summarize_value(
    root: &Path,
    path: &Path,
    value: &Value,
) -> Result<CrossRepoReceiptSummary, Box<dyn Error>> {
    if value.get("schema").and_then(Value::as_str) != Some(SUMMARY_SCHEMA) {
        return Err(format!(
            "cross_repo_dependency.evidence_schema_unsupported: {}",
            safe_artifact_ref(root, path)
        )
        .into());
    }
    let required = |field: &str| {
        value
            .get(field)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| {
                format!(
                    "cross_repo_dependency.evidence_field_missing: {}: {field}",
                    safe_artifact_ref(root, path)
                )
            })
    };
    let optional = |field: &str| value.get(field).and_then(Value::as_str).map(str::to_string);
    let embedded = value.get("receipt").cloned().unwrap_or(Value::Null);
    let embedded_hash = canonical_json_hash(&embedded);
    let declared_receipt_hash = optional("receipt_hash").unwrap_or_else(|| embedded_hash.clone());
    if !embedded.is_null() && declared_receipt_hash != embedded_hash {
        return Err(format!(
            "cross_repo_dependency.evidence_receipt_hash_mismatch: {}",
            safe_artifact_ref(root, path)
        )
        .into());
    }
    Ok(CrossRepoReceiptSummary {
        repo: required("repo")?,
        change: required("change")?,
        receipt_kind: required("receipt_kind")?,
        status: required("status")?,
        policy_hash: optional("policy_hash"),
        subject_hash: optional("subject_hash"),
        receipt_hash: declared_receipt_hash,
        artifact_ref: Some(safe_artifact_ref(root, path)),
        diagnostic_summary: optional("diagnostic_summary"),
    })
}

fn safe_artifact_ref(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .ok()
        .filter(|relative| {
            !relative
                .components()
                .any(|component| matches!(component, std::path::Component::ParentDir))
        })
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        .or_else(|| {
            path.file_name()
                .and_then(|value| value.to_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "cross-repo-evidence.json".to_string())
}

#[cfg(test)]
mod tests {
    use super::is_filesystem_root;
    use std::path::Path;

    #[test]
    fn is_filesystem_root_detects_root_and_parent_collapsed_root() {
        assert!(is_filesystem_root(Path::new("/")));
        assert!(is_filesystem_root(Path::new("/tmp/..")));
        assert!(is_filesystem_root(Path::new("/tmp/a/../..")));
        assert!(!is_filesystem_root(Path::new("/tmp/evidence")));
    }
}
