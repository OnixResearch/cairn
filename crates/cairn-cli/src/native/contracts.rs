use std::{error::Error, fs, path::PathBuf, process::Command};

use cairn_core::{blake3_hex, KamaciteDomainTypesInventory, ValenceVerificationCache};
use serde_json::json;

use crate::support::{
    detect_layout, has_flag, path_string, print_json, read_option, read_string_option,
    reject_positional_arguments, reject_unknown_options_with_flags, scan_repo,
};

const VERIFY_CONTRACTS_SCHEMA_V1: &str = "cairn.verify-contracts.v1";
const DOMAIN_TYPES_LEAN_FILE: &str = "DomainTypesEquiv.lean";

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
    let allow_valence_cache = has_flag(&args, "--allow-valence-cache");
    let valence_cache = match read_string_option(&args, "--valence-cache") {
        Some(path) => {
            let text = fs::read_to_string(&path)
                .map_err(|err| format!("valence_cache: failed to read {path}: {err}"))?;
            let cache = ValenceVerificationCache::from_json_str(&text)
                .map_err(|err| format!("valence_cache ({path}): {err}"))?;
            Some(cache)
        }
        None => None,
    };

    let selected = detect_layout(&root);
    let status = scan_repo(root, selected.layout)?;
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
        let mut contract_hashes = Vec::with_capacity(contracts.len());
        for contract in contracts {
            let bytes = fs::read(contract)
                .map_err(|err| format!("failed to read executable contract {contract}: {err}"))?;
            contract_hashes.push(blake3_hex(&bytes));
        }
        let cache_match = cache.match_contracts(&contract_hashes);
        let lean_satisfied = lean_bin.is_none() || cache_match.lean_verified || allow_valence_cache;
        if cache_match.cache_hit && lean_satisfied {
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
    }

    let out_dir = match explicit_out_dir {
        Some(dir) => dir,
        None => std::env::temp_dir().join(format!(
            "cairn-verify-contracts-{}-{change}",
            std::process::id()
        )),
    };
    fs::create_dir_all(&out_dir).map_err(|err| {
        format!(
            "failed to create verify-contracts output directory {}: {err}",
            out_dir.display()
        )
    })?;
    let receipt_file = out_dir.join("receipt.json");
    let receipt_path_str = path_string(&receipt_file);

    let mut command = Command::new(&kamacite_bin);
    command.arg("generate-domain-types");
    for contract in contracts {
        command.arg("--file").arg(contract);
    }
    command
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("--receipt-out")
        .arg(&receipt_file);

    let mut diagnostics = Vec::new();
    let mut types_generated = Vec::new();
    let mut contracts_verified = 0usize;
    let mut lean_verified = false;
    let mut passed = false;

    match command.output() {
        Err(err) => {
            diagnostics.push(format!(
                "failed to execute kamacite binary '{kamacite_bin}': {err}"
            ));
        }
        Ok(output) => {
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let code = output
                    .status
                    .code()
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
                if let Ok(receipt_text) = fs::read_to_string(&receipt_file) {
                    if let Err(err) = KamaciteDomainTypesInventory::from_json_str(&receipt_text) {
                        diagnostics.push(err);
                    }
                }
            } else {
                match fs::read_to_string(&receipt_file) {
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
                                        match Command::new(&lean_path).arg(&lean_file).output() {
                                            Err(err) => {
                                                diagnostics.push(format!(
                                                    "failed to execute lean binary '{lean_path}': {err}"
                                                ));
                                                passed = false;
                                            }
                                            Ok(lean_out) if lean_out.status.success() => {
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
                                                let code = lean_out.status.code().map_or_else(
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

    let receipt_path = receipt_file.is_file().then_some(receipt_path_str);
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
