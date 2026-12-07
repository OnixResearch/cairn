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
        Ok(Self(path))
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
            "coverage_class": "annotation_drift",
            "command": {
                "identity": "cairn.annotation-drift.v1",
                "argv": ["annotate", "probe", "--change", "demo"]
            },
            "annotation_drift": {
                "change": "demo"
            }
        })
        .to_string(),
    )?;

    // Fails while drifted blocker is open:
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
