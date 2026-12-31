use std::{env, error::Error, path::Path};

mod active_loop;
mod adoption;
mod adr;
mod agent_benchmark;
mod agent_guidance_shell;
mod agent_receipt;
mod agents_cli;
mod annotate;
mod archive_compaction;
mod authenticated_inputs;
mod bootstrap;
mod bootstrap_fs;
mod check_evidence;
mod cli_core;
mod cross_repo_dependencies;
mod determinism;
mod developer_experience;
mod developer_loop;
mod drain_plan;
mod evidence;
mod evidence_manifest;
mod evidence_registry;
mod function_address;
mod generated_agent_workflow_shell;
mod global_registry;
mod hash_algorithm_policy;
mod hybrid_authoring;
mod lifecycle;
mod lifecycle_data;
mod lifecycle_store;
mod lifecycle_store_shell;
mod lsp;
mod machine;
mod mcp;
mod migration;
mod native;
mod nickel_export_boundary;
mod observations;
mod oxide_lifecycle_patterns;
mod plan_receipts;
mod policy;
mod policy_exception;
mod preserves_corpus;
mod probe;
mod project_policy;
#[cfg(feature = "prose")]
mod prose;
#[cfg(feature = "collab-cob")]
mod radicle_change;
mod readiness;
mod receipt_preserves_diff;
mod receipt_verify_content_hash;
#[cfg(feature = "advisory")]
mod refinement_typed_dependencies;
mod release_decision;
mod release_evidence;
mod release_readiness;
mod release_run;
mod rename_classification;
#[cfg(feature = "advisory")]
mod requirement_consistency;
mod requirement_id_registry;
#[cfg(feature = "advisory")]
mod revision_classification;
mod rfd;
mod runtime_evidence;
#[cfg(feature = "advisory")]
mod scoped_claim_derivations;
mod selected_work;
mod semantic_review;
mod source_review;
mod stack_provenance;
mod state_machine_receipt;
mod steel_orchestration;
mod support;
#[cfg(feature = "advisory")]
mod support_maintenance;
mod targeted_context;
mod test_harness;
mod toolchain_profile_matrix;
mod trace_index;
mod tracey;
#[cfg(feature = "advisory")]
mod typed_requirement_contracts;
mod verification_impact;
mod view;
mod vo;
mod workflow;
mod workflow_obligations;
mod worksets;
mod workspace_contract_matrix;
mod workspace_index;

// r[impl cli_maintainability.main_compat_release_followup.focused_modules]
// r[impl cli_maintainability.main_compat_release_followup.focused_modules.visible_boundaries]
// r[impl cli_maintainability.main_compat_release_followup.focused_modules.narrow_bridges]
mod collaboration;
#[cfg(feature = "advisory")]
mod concurrent_change_footprints;
mod config_export;
mod content_addressed_evidence;
#[cfg(feature = "advisory")]
mod convergence;

use adoption::run_adoption;
use adr::run_adr;
use collaboration::run_collaboration;
use determinism::run_determinism;
use developer_loop::run_developer_loop;
use evidence::run_evidence;
use evidence_manifest::run_evidence_manifest;
use generated_agent_workflow_shell::run_agent;
use hash_algorithm_policy::run_hash_policy;
use lifecycle_store_shell::{prepare_invocation, run_context};
use machine::{
    run_machine, MachineRunError, MACHINE_BOOTSTRAP_POLICY_STATUS, MACHINE_HOST_OUTPUT_STATUS,
};
use mcp::run_mcp;
use native::{
    run_change, run_doctor, run_implementation_ready, run_init, run_spec, run_status, run_validate,
};
use policy::run_policy;
use policy_exception::run_policy_exception;
#[cfg(feature = "collab-cob")]
use radicle_change::run_cob;
use receipt_preserves_diff::run_receipt_preserves_diff;
use receipt_verify_content_hash::run_receipt_verify_content_hash;
use release_decision::run_release;
use requirement_id_registry::run_requirement_registry;
use rfd::run_rfd;
use runtime_evidence::run_runtime_evidence;
use semantic_review::run_review;
use state_machine_receipt::run_state_machine_receipt;
use support::{print_usage, read_option, reject_legacy_only_lifecycle_root};
use toolchain_profile_matrix::run_toolchain_profile;
use tracey::{run_traceability, run_tracey};
use verification_impact::run_verification_impact;
use view::run_view;
use vo::run_vo;
use workflow::run_workflow;
use workspace_contract_matrix::run_workspace_contract;

fn main() {
    let invoked_as = env::args().next().unwrap_or_default();
    let all_args = env::args().skip(1).collect::<Vec<_>>();
    if all_args.first().map(String::as_str) == Some("--machine") {
        finish_machine(run_machine(all_args.into_iter().skip(1).collect()));
        return;
    }
    if invoked_as.ends_with("ironspec") {
        eprintln!("warning: `ironspec` is a compatibility alias; use canonical `cairn`");
    }
    if all_args.first().map(String::as_str) == Some("agents") {
        let code = agents_cli::run_agents(&all_args[1..]);
        if code != 0 {
            std::process::exit(code);
        }
        return;
    }
    if let Err(err) = run(all_args) {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn finish_machine(result: Result<u8, MachineRunError>) {
    let status = match result {
        Ok(status) => status,
        Err(MachineRunError::PolicyUnavailable) => {
            eprintln!("error: cairn.cli.policy_error");
            MACHINE_BOOTSTRAP_POLICY_STATUS
        }
        Err(MachineRunError::HostOutputFailure) => MACHINE_HOST_OUTPUT_STATUS,
    };
    if status != 0 {
        std::process::exit(i32::from(status));
    }
}

// r[impl cairn.lifecycle_directory.legacy_diagnostic.normal_command]
fn command_requires_native_lifecycle(command: &str) -> bool {
    matches!(
        command,
        "init"
            | "new"
            | "next"
            | "check"
            | "land"
            | "change"
            | "compact"
            | "template"
            | "scaffold"
            | "discover-specs"
            | "spec"
            | "status"
            | "context"
            | "doctor"
            | "validate"
            | "view"
            | "workflow"
            | "readiness"
            | "drain-plan"
            | "observe"
            | "implementation-ready"
            | "adoption"
            | "release-readiness"
            | "lifecycle"
            | "traceability"
            | "tracey"
            | "verification-impact"
            | "gate"
            | "gate-context"
            | "sync"
            | "archive"
    )
}

fn run(all_args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let Some(command) = all_args.first() else {
        print_usage();
        return Ok(());
    };
    if cli_core::maybe_handle_subcommand_help(command, &all_args[1..]) {
        return Ok(());
    }
    if command == "selected-work" {
        return selected_work::run_selected_work(all_args[1..].to_vec());
    }
    if command == "context"
        && all_args.get(1).map(String::as_str) == Some("read")
        && !all_args
            .iter()
            .any(|arg| arg == "--root" || arg == "--lifecycle-store")
    {
        return Err("context read requires an explicit --root or --lifecycle-store".into());
    }
    let prepared = prepare_invocation(command, all_args[1..].to_vec())?;
    if command_requires_native_lifecycle(command) {
        let selected_root = read_option(prepared.args.clone(), "--root", ".");
        reject_legacy_only_lifecycle_root(Path::new(&selected_root))?;
    }
    let root_local = prepared.root_local;
    let mut args = prepared.args.into_iter();

    match command.as_str() {
        "--help" | "-h" | "help" | "--help-all" => print_usage(),
        "--version" | "-V" => println!("cairn {}", env!("CARGO_PKG_VERSION")),
        "new" => cli_core::run_new(args.collect())?,
        "next" => cli_core::run_next(args.collect())?,
        "check" => cli_core::run_check(args.collect())?,
        "land" => cli_core::run_land(args.collect())?,
        "collab" => cli_core::run_collab(args.collect())?,
        "advisory" => cli_core::run_advisory(args.collect())?,
        "completions" => cli_core::run_completions(args.collect())?,
        "init" => run_init(args.collect())?,
        "setup" => bootstrap::run(args.collect())?,
        "change" => run_change(args.collect())?,
        "check-evidence" => check_evidence::run_check_evidence(args.collect())?,
        "claim-derivation" => {
            #[cfg(feature = "advisory")]
            scoped_claim_derivations::run(args.collect())?;
            #[cfg(not(feature = "advisory"))]
            return Err("`claim-derivation` requires the `advisory` feature (rebuild cairn-cli with `--features advisory`)".into());
        }
        "support-maintenance" => {
            #[cfg(feature = "advisory")]
            support_maintenance::run(args.collect())?;
            #[cfg(not(feature = "advisory"))]
            return Err("`support-maintenance` requires the `advisory` feature (rebuild cairn-cli with `--features advisory`)".into());
        }
        "refinement" => {
            #[cfg(feature = "advisory")]
            refinement_typed_dependencies::run(args.collect())?;
            #[cfg(not(feature = "advisory"))]
            return Err("`refinement` requires the `advisory` feature (rebuild cairn-cli with `--features advisory`)".into());
        }
        "source-review" => source_review::run(args.collect())?,
        "requirement-contract" => {
            #[cfg(feature = "advisory")]
            typed_requirement_contracts::run(args.collect())?;
            #[cfg(not(feature = "advisory"))]
            return Err("`requirement-contract` requires the `advisory` feature (rebuild cairn-cli with `--features advisory`)".into());
        }
        "footprints" => {
            let rest: Vec<String> = args.collect();
            if rest.first().map(String::as_str) == Some("kiln-claims") {
                active_loop::run_footprints_kiln_claims(rest[1..].to_vec())?;
            } else {
                #[cfg(feature = "advisory")]
                concurrent_change_footprints::run(rest)?;
                #[cfg(not(feature = "advisory"))]
                return Err("`footprints` requires the `advisory` feature (rebuild cairn-cli with `--features advisory`)".into());
            }
        }
        "convergence" => {
            #[cfg(feature = "advisory")]
            convergence::run(args.collect())?;
            #[cfg(not(feature = "advisory"))]
            return Err("`convergence` requires the `advisory` feature (rebuild cairn-cli with `--features advisory`)".into());
        }
        "revision" => {
            #[cfg(feature = "advisory")]
            revision_classification::run(args.collect())?;
            #[cfg(not(feature = "advisory"))]
            return Err("`revision` requires the `advisory` feature (rebuild cairn-cli with `--features advisory`)".into());
        }
        "requirement-analysis" => {
            #[cfg(feature = "advisory")]
            requirement_consistency::run(args.collect())?;
            #[cfg(not(feature = "advisory"))]
            return Err("`requirement-analysis` requires the `advisory` feature (rebuild cairn-cli with `--features advisory`)".into());
        }
        "prose" => {
            let rest: Vec<String> = args.collect();
            if rest.first().map(String::as_str) == Some("check-adoc") {
                hybrid_authoring::run_prose_check_adoc(&rest[1..])?;
            } else {
                #[cfg(feature = "prose")]
                prose::run(rest)?;
                #[cfg(not(feature = "prose"))]
                return Err(
                    "`prose` requires the `prose` feature (rebuild cairn-cli with `--features prose`)"
                        .into(),
                );
            }
        }
        "compact" => archive_compaction::run_compact(args.collect())?,
        "template" => developer_experience::run_template(args.collect())?,
        "scaffold" => developer_experience::run_scaffold(args.collect())?,
        "discover-specs" => developer_experience::run_discover_specs(args.collect())?,
        "spec" => run_spec(
            args.collect(),
            root_local
                .as_ref()
                .ok_or("spec root resolution is unavailable")?,
        )?,
        "implementation-ready" => run_implementation_ready(args.collect())?,
        "drain-plan" => drain_plan::run_drain_plan(args.collect())?,
        "status" => run_status(
            args.collect(),
            root_local
                .as_ref()
                .ok_or("status root resolution is unavailable")?,
        )?,
        "store" => lifecycle_store::run_store(args.collect())?,
        "context" => {
            let context_args: Vec<String> = args.collect();
            if context_args.first().map(String::as_str) == Some("read") {
                targeted_context::run(context_args)?;
            } else {
                run_context(
                    context_args,
                    root_local
                        .as_ref()
                        .ok_or("context root resolution is unavailable")?,
                )?;
            }
        }
        "config" => config_export::run_config(args.collect())?,
        "doctor" => run_doctor(
            args.collect(),
            root_local
                .as_ref()
                .ok_or("doctor root resolution is unavailable")?,
        )?,
        "validate" => run_validate(
            args.collect(),
            root_local
                .as_ref()
                .ok_or("validate root resolution is unavailable")?,
        )?,
        "view" => run_view(args.collect())?,
        "workflow" => run_workflow(args.collect(), root_local.as_ref())?,
        "obligation" => workflow_obligations::run(args.collect())?,
        "readiness" => readiness::run_readiness(args.collect())?,
        "observe" => observations::run(args.collect())?,
        "adoption" => run_adoption(args.collect())?,
        "workset" => worksets::run_workset(args.collect())?,
        "release-readiness" => release_readiness::run_release_readiness(args.collect())?,
        "release-decision" => run_release(args.collect())?,
        "release-evidence" => release_evidence::run_release_evidence(args.collect())?,
        "release-run" => release_run::run_release_run(args.collect())?,
        "lifecycle" => lifecycle_data::run_lifecycle_data(args.collect())?,
        "lifecycle-patterns" => {
            oxide_lifecycle_patterns::run_oxide_lifecycle_patterns(args.collect())?
        }
        "determinism" => run_determinism(args.collect())?,
        "developer-loop" => run_developer_loop(args.collect())?,
        "agent" => run_agent(args.collect())?,
        "agent-benchmark" => agent_benchmark::run(args.collect())?,
        "annotate" => annotate::run_annotate(args.collect())?,
        "adr" => run_adr(args.collect())?,
        "agent-receipt" => agent_receipt::run_agent_receipt(args.collect())?,
        "evidence" => run_evidence(args.collect())?,
        "evidence-manifest" => run_evidence_manifest(args.collect())?,
        "hash-policy" => run_hash_policy(args.collect())?,
        "registry" => global_registry::run_global_registry(args.collect())?,
        "requirement-registry" => run_requirement_registry(args.collect())?,
        "policy" => run_policy(args.collect())?,
        "policy-exception" => run_policy_exception(args.collect())?,
        "preserves-corpus" => preserves_corpus::run_preserves_corpus(args.collect())?,
        "probe" => probe::run_probe(args.collect())?,
        "runtime-evidence" => run_runtime_evidence(args.collect())?,
        "rfd" => run_rfd(args.collect())?,
        "verification-obligation" => run_vo(args.collect())?,
        "collaboration" => run_collaboration(args.collect())?,
        "cob" => {
            #[cfg(feature = "collab-cob")]
            run_cob(args.collect())?;
            #[cfg(not(feature = "collab-cob"))]
            return Err(
                "`cob` requires the `collab-cob` feature (rebuild cairn-cli with `--features collab-cob`)"
                    .into(),
            );
        }
        "radicle" => {
            return Err("the Radicle runtime command was removed; use `cairn cob` with an explicit Git repository".into());
        }
        "state-machine-receipt" => run_state_machine_receipt(args.collect())?,
        "traceability" => run_traceability(args.collect())?,
        "tracey" => run_tracey(args.collect())?,
        "verification-impact" => run_verification_impact(args.collect())?,
        "review" => run_review(args.collect())?,
        "steel-orchestration" => steel_orchestration::run_steel_orchestration(args.collect())?,
        "test-harness" => test_harness::run_test_harness(args.collect())?,
        "toolchain-profile" => run_toolchain_profile(args.collect())?,
        "workspace-contract" => run_workspace_contract(args.collect())?,
        "rename-classification" => {
            rename_classification::run_rename_classification(args.collect())?
        }
        "migrate" => migration::run_migrate(args.collect())?,
        "index" => workspace_index::run_index(args.collect())?,
        "lsp" => lsp::run_lsp(args.collect())?,
        "mcp" => run_mcp(args.collect())?,
        "gate" => lifecycle::run_gate(args.collect())?,
        "gate-context" => {
            let Some(change) = args.next().filter(|change| !change.is_empty()) else {
                return Err("gate-context requires a change name".into());
            };
            lifecycle::run_change_context(args.collect(), &change)?;
        }
        "sync" => {
            let Some(change) = args.next().filter(|change| !change.is_empty()) else {
                return Err("sync requires a change name".into());
            };
            lifecycle::run_sync(args.collect(), &change)?;
        }
        "archive" => {
            let Some(change) = args.next().filter(|change| !change.is_empty()) else {
                return Err("archive requires a change name".into());
            };
            lifecycle::run_archive(args.collect(), &change)?;
        }
        "receipt-preserves-diff" => run_receipt_preserves_diff(args.collect())?,
        "receipt-verify-content-hash" => run_receipt_verify_content_hash(args.collect())?,
        unknown => {
            let suggestion = cli_core::suggest_similar_command(unknown)
                .map(|cmd| format!("\n  did you mean `{cmd}`?"))
                .unwrap_or_default();
            return Err(format!(
                "unknown command: {unknown}{suggestion}\n\nusage: cairn <command> [args]\nrun `cairn agents` for orientation or `cairn --help` for all commands"
            )
            .into());
        }
    }
    Ok(())
}
