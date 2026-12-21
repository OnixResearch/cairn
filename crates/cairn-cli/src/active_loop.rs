//! CLI shell adapters for Pillar #2:
//! - Active git-diff impact projection (`cairn check [CHANGE] --git-diff [RANGE]`)
//! - Typed Lattice Nickel verification DAG generation (`cairn workflow lattice-dag`)
//! - Kiln claim-scope synthesis & conflict check (`cairn footprints kiln-claims`)

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use bounded_exec::{
    CommandSpec, Disposition, EnvironmentMode, ExecutionLimits, Input, OutcomePolicy, RunRequest,
    TerminationScope,
};
use cairn_core::verified::active_loop::{
    generate_lattice_verification_dag, normalize_repo_path, parse_claim_units_ncl,
    project_git_diff_impact, synthesize_kiln_claim_scopes, validate_git_diff_range,
    validate_owner_repo, ChangeDependencyLink, ClaimUnitsManifest, ConcurrentChangeFootprint,
    DeclaredVerificationCheck, GitDiffImpactInput, GitDiffImpactReport, GitDiffTraceLink,
    KilnClaimSynthesisInput, LatticeDagInput, LatticeProbeSpec, LatticeTaskSpec,
    OpenAnnotationObservation,
};
use cairn_core::verified::ambient_annotations::{
    classify_span_freshness, parse_log, reduce_annotations, AmbientAnnotationsPolicy,
    ObservedSource, RecordDisposition,
};
use cairn_core::{
    blake3_hex, changes_dir, classify_traceability_coverage, validate_change_name, LifecycleLayout,
    Policy, TraceabilityProfile,
};
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use serde_json::{json, Value};

use crate::cli_core::extract_declared_footprint_units;
use crate::support::{
    detect_layout, find_change, path_string, print_json, read_change_dependency_graph, scan_repo,
    CapabilityRoot, CapabilityRootKind,
};
use crate::tracey::{collect_traceability_files_with_bound, selected_traceability_profile};

const MAX_GIT_STDOUT_BYTES: usize = 2 * 1024 * 1024;
const MAX_GIT_STDERR_BYTES: usize = 64 * 1024;
const MAX_SOURCE_READ_BYTES: u64 = 4 * 1024 * 1024;
const MAX_CLAIM_UNITS_BYTES: u64 = 256 * 1024;
const MAX_TASK_FILE_BYTES: u64 = 512 * 1024;
const MAX_PROBE_FILE_BYTES: u64 = 256 * 1024;
const MAX_PROBES_PER_CHANGE: usize = 128;
const MAX_QUAL_LOGS_SCAN: usize = 2_048;
const MAX_TEMP_PUBLISH_ATTEMPTS: usize = 64;

static PUBLISH_TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Pillar 2A Shell: Git-Diff Impact Projection for `cairn check --git-diff`
// ============================================================================

pub(crate) fn run_git_diff_impact(
    root: &Path,
    layout: LifecycleLayout,
    policy: &Policy,
    change: Option<&str>,
    diff_range: Option<&str>,
) -> Result<GitDiffImpactReport, Box<dyn Error>> {
    let range = match diff_range {
        Some(raw) => validate_git_diff_range(raw)?,
        None => "HEAD".to_string(),
    };

    let changed_paths = git_diff_changed_paths(root, &range)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, root)?;
    let trace_links = collect_repo_trace_links(root, &cap, policy, &changed_paths)?;

    let footprint_units = if let Some(change_id) = change {
        validate_change_name(change_id)?;
        let _ = find_change(root.to_path_buf(), layout, change_id)?;
        let extraction = extract_declared_footprint_units(&cap, layout, change_id);
        if let Some(err) = extraction.errors.first() {
            return Err(format!(
                "invalid footprint declaration for `{change_id}`: {}",
                err["error"].as_str().unwrap_or("unreadable footprint")
            )
            .into());
        }
        extraction.units
    } else {
        Vec::new()
    };

    let open_annotations = collect_open_annotations(&cap, root, policy, &changed_paths)?;
    let declared_checks = collect_declared_checks(&cap, layout, policy, change, &footprint_units)?;

    let report = project_git_diff_impact(&GitDiffImpactInput {
        change: change.map(str::to_string),
        diff_range: range,
        changed_paths,
        trace_links,
        declared_checks,
        open_annotations,
        footprint_units,
    })?;

    Ok(report)
}

fn resolve_executable(program: &str) -> Result<String, Box<dyn Error>> {
    let path = std::env::var_os("PATH")
        .ok_or_else(|| format!("PATH is unavailable while resolving `{program}`"))?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Ok(candidate.to_string_lossy().to_string());
        }
    }
    Err(format!("executable `{program}` not found on PATH").into())
}

fn run_git_readonly(root: &Path, args: &[&str]) -> Result<Vec<u8>, Box<dyn Error>> {
    let git_exe = resolve_executable("git")?;
    let request = RunRequest {
        command: CommandSpec {
            program: git_exe.into(),
            args: args.iter().map(|s| (*s).into()).collect(),
            current_dir: root.into(),
            environment_mode: EnvironmentMode::Clear,
            environment: vec![
                ("GIT_TERMINAL_PROMPT".into(), "0".into()),
                ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
                ("LC_ALL".into(), "C".into()),
            ],
            input: Input::Null,
        },
        limits: ExecutionLimits {
            timeout_ms: 15_000,
            stdin_max_bytes: 1,
            stdout_max_bytes: MAX_GIT_STDOUT_BYTES,
            stderr_max_bytes: MAX_GIT_STDERR_BYTES,
            poll_interval_ms: 10,
            teardown_timeout_ms: 500,
        },
        termination_scope: TerminationScope::ProcessGroup,
        outcome_policy: OutcomePolicy::new(vec![0], true, true)
            .map_err(|_| "git outcome policy rejected")?,
    };
    let output =
        bounded_exec::run(request).map_err(|err| format!("git execution failed: {err:?}"))?;
    if output.disposition != Disposition::Succeeded {
        let stderr = String::from_utf8_lossy(&output.stderr.bytes);
        return Err(format!(
            "git {} failed ({:?}): {}",
            args.first().copied().unwrap_or_default(),
            output.disposition,
            stderr.trim()
        )
        .into());
    }
    if output.stdout.truncated {
        return Err("git output exceeded bounded stdout limit".into());
    }
    Ok(output.stdout.bytes)
}

fn git_diff_changed_paths(root: &Path, range: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let safe_range = validate_git_diff_range(range)?;
    let stdout = run_git_readonly(
        root,
        &[
            "diff",
            "--name-only",
            "--no-ext-diff",
            "--no-renames",
            "-z",
            &safe_range,
            "--",
        ],
    )?;
    let mut paths = Vec::new();
    for entry in stdout.split(|b| *b == 0).filter(|slice| !slice.is_empty()) {
        let raw =
            std::str::from_utf8(entry).map_err(|_| "git diff emitted non-UTF-8 repository path")?;
        paths.push(normalize_repo_path(raw)?);
    }
    Ok(paths)
}

fn collect_repo_trace_links(
    root: &Path,
    cap: &CapabilityRoot,
    policy: &Policy,
    changed_paths: &[String],
) -> Result<Vec<GitDiffTraceLink>, Box<dyn Error>> {
    let profile: TraceabilityProfile = match selected_traceability_profile(policy, None) {
        Ok(p) => p,
        Err(_) => return Ok(Vec::new()),
    };
    let mut evidence_files = collect_traceability_files_with_bound(
        root,
        &profile.evidence_sources,
        Some(2 * 1024 * 1024),
    )?;
    let mut seen: BTreeSet<String> = evidence_files.iter().map(|f| f.path.clone()).collect();
    for changed in changed_paths {
        if seen.contains(changed) {
            continue;
        }
        let Ok(rel) = cap.relative(Path::new(changed)) else {
            continue;
        };
        if let Ok(bytes) = cap.read_bounded(&rel, 2 * 1024 * 1024) {
            if let Ok(text) = String::from_utf8(bytes) {
                seen.insert(changed.clone());
                evidence_files.push(cairn_core::TraceabilityFile {
                    path: changed.clone(),
                    text,
                });
            }
        }
    }
    let report = classify_traceability_coverage(&profile, &[], &evidence_files);
    let mut links = Vec::new();
    for (requirement_id, occurrences) in report.all_references {
        for occ in occurrences {
            links.push(GitDiffTraceLink {
                requirement_id: requirement_id.clone(),
                verb: occ.verb,
                path: occ.path,
                line: occ.line,
            });
        }
    }
    Ok(links)
}

fn collect_open_annotations(
    cap: &CapabilityRoot,
    root: &Path,
    policy: &Policy,
    changed_paths: &[String],
) -> Result<Vec<OpenAnnotationObservation>, Box<dyn Error>> {
    let ann_policy = AmbientAnnotationsPolicy::from_policy_value(&policy.raw)?;
    let mut candidate_logs = BTreeSet::new();

    for path in changed_paths {
        let sidecar = PathBuf::from(format!("{path}.qual"));
        if let Ok(rel) = cap.relative(&sidecar) {
            if log_exists_nofollow(cap, &rel)? {
                candidate_logs.insert(rel);
            }
        }
        if let Some(parent) = Path::new(path)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            let dir_log = parent.join(".qual");
            if let Ok(rel) = cap.relative(&dir_log) {
                if log_exists_nofollow(cap, &rel)? {
                    candidate_logs.insert(rel);
                }
            }
        }
    }
    let root_log = PathBuf::from(".qual");
    if log_exists_nofollow(cap, &root_log)? {
        candidate_logs.insert(root_log);
    }
    if let Some(logs) = policy
        .raw
        .get("annotation_drift")
        .and_then(|v| v.get("logs"))
        .and_then(Value::as_array)
    {
        for entry in logs.iter().take(MAX_QUAL_LOGS_SCAN) {
            if let Some(raw) = entry.as_str() {
                let rel = cap.relative(Path::new(raw))?;
                if log_exists_nofollow(cap, &rel)? {
                    candidate_logs.insert(rel);
                }
            }
        }
    }

    let mut observations = Vec::new();
    let mut source_cache: BTreeMap<String, ObservedSource> = BTreeMap::new();
    for log_rel in candidate_logs {
        let bytes = cap.read_bounded(&log_rel, ann_policy.max_log_bytes as u64)?;
        let parsed = parse_log(&bytes, &ann_policy)?;
        let mut commit_refs = BTreeSet::new();
        for rec in parsed.records() {
            if let RecordDisposition::Annotation(ann) = &rec.disposition {
                if let Some(r) = &ann.git_ref {
                    commit_refs.insert(r.clone());
                }
            }
        }
        let observed_commits = observe_git_commits_readonly(root, &commit_refs);
        let graph = reduce_annotations(&parsed, &ann_policy, &observed_commits)?;
        for thread in graph.threads {
            if !thread.open {
                continue;
            }
            let observed = source_cache
                .entry(thread.subject.clone())
                .or_insert_with(|| observe_source_nofollow(cap, &thread.subject));
            let freshness = classify_span_freshness(thread.span.as_ref(), observed)?;
            observations.push(OpenAnnotationObservation {
                annotation_id: thread.tip_id,
                kind: thread.kind,
                subject: thread.subject,
                message: thread.message,
                freshness,
                start_line: thread.span.as_ref().map(|s| s.start_line),
                end_line: thread.span.as_ref().map(|s| s.end_line),
                needs_decision: thread.needs_decision,
            });
        }
    }
    Ok(observations)
}

fn log_exists_nofollow(cap: &CapabilityRoot, rel: &Path) -> Result<bool, Box<dyn Error>> {
    match cap.metadata_nofollow(rel) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(format!(
                    "unsafe annotation log `{}`: symlink or non-regular file",
                    rel.display()
                )
                .into());
            }
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("failed to inspect annotation log `{}`: {e}", rel.display()).into()),
    }
}

fn observe_git_commits_readonly(root: &Path, refs: &BTreeSet<String>) -> BTreeMap<String, bool> {
    let mut out = BTreeMap::new();
    for git_ref in refs {
        let Some(oid) = git_ref.strip_prefix("git:") else {
            out.insert(git_ref.clone(), false);
            continue;
        };
        if oid.is_empty() || oid.starts_with('-') || !oid.chars().all(|c| c.is_ascii_hexdigit()) {
            out.insert(git_ref.clone(), false);
            continue;
        }
        let target = format!("{oid}^{{commit}}");
        let ok = run_git_readonly(root, &["cat-file", "-e", &target]).is_ok();
        out.insert(git_ref.clone(), ok);
    }
    out
}

fn observe_source_nofollow(cap: &CapabilityRoot, subject: &str) -> ObservedSource {
    if subject.contains("://") {
        return ObservedSource::Missing;
    }
    let Ok(rel) = cap.relative(Path::new(subject)) else {
        return ObservedSource::Diagnostic(format!("unsafe subject path `{subject}`"));
    };
    match cap.read_bounded(&rel, MAX_SOURCE_READ_BYTES) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => ObservedSource::Available(text),
            Err(_) => ObservedSource::Diagnostic("source file is not valid UTF-8".to_string()),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => ObservedSource::Missing,
        Err(e) => ObservedSource::Diagnostic(format!("source unreadable or unsafe: {e}")),
    }
}

fn collect_declared_checks(
    cap: &CapabilityRoot,
    layout: LifecycleLayout,
    policy: &Policy,
    change: Option<&str>,
    footprint_units: &[String],
) -> Result<Vec<DeclaredVerificationCheck>, Box<dyn Error>> {
    let mut checks = vec![DeclaredVerificationCheck {
        check_id: "cairn-validate".to_string(),
        command: "cairn validate --root .".to_string(),
        requirements: Vec::new(),
        scope_paths: Vec::new(),
        mandatory: true,
    }];

    if let Some(change_id) = change {
        checks.push(DeclaredVerificationCheck {
            check_id: format!("cairn-gate-tasks-{change_id}"),
            command: format!("cairn gate tasks {change_id} --root ."),
            requirements: Vec::new(),
            scope_paths: footprint_units.to_vec(),
            mandatory: true,
        });
        for probe in read_change_probe_checks(cap, layout, change_id, footprint_units)? {
            checks.push(probe);
        }
    }

    if let Some(cmds) = policy
        .raw
        .get("release_readiness_policy")
        .and_then(|v| v.get("required_external_commands"))
        .and_then(Value::as_array)
    {
        for (idx, cmd) in cmds.iter().enumerate() {
            if let Some(cmd_str) = cmd.as_str() {
                checks.push(DeclaredVerificationCheck {
                    check_id: format!("policy-gate-{idx}"),
                    command: cmd_str.to_string(),
                    requirements: Vec::new(),
                    scope_paths: Vec::new(),
                    mandatory: true,
                });
            }
        }
    }

    Ok(checks)
}

fn read_change_probe_checks(
    cap: &CapabilityRoot,
    layout: LifecycleLayout,
    change_id: &str,
    footprint_units: &[String],
) -> Result<Vec<DeclaredVerificationCheck>, Box<dyn Error>> {
    let probes_dir = PathBuf::from(format!("{}/{change_id}/probes", changes_dir(layout)));
    let entries = match cap.entries_bounded(&probes_dir, MAX_PROBES_PER_CHANGE) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };

    let mut checks = Vec::new();
    for entry in entries {
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if !name.ends_with(".json") {
            continue;
        }
        let rel = probes_dir.join(entry.file_name());
        let bytes = cap.read_bounded(&rel, MAX_PROBE_FILE_BYTES)?;
        let val: Value = serde_json::from_slice(&bytes)?;
        let id = val
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_else(|| name.trim_end_matches(".json"))
            .to_string();
        let reqs = val
            .get("requirements")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let cmd = val
            .get("command")
            .and_then(|c| c.get("argv"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("cairn probe run --root . --probe-file {}", rel.display()));

        checks.push(DeclaredVerificationCheck {
            check_id: id,
            command: cmd,
            requirements: reqs,
            scope_paths: footprint_units.to_vec(),
            mandatory: true,
        });
    }
    Ok(checks)
}

// ============================================================================
// Pillar 2B Shell: `cairn workflow lattice-dag <change>`
// ============================================================================

pub(crate) fn run_workflow_lattice_dag(
    root: &Path,
    change: &str,
    out: Option<&Path>,
    execute: bool,
) -> Result<Value, Box<dyn Error>> {
    validate_change_name(change)?;
    let layout = detect_layout(root).layout;
    let _ = find_change(root.to_path_buf(), layout, change)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, root)?;

    let change_rel = format!("{}/{change}", changes_dir(layout));
    let tasks = read_change_tasks(&cap, &PathBuf::from(&change_rel).join("tasks.md"))?;
    let probes = read_change_lattice_probes(&cap, &PathBuf::from(&change_rel).join("probes"))?;
    let extraction = extract_declared_footprint_units(&cap, layout, change);
    if let Some(err) = extraction.errors.first() {
        return Err(format!(
            "invalid footprint declaration for `{change}`: {}",
            err["error"].as_str().unwrap_or("unreadable footprint")
        )
        .into());
    }

    let mut rust_crates = BTreeSet::new();
    for unit in &extraction.units {
        if let Some(rest) = unit.strip_prefix("crates/") {
            if let Some(krate) = rest.split('/').next().filter(|s| !s.is_empty()) {
                rust_crates.insert(krate.to_string());
            }
        }
    }

    let meta_path = PathBuf::from(&change_rel).join("metadata.json");
    let mut include_octet = false;
    match cap.read_bounded(&meta_path, MAX_TASK_FILE_BYTES) {
        Ok(bytes) => {
            if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                if val.get("include_octet").and_then(Value::as_bool) == Some(true) {
                    include_octet = true;
                }
                if let Some(crates) = val.get("crates").and_then(Value::as_array) {
                    for entry in crates {
                        if let Some(s) = entry.as_str() {
                            let name = s.strip_prefix("crates/").unwrap_or(s);
                            if !name.is_empty() && !name.contains('/') {
                                rust_crates.insert(name.to_string());
                            }
                        }
                    }
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }

    let dag = generate_lattice_verification_dag(&LatticeDagInput {
        change_id: change.to_string(),
        tasks,
        probes,
        rust_crates: rust_crates.into_iter().collect(),
        include_octet,
    })?;

    let default_out = PathBuf::from(format!("{change_rel}/verification.lattice.ncl"));
    let out_rel = match out {
        Some(path) => resolve_out_relative(&cap, root, path)?,
        None => cap.relative(&default_out)?,
    };

    if execute {
        atomic_publish_bytes(&cap, &out_rel, dag.ncl_source.as_bytes())?;
    }

    Ok(json!({
        "schema_version": dag.schema_version,
        "command": "workflow lattice-dag",
        "change": dag.change_id,
        "workflow_name": dag.workflow_name,
        "dry_run": !execute,
        "mutated": execute,
        "out_path": path_string(&out_rel),
        "ncl_blake3": dag.ncl_blake3,
        "node_count": dag.node_count,
        "edge_count": dag.edge_count,
        "rust_crates": dag.rust_crates,
        "probe_ids": dag.probe_ids,
        "task_ids": dag.task_ids,
        "ncl": dag.ncl_source,
        "non_claims": dag.non_claims,
    }))
}

fn resolve_out_relative(
    cap: &CapabilityRoot,
    root: &Path,
    out: &Path,
) -> Result<PathBuf, Box<dyn Error>> {
    if out.is_absolute() || out.starts_with(root) {
        Ok(cap.relative_from_display_path(out)?)
    } else {
        Ok(cap.relative(out)?)
    }
}

fn read_change_tasks(
    cap: &CapabilityRoot,
    tasks_rel: &Path,
) -> Result<Vec<LatticeTaskSpec>, Box<dyn Error>> {
    let bytes = match cap.read_bounded(tasks_rel, MAX_TASK_FILE_BYTES) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let text = std::str::from_utf8(&bytes)?;
    let mut tasks = Vec::new();
    let mut idx = 0usize;
    for line in text.lines() {
        let trimmed = line.trim();
        let (completed, rest) = if let Some(r) = trimmed.strip_prefix("- [x]") {
            (true, r.trim())
        } else if let Some(r) = trimmed.strip_prefix("- [X]") {
            (true, r.trim())
        } else if let Some(r) = trimmed.strip_prefix("- [ ]") {
            (false, r.trim())
        } else {
            continue;
        };
        idx += 1;
        let parallel = rest.contains("[parallel]");
        let id = extract_tag_value(rest, "[task:").unwrap_or_else(|| format!("task-{idx}"));
        tasks.push(LatticeTaskSpec {
            id,
            title: rest.to_string(),
            completed,
            parallel,
        });
    }
    Ok(tasks)
}

fn extract_tag_value(text: &str, prefix: &str) -> Option<String> {
    let start = text.find(prefix)? + prefix.len();
    let end = text[start..].find(']')?;
    let val = text[start..start + end].trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

fn read_change_lattice_probes(
    cap: &CapabilityRoot,
    probes_dir: &Path,
) -> Result<Vec<LatticeProbeSpec>, Box<dyn Error>> {
    let entries = match cap.entries_bounded(probes_dir, MAX_PROBES_PER_CHANGE) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut probes = Vec::new();
    for entry in entries {
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if !name.ends_with(".json") {
            continue;
        }
        let rel = probes_dir.join(entry.file_name());
        let bytes = cap.read_bounded(&rel, MAX_PROBE_FILE_BYTES)?;
        let val: Value = serde_json::from_slice(&bytes)?;
        let id = val
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_else(|| name.trim_end_matches(".json"))
            .to_string();
        let command = val
            .get("command")
            .and_then(|c| c.get("argv"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .filter(|argv| !argv.is_empty())
            .unwrap_or_else(|| {
                vec![
                    "cairn".to_string(),
                    "probe".to_string(),
                    "run".to_string(),
                    "--root".to_string(),
                    ".".to_string(),
                    "--probe-file".to_string(),
                    path_string(&rel),
                ]
            });
        let description = val
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        probes.push(LatticeProbeSpec {
            id,
            command,
            description,
        });
    }
    Ok(probes)
}

fn open_dir_nofollow_ensure(
    cap: &CapabilityRoot,
    rel_dir: &Path,
    create: bool,
) -> Result<cap_std::fs::Dir, Box<dyn Error>> {
    let mut current = cap.open_dir_nofollow(Path::new("."))?;
    for component in rel_dir.components() {
        let Component::Normal(segment) = component else {
            continue;
        };
        match current.symlink_metadata(segment) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err(format!(
                        "unsafe output directory component `{}`: symlink or non-directory",
                        segment.to_string_lossy()
                    )
                    .into());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound && create => {
                current.create_dir(segment)?;
            }
            Err(e) => return Err(e.into()),
        }
        current = current.open_dir_nofollow(segment)?;
    }
    Ok(current)
}

fn atomic_publish_bytes(
    cap: &CapabilityRoot,
    rel: &Path,
    bytes: &[u8],
) -> Result<(), Box<dyn Error>> {
    let rel = cap.relative(rel)?;
    let parent_rel = rel
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let leaf = rel
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .ok_or("invalid output filename")?;

    let dir = open_dir_nofollow_ensure(cap, parent_rel, true)?;
    if let Ok(meta) = dir.symlink_metadata(leaf) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("unsafe output destination: symlink or non-regular file".into());
        }
    }

    let content_tag = &blake3_hex(bytes)[..16];
    let pid = std::process::id();
    let mut opts = cap_std::fs::OpenOptions::new();
    opts.write(true).create_new(true).follow(FollowSymlinks::No);

    let mut chosen_tmp: Option<(String, cap_std::fs::File)> = None;
    for _ in 0..MAX_TEMP_PUBLISH_ATTEMPTS {
        let seq = PUBLISH_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let candidate = format!(".{leaf}.tmp.{pid}.{seq}.{content_tag}");
        match dir.open_with(&candidate, &opts) {
            Ok(file) => {
                chosen_tmp = Some((candidate, file));
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    let (tmp_name, mut file) =
        chosen_tmp.ok_or("failed to allocate exclusive temporary file for atomic publish")?;

    let write_res: Result<(), Box<dyn Error>> = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        dir.rename(&tmp_name, &dir, leaf)?;
        if let Ok(d) = dir.open(".") {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = dir.remove_file(&tmp_name);
        return Err(err);
    }
    Ok(())
}

// ============================================================================
// Pillar 2C Shell: `cairn footprints kiln-claims <change>`
// ============================================================================

pub(crate) fn run_footprints_kiln_claims(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let mut change: Option<String> = None;
    let mut root: Option<String> = None;
    let mut repo: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--root" => {
                let val = args
                    .get(i + 1)
                    .filter(|v| !v.is_empty() && !v.starts_with('-'))
                    .ok_or("--root requires a value")?;
                if root.replace(val.clone()).is_some() {
                    return Err("duplicate option: --root".into());
                }
                i += 2;
            }
            "--repo" => {
                let val = args
                    .get(i + 1)
                    .filter(|v| !v.is_empty() && !v.starts_with('-'))
                    .ok_or("--repo requires a value")?;
                if repo.replace(val.clone()).is_some() {
                    return Err("duplicate option: --repo".into());
                }
                i += 2;
            }
            other if other.starts_with('-') => {
                return Err(
                    format!("unknown option for `cairn footprints kiln-claims`: {other}").into(),
                );
            }
            positional => {
                if positional.is_empty() {
                    return Err("change name cannot be empty".into());
                }
                if change.replace(positional.to_string()).is_some() {
                    return Err(format!(
                        "unexpected positional argument `{positional}` for `cairn footprints kiln-claims`"
                    )
                    .into());
                }
                i += 1;
            }
        }
    }

    let change_id = change
        .ok_or("usage: cairn footprints kiln-claims <change> [--root PATH] [--repo OWNER/REPO]")?;
    validate_change_name(&change_id)?;

    let root_path = PathBuf::from(root.as_deref().unwrap_or("."));
    let layout = detect_layout(&root_path).layout;
    let _ = find_change(root_path.clone(), layout, &change_id)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &root_path)?;

    let (manifest, manifest_source) =
        match cap.read_bounded(Path::new(".cairn/claim-units.ncl"), MAX_CLAIM_UNITS_BYTES) {
            Ok(bytes) => {
                let text = std::str::from_utf8(&bytes)?;
                (parse_claim_units_ncl(text)?, ".cairn/claim-units.ncl")
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (
                ClaimUnitsManifest::standard_crate_fallback(),
                "fallback-standard-crate-units",
            ),
            Err(e) => return Err(format!("failed to read .cairn/claim-units.ncl: {e}").into()),
        };

    let resolved_repo = match repo {
        Some(raw) => validate_owner_repo(&raw)?,
        None => infer_owner_repo_from_git(&root_path).unwrap_or_else(|| "local/repo".to_string()),
    };

    let status = scan_repo(root_path.clone(), layout)?;
    let graph = read_change_dependency_graph(&root_path, layout)?;

    let mut target_footprint = Vec::new();
    let mut other_changes = Vec::new();
    for ch in &status.changes {
        let extraction = extract_declared_footprint_units(&cap, layout, &ch.name);
        if let Some(err) = extraction.errors.first() {
            return Err(format!(
                "invalid footprint declaration for `{}`: {}",
                ch.name,
                err["error"].as_str().unwrap_or("unreadable footprint")
            )
            .into());
        }
        if ch.name == change_id {
            target_footprint = extraction.units;
        } else {
            other_changes.push(ConcurrentChangeFootprint {
                change_id: ch.name.clone(),
                footprint_paths: extraction.units,
            });
        }
    }

    let dependency_edges = graph
        .edges
        .into_iter()
        .map(|edge| ChangeDependencyLink {
            dependent: edge.dependent,
            dependency: edge.dependency,
        })
        .collect();

    let report = synthesize_kiln_claim_scopes(&KilnClaimSynthesisInput {
        repo: resolved_repo,
        target_change: change_id,
        target_footprint,
        manifest,
        other_changes,
        dependency_edges,
    })?;

    print_json(json!({
        "schema_version": report.schema_version,
        "command": "footprints kiln-claims",
        "zero_write": true,
        "manifest_source": manifest_source,
        "repo": report.repo,
        "change": report.target_change,
        "exclusive_units": report.exclusive_units,
        "kiln_scopes": report.kiln_scopes,
        "kiln_fleet_claim_args": report.kiln_fleet_claim_args,
        "shared_append_paths": report.shared_append_paths,
        "excluded_generated_paths": report.excluded_generated_paths,
        "unmapped_paths": report.unmapped_paths,
        "conflicts": report.conflicts,
        "has_conflicts": report.has_conflicts,
        "non_claims": report.non_claims,
    }))?;

    if report.has_conflicts {
        return Err(
            "unresolved Kiln claim-scope overlap detected against concurrent open change(s)".into(),
        );
    }
    Ok(())
}

fn infer_owner_repo_from_git(root: &Path) -> Option<String> {
    let stdout = run_git_readonly(root, &["remote", "get-url", "origin"]).ok()?;
    let url = std::str::from_utf8(&stdout).ok()?.trim();
    parse_owner_repo_from_remote_url(url)
}

fn parse_owner_repo_from_remote_url(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let path_part = if let Some((_, rest)) = trimmed.split_once("://") {
        rest.split_once('/')?.1
    } else if let Some((_, rest)) = trimmed.split_once(':') {
        rest
    } else {
        return None;
    };
    let mut parts = path_part.rsplit('/');
    let repo = parts.next()?;
    let owner = parts.next()?;
    validate_owner_repo(&format!("{owner}/{repo}")).ok()
}
