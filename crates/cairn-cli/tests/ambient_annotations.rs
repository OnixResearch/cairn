use serde_json::{json, Value};
use std::{
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempRepo(PathBuf);

impl TempRepo {
    fn new(prefix: &str) -> Result<Self, Box<dyn Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!(
                "{prefix}-{}-{nonce}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&path)?;
        Ok(Self(fs::canonicalize(&path)?))
    }

    fn write(&self, rel: &str, contents: &str) -> Result<(), Box<dyn Error>> {
        let p = self.0.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(p, contents)?;
        Ok(())
    }

    fn run(&self, args: &[&str]) -> Result<Output, Box<dyn Error>> {
        Ok(Command::new(env!("CARGO_BIN_EXE_cairn"))
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
            .args(args)
            .output()?)
    }

    fn run_with_stdin(&self, args: &[&str], stdin_data: &str) -> Result<Output, Box<dyn Error>> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(stdin_data.as_bytes())?;
        }
        Ok(child.wait_with_output()?)
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn json_ok(output: &Output) -> Result<Value, Box<dyn Error>> {
    assert!(
        output.status.success(),
        "command failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}

#[test]
fn annotate_record_review_threads_close_and_mcp_parity() -> Result<(), Box<dyn Error>> {
    let repo = TempRepo::new("cairn-ann-e2e")?;
    repo.write(
        "src/parser.rs",
        "fn a() {}\nfn b() { drop_last(); }\nfn c() {}\n",
    )?;
    let root = repo.0.to_string_lossy().to_string();

    // 1. One-command record without .cairn/ or .gitattributes:
    let rec = json_ok(&repo.run(&[
        "annotate",
        "record",
        "concern",
        "src/parser.rs:2",
        "Last field is dropped",
        "--root",
        &root,
        "--issuer",
        "reviewer",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T10:00:00Z",
        "--session",
        "s1",
    ])?)?;
    let id = rec["ids"][0].as_str().unwrap().to_string();
    assert_eq!(id.len(), 64);
    assert!(repo.0.join("src/parser.rs.qual").is_file());
    assert!(!repo.0.join(".cairn").exists());

    // 2. Review is Fresh initially, stays Fresh on line 3 edit, turns Drifted on line 2 edit:
    let rev1 = json_ok(&repo.run(&["annotate", "review", "--root", &root])?)?;
    assert_eq!(rev1["rows"][0]["freshness"], "fresh");

    repo.write(
        "src/parser.rs",
        "fn a() {}\nfn b() { drop_last(); }\nfn c_edited() {}\n",
    )?;
    let rev2 = json_ok(&repo.run(&["annotate", "review", "--root", &root])?)?;
    assert_eq!(rev2["rows"][0]["freshness"], "fresh");

    repo.write(
        "src/parser.rs",
        "fn a() {}\nfn b() { keep_last(); }\nfn c_edited() {}\n",
    )?;
    let rev3 = json_ok(&repo.run(&["annotate", "review", "--root", &root])?)?;
    assert_eq!(rev3["rows"][0]["freshness"], "drifted");

    // 3. Reply, then check CLI JSON / --machine / MCP parity:
    let rep = json_ok(&repo.run(&[
        "annotate",
        "reply",
        &id,
        "Confirmed in parser",
        "--log",
        "src/parser.rs.qual",
        "--root",
        &root,
        "--issuer",
        "dev",
        "--created-at",
        "2026-12-01T10:01:00Z",
    ])?)?;
    assert_eq!(rep["appended"], 1);

    let cli_threads = json_ok(&repo.run(&["annotate", "threads", "--root", &root])?)?;
    let machine_threads =
        json_ok(&repo.run(&["--machine", "annotate", "threads", "--root", &root])?)?;
    let mcp_threads = json_ok(&repo.run(&[
        "mcp",
        "--root",
        &root,
        "--call",
        "cairn_annotate_threads",
        &json!({"root": &root}).to_string(),
    ])?)?;
    assert_eq!(cli_threads["threads"], machine_threads["result"]["threads"]);
    assert_eq!(
        cli_threads["threads"],
        mcp_threads["structuredContent"]["threads"]
    );

    let rev4 = json_ok(&repo.run(&["annotate", "review", "--root", &root])?)?;
    let mcp_review = json_ok(&repo.run(&[
        "mcp",
        "--root",
        &root,
        "--call",
        "cairn_annotate_review",
        &json!({"root": &root}).to_string(),
    ])?)?;
    assert_eq!(rev4["rows"], mcp_review["structuredContent"]["rows"]);

    // 4. Close root, then replying to closed root fails naming the closing ID:
    let closed = json_ok(&repo.run(&[
        "annotate",
        "resolve",
        &id,
        "--reason",
        "obsolete",
        "Fixed upstream",
        "--log",
        "src/parser.rs.qual",
        "--root",
        &root,
        "--issuer",
        "reviewer",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T10:02:00Z",
    ])?)?;
    let closing_id = closed["ids"][0].as_str().unwrap().to_string();
    let bad_reply = repo.run(&[
        "annotate",
        "reply",
        &id,
        "Too late",
        "--log",
        "src/parser.rs.qual",
        "--root",
        &root,
    ])?;
    assert!(!bad_reply.status.success());
    let stderr = String::from_utf8_lossy(&bad_reply.stderr);
    assert!(stderr.contains(&closing_id), "stderr was: {stderr}");
    Ok(())
}

#[test]
fn atomic_batch_and_compaction_leave_original_intact_on_failure() -> Result<(), Box<dyn Error>> {
    let repo = TempRepo::new("cairn-ann-batch")?;
    repo.write("src/a.rs", "fn main() {}\n")?;
    let root = repo.0.to_string_lossy().to_string();

    // Bad tail in --stdin batch leaves log non-existent:
    let bad_batch = concat!(
        r#"{"subject":"src/a.rs","kind":"concern","message":"ok1","created_at":"2026-12-01T00:00:00Z"}"#,
        "\n",
        r#"{"subject":"../escape.rs","kind":"concern","message":"bad","created_at":"2026-12-01T00:00:01Z"}"#,
        "\n"
    );
    let out = repo.run_with_stdin(
        &[
            "annotate",
            "record",
            "--stdin",
            "--root",
            &root,
            "--log",
            "src/a.rs.qual",
        ],
        bad_batch,
    )?;
    assert!(!out.status.success());
    assert!(!repo.0.join("src/a.rs.qual").exists());

    // Valid batch succeeds atomically:
    let good_batch = concat!(
        r#"{"subject":"src/a.rs","kind":"concern","message":"item1","issuer":"u","issuer_type":"human","created_at":"2026-12-01T00:00:00Z"}"#,
        "\n",
        r#"{"subject":"src/a.rs","kind":"suggestion","message":"item2","issuer":"u","issuer_type":"human","created_at":"2026-12-01T00:00:01Z"}"#,
        "\n"
    );
    let ok = json_ok(&repo.run_with_stdin(
        &[
            "annotate",
            "record",
            "--stdin",
            "--root",
            &root,
            "--log",
            "src/a.rs.qual",
        ],
        good_batch,
    )?)?;
    assert_eq!(ok["appended"], 2);
    let id1 = ok["ids"][0].as_str().unwrap().to_string();

    // Close item1:
    let _ = json_ok(&repo.run(&[
        "annotate",
        "close",
        &id1,
        "--reason",
        "wontfix",
        "--log",
        "src/a.rs.qual",
        "--root",
        &root,
        "--issuer",
        "u",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T00:00:02Z",
    ])?)?;

    // Preview compaction, then mutate log before execute -> stale plan fails cleanly:
    let preview = json_ok(&repo.run(&[
        "annotate",
        "compact",
        "--mode",
        "prune-superseded",
        "--log",
        "src/a.rs.qual",
        "--root",
        &root,
    ])?)?;
    let stale_hash = preview["plan_hash"].as_str().unwrap().to_string();

    let _ = json_ok(&repo.run(&[
        "annotate",
        "record",
        "comment",
        "src/a.rs:1",
        "extra",
        "--root",
        &root,
        "--issuer",
        "u",
        "--created-at",
        "2026-12-01T00:00:03Z",
    ])?)?;
    let before_stale = fs::read(repo.0.join("src/a.rs.qual"))?;
    let stale_exec = repo.run(&[
        "annotate",
        "compact",
        "--mode",
        "prune-superseded",
        "--log",
        "src/a.rs.qual",
        "--root",
        &root,
        "--execute",
        "--plan-hash",
        &stale_hash,
    ])?;
    assert!(!stale_exec.status.success());
    assert_eq!(fs::read(repo.0.join("src/a.rs.qual"))?, before_stale);

    // Fresh preview & execute creates pack and removes retired component while keeping live items:
    let fresh = json_ok(&repo.run(&[
        "annotate",
        "compact",
        "--mode",
        "prune-superseded",
        "--log",
        "src/a.rs.qual",
        "--root",
        &root,
    ])?)?;
    let fresh_hash = fresh["plan_hash"].as_str().unwrap().to_string();
    let exec = json_ok(&repo.run(&[
        "annotate",
        "compact",
        "--mode",
        "prune-superseded",
        "--log",
        "src/a.rs.qual",
        "--root",
        &root,
        "--execute",
        "--plan-hash",
        &fresh_hash,
    ])?)?;
    assert_eq!(exec["executed"], true);
    let pack_path = repo.0.join(exec["pack_path"].as_str().unwrap());
    assert_eq!(fs::read(pack_path)?, before_stale);
    let threads_after = json_ok(&repo.run(&["annotate", "threads", "--root", &root])?)?;
    assert_eq!(threads_after["threads"].as_array().unwrap().len(), 2);
    Ok(())
}

#[test]
fn annotation_drift_probe_and_opt_in_readiness_and_off_default() -> Result<(), Box<dyn Error>> {
    let repo = TempRepo::new("cairn-ann-drift")?;
    let fixture_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    // Copy fixtures/basic into TempRepo:
    fn copy_dir(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let dst_p = dst.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_dir(&entry.path(), &dst_p)?;
            } else {
                fs::copy(entry.path(), &dst_p)?;
            }
        }
        Ok(())
    }
    copy_dir(&fixture_src, &repo.0)?;
    let root = repo.0.to_string_lossy().to_string();

    // Baseline readiness with default policy (off):
    let baseline_readiness = json_ok(&repo.run(&["readiness", "demo", "--root", &root])?)?;

    // Add a blocker on src/p.rs and src/p.rs.old:
    repo.write("src/p.rs", "fn parse() {}\n")?;
    repo.write("src/p.rs.old", "fn parse_old() {}\n")?;
    let _ = json_ok(&repo.run(&[
        "annotate",
        "record",
        "blocker",
        "src/p.rs:1",
        "Parser drops last field",
        "--root",
        &root,
        "--issuer",
        "rev",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T00:00:00Z",
    ])?)?;
    let _ = json_ok(&repo.run(&[
        "annotate",
        "record",
        "blocker",
        "src/p.rs.old:1",
        "Unrelated old file",
        "--root",
        &root,
        "--issuer",
        "rev",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T00:00:00Z",
    ])?)?;

    // With default policy (annotation_drift off), readiness output MUST be identical!
    let readiness_with_qual = json_ok(&repo.run(&["readiness", "demo", "--root", &root])?)?;
    assert_eq!(baseline_readiness, readiness_with_qual);

    // Drift src/p.rs:
    repo.write("src/p.rs", "fn parse() { changed(); }\n")?;

    // Write change footprint, requirement registry, and trace index for `demo`:
    let reg_hash = "a".repeat(64);
    repo.write(
        ".cairn/changes/demo/footprint.json",
        &json!({
            "changed_requirements": ["req.parser.1"]
        })
        .to_string(),
    )?;
    repo.write(
        ".cairn/requirement-registry.json",
        &json!({
            "registry_blake3": reg_hash,
            "requirements": [{"requirement_id": "req.parser.1"}]
        })
        .to_string(),
    )?;
    repo.write(
        ".cairn/trace-index.json",
        &json!({
            "requirement_registry_blake3": reg_hash,
            "links": [{"requirement_id": "req.parser.1", "source_path": "src/p.rs"}]
        })
        .to_string(),
    )?;

    // Run `cairn annotate probe --change demo`:
    let probe = json_ok(&repo.run(&["annotate", "probe", "--change", "demo", "--root", &root])?)?;
    // Only src/p.rs is in scope, NOT src/p.rs.old:
    assert_eq!(probe["counts"]["open_blockers"], 1);
    assert_eq!(probe["counts"]["drifted_blockers"], 1);
    assert_eq!(probe["findings"][0]["subject"], "src/p.rs");

    // Opt into `required` annotation_drift in policy and run `cairn probe run` vs `cairn annotate probe-receipt`:
    let mut policy: Value = serde_json::from_str(&fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../cairn-policy/generated/cairn-policy.json"),
    )?)?;
    policy["annotation_drift"] = json!({
        "version": 1,
        "default_mode": "required",
        "default_block_on": ["drifted_blocker"]
    });
    let policy_name = policy["name"].as_str().unwrap().to_string();
    let _ = policy_name;
    repo.write(
        "custom-policy.json",
        &serde_json::to_string_pretty(&policy)?,
    )?;
    let policy_flag = repo
        .0
        .join("custom-policy.json")
        .to_string_lossy()
        .to_string();

    repo.write(
        "probes/drift.json",
        &json!({
            "schema": "cairn.probe.v1",
            "id": "drift-check",
            "requirements": ["req.parser.1"],
            "coverage_class": "positive",
            "command": {
                "identity": "cairn.annotation-drift.v1",
                "argv": ["annotate", "probe", "--change", "demo"]
            },
            "assertions": [
                {"id": "drift-passed", "path": "passed", "equals": true},
                {"id": "no-drifted-blockers", "path": "counts.drifted_blockers", "equals": 0}
            ],
            "annotation_drift": {
                "change": "demo"
            }
        })
        .to_string(),
    )?;

    // Fails while drifted blocker is open, and emits receipt with evaluated assertions:
    let run_fail = repo.run(&[
        "probe",
        "run",
        "--root",
        &root,
        "--policy",
        &policy_flag,
        "--probe-file",
        "probes/drift.json",
        "--out",
        "probes/drift.receipt.json",
    ])?;
    assert!(!run_fail.status.success());
    let fail_receipt: Value =
        serde_json::from_slice(&fs::read(repo.0.join("probes/drift.receipt.json"))?)?;
    assert_eq!(fail_receipt["verdict"], "FAIL");
    assert_eq!(fail_receipt["assertions"][0]["id"], "drift-passed");
    assert_eq!(fail_receipt["assertions"][0]["passed"], false);
    assert_eq!(fail_receipt["assertions"][1]["id"], "no-drifted-blockers");
    assert_eq!(fail_receipt["assertions"][1]["passed"], false);

    // Readiness sees blocked tasks stage:
    let blocked_readiness = json_ok(&repo.run(&[
        "readiness",
        "demo",
        "--root",
        &root,
        "--policy",
        &policy_flag,
    ])?)?;
    assert_eq!(blocked_readiness["stages"][3]["state"], "blocked");
    Ok(())
}

#[test]
fn workflow_profile_override_enforced_in_readiness_and_mutation_preflight(
) -> Result<(), Box<dyn Error>> {
    let repo = TempRepo::new("cairn-ann-profile-override")?;
    let fixture_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/archive-ready");
    fn copy_dir(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let dst_p = dst.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_dir(&entry.path(), &dst_p)?;
            } else {
                fs::copy(entry.path(), &dst_p)?;
            }
        }
        Ok(())
    }
    copy_dir(&fixture_src, &repo.0)?;
    let root = repo.0.to_string_lossy().to_string();

    // Change uses workflow profile `spec-driven` (differs from policy.name = `cairn-default`):
    repo.write(
        ".cairn/changes/ready/metadata.json",
        &json!({
            "workflow_profile": {"id": "spec-driven", "version": 1, "source": "change_create"}
        })
        .to_string(),
    )?;

    let reg_hash = "a".repeat(64);
    repo.write(
        ".cairn/changes/ready/footprint.json",
        &json!({"changed_requirements": ["demo.ready"]}).to_string(),
    )?;
    repo.write(
        ".cairn/requirement-registry.json",
        &json!({
            "registry_blake3": reg_hash,
            "rows": [{"requirement_id": "demo.ready"}]
        })
        .to_string(),
    )?;
    repo.write(
        ".cairn/trace-index.json",
        &json!({
            "requirement_registry_blake3": reg_hash,
            "links": [{"requirement_id": "demo.ready", "source_path": "src/ready.rs"}]
        })
        .to_string(),
    )?;

    repo.write("src/ready.rs", "pub fn ready() {}\n")?;
    let _ = json_ok(&repo.run(&[
        "annotate",
        "record",
        "blocker",
        "src/ready.rs:1",
        "Blocking issue on profile override",
        "--root",
        &root,
        "--issuer",
        "rev",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T00:00:00Z",
    ])?)?;

    // Default mode is `off`, while profile override `spec-driven` sets mode to `required`:
    let mut policy: Value = serde_json::from_str(&fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../cairn-policy/generated/cairn-policy.json"),
    )?)?;
    assert_ne!(policy["name"].as_str(), Some("spec-driven"));
    policy["annotation_drift"] = json!({
        "version": 1,
        "default_mode": "off",
        "profiles": {
            "spec-driven": {
                "mode": "required",
                "block_on": ["open_blocker"]
            }
        }
    });
    repo.write(
        "override-policy.json",
        &serde_json::to_string_pretty(&policy)?,
    )?;
    let policy_flag = repo
        .0
        .join("override-policy.json")
        .to_string_lossy()
        .to_string();

    let readiness = json_ok(&repo.run(&[
        "readiness",
        "ready",
        "--root",
        &root,
        "--policy",
        &policy_flag,
    ])?)?;
    assert_eq!(readiness["stages"][3]["state"], "blocked", "{readiness:#}");

    let sync =
        json_ok(&repo.run(&["sync", "ready", "--root", &root, "--policy", &policy_flag])?)?;
    assert_eq!(sync["blocked"], true, "{sync:#}");
    assert!(
        sync["reasons"].as_array().unwrap().iter().any(|r| r
            .as_str()
            .unwrap_or_default()
            .contains("annotation_drift.blocked")),
        "{sync:#}"
    );

    let archive = json_ok(&repo.run(&[
        "archive",
        "ready",
        "--root",
        &root,
        "--policy",
        &policy_flag,
    ])?)?;
    assert_eq!(archive["blocked"], true, "{archive:#}");
    assert!(
        archive["reasons"].as_array().unwrap().iter().any(|r| r
            .as_str()
            .unwrap_or_default()
            .contains("annotation_drift.blocked")),
        "{archive:#}"
    );
    Ok(())
}

#[test]
fn scope_validation_exported_registry_custom_logs_and_probe_assertions_e2e(
) -> Result<(), Box<dyn Error>> {
    let repo = TempRepo::new("cairn-ann-wave1-fixes")?;
    let fixture_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    fn copy_dir(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let dst_p = dst.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_dir(&entry.path(), &dst_p)?;
            } else {
                fs::copy(entry.path(), &dst_p)?;
            }
        }
        Ok(())
    }
    copy_dir(&fixture_src, &repo.0)?;
    let root = repo.0.to_string_lossy().to_string();
    repo.write("src/p.rs", "fn parse() {}\n")?;
    let policy_src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../cairn-policy/generated/cairn-policy.json");
    let mut policy: Value = serde_json::from_str(&fs::read_to_string(&policy_src)?)?;

    // 1. Real exported requirement-registry (`rows` schema) ingestion:
    repo.write("policy.json", &serde_json::to_string_pretty(&policy)?)?;
    let _ = json_ok(
        &repo.run(&[
            "requirement-registry",
            "export",
            "--root",
            &root,
            "--repository-id",
            "test-repo",
            "--revision-kind",
            "opaque",
            "--revision",
            "rev-1",
            "--policy",
            "policy.json",
            "--out",
            &repo
                .0
                .join(".cairn/requirement-registry.json")
                .to_string_lossy(),
        ])?,
    )?;
    let exported_reg: Value =
        serde_json::from_slice(&fs::read(repo.0.join(".cairn/requirement-registry.json"))?)?;
    let exported_req_id = exported_reg["rows"][0]["requirement_id"]
        .as_str()
        .unwrap()
        .to_string();
    let exported_reg_hash = exported_reg["registry_blake3"]
        .as_str()
        .unwrap()
        .to_string();

    // Missing footprint fields fail closed (must NOT yield empty selection):
    repo.write(".cairn/changes/demo/footprint.json", "{}")?;
    repo.write(
        ".cairn/trace-index.json",
        &json!({
            "requirement_registry_blake3": exported_reg_hash,
            "links": [{"requirement_id": exported_req_id, "source_path": "src/p.rs"}]
        })
        .to_string(),
    )?;
    let bad_fp = repo.run(&["annotate", "probe", "--change", "demo", "--root", &root])?;
    assert!(!bad_fp.status.success());

    // Missing freshness hash in trace-index.json fails closed:
    repo.write(
        ".cairn/changes/demo/footprint.json",
        &json!({"changed_requirements": [exported_req_id]}).to_string(),
    )?;
    repo.write(
        ".cairn/trace-index.json",
        &json!({
            "links": [{"requirement_id": exported_req_id, "source_path": "src/p.rs"}]
        })
        .to_string(),
    )?;
    let missing_hash = repo.run(&["annotate", "probe", "--change", "demo", "--root", &root])?;
    assert!(!missing_hash.status.success());

    // Restore valid trace-index.json with matching freshness hash:
    repo.write(
        ".cairn/trace-index.json",
        &json!({
            "requirement_registry_blake3": exported_reg_hash,
            "links": [{"requirement_id": exported_req_id, "source_path": "src/p.rs"}]
        })
        .to_string(),
    )?;

    // 2. Custom --log destination blocker visibility:
    let custom_rec = json_ok(&repo.run(&[
        "annotate",
        "record",
        "blocker",
        "src/p.rs:1",
        "Blocker in custom log",
        "--log",
        "custom/team.qual",
        "--root",
        &root,
        "--issuer",
        "rev",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T00:00:00Z",
    ])?)?;
    let blocker_id = custom_rec["ids"][0].as_str().unwrap().to_string();

    let review_subj = json_ok(&repo.run(&[
        "annotate",
        "review",
        "--subject",
        "src/p.rs",
        "--root",
        &root,
    ])?)?;
    assert_eq!(review_subj["rows"].as_array().unwrap().len(), 1);

    let probe_custom =
        json_ok(&repo.run(&["annotate", "probe", "--change", "demo", "--root", &root])?)?;
    assert_eq!(probe_custom["counts"]["open_blockers"], 1);
    assert_eq!(probe_custom["findings"][0]["metabox_id"], blocker_id);

    // 3. Drift probe evaluates declared assertions (advisory mode + failed assertion still fails):
    policy["annotation_drift"] = json!({
        "version": 1,
        "default_mode": "advisory",
        "logs": ["custom/team.qual"]
    });
    repo.write(
        "advisory-policy.json",
        &serde_json::to_string_pretty(&policy)?,
    )?;
    let adv_policy_flag = repo
        .0
        .join("advisory-policy.json")
        .to_string_lossy()
        .to_string();

    repo.write(
        "probes/adv-drift.json",
        &json!({
            "schema": "cairn.probe.v1",
            "id": "adv-drift-check",
            "requirements": [exported_req_id],
            "coverage_class": "positive",
            "command": {
                "identity": "cairn.annotation-drift.v1",
                "argv": ["annotate", "probe", "--change", "demo"]
            },
            "assertions": [
                {"id": "proj-passed", "path": "passed", "equals": true},
                {"id": "no-open-blockers", "path": "counts.open_blockers", "equals": 0}
            ],
            "annotation_drift": {
                "change": "demo"
            }
        })
        .to_string(),
    )?;

    // In advisory mode, `projection.passed` is true, yet `no-open-blockers` is false -> MUST FAIL:
    let adv_fail = repo.run(&[
        "probe",
        "run",
        "--root",
        &root,
        "--policy",
        &adv_policy_flag,
        "--probe-file",
        "probes/adv-drift.json",
        "--out",
        "probes/adv-drift.receipt.json",
    ])?;
    assert!(!adv_fail.status.success());
    let adv_receipt: Value =
        serde_json::from_slice(&fs::read(repo.0.join("probes/adv-drift.receipt.json"))?)?;
    assert_eq!(adv_receipt["valid"], false);
    assert_eq!(adv_receipt["assertions"][0]["id"], "proj-passed");
    assert_eq!(adv_receipt["assertions"][0]["passed"], true);
    assert_eq!(adv_receipt["assertions"][1]["id"], "no-open-blockers");
    assert_eq!(adv_receipt["assertions"][1]["passed"], false);

    // Resolve blocker and verify multi-assertion probe passes + `cairn probe validate` accepts it:
    let _ = json_ok(&repo.run(&[
        "annotate",
        "resolve",
        &blocker_id,
        "--reason",
        "obsolete",
        "--log",
        "custom/team.qual",
        "--root",
        &root,
        "--issuer",
        "rev",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T00:01:00Z",
    ])?)?;
    let adv_pass = json_ok(&repo.run(&[
        "probe",
        "run",
        "--root",
        &root,
        "--policy",
        &adv_policy_flag,
        "--probe-file",
        "probes/adv-drift.json",
        "--out",
        "probes/adv-drift.receipt.json",
    ])?)?;
    assert_eq!(adv_pass["valid"], true);
    assert_eq!(adv_pass["assertions"][1]["passed"], true);

    let validated = json_ok(&repo.run(&[
        "probe",
        "validate",
        "--root",
        &root,
        "--policy",
        &adv_policy_flag,
        "--probe-file",
        "probes/adv-drift.json",
        "--receipt",
        "probes/adv-drift.receipt.json",
    ])?)?;
    assert_eq!(validated["valid"], true);

    // 4. Tampered assertion operator/target/expected in saved receipt fails closed in `probe validate`:
    let original_receipt = fs::read(repo.0.join("probes/adv-drift.receipt.json"))?;
    for mutate in [
        Box::new(|r: &mut Value| {
            r["assertions"][0]["operator"] = json!("contains");
        }) as Box<dyn FnOnce(&mut Value)>,
        Box::new(|r: &mut Value| {
            r["assertions"][0]["path"] = json!("other");
        }),
        Box::new(|r: &mut Value| {
            r["assertions"][0]["expected"] = json!(false);
        }),
        Box::new(|r: &mut Value| {
            r["assertions"][0]
                .as_object_mut()
                .unwrap()
                .remove("expected");
        }),
    ] {
        let mut r: Value = serde_json::from_slice(&original_receipt)?;
        mutate(&mut r);
        r["receipt_hash"] = json!(cairn_core::probe_receipt_hash(&r));
        fs::write(
            repo.0.join("probes/adv-drift.receipt.json"),
            serde_json::to_vec_pretty(&r)?,
        )?;
        let bad_val = json_ok(&repo.run(&[
            "probe",
            "validate",
            "--root",
            &root,
            "--policy",
            &adv_policy_flag,
            "--probe-file",
            "probes/adv-drift.json",
            "--receipt",
            "probes/adv-drift.receipt.json",
        ])?)?;
        assert_eq!(bad_val["valid"], false, "{bad_val:#}");
    }
    Ok(())
}

#[test]
fn tampered_registry_malformed_custom_log_and_unrelated_symlink_scoping(
) -> Result<(), Box<dyn Error>> {
    fn copy_dir(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let dst_p = dst.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_dir(&entry.path(), &dst_p)?;
            } else {
                fs::copy(entry.path(), &dst_p)?;
            }
        }
        Ok(())
    }

    let repo = TempRepo::new("cairn-ann-fix2-scope")?;
    let fixture_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    copy_dir(&fixture_src, &repo.0)?;
    let root = repo.0.to_string_lossy().to_string();
    repo.write("src/p.rs", "fn parse() {}\n")?;
    let policy_src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../cairn-policy/generated/cairn-policy.json");
    let mut policy: Value = serde_json::from_str(&fs::read_to_string(&policy_src)?)?;
    repo.write("policy.json", &serde_json::to_string_pretty(&policy)?)?;

    // Export real ContentBoundRequirementRegistry:
    let _ = json_ok(
        &repo.run(&[
            "requirement-registry",
            "export",
            "--root",
            &root,
            "--repository-id",
            "test-repo",
            "--revision-kind",
            "opaque",
            "--revision",
            "rev-1",
            "--policy",
            "policy.json",
            "--out",
            &repo
                .0
                .join(".cairn/requirement-registry.json")
                .to_string_lossy(),
        ])?,
    )?;
    let exported_reg: Value =
        serde_json::from_slice(&fs::read(repo.0.join(".cairn/requirement-registry.json"))?)?;
    let req_id = exported_reg["rows"][0]["requirement_id"]
        .as_str()
        .unwrap()
        .to_string();
    let reg_hash = exported_reg["registry_blake3"]
        .as_str()
        .unwrap()
        .to_string();

    repo.write(
        ".cairn/changes/demo/footprint.json",
        &json!({"changed_requirements": [req_id]}).to_string(),
    )?;
    repo.write(
        ".cairn/trace-index.json",
        &json!({
            "requirement_registry_blake3": reg_hash,
            "links": [{"requirement_id": req_id, "source_path": "src/p.rs"}]
        })
        .to_string(),
    )?;

    // 1. Tampered ContentBoundRequirementRegistry row digest MUST be rejected:
    let mut tampered_reg = exported_reg.clone();
    tampered_reg["rows"][0]["requirement_body_blake3"] = json!("b".repeat(64));
    repo.write(
        ".cairn/requirement-registry.json",
        &serde_json::to_string_pretty(&tampered_reg)?,
    )?;
    let tampered_probe = repo.run(&["annotate", "probe", "--change", "demo", "--root", &root])?;
    assert!(
        !tampered_probe.status.success(),
        "tampered registry row must fail closed"
    );

    // Restore valid registry:
    repo.write(
        ".cairn/requirement-registry.json",
        &serde_json::to_string_pretty(&exported_reg)?,
    )?;

    // 2. Unrelated out-of-scope non-.qual symlink MUST NOT abort a valid change-scoped probe,
    //    while a discovered `.qual` symlink MUST fail closed so in-scope blockers cannot vanish:
    #[cfg(unix)]
    {
        fs::create_dir_all(repo.0.join("unrelated"))?;
        repo.write("unrelated/target.txt", "unrelated\n")?;
        std::os::unix::fs::symlink(
            repo.0.join("unrelated/target.txt"),
            repo.0.join("unrelated/dangling-or-external-link"),
        )?;
    }
    let scoped_ok =
        json_ok(&repo.run(&["annotate", "probe", "--change", "demo", "--root", &root])?)?;
    assert_eq!(scoped_ok["passed"], true);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            repo.0.join("unrelated/target.txt"),
            repo.0.join("unrelated/other.qual"),
        )?;
        let qual_symlink_probe =
            repo.run(&["annotate", "probe", "--change", "demo", "--root", &root])?;
        assert!(
            !qual_symlink_probe.status.success(),
            "discovered .qual symlink must fail closed"
        );
        fs::remove_file(repo.0.join("unrelated/other.qual"))?;
    }

    // 3. Configured custom log (`annotation_drift.logs` or `--log`) that is malformed or symlinked MUST fail closed:
    repo.write("custom/broken.qual", "{not-valid-metabox\n")?;
    let malformed_cli_log = repo.run(&[
        "annotate",
        "probe",
        "--change",
        "demo",
        "--log",
        "custom/broken.qual",
        "--root",
        &root,
    ])?;
    assert!(
        !malformed_cli_log.status.success(),
        "malformed --log must fail closed"
    );

    policy["annotation_drift"] = json!({
        "version": 1,
        "default_mode": "required",
        "default_block_on": ["open_blocker"],
        "logs": ["custom/broken.qual"]
    });
    repo.write(
        "bad-log-policy.json",
        &serde_json::to_string_pretty(&policy)?,
    )?;
    let bad_log_policy_flag = repo
        .0
        .join("bad-log-policy.json")
        .to_string_lossy()
        .to_string();
    let malformed_cfg_log = repo.run(&[
        "annotate",
        "probe",
        "--change",
        "demo",
        "--policy",
        &bad_log_policy_flag,
        "--root",
        &root,
    ])?;
    assert!(
        !malformed_cfg_log.status.success(),
        "malformed annotation_drift.logs must fail closed"
    );

    #[cfg(unix)]
    {
        repo.write("outside.qual", "")?;
        std::os::unix::fs::symlink(
            repo.0.join("outside.qual"),
            repo.0.join("custom/symlink.qual"),
        )?;
        policy["annotation_drift"] = json!({
            "version": 1,
            "default_mode": "required",
            "default_block_on": ["open_blocker"],
            "logs": ["custom/symlink.qual"]
        });
        repo.write(
            "symlink-log-policy.json",
            &serde_json::to_string_pretty(&policy)?,
        )?;
        let symlink_policy_flag = repo
            .0
            .join("symlink-log-policy.json")
            .to_string_lossy()
            .to_string();
        let symlink_cfg_log = repo.run(&[
            "annotate",
            "probe",
            "--change",
            "demo",
            "--policy",
            &symlink_policy_flag,
            "--root",
            &root,
        ])?;
        assert!(
            !symlink_cfg_log.status.success(),
            "symlinked annotation_drift.logs must fail closed"
        );
    }

    Ok(())
}

#[test]
fn drift_readiness_receipt_hash_assertion_binding_and_workflow_profile_parity(
) -> Result<(), Box<dyn Error>> {
    fn copy_dir(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let dst_p = dst.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_dir(&entry.path(), &dst_p)?;
            } else {
                fs::copy(entry.path(), &dst_p)?;
            }
        }
        Ok(())
    }

    let repo = TempRepo::new("cairn-ann-fix2-parity")?;
    let fixture_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/archive-ready");
    copy_dir(&fixture_src, &repo.0)?;
    let root = repo.0.to_string_lossy().to_string();

    // Change uses workflow profile `spec-driven` while policy default_mode is `off`:
    repo.write(
        ".cairn/changes/ready/metadata.json",
        &json!({
            "workflow_profile": {"id": "spec-driven", "version": 1, "source": "change_create"}
        })
        .to_string(),
    )?;
    let reg_hash = "a".repeat(64);
    repo.write(
        ".cairn/changes/ready/footprint.json",
        &json!({"changed_requirements": ["demo.ready"]}).to_string(),
    )?;
    repo.write(
        ".cairn/requirement-registry.json",
        &json!({
            "registry_blake3": reg_hash,
            "rows": [{"requirement_id": "demo.ready"}]
        })
        .to_string(),
    )?;
    repo.write(
        ".cairn/trace-index.json",
        &json!({
            "requirement_registry_blake3": reg_hash,
            "links": [{"requirement_id": "demo.ready", "source_path": "src/ready.rs"}]
        })
        .to_string(),
    )?;
    repo.write("src/ready.rs", "pub fn ready() {}\n")?;

    let mut policy: Value = serde_json::from_str(&fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../cairn-policy/generated/cairn-policy.json"),
    )?)?;
    policy["annotation_drift"] = json!({
        "version": 1,
        "default_mode": "off",
        "profiles": {
            "spec-driven": {
                "mode": "required",
                "block_on": ["open_blocker"]
            }
        }
    });
    repo.write(
        "override-policy.json",
        &serde_json::to_string_pretty(&policy)?,
    )?;
    let policy_flag = repo
        .0
        .join("override-policy.json")
        .to_string_lossy()
        .to_string();

    // Probe declaration intentionally OMITS `annotation_drift.profile`:
    let decl = json!({
        "schema": "cairn.probe.v1",
        "id": "drift-ready",
        "requirements": ["demo.ready"],
        "coverage_class": "positive",
        "command": {
            "identity": "cairn.annotation-drift.v1",
            "argv": ["annotate", "probe", "--change", "ready"]
        },
        "assertions": [
            {"id": "proj-passed", "path": "passed", "equals": true},
            {"id": "no-open-blockers", "path": "counts.open_blockers", "equals": 0}
        ],
        "annotation_drift": {
            "change": "ready"
        }
    });
    repo.write(
        "probes/annotation-drift.json",
        &serde_json::to_string_pretty(&decl)?,
    )?;

    // Open blocker exists -> producer without explicit `profile` MUST resolve `spec-driven` (required) and FAIL!
    let rec = json_ok(&repo.run(&[
        "annotate",
        "record",
        "blocker",
        "src/ready.rs:1",
        "Blocker under spec-driven profile",
        "--root",
        &root,
        "--issuer",
        "rev",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T00:00:00Z",
    ])?)?;
    let blocker_id = rec["ids"][0].as_str().unwrap().to_string();

    let blocked_run = repo.run(&[
        "probe",
        "run",
        "--root",
        &root,
        "--policy",
        &policy_flag,
        "--probe-file",
        "probes/annotation-drift.json",
        "--out",
        "probes/annotation-drift.receipt.json",
    ])?;
    assert!(
        !blocked_run.status.success(),
        "producer must resolve change profile `spec-driven` and fail when blocker is open"
    );
    let blocked_receipt: Value = serde_json::from_slice(&fs::read(
        repo.0.join("probes/annotation-drift.receipt.json"),
    )?)?;
    assert_eq!(blocked_receipt["valid"], false);
    assert_eq!(blocked_receipt["annotation_drift"]["mode"], "required");

    // Resolve blocker -> producer emits PASS receipt that readiness accepts:
    let _ = json_ok(&repo.run(&[
        "annotate",
        "resolve",
        &blocker_id,
        "--reason",
        "fixed",
        "--log",
        "src/ready.rs.qual",
        "--root",
        &root,
        "--issuer",
        "rev",
        "--issuer-type",
        "human",
        "--created-at",
        "2026-12-01T00:01:00Z",
    ])?)?;

    let pass_run = json_ok(&repo.run(&[
        "probe",
        "run",
        "--root",
        &root,
        "--policy",
        &policy_flag,
        "--probe-file",
        "probes/annotation-drift.json",
        "--out",
        "probes/annotation-drift.receipt.json",
    ])?)?;
    assert_eq!(pass_run["valid"], true);
    assert_eq!(pass_run["annotation_drift"]["mode"], "required");

    let ready_pass = json_ok(&repo.run(&[
        "readiness",
        "ready",
        "--root",
        &root,
        "--policy",
        &policy_flag,
    ])?)?;
    assert_eq!(ready_pass["stages"][3]["state"], "ready", "{ready_pass:#}");

    // Tampered receipt_hash in saved drift receipt MUST fail closed in direct drift readiness:
    let saved_receipt_bytes = fs::read(repo.0.join("probes/annotation-drift.receipt.json"))?;
    let mut bad_hash_receipt: Value = serde_json::from_slice(&saved_receipt_bytes)?;
    bad_hash_receipt["receipt_hash"] = json!("0".repeat(64));
    repo.write(
        "probes/annotation-drift.receipt.json",
        &serde_json::to_string_pretty(&bad_hash_receipt)?,
    )?;
    let ready_bad_hash = json_ok(&repo.run(&[
        "readiness",
        "ready",
        "--root",
        &root,
        "--policy",
        &policy_flag,
    ])?)?;
    assert_eq!(
        ready_bad_hash["stages"][3]["state"], "blocked",
        "{ready_bad_hash:#}"
    );
    assert_eq!(
        ready_bad_hash["stages"][3]["decision"]["annotation_drift"]["status"],
        "blocked"
    );
    assert!(
        ready_bad_hash["stages"][3]["decision"]["annotation_drift"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|msg| msg
                .as_str()
                .unwrap_or_default()
                .contains("probe.receipt.hash_mismatch")),
        "{ready_bad_hash:#}"
    );

    // Restore valid PASS receipt, then perform assertion-only edit on declaration -> MUST invalidate PASS in readiness:
    fs::write(
        repo.0.join("probes/annotation-drift.receipt.json"),
        &saved_receipt_bytes,
    )?;
    let mut edited_decl = decl;
    edited_decl["assertions"] = json!([
        {"id": "proj-passed", "path": "passed", "equals": true},
        {"id": "no-open-blockers", "path": "counts.open_blockers", "equals": 1}
    ]);
    repo.write(
        "probes/annotation-drift.json",
        &serde_json::to_string_pretty(&edited_decl)?,
    )?;
    let ready_edited_decl = json_ok(&repo.run(&[
        "readiness",
        "ready",
        "--root",
        &root,
        "--policy",
        &policy_flag,
    ])?)?;
    assert_eq!(
        ready_edited_decl["stages"][3]["state"], "blocked",
        "{ready_edited_decl:#}"
    );
    assert_eq!(
        ready_edited_decl["stages"][3]["decision"]["annotation_drift"]["status"],
        "stale"
    );
    assert_eq!(
        ready_edited_decl["stages"][3]["decision"]["annotation_drift"]["stale"],
        true
    );
    assert!(
        ready_edited_decl["stages"][3]["decision"]["annotation_drift"]["causes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["code"] == "annotation_drift.receipt.stale"),
        "{ready_edited_decl:#}"
    );

    Ok(())
}
