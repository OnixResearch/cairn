//! Bounded read-only observation adapter. No producer or mutation commands run here.
use crate::support::{
    default_policy_path, detect_layout, load_policy_file_with_budget,
    load_sync_merge_snapshots_with_budget, mutation_gate_observation_with_budget,
    portable_json_hash, print_json, read_change_dependency_graph_with_budget,
    read_gate_snapshot_with_budget, read_selected_change_with_budget, sync_merge_bindings,
    sync_merge_blockers, CapabilityRoot, CapabilityRootKind,
};
use cairn_core::verified::readiness::*;
use cairn_core::{
    build_archive_plan_for_effect_with_dependency_blockers,
    build_sync_plan_for_effect_with_dependency_blockers, canonical_json_hash,
    dependency_blockers_for_change, finalize_gate_report, GateStage,
};
use serde_json::{json, Value};
use std::{
    error::Error,
    path::{Path, PathBuf},
};

pub(crate) fn run_readiness(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let mut change: Option<String> = None;
    let mut input = json!({});
    let mut format = String::from("json");
    let mut format_seen = false;
    let mut view = String::from("full");
    let mut view_seen = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg.starts_with("--") {
            let Some(val) = args.get(index + 1) else {
                return Err("readiness options require values".into());
            };
            if val.is_empty() || val.starts_with("--") {
                return Err("readiness options require values".into());
            }
            match arg.as_str() {
                "--root" => {
                    set_readiness_string(&mut input, "root", val)?;
                }
                "--policy" => {
                    set_readiness_string(&mut input, "policy", val)?;
                }
                "--contract" => {
                    set_readiness_string(&mut input, "contract", val)?;
                }
                "--results" => {
                    set_readiness_string(&mut input, "results", val)?;
                }
                "--subject-hash" => {
                    set_readiness_string(&mut input, "subject_hash", val)?;
                }
                "--cross-repo-evidence" => {
                    if input.get("cross_repo_evidence").is_none() {
                        input["cross_repo_evidence"] = json!([]);
                    }
                    input["cross_repo_evidence"]
                        .as_array_mut()
                        .ok_or("cross_repo_evidence must be an array")?
                        .push(json!(val));
                }
                "--format" => {
                    if format_seen {
                        return Err("duplicate readiness option".into());
                    }
                    format_seen = true;
                    format = val.clone();
                }
                "--view" => {
                    if view_seen {
                        return Err("duplicate readiness option".into());
                    }
                    view_seen = true;
                    view = val.clone();
                    input["view"] = json!(view);
                }
                "--max-bytes" | "--max-entries" => {
                    let key = if arg == "--max-bytes" {
                        "max_bytes"
                    } else {
                        "max_entries"
                    };
                    if input.get(key).is_some() {
                        return Err("duplicate readiness option".into());
                    }
                    input[key] =
                        json!(val.parse::<u64>().map_err(|_| "invalid readiness budget")?);
                }
                "--detail-kind" | "--detail-id" | "--expected-receipt" => {
                    let key = match arg.as_str() {
                        "--detail-kind" => "kind",
                        "--detail-id" => "id",
                        _ => "expected_receipt",
                    };
                    if input["detail"].get(key).is_some() {
                        return Err("duplicate readiness option".into());
                    }
                    input["detail"][key] = json!(val);
                }
                unknown => {
                    return Err(format!(
                        "unknown readiness option {unknown} (usage: cairn readiness <change> [--root PATH] [--policy PATH])"
                    )
                    .into());
                }
            }
            index += 2;
        } else if arg.is_empty() {
            return Err("readiness requires a change".into());
        } else if change.is_none() {
            change = Some(arg.clone());
            index += 1;
        } else {
            return Err(format!(
                "unexpected argument '{arg}' (usage: cairn readiness <change> [--root PATH] [--policy PATH])"
            )
            .into());
        }
    }
    let change = change.ok_or(
        "readiness requires a change (usage: cairn readiness <change> [--root PATH] [--policy PATH])",
    )?;
    input["change"] = json!(change);
    if !matches!(format.as_str(), "json" | "summary") || !matches!(view.as_str(), "full" | "agent")
    {
        return Err("invalid readiness options".into());
    }
    if format == "summary" && (view == "agent" || input.get("detail").is_some()) {
        return Err("agent readiness and detail require JSON format".into());
    }
    let value = readiness_value(&input)?;
    if format == "json" {
        if view == "agent" || input.get("detail").is_some() {
            println!("{}", serde_json::to_string(&value)?);
            return Ok(());
        }
        return print_json(value);
    }
    println!(
        "{}: {}",
        change,
        value["classification"].as_str().unwrap_or("unavailable")
    );
    if let Some(stages) = value["stages"].as_array() {
        for stage in stages {
            println!(
                "  {}: {}",
                stage["stage"].as_str().unwrap_or("unknown"),
                stage["state"].as_str().unwrap_or("unavailable")
            );
        }
    }
    if let Some(actions) = value["actions"].as_array() {
        for action in actions {
            println!(
                "  {}: {}",
                action["kind"].as_str().unwrap_or("unresolved"),
                action["target"].as_str().unwrap_or("unknown")
            );
        }
    }
    Ok(())
}

fn set_readiness_string(input: &mut Value, key: &str, val: &str) -> Result<(), Box<dyn Error>> {
    if input.get(key).is_some() {
        return Err("duplicate readiness option".into());
    }
    input[key] = json!(val);
    Ok(())
}

// r[impl cairn.unified_readiness.transport]
// r[impl cairn.unified_readiness.boundary]
pub(crate) fn readiness_value(input: &Value) -> Result<Value, Box<dyn Error>> {
    let view = input
        .get("view")
        .map(|v| v.as_str().ok_or("readiness view must be a string"))
        .transpose()?
        .unwrap_or("full");
    if !matches!(view, "full" | "agent") {
        return Err("unknown readiness view".into());
    }
    let detail = input.get("detail");
    if let Some(detail) = detail {
        let object = detail
            .as_object()
            .ok_or("readiness detail must be an object")?;
        if object.len() != 3
            || !["kind", "id", "expected_receipt"].iter().all(|key| {
                object
                    .get(*key)
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty())
            })
        {
            return Err("readiness detail requires kind, id, and expected_receipt together".into());
        }
        if view != "full" {
            return Err("readiness detail cannot combine with agent view".into());
        }
        let detail_kind_raw = object
            .get("kind")
            .and_then(Value::as_str)
            .ok_or("readiness detail requires kind")?;
        DetailKind::parse(detail_kind_raw)?;
        let expected = object
            .get("expected_receipt")
            .and_then(Value::as_str)
            .ok_or("readiness detail requires expected_receipt")?;
        if !content_identity_core::is_blake3_hex(expected) {
            return Err("invalid expected readiness receipt".into());
        }
        let id = object
            .get("id")
            .and_then(Value::as_str)
            .ok_or("readiness detail requires id")?;
        if id.len() > 64
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("unsafe readiness detail id".into());
        }
    }
    let max_bytes = input
        .get("max_bytes")
        .map(|v| {
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or("invalid readiness byte budget")
        })
        .transpose()?;
    let max_entries = input
        .get("max_entries")
        .map(|v| {
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or("invalid readiness entry budget")
        })
        .transpose()?;
    if view != "agent" && (max_bytes.is_some() || max_entries.is_some()) {
        return Err("readiness budgets require agent view".into());
    }
    // Presentation fields must never enter the observation/source/evidence hashes.
    let observation_input;
    let source_input = if view == "agent"
        || detail.is_some()
        || max_bytes.is_some()
        || max_entries.is_some()
        || input.get("view").is_some()
    {
        let mut stripped = input.clone();
        for key in ["view", "detail", "max_bytes", "max_entries"] {
            let _ = stripped
                .as_object_mut()
                .ok_or("readiness input must be an object")?
                .remove(key);
        }
        observation_input = stripped;
        &observation_input
    } else {
        input
    };
    let report = fresh_readiness_report(source_input)?;
    if let Some(detail) = detail {
        let kind_raw = detail
            .get("kind")
            .and_then(Value::as_str)
            .ok_or("readiness detail requires kind")?;
        let id = detail
            .get("id")
            .and_then(Value::as_str)
            .ok_or("readiness detail requires id")?;
        let expected_receipt = detail
            .get("expected_receipt")
            .and_then(Value::as_str)
            .ok_or("readiness detail requires expected_receipt")?;
        return Ok(readiness_detail(
            &report,
            DetailKind::parse(kind_raw)?,
            id,
            expected_receipt,
        )?);
    }
    if view == "agent" {
        return Ok(project_agent_readiness(
            &report,
            AgentViewRequest {
                max_bytes,
                max_entries,
            },
        )?);
    }
    Ok(serde_json::to_value(report)?)
}

fn fresh_readiness_report(input: &Value) -> Result<ReadinessReport, Box<dyn Error>> {
    let change = input["change"]
        .as_str()
        .ok_or("readiness requires change")?;
    cairn_core::validate_change_name(change)?;
    let root = PathBuf::from(input["root"].as_str().unwrap_or("."));
    let policy_path = PathBuf::from(input["policy"].as_str().unwrap_or(default_policy_path()));
    let budget = crate::support::observation_budget::ObservationBudget::new();
    Ok(readiness_report_with_budget(
        &root,
        &policy_path,
        change,
        input,
        &budget,
    ))
}

/// Observe one change under a caller-owned shared budget.
///
/// The two-pass cohort, fallback snapshot, and report identity match the
/// single-change transport. A shared budget therefore bounds a complete
/// multi-change request rather than each isolated observation.
pub(crate) fn readiness_report_with_budget(
    root: &Path,
    policy_path: &Path,
    change: &str,
    input: &Value,
    budget: &crate::support::observation_budget::ObservationBudget,
) -> cairn_core::verified::readiness::ReadinessReport {
    let snapshot = match gather_observation_cohort(|| {
        gather_once(root, policy_path, change, input, budget, false)
    }) {
        Ok(snapshot) => snapshot,
        Err(error) => unavailable_readiness_snapshot(change, input, error.as_ref()),
    };
    derive_readiness(&snapshot)
}

/// One native stage observation for a selected change and declared closure.
/// The selected-work shell repeats the whole source/readiness/context cohort
/// under this shared budget and refuses any drift between its two passes.
pub(crate) fn selected_readiness_value(
    input: &Value,
    budget: &crate::support::observation_budget::ObservationBudget,
) -> Result<Value, Box<dyn Error>> {
    let change = input["change"]
        .as_str()
        .ok_or("readiness requires change")?;
    cairn_core::validate_change_name(change)?;
    let root = PathBuf::from(input["root"].as_str().ok_or("selected root required")?);
    let policy = PathBuf::from(input["policy"].as_str().unwrap_or(default_policy_path()));
    let snapshot = gather_once(&root, &policy, change, input, budget, true)?;
    Ok(serde_json::to_value(derive_readiness(&snapshot))?)
}

fn unavailable_readiness_snapshot(
    change: &str,
    input: &Value,
    error: &(dyn Error + 'static),
) -> ReadinessSnapshot {
    let scope = ReadinessScope {
        change: change.into(),
        policy_hash: canonical_json_hash(&Value::Null),
        source_hash: canonical_json_hash(&Value::Null),
        evidence_hash: canonical_json_hash(input),
    };
    let error_class = error
        .downcast_ref::<std::io::Error>()
        .map(|error| format!("{:?}", error.kind()))
        .unwrap_or_else(|| "ObservationAdmission".into());
    ReadinessSnapshot {
        observations: vec![ReadinessObservation {
            scope: scope.clone(),
            stage: "artifact".into(),
            state: ReadinessState::Unavailable,
            decision: json!({"evaluated": false, "error_class": error_class}),
            causes: vec![readiness_cause(
                "observation.load_failed",
                change,
                "An observation could not be admitted. Inspect the selected inputs with the original validator.",
            )],
        }],
        scope,
    }
}

fn gather_observation_cohort(
    mut observe: impl FnMut() -> Result<ReadinessSnapshot, Box<dyn Error>>,
) -> Result<ReadinessSnapshot, Box<dyn Error>> {
    let mut first = observe()?;
    let current = observe()?;
    reject_cohort_drift(&mut first, &current);
    Ok(first)
}

fn reject_cohort_drift(first: &mut ReadinessSnapshot, current: &ReadinessSnapshot) {
    if first != current {
        for observation in &mut first.observations {
            observation.scope.evidence_hash =
                canonical_json_hash(&json!("observation cohort changed"));
        }
    }
}

fn unavailable(scope: &ReadinessScope, stage: &str) -> ReadinessObservation {
    ReadinessObservation {
        scope: scope.clone(),
        stage: stage.into(),
        state: ReadinessState::Unavailable,
        decision: json!({"evaluated": false, "error_class": "ObservationAdmission"}),
        causes: vec![readiness_cause(
            "observation.load_failed",
            &scope.change,
            "The selected observation could not be admitted",
        )],
    }
}

fn gather_once(
    root: &Path,
    policy_path: &Path,
    change: &str,
    input: &Value,
    budget: &crate::support::observation_budget::ObservationBudget,
    selected_closure: bool,
) -> Result<ReadinessSnapshot, Box<dyn Error>> {
    let layout = detect_layout(root).layout;
    let completion = load_completion_with_budget(root, input, Some(budget));
    let metadata =
        crate::support::read_selected_metadata_with_budget(root, layout, change, Some(budget));
    let policy = match load_policy_file_with_budget(policy_path.to_path_buf(), Some(budget)) {
        Ok(policy) => policy,
        Err(_) => {
            // Completion's original validator requires the current policy hash.
            // Preserve admitted input identities, but do not substitute a null,
            // contract-declared, or default policy for the unavailable policy.
            let scope = ReadinessScope {
                change: change.into(),
                policy_hash: canonical_json_hash(&Value::Null),
                source_hash: canonical_json_hash(&json!(metadata
                    .as_ref()
                    .ok()
                    .map(|(_, hash)| hash))),
                evidence_hash: canonical_json_hash(&json!({
                    "completion": completion.as_ref().ok(),
                    "completion_unavailable": completion.is_err(),
                    "policy_admitted": false,
                    "request_hash": portable_json_hash(root, input),
                })),
            };
            let mut observations = READINESS_STAGES
                .into_iter()
                .map(|stage| unavailable(&scope, stage))
                .collect::<Vec<_>>();
            observations[0].decision["metadata"] =
                json!(metadata.as_ref().ok().map(|(metadata, hash)| json!({
                    "input_hash": hash, "depends_on": metadata.depends_on,
                    "cross_repo_dependencies": metadata.cross_repo_dependencies,
                })));
            if let Ok(Some(completion)) = completion {
                observations[4].decision["admitted_inputs"] = json!({
                    "contract_hash": canonical_json_hash(&completion.contract),
                    "results_hash": canonical_json_hash(&completion.results),
                    "subject_hash": completion.subject,
                });
            }
            return Ok(ReadinessSnapshot {
                scope,
                observations,
            });
        }
    };
    let status = read_selected_change_with_budget(root, layout, change, Some(budget));
    let profile = crate::workflow::load_workflow_profile_context_with_budget(
        root,
        layout,
        change,
        &policy,
        Some(budget),
    );
    let external = crate::cross_repo_dependencies::load_readiness_cross_repo_evidence_with_budget(
        root,
        input,
        Some(budget),
    );
    let policy_hash = canonical_json_hash(&policy.raw);
    let cross =
        metadata
            .as_ref()
            .ok()
            .zip(external.as_ref().ok())
            .map(|((metadata, _), evidence)| {
                cairn_core::evaluate_cross_repo_dependencies(
                    &metadata.cross_repo_dependencies,
                    evidence,
                    &policy_hash,
                )
            });
    let gate_snapshot = status
        .as_ref()
        .ok()
        .map(|status| read_gate_snapshot_with_budget(root, layout, status.clone(), Some(budget)));
    let (status, gate_snapshot, profile) = match (status, gate_snapshot, profile) {
        (Ok(status), Some(Ok(snapshot)), Ok(profile)) => (status, snapshot, profile),
        (_, _, profile) => {
            let scope = ReadinessScope {
                change: change.into(),
                policy_hash: canonical_json_hash(&policy.raw),
                source_hash: canonical_json_hash(&json!({"available": false})),
                evidence_hash: canonical_json_hash(&json!({
                    "completion": completion.as_ref().ok(),
                    "completion_unavailable": completion.is_err(),
                    "cross_repo": cross.as_ref().map(|cross| cross.to_json()),
                    "metadata_input_hash": metadata.as_ref().ok().map(|(_, hash)| hash),
                    "external_unavailable": external.is_err(),
                    "profile": profile.as_ref().ok().map(|profile| &profile.profile_identity_hash),
                })),
            };
            let mut artifacts = match &profile {
                Ok(profile) => {
                    let mut artifacts = readiness_artifacts(&scope, &profile.report);
                    readiness_profile_causes(
                        &scope,
                        &mut artifacts,
                        &profile.evaluation,
                        &profile.schema,
                        &profile.evidence,
                    );
                    artifacts
                }
                Err(_) => unavailable(&scope, "artifact"),
            };
            artifacts.decision["cross_repo_dependencies"] = cross
                .as_ref()
                .map(|cross| cross.to_json())
                .unwrap_or(Value::Null);
            let mut observations = vec![artifacts];
            observations.extend(gather_partial_gates(
                root,
                layout,
                &scope,
                &policy,
                profile.as_ref().ok(),
                budget,
            ));
            if let Ok(Some(completion)) = completion {
                observations.push(readiness_completion(
                    &scope,
                    &completion.contract,
                    &completion.results,
                    &completion.subject,
                ));
            } else {
                observations.push(unavailable(&scope, "completion"));
            }
            let mut scope = scope;
            scope.source_hash = portable_json_hash(
                root,
                &json!(observations
                    .iter()
                    .filter(|observation| matches!(
                        observation.stage.as_str(),
                        "proposal" | "design" | "tasks"
                    ))
                    .map(|observation| &observation.decision["source_input_hash"])
                    .collect::<Vec<_>>()),
            );
            for observation in &mut observations {
                observation.scope = scope.clone();
            }
            return Ok(ReadinessSnapshot {
                scope,
                observations,
            });
        }
    };
    let graph = if selected_closure {
        crate::support::read_selected_dependency_graph_with_budget(
            root,
            layout,
            change,
            Some(budget),
        )
    } else {
        read_change_dependency_graph_with_budget(root, layout, Some(budget))
    };
    let probes =
        crate::probe::observe_gate_probes_with_budget(root, layout, change, &policy, Some(budget));
    let drift = crate::annotate::observe_annotation_drift_for_change(
        root,
        change,
        &policy,
        Some(&profile.selection.profile_id),
        None,
        None,
    );
    let drift_enabled =
        drift.mode != cairn_core::verified::annotation_drift_probe::AnnotationDriftMode::Off;

    let mut dependency_blockers = graph
        .as_ref()
        .map(|graph| dependency_blockers_for_change(graph, change))
        .unwrap_or_default();
    if let Some(cross) = &cross {
        dependency_blockers.extend(cairn_core::dependency_blocker_messages(cross));
    }
    let profile_blockers = if profile.selection.compatibility_fallback {
        Vec::new()
    } else {
        profile.completion_blockers()
    };
    let source_input =
        crate::plan_receipts::gate_input_json(layout, GateStage::Tasks, &policy, &gate_snapshot);
    let mut evidence_obj = json!({
        "profile": profile.profile_identity_hash, "probe": probes.binding, "dependencies": dependency_blockers,
        "dependency_graph": graph.as_ref().ok().map(|graph| json!({
            "nodes": graph.nodes.iter().map(crate::native::change_dependency_node_json).collect::<Vec<_>>(),
            "edges": graph.edges.iter().map(crate::native::change_dependency_edge_json).collect::<Vec<_>>(),
            "issues": graph.issues.iter().map(crate::native::change_dependency_issue_json).collect::<Vec<_>>(),
            "drain_order": graph.drain_order,
        })),
        "completion": completion.as_ref().ok(), "completion_unavailable": completion.is_err(),
        "cross_repo": cross.as_ref().map(|cross| cross.to_json()),
        "metadata_input_hash": metadata.as_ref().ok().map(|(_, hash)| hash),
        "external": external.as_ref().ok().map(|evidence| evidence.iter().map(|summary| json!({
            "repo": summary.repo, "change": summary.change, "receipt_hash": summary.receipt_hash,
            "policy_hash": summary.policy_hash, "subject_hash": summary.subject_hash,
            "status": summary.status, "receipt_kind": summary.receipt_kind,
            "artifact_ref": summary.artifact_ref, "diagnostic_summary": summary.diagnostic_summary,
        })).collect::<Vec<_>>()),
        "external_unavailable": external.is_err(),
    });
    if drift_enabled {
        evidence_obj["annotation_drift"] = json!(drift);
    }
    let scope = ReadinessScope {
        change: change.into(),
        policy_hash,
        source_hash: portable_json_hash(root, &source_input),
        evidence_hash: portable_json_hash(root, &evidence_obj),
    };
    let mut artifacts = readiness_artifacts(&scope, &profile.report);
    readiness_profile_causes(
        &scope,
        &mut artifacts,
        &profile.evaluation,
        &profile.schema,
        &profile.evidence,
    );
    let mut observations = vec![artifacts];
    for stage in [GateStage::Proposal, GateStage::Design, GateStage::Tasks] {
        let report = profile.gate_report(&gate_snapshot, stage, &policy);
        let mut extra_issues = if stage == GateStage::Tasks {
            probes.issues.clone()
        } else {
            Vec::new()
        };
        let mut extra_causes = if stage == GateStage::Tasks {
            probes.readiness_causes.clone()
        } else {
            Vec::new()
        };
        if stage == GateStage::Tasks
            && drift.mode
                == cairn_core::verified::annotation_drift_probe::AnnotationDriftMode::Required
            && !drift.passed
        {
            for msg in &drift.issues {
                extra_issues.push(cairn_core::GateIssue {
                    code: "annotation_drift.blocked".to_string(),
                    message: msg.clone(),
                    scope: policy.gate_finding_scope.clone(),
                    promoted: policy.gate_finding_promoted.clone(),
                });
            }
            for cause in &drift.causes {
                extra_causes.push(cairn_core::verified::readiness::readiness_cause(
                    "annotation_drift.blocked",
                    &cause.target,
                    &cause.message,
                ));
            }
        }
        let report = finalize_gate_report(report, extra_issues);
        let mut obs = readiness_gate_with_external_causes(&scope, &report, &extra_causes);
        if stage == GateStage::Tasks && drift_enabled {
            obs.decision["annotation_drift"] = json!(drift);
        }
        observations.push(obs);
    }
    if let Ok(Some(completion)) = &completion {
        observations.push(readiness_completion(
            &scope,
            &completion.contract,
            &completion.results,
            &completion.subject,
        ));
    }
    if completion.is_err() {
        observations.push(unavailable(&scope, "completion"));
    }
    let mutations = (|| -> Result<Vec<ReadinessObservation>, Box<dyn Error>> {
        let graph = graph?;
        external?;
        metadata?;
        let plan_blockers = dependency_blockers.clone();
        let sync = build_sync_plan_for_effect_with_dependency_blockers(
            &status,
            &plan_blockers,
            &profile.schema.spec_effect,
        );
        let archive = build_archive_plan_for_effect_with_dependency_blockers(
            &status,
            &plan_blockers,
            &profile.schema.spec_effect,
        );
        let merges =
            load_sync_merge_snapshots_with_budget(root, layout, change, &sync, Some(budget));
        let merge_reasons = merges
            .as_ref()
            .map(|merges| sync_merge_blockers(root, merges))
            .unwrap_or_default();
        let merge_binding = merges
            .as_ref()
            .ok()
            .map(|merges| sync_merge_bindings(root, merges));
        let (sync_gate, archive_gate) =
            readiness_mutation_gate_requirements(&policy, &sync, &archive);
        let gate = if sync_gate || archive_gate {
            Some(mutation_gate_observation_with_budget(
                root,
                layout,
                &status,
                GateStage::Tasks,
                &policy,
                Some(budget),
            ))
        } else {
            None
        };
        let gate_reasons = gate
            .as_ref()
            .and_then(|gate| gate.as_ref().ok())
            .map(|gate| gate.0.as_slice())
            .unwrap_or_default();
        let gate_binding = gate
            .as_ref()
            .and_then(|gate| gate.as_ref().ok())
            .map(|gate| &gate.1);
        let gate_unavailable = gate.as_ref().is_some_and(|gate| gate.is_err());
        let mut mutations = readiness_mutation_observations(ReadinessMutationInputs {
            scope: &scope,
            sync: &sync,
            archive: &archive,
            merge_binding,
            merge_reasons: &merge_reasons,
            gate_reasons,
            profile_reasons: &profile_blockers,
            policy: &policy,
            dependencies: &graph,
        });
        for observation in &mut mutations {
            let requires_gate = if observation.stage == "sync" {
                sync_gate
            } else {
                archive_gate
            };
            if requires_gate && gate_unavailable {
                observation.state = ReadinessState::Unavailable;
                observation.causes.push(readiness_cause(
                    "observation.load_failed",
                    change,
                    "The required mutation gate observation could not be admitted",
                ));
            }
            if requires_gate {
                observation.decision["validation_input_hash"] = gate_binding
                    .map(|binding| json!(portable_json_hash(root, binding)))
                    .unwrap_or(Value::Null);
            }
            observation.decision["gate_required"] = json!(requires_gate);
            observation.decision["cross_repo_dependencies"] = cross
                .as_ref()
                .map(|cross| cross.to_json())
                .unwrap_or(Value::Null);
            observation.decision["preview_argv"] = json!(preview_argv(
                &observation.stage,
                change,
                root,
                policy_path,
                input,
            ));
        }
        Ok(mutations)
    })();
    match mutations {
        Ok(mutations) => observations.extend(mutations),
        Err(_) => {
            for stage in ["sync", "archive"] {
                let mut observation = unavailable(&scope, stage);
                observation.decision["cross_repo_dependencies"] = cross
                    .as_ref()
                    .map(|cross| cross.to_json())
                    .unwrap_or(Value::Null);
                observations.push(observation);
            }
        }
    }
    let mut scope = scope;
    scope.evidence_hash = portable_json_hash(
        root,
        &json!({
            "evidence": scope.evidence_hash,
            "decisions": observations.iter().map(|o| &o.decision).collect::<Vec<_>>()
        }),
    );
    for observation in &mut observations {
        observation.scope = scope.clone();
    }
    Ok(ReadinessSnapshot {
        scope,
        observations,
    })
}

fn preview_argv(
    stage: &str,
    change: &str,
    root: &Path,
    policy_path: &Path,
    input: &Value,
) -> Vec<String> {
    let mut argv = vec![
        "cairn".to_string(),
        stage.to_string(),
        change.to_string(),
        "--root".to_string(),
        root.display().to_string(),
        "--policy".to_string(),
        policy_path.display().to_string(),
    ];
    if let Some(paths) = input.get("cross_repo_evidence").and_then(Value::as_array) {
        for path in paths.iter().filter_map(Value::as_str) {
            argv.push("--cross-repo-evidence".to_string());
            argv.push(path.to_string());
        }
    }
    argv
}

fn gather_partial_gates(
    root: &Path,
    layout: cairn_core::LifecycleLayout,
    scope: &ReadinessScope,
    policy: &cairn_core::Policy,
    profile: Option<&crate::workflow::WorkflowProfileContext>,
    budget: &crate::support::observation_budget::ObservationBudget,
) -> Vec<ReadinessObservation> {
    [GateStage::Proposal, GateStage::Design, GateStage::Tasks]
        .into_iter()
        .map(|stage| {
            let local_profile = if profile.is_none() {
                match crate::workflow::load_workflow_gate_context_with_budget(
                    root,
                    layout,
                    &scope.change,
                    policy,
                    Some(budget),
                    stage,
                ) {
                    Ok(profile) => Some(profile),
                    Err(_) => return unavailable(scope, stage.as_str()),
                }
            } else {
                None
            };
            let Some(profile) = profile.or(local_profile.as_ref()) else {
                return unavailable(scope, stage.as_str());
            };
            let snapshot = match crate::support::read_gate_stage_snapshot_with_budget(
                root,
                layout,
                &scope.change,
                stage,
                Some(budget),
            ) {
                Ok(snapshot) => snapshot,
                Err(_) => return unavailable(scope, stage.as_str()),
            };
            let report = profile.gate_report(&snapshot, stage, policy);
            let probes = (stage == GateStage::Tasks).then(|| {
                crate::probe::observe_gate_probes_with_budget(
                    root,
                    layout,
                    &scope.change,
                    policy,
                    Some(budget),
                )
            });
            let report = finalize_gate_report(
                report,
                probes
                    .as_ref()
                    .map(|probe| probe.issues.clone())
                    .unwrap_or_default(),
            );
            let mut observation = readiness_gate_with_external_causes(
                scope,
                &report,
                probes
                    .as_ref()
                    .map(|probe| probe.readiness_causes.as_slice())
                    .unwrap_or_default(),
            );
            observation.decision["source_input_hash"] = json!(portable_json_hash(
                root,
                &crate::plan_receipts::gate_input_json(layout, stage, policy, &snapshot)
            ));
            observation.decision["profile_input_hash"] = json!(profile.profile_identity_hash);
            observation
        })
        .collect()
}

#[cfg(test)]
#[path = "readiness_tests.rs"]
mod tests;

#[derive(serde::Serialize)]
struct CompletionInputs {
    contract: Value,
    results: Value,
    subject: String,
}

#[cfg(test)]
fn load_completion(root: &Path, input: &Value) -> Result<Option<CompletionInputs>, Box<dyn Error>> {
    load_completion_with_budget(root, input, None)
}

fn load_completion_with_budget(
    root: &Path,
    input: &Value,
    budget: Option<&crate::support::observation_budget::ObservationBudget>,
) -> Result<Option<CompletionInputs>, Box<dyn Error>> {
    match (
        input["contract"].as_str(),
        input["results"].as_str(),
        input["subject_hash"].as_str(),
    ) {
        (None, None, None) => Ok(None),
        (Some(contract), Some(results), Some(subject)) => {
            let capability =
                CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, root)?.with_budget(budget);
            let contract = capability
                .read_bounded(Path::new(contract), MAX_READINESS_OBSERVATION_BYTES as u64)?;
            let remaining = MAX_READINESS_OBSERVATION_BYTES
                .checked_sub(contract.len())
                .ok_or("completion aggregate byte bound")?;
            let results = capability.read_bounded(Path::new(results), remaining as u64)?;
            Ok(Some(CompletionInputs {
                contract: serde_json::from_slice(&contract)?,
                results: serde_json::from_slice(&results)?,
                subject: subject.into(),
            }))
        }
        _ => Err("contract, results, and subject-hash must be supplied together".into()),
    }
}
