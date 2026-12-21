use std::{error::Error, fs, path::Path, process::Command};

use serde_json::{json, Value};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

use std::path::PathBuf;

fn cairn() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cairn"));
    cmd.current_dir(repo_root());
    cmd
}

fn temp_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cairn-active-loop-{label}-{}-{n}",
        std::process::id()
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn run_git(dir: &Path, args: &[&str]) -> Result<(), Box<dyn Error>> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Cairn Test")
        .env("GIT_AUTHOR_EMAIL", "test@cairn.local")
        .env("GIT_COMMITTER_NAME", "Cairn Test")
        .env("GIT_COMMITTER_EMAIL", "test@cairn.local")
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(())
}

fn init_cairn_git_repo(work: &Path) -> Result<(), Box<dyn Error>> {
    let init = cairn().args(["init", "--root"]).arg(work).output()?;
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    fs::create_dir_all(work.join(".cairn/specs/demo"))?;
    fs::write(
        work.join(".cairn/specs/demo/spec.md"),
        "# Demo Spec\n\n## Purpose\nDemo.\n\n## Requirements\n\n### Requirement: Active Check\nr[demo.active]\nThe system MUST project git diffs.\n\n#### Scenario: Projected\nr[demo.active.ok]\n- GIVEN a git diff\n- WHEN checked\n- THEN impacted requirements are reported\n",
    )?;
    fs::create_dir_all(work.join("crates/demo-core/src"))?;
    fs::write(
        work.join("crates/demo-core/src/lib.rs"),
        concat!(
            "// r[im",
            "pl demo.active]\npub fn alpha() -> u32 {\n    1\n}\n"
        ),
    )?;

    run_git(work, &["init", "-q"])?;
    run_git(work, &["add", "."])?;
    run_git(work, &["commit", "-q", "-m", "initial"])?;
    Ok(())
}

#[test]
fn check_git_diff_projects_requirements_drifted_annotations_and_blocks_flag_injection(
) -> Result<(), Box<dyn Error>> {
    let work = temp_dir("git-diff")?;
    init_cairn_git_repo(&work)?;

    // Create a change with footprint + probe
    let change_dir = work.join(".cairn/changes/active-change");
    fs::create_dir_all(change_dir.join("specs/demo"))?;
    fs::create_dir_all(change_dir.join("probes"))?;
    fs::write(
        change_dir.join("proposal.md"),
        "## Why\nAdd active check.\nFootprint: crates/demo-core\n",
    )?;
    fs::write(change_dir.join("design.md"), "## Context\nDesign.\n")?;
    fs::write(change_dir.join("tasks.md"), "- [ ] [task:impl] Implement\n")?;
    fs::write(
        change_dir.join("specs/demo/spec.md"),
        "## ADDED Requirements\n\n### Requirement: Active\nr[demo.active]\nMust project.\n",
    )?;
    fs::write(
        change_dir.join("probes/smoke.json"),
        json!({
            "schema": "cairn.probe.v1",
            "id": "demo-smoke",
            "requirements": ["demo.active"],
            "coverage_class": "integration",
            "command": {
                "identity": "cargo-test-demo",
                "argv": ["cargo", "test", "-p", "demo-core"]
            },
            "assertions": []
        })
        .to_string(),
    )?;

    // Record an ambient annotation against lines 2..=4 of crates/demo-core/src/lib.rs
    let ann = cairn()
        .args([
            "annotate",
            "record",
            "blocker",
            "crates/demo-core/src/lib.rs:2-4",
            "Verify return constant",
            "--root",
        ])
        .arg(&work)
        .args(["--issuer", "reviewer", "--issuer-type", "human"])
        .output()?;
    assert!(
        ann.status.success(),
        "{}",
        String::from_utf8_lossy(&ann.stderr)
    );

    // Commit baseline, then edit crates/demo-core/src/lib.rs and an out-of-footprint doc
    run_git(&work, &["add", "."])?;
    run_git(&work, &["commit", "-q", "-m", "add change and annotation"])?;

    fs::write(
        work.join("crates/demo-core/src/lib.rs"),
        concat!(
            "// r[im",
            "pl demo.active]\npub fn alpha() -> u32 {\n    42\n}\n"
        ),
    )?;
    fs::create_dir_all(work.join("docs"))?;
    fs::write(work.join("docs/notes.md"), "Out of footprint note.\n")?;
    run_git(&work, &["add", "."])?;
    run_git(&work, &["commit", "-q", "-m", "modify lib and docs"])?;

    // Run `cairn check active-change --git-diff HEAD~1..HEAD`
    let out = cairn()
        .args([
            "check",
            "active-change",
            "--git-diff",
            "HEAD~1..HEAD",
            "--root",
        ])
        .arg(&work)
        .output()?;
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(val["zero_write"], true);

    let impact = &val["git_diff_impact"];
    assert_eq!(impact["schema_version"], "cairn.git-diff-impact.v1");
    assert_eq!(impact["diff_range"], "HEAD~1..HEAD");
    assert_eq!(
        impact["impacted_requirements"][0]["requirement_id"],
        "demo.active"
    );
    assert_eq!(
        impact["stale_or_drifted_annotations"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(
        impact["stale_or_drifted_annotations"][0]["freshness"],
        "drifted"
    );
    assert_eq!(impact["out_of_footprint_paths"], json!(["docs/notes.md"]));
    let affected_ids: Vec<&str> = impact["affected_checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["check_id"].as_str())
        .collect();
    assert!(affected_ids.contains(&"demo-smoke"));
    assert!(affected_ids.contains(&"cairn-validate"));

    // Flag-injection attempts MUST be rejected
    for bad in ["-p", "--output=/tmp/evil", "--git-diff=--exec=sh"] {
        let mut args = vec!["check", "active-change"];
        if bad.starts_with("--git-diff=") {
            args.push(bad);
        } else {
            args.push("--git-diff");
            args.push(bad);
        }
        let rejected = cairn().args(&args).arg("--root").arg(&work).output()?;
        assert!(
            !rejected.status.success(),
            "flag injection `{bad}` must be rejected"
        );
    }

    fs::remove_dir_all(&work)?;
    Ok(())
}

#[test]
fn workflow_lattice_dag_previews_executes_safely_and_evaluates_with_nickel(
) -> Result<(), Box<dyn Error>> {
    let work = temp_dir("lattice-dag")?;
    init_cairn_git_repo(&work)?;

    let change_dir = work.join(".cairn/changes/dag-change");
    fs::create_dir_all(change_dir.join("probes"))?;
    fs::write(
        change_dir.join("proposal.md"),
        "## Why\nDAG test.\nFootprint: crates/demo-core\n",
    )?;
    fs::write(change_dir.join("design.md"), "## Context\nDesign.\n")?;
    fs::write(
        change_dir.join("tasks.md"),
        "- [ ] [parallel] [task:core] Implement core\n- [x] [task:docs] Write docs\n",
    )?;
    fs::write(
        change_dir.join("metadata.json"),
        r#"{"include_octet":true,"crates":["demo-core"]}"#,
    )?;
    fs::write(
        change_dir.join("probes/smoke.json"),
        json!({
            "schema": "cairn.probe.v1",
            "id": "smoke",
            "requirements": ["demo.active"],
            "coverage_class": "unit",
            "command": {
                "identity": "smoke",
                "argv": ["cairn", "validate", "--root", "."]
            },
            "assertions": []
        })
        .to_string(),
    )?;

    // 1. Preview only (zero-write)
    let preview = cairn()
        .args(["workflow", "lattice-dag", "dag-change", "--root"])
        .arg(&work)
        .output()?;
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let p_val: Value = serde_json::from_slice(&preview.stdout)?;
    assert_eq!(p_val["dry_run"], true);
    assert_eq!(p_val["mutated"], false);
    assert!(!work
        .join(".cairn/changes/dag-change/verification.lattice.ncl")
        .exists());
    let ncl = p_val["ncl"].as_str().expect("ncl string");
    assert!(ncl.contains("merge_policy = \"all\""));
    assert!(ncl.contains("kind = \"condition\""));
    assert!(ncl.contains("cargo test -p demo-core"));
    assert!(ncl.contains("cargo octet --workspace --all-targets"));

    // 2. Execute atomic write to explicit relative --out
    let out_rel = "out/dag.ncl";
    let exec = cairn()
        .args(["workflow", "lattice-dag", "dag-change", "--root"])
        .arg(&work)
        .args(["--out", out_rel, "--execute"])
        .output()?;
    assert!(
        exec.status.success(),
        "{}",
        String::from_utf8_lossy(&exec.stderr)
    );
    let e_val: Value = serde_json::from_slice(&exec.stdout)?;
    assert_eq!(e_val["dry_run"], false);
    assert_eq!(e_val["mutated"], true);
    assert_eq!(e_val["ncl_blake3"], p_val["ncl_blake3"]);

    let written_path = work.join(out_rel);
    assert!(written_path.is_file());
    assert_eq!(fs::read_to_string(&written_path)?, ncl);

    // 3. Reject path traversal and symlink destination
    let traversal = cairn()
        .args(["workflow", "lattice-dag", "dag-change", "--root"])
        .arg(&work)
        .args(["--out", "../escape.ncl", "--execute"])
        .output()?;
    assert!(!traversal.status.success());

    #[cfg(unix)]
    {
        let real_target = work.join("real.ncl");
        fs::write(&real_target, "original")?;
        let symlink_out = work.join("symlink.ncl");
        std::os::unix::fs::symlink(&real_target, &symlink_out)?;
        let sym_res = cairn()
            .args(["workflow", "lattice-dag", "dag-change", "--root"])
            .arg(&work)
            .args(["--out", "symlink.ncl", "--execute"])
            .output()?;
        assert!(!sym_res.status.success());
        assert_eq!(fs::read_to_string(&real_target)?, "original");
    }

    // 4. Evaluate generated .ncl with `nickel export --format json` when nickel is on PATH
    if let Ok(nickel_out) = Command::new("nickel")
        .args(["export", "--format", "json"])
        .arg(&written_path)
        .output()
    {
        assert!(
            nickel_out.status.success(),
            "nickel export failed: {}",
            String::from_utf8_lossy(&nickel_out.stderr)
        );
        let evaluated: Value = serde_json::from_slice(&nickel_out.stdout)?;
        assert_eq!(evaluated["meta"]["name"], "cairn-verify-dag-change");
        assert!(evaluated["nodes"].as_array().is_some_and(|n| !n.is_empty()));
        assert!(evaluated["edges"].as_array().is_some_and(|e| !e.is_empty()));
    }

    fs::remove_dir_all(&work)?;
    Ok(())
}

#[test]
fn footprints_kiln_claims_synthesizes_scopes_and_detects_overlaps() -> Result<(), Box<dyn Error>> {
    let work = temp_dir("kiln-claims")?;
    init_cairn_git_repo(&work)?;

    fs::write(
        work.join(".cairn/claim-units.ncl"),
        r#"{
  schema_version = 1,
  units = [
    "crates/*",
    "docs",
    ".cairn/changes/*",
  ],
  generated = [
    "Cargo.lock",
  ],
  shared_append = [
    "Cargo.toml",
    "crates/demo-core/src/lib.rs",
  ],
} | {
  schema_version | std.contract.from_predicate (fun value => value == 1),
  units | Array String,
  generated | Array String,
  shared_append | Array String,
}
"#,
    )?;

    for (name, footprint) in [
        (
            "change-alpha",
            "crates/demo-core/src/active.rs, crates/demo-core/src/lib.rs, Cargo.lock",
        ),
        ("change-beta", "crates/demo-core/src/other.rs"),
    ] {
        let dir = work.join(".cairn/changes").join(name);
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("proposal.md"),
            format!("## Why\n{name}\nFootprint: {footprint}\n"),
        )?;
        fs::write(dir.join("design.md"), "## Context\nDesign.\n")?;
        fs::write(dir.join("tasks.md"), "- [ ] Task\n")?;
    }

    // Independent overlap MUST exit non-zero and report structured conflict
    let conflict = cairn()
        .args([
            "footprints",
            "kiln-claims",
            "change-alpha",
            "--repo",
            "onixresearch/demo",
            "--root",
        ])
        .arg(&work)
        .output()?;
    assert!(!conflict.status.success());
    let c_val: Value = serde_json::from_slice(&conflict.stdout)?;
    assert_eq!(c_val["zero_write"], true);
    assert_eq!(c_val["has_conflicts"], true);
    assert_eq!(
        c_val["kiln_scopes"],
        json!(["onixresearch/demo crates/demo-core"])
    );
    assert_eq!(
        c_val["kiln_fleet_claim_args"],
        json!(["claim", "--scope", "onixresearch/demo crates/demo-core"])
    );
    assert_eq!(
        c_val["shared_append_paths"],
        json!(["crates/demo-core/src/lib.rs"])
    );
    assert_eq!(c_val["excluded_generated_paths"], json!(["Cargo.lock"]));
    assert_eq!(c_val["conflicts"][0]["other_change"], "change-beta");

    // Adding depends_on resolves the overlap
    fs::write(
        work.join(".cairn/changes/change-alpha/metadata.json"),
        r#"{"depends_on":["change-beta"]}"#,
    )?;
    let ok = cairn()
        .args([
            "footprints",
            "kiln-claims",
            "change-alpha",
            "--repo",
            "onixresearch/demo",
            "--root",
        ])
        .arg(&work)
        .output()?;
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let ok_val: Value = serde_json::from_slice(&ok.stdout)?;
    assert_eq!(ok_val["has_conflicts"], false);
    assert_eq!(ok_val["conflicts"], json!([]));

    // Fallback without .cairn/claim-units.ncl also works
    fs::remove_file(work.join(".cairn/claim-units.ncl"))?;
    let fallback = cairn()
        .args([
            "footprints",
            "kiln-claims",
            "change-alpha",
            "--repo",
            "onixresearch/demo",
            "--root",
        ])
        .arg(&work)
        .output()?;
    assert!(
        fallback.status.success(),
        "{}",
        String::from_utf8_lossy(&fallback.stderr)
    );
    let fb_val: Value = serde_json::from_slice(&fallback.stdout)?;
    assert_eq!(fb_val["manifest_source"], "fallback-standard-crate-units");
    assert_eq!(
        fb_val["kiln_scopes"],
        json!(["onixresearch/demo crates/demo-core"])
    );

    fs::remove_dir_all(&work)?;
    Ok(())
}
