use std::{
    error::Error,
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

use cairn_core::lsp_core::{encode_lsp_message, parse_lsp_headers};
use serde_json::{json, Value};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

fn cairn() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cairn"))
}

fn temp_workspace(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cairn-index-lsp-test-{label}-{}-{seq}",
        std::process::id()
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn seed_workspace(root: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(root.join(".cairn/specs/demo"))?;
    fs::create_dir_all(root.join(".cairn/changes/add-widget"))?;
    fs::create_dir_all(root.join("src"))?;

    fs::write(
        root.join(".cairn/specs/demo/spec.md"),
        "# Demo Specification\n\n## Purpose\nDemo capability.\n\n## Requirements\n\n### Requirement: Widget creation\nr[demo.widget.create] The system MUST create widgets deterministically.\n\n#### Scenario: Happy path\nr[demo.widget.create.happy]\n- GIVEN a valid widget spec\n- WHEN created\n- THEN output is deterministic\n",
    )?;
    fs::write(
        root.join(".cairn/changes/add-widget/proposal.md"),
        "# Proposal\nAdd widget.\n",
    )?;
    fs::write(
        root.join(".cairn/changes/add-widget/tasks.md"),
        "- [x] [serial] Implement r[demo.widget.create]\n- [ ] [parallel] Verify r[demo.widget.create.happy]\n",
    )?;
    fs::write(
        root.join(".cairn/changes/add-widget/metadata.json"),
        "{\"depends_on\":[]}\n",
    )?;
    fs::write(
        root.join("src/lib.rs"),
        concat!(
            "// r",
            "[impl demo.widget.create]\npub fn create_widget() {}\n\n// r",
            "[verify demo.widget.create.happy]\npub fn test_widget() {}\n"
        ),
    )?;
    Ok(())
}

fn read_lsp_json_frame<R: BufRead>(reader: &mut R) -> Result<Value, Box<dyn Error>> {
    let mut header_block = String::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Err("unexpected EOF from cairn lsp".into());
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        header_block.push_str(&line);
    }
    let len = parse_lsp_headers(&header_block)?;
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

fn write_lsp_json<W: Write>(writer: &mut W, payload: &Value) -> Result<(), Box<dyn Error>> {
    let text = serde_json::to_string(payload)?;
    let frame = encode_lsp_message(&text);
    writer.write_all(frame.as_bytes())?;
    writer.flush()?;
    Ok(())
}

fn path_to_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

#[test]
fn index_build_incremental_reuse_and_verify_detects_staleness_and_tampering(
) -> Result<(), Box<dyn Error>> {
    let work = temp_workspace("incremental")?;
    seed_workspace(&work)?;

    // Status before build fails non-zero and is strictly zero-write.
    let status_before = cairn()
        .args(["index", "status", "--root"])
        .arg(&work)
        .output()?;
    assert!(!status_before.status.success());
    assert!(!work.join(".cairn/.cache").exists());

    // Initial build
    let build1 = cairn()
        .args(["index", "build", "--root"])
        .arg(&work)
        .output()?;
    assert!(
        build1.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&build1.stderr)
    );
    let r1: Value = serde_json::from_slice(&build1.stdout)?;
    assert_eq!(r1["schema_version"], "cairn.workspace-index.v1");
    assert_eq!(r1["reused_files"], 0);
    assert_eq!(r1["reparsed_files"], 5);
    assert_eq!(r1["requirement_count"], 2);
    assert_eq!(r1["marker_count"], 2);
    assert_eq!(r1["change_count"], 1);
    assert!(work.join(".cairn/.cache/index.json").is_file());

    // Second build with no changes -> 100% cache hit
    let build2 = cairn()
        .args(["index", "build", "--root"])
        .arg(&work)
        .output()?;
    assert!(build2.status.success());
    let r2: Value = serde_json::from_slice(&build2.stdout)?;
    assert_eq!(r2["reused_files"], 5);
    assert_eq!(r2["reparsed_files"], 0);
    assert_eq!(r2["root_digest_blake3"], r1["root_digest_blake3"]);

    // Verify succeeds when fresh
    let verify_ok = cairn()
        .args(["index", "verify", "--root"])
        .arg(&work)
        .output()?;
    assert!(
        verify_ok.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&verify_ok.stderr)
    );
    let v_ok: Value = serde_json::from_slice(&verify_ok.stdout)?;
    assert_eq!(v_ok["valid"], true);
    assert_eq!(v_ok["status"], "fresh");

    // Edit only src/lib.rs -> verify fails as stale
    fs::write(
        work.join("src/lib.rs"),
        concat!(
            "// r",
            "[impl demo.widget.create]\npub fn create_widget() { let _ = 1; }\n"
        ),
    )?;
    let verify_stale = cairn()
        .args(["index", "verify", "--root"])
        .arg(&work)
        .output()?;
    assert!(!verify_stale.status.success());
    let v_stale: Value = serde_json::from_slice(&verify_stale.stdout)?;
    assert_eq!(v_stale["valid"], false);
    assert_eq!(v_stale["status"], "stale");

    // Incremental rebuild reuses the 4 unchanged files and reparses only src/lib.rs
    let build3 = cairn()
        .args(["index", "build", "--root"])
        .arg(&work)
        .output()?;
    assert!(build3.status.success());
    let r3: Value = serde_json::from_slice(&build3.stdout)?;
    assert_eq!(r3["reused_files"], 4);
    assert_eq!(r3["reparsed_files"], 1);
    assert_eq!(r3["marker_count"], 1);

    // Tamper .cairn/.cache/index.json -> verify fails non-zero as corrupted
    let index_path = work.join(".cairn/.cache/index.json");
    let mut cached: Value = serde_json::from_str(&fs::read_to_string(&index_path)?)?;
    cached["requirements"]["demo.widget.create"]["statement"] = json!("tampered statement");
    fs::write(&index_path, serde_json::to_vec_pretty(&cached)?)?;

    let verify_tampered = cairn()
        .args(["index", "verify", "--root"])
        .arg(&work)
        .output()?;
    assert!(!verify_tampered.status.success());
    let v_tampered: Value = serde_json::from_slice(&verify_tampered.stdout)?;
    assert_eq!(v_tampered["valid"], false);
    assert_eq!(v_tampered["status"], "corrupted");

    fs::remove_dir_all(work)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn index_build_rejects_symlinks_and_oversized_files() -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::symlink;

    let work_sym = temp_workspace("symlink")?;
    seed_workspace(&work_sym)?;
    symlink("/etc/hosts", work_sym.join("src/linked.rs"))?;

    let sym_out = cairn()
        .args(["index", "build", "--root"])
        .arg(&work_sym)
        .output()?;
    assert!(!sym_out.status.success());
    let stderr = String::from_utf8_lossy(&sym_out.stderr);
    assert!(stderr.contains("symbolic link"), "stderr: {stderr}");
    fs::remove_dir_all(work_sym)?;

    let work_big = temp_workspace("oversized")?;
    seed_workspace(&work_big)?;
    let big_content = "a".repeat((2 * 1024 * 1024) + 64);
    fs::write(work_big.join("src/huge.rs"), big_content)?;

    let big_out = cairn()
        .args(["index", "build", "--root"])
        .arg(&work_big)
        .output()?;
    assert!(!big_out.status.success());
    let big_err = String::from_utf8_lossy(&big_out.stderr);
    assert!(
        big_err.contains("exceeds max indexed size"),
        "stderr: {big_err}"
    );
    fs::remove_dir_all(work_big)?;
    Ok(())
}

#[test]
fn lsp_stdio_end_to_end_session_handles_diagnostics_hover_definition_code_actions_and_confinement(
) -> Result<(), Box<dyn Error>> {
    let work = temp_workspace("lsp-e2e")?;
    seed_workspace(&work)?;

    let mut child = cairn()
        .args(["lsp", "--root"])
        .arg(&work)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdin = child.stdin.take().ok_or("missing stdin")?;
    let stdout = child.stdout.take().ok_or("missing stdout")?;
    let mut reader = BufReader::new(stdout);

    // 1. initialize
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "rootUri": path_to_uri(&work),
                "capabilities": {}
            }
        }),
    )?;
    let init_resp = read_lsp_json_frame(&mut reader)?;
    assert_eq!(init_resp["id"], 1);
    assert_eq!(init_resp["result"]["capabilities"]["hoverProvider"], true);
    assert_eq!(
        init_resp["result"]["capabilities"]["definitionProvider"],
        true
    );
    assert_eq!(
        init_resp["result"]["capabilities"]["codeActionProvider"],
        true
    );

    // 2. initialized
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        }),
    )?;

    // 3. didOpen with valid marker, orphaned marker, and malformed marker
    let src_uri = path_to_uri(&work.join("src/lib.rs"));
    let open_text = concat!(
        "// r",
        "[impl demo.widget.create]\n",
        "pub fn create_widget() {}\n",
        "// r",
        "[impl demo.orphaned.missing]\n",
        "// r",
        "[verify bad/id]\n",
    );
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": src_uri,
                    "languageId": "rust",
                    "version": 1,
                    "text": open_text
                }
            }
        }),
    )?;
    let diag_notif = read_lsp_json_frame(&mut reader)?;
    assert_eq!(diag_notif["method"], "textDocument/publishDiagnostics");
    let diags = diag_notif["params"]["diagnostics"]
        .as_array()
        .ok_or("diagnostics array")?;
    assert_eq!(diags.len(), 2, "diags: {diags:?}");
    assert_eq!(diags[0]["code"], "cairn.unknown_requirement");
    assert_eq!(diags[0]["range"]["start"]["line"], 2);
    assert_eq!(diags[1]["code"], "cairn.malformed_marker");
    assert_eq!(diags[1]["range"]["start"]["line"], 3);

    // 4. hover on valid demo.widget.create impl marker
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": src_uri },
                "position": { "line": 0, "character": 10 }
            }
        }),
    )?;
    let hover_resp = read_lsp_json_frame(&mut reader)?;
    assert_eq!(hover_resp["id"], 2);
    let hover_md = hover_resp["result"]["contents"]["value"]
        .as_str()
        .ok_or("hover markdown")?;
    assert!(hover_md.contains("demo.widget.create"), "{hover_md}");
    assert!(hover_md.contains("MUST"), "{hover_md}");
    assert!(
        hover_md.contains("The system MUST create widgets deterministically."),
        "{hover_md}"
    );
    assert!(
        hover_md.contains(".cairn/specs/demo/spec.md:9"),
        "{hover_md}"
    );

    // 5. definition from demo.widget.create impl marker -> spec.md
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/definition",
            "params": {
                "textDocument": { "uri": src_uri },
                "position": { "line": 0, "character": 10 }
            }
        }),
    )?;
    let def_resp = read_lsp_json_frame(&mut reader)?;
    assert_eq!(def_resp["id"], 3);
    let defs = def_resp["result"].as_array().ok_or("defs array")?;
    assert_eq!(defs.len(), 1);
    assert_eq!(
        defs[0]["uri"],
        path_to_uri(&work.join(".cairn/specs/demo/spec.md"))
    );
    assert_eq!(defs[0]["range"]["start"]["line"], 8);

    // 6. reverse definition from spec.md -> src/lib.rs
    let spec_uri = path_to_uri(&work.join(".cairn/specs/demo/spec.md"));
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "textDocument/definition",
            "params": {
                "textDocument": { "uri": spec_uri },
                "position": { "line": 8, "character": 5 }
            }
        }),
    )?;
    let rev_def_resp = read_lsp_json_frame(&mut reader)?;
    assert_eq!(rev_def_resp["id"], 4);
    let rev_defs = rev_def_resp["result"].as_array().ok_or("rev defs")?;
    assert_eq!(rev_defs.len(), 1);
    assert_eq!(rev_defs[0]["uri"], src_uri);

    // 7. codeAction
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": src_uri },
                "range": {
                    "start": { "line": 0, "character": 5 },
                    "end": { "line": 0, "character": 15 }
                },
                "context": { "diagnostics": [] }
            }
        }),
    )?;
    let ca_resp = read_lsp_json_frame(&mut reader)?;
    assert_eq!(ca_resp["id"], 5);
    let actions = ca_resp["result"].as_array().ok_or("actions")?;
    assert!(
        actions
            .iter()
            .any(|a| a["title"] == "Cairn: Inspect requirement demo.widget.create"),
        "actions: {actions:?}"
    );
    assert!(
        actions.iter().any(|a| a["title"]
            .as_str()
            .is_some_and(|t| t.starts_with("Cairn: Check change readiness"))),
        "actions: {actions:?}"
    );

    // 8. URI confinement: reject traversal & outside-root requests
    let outside_uri = format!("file://{}/../etc/passwd", work.display());
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": outside_uri },
                "position": { "line": 0, "character": 0 }
            }
        }),
    )?;
    let confined_resp = read_lsp_json_frame(&mut reader)?;
    assert_eq!(confined_resp["id"], 6);
    assert_eq!(confined_resp["error"]["code"], -32602);

    // 9. didSave on spec refreshes index and updates open doc diagnostics
    let updated_spec = "# Demo Specification\n\n## Requirements\n\n### Requirement: Widget creation\nr[demo.widget.create] The system MUST create widgets deterministically.\n\n### Requirement: Orphaned now defined\nr[demo.orphaned.missing] The system MUST define new requirements on save.\n";
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didSave",
            "params": {
                "textDocument": { "uri": spec_uri },
                "text": updated_spec
            }
        }),
    )?;
    let spec_diag = read_lsp_json_frame(&mut reader)?;
    assert_eq!(spec_diag["params"]["uri"], spec_uri);
    let open_src_diag = read_lsp_json_frame(&mut reader)?;
    assert_eq!(open_src_diag["params"]["uri"], src_uri);
    let refreshed_diags = open_src_diag["params"]["diagnostics"]
        .as_array()
        .ok_or("refreshed diags")?;
    // Only the malformed marker on line 3 remains; demo.orphaned.missing is now resolved!
    assert_eq!(refreshed_diags.len(), 1, "diags: {refreshed_diags:?}");
    assert_eq!(refreshed_diags[0]["code"], "cairn.malformed_marker");

    // 10. shutdown & exit
    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "shutdown",
            "params": null
        }),
    )?;
    let shutdown_resp = read_lsp_json_frame(&mut reader)?;
    assert_eq!(shutdown_resp["id"], 7);
    assert_eq!(shutdown_resp["result"], Value::Null);

    write_lsp_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "exit",
            "params": null
        }),
    )?;
    drop(stdin);

    let status = child.wait()?;
    assert!(status.success(), "cairn lsp exited with {status}");
    fs::remove_dir_all(work)?;
    Ok(())
}
