use std::{
    error::Error,
    path::{Path, PathBuf},
};

use cairn_core::{
    change_metadata_with_dependencies, changes_dir, design_template, init_artifacts,
    inject_fleet_reuse_into_design, inject_kamacite_domain_types_into_design,
    inject_mneme_playbook_into_design, inject_tminus1_quantities_and_valence_into_design,
    layout_name, normalized_change_dependencies, plan_change_dependency_edit, proposal_template,
    render_change_metadata_json, tasks_template, validate_change_name,
    workflow_change_profile_metadata_from_value, workflow_markdown_is_structurally_present,
    ChangeDependencyEditAction, FleetReuseInventory, FleetReuseMatch, KamaciteDomainTypeContract,
    KamaciteDomainTypesInventory, KamaciteQuantitiesInventory, KamaciteQuantityContract,
    LifecycleArtifactKind, LifecycleLayout, MnemePlaybook, MnemePlaybookEntry, Policy,
    ValenceVerificationCache, WorkflowArtifactPolicy, WorkflowProfileRef, WorkflowSchemaPolicy,
    DEFAULT_FLEET_REUSE_LIMIT, OUTCOME_MACHINE_REVIEW_SCHEMA_V1, WORKFLOW_ADMISSION_ACCEPTANCE,
    WORKFLOW_ADMISSION_DESIGN, WORKFLOW_ADMISSION_OUTCOME_MACHINE, WORKFLOW_ADMISSION_PROPOSAL,
    WORKFLOW_ADMISSION_RISK, WORKFLOW_ADMISSION_SEMANTIC_REVIEW, WORKFLOW_ADMISSION_TASKS,
    WORKFLOW_ADMISSION_VERIFICATION, WORKFLOW_PATH_KIND_FILE, WORKFLOW_PATH_KIND_SPEC_DIRECTORY,
    WORKFLOW_PROFILE_SOURCE_CREATE, WORKFLOW_SPEC_EFFECT_NONE, WORKFLOW_TASK_LINK_ACCEPTANCE,
};
use cap_root_core::{AdmissionMode, RootRelativePath};
use serde_json::{json, Value};

use crate::support::{
    collect_archived_change_ids, detect_layout, file_content_manifest, has_flag,
    load_policy_or_builtin_default, path_string, portable_json_hash, print_json,
    read_bounded_text_no_symlink, read_option, read_string_option, reject_positional_arguments,
    reject_unknown_options, reject_unknown_options_with_flags, safe_relative_path, scan_repo,
    with_portable_receipt_hash, CapabilityRoot, CapabilityRootKind,
};

const MAX_AUTHORING_INPUT_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn run_init(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    reject_unknown_options(&args, &["--root"])?;
    reject_positional_arguments(&args)?;
    let root = read_option(args, "--root", ".");
    let cap_root = CapabilityRoot::open_or_create(CapabilityRootKind::Repository, &root)?;
    let artifacts = init_artifacts();
    let mut created = Vec::with_capacity(artifacts.len());
    let mut existing = Vec::with_capacity(artifacts.len());
    for artifact in artifacts {
        let rel = Path::new(&artifact.path);
        match cap_root.metadata_nofollow(rel) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "init refuses symlink at destination: {}",
                    root.join(rel).display()
                )
                .into());
            }
            Ok(_) => {
                existing.push(artifact.path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match artifact.kind {
                    LifecycleArtifactKind::Directory => cap_root.create_dir_all(rel)?,
                    LifecycleArtifactKind::File => cap_root.write_atomic(rel, b"", false)?,
                }
                created.push(artifact.path);
            }
            Err(error) => return Err(error.into()),
        }
    }
    print_json(json!({
        "command": "init",
        "root": path_string(root),
        "mutated": !created.is_empty(),
        "layout": layout_name(LifecycleLayout::Native),
        "created": created,
        "existing": existing,
    }))
}

#[derive(Default)]
struct DesignInjectionContext<'a> {
    fleet_reuse: Option<&'a [FleetReuseMatch]>,
    mneme_playbook: Option<&'a [MnemePlaybookEntry]>,
    kamacite_contracts: Option<&'a [KamaciteDomainTypeContract]>,
    kamacite_quantities: Option<&'a [KamaciteQuantityContract]>,
    valence_cache: Option<&'a ValenceVerificationCache>,
}

pub(super) fn run_change_create(args: Vec<String>, change: &str) -> Result<(), Box<dyn Error>> {
    reject_unknown_options(
        &args,
        &[
            "--root",
            "--profile",
            "--policy",
            "--fleet-index",
            "--mneme-playbook",
            "--kamacite-receipt",
            "--quantity-receipt",
            "--valence-cache",
            "--request",
        ],
    )?;
    reject_positional_arguments(&args)?;
    let root = read_option(args.clone(), "--root", ".");
    let profile = read_string_option(&args, "--profile");
    let explicit_policy = read_string_option(&args, "--policy").map(PathBuf::from);
    let policy = load_policy_or_builtin_default(explicit_policy)?;
    let request = read_string_option(&args, "--request");
    let fleet_reuse = match read_string_option(&args, "--fleet-index") {
        Some(path) => {
            let text = read_bounded_text_no_symlink(
                Path::new(&path),
                MAX_AUTHORING_INPUT_BYTES,
                "fleet_index",
            )
            .map_err(|err| format!("fleet_index: failed to read {path}: {err}"))?;
            let inventory = FleetReuseInventory::from_json_str(&text)
                .map_err(|err| format!("fleet_index ({path}): {err}"))?;
            Some(inventory.rank_matches(change, request.as_deref(), DEFAULT_FLEET_REUSE_LIMIT))
        }
        None => None,
    };
    let mneme_playbook = match read_string_option(&args, "--mneme-playbook") {
        Some(path) => {
            let text = read_bounded_text_no_symlink(
                Path::new(&path),
                MAX_AUTHORING_INPUT_BYTES,
                "mneme_playbook",
            )
            .map_err(|err| format!("mneme_playbook: failed to read {path}: {err}"))?;
            let playbook = MnemePlaybook::from_json_str(&text)
                .map_err(|err| format!("mneme_playbook ({path}): {err}"))?;
            Some(playbook.entries)
        }
        None => None,
    };
    let kamacite_contracts = match read_string_option(&args, "--kamacite-receipt") {
        Some(path) => {
            let text = read_bounded_text_no_symlink(
                Path::new(&path),
                MAX_AUTHORING_INPUT_BYTES,
                "kamacite_receipt",
            )
            .map_err(|err| format!("kamacite_receipt: failed to read {path}: {err}"))?;
            let inventory = KamaciteDomainTypesInventory::from_json_str(&text)
                .map_err(|err| format!("kamacite_receipt ({path}): {err}"))?;
            Some(inventory.contracts)
        }
        None => None,
    };
    let kamacite_quantities = match read_string_option(&args, "--quantity-receipt") {
        Some(path) => {
            let text = read_bounded_text_no_symlink(
                Path::new(&path),
                MAX_AUTHORING_INPUT_BYTES,
                "quantity_receipt",
            )
            .map_err(|err| format!("quantity_receipt: failed to read {path}: {err}"))?;
            let inventory = KamaciteQuantitiesInventory::from_json_str(&text)
                .map_err(|err| format!("quantity_receipt ({path}): {err}"))?;
            Some(inventory.quantities)
        }
        None => None,
    };
    let valence_cache = match read_string_option(&args, "--valence-cache") {
        Some(path) => {
            let text = read_bounded_text_no_symlink(
                Path::new(&path),
                MAX_AUTHORING_INPUT_BYTES,
                "valence_cache",
            )
            .map_err(|err| format!("valence_cache: failed to read {path}: {err}"))?;
            let cache = ValenceVerificationCache::from_json_str(&text)
                .map_err(|err| format!("valence_cache ({path}): {err}"))?;
            Some(cache)
        }
        None => None,
    };
    let injection = DesignInjectionContext {
        fleet_reuse: fleet_reuse.as_deref(),
        mneme_playbook: mneme_playbook.as_deref(),
        kamacite_contracts: kamacite_contracts.as_deref(),
        kamacite_quantities: kamacite_quantities.as_deref(),
        valence_cache: valence_cache.as_ref(),
    };
    let value = create_change_with_profile_and_context(
        &root,
        change,
        profile.as_deref(),
        &policy,
        &injection,
    )?;
    print_json(with_portable_receipt_hash(&root, value))
}

pub(crate) fn create_change_with_profile(
    root: &Path,
    change: &str,
    profile_id: Option<&str>,
    policy: &Policy,
) -> Result<Value, Box<dyn Error>> {
    create_change_with_profile_and_context(
        root,
        change,
        profile_id,
        policy,
        &DesignInjectionContext::default(),
    )
}

fn create_change_with_profile_and_context(
    root: &Path,
    change: &str,
    profile_id: Option<&str>,
    policy: &Policy,
    injection: &DesignInjectionContext<'_>,
) -> Result<Value, Box<dyn Error>> {
    // r[impl cairn.lifecycle_workflow_profiles.selection.create]
    // r[impl cairn.lifecycle_workflow_profiles.selection.invalid]
    validate_change_name(change)?;
    let cap_root = CapabilityRoot::open_or_create(CapabilityRootKind::Repository, root)?;
    let (selection, schema) =
        crate::workflow::select_workflow_profile_for_create(policy, profile_id)?;
    let change_root_relative = Path::new(&changes_dir(LifecycleLayout::Native)).join(change);
    preflight_existing_profile(
        &cap_root,
        &change_root_relative,
        &selection.profile_id,
        selection.profile_version,
        policy,
    )?;

    // Validate all schema artifact output_paths before any filesystem mutation.
    let mut validated_artifacts = Vec::with_capacity(schema.artifacts.len());
    for artifact in &schema.artifacts {
        let safe_output =
            RootRelativePath::new(&artifact.output_path, AdmissionMode::NonEmptyRelative).map_err(
                |err| {
                    format!(
                        "workflow artifact {} output_path {:?} escapes change root: {err}",
                        artifact.id, artifact.output_path
                    )
                },
            )?;
        validated_artifacts.push((artifact, change_root_relative.join(safe_output.as_path())));
    }

    let metadata_path_relative = change_root_relative.join("metadata.json");
    let metadata = profile_metadata_value(&cap_root, &metadata_path_relative, &schema)?;
    let metadata_text = format!("{}\n", serde_json::to_string_pretty(&metadata)?);
    let mut created = Vec::with_capacity(schema.artifacts.len().saturating_add(2));
    let mut existing = Vec::with_capacity(schema.artifacts.len().saturating_add(2));

    create_profile_directory(
        &cap_root,
        &change_root_relative,
        &mut created,
        &mut existing,
    )?;
    for (artifact, relative) in validated_artifacts {
        match cap_root.metadata_nofollow(&relative) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "change create refuses symlink destination: {}",
                    root.join(&relative).display()
                )
                .into());
            }
            Ok(_) => {
                existing.push(path_string(relative));
                continue;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        match artifact.path_kind.as_str() {
            WORKFLOW_PATH_KIND_FILE => {
                let mut content = profile_artifact_template(change, artifact, &schema)?;
                if artifact.structural_admission == WORKFLOW_ADMISSION_DESIGN {
                    if let Some(matches) = injection.fleet_reuse {
                        content = inject_fleet_reuse_into_design(&content, matches);
                    }
                    if let Some(entries) = injection.mneme_playbook {
                        content = inject_mneme_playbook_into_design(&content, entries);
                    }
                    if let Some(contracts) = injection.kamacite_contracts {
                        content = inject_kamacite_domain_types_into_design(&content, contracts);
                    }
                    if injection.kamacite_quantities.is_some() || injection.valence_cache.is_some()
                    {
                        content = inject_tminus1_quantities_and_valence_into_design(
                            &content,
                            injection.kamacite_quantities,
                            injection.valence_cache,
                            injection.fleet_reuse,
                        );
                    }
                }
                cap_root.write_atomic(&relative, content.as_bytes(), false)?;
            }
            WORKFLOW_PATH_KIND_SPEC_DIRECTORY => cap_root.create_dir_all(&relative)?,
            unsupported => {
                return Err(
                    format!("unsupported workflow scaffold path kind: {unsupported}").into(),
                )
            }
        }
        created.push(path_string(relative));
    }
    match cap_root.metadata_nofollow(&metadata_path_relative) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "change create refuses symlink metadata destination: {}",
                root.join(&metadata_path_relative).display()
            )
            .into());
        }
        Ok(_) => {
            let current = String::from_utf8(
                cap_root.read_bounded(&metadata_path_relative, MAX_AUTHORING_INPUT_BYTES)?,
            )?;
            if current == metadata_text {
                existing.push(path_string(metadata_path_relative.clone()));
            } else {
                cap_root.write_atomic(&metadata_path_relative, metadata_text.as_bytes(), true)?;
                created.push(path_string(metadata_path_relative.clone()));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            cap_root.write_atomic(&metadata_path_relative, metadata_text.as_bytes(), false)?;
            created.push(path_string(metadata_path_relative.clone()));
        }
        Err(error) => return Err(error.into()),
    }
    created.sort();
    existing.sort();
    let scaffold = schema
        .artifacts
        .iter()
        .map(|artifact| {
            json!({
                "artifact_id": artifact.id,
                "path": artifact.output_path,
                "path_kind": artifact.path_kind,
                "structural_admission": artifact.structural_admission,
            })
        })
        .collect::<Vec<_>>();
    let scaffold_hash = portable_json_hash(
        root,
        &json!({
            "profile": selection.profile_id,
            "version": selection.profile_version,
            "artifacts": scaffold,
        }),
    );
    Ok(json!({
        "command": "change_create",
        "root": path_string(root),
        "change": change,
        "mutated": !created.is_empty(),
        "layout": layout_name(LifecycleLayout::Native),
        "workflow_profile": selection.profile_id,
        "workflow_profile_version": selection.profile_version,
        "workflow_profile_source": selection.source,
        "spec_effect": schema.spec_effect,
        "created": created,
        "existing": existing,
        "scaffold": scaffold,
        "scaffold_hash": scaffold_hash,
        "non_claims": schema.required_non_claims,
    }))
}

fn preflight_existing_profile(
    cap_root: &CapabilityRoot,
    change_root_relative: &Path,
    profile_id: &str,
    profile_version: u64,
    policy: &Policy,
) -> Result<(), Box<dyn Error>> {
    match cap_root.metadata_nofollow(change_root_relative) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "change directory must not be a symlink: {}",
                change_root_relative.display()
            )
            .into());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    }
    let metadata_rel = change_root_relative.join("metadata.json");
    let metadata_value = match cap_root.metadata_nofollow(&metadata_rel) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "change metadata must not be a symlink: {}",
                metadata_rel.display()
            )
            .into());
        }
        Ok(_) => {
            let bytes = cap_root.read_bounded(&metadata_rel, MAX_AUTHORING_INPUT_BYTES)?;
            serde_json::from_slice::<Value>(&bytes)?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(error) => return Err(error.into()),
    };
    let metadata = workflow_change_profile_metadata_from_value(&metadata_value)?;
    if let Some(existing) = metadata.workflow_profile {
        if existing.id != profile_id || existing.version != profile_version {
            return Err("cairn.workflow.profile.selection: workflow profile selection is immutable after change creation".into());
        }
        return Ok(());
    }
    if change_contains_substantive_artifacts(cap_root, change_root_relative)? {
        return Err("cairn.workflow.profile.selection: cannot add or change a workflow profile after substantive authoring".into());
    }
    let fallback = cairn_core::select_workflow_profile(
        &policy.workflow_profile_policy,
        &policy.workflow_schemas,
        &Default::default(),
    )?;
    if fallback.0.profile_id != profile_id {
        return Err("cairn.workflow.profile.selection: existing unprofiled change can only retain the compatibility profile".into());
    }
    Ok(())
}

fn change_contains_substantive_artifacts(
    cap_root: &CapabilityRoot,
    change_root_relative: &Path,
) -> Result<bool, Box<dyn Error>> {
    let mut pending = vec![change_root_relative.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in cap_root.entries(&directory)? {
            let file_type = entry.file_type();
            let child = directory.join(entry.file_name());
            if file_type.is_symlink() {
                return Err(format!(
                    "change directory refuses symlink entry: {}",
                    child.display()
                )
                .into());
            }
            if file_type.is_dir() {
                pending.push(child);
                continue;
            }
            if !file_type.is_file() || entry.file_name() == "metadata.json" {
                continue;
            }
            let text = cap_root
                .read_bounded(&child, MAX_AUTHORING_INPUT_BYTES)
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .unwrap_or_default();
            if workflow_markdown_is_structurally_present(&text) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn profile_metadata_value(
    cap_root: &CapabilityRoot,
    metadata_rel: &Path,
    schema: &WorkflowSchemaPolicy,
) -> Result<Value, Box<dyn Error>> {
    let mut value = match cap_root.metadata_nofollow(metadata_rel) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "change metadata must not be a symlink: {}",
                metadata_rel.display()
            )
            .into());
        }
        Ok(_) => {
            let bytes = cap_root.read_bounded(metadata_rel, MAX_AUTHORING_INPUT_BYTES)?;
            serde_json::from_slice::<Value>(&bytes)?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(error) => return Err(error.into()),
    };
    let object = value
        .as_object_mut()
        .ok_or("change metadata must contain a JSON object")?;
    object.insert(
        "workflow_profile".to_string(),
        serde_json::to_value(WorkflowProfileRef {
            id: schema.id.clone(),
            version: schema.profile_version,
            source: WORKFLOW_PROFILE_SOURCE_CREATE.to_string(),
        })?,
    );
    if schema.spec_effect == WORKFLOW_SPEC_EFFECT_NONE {
        object.insert("spec_effect".to_string(), json!(WORKFLOW_SPEC_EFFECT_NONE));
        object
            .entry("spec_effect_rationale".to_string())
            .or_insert_with(|| {
                json!("CAIRN_PLACEHOLDER: explain why this change has no accepted-spec effect")
            });
    }
    Ok(value)
}

fn create_profile_directory(
    cap_root: &CapabilityRoot,
    relative: &Path,
    created: &mut Vec<String>,
    existing: &mut Vec<String>,
) -> Result<(), Box<dyn Error>> {
    match cap_root.metadata_nofollow(relative) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "change directory must not be a symlink: {}",
                relative.display()
            )
            .into());
        }
        Ok(_) => {
            existing.push(path_string(relative));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            cap_root.create_dir_all(relative)?;
            created.push(path_string(relative));
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

fn profile_artifact_template(
    change: &str,
    artifact: &WorkflowArtifactPolicy,
    schema: &WorkflowSchemaPolicy,
) -> Result<String, Box<dyn Error>> {
    match artifact.structural_admission.as_str() {
        WORKFLOW_ADMISSION_PROPOSAL => Ok(proposal_template(change)),
        WORKFLOW_ADMISSION_DESIGN => Ok(design_template(change)),
        WORKFLOW_ADMISSION_TASKS if schema.task_link_class == WORKFLOW_TASK_LINK_ACCEPTANCE => {
            Ok(format!(
                "## Phase 1: Implementation\n\n- [ ] [serial] CAIRN_PLACEHOLDER: implement the local criterion. a[{change}.acceptance]\n- [ ] [serial] CAIRN_PLACEHOLDER: verify positive and negative cases. a[{change}.acceptance]\n"
            ))
        }
        WORKFLOW_ADMISSION_TASKS => Ok(tasks_template()),
        WORKFLOW_ADMISSION_ACCEPTANCE => Ok(format!(
            "# Change-local acceptance\n\na[{change}.acceptance] CAIRN_PLACEHOLDER: define a bounded acceptance criterion.\n"
        )),
        WORKFLOW_ADMISSION_RISK => Ok(format!(
            "# Risk analysis for {change}\n\n## Assets and hazards\n\nCAIRN_PLACEHOLDER: identify bounded assets and hazards.\n\n## Mitigations and residual risks\n\nCAIRN_PLACEHOLDER: identify mitigations, owners, and residual risks.\n"
        )),
        WORKFLOW_ADMISSION_VERIFICATION => Ok(format!(
            "# Verification plan for {change}\n\n## Positive checks\n\nCAIRN_PLACEHOLDER: list commands and expected evidence.\n\n## Negative checks and gaps\n\nCAIRN_PLACEHOLDER: list failure cases and residual gaps.\n"
        )),
        WORKFLOW_ADMISSION_OUTCOME_MACHINE => outcome_machine_template(),
        WORKFLOW_ADMISSION_SEMANTIC_REVIEW => semantic_review_template(artifact, schema),
        _ => Ok(format!(
            "# {}\n\nCAIRN_PLACEHOLDER: complete this workflow artifact for `{change}`.\n",
            artifact.id
        )),
    }
}

fn outcome_machine_template() -> Result<String, Box<dyn Error>> {
    // r[impl cairn.outcome_machine_profile.scaffold]
    let value = json!({
        "schema": OUTCOME_MACHINE_REVIEW_SCHEMA_V1,
        "route": {
            "kind": "delivery",
            "details": {
                "immediate_outcome": "CAIRN_PLACEHOLDER: name the current result",
                "current_consumer": "CAIRN_PLACEHOLDER: name the current consumer",
                "durable_capability_contribution": "CAIRN_PLACEHOLDER: name the durable capability contribution",
                "repeatability_plan": "CAIRN_PLACEHOLDER: name the repeatability plan"
            }
        },
        "maintenance_owner": "CAIRN_PLACEHOLDER: name the maintenance owner",
        "tracked_inputs": ["CAIRN_PLACEHOLDER: name each tracked input"],
        "deterministic_checks": ["CAIRN_PLACEHOLDER: name each deterministic check"],
        "ai_assistance": {
            "used": false,
            "hidden_session_state_required": false,
            "completion_authority": "repository"
        },
        "fresh_state_reproduction": {
            "status": "planned",
            "evidence": [],
            "rationale": "CAIRN_PLACEHOLDER: describe the fresh-state plan"
        },
        "completion": {
            "status": "planned",
            "evidence": []
        },
        "activity_counts_are_completion_evidence": false,
        "non_claims": [
            "This record does not prove product value, evidence truth, semantic correctness, or release eligibility."
        ]
    });
    Ok(format!("{}\n", serde_json::to_string_pretty(&value)?))
}

fn semantic_review_template(
    artifact: &WorkflowArtifactPolicy,
    schema: &WorkflowSchemaPolicy,
) -> Result<String, Box<dyn Error>> {
    let obligation = schema
        .review_obligations
        .iter()
        .find(|obligation| obligation.artifact_id == artifact.id)
        .ok_or("semantic review artifact has no policy obligation")?;
    let reviewed_inputs = obligation
        .required_artifacts
        .iter()
        .filter_map(|artifact_id| {
            schema
                .artifacts
                .iter()
                .find(|candidate| candidate.id == *artifact_id)
        })
        .map(|required| {
            json!({
                "path": required.output_path,
                "hash": "CAIRN_PLACEHOLDER",
            })
        })
        .collect::<Vec<_>>();
    let value = json!({
        "schema_version": "cairn.semantic-review.review-receipt.v1",
        "review_kind": obligation.review_kind,
        "decision": "unknown",
        "reviewed_inputs": reviewed_inputs,
        "reviewer": {
            "source": "manual",
            "id": "CAIRN_PLACEHOLDER",
        },
        "findings": [{
            "id": "CAIRN_PLACEHOLDER",
            "category": "omission",
            "severity": "high",
        }],
    });
    Ok(format!("{}\n", serde_json::to_string_pretty(&value)?))
}

pub(super) fn run_change_depend(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(subcommand) = iter.next() else {
        return Err("change depend requires a subcommand: list, add, or remove".into());
    };
    match subcommand.as_str() {
        "list" => {
            let Some(change) = iter.next() else {
                return Err("change depend list requires a change name".into());
            };
            run_change_depend_list(iter.collect(), &change)
        }
        "add" => {
            let Some(change) = iter.next() else {
                return Err("change depend add requires a change name".into());
            };
            let Some(dependency) = iter.next() else {
                return Err("change depend add requires a dependency name".into());
            };
            run_change_depend_edit(
                iter.collect(),
                &change,
                &dependency,
                ChangeDependencyEditAction::Add,
            )
        }
        "remove" => {
            let Some(change) = iter.next() else {
                return Err("change depend remove requires a change name".into());
            };
            let Some(dependency) = iter.next() else {
                return Err("change depend remove requires a dependency name".into());
            };
            run_change_depend_edit(
                iter.collect(),
                &change,
                &dependency,
                ChangeDependencyEditAction::Remove,
            )
        }
        unknown => Err(format!("unknown change depend subcommand: {unknown}").into()),
    }
}

fn run_change_depend_list(args: Vec<String>, change: &str) -> Result<(), Box<dyn Error>> {
    // r[impl cairn.change_dependency_graph.authoring_cli]
    reject_unknown_options(&args, &["--root"])?;
    reject_positional_arguments(&args)?;
    let root = read_option(args, "--root", ".");
    let selected = detect_layout(&root);
    let status = scan_repo(root.clone(), selected.layout)?;
    let Some(change_status) = status
        .changes
        .iter()
        .find(|candidate| candidate.name == change)
    else {
        return Err(format!("change not found: {change}").into());
    };
    let dependencies = normalized_change_dependencies(change_status);
    let valid = change_status.metadata_issues.is_empty();
    let receipt = with_portable_receipt_hash(
        &root,
        json!({
            "command": "change depend list",
            "root": path_string(&root),
            "layout": layout_name(selected.layout),
            "change": change,
            "valid": valid,
            "mutated": false,
            "dependencies": dependencies,
            "issues": change_status.metadata_issues,
        }),
    );
    print_json(receipt)?;
    if valid {
        Ok(())
    } else {
        Err("change dependency metadata invalid".into())
    }
}

fn run_change_depend_edit(
    args: Vec<String>,
    change: &str,
    dependency: &str,
    action: ChangeDependencyEditAction,
) -> Result<(), Box<dyn Error>> {
    // r[impl cairn.change_dependency_graph.authoring_cli.preview]
    // r[impl cairn.change_dependency_graph.authoring_cli.invalid]
    reject_unknown_options_with_flags(&args, &["--root"], &["--execute"])?;
    reject_positional_arguments(&args)?;
    let root = read_option(args.clone(), "--root", ".");
    let execute = has_flag(&args, "--execute");
    let selected = detect_layout(&root);
    let status = scan_repo(root.clone(), selected.layout)?;
    let archived_changes = collect_archived_change_ids(&root, selected.layout)?;
    let plan = plan_change_dependency_edit(
        &status.changes,
        &archived_changes,
        change,
        dependency,
        action,
    );
    let metadata_path = root
        .join(changes_dir(selected.layout))
        .join(change)
        .join("metadata.json");
    let before_manifest = file_content_manifest(&root, std::slice::from_ref(&metadata_path));
    let after_metadata_text = status
        .changes
        .iter()
        .find(|candidate| candidate.name == change)
        .map(|change_status| {
            render_dependency_metadata_preserving_profile(
                &metadata_path,
                change_status,
                plan.after.clone(),
            )
        })
        .transpose()?;

    let mut mutated = false;
    if plan.valid && execute && plan.changed {
        let Some(text) = &after_metadata_text else {
            return Err("valid dependency edit missing rendered metadata".into());
        };
        let cap_root = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &root)?;
        let metadata_rel = Path::new(&changes_dir(selected.layout))
            .join(change)
            .join("metadata.json");
        cap_root.write_atomic(&metadata_rel, text.as_bytes(), true)?;
        mutated = true;
    }

    let mutation_manifest = if execute && plan.valid {
        let after_manifest = file_content_manifest(&root, std::slice::from_ref(&metadata_path));
        json!({
            "kind": "change_dependency_metadata",
            "before": before_manifest,
            "after": after_manifest,
            "manifest_hash": portable_json_hash(&root, &json!({"before": before_manifest, "after": after_manifest})),
        })
    } else {
        Value::Null
    };
    let receipt = dependency_edit_receipt(DependencyEditReceiptInput {
        root: &root,
        layout: selected.layout,
        metadata_path: &metadata_path,
        plan: &plan,
        execute,
        mutated,
        after_metadata_text,
        mutation_manifest,
    });
    let valid = plan.valid;
    print_json(receipt)?;
    if valid {
        Ok(())
    } else {
        Err("change dependency edit invalid".into())
    }
}

fn render_dependency_metadata_preserving_profile(
    metadata_path: &Path,
    change_status: &cairn_core::ChangeStatus,
    dependencies: Vec<String>,
) -> Result<String, Box<dyn Error>> {
    let fallback = change_metadata_with_dependencies(change_status, dependencies.clone());
    let mut value: Value = match CapabilityRoot::open_file_parent(
        CapabilityRootKind::Repository,
        metadata_path,
        false,
    ) {
        Ok((parent, leaf)) => match parent.metadata_nofollow(&leaf) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "change metadata must not be a symlink: {}",
                    metadata_path.display()
                )
                .into());
            }
            Ok(meta) if meta.is_file() => {
                let bytes = parent.read_bounded(&leaf, MAX_AUTHORING_INPUT_BYTES)?;
                serde_json::from_slice(&bytes)?
            }
            Ok(_) => serde_json::from_str(&render_change_metadata_json(&fallback)?)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                serde_json::from_str(&render_change_metadata_json(&fallback)?)?
            }
            Err(error) => return Err(error.into()),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            serde_json::from_str(&render_change_metadata_json(&fallback)?)?
        }
        Err(error) => return Err(error.into()),
    };
    let object = value
        .as_object_mut()
        .ok_or("change metadata must be a JSON object")?;
    if dependencies.is_empty() {
        object.remove("depends_on");
    } else {
        object.insert(
            "depends_on".to_string(),
            serde_json::to_value(dependencies)?,
        );
    }
    Ok(format!("{}\n", serde_json::to_string_pretty(&value)?))
}

struct DependencyEditReceiptInput<'a> {
    root: &'a Path,
    layout: LifecycleLayout,
    metadata_path: &'a Path,
    plan: &'a cairn_core::ChangeDependencyEditPlan,
    execute: bool,
    mutated: bool,
    after_metadata_text: Option<String>,
    mutation_manifest: Value,
}

fn dependency_edit_receipt(input: DependencyEditReceiptInput<'_>) -> Value {
    with_portable_receipt_hash(
        input.root,
        json!({
            "command": format!("change depend {}", input.plan.action.as_str()),
            "root": path_string(input.root),
            "layout": layout_name(input.layout),
            "change": input.plan.change,
            "dependency": input.plan.dependency,
            "metadata_path": safe_relative_path(input.root, input.metadata_path),
            "valid": input.plan.valid,
            "dry_run": !input.execute,
            "mutated": input.mutated,
            "changed": input.plan.changed,
            "before": input.plan.before,
            "after": input.plan.after,
            "after_metadata": input.after_metadata_text,
            "issues": input.plan.issues.iter().map(super::json::change_dependency_issue_json).collect::<Vec<_>>(),
            "mutation_manifest": input.mutation_manifest,
        }),
    )
}

pub(crate) fn write_new_file(path: &Path, content: &str) -> std::io::Result<()> {
    let (parent, leaf) =
        CapabilityRoot::open_file_parent(CapabilityRootKind::Repository, path, true)?;
    parent.write_atomic(&leaf, content.as_bytes(), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_create_rejects_traversing_schema_output_path() {
        let base = std::env::temp_dir().join(format!(
            "cairn-authoring-output-path-escape-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let mut policy = load_policy_or_builtin_default(None).unwrap();
        let first_schema = policy
            .workflow_schemas
            .first_mut()
            .expect("default policy has workflow schema");
        let profile_id = first_schema.id.clone();
        first_schema.artifacts[0].output_path = "../../../../tmp/pwned".to_string();

        let err =
            create_change_with_profile(&base, "demo", Some(&profile_id), &policy).unwrap_err();
        assert!(err.to_string().contains("escapes change root"));
        assert!(!Path::new("/tmp/pwned").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn change_create_rejects_dangling_symlink_destination() {
        use std::os::unix::fs::symlink;

        let base = std::env::temp_dir().join(format!(
            "cairn-authoring-dangling-symlink-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        let outside = base.join("outside.md");
        let change_dir = repo.join(".cairn/changes/demo");
        std::fs::create_dir_all(&change_dir).unwrap();
        symlink(&outside, change_dir.join("proposal.md")).unwrap();

        let policy = load_policy_or_builtin_default(None).unwrap();
        let err = create_change_with_profile(&repo, "demo", None, &policy).unwrap_err();
        assert!(err.to_string().contains("symlink"));
        assert!(!outside.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
