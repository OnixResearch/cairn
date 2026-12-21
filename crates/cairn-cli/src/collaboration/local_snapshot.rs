use std::{
    collections::BTreeMap,
    error::Error,
    io,
    path::{Path, PathBuf},
};

use cairn_core::{
    validate_change_name, ChangeArtifactId, ChangeCobLocalSnapshot, MAX_ARTIFACTS,
    MAX_ARTIFACT_BYTES,
};

use crate::support::{CapabilityRoot, CapabilityRootKind};

const CHANGES_DIRECTORY: &str = ".cairn/changes";
const STANDARD_ROOT_ENTRY_LIMIT: usize = 5;
const LOCAL_ROOT_ENTRY_LIMIT: usize = MAX_ARTIFACTS + STANDARD_ROOT_ENTRY_LIMIT;
const SPEC_DIRECTORY_ENTRY_LIMIT: usize = 1;

pub(crate) fn read_local_change_snapshot(
    root: &Path,
    change: &str,
) -> Result<ChangeCobLocalSnapshot, Box<dyn Error>> {
    validate_change_name(change).map_err(|reason| format!("invalid change name: {reason}"))?;
    let repository = CapabilityRoot::open(CapabilityRootKind::Repository, root)?;
    let change_directory = PathBuf::from(CHANGES_DIRECTORY).join(change);
    let metadata = match repository.symlink_metadata(&change_directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(ChangeCobLocalSnapshot::absent())
        }
        Err(error) => return Err(error.into()),
    };
    let mut snapshot = ChangeCobLocalSnapshot {
        exists: true,
        files: BTreeMap::new(),
        issues: Vec::new(),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        snapshot.issues.push(format!(
            "local active-change path is not a safe directory: {}",
            change_directory.display()
        ));
        return Ok(snapshot);
    }

    let mut entries = match repository.entries_bounded(&change_directory, LOCAL_ROOT_ENTRY_LIMIT) {
        Ok(entries) => entries,
        Err(error) => {
            snapshot.issues.push(format!(
                "local active-change directory could not be scanned within limits: {error}"
            ));
            return Ok(snapshot);
        }
    };
    entries.sort_by(|left, right| left.file_name().cmp(right.file_name()));
    for entry in entries {
        let name = entry.file_name().to_string_lossy();
        match name.as_ref() {
            "proposal.md" | "design.md" | "tasks.md" | "metadata.json" => {
                read_local_artifact(
                    &repository,
                    &change_directory.join(name.as_ref()),
                    name.as_ref(),
                    entry.file_type().is_file(),
                    entry.file_type().is_symlink(),
                    &mut snapshot,
                )?;
            }
            "specs" => {
                read_local_specs(
                    &repository,
                    &change_directory.join("specs"),
                    entry.file_type().is_dir(),
                    entry.file_type().is_symlink(),
                    &mut snapshot,
                )?;
            }
            _ => snapshot
                .issues
                .push(format!("unsupported local entry: {name}")),
        }
    }
    Ok(snapshot)
}

fn read_local_specs(
    repository: &CapabilityRoot,
    specs_directory: &Path,
    is_directory: bool,
    is_symlink: bool,
    snapshot: &mut ChangeCobLocalSnapshot,
) -> Result<(), Box<dyn Error>> {
    if is_symlink || !is_directory {
        snapshot.issues.push(format!(
            "local specs path is not a safe directory: {}",
            specs_directory.display()
        ));
        return Ok(());
    }
    let mut entries = match repository.entries_bounded(specs_directory, MAX_ARTIFACTS) {
        Ok(entries) => entries,
        Err(error) => {
            snapshot.issues.push(format!(
                "local specs directory could not be scanned within limits: {error}"
            ));
            return Ok(());
        }
    };
    entries.sort_by(|left, right| left.file_name().cmp(right.file_name()));
    for entry in entries {
        let spec_id = entry.file_name().to_string_lossy().to_string();
        let artifact = match ChangeArtifactId::delta_spec(&spec_id) {
            Ok(artifact) => artifact,
            Err(_) => {
                snapshot
                    .issues
                    .push(format!("unsupported local spec identifier: {spec_id}"));
                continue;
            }
        };
        let spec_directory = specs_directory.join(&spec_id);
        if entry.file_type().is_symlink() || !entry.file_type().is_dir() {
            snapshot.issues.push(format!(
                "local spec path is not a safe directory: {}",
                spec_directory.display()
            ));
            continue;
        }
        let spec_entries =
            match repository.entries_bounded(&spec_directory, SPEC_DIRECTORY_ENTRY_LIMIT) {
                Ok(entries) => entries,
                Err(error) => {
                    snapshot.issues.push(format!(
                        "local spec directory must contain only spec.md: {spec_id}: {error}"
                    ));
                    continue;
                }
            };
        let Some(spec_entry) = spec_entries.first() else {
            snapshot
                .issues
                .push(format!("local spec file is missing: {spec_id}/spec.md"));
            continue;
        };
        if spec_entry.file_name() != "spec.md" {
            snapshot.issues.push(format!(
                "unsupported local spec entry: {spec_id}/{}",
                spec_entry.file_name().to_string_lossy()
            ));
            continue;
        }
        let relative_path = artifact.relative_path()?;
        read_local_artifact(
            repository,
            &spec_directory.join("spec.md"),
            &relative_path,
            spec_entry.file_type().is_file(),
            spec_entry.file_type().is_symlink(),
            snapshot,
        )?;
    }
    Ok(())
}

fn read_local_artifact(
    repository: &CapabilityRoot,
    path: &Path,
    relative_path: &str,
    is_file: bool,
    is_symlink: bool,
    snapshot: &mut ChangeCobLocalSnapshot,
) -> Result<(), Box<dyn Error>> {
    if is_symlink || !is_file {
        snapshot.issues.push(format!(
            "local artifact is not a safe regular file: {relative_path}"
        ));
        return Ok(());
    }
    let max_bytes = u64::try_from(MAX_ARTIFACT_BYTES)?;
    let bytes = match repository.read_bounded(path, max_bytes) {
        Ok(bytes) => bytes,
        Err(error) => {
            snapshot.issues.push(format!(
                "local artifact could not be read within limits: {relative_path}: {error}"
            ));
            return Ok(());
        }
    };
    match String::from_utf8(bytes) {
        Ok(content) => {
            snapshot.files.insert(relative_path.to_string(), content);
        }
        Err(_) => snapshot
            .issues
            .push(format!("local artifact is not UTF-8: {relative_path}")),
    }
    Ok(())
}

pub(crate) fn safe_existing_directory(
    repository: &CapabilityRoot,
    relative: &Path,
) -> Result<bool, io::Error> {
    match repository.symlink_metadata(relative) {
        Ok(metadata) => Ok(!metadata.file_type().is_symlink() && metadata.is_dir()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn path_exists(repository: &CapabilityRoot, relative: &Path) -> Result<bool, io::Error> {
    match repository.symlink_metadata(relative) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
