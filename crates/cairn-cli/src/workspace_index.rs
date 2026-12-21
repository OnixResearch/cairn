use std::{
    collections::BTreeMap,
    error::Error,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use cairn_core::workspace_index::{
    apply_index_updates, classify_workspace_path, plan_index_refresh, verify_index_freshness,
    IndexedFileKind, WorkspaceFileContent, WorkspaceFileInput, WorkspaceIndex,
    MAX_INDEXED_FILE_BYTES,
};
use serde_json::{json, Value};

use crate::support::{
    has_flag, path_string, print_json, read_option, reject_positional_arguments,
    reject_unknown_options_with_flags, resolve_under_root, with_portable_receipt_hash,
    CapabilityRoot, CapabilityRootKind,
};

const DEFAULT_INDEX_RELATIVE: &str = ".cairn/.cache/index.json";
const MAX_INDEX_JSON_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SCAN_DEPTH: usize = 64;
const MAX_SCAN_ENTRIES: usize = 32_768;
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn run_index(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let Some(subcommand) = args.first().cloned() else {
        return Err("index requires a subcommand: build, status, or verify".into());
    };
    let rest = args.into_iter().skip(1).collect::<Vec<_>>();
    match subcommand.as_str() {
        "build" => run_index_build(rest),
        "status" => run_index_verify(rest, "index status"),
        "verify" => run_index_verify(rest, "index verify"),
        other => Err(format!("unknown index subcommand: {other}").into()),
    }
}

fn run_index_build(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    reject_unknown_options_with_flags(&args, &["--root", "--out"], &["--rebuild"])?;
    reject_positional_arguments(&args)?;

    let root = read_option(args.clone(), "--root", ".");
    let out_opt = args
        .windows(2)
        .find(|w| w[0] == "--out")
        .map(|w| PathBuf::from(&w[1]));
    let rebuild = has_flag(&args, "--rebuild");

    let out_path = match out_opt {
        Some(p) => resolve_under_root(&root, p),
        None => root.join(DEFAULT_INDEX_RELATIVE),
    };

    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, &root)?;
    let scanned = scan_workspace_entries(&cap)?;
    let inputs: Vec<WorkspaceFileInput> = scanned.iter().map(|s| s.input.clone()).collect();

    let prior = if rebuild {
        None
    } else {
        read_optional_existing_index(&out_path)?
    };

    let plan = plan_index_refresh(prior.as_ref(), &inputs)?;
    let mut reparsed_contents = Vec::with_capacity(plan.reparsed_files.len());
    for rel_path in &plan.reparsed_files {
        let input = scanned
            .iter()
            .find(|s| &s.input.path == rel_path)
            .ok_or_else(|| format!("missing scanned entry for {rel_path}"))?;
        let text = read_bounded_utf8_no_symlink(&cap, Path::new(rel_path))?;
        reparsed_contents.push(WorkspaceFileContent {
            path: rel_path.clone(),
            size_bytes: input.input.size_bytes,
            blake3: input.input.blake3.clone(),
            kind: input.input.kind,
            text,
        });
    }

    let index = apply_index_updates(prior.as_ref(), &plan, &reparsed_contents)?;
    let serialized = serde_json::to_vec_pretty(&index)?;
    write_index_atomically(&out_path, &serialized)?;

    let receipt = with_portable_receipt_hash(
        &root,
        json!({
            "command": "index build",
            "schema_version": index.schema_version,
            "root": path_string(&root),
            "index_path": path_string(&out_path),
            "root_digest_blake3": index.root_digest_blake3,
            "file_count": index.files.len(),
            "requirement_count": index.requirements.len(),
            "marker_count": index.markers.len(),
            "change_count": index.changes.len(),
            "reused_files": plan.reused_files.len(),
            "reparsed_files": plan.reparsed_files.len(),
            "removed_files": plan.removed_files.len(),
            "valid": true,
        }),
    );
    print_json(receipt)
}

fn run_index_verify(args: Vec<String>, command_label: &str) -> Result<(), Box<dyn Error>> {
    reject_unknown_options_with_flags(&args, &["--root", "--index", "--out"], &[])?;
    reject_positional_arguments(&args)?;

    let root = read_option(args.clone(), "--root", ".");
    let index_opt = args
        .windows(2)
        .find(|w| w[0] == "--index" || w[0] == "--out")
        .map(|w| PathBuf::from(&w[1]));
    let index_path = match index_opt {
        Some(p) => resolve_under_root(&root, p),
        None => root.join(DEFAULT_INDEX_RELATIVE),
    };

    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, &root)?;
    let scanned = scan_workspace_entries(&cap)?;
    let inputs: Vec<WorkspaceFileInput> = scanned.iter().map(|s| s.input.clone()).collect();

    let (valid, status, issue, receipt_index) = match read_existing_index_required(&index_path) {
        Ok(index) => match verify_index_freshness(&index, &inputs) {
            Ok(()) => (true, "fresh", None, Some(index)),
            Err(err) => {
                let status = match &err {
                    cairn_core::workspace_index::WorkspaceIndexError::UnsupportedSchema(_)
                    | cairn_core::workspace_index::WorkspaceIndexError::CorruptedRootDigest {
                        ..
                    }
                    | cairn_core::workspace_index::WorkspaceIndexError::InvalidHash { .. } => {
                        "corrupted"
                    }
                    _ => "stale",
                };
                (false, status, Some(err.to_string()), Some(index))
            }
        },
        Err(err) => (false, "invalid_or_missing", Some(err.to_string()), None),
    };

    let receipt = build_verify_receipt(
        &root,
        &index_path,
        command_label,
        valid,
        status,
        issue.as_deref(),
        receipt_index.as_ref(),
        inputs.len(),
    );
    print_json(receipt)?;
    if !valid {
        if let Some(reason) = issue {
            eprintln!("error: workspace index verification failed ({status}): {reason}");
        }
        std::process::exit(1);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_verify_receipt(
    root: &Path,
    index_path: &Path,
    command_label: &str,
    valid: bool,
    status: &str,
    issue: Option<&str>,
    index: Option<&WorkspaceIndex>,
    workspace_file_count: usize,
) -> Value {
    with_portable_receipt_hash(
        root,
        json!({
            "command": command_label,
            "root": path_string(root),
            "index_path": path_string(index_path),
            "valid": valid,
            "status": status,
            "issue": issue,
            "workspace_file_count": workspace_file_count,
            "schema_version": index.map(|i| i.schema_version.as_str()),
            "root_digest_blake3": index.map(|i| i.root_digest_blake3.as_str()),
            "indexed_file_count": index.map(|i| i.files.len()),
            "requirement_count": index.map(|i| i.requirements.len()),
            "marker_count": index.map(|i| i.markers.len()),
            "change_count": index.map(|i| i.changes.len()),
        }),
    )
}

pub(crate) fn build_in_memory_workspace_index(
    root: &Path,
) -> Result<WorkspaceIndex, Box<dyn Error>> {
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, root)?;
    let scanned = scan_workspace_entries(&cap)?;
    let inputs: Vec<WorkspaceFileInput> = scanned.iter().map(|s| s.input.clone()).collect();
    let plan = plan_index_refresh(None, &inputs)?;
    let mut contents = Vec::with_capacity(plan.reparsed_files.len());
    for entry in &scanned {
        let text = read_bounded_utf8_no_symlink(&cap, Path::new(&entry.input.path))?;
        contents.push(WorkspaceFileContent {
            path: entry.input.path.clone(),
            size_bytes: entry.input.size_bytes,
            blake3: entry.input.blake3.clone(),
            kind: entry.input.kind,
            text,
        });
    }
    Ok(apply_index_updates(None, &plan, &contents)?)
}

struct ScannedFile {
    input: WorkspaceFileInput,
}

fn scan_workspace_entries(cap: &CapabilityRoot) -> Result<Vec<ScannedFile>, Box<dyn Error>> {
    let mut files = BTreeMap::new();
    let mut remaining_entries = MAX_SCAN_ENTRIES;
    walk_dir(cap, Path::new("."), 0, &mut remaining_entries, &mut files)?;
    Ok(files
        .into_values()
        .map(|input| ScannedFile { input })
        .collect())
}

fn walk_dir(
    cap: &CapabilityRoot,
    rel_dir: &Path,
    depth: usize,
    remaining_entries: &mut usize,
    out: &mut BTreeMap<String, WorkspaceFileInput>,
) -> Result<(), Box<dyn Error>> {
    if depth > MAX_SCAN_DEPTH {
        return Err(
            format!("workspace directory traversal exceeds max depth {MAX_SCAN_DEPTH}").into(),
        );
    }
    let mut entries = cap.entries_bounded(rel_dir, *remaining_entries)?;
    *remaining_entries = remaining_entries.saturating_sub(entries.len());
    entries.sort_by(|a, b| a.file_name().cmp(b.file_name()));

    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let child_rel = if rel_dir == Path::new(".") {
            PathBuf::from(&name)
        } else {
            rel_dir.join(&name)
        };
        let rel_str = child_rel.to_string_lossy().replace('\\', "/");

        if should_skip_workspace_entry(&rel_str, &name) {
            continue;
        }
        if entry.file_type().is_symlink() {
            return Err(format!("workspace index rejects symbolic link: {rel_str}").into());
        }
        if entry.file_type().is_dir() {
            walk_dir(cap, &child_rel, depth + 1, remaining_entries, out)?;
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        if !should_index_file(&rel_str) {
            continue;
        }
        let meta = cap.metadata_nofollow(&child_rel)?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(format!("workspace index rejects non-regular file: {rel_str}").into());
        }
        if meta.len() > MAX_INDEXED_FILE_BYTES {
            return Err(format!(
                "workspace file exceeds max indexed size ({MAX_INDEXED_FILE_BYTES} bytes): {rel_str}"
            )
            .into());
        }
        let text = read_bounded_utf8_no_symlink(cap, &child_rel)?;
        let size_bytes = text.len() as u64;
        let blake3 = cairn_core::verified::evidence::Blake3Hex::from_bytes(text.as_bytes());
        let kind = classify_workspace_path(&rel_str);
        out.insert(
            rel_str.clone(),
            WorkspaceFileInput {
                path: rel_str,
                size_bytes,
                blake3,
                kind,
            },
        );
    }
    Ok(())
}

pub(crate) fn read_bounded_utf8_no_symlink(
    cap: &CapabilityRoot,
    relative: &Path,
) -> Result<String, Box<dyn Error>> {
    let bytes = cap.read_bounded(relative, MAX_INDEXED_FILE_BYTES)?;
    String::from_utf8(bytes)
        .map_err(|err| format!("file is not valid UTF-8 ({}): {err}", relative.display()).into())
}

pub(crate) fn should_index_file(rel_str: &str) -> bool {
    let kind = classify_workspace_path(rel_str);
    match kind {
        IndexedFileKind::Spec
        | IndexedFileKind::ChangeProposal
        | IndexedFileKind::ChangeDesign
        | IndexedFileKind::ChangeTasks
        | IndexedFileKind::ChangeMetadata
        | IndexedFileKind::ChangeSpec => true,
        IndexedFileKind::Other => false,
        IndexedFileKind::Source => has_indexed_source_extension(rel_str),
    }
}

fn has_indexed_source_extension(rel_str: &str) -> bool {
    let Some(ext) = Path::new(rel_str).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext,
        "rs" | "ncl"
            | "nix"
            | "md"
            | "toml"
            | "txt"
            | "py"
            | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "go"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "sh"
    )
}

fn should_skip_workspace_entry(rel_str: &str, name: &str) -> bool {
    matches!(
        name,
        ".git" | "target" | "node_modules" | ".pi" | "artifacts"
    ) || rel_str == ".cairn/.cache"
        || rel_str == ".cairn/archive"
        || rel_str == "result"
        || rel_str.starts_with("result-")
}

fn read_optional_existing_index(path: &Path) -> Result<Option<WorkspaceIndex>, Box<dyn Error>> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let Some(file_name) = path.file_name() else {
        return Err("index output path must name a file".into());
    };
    let cap = match CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, parent) {
        Ok(cap) => cap,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    match cap.metadata_nofollow(Path::new(file_name)) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(format!(
                    "existing workspace index must be a regular non-symlink file: {}",
                    path.display()
                )
                .into());
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    }
    let bytes = cap.read_bounded(Path::new(file_name), MAX_INDEX_JSON_BYTES)?;
    let parsed: WorkspaceIndex = serde_json::from_slice(&bytes)
        .map_err(|err| format!("corrupted workspace index JSON {}: {err}", path.display()))?;
    Ok(Some(parsed))
}

fn read_existing_index_required(path: &Path) -> Result<WorkspaceIndex, Box<dyn Error>> {
    read_optional_existing_index(path)?
        .ok_or_else(|| format!("workspace index not found at {}", path.display()).into())
}

fn write_index_atomically(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    let (parent_cap, file_name) =
        CapabilityRoot::open_file_parent(CapabilityRootKind::Repository, path, true)?;
    // Re-open with nofollow to guarantee no symlink in the parent chain.
    let parent_dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let nofollow_parent =
        CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, parent_dir)?;

    if let Ok(meta) = nofollow_parent.metadata_nofollow(&file_name) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(format!(
                "refusing to overwrite non-regular or symlink index target: {}",
                path.display()
            )
            .into());
        }
    }

    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = PathBuf::from(format!(
        ".{}.tmp.{}.{}",
        file_name.to_string_lossy(),
        std::process::id(),
        seq
    ));
    parent_cap.write_new(&tmp_name, bytes)?;
    if let Err(err) = nofollow_parent.rename(&tmp_name, &nofollow_parent, &file_name) {
        let _ = nofollow_parent.remove_file(&tmp_name);
        return Err(err.into());
    }
    Ok(())
}
