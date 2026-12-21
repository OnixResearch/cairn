//! Suite 4: Workflow CLI Contract Verification for
//! `workflows/autonomous-hardening-loop.ncl`.
//!
//! Asserts structural DAG completeness, fail-closed verification semantics,
//! live fleet binary flags, global absence of `|| true` error swallowing and
//! dead/fail-open patterns, and optional live `lattice import --check`
//! validation when `lattice` is installed.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::SimError;

/// Relative path of the autonomous hardening workflow from the workspace root.
pub const HARDENING_WORKFLOW_REL_PATH: &str = "workflows/autonomous-hardening-loop.ncl";

const REQUIRED_NODES: [&str; 12] = [
    "vein_fleet_scan",
    "kamacite_quantities",
    "octet_hotspot_scan",
    "stage1_merge",
    "valence_cache_filter",
    "formal_proof_verify",
    "dst_seed_sweep",
    "verification_merge",
    "evaluate_verification_verdict",
    "verdict_branch",
    "record_valence_and_apply",
    "compile_mneme_immunity",
];

const FORBIDDEN_PATTERNS: [(&str, &str); 6] = [
    ("no_dead_from_bundle_flag", "--from-bundle"),
    (
        "no_nonexistent_compiler_lab_subcommand",
        "compiler-lab validate differential",
    ),
    ("no_hardcoded_zero_policy_hash", "0000000000000000"),
    ("no_fail_open_formal_ok", "FORMAL_OK=1"),
    ("no_fail_open_dst_ok", "DST_OK=1"),
    ("no_global_or_true_error_swallow", "|| true"),
];

const REQUIRED_SNIPPETS: [(&str, &str); 10] = [
    ("octet_fix_uses_plan_flag", "\"$OCTET_BIN\" fix --plan"),
    ("octet_fix_dry_run_mode", "--dry-run"),
    (
        "octet_seams_bans_raw_domain_strings",
        "--ban-raw-domain-strings",
    ),
    ("octet_seams_uses_fleet_index", "--fleet-index"),
    (
        "cairn_verify_contracts_require_contracts",
        "--require-contracts",
    ),
    ("fail_closed_verified_count", "VERIFIED_COUNT=0"),
    ("fail_closed_dst_missing_tool", "DST_VERDICT=MISSING_TOOL"),
    (
        "active_policy_json_path",
        "cairn-policy/generated/cairn-policy.json",
    ),
    ("active_policy_blake3_hasher", "\"$B3SUM_BIN\" --no-names"),
    (
        "valence_lookup_explicit_exit_code_gate",
        "if [ \"$rc\" -ne 0 ] && [ \"$rc\" -ne 1 ]; then",
    ),
];

/// Resolves the repository root containing `workflows/autonomous-hardening-loop.ncl`.
#[must_use]
pub fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    match manifest_dir.parent().and_then(Path::parent) {
        Some(root) => root.to_path_buf(),
        None => manifest_dir,
    }
}

/// Verifies all structural, live-CLI, and fail-closed invariants of the
/// autonomous hardening workflow source text.
pub fn verify_hardening_workflow_contract(source: &str) -> Result<(), SimError> {
    // 1. Verify all 12 expected DAG nodes are declared.
    for node in REQUIRED_NODES {
        let label_marker = format!("\"{node}\"");
        if !source.contains(&label_marker) {
            return Err(SimError::WorkflowContractViolation {
                rule: "missing_node",
                detail: format!("expected DAG node label `{node}`"),
            });
        }
    }

    // 2. Verify required live CLI invocations and fail-closed counters.
    for (rule, snippet) in REQUIRED_SNIPPETS {
        if !source.contains(snippet) {
            return Err(SimError::WorkflowContractViolation {
                rule,
                detail: format!("required snippet `{snippet}` not found"),
            });
        }
    }

    // 3. Verify `VERIFIED_COUNT=0` appears in BOTH formal_proof_verify and dst_seed_sweep.
    let verified_count_occurrences = source.matches("VERIFIED_COUNT=0").count();
    if verified_count_occurrences < 2 {
        return Err(SimError::WorkflowContractViolation {
            rule: "fail_closed_both_verification_stages",
            detail: format!(
                "expected VERIFIED_COUNT=0 in both formal_proof_verify and dst_seed_sweep; found {verified_count_occurrences}"
            ),
        });
    }

    // 4. Verify forbidden dead flags, fail-open assignments, and `|| true` are absent globally.
    for (rule, pattern) in FORBIDDEN_PATTERNS {
        if source.contains(pattern) {
            return Err(SimError::WorkflowContractViolation {
                rule,
                detail: format!("forbidden pattern `{pattern}` found in workflow"),
            });
        }
    }

    // 5. Verify dead `--apply` flag is never passed to `cargo-octet fix`.
    for line in source.lines() {
        if line.contains("\"$OCTET_BIN\" fix") && line.contains("--apply") {
            return Err(SimError::WorkflowContractViolation {
                rule: "no_dead_octet_fix_apply_flag",
                detail: format!("forbidden `--apply` flag on cargo-octet fix: {line}"),
            });
        }
    }

    // 6. Verify `octet_hotspot_scan` passes explicit repo root `"$CAIRN_ROOT"`.
    if let Some(octet_block) = extract_shell_config_block(source, "octet_hotspot_scan") {
        if !octet_block.contains("\"$CAIRN_ROOT\"") {
            return Err(SimError::WorkflowContractViolation {
                rule: "octet_seams_passes_repo_root",
                detail: String::from(
                    "octet_hotspot_scan must pass explicit repo root \"$CAIRN_ROOT\"",
                ),
            });
        }
    } else {
        return Err(SimError::WorkflowContractViolation {
            rule: "missing_octet_hotspot_scan_config",
            detail: String::from("could not locate shell_config for octet_hotspot_scan"),
        });
    }

    // 7. Verify `record_valence_and_apply` computes `RESOLVED_POLICY_HASH` and fails closed on
    //    malformed `quantities-receipt.json` without dead `cargo-octet fix` flags.
    if let Some(apply_block) = extract_shell_config_block(source, "record_valence_and_apply") {
        if apply_block.contains("--apply") || apply_block.contains("--from-bundle") {
            return Err(SimError::WorkflowContractViolation {
                rule: "octet_fix_live_flags",
                detail: String::from("record_valence_and_apply uses dead cargo-octet fix flags"),
            });
        }
        if !apply_block.contains("RESOLVED_POLICY_HASH") {
            return Err(SimError::WorkflowContractViolation {
                rule: "computed_policy_hash",
                detail: String::from("record_valence_and_apply must compute RESOLVED_POLICY_HASH"),
            });
        }
        if !apply_block.contains("malformed quantities-receipt.json") {
            return Err(SimError::WorkflowContractViolation {
                rule: "fail_closed_quantities_receipt_parse",
                detail: String::from(
                    "record_valence_and_apply must fail closed on malformed quantities-receipt.json",
                ),
            });
        }
    } else {
        return Err(SimError::WorkflowContractViolation {
            rule: "missing_record_valence_and_apply_config",
            detail: String::from("could not locate shell_config for record_valence_and_apply"),
        });
    }

    Ok(())
}

/// Runs `lattice import --check` against `workflow_path` when the `lattice`
/// binary is available in `PATH` or `~/.local/bin/lattice`.
///
/// Returns `Ok(true)` if `lattice import --check` ran and succeeded, `Ok(false)`
/// if `lattice` is not installed in the current environment, or `Err` if
/// `lattice` ran and rejected the workflow.
pub fn run_lattice_import_check_if_available(workflow_path: &Path) -> Result<bool, SimError> {
    let Some(lattice_bin) = find_lattice_binary() else {
        return Ok(false);
    };
    let output = Command::new(&lattice_bin)
        .arg("import")
        .arg("--check")
        .arg(workflow_path)
        .output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(SimError::WorkflowContractViolation {
            rule: "lattice_import_check",
            detail: format!(
                "lattice import --check failed (status={}): stdout=`{stdout}` stderr=`{stderr}`",
                output.status
            ),
        });
    }
    Ok(true)
}

/// Negative oracle proof: injecting each forbidden dead flag, fail-open pattern,
/// or `|| true` anywhere in the workflow MUST be rejected by
/// [`verify_hardening_workflow_contract`].
pub fn verify_negative_workflow_oracles(valid_source: &str) -> Result<(), SimError> {
    let corruptions: [(&str, String); 8] = [
        (
            "from_bundle",
            valid_source.replace(
                "\"$OCTET_BIN\" fix --plan",
                "\"$OCTET_BIN\" fix --from-bundle",
            ),
        ),
        (
            "octet_fix_apply",
            valid_source.replace(
                "\"$OCTET_BIN\" fix --plan \"$HARDENING_OUT/octet-rustfix.json\" --root \"$CAIRN_ROOT\" --output-format json",
                "\"$OCTET_BIN\" fix --plan \"$HARDENING_OUT/octet-rustfix.json\" --apply",
            ),
        ),
        (
            "compiler_lab_validate_differential",
            format!("{valid_source}\n# compiler-lab validate differential\n"),
        ),
        (
            "hardcoded_zero_policy_hash",
            valid_source.replace(
                "value = \"\"",
                "value = \"0000000000000000000000000000000000000000000000000000000000000000\"",
            ),
        ),
        (
            "fail_open_formal_ok",
            valid_source.replacen("VERIFIED_COUNT=0", "FORMAL_OK=1", 1),
        ),
        (
            "fail_open_dst_ok",
            valid_source.replacen("VERIFIED_COUNT=0", "DST_OK=1", 2),
        ),
        (
            "octet_seams_swallow_error",
            valid_source.replace(
                "\"$CAIRN_ROOT\" > \"$TMP_SEAMS\"",
                "\"$CAIRN_ROOT\" > \"$TMP_SEAMS\" || true",
            ),
        ),
        (
            "global_or_true_anywhere",
            valid_source.replace(
                "printf 'valence_filter=%s\\n' \"$FILTER_OUT\"",
                "printf 'valence_filter=%s\\n' \"$FILTER_OUT\" || true",
            ),
        ),
    ];

    for (name, mutated) in corruptions {
        if verify_hardening_workflow_contract(&mutated).is_ok() {
            return Err(SimError::NegativeOracleDidNotFire {
                oracle: match name {
                    "from_bundle" => "workflow_from_bundle",
                    "octet_fix_apply" => "workflow_octet_fix_apply",
                    "compiler_lab_validate_differential" => "workflow_compiler_lab_differential",
                    "hardcoded_zero_policy_hash" => "workflow_zero_policy_hash",
                    "fail_open_formal_ok" => "workflow_fail_open_formal",
                    "fail_open_dst_ok" => "workflow_fail_open_dst",
                    "octet_seams_swallow_error" => "workflow_octet_seams_swallow",
                    _ => "workflow_global_or_true",
                },
            });
        }
    }
    Ok(())
}

fn extract_shell_config_block<'a>(source: &'a str, node_name: &str) -> Option<&'a str> {
    let needle = format!("shell_config {node_name} ");
    let start = source.find(&needle)?;
    let rest = &source[start..];
    let body_start = rest.find("m%\"")?;
    let after_open = &rest[body_start + 3..];
    let body_end = after_open.find("\"%,")?;
    Some(&after_open[..body_end])
}

fn find_lattice_binary() -> Option<PathBuf> {
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("lattice");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let local_bin = PathBuf::from(home).join(".local/bin/lattice");
        if local_bin.is_file() {
            return Some(local_bin);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autonomous_hardening_workflow_matches_live_cli_and_fail_closed_contract(
    ) -> Result<(), SimError> {
        let workflow_path = workspace_root().join(HARDENING_WORKFLOW_REL_PATH);
        let source = std::fs::read_to_string(&workflow_path)?;
        verify_hardening_workflow_contract(&source)?;
        let _checked_with_lattice = run_lattice_import_check_if_available(&workflow_path)?;
        Ok(())
    }

    #[test]
    fn negative_workflow_oracles_reject_every_forbidden_regression() -> Result<(), SimError> {
        let workflow_path = workspace_root().join(HARDENING_WORKFLOW_REL_PATH);
        let source = std::fs::read_to_string(&workflow_path)?;
        verify_negative_workflow_oracles(&source)?;
        Ok(())
    }
}
