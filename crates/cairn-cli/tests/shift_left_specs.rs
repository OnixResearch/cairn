use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cairn-w42-shift-left-{}-{}-{n}",
        std::process::id(),
        label
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn cairn_in(cwd: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cairn"));
    command.current_dir(cwd).env_remove("CAIRN_POLICY");
    command
}

fn run_json_in(cwd: &Path, args: &[&str]) -> Result<Value, Box<dyn Error>> {
    let output = cairn_in(cwd).args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "command failed: {:?}\nstdout: {}\nstderr: {}",
            args,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn sample_fleet_index_json() -> String {
    json!({
        "schema_version": 1,
        "shingle_width": 5,
        "crates": [],
        "entries": [
            {
                "crate_name": "content_identity_core",
                "package_name": "content-identity-core",
                "repo": "content-identity-core",
                "qualified_path": "content_identity_core::hex::is_blake3_hex",
                "fn_name": "is_blake3_hex",
                "signature": "pub fn is_blake3_hex(value: &str) -> bool",
                "param_count": 1,
                "source_path": "src/hex.rs",
                "start_line": 10,
                "end_line": 18,
                "token_count": 16,
                "ast_hash": "1111111111111111111111111111111111111111111111111111111111111111",
                "literal_blind_hash": "aaaa",
                "shingles": [1, 2, 3],
                "unit_kind": "Function"
            },
            {
                "crate_name": "secret_screen_core",
                "package_name": "secret-screen-core",
                "repo": "secret-screen-core",
                "qualified_path": "secret_screen_core::redact::redact_bearer_tokens",
                "fn_name": "redact_bearer_tokens",
                "signature": "pub fn redact_bearer_tokens(input: &str) -> String",
                "param_count": 1,
                "source_path": "src/redact.rs",
                "start_line": 20,
                "end_line": 35,
                "token_count": 28,
                "ast_hash": "2222222222222222222222222222222222222222222222222222222222222222",
                "literal_blind_hash": "bbbb",
                "shingles": [4, 5, 6],
                "unit_kind": "Function"
            }
        ],
        "type_entries": []
    })
    .to_string()
}

#[test]
fn zero_config_init_change_create_and_workflow_status_use_builtin_policy(
) -> Result<(), Box<dyn Error>> {
    let workdir = temp_dir("zero-config")?;
    let root = workdir.join("repo");
    fs::create_dir_all(&root)?;
    let root_text = root.to_str().ok_or("utf8 root")?;

    let init = run_json_in(&workdir, &["init", "--root", root_text])?;
    assert_eq!(init["command"], "init");

    let created = run_json_in(
        &workdir,
        &["change", "create", "zero-config-demo", "--root", root_text],
    )?;
    assert_eq!(created["command"], "change_create");
    assert_eq!(created["workflow_profile"], "spec-driven");
    assert!(root
        .join(".cairn/changes/zero-config-demo/design.md")
        .exists());

    let status = run_json_in(
        &workdir,
        &[
            "workflow",
            "status",
            "zero-config-demo",
            "--root",
            root_text,
        ],
    )?;
    assert_eq!(status["command"], "workflow status");
    assert_eq!(status["workflow_profile"], "spec-driven");

    // Explicit missing --policy MUST fail closed with a clear path-addressed error.
    let missing_policy = workdir.join("does-not-exist/custom-policy.json");
    let missing_text = missing_policy.to_str().ok_or("utf8 missing policy")?;
    let create_err = cairn_in(&workdir)
        .args([
            "change",
            "create",
            "fail-closed-demo",
            "--root",
            root_text,
            "--policy",
            missing_text,
        ])
        .output()?;
    assert!(!create_err.status.success());
    let stderr = String::from_utf8_lossy(&create_err.stderr);
    assert!(
        stderr.contains(missing_text),
        "expected missing policy path in error, got: {stderr}"
    );

    let wf_err = cairn_in(&workdir)
        .args([
            "workflow",
            "status",
            "zero-config-demo",
            "--root",
            root_text,
            "--policy",
            missing_text,
        ])
        .output()?;
    assert!(!wf_err.status.success());
    let wf_stderr = String::from_utf8_lossy(&wf_err.stderr);
    assert!(
        wf_stderr.contains(missing_text),
        "expected missing policy path in workflow error, got: {wf_stderr}"
    );

    fs::remove_dir_all(workdir)?;
    Ok(())
}

#[test]
fn fleet_index_injects_proven_primitives_into_change_create_and_scaffold(
) -> Result<(), Box<dyn Error>> {
    let workdir = temp_dir("fleet-index")?;
    let root = workdir.join("repo");
    fs::create_dir_all(&root)?;
    let root_text = root.to_str().ok_or("utf8 root")?;

    let index_path = workdir.join("fleet-leaf-index.json");
    fs::write(&index_path, sample_fleet_index_json())?;
    let index_text = index_path.to_str().ok_or("utf8 index")?;

    run_json_in(&workdir, &["init", "--root", root_text])?;

    // 1. cairn change create --fleet-index --request
    run_json_in(
        &workdir,
        &[
            "change",
            "create",
            "blake3-receipt-check",
            "--root",
            root_text,
            "--fleet-index",
            index_text,
            "--request",
            "Validate blake3 hex receipt digests",
        ],
    )?;
    let design = fs::read_to_string(root.join(".cairn/changes/blake3-receipt-check/design.md"))?;
    assert!(design.contains("## Existing Proven Primitives & Contracts"));
    assert!(design.contains("`content_identity_core::is_blake3_hex`"));
    assert!(design.contains("`pub fn is_blake3_hex(value: &str) -> bool`"));
    assert!(design.contains("1111111111111111111111111111111111111111111111111111111111111111"));
    assert!(!design.contains("redact_bearer_tokens"));

    // 2. cairn scaffold change --fleet-index --execute
    let scaffold = run_json_in(
        &workdir,
        &[
            "scaffold",
            "change",
            "bearer-redaction",
            "--request",
            "Redact bearer tokens before logging",
            "--domain",
            "security",
            "--fleet-index",
            index_text,
            "--root",
            root_text,
            "--execute",
        ],
    )?;
    assert_eq!(scaffold["command"], "scaffold_change");
    assert_eq!(scaffold["valid"], true);
    let scaffold_design =
        fs::read_to_string(root.join(".cairn/changes/bearer-redaction/design.md"))?;
    assert!(scaffold_design.contains("## Existing Proven Primitives & Contracts"));
    assert!(scaffold_design.contains("`secret_screen_core::redact_bearer_tokens`"));
    assert!(scaffold_design
        .contains("2222222222222222222222222222222222222222222222222222222222222222"));

    // 3. Invalid --fleet-index fails closed.
    let bad_index = workdir.join("bad-index.json");
    fs::write(&bad_index, "{invalid json")?;
    let bad = cairn_in(&workdir)
        .args([
            "change",
            "create",
            "bad-index-demo",
            "--root",
            root_text,
            "--fleet-index",
            bad_index.to_str().ok_or("utf8 bad index")?,
        ])
        .output()?;
    assert!(!bad.status.success());

    fs::remove_dir_all(workdir)?;
    Ok(())
}

#[test]
fn executable_ncl_contracts_and_external_depends_on_are_reported_and_graphed(
) -> Result<(), Box<dyn Error>> {
    let workdir = temp_dir("contracts-and-ext-deps")?;
    let root = workdir.join("repo");
    fs::create_dir_all(&root)?;
    let root_text = root.to_str().ok_or("utf8 root")?;

    run_json_in(&workdir, &["init", "--root", root_text])?;
    run_json_in(
        &workdir,
        &["change", "create", "contract-consumer", "--root", root_text],
    )?;

    // Add specs/<domain>/contracts.ncl and external_depends_on in metadata.json
    let domain_dir = root.join(".cairn/changes/contract-consumer/specs/shift-left");
    fs::create_dir_all(&domain_dir)?;
    fs::write(domain_dir.join("contracts.ncl"), "{ version = 1 }\n")?;
    fs::write(
        root.join(".cairn/changes/contract-consumer/metadata.json"),
        serde_json::to_string_pretty(&json!({
            "workflow_profile": {"id": "spec-driven", "version": 1, "source": "change_create"},
            "external_depends_on": [
                "OnixResearch/vein:fleet-leaf-index",
                "OnixResearch/lattice:dag-retry-gate"
            ]
        }))?,
    )?;

    // 1. change list reports executable_contracts and external_depends_on
    let list = run_json_in(&workdir, &["change", "list", "--root", root_text])?;
    let change_entry = &list["changes"][0];
    let contracts = change_entry["executable_contracts"]
        .as_array()
        .ok_or("executable_contracts array")?;
    assert_eq!(contracts.len(), 1);
    assert!(contracts[0].as_str().is_some_and(
        |p| p.ends_with(".cairn/changes/contract-consumer/specs/shift-left/contracts.ncl")
    ));
    assert_eq!(
        change_entry["metadata"]["external_depends_on"],
        json!([
            "OnixResearch/lattice:dag-retry-gate",
            "OnixResearch/vein:fleet-leaf-index"
        ])
    );

    // 2. change show reports executable_contracts and external_depends_on
    let show = run_json_in(
        &workdir,
        &["change", "show", "contract-consumer", "--root", root_text],
    )?;
    assert_eq!(show["change"]["executable_contracts"], json!(contracts));
    assert_eq!(
        show["change"]["metadata"]["external_depends_on"],
        json!([
            "OnixResearch/lattice:dag-retry-gate",
            "OnixResearch/vein:fleet-leaf-index"
        ])
    );

    // 3. change graph --format json|mermaid|dot renders external nodes & edges
    let graph_json = run_json_in(
        &workdir,
        &["change", "graph", "--root", root_text, "--format", "json"],
    )?;
    assert_eq!(graph_json["valid"], true);
    assert_eq!(
        graph_json["external_nodes"].as_array().map(Vec::len),
        Some(2)
    );
    assert_eq!(
        graph_json["external_edges"].as_array().map(Vec::len),
        Some(2)
    );
    assert_eq!(
        graph_json["external_nodes"][1]["id"],
        "OnixResearch/vein:fleet-leaf-index"
    );

    let mermaid = cairn_in(&workdir)
        .args([
            "change", "graph", "--root", root_text, "--format", "mermaid",
        ])
        .output()?;
    assert!(mermaid.status.success());
    let mermaid_text = String::from_utf8_lossy(&mermaid.stdout);
    assert!(
        mermaid_text.contains("external: OnixResearch/vein:fleet-leaf-index"),
        "{mermaid_text}"
    );
    assert!(
        mermaid_text.contains("external dependency"),
        "{mermaid_text}"
    );

    let dot = cairn_in(&workdir)
        .args(["change", "graph", "--root", root_text, "--format", "dot"])
        .output()?;
    assert!(dot.status.success());
    let dot_text = String::from_utf8_lossy(&dot.stdout);
    assert!(
        dot_text.contains("external: OnixResearch/vein:fleet-leaf-index"),
        "{dot_text}"
    );
    assert!(
        dot_text.contains("[style=dashed, label=\"external dependency\"]"),
        "{dot_text}"
    );

    // 4. Malformed external_depends_on fails closed in change metadata / validation
    run_json_in(
        &workdir,
        &["change", "create", "bad-ext-dep", "--root", root_text],
    )?;
    fs::write(
        root.join(".cairn/changes/bad-ext-dep/metadata.json"),
        serde_json::to_string_pretty(&json!({
            "external_depends_on": ["not-a-valid-ref"]
        }))?,
    )?;
    let bad_show = run_json_in(
        &workdir,
        &["change", "show", "bad-ext-dep", "--root", root_text],
    )?;
    assert!(bad_show["change"]["metadata"]
        .get("external_depends_on")
        .is_none());

    fs::remove_dir_all(workdir)?;
    Ok(())
}

fn sample_mneme_playbook_json() -> String {
    json!({
        "schema": "kiln.mneme-playbook-entry.v1",
        "gate_digest": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "diff_base": "origin/main",
        "entry_count": 1,
        "entries": [
            {
                "schema": "kiln.mneme-playbook-entry.v1",
                "entry_digest": "1111",
                "rule": "vein.weaker_semantic_drift",
                "category": "semantic_drift",
                "severity": "critical",
                "title": "Do not widen blake3 hex parser to uppercase",
                "summary": "Parser accepted uppercase hex beyond canonical lowercase spec.",
                "remediation": "Reuse Blake3Hex::parse or restrict bytes to 0-9 and a-f.",
                "affected_files": ["crates/core/src/hex.rs"],
                "failing_input_witness": "DEADBEEF",
                "tags": ["drift", "hex"]
            }
        ]
    })
    .to_string()
}

fn sample_kamacite_receipt_json() -> String {
    json!({
        "passed": true,
        "receipt": {
            "schema_version": "kamacite.domain-types-codegen.v1",
            "canonical_codec": "preserves-packed-v1",
            "evaluator_id": "nickel-1.11.0",
            "contracts": [
                {
                    "type_name": "Blake3Hex",
                    "binding_name": "Blake3Hex",
                    "source_path": "specs/identity/contracts.ncl",
                    "pattern": "^[0-9a-f]{64}$"
                }
            ]
        },
        "diagnostics": []
    })
    .to_string()
}

#[cfg(unix)]
fn write_executable_script(path: &Path, contents: &str) -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::PermissionsExt;
    fs::write(path, contents)?;
    let mut perms = fs::metadata(path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms)?;
    Ok(())
}

#[test]
fn t0_feedback_loop_injects_fleet_playbook_and_kamacite_sections_into_design(
) -> Result<(), Box<dyn Error>> {
    let workdir = temp_dir("t0-all-three")?;
    let root = workdir.join("repo");
    fs::create_dir_all(&root)?;
    let root_text = root.to_str().ok_or("utf8 root")?;

    let index_path = workdir.join("fleet-leaf-index.json");
    let playbook_path = workdir.join("mneme-playbook.json");
    let receipt_path = workdir.join("kamacite-receipt.json");
    fs::write(&index_path, sample_fleet_index_json())?;
    fs::write(&playbook_path, sample_mneme_playbook_json())?;
    fs::write(&receipt_path, sample_kamacite_receipt_json())?;

    let index_text = index_path.to_str().ok_or("utf8 index")?;
    let playbook_text = playbook_path.to_str().ok_or("utf8 playbook")?;
    let receipt_text = receipt_path.to_str().ok_or("utf8 receipt")?;

    run_json_in(&workdir, &["init", "--root", root_text])?;

    // 1. cairn change create with all three T-0 inputs
    run_json_in(
        &workdir,
        &[
            "change",
            "create",
            "t0-blake3-loop",
            "--root",
            root_text,
            "--fleet-index",
            index_text,
            "--mneme-playbook",
            playbook_text,
            "--kamacite-receipt",
            receipt_text,
            "--request",
            "Validate blake3 hex digests at ingress",
        ],
    )?;
    let design = fs::read_to_string(root.join(".cairn/changes/t0-blake3-loop/design.md"))?;
    let pos_reuse = design
        .find("## Existing Proven Primitives & Contracts")
        .ok_or("missing fleet reuse section")?;
    let pos_playbook = design
        .find("## Known Pre-Commit Pitfalls (Do Not Repeat)")
        .ok_or("missing playbook section")?;
    let pos_kamacite = design
        .find("## Available Kamacite Domain Newtypes")
        .ok_or("missing kamacite section")?;
    assert!(pos_reuse < pos_playbook && pos_playbook < pos_kamacite);
    assert!(design.contains("`content_identity_core::is_blake3_hex`"));
    assert!(design.contains("Do not widen blake3 hex parser to uppercase"));
    assert!(design.contains("Witness: `DEADBEEF`"));
    assert!(design.contains("- **`Blake3Hex`**"));
    assert!(design.contains("Contract regex: `^[0-9a-f]{64}$`"));
    assert!(design.contains("Blake3Hex::parse(raw)"));

    // 2. cairn scaffold change with all three T-0 inputs
    let scaffold = run_json_in(
        &workdir,
        &[
            "scaffold",
            "change",
            "t0-scaffold-loop",
            "--request",
            "Validate blake3 hex digests",
            "--domain",
            "identity",
            "--fleet-index",
            index_text,
            "--mneme-playbook",
            playbook_text,
            "--kamacite-receipt",
            receipt_text,
            "--root",
            root_text,
            "--execute",
        ],
    )?;
    assert_eq!(scaffold["command"], "scaffold_change");
    assert_eq!(scaffold["valid"], true);
    let scaffold_design =
        fs::read_to_string(root.join(".cairn/changes/t0-scaffold-loop/design.md"))?;
    assert!(scaffold_design.contains("## Existing Proven Primitives & Contracts"));
    assert!(scaffold_design.contains("## Known Pre-Commit Pitfalls (Do Not Repeat)"));
    assert!(scaffold_design.contains("## Available Kamacite Domain Newtypes"));

    // 3. Fail closed on malformed playbook and failed kamacite receipt (passed=false)
    let bad_playbook = workdir.join("bad-playbook.json");
    fs::write(&bad_playbook, "{not valid json")?;
    let bad_pb_out = cairn_in(&workdir)
        .args([
            "change",
            "create",
            "bad-pb-demo",
            "--root",
            root_text,
            "--mneme-playbook",
            bad_playbook.to_str().ok_or("utf8 bad playbook")?,
        ])
        .output()?;
    assert!(!bad_pb_out.status.success());

    let failed_receipt = workdir.join("failed-receipt.json");
    fs::write(
        &failed_receipt,
        json!({"passed": false, "receipt": null, "diagnostics": []}).to_string(),
    )?;
    let failed_rcpt_out = cairn_in(&workdir)
        .args([
            "change",
            "create",
            "bad-rcpt-demo",
            "--root",
            root_text,
            "--kamacite-receipt",
            failed_receipt.to_str().ok_or("utf8 failed receipt")?,
        ])
        .output()?;
    assert!(!failed_rcpt_out.status.success());

    fs::remove_dir_all(workdir)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn change_verify_contracts_passes_with_mock_and_fails_closed() -> Result<(), Box<dyn Error>> {
    let workdir = temp_dir("verify-contracts")?;
    let root = workdir.join("repo");
    fs::create_dir_all(&root)?;
    let root_text = root.to_str().ok_or("utf8 root")?;

    run_json_in(&workdir, &["init", "--root", root_text])?;
    run_json_in(
        &workdir,
        &["change", "create", "empty-contracts", "--root", root_text],
    )?;

    // 1. Empty contracts: passes with contracts_verified == 0 by default
    let empty_ok = run_json_in(
        &workdir,
        &[
            "change",
            "verify-contracts",
            "empty-contracts",
            "--root",
            root_text,
            "--json",
        ],
    )?;
    assert_eq!(empty_ok["schema"], "cairn.verify-contracts.v1");
    assert_eq!(empty_ok["change"], "empty-contracts");
    assert_eq!(empty_ok["passed"], true);
    assert_eq!(empty_ok["contracts_verified"], 0);
    assert_eq!(empty_ok["types_generated"], json!([]));
    assert_eq!(empty_ok["lean_verified"], false);

    // 2. Empty contracts with --require-contracts fails closed
    let empty_required = cairn_in(&workdir)
        .args([
            "change",
            "verify-contracts",
            "empty-contracts",
            "--root",
            root_text,
            "--require-contracts",
            "--json",
        ])
        .output()?;
    assert!(!empty_required.status.success());
    let empty_required_json: Value = serde_json::from_slice(&empty_required.stdout)?;
    assert_eq!(empty_required_json["schema"], "cairn.verify-contracts.v1");
    assert_eq!(empty_required_json["passed"], false);
    assert_eq!(empty_required_json["contracts_verified"], 0);
    assert!(!empty_required_json["diagnostics"]
        .as_array()
        .is_none_or(Vec::is_empty));

    // 3. Create a change with an executable .ncl contract
    run_json_in(
        &workdir,
        &["change", "create", "with-contracts", "--root", root_text],
    )?;
    let contract_dir = root.join(".cairn/changes/with-contracts/specs/identity");
    fs::create_dir_all(&contract_dir)?;
    fs::write(
        contract_dir.join("contracts.ncl"),
        "{\n  Blake3Hex = std.contract.from_predicate (fun s => std.string.is_match \"^[0-9a-f]{64}$\" s),\n}\n",
    )?;

    // Portable mock kamacite-validate & lean binaries
    let mock_kamacite = workdir.join("mock-kamacite-validate.sh");
    write_executable_script(
        &mock_kamacite,
        r#"#!/bin/sh
set -eu
out_dir=""
receipt_out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --out-dir) out_dir="$2"; shift 2 ;;
    --receipt-out) receipt_out="$2"; shift 2 ;;
    *) shift 1 ;;
  esac
done
mkdir -p "$out_dir"
printf -- '-- mock lean equiv\n' > "$out_dir/DomainTypesEquiv.lean"
cat > "$receipt_out" <<'EOF'
{
  "passed": true,
  "receipt": {
    "schema_version": "kamacite.domain-types-codegen.v1",
    "contracts": [
      {
        "type_name": "Blake3Hex",
        "binding_name": "Blake3Hex",
        "source_path": "specs/identity/contracts.ncl",
        "pattern": "^[0-9a-f]{64}$"
      }
    ]
  },
  "diagnostics": []
}
EOF
"#,
    )?;
    let mock_lean_ok = workdir.join("mock-lean-ok.sh");
    write_executable_script(
        &mock_lean_ok,
        "#!/bin/sh\nif [ \"$1\" = \"--\" ]; then shift; fi\ntest -f \"$1\"\nexit 0\n",
    )?;

    let mock_out_dir = workdir.join("mock-out");
    let verified = run_json_in(
        &workdir,
        &[
            "change",
            "verify-contracts",
            "with-contracts",
            "--root",
            root_text,
            "--kamacite-bin",
            mock_kamacite.to_str().ok_or("utf8 mock kamacite")?,
            "--lean-bin",
            mock_lean_ok.to_str().ok_or("utf8 mock lean")?,
            "--out-dir",
            mock_out_dir.to_str().ok_or("utf8 out dir")?,
            "--json",
        ],
    )?;
    assert_eq!(verified["schema"], "cairn.verify-contracts.v1");
    assert_eq!(verified["change"], "with-contracts");
    assert_eq!(verified["passed"], true);
    assert_eq!(verified["contracts_verified"], 1);
    assert_eq!(verified["types_generated"], json!(["Blake3Hex"]));
    assert_eq!(verified["lean_verified"], true);
    assert!(verified["receipt_path"]
        .as_str()
        .is_some_and(|path| path.ends_with("receipt.json")));
    assert_eq!(verified["diagnostics"], json!([]));

    // Human summary output mode also succeeds
    let human_out = cairn_in(&workdir)
        .args([
            "change",
            "verify-contracts",
            "with-contracts",
            "--root",
            root_text,
            "--kamacite-bin",
            mock_kamacite.to_str().ok_or("utf8 mock kamacite")?,
            "--out-dir",
            mock_out_dir.to_str().ok_or("utf8 out dir")?,
        ])
        .output()?;
    assert!(human_out.status.success());
    let human_text = String::from_utf8_lossy(&human_out.stdout);
    assert!(human_text.contains("change verify-contracts: with-contracts [PASS]"));
    assert!(human_text.contains("types_generated: Blake3Hex"));

    // 4. Broken contract (kamacite returns passed=false and non-zero) fails closed
    let mock_kamacite_fail = workdir.join("mock-kamacite-fail.sh");
    write_executable_script(
        &mock_kamacite_fail,
        r#"#!/bin/sh
set -eu
out_dir=""
receipt_out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --out-dir) out_dir="$2"; shift 2 ;;
    --receipt-out) receipt_out="$2"; shift 2 ;;
    *) shift 1 ;;
  esac
done
mkdir -p "$out_dir"
printf '{"passed": false, "receipt": null, "diagnostics": []}\n' > "$receipt_out"
echo "unanchored regex rejected" >&2
exit 1
"#,
    )?;
    let fail_out = cairn_in(&workdir)
        .args([
            "change",
            "verify-contracts",
            "with-contracts",
            "--root",
            root_text,
            "--kamacite-bin",
            mock_kamacite_fail.to_str().ok_or("utf8 mock fail")?,
            "--out-dir",
            workdir.join("fail-out").to_str().ok_or("utf8 fail out")?,
            "--json",
        ])
        .output()?;
    assert!(!fail_out.status.success());
    let fail_json: Value = serde_json::from_slice(&fail_out.stdout)?;
    assert_eq!(fail_json["schema"], "cairn.verify-contracts.v1");
    assert_eq!(fail_json["passed"], false);
    assert!(!fail_json["diagnostics"]
        .as_array()
        .is_none_or(Vec::is_empty));

    // 5. Failing lean verifier fails closed
    let mock_lean_fail = workdir.join("mock-lean-fail.sh");
    write_executable_script(
        &mock_lean_fail,
        "#!/bin/sh\necho 'proof failed' >&2\nexit 1\n",
    )?;
    let lean_fail_out = cairn_in(&workdir)
        .args([
            "change",
            "verify-contracts",
            "with-contracts",
            "--root",
            root_text,
            "--kamacite-bin",
            mock_kamacite.to_str().ok_or("utf8 mock kamacite")?,
            "--lean-bin",
            mock_lean_fail.to_str().ok_or("utf8 mock lean fail")?,
            "--out-dir",
            workdir
                .join("lean-fail-out")
                .to_str()
                .ok_or("utf8 lean fail out")?,
            "--json",
        ])
        .output()?;
    assert!(!lean_fail_out.status.success());
    let lean_fail_json: Value = serde_json::from_slice(&lean_fail_out.stdout)?;
    assert_eq!(lean_fail_json["passed"], false);
    assert_eq!(lean_fail_json["lean_verified"], false);

    // 6. Opportunistic smoke test against real kamacite-validate binary if present locally
    if let Ok(home) = std::env::var("HOME") {
        let real_kamacite =
            PathBuf::from(home).join(".cache/kamacite-target-w42/debug/kamacite-validate");
        if real_kamacite.is_file() {
            let real_out_dir = workdir.join("real-kamacite-out");
            let real_verified = run_json_in(
                &workdir,
                &[
                    "change",
                    "verify-contracts",
                    "with-contracts",
                    "--root",
                    root_text,
                    "--kamacite-bin",
                    real_kamacite.to_str().ok_or("utf8 real kamacite")?,
                    "--out-dir",
                    real_out_dir.to_str().ok_or("utf8 real out dir")?,
                    "--json",
                ],
            )?;
            assert_eq!(real_verified["schema"], "cairn.verify-contracts.v1");
            assert_eq!(real_verified["passed"], true);
            assert_eq!(real_verified["contracts_verified"], 1);
            assert_eq!(real_verified["types_generated"], json!(["Blake3Hex"]));
        }
    }

    fs::remove_dir_all(workdir)?;
    Ok(())
}

fn sample_quantity_receipt_json() -> String {
    json!({
        "schema": "kamacite.quantities-codegen.v1",
        "spec_blake3": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "rust_blake3": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "lean_blake3": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
        "quantities": [
            {
                "type_name": "TimeoutMs",
                "meaning": "rpc_timeout",
                "dimension": "time",
                "unit": "ms",
                "character": "absolute",
                "non_negative": true,
                "field_stems": ["timeout_ms", "rpc_timeout_ms"],
                "banned_raw_types": ["u64", "f64", "Duration"]
            },
            {
                "type_name": "ByteBudget",
                "meaning": "payload_budget",
                "dimension": "information",
                "unit": "bytes",
                "character": "absolute",
                "non_negative": true,
                "field_stems": ["byte_budget", "max_bytes"],
                "banned_raw_types": ["usize", "u64"]
            }
        ]
    })
    .to_string()
}

fn sample_valence_cache_for_fleet_json() -> String {
    json!({
        "schema": "valence.verification-cache.v1",
        "entries": {
            "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee": {
                "canonical_fn_blake3": "1111111111111111111111111111111111111111111111111111111111111111",
                "verifier_kind": "lean4_proof",
                "verdict": "Verified",
                "provenance_badge": "✓ Lean 4 proved",
                "observed_repos": ["cairn", "kiln", "vein"]
            },
            "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff": {
                "canonical_fn_blake3": "1111111111111111111111111111111111111111111111111111111111111111",
                "verifier_kind": "octet_fcis_pure",
                "verdict": "Verified",
                "provenance_badge": "✓ FCIS pure",
                "observed_repos": ["cairn", "vein"]
            }
        }
    })
    .to_string()
}

#[test]
fn tminus1_quantity_receipt_and_valence_cache_inject_into_design_and_fail_closed(
) -> Result<(), Box<dyn Error>> {
    let workdir = temp_dir("w47-tminus1-design")?;
    let root = workdir.join("repo");
    fs::create_dir_all(&root)?;
    let root_text = root.to_str().ok_or("utf8 root")?;

    let index_path = workdir.join("fleet-index.json");
    let quantity_path = workdir.join("quantities-receipt.json");
    let valence_path = workdir.join("valence-cache.json");
    fs::write(&index_path, sample_fleet_index_json())?;
    fs::write(&quantity_path, sample_quantity_receipt_json())?;
    fs::write(&valence_path, sample_valence_cache_for_fleet_json())?;

    let index_text = index_path.to_str().ok_or("utf8 index")?;
    let quantity_text = quantity_path.to_str().ok_or("utf8 quantity")?;
    let valence_text = valence_path.to_str().ok_or("utf8 valence")?;

    run_json_in(&workdir, &["init", "--root", root_text])?;

    // 1. cairn change create with --fleet-index, --quantity-receipt, and --valence-cache
    run_json_in(
        &workdir,
        &[
            "change",
            "create",
            "tminus1-blake3-budget",
            "--root",
            root_text,
            "--fleet-index",
            index_text,
            "--quantity-receipt",
            quantity_text,
            "--valence-cache",
            valence_text,
            "--request",
            "Validate blake3 hex with TimeoutMs budget",
        ],
    )?;
    let design = fs::read_to_string(root.join(".cairn/changes/tminus1-blake3-budget/design.md"))?;
    assert!(design.contains("## T-Minus-1 Verified Quantities & Valence Provenance"));
    assert!(design.contains("- **`ByteBudget`** (`payload_budget`)"));
    assert!(design.contains("- **`TimeoutMs`** (`rpc_timeout`)"));
    assert!(design.contains("Banned raw types: `Duration`, `f64`, `u64`"));
    assert!(design.contains("Governed field stems: `rpc_timeout_ms`, `timeout_ms`"));
    assert!(design.contains("- **`content_identity_core::is_blake3_hex`**"));
    assert!(design.contains("Proof badges: ✓ FCIS pure · ✓ Lean 4 proved"));
    assert!(design.contains("Cross-repo reuse: 3 repos (`cairn`, `kiln`, `vein`)"));

    // 2. cairn scaffold change with --quantity-receipt and --valence-cache
    let scaffold = run_json_in(
        &workdir,
        &[
            "scaffold",
            "change",
            "tminus1-scaffold",
            "--request",
            "Enforce TimeoutMs and Blake3Hex",
            "--domain",
            "contracts",
            "--quantity-receipt",
            quantity_text,
            "--valence-cache",
            valence_text,
            "--root",
            root_text,
            "--execute",
        ],
    )?;
    assert_eq!(scaffold["command"], "scaffold_change");
    assert_eq!(scaffold["valid"], true);
    let scaffold_design =
        fs::read_to_string(root.join(".cairn/changes/tminus1-scaffold/design.md"))?;
    assert!(scaffold_design.contains("## T-Minus-1 Verified Quantities & Valence Provenance"));
    assert!(scaffold_design.contains("- **`TimeoutMs`** (`rpc_timeout`)"));
    assert!(scaffold_design.contains("Proof badges: ✓ FCIS pure · ✓ Lean 4 proved"));

    // 3. Fail closed on malformed quantity receipt or invalid valence cache
    let bad_quantity = workdir.join("bad-quantity.json");
    fs::write(&bad_quantity, r#"{"schema": "wrong.v1", "quantities": []}"#)?;
    let bad_q_out = cairn_in(&workdir)
        .args([
            "change",
            "create",
            "bad-q-demo",
            "--root",
            root_text,
            "--quantity-receipt",
            bad_quantity.to_str().ok_or("utf8 bad quantity")?,
        ])
        .output()?;
    assert!(!bad_q_out.status.success());

    let bad_valence = workdir.join("bad-valence.json");
    fs::write(
        &bad_valence,
        r#"{"schema": "valence.verification-cache.v1", "entries": {"k": {"canonical_fn_blake3": "NOT_HEX", "verdict": "Verified"}}}"#,
    )?;
    let bad_v_out = cairn_in(&workdir)
        .args([
            "change",
            "create",
            "bad-v-demo",
            "--root",
            root_text,
            "--valence-cache",
            bad_valence.to_str().ok_or("utf8 bad valence")?,
        ])
        .output()?;
    assert!(!bad_v_out.status.success());

    fs::remove_dir_all(workdir)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn change_verify_contracts_valence_cache_fast_path_and_miss_behavior() -> Result<(), Box<dyn Error>>
{
    let workdir = temp_dir("w47-verify-valence-cache")?;
    let root = workdir.join("repo");
    fs::create_dir_all(&root)?;
    let root_text = root.to_str().ok_or("utf8 root")?;

    run_json_in(&workdir, &["init", "--root", root_text])?;
    run_json_in(
        &workdir,
        &["change", "create", "cached-contracts", "--root", root_text],
    )?;
    let contract_dir = root.join(".cairn/changes/cached-contracts/specs/identity");
    fs::create_dir_all(&contract_dir)?;
    let contract_path = contract_dir.join("contracts.ncl");
    let contract_bytes =
        b"{\n  Blake3Hex = std.contract.from_predicate (fun s => std.string.is_match \"^[0-9a-f]{64}$\" s),\n}\n";
    fs::write(&contract_path, contract_bytes)?;
    let contract_hash = cairn_core::blake3_hex(contract_bytes);

    // Populate a Valence cache matching this exact contract hash with Verified receipts
    let valence_cache_path = workdir.join("valence-cache.json");
    fs::write(
        &valence_cache_path,
        json!({
            "schema": "valence.verification-cache.v1",
            "entries": {
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa": {
                    "canonical_fn_blake3": "1111111111111111111111111111111111111111111111111111111111111111",
                    "contract_hash": contract_hash,
                    "verifier_kind": "kamacite_contract",
                    "verdict": "Verified",
                    "provenance_badge": "✓ Kamacite contract",
                    "observed_repos": ["cairn"]
                },
                "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb": {
                    "canonical_fn_blake3": "1111111111111111111111111111111111111111111111111111111111111111",
                    "contract_hash": contract_hash,
                    "verifier_kind": "lean4_proof",
                    "verdict": "Verified",
                    "proof_artifact_hash": "2222222222222222222222222222222222222222222222222222222222222222",
                    "provenance_badge": "✓ Lean 4 proved",
                    "observed_repos": ["cairn", "vein"]
                }
            }
        })
        .to_string(),
    )?;
    let valence_cache_text = valence_cache_path.to_str().ok_or("utf8 cache")?;

    // A poison kamacite script that always fails if invoked — proves cache hit skips execution!
    let poison_kamacite = workdir.join("poison-kamacite.sh");
    write_executable_script(
        &poison_kamacite,
        "#!/bin/sh\necho 'SHOULD NOT RUN ON CACHE HIT' >&2\nexit 99\n",
    )?;
    let poison_text = poison_kamacite.to_str().ok_or("utf8 poison")?;

    // 1. Cache hit in JSON mode skips kamacite and reports cache_hit: true + provenance_badges
    let hit_json = run_json_in(
        &workdir,
        &[
            "change",
            "verify-contracts",
            "cached-contracts",
            "--root",
            root_text,
            "--kamacite-bin",
            poison_text,
            "--valence-cache",
            valence_cache_text,
            "--json",
        ],
    )?;
    assert_eq!(hit_json["schema"], "cairn.verify-contracts.v1");
    assert_eq!(hit_json["passed"], true);
    assert_eq!(hit_json["contracts_verified"], 1);
    assert_eq!(hit_json["cache_hit"], true);
    assert_eq!(hit_json["lean_verified"], true);
    assert_eq!(
        hit_json["provenance_badges"],
        json!(["✓ Kamacite contract", "✓ Lean 4 proved"])
    );

    // 2. Cache hit in human output mode renders cache_hit and provenance_badges cleanly
    let hit_human = cairn_in(&workdir)
        .args([
            "change",
            "verify-contracts",
            "cached-contracts",
            "--root",
            root_text,
            "--kamacite-bin",
            poison_text,
            "--valence-cache",
            valence_cache_text,
            "--allow-valence-cache",
        ])
        .output()?;
    assert!(hit_human.status.success());
    let human_stdout = String::from_utf8_lossy(&hit_human.stdout);
    assert!(human_stdout.contains("cache_hit: true"), "{human_stdout}");
    assert!(
        human_stdout.contains("provenance_badges: ✓ Kamacite contract · ✓ Lean 4 proved"),
        "{human_stdout}"
    );

    // 3. Mutate the contract file so its BLAKE3 hash differs -> cache miss falls through to kamacite!
    fs::write(
        &contract_path,
        b"{\n  Blake3Hex = std.contract.from_predicate (fun s => std.string.is_match \"^[0-9a-f]{64}$\" s),\n  # mutated\n}\n",
    )?;
    let mock_kamacite = workdir.join("mock-kamacite.sh");
    write_executable_script(
        &mock_kamacite,
        r#"#!/bin/sh
set -eu
out_dir=""
receipt_out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --out-dir) out_dir="$2"; shift 2 ;;
    --receipt-out) receipt_out="$2"; shift 2 ;;
    *) shift 1 ;;
  esac
done
mkdir -p "$out_dir"
cat > "$receipt_out" <<'EOF'
{
  "passed": true,
  "receipt": {
    "schema_version": "kamacite.domain-types-codegen.v1",
    "contracts": [
      {
        "type_name": "Blake3Hex",
        "binding_name": "Blake3Hex",
        "source_path": "specs/identity/contracts.ncl",
        "pattern": "^[0-9a-f]{64}$"
      }
    ]
  },
  "diagnostics": []
}
EOF
"#,
    )?;
    let miss_json = run_json_in(
        &workdir,
        &[
            "change",
            "verify-contracts",
            "cached-contracts",
            "--root",
            root_text,
            "--kamacite-bin",
            mock_kamacite.to_str().ok_or("utf8 mock kamacite")?,
            "--out-dir",
            workdir.join("miss-out").to_str().ok_or("utf8 miss out")?,
            "--valence-cache",
            valence_cache_text,
            "--json",
        ],
    )?;
    assert_eq!(miss_json["passed"], true);
    assert_eq!(miss_json["cache_hit"], false);
    assert_eq!(miss_json["provenance_badges"], json!([]));
    assert_eq!(miss_json["types_generated"], json!(["Blake3Hex"]));

    // 4. Refuted entry matching the mutated contract hash MUST NOT be treated as a cache hit
    let mutated_hash = cairn_core::blake3_hex(&fs::read(&contract_path)?);
    let refuted_cache_path = workdir.join("refuted-cache.json");
    fs::write(
        &refuted_cache_path,
        json!({
            "schema": "valence.verification-cache.v1",
            "entries": {
                "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc": {
                    "canonical_fn_blake3": mutated_hash,
                    "verifier_kind": "lean4_proof",
                    "verdict": "Refuted",
                    "provenance_badge": "✓ Lean 4 proved",
                    "observed_repos": ["cairn"]
                }
            }
        })
        .to_string(),
    )?;
    let refuted_miss = cairn_in(&workdir)
        .args([
            "change",
            "verify-contracts",
            "cached-contracts",
            "--root",
            root_text,
            "--kamacite-bin",
            poison_text,
            "--out-dir",
            workdir
                .join("refuted-out")
                .to_str()
                .ok_or("utf8 refuted out")?,
            "--valence-cache",
            refuted_cache_path.to_str().ok_or("utf8 refuted cache")?,
            "--json",
        ])
        .output()?;
    // Because Refuted is a cache miss, poison_kamacite was invoked and exited non-zero!
    assert!(!refuted_miss.status.success());
    let refuted_json: Value = serde_json::from_slice(&refuted_miss.stdout)?;
    assert_eq!(refuted_json["cache_hit"], false);
    assert_eq!(refuted_json["passed"], false);

    fs::remove_dir_all(workdir)?;
    Ok(())
}
