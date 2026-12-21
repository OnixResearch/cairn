use std::{env, error::Error, fs, path::PathBuf, process::Command, time::SystemTime};

use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cairn() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cairn"));
    command.current_dir(repo_root());
    command
}

struct TempDir(PathBuf);

impl TempDir {
    fn create(name: &str) -> Result<Self, Box<dyn Error>> {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "cairn-policy-slices-cli-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn generated_policy_value() -> Result<Value, Box<dyn Error>> {
    let text = fs::read_to_string(repo_root().join("cairn-policy/generated/cairn-policy.json"))?;
    Ok(serde_json::from_str(&text)?)
}

fn write_minimal_valid_spec(root: &std::path::Path) -> Result<(), Box<dyn Error>> {
    let spec_dir = root.join(".cairn/specs/core");
    fs::create_dir_all(&spec_dir)?;
    fs::write(
        spec_dir.join("spec.md"),
        "# Core Spec\n\n## Requirements\n\n### Requirement: Bounded check\n\nSystem SHALL verify inputs deterministically.\n\n#### Scenario: Valid input\n\n- **GIVEN** valid input\n- **WHEN** checked\n- **THEN** validation succeeds\n",
    )?;
    Ok(())
}

fn write_change_dir(
    root: &std::path::Path,
    name: &str,
    proposal: &str,
    tasks: &str,
    metadata: Option<Value>,
) -> Result<(), Box<dyn Error>> {
    let dir = root.join(".cairn/changes").join(name);
    fs::create_dir_all(dir.join("specs/core"))?;
    fs::write(dir.join("proposal.md"), proposal)?;
    fs::write(
        dir.join("design.md"),
        "# Design\n\n- Keep pure core deterministic and avoid shell side effects.\n- Preserve backwards compatibility with existing receipts.\n",
    )?;
    fs::write(dir.join("tasks.md"), tasks)?;
    fs::write(
        dir.join("specs/core/spec.md"),
        "## ADDED Requirements\n\n### Requirement: Demo behavior\n\nSystem SHALL stay bounded.\n\n#### Scenario: Nominal\n\n- **GIVEN** a request\n- **WHEN** evaluated\n- **THEN** it passes\n",
    )?;
    if let Some(meta) = metadata {
        fs::write(
            dir.join("metadata.json"),
            serde_json::to_string_pretty(&meta)?,
        )?;
    }
    Ok(())
}

#[test]
fn policy_slices_command_hashes_domains_independently() -> Result<(), Box<dyn Error>> {
    let output = cairn().args(["policy", "slices"]).output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let baseline: Value = serde_json::from_slice(&output.stdout)?;
    for domain in [
        "core",
        "traceability",
        "evidence",
        "collab",
        "agent",
        "advisory",
    ] {
        let slice = &baseline[domain];
        assert_eq!(slice["domain"].as_str(), Some(domain));
        assert_eq!(
            slice["blake3"].as_str().map(str::len),
            Some(64),
            "domain {domain}"
        );
        assert!(slice["byte_size"].as_u64().unwrap_or(0) > 2);
    }

    let dir = TempDir::create("slices-isolated")?;
    let mut modified = generated_policy_value()?;
    modified["agent_guidance_policy"]["known_operations"]
        .as_array_mut()
        .expect("known_operations")
        .push(Value::String("cli-slice-probe".to_string()));
    let modified_path = dir.path().join("policy.json");
    fs::write(&modified_path, serde_json::to_string_pretty(&modified)?)?;

    let modified_out = cairn()
        .args(["policy", "slices", "--policy"])
        .arg(&modified_path)
        .output()?;
    assert!(modified_out.status.success());
    let after: Value = serde_json::from_slice(&modified_out.stdout)?;
    assert_ne!(after["agent"]["blake3"], baseline["agent"]["blake3"]);
    assert_eq!(after["core"]["blake3"], baseline["core"]["blake3"]);
    assert_eq!(
        after["traceability"]["blake3"],
        baseline["traceability"]["blake3"]
    );
    assert_eq!(after["evidence"]["blake3"], baseline["evidence"]["blake3"]);
    assert_eq!(after["collab"]["blake3"], baseline["collab"]["blake3"]);
    assert_eq!(after["advisory"]["blake3"], baseline["advisory"]["blake3"]);
    Ok(())
}

#[test]
fn policy_compat_command_reports_unknown_fields_skew_and_strict_failures(
) -> Result<(), Box<dyn Error>> {
    let current_out = cairn().args(["policy", "compat"]).output()?;
    assert!(current_out.status.success());
    let current: Value = serde_json::from_slice(&current_out.stdout)?;
    assert_eq!(current["compatible"], true);
    assert_eq!(current["status"], "current");

    let dir = TempDir::create("compat")?;

    // Forward-compatible unknown top-level section.
    let mut with_unknown = generated_policy_value()?;
    with_unknown["future_wave2_gate"] = serde_json::json!({"enabled": false});
    let unknown_path = dir.path().join("unknown.json");
    fs::write(&unknown_path, serde_json::to_string_pretty(&with_unknown)?)?;
    let unknown_out = cairn()
        .args(["policy", "compat", "--policy"])
        .arg(&unknown_path)
        .output()?;
    assert!(unknown_out.status.success());
    let unknown_json: Value = serde_json::from_slice(&unknown_out.stdout)?;
    assert_eq!(unknown_json["compatible"], true);
    assert_eq!(unknown_json["status"], "compatible-with-unknown-fields");
    assert_eq!(
        unknown_json["unknown_top_level_fields"],
        serde_json::json!(["future_wave2_gate"])
    );

    // Newer schema_version -> actionable version-skew report.
    let mut skew = with_unknown.clone();
    skew["policy_schema_compatibility"]["schema_version"] =
        Value::String("cairn.policy-schema.v2".to_string());
    let skew_path = dir.path().join("skew.json");
    fs::write(&skew_path, serde_json::to_string_pretty(&skew)?)?;
    let skew_out = cairn()
        .args(["policy", "compat", "--policy"])
        .arg(&skew_path)
        .output()?;
    assert!(skew_out.status.success());
    let skew_json: Value = serde_json::from_slice(&skew_out.stdout)?;
    assert_eq!(skew_json["compatible"], false);
    assert_eq!(skew_json["version_skew_detected"], true);
    assert_eq!(skew_json["status"], "schema-skew");
    assert_eq!(skew_json["policy_schema_version"], "cairn.policy-schema.v2");
    assert!(!skew_json["diagnostics"].as_array().unwrap().is_empty());

    // Malformed known field -> strict failure preserved.
    let mut malformed = with_unknown;
    malformed["steel_orchestration_policy"]["enabled"] = Value::String("bad".to_string());
    let malformed_path = dir.path().join("malformed.json");
    fs::write(&malformed_path, serde_json::to_string_pretty(&malformed)?)?;
    let malformed_out = cairn()
        .args(["policy", "compat", "--policy"])
        .arg(&malformed_path)
        .output()?;
    assert!(malformed_out.status.success());
    let malformed_json: Value = serde_json::from_slice(&malformed_out.stdout)?;
    assert_eq!(malformed_json["compatible"], false);
    assert_eq!(malformed_json["status"], "malformed");
    assert!(malformed_json["parse_error"].is_string());

    Ok(())
}

#[test]
fn policy_check_budgets_enforces_capability_payload_and_archive_budgets_read_only(
) -> Result<(), Box<dyn Error>> {
    let dir = TempDir::create("budgets")?;
    write_minimal_valid_spec(dir.path())?;

    // Single-repo ordinary change -> zero friction bypass even with strict cross-repo cap.
    write_change_dir(
        dir.path(),
        "single-repo-fix",
        "# Why\n\nFixes deterministic formatting.\n\n# What Changes\n\n- Update single-repo formatter.\n",
        "- [ ] [serial] Update formatter\n",
        None,
    )?;
    let archive_dir = dir.path().join(".cairn/archive/2026-01-01-old");
    fs::create_dir_all(&archive_dir)?;
    fs::write(archive_dir.join("bundle.bin"), vec![b'x'; 256])?;

    let pass_out = cairn()
        .args(["policy", "check-budgets", "--root"])
        .arg(dir.path())
        .args([
            "--max-archive-bytes",
            "1024",
            "--max-cross-repo-targets",
            "1",
        ])
        .output()?;
    assert!(
        pass_out.status.success(),
        "{}",
        String::from_utf8_lossy(&pass_out.stderr)
    );
    let pass_json: Value = serde_json::from_slice(&pass_out.stdout)?;
    assert_eq!(pass_json["passed"], true);
    assert_eq!(
        pass_json["capability_payload_budget"]["bypassed_single_repo_changes"],
        1
    );
    assert_eq!(
        pass_json["evidence_size_budget"]["total_archive_bytes"],
        256
    );
    assert_eq!(
        pass_json["nix_source_filter"]["excluded_prefixes"],
        serde_json::json!([".cairn/archive"])
    );

    // Exceeding --max-archive-bytes fails closed while emitting deterministic Nix sourceFilter.
    let archive_fail = cairn()
        .args(["policy", "check-budgets", "--root"])
        .arg(dir.path())
        .args(["--max-archive-bytes", "100"])
        .output()?;
    assert!(!archive_fail.status.success());
    let archive_fail_json: Value = serde_json::from_slice(&archive_fail.stdout)?;
    assert_eq!(archive_fail_json["passed"], false);
    assert!(archive_fail_json["evidence_size_budget"]["errors"][0]
        .as_str()
        .unwrap()
        .contains("max_archive_bytes_exceeded"));
    assert_eq!(
        archive_fail_json["nix_source_filter"]["allowlist_blake3"],
        pass_json["nix_source_filter"]["allowlist_blake3"]
    );

    // Multi-repo change missing Capability Payload -> fails closed.
    write_change_dir(
        dir.path(),
        "multi-repo-plumbing",
        "# Why\n\nAdds plumbing.\n\n# What Changes\n\n- Wire cross-repo schema.\n",
        "- [ ] [serial] Wire schema\n",
        Some(serde_json::json!({
            "cross_repo_targets": ["repo-a", "repo-b", "repo-c"],
            "adds_cross_repo_plumbing": true
        })),
    )?;
    let multi_fail = cairn()
        .args(["policy", "check-budgets", "--root"])
        .arg(dir.path())
        .args(["--max-cross-repo-targets", "2"])
        .output()?;
    assert!(!multi_fail.status.success());
    let multi_fail_json: Value = serde_json::from_slice(&multi_fail.stdout)?;
    assert_eq!(multi_fail_json["passed"], false);
    let errors = multi_fail_json["capability_payload_budget"]["errors"]
        .as_array()
        .unwrap();
    assert!(errors
        .iter()
        .any(|e| e.as_str().unwrap().contains("missing_capability_payload")));
    assert!(errors.iter().any(|e| e
        .as_str()
        .unwrap()
        .contains("max_cross_repo_targets_exceeded")));

    // Adding concrete Capability Payload + Scope Justification makes it pass.
    write_change_dir(
        dir.path(),
        "multi-repo-plumbing",
        "# Why\n\nAdds typed trace lookup.\n\n## Capability Payload\n\nUnblocks end-to-end trace index verification across downstream repositories.\n\n## Scope Justification\n\nSchema migration requires coordinated rollout in repo-a, repo-b, and repo-c.\n\n# What Changes\n\n- Wire cross-repo schema.\n",
        "- [ ] [serial] Wire schema\n",
        Some(serde_json::json!({
            "cross_repo_targets": ["repo-a", "repo-b", "repo-c"],
            "adds_cross_repo_plumbing": true
        })),
    )?;
    let multi_pass = cairn()
        .args(["policy", "check-budgets", "--root"])
        .arg(dir.path())
        .args([
            "--max-cross-repo-targets",
            "2",
            "--max-archive-bytes",
            "1024",
        ])
        .output()?;
    assert!(
        multi_pass.status.success(),
        "{}",
        String::from_utf8_lossy(&multi_pass.stderr)
    );
    let multi_pass_json: Value = serde_json::from_slice(&multi_pass.stdout)?;
    assert_eq!(multi_pass_json["passed"], true);

    Ok(())
}

#[test]
fn validate_honors_opt_in_capability_payload_budget_policy() -> Result<(), Box<dyn Error>> {
    let dir = TempDir::create("validate-budget")?;
    write_minimal_valid_spec(dir.path())?;
    write_change_dir(
        dir.path(),
        "cross-repo-ceremony",
        "# Why\n\nAdds plumbing.\n\n# What Changes\n\n- Add receipt.\n",
        "- [ ] [serial] Add receipt\n",
        Some(serde_json::json!({
            "cross_repo_targets": ["repo-a", "repo-b"],
            "adds_cross_repo_plumbing": true
        })),
    )?;

    let mut policy = generated_policy_value()?;
    policy["capability_payload_budget"] = serde_json::json!({
        "enabled": true,
        "max_cross_repo_targets": 2,
        "enforcement": "error"
    });
    let policy_path = dir.path().join("budget-policy.json");
    fs::write(&policy_path, serde_json::to_string_pretty(&policy)?)?;

    let validate_out = cairn()
        .args(["validate", "--strict", "--root"])
        .arg(dir.path())
        .arg("--policy")
        .arg(&policy_path)
        .output()?;
    assert!(!validate_out.status.success());
    let receipt: Value = serde_json::from_slice(&validate_out.stdout)?;
    assert_eq!(receipt["valid"], false);
    assert!(receipt["change_issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|issue| issue
            .as_str()
            .unwrap()
            .contains("missing_capability_payload")));
    Ok(())
}

#[test]
fn cli_and_mcp_agree_on_capability_payload_budget_rejection_and_pass() -> Result<(), Box<dyn Error>>
{
    let dir = TempDir::create("cli-mcp-budget-parity")?;
    fs::create_dir_all(dir.path().join(".cairn/specs/core"))?;
    fs::write(
        dir.path().join(".cairn/specs/core/spec.md"),
        "# Core Spec\n\n## Requirements\n\n### Requirement: Bounded check\nr[core.bounded] System SHALL verify inputs deterministically.\n\n#### Scenario: Valid input\nr[core.bounded.ok]\n- **GIVEN** valid input\n- **WHEN** checked\n- **THEN** validation succeeds\n",
    )?;
    let valid_tasks = "- [ ] [serial] r[core.demo] Add receipt\n";
    write_change_dir(
        dir.path(),
        "cross-repo-ceremony",
        "# Why\n\nAdds plumbing.\n\n# What Changes\n\n- Add receipt.\n",
        valid_tasks,
        Some(serde_json::json!({
            "cross_repo_targets": ["repo-a", "repo-b"],
            "adds_cross_repo_plumbing": true
        })),
    )?;
    fs::write(
        dir.path()
            .join(".cairn/changes/cross-repo-ceremony/specs/core/spec.md"),
        "## ADDED Requirements\n\n### Requirement: Demo behavior\nr[core.demo] System SHALL stay bounded.\n\n#### Scenario: Nominal\nr[core.demo.ok]\n- **GIVEN** a request\n- **WHEN** evaluated\n- **THEN** it passes\n",
    )?;

    let mut policy = generated_policy_value()?;
    policy["capability_payload_budget"] = serde_json::json!({
        "enabled": true,
        "max_cross_repo_targets": 2,
        "enforcement": "error"
    });
    let policy_path = dir.path().join("budget-policy.json");
    fs::write(&policy_path, serde_json::to_string_pretty(&policy)?)?;

    // Rejection parity: CLI validate + gate proposal vs MCP cairn_validate + cairn_gate
    let cli_val_fail = cairn()
        .args(["validate", "--root"])
        .arg(dir.path())
        .arg("--policy")
        .arg(&policy_path)
        .output()?;
    assert!(
        !cli_val_fail.status.success(),
        "cairn validate must fail closed on policy budget failure"
    );
    let cli_val_fail_json: Value = serde_json::from_slice(&cli_val_fail.stdout)?;

    // Client-supplied MCP `policy` overrides must be rejected; server policy comes from CAIRN_POLICY / project policy.
    let mcp_override_attempt = serde_json::json!({
        "root": dir.path(),
        "policy": policy_path,
    })
    .to_string();
    let mcp_override_out = cairn()
        .args(["mcp", "--root"])
        .arg(dir.path())
        .args(["--call", "cairn_validate", &mcp_override_attempt])
        .output()?;
    assert!(!mcp_override_out.status.success());

    let mcp_val_input = serde_json::json!({
        "root": dir.path(),
    })
    .to_string();
    let mcp_val_fail = cairn()
        .env("CAIRN_POLICY", &policy_path)
        .args(["mcp", "--root"])
        .arg(dir.path())
        .args(["--call", "cairn_validate", &mcp_val_input])
        .output()?;
    assert!(mcp_val_fail.status.success());
    let mcp_val_fail_json: Value = serde_json::from_slice(&mcp_val_fail.stdout)?;
    let mcp_val_fail_receipt = &mcp_val_fail_json["structuredContent"];

    assert_eq!(cli_val_fail_json["valid"], false);
    assert_eq!(mcp_val_fail_receipt["valid"], false);
    assert_eq!(
        cli_val_fail_json["change_issues"],
        mcp_val_fail_receipt["change_issues"]
    );
    assert_eq!(cli_val_fail_json["issues"], mcp_val_fail_receipt["issues"]);

    let cli_gate_fail = cairn()
        .args(["gate", "proposal", "cross-repo-ceremony", "--root"])
        .arg(dir.path())
        .arg("--policy")
        .arg(&policy_path)
        .output()?;
    assert!(cli_gate_fail.status.success());
    let cli_gate_fail_json: Value = serde_json::from_slice(&cli_gate_fail.stdout)?;

    let mcp_gate_input = serde_json::json!({
        "root": dir.path(),
        "change": "cross-repo-ceremony",
        "stage": "proposal",
    })
    .to_string();
    let mcp_gate_fail = cairn()
        .env("CAIRN_POLICY", &policy_path)
        .args(["mcp", "--root"])
        .arg(dir.path())
        .args(["--call", "cairn_gate", &mcp_gate_input])
        .output()?;
    assert!(mcp_gate_fail.status.success());
    let mcp_gate_fail_json: Value = serde_json::from_slice(&mcp_gate_fail.stdout)?;
    let mcp_gate_fail_receipt = &mcp_gate_fail_json["structuredContent"];

    assert_eq!(cli_gate_fail_json["verdict"], "FAIL");
    assert_eq!(mcp_gate_fail_receipt["verdict"], "FAIL");
    assert_eq!(
        cli_gate_fail_json["issues"],
        mcp_gate_fail_receipt["issues"]
    );
    assert!(mcp_gate_fail_receipt["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|issue| issue["code"] == "cairn.gate.capability_payload_budget"));

    // Pass parity once Capability Payload + Scope Justification are added
    fs::write(
        dir.path()
            .join(".cairn/changes/cross-repo-ceremony/proposal.md"),
        "# Why\n\nAdds typed receipt.\n\n## Capability Payload\n\nUnblocks end-to-end verification across repo-a and repo-b.\n\n## Scope Justification\n\nRequires coordinated schema rollout across repo-a and repo-b.\n\n# What Changes\n\n- Add receipt.\n",
    )?;

    let cli_val_pass = cairn()
        .args(["validate", "--root"])
        .arg(dir.path())
        .arg("--policy")
        .arg(&policy_path)
        .output()?;
    assert!(cli_val_pass.status.success());
    let cli_val_pass_json: Value = serde_json::from_slice(&cli_val_pass.stdout)?;

    let mcp_val_pass = cairn()
        .env("CAIRN_POLICY", &policy_path)
        .args(["mcp", "--root"])
        .arg(dir.path())
        .args(["--call", "cairn_validate", &mcp_val_input])
        .output()?;
    assert!(mcp_val_pass.status.success());
    let mcp_val_pass_json: Value = serde_json::from_slice(&mcp_val_pass.stdout)?;
    let mcp_val_pass_receipt = &mcp_val_pass_json["structuredContent"];

    assert_eq!(cli_val_pass_json["valid"], true, "{cli_val_pass_json:#}");
    assert_eq!(
        mcp_val_pass_receipt["valid"], true,
        "{mcp_val_pass_receipt:#}"
    );
    assert_eq!(
        cli_val_pass_json["change_issues"],
        mcp_val_pass_receipt["change_issues"]
    );

    let cli_gate_pass = cairn()
        .args(["gate", "proposal", "cross-repo-ceremony", "--root"])
        .arg(dir.path())
        .arg("--policy")
        .arg(&policy_path)
        .output()?;
    assert!(cli_gate_pass.status.success());
    let cli_gate_pass_json: Value = serde_json::from_slice(&cli_gate_pass.stdout)?;

    let mcp_gate_pass = cairn()
        .env("CAIRN_POLICY", &policy_path)
        .args(["mcp", "--root"])
        .arg(dir.path())
        .args(["--call", "cairn_gate", &mcp_gate_input])
        .output()?;
    assert!(mcp_gate_pass.status.success());
    let mcp_gate_pass_json: Value = serde_json::from_slice(&mcp_gate_pass.stdout)?;
    let mcp_gate_pass_receipt = &mcp_gate_pass_json["structuredContent"];

    assert_eq!(cli_gate_pass_json["verdict"], "PASS");
    assert_eq!(mcp_gate_pass_receipt["verdict"], "PASS");
    assert_eq!(
        cli_gate_pass_json["issues"],
        mcp_gate_pass_receipt["issues"]
    );

    Ok(())
}

#[test]
fn cli_and_mcp_agree_on_installed_project_policy_without_policy_arg() -> Result<(), Box<dyn Error>>
{
    use cairn_core::verified::consumer_bootstrap::{
        BootstrapCompleteSelection, BootstrapIdentity, BootstrapProjectDeclaration,
    };

    let dir = TempDir::create("cli-mcp-installed-project-policy")?;
    fs::create_dir_all(dir.path().join(".cairn/specs/core"))?;
    fs::create_dir_all(dir.path().join(".cairn/bootstrap"))?;
    fs::write(
        dir.path().join(".cairn/specs/core/spec.md"),
        "# Core Spec\n\n## Requirements\n\n### Requirement: Bounded check\nr[core.bounded] System SHALL verify inputs deterministically.\n\n#### Scenario: Valid input\nr[core.bounded.ok]\n- **GIVEN** valid input\n- **WHEN** checked\n- **THEN** validation succeeds\n",
    )?;
    write_change_dir(
        dir.path(),
        "cross-repo-ceremony",
        "# Why\n\nAdds plumbing.\n\n# What Changes\n\n- Add receipt.\n",
        "- [ ] [serial] r[core.demo] Add receipt\n",
        Some(serde_json::json!({
            "cross_repo_targets": ["repo-a", "repo-b"],
            "adds_cross_repo_plumbing": true
        })),
    )?;
    fs::write(
        dir.path()
            .join(".cairn/changes/cross-repo-ceremony/specs/core/spec.md"),
        "## ADDED Requirements\n\n### Requirement: Demo behavior\nr[core.demo] System SHALL stay bounded.\n\n#### Scenario: Nominal\nr[core.demo.ok]\n- **GIVEN** a request\n- **WHEN** evaluated\n- **THEN** it passes\n",
    )?;

    let mut policy = generated_policy_value()?;
    policy["capability_payload_budget"] = serde_json::json!({
        "enabled": true,
        "max_cross_repo_targets": 2,
        "enforcement": "error"
    });
    let policy_bytes = serde_json::to_vec_pretty(&policy)?;
    let manifest = BootstrapCompleteSelection {
        artifacts: vec![],
        schema: "cairn.bootstrap-complete-selection.v1".into(),
        cohort: BootstrapIdentity::from_bytes(b"cohort"),
        policy: BootstrapIdentity::from_bytes(&policy_bytes),
        policy_locator: ".cairn/bootstrap/policy.json".into(),
    };
    let manifest_bytes = serde_json::to_vec(&manifest)?;
    let declaration = BootstrapProjectDeclaration {
        schema: "cairn.bootstrap-project.v1".into(),
        policy_locator: manifest.policy_locator.clone(),
        policy: manifest.policy.clone(),
        cohort: manifest.cohort.clone(),
        complete_manifest: BootstrapIdentity::from_bytes(&manifest_bytes),
    };
    manifest.validate_for(&declaration)?;
    fs::write(
        dir.path().join(".cairn/bootstrap/complete.json"),
        &manifest_bytes,
    )?;
    fs::write(
        dir.path().join(".cairn/bootstrap/selection.json"),
        serde_json::to_vec(&declaration)?,
    )?;
    fs::write(dir.path().join(&declaration.policy_locator), &policy_bytes)?;

    // Neither CLI nor MCP receives `--policy` / `policy`; both must resolve the installed project policy.
    let cli_val = cairn()
        .args(["validate", "--root"])
        .arg(dir.path())
        .output()?;
    assert!(
        !cli_val.status.success(),
        "cairn validate must fail closed when project policy rejects a change"
    );
    let cli_val_json: Value = serde_json::from_slice(&cli_val.stdout)?;

    let mcp_val_input = serde_json::json!({ "root": dir.path() }).to_string();
    let mcp_val = cairn()
        .args(["mcp", "--root"])
        .arg(dir.path())
        .args(["--call", "cairn_validate", &mcp_val_input])
        .output()?;
    assert!(mcp_val.status.success());
    let mcp_val_json: Value = serde_json::from_slice(&mcp_val.stdout)?;
    let mcp_val_receipt = &mcp_val_json["structuredContent"];

    assert_eq!(cli_val_json["policy_selection"]["source"], "project");
    assert_eq!(mcp_val_receipt["policy_selection"]["source"], "project");
    assert_eq!(cli_val_json["valid"], false);
    assert_eq!(mcp_val_receipt["valid"], false);
    assert_eq!(
        cli_val_json["change_issues"],
        mcp_val_receipt["change_issues"]
    );
    assert_eq!(cli_val_json["issues"], mcp_val_receipt["issues"]);
    assert!(mcp_val_receipt["change_issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|issue| issue
            .as_str()
            .unwrap()
            .contains("missing_capability_payload")));

    let cli_gate = cairn()
        .args(["gate", "proposal", "cross-repo-ceremony", "--root"])
        .arg(dir.path())
        .output()?;
    assert!(cli_gate.status.success());
    let cli_gate_json: Value = serde_json::from_slice(&cli_gate.stdout)?;

    let mcp_gate_input = serde_json::json!({
        "root": dir.path(),
        "change": "cross-repo-ceremony",
        "stage": "proposal",
    })
    .to_string();
    let mcp_gate = cairn()
        .args(["mcp", "--root"])
        .arg(dir.path())
        .args(["--call", "cairn_gate", &mcp_gate_input])
        .output()?;
    assert!(mcp_gate.status.success());
    let mcp_gate_json: Value = serde_json::from_slice(&mcp_gate.stdout)?;
    let mcp_gate_receipt = &mcp_gate_json["structuredContent"];

    assert_eq!(cli_gate_json["policy_selection"]["source"], "project");
    assert_eq!(mcp_gate_receipt["policy_selection"]["source"], "project");
    assert_eq!(cli_gate_json["verdict"], "FAIL");
    assert_eq!(mcp_gate_receipt["verdict"], "FAIL");
    assert_eq!(cli_gate_json["issues"], mcp_gate_receipt["issues"]);
    assert!(mcp_gate_receipt["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|issue| issue["code"] == "cairn.gate.capability_payload_budget"));

    Ok(())
}
