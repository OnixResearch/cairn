use super::*;

#[derive(Debug, Clone)]
pub(crate) struct SyncMergeSnapshot {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub delta_markdown: String,
    pub accepted_markdown: Option<String>,
    pub merge: DeltaMerge,
}

pub(crate) fn load_sync_merge_snapshots(
    root: &Path,
    layout: LifecycleLayout,
    change: &str,
    plan: &SyncPlan,
) -> Result<Vec<SyncMergeSnapshot>, Box<dyn Error>> {
    load_sync_merge_snapshots_with_budget(root, layout, change, plan, None)
}

pub(crate) fn load_sync_merge_snapshots_with_budget(
    root: &Path,
    layout: LifecycleLayout,
    change: &str,
    plan: &SyncPlan,
    budget: Option<&super::observation_budget::ObservationBudget>,
) -> Result<Vec<SyncMergeSnapshot>, Box<dyn Error>> {
    // r[impl cairn.sync_archive.delta_merge.mutation_truth]
    let delta_root = root.join(changes_dir(layout)).join(change).join("specs");
    let specs_root = root.join(specs_dir(layout));
    if plan.delta_specs.len() > super::source::MAX_SOURCE_ENTRIES {
        return Err("sync source count exceeds its bound".into());
    }
    let mut reader = super::source::SourceReader::open_with_budget(root, budget)?;
    let mut snapshots = Vec::with_capacity(plan.delta_specs.len());
    for source_path in &plan.delta_specs {
        let source = PathBuf::from(source_path);
        let relative = source.strip_prefix(&delta_root).map_err(|_| {
            format!(
                "delta spec {} is outside expected change specs root {}",
                source.display(),
                delta_root.display()
            )
        })?;
        let destination = specs_root.join(relative);
        let delta_markdown = reader
            .read_to_string_path(&source)
            .map_err(|source_error| {
                format!(
                    "failed to read delta spec {}: {source_error}",
                    source.display()
                )
            })?;
        let accepted_markdown = match reader.read_to_string_path(&destination) {
            Ok(markdown) => Some(markdown),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let spec_id = relative
            .parent()
            .map(path_string)
            .unwrap_or_else(|| path_string(relative));
        let merge = merge_delta_spec(accepted_markdown.as_deref(), &delta_markdown, &spec_id);
        snapshots.push(SyncMergeSnapshot {
            source,
            destination,
            delta_markdown,
            accepted_markdown,
            merge,
        });
    }
    Ok(snapshots)
}

pub(crate) fn sync_merge_blockers(root: &Path, snapshots: &[SyncMergeSnapshot]) -> Vec<String> {
    let mut blockers = snapshots
        .iter()
        .flat_map(|snapshot| {
            let source = safe_relative_path(root, &snapshot.source);
            snapshot.merge.diagnostics.iter().map(move |diagnostic| {
                format!("{source}: {}: {}", diagnostic.code, diagnostic.message)
            })
        })
        .collect::<Vec<_>>();
    blockers.sort();
    blockers.dedup();
    blockers
}

pub(crate) fn sync_merge_bindings(root: &Path, snapshots: &[SyncMergeSnapshot]) -> Value {
    // r[impl cairn.sync_archive.delta_merge.receipt_binding]
    json!({
        "documents": snapshots.iter().map(|snapshot| json!({
            "source": safe_relative_path(root, &snapshot.source),
            "destination": safe_relative_path(root, &snapshot.destination),
            "delta_hash": snapshot.merge.delta_hash,
            "accepted_before_exists": snapshot.accepted_markdown.is_some(),
            "accepted_before_hash": snapshot.merge.accepted_hash,
            "expected_after_hash": snapshot.merge.result_hash,
            "changed": snapshot.merge.changed,
            "blocked": snapshot.merge.blocked,
            "operations": snapshot.merge.operations,
            "outcomes": snapshot.merge.outcomes,
            "diagnostics": snapshot.merge.diagnostics,
        })).collect::<Vec<_>>(),
    })
}

const MAX_SYNC_SPEC_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn execute_sync_snapshots(
    snapshots: &[SyncMergeSnapshot],
) -> Result<usize, Box<dyn Error>> {
    // Recheck every source and destination before the first write so a stale
    // semantic preflight cannot authorize a partially drifted operation set.
    for snapshot in snapshots {
        let current_delta =
            read_bounded_text_no_symlink(&snapshot.source, MAX_SYNC_SPEC_BYTES, "delta spec")
                .map_err(|source_error| {
                    format!(
                        "failed to re-read delta spec {}: {source_error}",
                        snapshot.source.display()
                    )
                })?;
        if current_delta != snapshot.delta_markdown {
            return Err(format!(
                "delta spec changed after sync preflight: {}",
                snapshot.source.display()
            )
            .into());
        }
        let current_accepted = match CapabilityRoot::open_file_parent(
            CapabilityRootKind::Repository,
            &snapshot.destination,
            false,
        ) {
            Ok((dest_parent, dest_leaf)) => match dest_parent.metadata_nofollow(&dest_leaf) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(format!(
                        "accepted spec destination must not be a symlink: {}",
                        snapshot.destination.display()
                    )
                    .into());
                }
                Ok(_) => {
                    let bytes = dest_parent
                        .read_bounded(&dest_leaf, MAX_SYNC_SPEC_BYTES)
                        .map_err(|source_error| {
                            format!(
                                "failed to re-read accepted spec {}: {source_error}",
                                snapshot.destination.display()
                            )
                        })?;
                    Some(String::from_utf8(bytes)?)
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        if current_accepted != snapshot.accepted_markdown {
            return Err(format!(
                "accepted spec changed after sync preflight: {}",
                snapshot.destination.display()
            )
            .into());
        }
    }

    let mut changed_files = 0;
    for snapshot in snapshots.iter().filter(|snapshot| snapshot.merge.changed) {
        let (dest_parent, dest_leaf) = CapabilityRoot::open_file_parent(
            CapabilityRootKind::Repository,
            &snapshot.destination,
            true,
        )
        .map_err(|source_error| {
            format!(
                "failed to open sync destination parent for {}: {source_error}",
                snapshot.destination.display()
            )
        })?;
        dest_parent
            .write_atomic(&dest_leaf, snapshot.merge.markdown.as_bytes(), true)
            .map_err(|source_error| {
                format!(
                    "failed to sync {} to {}: {source_error}",
                    snapshot.source.display(),
                    snapshot.destination.display()
                )
            })?;
        changed_files += 1;
    }
    Ok(changed_files)
}

pub(crate) fn execute_archive_plan(
    root: &Path,
    layout: LifecycleLayout,
    change: &str,
    change_path: &str,
) -> Result<PathBuf, Box<dyn Error>> {
    execute_archive_plan_with_date(root, layout, change, change_path, None)
}

pub(crate) fn resolve_archive_destination(
    root: &Path,
    layout: LifecycleLayout,
    change: &str,
    date_override: Option<&str>,
) -> Result<PathBuf, Box<dyn Error>> {
    let archive_date = match date_override {
        Some(date) => {
            if !is_archive_date(date) {
                return Err(
                    format!("invalid archive date: expected YYYY-MM-DD, got {date:?}").into(),
                );
            }
            date.to_string()
        }
        None => archive_date()?,
    };
    Ok(root
        .join(archive_dir(layout))
        .join(format!("{archive_date}-{change}")))
}

pub(crate) fn execute_archive_plan_with_date(
    root: &Path,
    layout: LifecycleLayout,
    change: &str,
    change_path: &str,
    date_override: Option<&str>,
) -> Result<PathBuf, Box<dyn Error>> {
    let source = PathBuf::from(change_path);
    let destination = resolve_archive_destination(root, layout, change, date_override)?;
    let cap_root = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, root)?;
    let source_rel = cap_root.relative_from_display_path(&source)?;
    let dest_rel = cap_root.relative_from_display_path(&destination)?;
    if let Some(parent_rel) = dest_rel
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        cap_root.create_dir_all(parent_rel)?;
    }
    match cap_root.metadata_nofollow(&dest_rel) {
        Ok(_) => {
            return Err(format!(
                "archive destination already exists: {}",
                destination.display()
            )
            .into());
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    cap_root
        .rename_nofollow(&source_rel, &cap_root, &dest_rel)
        .map_err(|source_error| {
            format!(
                "failed to archive {} to {}: {source_error}",
                source.display(),
                destination.display()
            )
        })?;
    Ok(destination)
}

fn archive_date() -> Result<String, Box<dyn Error>> {
    let date = env::var("CAIRN_ARCHIVE_DATE")
        .or_else(|_| env::var("IRONSPEC_ARCHIVE_DATE"))
        .unwrap_or_else(|_| "1970-01-01".to_string());
    if is_archive_date(&date) {
        Ok(date)
    } else {
        Err(format!(
            "invalid archive date: expected YYYY-MM-DD in CAIRN_ARCHIVE_DATE or IRONSPEC_ARCHIVE_DATE, got {date:?}"
        )
        .into())
    }
}

pub(crate) fn is_archive_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
}

pub(crate) fn sync_changed_paths(snapshots: &[SyncMergeSnapshot]) -> Vec<PathBuf> {
    snapshots
        .iter()
        .filter(|snapshot| snapshot.merge.changed)
        .map(|snapshot| snapshot.destination.clone())
        .collect()
}

pub(crate) fn sync_mutation_manifest(
    root: &Path,
    snapshots: &[SyncMergeSnapshot],
    before: &Value,
) -> Value {
    let paths = sync_changed_paths(snapshots);
    let after = file_content_manifest(root, &paths);
    json!({
        "kind": "sync",
        "before": before,
        "after": after,
        "manifest_hash": portable_json_hash(root, &json!({"before": before, "after": after})),
    })
}

pub(crate) fn archive_mutation_manifest(
    root: &Path,
    source: &Path,
    destination: &Path,
    before: &Value,
) -> Value {
    let mut after_paths =
        tree_content_paths(root, destination).unwrap_or_else(|_| vec![destination.to_path_buf()]);
    after_paths.push(source.to_path_buf());
    let after = file_content_manifest(root, &after_paths);
    json!({
        "kind": "archive",
        "before": before,
        "after": after,
        "manifest_hash": portable_json_hash(root, &json!({"before": before, "after": after})),
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn archive_and_sync_reject_dangling_symlink_destinations() {
        let base = std::env::temp_dir().join(format!(
            "cairn-mutation-dangling-symlink-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let repo = base.join("repo");
        let outside_target = base.join("outside-target");
        let change_dir = repo.join(".cairn/changes/demo");
        let archive_dir_path = repo.join(".cairn/archive");
        fs::create_dir_all(&change_dir).unwrap();
        fs::create_dir_all(&archive_dir_path).unwrap();
        fs::write(change_dir.join("proposal.md"), "# Demo\n").unwrap();
        symlink(&outside_target, archive_dir_path.join("2026-01-01-demo")).unwrap();

        let archive_err = execute_archive_plan_with_date(
            &repo,
            LifecycleLayout::Native,
            "demo",
            &path_string(&change_dir),
            Some("2026-01-01"),
        )
        .unwrap_err();
        assert!(archive_err.to_string().contains("already exists"));
        assert!(!outside_target.exists());

        // Now verify sync rejects a dangling symlink destination.
        let delta_file = change_dir.join("specs/auth/spec.md");
        let dest_dir = repo.join(".cairn/specs/auth");
        let dest_file = dest_dir.join("spec.md");
        fs::create_dir_all(delta_file.parent().unwrap()).unwrap();
        fs::create_dir_all(&dest_dir).unwrap();
        let delta_md =
            "# Auth\n\n## ADDED Requirements\n\n### Requirement: R1\n\nr[auth.r1] Must work.\n";
        fs::write(&delta_file, delta_md).unwrap();
        symlink(&outside_target, &dest_file).unwrap();
        let merge = merge_delta_spec(None, delta_md, "auth");
        let snapshot = SyncMergeSnapshot {
            source: delta_file,
            destination: dest_file,
            delta_markdown: delta_md.to_string(),
            accepted_markdown: None,
            merge,
        };
        let sync_err = execute_sync_snapshots(&[snapshot]).unwrap_err();
        assert!(sync_err.to_string().contains("symlink"));
        assert!(!outside_target.exists());

        let _ = fs::remove_dir_all(&base);
    }
}
