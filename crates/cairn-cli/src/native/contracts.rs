use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use cairn_core::{
    blake3_hex, KamaciteDomainTypesInventory, ValenceContractCacheMatch, ValenceVerificationCache,
};
use serde_json::json;

use crate::support::{
    create_private_temp_dir, detect_layout, has_flag, path_string, print_json,
    read_bounded_text_no_symlink, read_option, read_string_option, reject_positional_arguments,
    reject_unknown_options_with_flags, run_bounded_command, scan_repo, CapabilityRoot,
    CapabilityRootKind, DEFAULT_STDERR_MAX_BYTES, DEFAULT_STDOUT_MAX_BYTES,
    DEFAULT_TOOL_TIMEOUT_MS,
};

const VERIFY_CONTRACTS_SCHEMA_V1: &str = "cairn.verify-contracts.v1";
const DOMAIN_TYPES_LEAN_FILE: &str = "DomainTypesEquiv.lean";
const MAX_CONTRACT_INPUT_BYTES: u64 = 16 * 1024 * 1024;

struct VerifyContractsReport {
    change: String,
    passed: bool,
    contracts_verified: usize,
    types_generated: Vec<String>,
    lean_verified: bool,
    cache_hit: bool,
    provenance_badges: Vec<String>,
    receipt_path: Option<String>,
    diagnostics: Vec<String>,
}

impl VerifyContractsReport {
    fn emit(&self, json_output: bool) -> Result<(), Box<dyn Error>> {
        if json_output {
            print_json(json!({
                "schema": VERIFY_CONTRACTS_SCHEMA_V1,
                "change": self.change,
                "passed": self.passed,
                "contracts_verified": self.contracts_verified,
                "types_generated": self.types_generated,
                "lean_verified": self.lean_verified,
                "cache_hit": self.cache_hit,
                "provenance_badges": self.provenance_badges,
                "receipt_path": self.receipt_path,
                "diagnostics": self.diagnostics,
            }))
        } else {
            let status = if self.passed { "PASS" } else { "FAIL" };
            println!("change verify-contracts: {} [{status}]", self.change);
            println!("  contracts_verified: {}", self.contracts_verified);
            if self.types_generated.is_empty() {
                println!("  types_generated: none");
            } else {
                println!("  types_generated: {}", self.types_generated.join(", "));
            }
            println!("  lean_verified: {}", self.lean_verified);
            println!("  cache_hit: {}", self.cache_hit);
            if self.provenance_badges.is_empty() {
                println!("  provenance_badges: none");
            } else {
                println!(
                    "  provenance_badges: {}",
                    self.provenance_badges.join(" · ")
                );
            }
            match &self.receipt_path {
                Some(path) => println!("  receipt_path: {path}"),
                None => println!("  receipt_path: none"),
            }
            for diagnostic in &self.diagnostics {
                println!("  diagnostic: {diagnostic}");
            }
            Ok(())
        }
    }
}

pub(super) fn run_change_verify_contracts(
    args: Vec<String>,
    change: &str,
) -> Result<(), Box<dyn Error>> {
    reject_unknown_options_with_flags(
        &args,
        &[
            "--root",
            "--kamacite-bin",
            "--lean-bin",
            "--out-dir",
            "--valence-cache",
        ],
        &["--require-contracts", "--json", "--allow-valence-cache"],
    )?;
    reject_positional_arguments(&args)?;

    let root = read_option(args.clone(), "--root", ".");
    let kamacite_bin =
        read_string_option(&args, "--kamacite-bin").unwrap_or_else(|| "kamacite-validate".into());
    let lean_bin = read_string_option(&args, "--lean-bin");
    let explicit_out_dir = read_string_option(&args, "--out-dir").map(PathBuf::from);
    let require_contracts = has_flag(&args, "--require-contracts");
    let json_output = has_flag(&args, "--json");
    let _allow_valence_cache_compat = has_flag(&args, "--allow-valence-cache");
    let valence_cache = match read_string_option(&args, "--valence-cache") {
        Some(path) => {
            let text = read_bounded_text_no_symlink(
                Path::new(&path),
                MAX_CONTRACT_INPUT_BYTES,
                "valence verification cache",
            )
            .map_err(|err| format!("valence_cache: failed to read {path}: {err}"))?;
            let cache = ValenceVerificationCache::from_json_str(&text)
                .map_err(|err| format!("valence_cache ({path}): {err}"))?;
            Some(cache)
        }
        None => None,
    };

    let selected = detect_layout(&root);
    let status = scan_repo(root.clone(), selected.layout)?;
    let Some(change_status) = status
        .changes
        .iter()
        .find(|candidate| candidate.name == change)
    else {
        return Err(format!("change not found: {change}").into());
    };

    let contracts = &change_status.executable_contracts;
    if contracts.is_empty() {
        let mut diagnostics = Vec::new();
        let passed = !require_contracts;
        if require_contracts {
            diagnostics.push(format!(
                "change '{change}' has no executable .ncl contracts under specs/<domain>/*.ncl (--require-contracts is set)"
            ));
        }
        let report = VerifyContractsReport {
            change: change.to_string(),
            passed,
            contracts_verified: 0,
            types_generated: Vec::new(),
            lean_verified: false,
            cache_hit: false,
            provenance_badges: Vec::new(),
            receipt_path: None,
            diagnostics,
        };
        report.emit(json_output)?;
        return if report.passed {
            Ok(())
        } else {
            Err(format!("change '{change}' has no executable contracts").into())
        };
    }

    if let Some(cache) = &valence_cache {
        let repo_root = CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, &root)?;
        let mut contract_hashes = Vec::with_capacity(contracts.len());
        for contract in contracts {
            let bytes = repo_root
                .read_bounded_path(Path::new(contract), MAX_CONTRACT_INPUT_BYTES)
                .map_err(|err| format!("failed to read executable contract {contract}: {err}"))?;
            contract_hashes.push(blake3_hex(&bytes));
        }
        match evaluate_valence_cache_for_contracts(cache, &contract_hashes, lean_bin.is_some()) {
            Err(refuted_diag) => {
                let report = VerifyContractsReport {
                    change: change.to_string(),
                    passed: false,
                    contracts_verified: 0,
                    types_generated: Vec::new(),
                    lean_verified: false,
                    cache_hit: false,
                    provenance_badges: Vec::new(),
                    receipt_path: None,
                    diagnostics: vec![refuted_diag],
                };
                report.emit(json_output)?;
                return Err(format!("contract verification failed for change '{change}'").into());
            }
            Ok(Some(cache_match)) => {
                let report = VerifyContractsReport {
                    change: change.to_string(),
                    passed: true,
                    contracts_verified: contracts.len(),
                    types_generated: Vec::new(),
                    lean_verified: cache_match.lean_verified,
                    cache_hit: true,
                    provenance_badges: cache_match.provenance_badges,
                    receipt_path: None,
                    diagnostics: Vec::new(),
                };
                report.emit(json_output)?;
                return Ok(());
            }
            Ok(None) => {}
        }
    }

    let (out_dir, cleanup_scratch) = match explicit_out_dir {
        Some(dir) => {
            CapabilityRoot::open_or_create(CapabilityRootKind::Repository, &dir).map_err(
                |err| {
                    format!(
                        "failed to create verify-contracts output directory {}: {err}",
                        dir.display()
                    )
                },
            )?;
            (dir, false)
        }
        None => (
            create_private_temp_dir("cairn-verify-contracts").map_err(|err| {
                format!("failed to create verify-contracts scratch directory: {err}")
            })?,
            true,
        ),
    };
    let receipt_file = out_dir.join("receipt.json");
    let receipt_path_str = path_string(&receipt_file);

    let mut kamacite_args = vec!["generate-domain-types".to_string()];
    for contract in contracts {
        kamacite_args.push("--file".to_string());
        kamacite_args.push(contract.clone());
    }
    kamacite_args.push("--out-dir".to_string());
    kamacite_args.push(path_string(&out_dir));
    kamacite_args.push("--receipt-out".to_string());
    kamacite_args.push(receipt_path_str.clone());

    let mut diagnostics = Vec::new();
    let mut types_generated = Vec::new();
    let mut contracts_verified = 0usize;
    let mut lean_verified = false;
    let mut passed = false;

    match run_bounded_command(
        &kamacite_bin,
        &kamacite_args,
        None,
        DEFAULT_TOOL_TIMEOUT_MS,
        DEFAULT_STDOUT_MAX_BYTES,
        DEFAULT_STDERR_MAX_BYTES,
    ) {
        Err(err) => {
            diagnostics.push(format!(
                "failed to execute kamacite binary '{kamacite_bin}': {err}"
            ));
        }
        Ok(output) => {
            if !output.success {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let code = output
                    .exit_code
                    .map_or_else(|| "terminated by signal".to_string(), |c| c.to_string());
                diagnostics.push(format!(
                    "kamacite generate-domain-types exited with status {code}"
                ));
                if !stderr.is_empty() {
                    diagnostics.push(format!("kamacite stderr: {stderr}"));
                }
                if !stdout.is_empty() {
                    diagnostics.push(format!("kamacite stdout: {stdout}"));
                }
                if let Ok(receipt_text) = read_bounded_text_no_symlink(
                    &receipt_file,
                    MAX_CONTRACT_INPUT_BYTES,
                    "kamacite receipt",
                ) {
                    if let Err(err) = KamaciteDomainTypesInventory::from_json_str(&receipt_text) {
                        diagnostics.push(err);
                    }
                }
            } else {
                match read_bounded_text_no_symlink(
                    &receipt_file,
                    MAX_CONTRACT_INPUT_BYTES,
                    "kamacite receipt",
                ) {
                    Err(err) => {
                        diagnostics.push(format!(
                            "failed to read kamacite receipt {}: {err}",
                            receipt_file.display()
                        ));
                    }
                    Ok(receipt_text) => {
                        match KamaciteDomainTypesInventory::from_json_str(&receipt_text) {
                            Err(err) => {
                                diagnostics.push(err);
                            }
                            Ok(inventory) => {
                                contracts_verified = contracts.len();
                                types_generated = inventory
                                    .contracts
                                    .into_iter()
                                    .map(|contract| contract.type_name)
                                    .collect();
                                types_generated.sort();
                                types_generated.dedup();
                                passed = true;

                                if let Some(lean_path) = lean_bin {
                                    let lean_file = out_dir.join(DOMAIN_TYPES_LEAN_FILE);
                                    if !lean_file.is_file() {
                                        diagnostics.push(format!(
                                            "expected Lean equivalence file not found: {}",
                                            lean_file.display()
                                        ));
                                        passed = false;
                                    } else {
                                        let lean_args =
                                            vec!["--".to_string(), path_string(&lean_file)];
                                        match run_bounded_command(
                                            &lean_path,
                                            &lean_args,
                                            None,
                                            DEFAULT_TOOL_TIMEOUT_MS,
                                            DEFAULT_STDOUT_MAX_BYTES,
                                            DEFAULT_STDERR_MAX_BYTES,
                                        ) {
                                            Err(err) => {
                                                diagnostics.push(format!(
                                                    "failed to execute lean binary '{lean_path}': {err}"
                                                ));
                                                passed = false;
                                            }
                                            Ok(lean_out) if lean_out.success => {
                                                lean_verified = true;
                                            }
                                            Ok(lean_out) => {
                                                let stderr =
                                                    String::from_utf8_lossy(&lean_out.stderr)
                                                        .trim()
                                                        .to_string();
                                                let stdout =
                                                    String::from_utf8_lossy(&lean_out.stdout)
                                                        .trim()
                                                        .to_string();
                                                let code = lean_out.exit_code.map_or_else(
                                                    || "terminated by signal".to_string(),
                                                    |c| c.to_string(),
                                                );
                                                diagnostics.push(format!(
                                                    "lean verification of {} exited with status {code}",
                                                    lean_file.display()
                                                ));
                                                if !stderr.is_empty() {
                                                    diagnostics
                                                        .push(format!("lean stderr: {stderr}"));
                                                }
                                                if !stdout.is_empty() {
                                                    diagnostics
                                                        .push(format!("lean stdout: {stdout}"));
                                                }
                                                passed = false;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let receipt_path = (!cleanup_scratch && receipt_file.is_file()).then_some(receipt_path_str);
    if cleanup_scratch {
        let _ = fs::remove_dir_all(&out_dir);
    }
    let report = VerifyContractsReport {
        change: change.to_string(),
        passed,
        contracts_verified,
        types_generated,
        lean_verified,
        cache_hit: false,
        provenance_badges: Vec::new(),
        receipt_path,
        diagnostics,
    };
    report.emit(json_output)?;
    if report.passed {
        Ok(())
    } else {
        Err(format!("contract verification failed for change '{change}'").into())
    }
}

fn find_refuted_cache_entry(
    cache: &ValenceVerificationCache,
    contract_hashes: &[String],
) -> Option<String> {
    let mut target_hashes: Vec<String> = contract_hashes.to_vec();
    if contract_hashes.len() > 1 {
        target_hashes.push(cairn_core::compute_valence_contract_bundle_hash(
            contract_hashes,
        ));
    }
    for (key, entry) in &cache.entries {
        if !entry.verdict.eq_ignore_ascii_case("refuted") {
            continue;
        }
        if target_hashes.iter().any(|hash| {
            entry.canonical_fn_blake3 == *hash
                || (!entry.contract_hash.is_empty() && entry.contract_hash == *hash)
        }) {
            return Some(key.clone());
        }
    }
    None
}

fn evaluate_valence_cache_for_contracts(
    cache: &ValenceVerificationCache,
    contract_hashes: &[String],
    lean_requested: bool,
) -> Result<Option<ValenceContractCacheMatch>, String> {
    if let Some(refuted_key) = find_refuted_cache_entry(cache, contract_hashes) {
        return Err(format!(
            "valence verification cache records a refuted verdict for entry '{refuted_key}'"
        ));
    }
    let cache_match = cache.match_contracts(contract_hashes);
    if cache_match.refuted {
        return Err(
            "valence verification cache records a refuted verdict for matched contracts"
                .to_string(),
        );
    }
    let lean_satisfied = !lean_requested || cache_match.lean_verified;
    if cache_match.cache_hit && lean_satisfied {
        Ok(Some(cache_match))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cairn_core::ValenceCacheEntry;
    use std::collections::BTreeMap;

    fn sample_entry(
        key_hash: &str,
        hash: &str,
        verifier_kind: &str,
        verdict: &str,
        badge: &str,
    ) -> ValenceCacheEntry {
        ValenceCacheEntry {
            schema: None,
            key_hash: key_hash.to_string(),
            canonical_fn_blake3: hash.to_string(),
            contract_hash: hash.to_string(),
            policy_hash: String::new(),
            verifier_kind: verifier_kind.to_string(),
            verifier_version: String::new(),
            verdict: verdict.to_string(),
            proof_artifact_hash: (verifier_kind == "lean4_proof")
                .then(|| blake3_hex(b"lean4-proof-artifact")),
            provenance_badge: badge.to_string(),
            observed_repos: Vec::new(),
            attestation: None,
        }
    }

    #[test]
    fn valence_cache_cannot_bypass_lean_when_not_lean_verified() {
        let hash = blake3_hex(b"{ X = String }");
        let entry_key = blake3_hex(b"kamacite-only");
        let mut entries = BTreeMap::new();
        entries.insert(
            entry_key.clone(),
            sample_entry(
                &entry_key,
                &hash,
                "kamacite",
                "verified",
                "✓ Kamacite contract",
            ),
        );
        let cache = ValenceVerificationCache {
            schema: "valence.verification-cache.v1".to_string(),
            entries,
        };
        assert!(
            evaluate_valence_cache_for_contracts(&cache, &[hash.clone()], false)
                .expect("no refute")
                .is_some()
        );
        assert!(evaluate_valence_cache_for_contracts(&cache, &[hash], true)
            .expect("no refute")
            .is_none());
    }

    #[test]
    fn valence_cache_rejects_refuted_entry_even_with_verified_sibling() {
        let hash = blake3_hex(b"{ X = String }");
        let verified_key = blake3_hex(b"verified-entry");
        let refuted_key = blake3_hex(b"refuted-entry");
        let mut entries = BTreeMap::new();
        entries.insert(
            verified_key.clone(),
            sample_entry(
                &verified_key,
                &hash,
                "lean4_proof",
                "verified",
                "✓ Lean 4 proved",
            ),
        );
        entries.insert(
            refuted_key.clone(),
            sample_entry(
                &refuted_key,
                &hash,
                "lean4_proof",
                "refuted",
                "✗ Lean 4 refuted",
            ),
        );
        let cache = ValenceVerificationCache {
            schema: "valence.verification-cache.v1".to_string(),
            entries,
        };
        let err = evaluate_valence_cache_for_contracts(&cache, &[hash], true)
            .expect_err("refuted entry must fail closed");
        assert!(err.contains("refuted"));
    }
}
