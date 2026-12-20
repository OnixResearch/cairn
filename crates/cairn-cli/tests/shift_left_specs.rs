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
fn zero_config_init_change_create_and_workflow_status_use_builtin_policy() -> Result<(), Box<dyn Error>>
{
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
    assert!(root.join(".cairn/changes/zero-config-demo/design.md").exists());

    let status = run_json_in(
        &workdir,
        &["workflow", "status", "zero-config-demo", "--root", root_text],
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
fn fleet_index_injects_proven_primitives_into_change_create_and_scaffold() -> Result<(), Box<dyn Error>>
{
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
    assert!(scaffold_design.contains("2222222222222222222222222222222222222222222222222222222222222222"));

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
    assert!(contracts[0]
        .as_str()
        .is_some_and(|p| p.ends_with(".cairn/changes/contract-consumer/specs/shift-left/contracts.ncl")));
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
    assert_eq!(graph_json["external_nodes"].as_array().map(Vec::len), Some(2));
    assert_eq!(graph_json["external_edges"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        graph_json["external_nodes"][1]["id"],
        "OnixResearch/vein:fleet-leaf-index"
    );

    let mermaid = cairn_in(&workdir)
        .args(["change", "graph", "--root", root_text, "--format", "mermaid"])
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
