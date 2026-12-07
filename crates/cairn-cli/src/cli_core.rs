//! Tier-1 core CLI consolidation (`new`, `next`, `check`, `land`), grouped
//! specialist namespaces (`collab`, `advisory`), shell completions, per-subcommand
//! `--help`, and Levenshtein typo suggestions.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use cairn_core::{
    build_archive_plan_for_effect_with_dependency_blockers, build_change_dependency_graph,
    build_sync_plan_for_effect_with_dependency_blockers, canonical_json_hash,
    dependency_blockers_for_change, next_ready_change, GateStage, LifecycleLayout, Policy,
    CURRENT_POLICY_SCHEMA_VERSION,
};
use serde_json::{json, Value};

use crate::{
    adr::run_adr,
    collaboration::run_collaboration,
    concurrent_change_footprints, convergence,
    cross_repo_dependencies::{
        cross_repo_blockers, evaluate_change_cross_repo_dependencies, load_cross_repo_evidence,
    },
    developer_experience::run_scaffold_change,
    native::{create_change_with_profile, validation_with_policy},
    policy_exception::run_policy_exception,
    probe::observe_gate_probes,
    prose,
    radicle_change::run_cob,
    readiness::readiness_value,
    refinement_typed_dependencies,
    release_decision::run_release,
    requirement_consistency, revision_classification,
    rfd::run_rfd,
    scoped_claim_derivations,
    semantic_review::run_review,
    source_review,
    support::{
        archive_mutation_manifest, collect_archived_change_ids, detect_layout,
        execute_archive_plan_with_date, execute_sync_snapshots, file_content_manifest, find_change,
        has_flag, is_archive_date, load_sync_merge_snapshots, mutation_gate_blockers, path_string,
        print_json, read_change_dependency_graph, read_existing_bounded_text_no_symlink,
        read_gate_snapshot, reject_positional_arguments, reject_unknown_options_with_flags,
        resolve_archive_destination, scan_repo, sync_changed_paths, sync_merge_bindings,
        sync_merge_blockers, sync_mutation_manifest, tree_content_paths,
        with_portable_receipt_hash, CapabilityRoot, CapabilityRootKind,
    },
    support_maintenance, typed_requirement_contracts,
    vo::run_vo,
    workflow_obligations,
};

pub(crate) const ALL_TOP_LEVEL_COMMANDS: &[&str] = &[
    // Tier-1 core & agent orientation
    "agents",
    "new",
    "next",
    "check",
    "land",
    "collab",
    "advisory",
    "completions",
    // Existing lifecycle & specialist commands
    "init",
    "setup",
    "change",
    "check-evidence",
    "claim-derivation",
    "support-maintenance",
    "refinement",
    "source-review",
    "requirement-contract",
    "footprints",
    "convergence",
    "revision",
    "requirement-analysis",
    "prose",
    "compact",
    "template",
    "scaffold",
    "discover-specs",
    "spec",
    "implementation-ready",
    "drain-plan",
    "status",
    "store",
    "context",
    "config",
    "doctor",
    "validate",
    "view",
    "workflow",
    "obligation",
    "readiness",
    "observe",
    "adoption",
    "workset",
    "release-readiness",
    "release-decision",
    "release-evidence",
    "release-run",
    "lifecycle",
    "lifecycle-patterns",
    "determinism",
    "developer-loop",
    "agent",
    "agent-benchmark",
    "adr",
    "agent-receipt",
    "evidence",
    "evidence-manifest",
    "hash-policy",
    "registry",
    "requirement-registry",
    "policy",
    "policy-exception",
    "preserves-corpus",
    "probe",
    "runtime-evidence",
    "rfd",
    "verification-obligation",
    "collaboration",
    "cob",
    "selected-work",
    "state-machine-receipt",
    "traceability",
    "tracey",
    "verification-impact",
    "review",
    "steel-orchestration",
    "test-harness",
    "toolchain-profile",
    "workspace-contract",
    "rename-classification",
    "migrate",
    "mcp",
    "gate",
    "gate-context",
    "sync",
    "archive",
    "receipt-preserves-diff",
    "receipt-verify-content-hash",
];

// ---------------------------------------------------------------------------
// 1. cairn new
// ---------------------------------------------------------------------------

pub(crate) fn run_new(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let mut name: Option<String> = None;
    let mut request: Option<String> = None;
    let mut request_file: Option<String> = None;
    let mut profile: Option<String> = None;
    let mut domain: Option<String> = None;
    let mut root: Option<String> = None;
    let mut policy_path: Option<String> = None;
    let mut execute = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--execute" => {
                if execute {
                    return Err("duplicate option: --execute".into());
                }
                execute = true;
                i += 1;
            }
            "--request" | "--request-file" | "--profile" | "--domain" | "--root" | "--policy" => {
                let val = take_value(&args, i, arg)?;
                match arg.as_str() {
                    "--request" => set_once(&mut request, val, "--request")?,
                    "--request-file" => set_once(&mut request_file, val, "--request-file")?,
                    "--profile" => set_once(&mut profile, val, "--profile")?,
                    "--domain" => set_once(&mut domain, val, "--domain")?,
                    "--root" => set_once(&mut root, val, "--root")?,
                    "--policy" => set_once(&mut policy_path, val, "--policy")?,
                    _ => unreachable!(),
                }
                i += 2;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option for `cairn new`: {other}").into());
            }
            positional => {
                if positional.is_empty() {
                    return Err("`cairn new` requires a non-empty change name".into());
                }
                if name.is_some() {
                    return Err(format!("unexpected argument: {positional}").into());
                }
                name = Some(positional.to_string());
                i += 1;
            }
        }
    }

    let change_name = name.ok_or(
        "usage: cairn new <name> [--request TEXT] [--profile PROFILE] [--root PATH] [--execute]",
    )?;
    let root_path = PathBuf::from(root.as_deref().unwrap_or("."));

    if request.is_some() || request_file.is_some() {
        if profile.is_some() || policy_path.is_some() {
            return Err(
                "`cairn new --request` delegates to scaffold and cannot combine with --profile or --policy"
                    .into(),
            );
        }
        let mut forwarded = vec!["--root".to_string(), path_string(&root_path)];
        if let Some(req) = request {
            forwarded.push("--request".to_string());
            forwarded.push(req);
        }
        if let Some(req_file) = request_file {
            forwarded.push("--request-file".to_string());
            forwarded.push(req_file);
        }
        if let Some(dom) = domain {
            forwarded.push("--domain".to_string());
            forwarded.push(dom);
        }
        if execute {
            forwarded.push("--execute".to_string());
        }
        return run_scaffold_change(forwarded, &change_name);
    }

    if domain.is_some() {
        return Err("`--domain` requires `--request` or `--request-file`".into());
    }

    let mut policy_args = Vec::new();
    if let Some(path) = policy_path {
        policy_args.push("--policy".to_string());
        policy_args.push(path);
    }
    let selected_policy = crate::project_policy::load(&root_path, &policy_args)?;
    let mut receipt = create_change_with_profile(
        &root_path,
        &change_name,
        profile.as_deref(),
        &selected_policy.policy,
    )?;
    receipt["policy_selection"] = selected_policy.selection;
    print_json(with_portable_receipt_hash(&root_path, receipt))
}

// ---------------------------------------------------------------------------
// 2. cairn next
// ---------------------------------------------------------------------------

pub(crate) fn run_next(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let mut root: Option<String> = None;
    let mut policy_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--root" => {
                let val = take_value(&args, i, "--root")?;
                set_once(&mut root, val, "--root")?;
                i += 2;
            }
            "--policy" => {
                let val = take_value(&args, i, "--policy")?;
                set_once(&mut policy_path, val, "--policy")?;
                i += 2;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option for `cairn next`: {other}").into());
            }
            positional => {
                return Err(format!("unexpected argument for `cairn next`: {positional}").into());
            }
        }
    }

    let root_path = PathBuf::from(root.as_deref().unwrap_or("."));
    let selected = detect_layout(&root_path);
    let status = scan_repo(root_path.clone(), selected.layout)?;
    let archived_changes = collect_archived_change_ids(&root_path, selected.layout)?;
    let graph = build_change_dependency_graph(&status.changes, &archived_changes);
    let summary = next_ready_change(&graph);

    let mut impl_input = json!({ "root": path_string(&root_path) });
    if let Some(policy) = &policy_path {
        impl_input["policy"] = json!(policy);
    }
    let implementation_ready = crate::mcp::implementation_ready(&impl_input).ok();

    let recommended_action = if let Some(ready) = &summary.ready {
        format!("cairn readiness {ready} --root {}", path_string(&root_path))
    } else if status.changes.is_empty() {
        format!("cairn new <name> --root {}", path_string(&root_path))
    } else {
        format!("cairn check --root {}", path_string(&root_path))
    };

    let receipt = json!({
        "command": "next",
        "root": path_string(&root_path),
        "layout": cairn_core::layout_name(selected.layout),
        "active_changes": status.changes.iter().map(|c| &c.name).collect::<Vec<_>>(),
        "spec_count": status.specs.len(),
        "ready_change": summary.ready,
        "blocked": summary.blocked.iter().map(|b| json!({
            "change": b.change,
            "blockers": b.blockers,
        })).collect::<Vec<_>>(),
        "drain_order": graph.drain_order,
        "graph_valid": graph.valid,
        "implementation_ready": implementation_ready,
        "recommended_action": recommended_action,
    });
    print_json(with_portable_receipt_hash(&root_path, receipt))
}

// ---------------------------------------------------------------------------
// 3. cairn check [--merge-safety] [--strict]
// ---------------------------------------------------------------------------

pub(crate) fn run_check(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let mut change: Option<String> = None;
    let mut root: Option<String> = None;
    let mut policy_path: Option<String> = None;
    let mut merge_safety = false;
    let mut strict = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--root" => {
                let val = take_value(&args, i, "--root")?;
                set_once(&mut root, val, "--root")?;
                i += 2;
            }
            "--policy" => {
                let val = take_value(&args, i, "--policy")?;
                set_once(&mut policy_path, val, "--policy")?;
                i += 2;
            }
            "--merge-safety" => {
                merge_safety = true;
                i += 1;
            }
            "--strict" => {
                strict = true;
                i += 1;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option for `cairn check`: {other}").into());
            }
            positional => {
                if positional.is_empty() {
                    return Err("change name cannot be empty".into());
                }
                if change.is_some() {
                    return Err(
                        format!("unexpected argument for `cairn check`: {positional}").into(),
                    );
                }
                change = Some(positional.to_string());
                i += 1;
            }
        }
    }

    let root_path = PathBuf::from(root.as_deref().unwrap_or("."));
    let mut policy_args = Vec::new();
    if let Some(path) = &policy_path {
        policy_args.push("--policy".to_string());
        policy_args.push(path.clone());
    }
    let selected_policy = match crate::project_policy::load(&root_path, &policy_args) {
        Ok(loaded) => loaded,
        Err(load_err) if merge_safety => {
            let selected = detect_layout(&root_path);
            let cli_version = env!("CARGO_PKG_VERSION");
            let raw_policy = policy_path
                .as_deref()
                .and_then(|path| {
                    read_existing_bounded_text_no_symlink(
                        Path::new(path),
                        cairn_core::verified::consumer_bootstrap::MAX_ARTIFACT_BYTES,
                        "policy",
                    )
                    .ok()
                })
                .filter(|text| !text.is_empty())
                .and_then(|text| serde_json::from_str::<Value>(&text).ok());
            let policy_schema_version = raw_policy
                .as_ref()
                .and_then(|v| v.get("policy_schema_compatibility"))
                .and_then(|v| v.get("schema_version"))
                .and_then(Value::as_str);
            let min_cairn_version = raw_policy
                .as_ref()
                .and_then(|v| v.get("min_cairn_version"))
                .and_then(Value::as_str);
            let receipt = json!({
                "command": "check",
                "root": path_string(&root_path),
                "layout": cairn_core::layout_name(selected.layout),
                "valid": false,
                "zero_write": true,
                "policy_error": load_err.to_string(),
                "merge_safety": {
                    "passed": false,
                    "overlaps": [],
                    "policy_pin": {
                        "compatible": false,
                        "cli_version": cli_version,
                        "expected_schema_version": CURRENT_POLICY_SCHEMA_VERSION,
                        "policy_schema_version": policy_schema_version,
                        "min_cairn_version": min_cairn_version,
                        "error": load_err.to_string(),
                    },
                    "non_claims": [
                        "merge-safety checks declared footprints and policy pins only; it does not prove semantic commutativity or merge correctness"
                    ],
                },
            });
            print_json(receipt)?;
            return Err(load_err);
        }
        Err(load_err) => return Err(load_err),
    };
    let policy = &selected_policy.policy;

    let validation = validation_with_policy(root_path.clone(), policy, &[])?;
    let selected = detect_layout(&root_path);
    let doctor_dirs = json!({
        "native_layout_present": root_path.join(cairn_core::layout_root(LifecycleLayout::Native)).exists(),
        "specs_dir_present": root_path.join(cairn_core::specs_dir(selected.layout)).exists(),
        "changes_dir_present": root_path.join(cairn_core::changes_dir(selected.layout)).exists(),
        "archive_dir_present": root_path.join(cairn_core::archive_dir(selected.layout)).exists(),
    });

    let change_check = if let Some(change_name) = &change {
        let mut r_input = json!({
            "change": change_name,
            "root": path_string(&root_path),
        });
        if let Some(path) = &policy_path {
            r_input["policy"] = json!(path);
        }
        let readiness = readiness_value(&r_input)?;
        let change_status = find_change(root_path.clone(), selected.layout, change_name)?;
        let snapshot = read_gate_snapshot(&root_path, selected.layout, change_status)?;
        let profile_context = crate::workflow::load_workflow_profile_context(
            &root_path,
            selected.layout,
            change_name,
            policy,
        )?;
        let gates = [
            ("proposal", GateStage::Proposal),
            ("design", GateStage::Design),
            ("tasks", GateStage::Tasks),
        ]
        .into_iter()
        .map(|(label, stage)| {
            let report = profile_context.gate_report(&snapshot, stage, policy);
            json!({
                "stage": label,
                "verdict": report.verdict,
                "issue_count": report.issues.len(),
                "issues": report.issues.iter().map(|i| json!({"code": i.code, "message": i.message})).collect::<Vec<_>>(),
            })
        })
        .collect::<Vec<_>>();
        Some(json!({
            "change": change_name,
            "readiness": readiness,
            "gates": gates,
        }))
    } else {
        None
    };

    let merge_safety_report = if merge_safety {
        Some(evaluate_merge_safety(&root_path, selected.layout, policy)?)
    } else {
        None
    };

    let validation_ok = validation["valid"].as_bool() == Some(true);
    let merge_safety_ok = merge_safety_report
        .as_ref()
        .is_none_or(|report| report["passed"].as_bool() == Some(true));
    let overall_valid = validation_ok && merge_safety_ok;

    let receipt = json!({
        "command": "check",
        "root": path_string(&root_path),
        "layout": cairn_core::layout_name(selected.layout),
        "valid": overall_valid,
        "zero_write": true,
        "policy_selection": selected_policy.selection,
        "doctor": doctor_dirs,
        "validation": validation,
        "change_check": change_check,
        "merge_safety": merge_safety_report,
    });
    print_json(with_portable_receipt_hash(&root_path, receipt))?;

    if merge_safety && !merge_safety_ok {
        return Err(
            "merge-safety check failed: overlapping concurrent footprints, unreadable declarations, or policy pin mismatch"
                .into(),
        );
    }
    if strict && !overall_valid {
        return Err("cairn check --strict failed".into());
    }
    Ok(())
}

fn evaluate_merge_safety(
    root: &Path,
    layout: LifecycleLayout,
    policy: &Policy,
) -> Result<Value, Box<dyn Error>> {
    let status = scan_repo(root.to_path_buf(), layout)?;
    let graph = read_change_dependency_graph(root, layout)?;
    let cap_root = CapabilityRoot::open(CapabilityRootKind::Repository, root)?;

    let mut footprints: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut declaration_errors: Vec<Value> = Vec::new();
    for change in &status.changes {
        let extraction = extract_declared_footprint_units(&cap_root, layout, &change.name);
        footprints.insert(change.name.clone(), extraction.units);
        declaration_errors.extend(extraction.errors);
    }

    // Build transitive dependency reachability from graph.edges.
    let mut adj: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for edge in &graph.edges {
        adj.entry(edge.dependent.as_str())
            .or_default()
            .insert(edge.dependency.as_str());
    }

    let names: Vec<String> = footprints.keys().cloned().collect();
    let mut overlaps = Vec::new();
    for i in 0..names.len() {
        for j in (i + 1)..names.len() {
            let a = &names[i];
            let b = &names[j];
            if has_dependency_path(&adj, a, b) || has_dependency_path(&adj, b, a) {
                continue;
            }
            let units_a = &footprints[a];
            let units_b = &footprints[b];
            let mut conflicts = BTreeSet::new();
            for ua in units_a {
                for ub in units_b {
                    if units_overlap(ua, ub) {
                        conflicts.insert(format!("{ua} <-> {ub}"));
                    }
                }
            }
            if !conflicts.is_empty() {
                overlaps.push(json!({
                    "change_a": a,
                    "change_b": b,
                    "overlapping_units": conflicts.into_iter().collect::<Vec<_>>(),
                }));
            }
        }
    }

    // Policy/tool version pin parity check (kiln#111).
    let cli_version = env!("CARGO_PKG_VERSION");
    let schema_compat = policy.policy_schema_compatibility.as_ref();
    let schema_compatible = match schema_compat {
        Some(compat) => compat.schema_version == CURRENT_POLICY_SCHEMA_VERSION,
        None => false,
    };
    let min_cairn_version = policy
        .raw
        .get("min_cairn_version")
        .and_then(Value::as_str)
        .map(str::to_string);
    let min_version_ok = min_cairn_version
        .as_deref()
        .is_none_or(|min_v| semver_leq(min_v, cli_version));
    let pin_compatible = schema_compatible && min_version_ok;

    // Optional skills/cairn/SKILL.md CLI parity check when present in repo.
    let skill_path = Path::new("skills/cairn/SKILL.md");
    let skill_parity = match cap_root.read_bounded(skill_path, 256 * 1024) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let mentions_cairn = text.contains("cairn ");
            json!({ "present": true, "valid": mentions_cairn })
        }
        Err(_) => json!({ "present": false, "valid": true }),
    };

    let passed = overlaps.is_empty()
        && declaration_errors.is_empty()
        && pin_compatible
        && skill_parity["valid"].as_bool() == Some(true);

    Ok(json!({
        "passed": passed,
        "active_changes": names.len(),
        "declared_footprints": footprints,
        "declaration_errors": declaration_errors,
        "overlaps": overlaps,
        "policy_pin": {
            "compatible": pin_compatible,
            "cli_version": cli_version,
            "expected_schema_version": CURRENT_POLICY_SCHEMA_VERSION,
            "policy_schema_version": schema_compat.map(|c| c.schema_version.as_str()),
            "min_cairn_version": min_cairn_version,
        },
        "skill_parity": skill_parity,
        "non_claims": [
            "merge-safety checks declared footprints and policy pins only; it does not prove semantic commutativity or merge correctness"
        ],
    }))
}

struct FootprintExtraction {
    units: Vec<String>,
    errors: Vec<Value>,
}

fn extract_declared_footprint_units(
    root: &CapabilityRoot,
    layout: LifecycleLayout,
    change: &str,
) -> FootprintExtraction {
    let base = format!("{}/{change}", cairn_core::changes_dir(layout));
    let mut units = BTreeSet::new();
    let mut errors = Vec::new();

    // 1. footprint.json
    let fp_path = PathBuf::from(&base).join("footprint.json");
    match root.read_bounded(&fp_path, 256 * 1024) {
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(val) => collect_footprint_strings(&val, &mut units),
            Err(err) => errors.push(json!({
                "change": change,
                "path": path_string(&fp_path),
                "error": format!("malformed JSON in footprint declaration: {err}"),
            })),
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => errors.push(json!({
            "change": change,
            "path": path_string(&fp_path),
            "error": format!("unreadable footprint declaration: {err}"),
        })),
    }

    // 2. metadata.json fields
    let meta_path = PathBuf::from(&base).join("metadata.json");
    match root.read_bounded(&meta_path, 256 * 1024) {
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(val) => {
                for key in [
                    "footprints",
                    "footprint",
                    "claim_units",
                    "scopes",
                    "paths",
                    "crates",
                ] {
                    if let Some(sub) = val.get(key) {
                        collect_footprint_strings(sub, &mut units);
                    }
                }
            }
            Err(err) => errors.push(json!({
                "change": change,
                "path": path_string(&meta_path),
                "error": format!("malformed JSON in metadata declaration: {err}"),
            })),
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => errors.push(json!({
            "change": change,
            "path": path_string(&meta_path),
            "error": format!("unreadable metadata declaration: {err}"),
        })),
    }

    // 3. proposal.md / design.md explicit `Footprint:` / `Scopes:` / `## Footprint` lines
    for doc in ["proposal.md", "design.md"] {
        let doc_path = PathBuf::from(&base).join(doc);
        match root.read_bounded(&doc_path, 256 * 1024) {
            Ok(bytes) => match std::str::from_utf8(&bytes) {
                Ok(text) => extract_markdown_footprint_units(text, &mut units),
                Err(err) => errors.push(json!({
                    "change": change,
                    "path": path_string(&doc_path),
                    "error": format!("invalid UTF-8 in footprint declaration: {err}"),
                })),
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => errors.push(json!({
                "change": change,
                "path": path_string(&doc_path),
                "error": format!("unreadable footprint declaration: {err}"),
            })),
        }
    }

    FootprintExtraction {
        units: units.into_iter().collect(),
        errors,
    }
}

fn collect_footprint_strings(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::String(s) => {
            if let Some(norm) = normalize_unit(s) {
                out.insert(norm);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_footprint_strings(item, out);
            }
        }
        Value::Object(map) => {
            for key in [
                "units",
                "paths",
                "crates",
                "scopes",
                "interfaces",
                "files",
                "path",
                "unit",
                "scope",
            ] {
                if let Some(v) = map.get(key) {
                    collect_footprint_strings(v, out);
                }
            }
        }
        _ => {}
    }
}

fn extract_markdown_footprint_units(text: &str, out: &mut BTreeSet<String>) {
    let mut in_footprint_section = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#').trim().to_ascii_lowercase();
            in_footprint_section = heading == "footprint"
                || heading == "footprints"
                || heading == "declared footprint"
                || heading == "claim units";
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        let explicit_prefix = lower.starts_with("footprint:")
            || lower.starts_with("footprints:")
            || lower.starts_with("claim-units:")
            || lower.starts_with("claim_units:")
            || lower.starts_with("scopes:");
        if explicit_prefix {
            if let Some((_, rest)) = trimmed.split_once(':') {
                for token in rest.split([',', ' ']) {
                    let clean = token.trim().trim_matches('`');
                    if let Some(norm) = normalize_unit(clean) {
                        out.insert(norm);
                    }
                }
            }
        } else if in_footprint_section && (trimmed.starts_with("- ") || trimmed.starts_with("* ")) {
            let body = trimmed[2..].trim();
            if let Some(first_token) = body.split_whitespace().next() {
                let clean = first_token.trim_matches('`').trim_end_matches(':');
                if let Some(norm) = normalize_unit(clean) {
                    out.insert(norm);
                }
            }
        }
    }
}

fn normalize_unit(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('`').trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let trimmed = trimmed.strip_prefix("./").unwrap_or(trimmed);
    if trimmed.is_empty() {
        Some(".".to_string())
    } else {
        Some(trimmed.to_string())
    }
}

fn units_overlap(a: &str, b: &str) -> bool {
    if a == "." || b == "." || a == b {
        return true;
    }
    b.strip_prefix(a).is_some_and(|rest| rest.starts_with('/'))
        || a.strip_prefix(b).is_some_and(|rest| rest.starts_with('/'))
}

fn has_dependency_path(adj: &BTreeMap<&str, BTreeSet<&str>>, start: &str, target: &str) -> bool {
    let mut visited = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(node) = stack.pop() {
        if node == target && visited.contains(node) {
            return true;
        }
        if let Some(neighbors) = adj.get(node) {
            for &next in neighbors {
                if next == target {
                    return true;
                }
                if visited.insert(next) {
                    stack.push(next);
                }
            }
        }
    }
    false
}

fn semver_leq(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Option<(u64, u64, u64)> {
        let mut p = s.split('.');
        let x = p.next()?.parse::<u64>().ok()?;
        let y = p.next()?.parse::<u64>().ok()?;
        let z = p.next()?.parse::<u64>().ok()?;
        if p.next().is_some() {
            return None;
        }
        Some((x, y, z))
    };
    match (parse(a), parse(b)) {
        (Some(va), Some(vb)) => va <= vb,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// 4. cairn land <change> [--date YYYY-MM-DD | --today] [--execute]
// ---------------------------------------------------------------------------

pub(crate) fn run_land(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let mut change: Option<String> = None;
    let mut root: Option<String> = None;
    let mut policy_path: Option<String> = None;
    let mut explicit_date: Option<String> = None;
    let mut evidence_inputs: Vec<PathBuf> = Vec::new();
    let mut evidence_input_strings: Vec<String> = Vec::new();
    let mut use_today = false;
    let mut execute = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--root" => {
                let val = take_value(&args, i, "--root")?;
                set_once(&mut root, val, "--root")?;
                i += 2;
            }
            "--policy" => {
                let val = take_value(&args, i, "--policy")?;
                set_once(&mut policy_path, val, "--policy")?;
                i += 2;
            }
            "--cross-repo-evidence" => {
                let val = take_value(&args, i, "--cross-repo-evidence")?;
                evidence_inputs.push(PathBuf::from(&val));
                evidence_input_strings.push(val);
                i += 2;
            }
            "--date" => {
                let val = take_value(&args, i, "--date")?;
                if !is_archive_date(&val) {
                    return Err(format!("invalid --date: expected YYYY-MM-DD, got {val:?}").into());
                }
                set_once(&mut explicit_date, val, "--date")?;
                i += 2;
            }
            "--today" => {
                if use_today {
                    return Err("duplicate option: --today".into());
                }
                use_today = true;
                i += 1;
            }
            "--execute" => {
                if execute {
                    return Err("duplicate option: --execute".into());
                }
                execute = true;
                i += 1;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option for `cairn land`: {other}").into());
            }
            positional => {
                if positional.is_empty() {
                    return Err("`cairn land` requires a non-empty change name".into());
                }
                if change.is_some() {
                    return Err(
                        format!("unexpected argument for `cairn land`: {positional}").into(),
                    );
                }
                change = Some(positional.to_string());
                i += 1;
            }
        }
    }

    if use_today && explicit_date.is_some() {
        return Err("cannot combine `--date` and `--today`".into());
    }

    let change_name = change.ok_or(
        "usage: cairn land <change> [--root PATH] [--policy PATH] [--cross-repo-evidence FILE|DIR ...] [--date YYYY-MM-DD | --today] [--execute]",
    )?;
    let root_path = PathBuf::from(root.as_deref().unwrap_or("."));
    let date_override = if use_today {
        Some(today_utc_yyyy_mm_dd()?)
    } else {
        explicit_date
    };

    let mut policy_args = Vec::new();
    if let Some(path) = &policy_path {
        policy_args.push("--policy".to_string());
        policy_args.push(path.clone());
    }
    let selected_policy = crate::project_policy::load(&root_path, &policy_args)?;
    let policy = &selected_policy.policy;
    let policy_hash = canonical_json_hash(&policy.raw);
    let selected = detect_layout(&root_path);

    let change_status = find_change(root_path.clone(), selected.layout, &change_name)?;
    let dependency_graph = read_change_dependency_graph(&root_path, selected.layout)?;
    let loaded_evidence = load_cross_repo_evidence(&root_path, &evidence_inputs);
    let cross_repo_report = evaluate_change_cross_repo_dependencies(
        &change_status,
        &loaded_evidence.summaries,
        &policy_hash,
    );

    let mut r_input = json!({
        "change": change_name,
        "root": path_string(&root_path),
    });
    if let Some(path) = &policy_path {
        r_input["policy"] = json!(path);
    } else if selected_policy.selection["source"].as_str() == Some("project") {
        if let Some(locator) = selected_policy.selection["locator"].as_str() {
            r_input["policy"] = json!(path_string(root_path.join(locator)));
        }
    }
    let readiness_evidence_paths = evidence_input_strings
        .iter()
        .filter(|raw| {
            let p = Path::new(raw);
            !p.is_absolute()
                && !p
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
                && !root_path.join(p).is_dir()
        })
        .cloned()
        .collect::<Vec<_>>();
    let has_external_cross_repo_evidence =
        readiness_evidence_paths.len() != evidence_input_strings.len();
    if !readiness_evidence_paths.is_empty() {
        r_input["cross_repo_evidence"] = json!(readiness_evidence_paths);
    }
    let readiness = readiness_value(&r_input)?;

    let mut dependency_blockers = dependency_blockers_for_change(&dependency_graph, &change_name);
    dependency_blockers.extend(cross_repo_blockers(
        &change_status,
        &loaded_evidence.summaries,
        &policy_hash,
    ));
    dependency_blockers.extend(loaded_evidence.issues.iter().cloned());
    dependency_blockers.sort();
    dependency_blockers.dedup();
    let profile_context = crate::workflow::load_workflow_profile_context(
        &root_path,
        selected.layout,
        &change_name,
        policy,
    )?;
    let profile_blockers = if profile_context.selection.compatibility_fallback {
        Vec::new()
    } else {
        profile_context.completion_blockers()
    };

    let mut sync_plan = build_sync_plan_for_effect_with_dependency_blockers(
        &change_status,
        &dependency_blockers,
        &profile_context.schema.spec_effect,
    );
    let base_sync_unblocked = !sync_plan.blocked;
    sync_plan.reasons.extend(profile_blockers.clone());
    let merge_snapshots =
        load_sync_merge_snapshots(&root_path, selected.layout, &change_name, &sync_plan)?;
    sync_plan
        .reasons
        .extend(sync_merge_blockers(&root_path, &merge_snapshots));
    if policy.sync_require_gate && base_sync_unblocked {
        sync_plan.reasons.extend(mutation_gate_blockers(
            &root_path,
            selected.layout,
            &change_status,
            GateStage::Tasks,
            policy,
        )?);
    }
    sync_plan.reasons.sort();
    sync_plan.reasons.dedup();
    sync_plan.blocked = !sync_plan.reasons.is_empty();
    if sync_plan.blocked {
        sync_plan.actions.clear();
    }

    let mut archive_plan = build_archive_plan_for_effect_with_dependency_blockers(
        &change_status,
        &dependency_blockers,
        &profile_context.schema.spec_effect,
    );
    let base_archive_unblocked = !archive_plan.blocked;
    archive_plan.reasons.extend(profile_blockers);
    if policy.archive_require_gate && base_archive_unblocked {
        archive_plan.reasons.extend(mutation_gate_blockers(
            &root_path,
            selected.layout,
            &change_status,
            GateStage::Tasks,
            policy,
        )?);
    }
    let archive_destination = resolve_archive_destination(
        &root_path,
        selected.layout,
        &change_name,
        date_override.as_deref(),
    )?;
    if archive_destination.exists() || archive_destination.symlink_metadata().is_ok() {
        archive_plan.reasons.push(format!(
            "archive destination already exists: {}",
            archive_destination.display()
        ));
    }
    archive_plan.reasons.sort();
    archive_plan.reasons.dedup();
    archive_plan.blocked = !archive_plan.reasons.is_empty();
    if archive_plan.blocked {
        archive_plan.actions.clear();
    }

    let probe_binding =
        observe_gate_probes(&root_path, selected.layout, &change_name, policy).binding;
    let ignore_readiness_cross_repo = has_external_cross_repo_evidence
        && cross_repo_report.valid
        && loaded_evidence.issues.is_empty();
    let readiness_blockers =
        collect_land_readiness_blockers(&readiness, ignore_readiness_cross_repo);

    let mut blocked = sync_plan.blocked || archive_plan.blocked || !readiness_blockers.is_empty();
    let mut reasons = Vec::new();
    reasons.extend(sync_plan.reasons.iter().cloned());
    reasons.extend(archive_plan.reasons.iter().cloned());
    reasons.extend(readiness_blockers);
    reasons.sort();
    reasons.dedup();

    let mut sync_mutated = false;
    let mut archive_mutated = false;
    let mut sync_manifest = Value::Null;
    let mut archive_manifest = Value::Null;
    let mut archived_to: Option<String> = None;

    if execute && !blocked {
        let mut runtime_blocker: Option<String> = None;
        let current_policy = crate::project_policy::load(&root_path, &policy_args)?;
        if current_policy.selection != selected_policy.selection {
            runtime_blocker = Some("selected project policy changed after preflight".to_string());
        }
        if runtime_blocker.is_none() {
            let current_profile = crate::workflow::load_workflow_profile_context(
                &root_path,
                selected.layout,
                &change_name,
                policy,
            )?;
            if current_profile.profile_identity_hash != profile_context.profile_identity_hash {
                runtime_blocker =
                    Some("workflow profile facts changed after preflight".to_string());
            }
        }
        if runtime_blocker.is_none() {
            let current_evidence = load_cross_repo_evidence(&root_path, &evidence_inputs);
            let current_report = evaluate_change_cross_repo_dependencies(
                &change_status,
                &current_evidence.summaries,
                &policy_hash,
            );
            if !current_evidence.issues.is_empty()
                || current_report.receipt_hash != cross_repo_report.receipt_hash
                || !current_report.valid
            {
                runtime_blocker = Some(
                    "cross-repo dependency evidence changed or failed after preflight".to_string(),
                );
            }
        }
        if runtime_blocker.is_none() {
            let current_probe =
                observe_gate_probes(&root_path, selected.layout, &change_name, policy);
            if !current_probe.issues.is_empty() || current_probe.binding != probe_binding {
                runtime_blocker = Some(
                    "gate tasks: probe evidence changed or failed after preflight".to_string(),
                );
            }
        }
        if runtime_blocker.is_none()
            && (archive_destination.exists() || archive_destination.symlink_metadata().is_ok())
        {
            runtime_blocker = Some(format!(
                "archive destination already exists: {}",
                archive_destination.display()
            ));
        }

        if let Some(reason) = runtime_blocker {
            blocked = true;
            reasons.push(reason.clone());
            reasons.sort();
            reasons.dedup();
            sync_plan.blocked = true;
            sync_plan.reasons.push(reason.clone());
            sync_plan.reasons.sort();
            sync_plan.reasons.dedup();
            sync_plan.actions.clear();
            archive_plan.blocked = true;
            archive_plan.reasons.push(reason);
            archive_plan.reasons.sort();
            archive_plan.reasons.dedup();
            archive_plan.actions.clear();
        } else {
            let changed_paths = sync_changed_paths(&merge_snapshots);
            let before_sync = file_content_manifest(&root_path, &changed_paths);
            let changed_files = execute_sync_snapshots(&merge_snapshots)?;
            sync_mutated = changed_files > 0;
            if sync_mutated {
                sync_manifest = sync_mutation_manifest(&root_path, &merge_snapshots, &before_sync);
            }

            let archive_source = PathBuf::from(&change_status.path);
            let before_paths = tree_content_paths(&root_path, &archive_source)
                .unwrap_or_else(|_| vec![archive_source.clone()]);
            let before_archive = file_content_manifest(&root_path, &before_paths);
            let dest = execute_archive_plan_with_date(
                &root_path,
                selected.layout,
                &change_name,
                &change_status.path,
                date_override.as_deref(),
            )?;
            archive_mutated = true;
            archived_to = Some(path_string(&dest));
            archive_manifest =
                archive_mutation_manifest(&root_path, &archive_source, &dest, &before_archive);
        }
    }

    let merge_bindings = sync_merge_bindings(&root_path, &merge_snapshots);
    let receipt = json!({
        "command": "land",
        "change": change_name,
        "root": path_string(&root_path),
        "layout": cairn_core::layout_name(selected.layout),
        "dry_run": !execute,
        "executed": execute && !blocked,
        "mutated": sync_mutated || archive_mutated,
        "blocked": blocked,
        "reasons": reasons,
        "archive_date": date_override,
        "archived_to": archived_to,
        "policy": policy.name,
        "policy_hash": policy_hash,
        "policy_selection": selected_policy.selection,
        "cross_repo_dependencies": cross_repo_report.to_json(),
        "cross_repo_evidence_issues": loaded_evidence.issues,
        "readiness": readiness,
        "sync": {
            "blocked": sync_plan.blocked,
            "mutated": sync_mutated,
            "reasons": sync_plan.reasons,
            "merge_preflight": merge_bindings,
            "mutation_manifest": sync_manifest,
        },
        "archive": {
            "blocked": archive_plan.blocked,
            "mutated": archive_mutated,
            "reasons": archive_plan.reasons,
            "mutation_manifest": archive_manifest,
        },
    });
    print_json(with_portable_receipt_hash(&root_path, receipt))
}

fn collect_land_readiness_blockers(
    readiness: &Value,
    ignore_cross_repo_blockers: bool,
) -> Vec<String> {
    let mut blockers = Vec::new();
    if readiness["valid"].as_bool() != Some(true) {
        blockers.push("readiness validation failed".to_string());
    }
    if let Some(diagnostics) = readiness["diagnostics"].as_array() {
        for diagnostic in diagnostics {
            if let Some(msg) = diagnostic.as_str() {
                blockers.push(format!("readiness diagnostic: {msg}"));
            }
        }
    }
    if let Some(items) = readiness["blockers"].as_array() {
        for item in items {
            let stage = item["stage"].as_str().unwrap_or("unknown");
            let code = item["code"].as_str().unwrap_or("unknown");
            let message = item["message"].as_str().unwrap_or("blocked");
            if stage == "completion" && code == "observation.unavailable" {
                continue;
            }
            if ignore_cross_repo_blockers && message.contains("cross_repo_dependency.") {
                continue;
            }
            blockers.push(format!("readiness {stage}: {code}: {message}"));
        }
    }
    if let Some(stages) = readiness["stages"].as_array() {
        for stage in stages {
            let stage_name = stage["stage"].as_str().unwrap_or("unknown");
            let state = stage["state"].as_str().unwrap_or("unavailable");
            if matches!(stage_name, "artifact" | "proposal" | "design" | "tasks")
                && !matches!(state, "ready" | "not_applicable")
            {
                blockers.push(format!("readiness {stage_name}: state is {state}"));
            }
            if matches!(stage_name, "sync" | "archive") {
                if let Some(stage_reasons) = stage["decision"]["reasons"].as_array() {
                    for reason in stage_reasons {
                        if let Some(msg) = reason.as_str() {
                            if ignore_cross_repo_blockers && msg.contains("cross_repo_dependency.")
                            {
                                continue;
                            }
                            blockers.push(msg.to_string());
                        }
                    }
                }
            }
        }
    }
    blockers.sort();
    blockers.dedup();
    blockers
}

fn today_utc_yyyy_mm_dd() -> Result<String, Box<dyn Error>> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "system clock is before UNIX epoch")?
        .as_secs();
    let days = i64::try_from(secs / 86_400)?;
    // Howard Hinnant civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    Ok(format!("{year:04}-{m:02}-{d:02}"))
}

// ---------------------------------------------------------------------------
// 5. Grouped namespaces: cairn collab & cairn advisory
// ---------------------------------------------------------------------------

pub(crate) fn run_collab(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let Some(sub) = args.first().map(String::as_str) else {
        print_collab_help();
        return Ok(());
    };
    if matches!(sub, "--help" | "-h" | "help") {
        print_collab_help();
        return Ok(());
    }
    let rest = args[1..].to_vec();
    match sub {
        "rfd" => run_rfd(rest),
        "adr" => run_adr(rest),
        "vo" | "verification-obligation" => run_vo(rest),
        "release-decision" => run_release(rest),
        "policy-exception" => run_policy_exception(rest),
        "cob" => run_cob(rest),
        "collaboration" => run_collaboration(rest),
        "import" | "status" | "checkout" | "update" | "conflicts" | "resolve" => {
            run_collaboration(args)
        }
        "review" => run_review(rest),
        "source-review" => source_review::run(rest),
        unknown => Err(format!(
            "unknown collab subcommand: {unknown}\n\nrun `cairn collab --help` for grouped collaboration commands"
        )
        .into()),
    }
}

pub(crate) fn run_advisory(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let Some(sub) = args.first().map(String::as_str) else {
        print_advisory_help();
        return Ok(());
    };
    if matches!(sub, "--help" | "-h" | "help") {
        print_advisory_help();
        return Ok(());
    }
    let rest = args[1..].to_vec();
    match sub {
        "claim-derivation" => scoped_claim_derivations::run(rest),
        "support-maintenance" => support_maintenance::run(rest),
        "refinement" => refinement_typed_dependencies::run(rest),
        "revision" => revision_classification::run(rest),
        "requirement-analysis" => requirement_consistency::run(rest),
        "obligation" => workflow_obligations::run(rest),
        "footprints" => concurrent_change_footprints::run(rest),
        "convergence" => convergence::run(rest),
        "requirement-contract" => typed_requirement_contracts::run(rest),
        "prose" => run_advisory_prose(rest),
        unknown => Err(format!(
            "unknown advisory subcommand: {unknown}\n\nrun `cairn advisory --help` for grouped advisory commands"
        )
        .into()),
    }
}

fn run_advisory_prose(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let Some((command, options)) = args.split_first() else {
        return Err("advisory prose requires check, verify, or profiles export --check".into());
    };
    match command.as_str() {
        "check" | "verify" => prose::run(args),
        "profiles" if options.first().is_some_and(|option| option == "export") => {
            let export_args = &options[1..];
            reject_unknown_options_with_flags(
                export_args,
                &["--source", "--output"],
                &["--check"],
            )?;
            reject_positional_arguments(export_args)?;
            if !has_flag(export_args, "--check") {
                return Err(
                    "`cairn advisory` is read-only; `prose profiles export` requires `--check` under `advisory` (use `cairn prose profiles export` to write)"
                        .into(),
                );
            }
            prose::run(args)
        }
        _ => Err(
            "`cairn advisory prose` is read-only; use `check`, `verify`, or `profiles export --check`"
                .into(),
        ),
    }
}

fn print_collab_help() {
    println!(
        "usage: cairn collab <subcommand> [args]\n\n\
         Grouped collaboration & governance commands:\n  \
           rfd ...                    RFC/RFD discussion documents\n  \
           adr ...                    Architecture Decision Records\n  \
           vo ...                     Verification obligations\n  \
           release-decision ...       Release decision records\n  \
           policy-exception ...       Policy exception workflow\n  \
           cob ...                    Git COB collaboration store\n  \
           import|status|checkout|update|conflicts|resolve ...\n  \
           review ...                 Semantic review receipts\n  \
           source-review ...          Signed source review attachments"
    );
}

fn print_advisory_help() {
    println!(
        "usage: cairn advisory <subcommand> [args]\n\n\
         Grouped read-only advisory analysis commands (non-authoritative):\n  \
           claim-derivation ...       Scoped claim derivation explanation\n  \
           support-maintenance ...    Support maintenance explanation\n  \
           refinement ...             Typed dependency refinement analysis\n  \
           revision ...               Advisory revision classification\n  \
           requirement-analysis ...   Bounded requirement consistency\n  \
           obligation ...             Shared workflow obligations\n  \
           footprints ...             Concurrent change compatibility\n  \
           convergence ...            Convergence analysis\n  \
           requirement-contract ...   Typed requirement contract inspection\n  \
           prose ...                  Advisory prose checks"
    );
}

// ---------------------------------------------------------------------------
// 6. Shell completions: cairn completions <bash|zsh|fish|nushell>
// ---------------------------------------------------------------------------

pub(crate) fn run_completions(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let Some(shell) = args.first().map(String::as_str) else {
        return Err("usage: cairn completions <bash|zsh|fish|nushell>".into());
    };
    if args.len() > 1 {
        return Err("usage: cairn completions <bash|zsh|fish|nushell>".into());
    }
    let cmds = ALL_TOP_LEVEL_COMMANDS.join(" ");
    match shell {
        "bash" => {
            println!(
                "_cairn_completions() {{\n\
                 \x20   local cur=\"${{COMP_WORDS[COMP_CWORD]}}\"\n\
                 \x20   if [ \"$COMP_CWORD\" -eq 1 ]; then\n\
                 \x20       COMPREPLY=( $(compgen -W \"{cmds}\" -- \"$cur\") )\n\
                 \x20   fi\n\
                 }}\n\
                 complete -F _cairn_completions cairn"
            );
        }
        "zsh" => {
            println!(
                "#compdef cairn\n\
                 _cairn() {{\n\
                 \x20   local -a commands\n\
                 \x20   commands=({cmds})\n\
                 \x20   _describe 'command' commands\n\
                 }}\n\
                 compdef _cairn cairn"
            );
        }
        "fish" => {
            for cmd in ALL_TOP_LEVEL_COMMANDS {
                println!("complete -c cairn -n '__fish_use_subcommand' -a '{cmd}'");
            }
        }
        "nushell" => {
            println!("export extern \"cairn\" [");
            println!("  command?: string@\"nu-complete cairn commands\"");
            println!("  ...args: string");
            println!("]");
            println!("def \"nu-complete cairn commands\" [] {{");
            println!(
                "  [{}]",
                ALL_TOP_LEVEL_COMMANDS
                    .iter()
                    .map(|c| format!("\"{c}\""))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            println!("}}");
        }
        other => {
            return Err(format!(
                "unsupported shell {other:?}: expected bash, zsh, fish, or nushell"
            )
            .into());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 7. Per-subcommand --help & Levenshtein typo suggestions
// ---------------------------------------------------------------------------

pub(crate) fn maybe_handle_subcommand_help(command: &str, args: &[String]) -> bool {
    if matches!(command, "--help" | "-h" | "help" | "--help-all" | "agents") {
        return false;
    }
    if !has_standalone_help_flag(args) {
        return false;
    }
    print_subcommand_help(command);
    true
}

fn has_standalone_help_flag(args: &[String]) -> bool {
    // Do not intercept `--help` when passed as a value to a prior option like `--request --help`
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--help" || arg == "-h" {
            return true;
        }
        if arg.starts_with("--")
            && !matches!(
                arg.as_str(),
                "--execute"
                    | "--check"
                    | "--strict"
                    | "--json"
                    | "--merge-safety"
                    | "--today"
                    | "--run-probes"
                    | "--allow-mutations"
                    | "--interactive"
                    | "--raw"
                    | "--list"
                    | "--detail"
            )
        {
            i += 2;
        } else {
            i += 1;
        }
    }
    false
}

fn print_subcommand_help(command: &str) {
    let text = match command {
        "new" => {
            "usage: cairn new <name> [--request TEXT] [--profile PROFILE] [--domain DOMAIN] [--root PATH] [--policy PATH] [--execute]\n\n\
             Create a new Cairn change package (or quick-scaffold with --request)."
        }
        "next" => {
            "usage: cairn next [--root PATH] [--policy PATH]\n\n\
             Show the unified actionable next-step view across status, dependency order, and implementation-ready."
        }
        "check" => {
            "usage: cairn check [CHANGE] [--root PATH] [--policy PATH] [--merge-safety] [--strict]\n\n\
             Zero-write validation across repo specs/changes, doctor checks, optional change readiness/gates,\n\
             and --merge-safety (disjoint open footprints + policy/tool pin parity)."
        }
        "land" => {
            "usage: cairn land <change> [--root PATH] [--policy PATH] [--cross-repo-evidence FILE|DIR ...] [--date YYYY-MM-DD | --today] [--execute]\n\n\
             Preview or execute readiness -> sync -> archive for a completed change."
        }
        "collab" => {
            print_collab_help();
            return;
        }
        "advisory" => {
            print_advisory_help();
            return;
        }
        "completions" => {
            "usage: cairn completions <bash|zsh|fish|nushell>\n\n\
             Print shell completion script to stdout."
        }
        "readiness" => {
            "usage: cairn readiness <change> [--root PATH] [--policy PATH] [--format json|summary] [--view full|agent] [--max-bytes N] [--max-entries N]\n\n\
             Read-only change readiness projection. Flags may appear before or after <change>."
        }
        "status" => "usage: cairn status [--root PATH | --lifecycle-store ID]",
        "validate" => {
            "usage: cairn validate [--root PATH | --lifecycle-store ID] [--policy PATH] [--cross-repo-evidence FILE|DIR ...] [--strict]"
        }
        "doctor" => "usage: cairn doctor [--root PATH | --lifecycle-store ID] [--policy PATH]",
        "gate" => {
            "usage: cairn gate <proposal|design|tasks> <change> [--root PATH] [--policy PATH] [--run-probes]"
        }
        "sync" => {
            "usage: cairn sync <change> [--root PATH] [--policy PATH] [--cross-repo-evidence FILE|DIR ...] [--execute]"
        }
        "archive" => {
            "usage: cairn archive <change> [--root PATH] [--policy PATH] [--cross-repo-evidence FILE|DIR ...] [--execute]"
        }
        other => {
            if let Some(line) = crate::support::usage_text()
                .lines()
                .find(|line| line.trim_start().starts_with(&format!("{other} ")) || line.trim_start() == other)
            {
                println!("usage: cairn {}", line.trim_start());
                return;
            }
            println!("usage: cairn {other} [args]\n\nrun `cairn --help` for the full command catalog");
            return;
        }
    };
    println!("{text}");
}

#[must_use]
pub(crate) fn suggest_similar_command(unknown: &str) -> Option<&'static str> {
    let mut best: Option<(usize, &'static str)> = None;
    for &candidate in ALL_TOP_LEVEL_COMMANDS {
        let dist = levenshtein(unknown, candidate);
        if dist <= 3 {
            match best {
                Some((best_dist, _)) if dist >= best_dist => {}
                _ => best = Some((dist, candidate)),
            }
        }
    }
    best.map(|(_, cmd)| cmd)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn take_value(args: &[String], index: usize, flag: &str) -> Result<String, Box<dyn Error>> {
    args.get(index + 1)
        .filter(|v| !v.is_empty() && !v.starts_with("--"))
        .cloned()
        .ok_or_else(|| format!("{flag} requires a value").into())
}

fn set_once(target: &mut Option<String>, val: String, flag: &str) -> Result<(), Box<dyn Error>> {
    if target.is_some() {
        return Err(format!("duplicate option: {flag}").into());
    }
    *target = Some(val);
    Ok(())
}
