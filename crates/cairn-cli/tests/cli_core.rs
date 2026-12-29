use std::{error::Error, fs, path::PathBuf, process::Command};

use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cairn() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cairn"));
    cmd.current_dir(repo_root());
    cmd
}

fn temp_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("cairn-cli-core-{label}-{}-{n}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn init_minimal_repo(root: &std::path::Path) -> Result<(), Box<dyn Error>> {
    let out = cairn().args(["init", "--root"]).arg(root).output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::create_dir_all(root.join(".cairn/specs/demo"))?;
    fs::write(
        root.join(".cairn/specs/demo/spec.md"),
        "# Demo Spec\n\n## Purpose\nDemo.\n\n## Requirements\n\n### Requirement: Demo\nr[demo.req] The system MUST work.\n\n#### Scenario: Demo\nr[demo.req.ok]\n- GIVEN a repo\n- WHEN checked\n- THEN ok\n",
    )?;
    Ok(())
}

#[test]
fn new_supports_scaffold_preview_execute_and_change_create() -> Result<(), Box<dyn Error>> {
    let work = temp_dir("new")?;
    init_minimal_repo(&work)?;

    // Quick scaffold preview when --request is given without --execute
    let preview = cairn()
        .args(["new", "alpha", "--request", "Add alpha feature", "--root"])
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
    assert!(!work.join(".cairn/changes/alpha").exists());

    // Execute scaffold
    let exec = cairn()
        .args(["new", "alpha", "--request", "Add alpha feature", "--root"])
        .arg(&work)
        .arg("--execute")
        .output()?;
    assert!(
        exec.status.success(),
        "{}",
        String::from_utf8_lossy(&exec.stderr)
    );
    let e_val: Value = serde_json::from_slice(&exec.stdout)?;
    assert_eq!(e_val["dry_run"], false);
    assert_eq!(e_val["mutated"], true);
    assert!(work.join(".cairn/changes/alpha/proposal.md").exists());

    // Profile mode without --request creates change package
    let created = cairn()
        .args(["new", "beta", "--profile", "spec-driven", "--root"])
        .arg(&work)
        .output()?;
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let c_val: Value = serde_json::from_slice(&created.stdout)?;
    assert_eq!(c_val["command"], "change_create");
    assert_eq!(c_val["change"], "beta");
    assert!(work.join(".cairn/changes/beta/proposal.md").exists());

    fs::remove_dir_all(work)?;
    Ok(())
}

#[test]
fn next_returns_unified_actionable_view() -> Result<(), Box<dyn Error>> {
    let out = cairn()
        .args(["next", "--root", "fixtures/basic"])
        .output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(val["command"], "next");
    assert_eq!(val["ready_change"], "demo");
    assert!(val["recommended_action"]
        .as_str()
        .is_some_and(|s| s.contains("cairn readiness demo")));
    Ok(())
}

#[test]
fn check_merge_safety_detects_overlaps_respects_deps_and_is_zero_write(
) -> Result<(), Box<dyn Error>> {
    let work = temp_dir("merge-safety")?;
    init_minimal_repo(&work)?;

    for (name, unit) in [
        ("change-a", "crates/cairn-core"),
        ("change-b", "crates/cairn-core/src/verified"),
    ] {
        let dir = work.join(".cairn/changes").join(name);
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("proposal.md"),
            format!("## Why\nWork {name}.\nFootprint: {unit}\n"),
        )?;
        fs::write(dir.join("design.md"), "## Context\nDesign.\n")?;
        fs::write(dir.join("tasks.md"), "- [ ] Task\n")?;
    }

    // Overlapping independent open Cairns fail closed (exit 1) without writing files.
    let fail = cairn()
        .args(["check", "--merge-safety", "--root"])
        .arg(&work)
        .output()?;
    assert!(!fail.status.success());
    let fail_val: Value = serde_json::from_slice(&fail.stdout)?;
    assert_eq!(fail_val["zero_write"], true);
    assert_eq!(fail_val["merge_safety"]["passed"], false);
    assert_eq!(
        fail_val["merge_safety"]["overlaps"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );

    // Adding an explicit dependency edge between change-b -> change-a resolves non-interference.
    fs::write(
        work.join(".cairn/changes/change-b/metadata.json"),
        r#"{"depends_on":["change-a"]}"#,
    )?;
    let pass = cairn()
        .args(["check", "--merge-safety", "--root"])
        .arg(&work)
        .output()?;
    assert!(
        pass.status.success(),
        "{}",
        String::from_utf8_lossy(&pass.stderr)
    );
    let pass_val: Value = serde_json::from_slice(&pass.stdout)?;
    assert_eq!(pass_val["merge_safety"]["passed"], true);

    // Policy pin mismatch fails closed.
    let bad_policy = work.join("stale-policy.json");
    let mut policy_val: Value = serde_json::from_slice(&fs::read(
        repo_root().join("cairn-policy/generated/cairn-policy.json"),
    )?)?;
    policy_val["min_cairn_version"] = Value::String("99.0.0".to_string());
    fs::write(&bad_policy, serde_json::to_vec(&policy_val)?)?;

    let pin_fail = cairn()
        .args(["check", "--merge-safety", "--root"])
        .arg(&work)
        .arg("--policy")
        .arg(&bad_policy)
        .output()?;
    assert!(!pin_fail.status.success());
    let pin_val: Value = serde_json::from_slice(&pin_fail.stdout)?;
    assert_eq!(pin_val["merge_safety"]["policy_pin"]["compatible"], false);

    // Check with positional change name works too.
    let with_change = cairn()
        .args(["check", "demo", "--root", "fixtures/basic"])
        .output()?;
    assert!(
        with_change.status.success(),
        "{}",
        String::from_utf8_lossy(&with_change.stderr)
    );
    let wc_val: Value = serde_json::from_slice(&with_change.stdout)?;
    assert_eq!(wc_val["change_check"]["change"], "demo");

    fs::remove_dir_all(work)?;
    Ok(())
}

#[test]
fn land_previews_and_executes_with_explicit_date_and_today() -> Result<(), Box<dyn Error>> {
    let work = temp_dir("land")?;
    let archive_fixture = repo_root().join("fixtures/archive-ready");
    // Copy fixtures/archive-ready recursively
    let mut stack = vec![(archive_fixture, work.clone())];
    while let Some((src, dst)) = stack.pop() {
        fs::create_dir_all(&dst)?;
        for entry in fs::read_dir(&src)? {
            let entry = entry?;
            let sp = entry.path();
            let dp = dst.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                stack.push((sp, dp));
            } else {
                fs::copy(&sp, &dp)?;
            }
        }
    }

    let preview = cairn()
        .args(["land", "ready", "--root"])
        .arg(&work)
        .args(["--date", "2026-12-06"])
        .output()?;
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let pv: Value = serde_json::from_slice(&preview.stdout)?;
    assert_eq!(pv["dry_run"], true);
    assert_eq!(pv["mutated"], false);
    assert_eq!(pv["archive_date"], "2026-12-06");
    assert!(work.join(".cairn/changes/ready").exists());

    // Reject --date + --today together
    let both = cairn()
        .args(["land", "ready", "--root"])
        .arg(&work)
        .args(["--date", "2026-12-06", "--today"])
        .output()?;
    assert!(!both.status.success());

    let exec = cairn()
        .args(["land", "ready", "--root"])
        .arg(&work)
        .args(["--date", "2026-12-06", "--execute"])
        .output()?;
    assert!(
        exec.status.success(),
        "{}",
        String::from_utf8_lossy(&exec.stderr)
    );
    let ev: Value = serde_json::from_slice(&exec.stdout)?;
    assert_eq!(ev["executed"], true);
    assert_eq!(ev["mutated"], true);
    assert!(work.join(".cairn/archive/2026-12-06-ready").exists());

    fs::remove_dir_all(work)?;
    Ok(())
}

#[test]
fn grouped_namespaces_completions_help_typo_and_readiness_arg_order() -> Result<(), Box<dyn Error>>
{
    // Grouped namespaces help & forwarding
    for group in ["collab", "advisory"] {
        let h = cairn().args([group, "--help"]).output()?;
        assert!(h.status.success(), "{group}");
    }
    let adv = cairn()
        .args([
            "advisory",
            "prose",
            "check",
            "--root",
            "fixtures/basic",
            ".cairn/specs/demo/spec.md",
        ])
        .output()?;
    assert!(
        adv.status.success(),
        "advisory prose failed: {}",
        String::from_utf8_lossy(&adv.stderr)
    );

    // Completions
    for shell in ["bash", "zsh", "fish", "nushell"] {
        let comp = cairn().args(["completions", shell]).output()?;
        assert!(comp.status.success(), "{shell}");
        let stdout = String::from_utf8(comp.stdout)?;
        assert!(stdout.contains("cairn"), "{shell}");
        assert!(stdout.contains("agents"), "{shell}");
    }
    let bad_shell = cairn().args(["completions", "powershell"]).output()?;
    assert!(!bad_shell.status.success());

    // Per-subcommand --help
    for cmd in [
        "new",
        "next",
        "check",
        "land",
        "readiness",
        "status",
        "validate",
    ] {
        let h = cairn().args([cmd, "--help"]).output()?;
        assert!(h.status.success(), "{cmd} --help");
        assert!(
            String::from_utf8_lossy(&h.stdout).contains(&format!("usage: cairn {cmd}")),
            "{cmd}"
        );
    }

    // Typo suggestions without 19 KB dump
    let typo = cairn().arg("stats").output()?;
    assert!(!typo.status.success());
    let stderr = String::from_utf8(typo.stderr)?;
    assert!(stderr.contains("unknown command: stats"));
    assert!(stderr.contains("did you mean `status`?"));
    assert!(
        stderr.len() < 1024,
        "should not dump 19 KB usage: {} bytes",
        stderr.len()
    );

    // Readiness arg-order fix: --root before <change> works identically
    let before = cairn()
        .args(["readiness", "--root", "fixtures/basic", "demo"])
        .output()?;
    assert!(
        before.status.success(),
        "{}",
        String::from_utf8_lossy(&before.stderr)
    );
    let after = cairn()
        .args(["readiness", "demo", "--root", "fixtures/basic"])
        .output()?;
    assert!(after.status.success());
    assert_eq!(before.stdout, after.stdout);

    // Omitting <change> gives a clear usage hint without claiming "inspection cannot execute"
    let missing = cairn()
        .args(["readiness", "--root", "fixtures/basic"])
        .output()?;
    assert!(!missing.status.success());
    let m_err = String::from_utf8(missing.stderr)?;
    assert!(m_err.contains("requires a change"));
    assert!(!m_err.contains("cannot execute"));

    Ok(())
}

fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> Result<(), Box<dyn Error>> {
    let mut stack = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((s, d)) = stack.pop() {
        fs::create_dir_all(&d)?;
        for entry in fs::read_dir(&s)? {
            let entry = entry?;
            let sp = entry.path();
            let dp = d.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                stack.push((sp, dp));
            } else {
                fs::copy(&sp, &dp)?;
            }
        }
    }
    Ok(())
}

#[test]
fn land_execute_blocks_missing_evidence_and_archive_collision_with_zero_mutation(
) -> Result<(), Box<dyn Error>> {
    // (a) Missing cross-repo evidence blocks `land --execute` with zero mutation
    let work_ev = temp_dir("land-blocked-evidence")?;
    copy_dir_all(&repo_root().join("fixtures/archive-ready"), &work_ev)?;
    let matrix: Value = serde_json::from_slice(&fs::read(
        repo_root().join("fixtures/cross-repo-dependencies/matrix.json"),
    )?)?;
    let row = &matrix["positive"][0];
    fs::write(
        work_ev.join(".cairn/changes/ready/metadata.json"),
        serde_json::to_string_pretty(&serde_json::json!({
            "cross_repo_dependencies": [row["dependency"].clone()]
        }))?,
    )?;
    let accepted_path = work_ev.join(".cairn/specs/demo/spec.md");
    let accepted_before = fs::read_to_string(&accepted_path)?;

    let blocked_exec = cairn()
        .args(["land", "ready", "--root"])
        .arg(&work_ev)
        .args(["--date", "2026-12-06", "--execute"])
        .output()?;
    assert!(
        blocked_exec.status.success(),
        "{}",
        String::from_utf8_lossy(&blocked_exec.stderr)
    );
    let blocked_val: Value = serde_json::from_slice(&blocked_exec.stdout)?;
    assert_eq!(blocked_val["blocked"], true);
    assert_eq!(blocked_val["executed"], false);
    assert_eq!(blocked_val["mutated"], false);
    assert_eq!(fs::read_to_string(&accepted_path)?, accepted_before);
    assert!(work_ev.join(".cairn/changes/ready").exists());
    assert!(!work_ev.join(".cairn/archive/2026-12-06-ready").exists());

    // Passing valid `--cross-repo-evidence` unblocks and executes `land`
    let summary_path = work_ev.join("upstream.json");
    fs::write(&summary_path, serde_json::to_vec_pretty(&row["evidence"])?)?;
    let unblocked_exec = cairn()
        .args(["land", "ready", "--root"])
        .arg(&work_ev)
        .args(["--cross-repo-evidence", "upstream.json"])
        .args(["--date", "2026-12-06", "--execute"])
        .output()?;
    assert!(
        unblocked_exec.status.success(),
        "{}",
        String::from_utf8_lossy(&unblocked_exec.stderr)
    );
    let unblocked_val: Value = serde_json::from_slice(&unblocked_exec.stdout)?;
    assert_eq!(unblocked_val["blocked"], false, "{unblocked_val:#}");
    assert_eq!(unblocked_val["executed"], true);
    assert_eq!(unblocked_val["mutated"], true);
    assert!(work_ev.join(".cairn/archive/2026-12-06-ready").exists());

    // (b) Existing archive destination refuses `land --execute` BEFORE modifying accepted specs
    let work_col = temp_dir("land-archive-collision")?;
    copy_dir_all(&repo_root().join("fixtures/archive-ready"), &work_col)?;
    let accepted_col = work_col.join(".cairn/specs/demo/spec.md");
    let accepted_col_before = fs::read_to_string(&accepted_col)?;
    let collision_dir = work_col.join(".cairn/archive/2026-12-06-ready");
    fs::create_dir_all(&collision_dir)?;
    fs::write(collision_dir.join("marker.txt"), "existing")?;

    let collision_exec = cairn()
        .args(["land", "ready", "--root"])
        .arg(&work_col)
        .args(["--date", "2026-12-06", "--execute"])
        .output()?;
    assert!(
        collision_exec.status.success(),
        "{}",
        String::from_utf8_lossy(&collision_exec.stderr)
    );
    let col_val: Value = serde_json::from_slice(&collision_exec.stdout)?;
    assert_eq!(col_val["blocked"], true);
    assert_eq!(col_val["executed"], false);
    assert_eq!(col_val["mutated"], false);
    assert_eq!(col_val["sync"]["mutated"], false);
    assert_eq!(col_val["archive"]["blocked"], true);
    assert!(col_val["reasons"]
        .as_array()
        .is_some_and(|reasons| reasons.iter().any(|r| r
            .as_str()
            .unwrap_or_default()
            .contains("archive destination already exists"))));
    assert_eq!(fs::read_to_string(&accepted_col)?, accepted_col_before);
    assert!(work_col.join(".cairn/changes/ready").exists());
    assert_eq!(
        fs::read_to_string(collision_dir.join("marker.txt"))?,
        "existing"
    );

    fs::remove_dir_all(work_ev)?;
    fs::remove_dir_all(work_col)?;
    Ok(())
}

#[test]
fn merge_safety_fails_closed_on_malformed_footprint_and_symlinked_policy(
) -> Result<(), Box<dyn Error>> {
    let work = temp_dir("merge-safety-fail-closed")?;
    init_minimal_repo(&work)?;

    let change_dir = work.join(".cairn/changes/broken-fp");
    fs::create_dir_all(&change_dir)?;
    fs::write(
        change_dir.join("proposal.md"),
        "## Why\nBroken footprint.\n",
    )?;
    fs::write(change_dir.join("design.md"), "## Context\nDesign.\n")?;
    fs::write(change_dir.join("tasks.md"), "- [ ] Task\n")?;
    fs::write(change_dir.join("footprint.json"), "{not valid json")?;

    let malformed_out = cairn()
        .args(["check", "--merge-safety", "--root"])
        .arg(&work)
        .output()?;
    assert!(!malformed_out.status.success());
    let malformed_val: Value = serde_json::from_slice(&malformed_out.stdout)?;
    assert_eq!(malformed_val["merge_safety"]["passed"], false);
    assert!(malformed_val["merge_safety"]["declaration_errors"]
        .as_array()
        .is_some_and(|errs| !errs.is_empty()));

    #[cfg(unix)]
    {
        fs::remove_file(change_dir.join("footprint.json"))?;
        let target_policy = work.join("real-policy.json");
        let mut policy_val: Value = serde_json::from_slice(&fs::read(
            repo_root().join("cairn-policy/generated/cairn-policy.json"),
        )?)?;
        policy_val["min_cairn_version"] = Value::String("99.0.0".to_string());
        fs::write(&target_policy, serde_json::to_vec(&policy_val)?)?;
        let symlink_policy = work.join("symlink-policy.json");
        std::os::unix::fs::symlink(&target_policy, &symlink_policy)?;

        let sym_out = cairn()
            .args(["check", "--merge-safety", "--root"])
            .arg(&work)
            .arg("--policy")
            .arg(&symlink_policy)
            .output()?;
        assert!(!sym_out.status.success());
        let sym_val: Value = serde_json::from_slice(&sym_out.stdout)?;
        assert_eq!(sym_val["merge_safety"]["passed"], false);
        assert_eq!(sym_val["merge_safety"]["policy_pin"]["compatible"], false);
        // Must not read through the symlink to populate min_cairn_version
        assert_eq!(
            sym_val["merge_safety"]["policy_pin"]["min_cairn_version"],
            Value::Null
        );
    }

    fs::remove_dir_all(work)?;
    Ok(())
}

#[test]
fn advisory_prose_rejects_mutating_profiles_export_without_check() -> Result<(), Box<dyn Error>> {
    let work = temp_dir("advisory-prose-readonly")?;
    let out_file = work.join("exported-prose.json");

    let denied = cairn()
        .args(["advisory", "prose", "profiles", "export", "--output"])
        .arg(&out_file)
        .output()?;
    assert!(!denied.status.success());
    let stderr = String::from_utf8_lossy(&denied.stderr);
    assert!(stderr.contains("read-only"), "{stderr}");
    assert!(!out_file.exists(), "must not write output file");

    fs::remove_dir_all(work)?;
    Ok(())
}

#[test]
fn merge_safety_fails_closed_on_wrong_typed_footprint_fields() -> Result<(), Box<dyn Error>> {
    for (label, fp_json, meta_json) in [
        ("fp-number-field", Some(r#"{"units": 123}"#), None),
        (
            "fp-bool-element",
            Some(r#"{"units": ["crates/a", true]}"#),
            None,
        ),
        ("fp-top-level-number", Some("42"), None),
        ("meta-number-field", None, Some(r#"{"footprint": 99}"#)),
    ] {
        let work = temp_dir(&format!("wrong-typed-{label}"))?;
        init_minimal_repo(&work)?;
        let change_dir = work.join(".cairn/changes/bad-fp");
        fs::create_dir_all(&change_dir)?;
        fs::write(
            change_dir.join("proposal.md"),
            "## Why\nWrong-typed footprint.\n",
        )?;
        fs::write(change_dir.join("design.md"), "## Context\nDesign.\n")?;
        fs::write(change_dir.join("tasks.md"), "- [ ] Task\n")?;
        if let Some(fp) = fp_json {
            fs::write(change_dir.join("footprint.json"), fp)?;
        }
        if let Some(meta) = meta_json {
            fs::write(change_dir.join("metadata.json"), meta)?;
        }

        let out = cairn()
            .args(["check", "--merge-safety", "--root"])
            .arg(&work)
            .output()?;
        assert!(!out.status.success(), "{label} should fail closed");
        let val: Value = serde_json::from_slice(&out.stdout)?;
        assert_eq!(val["merge_safety"]["passed"], false, "{label}: {val:#}");
        assert!(
            val["merge_safety"]["declaration_errors"]
                .as_array()
                .is_some_and(|errs| !errs.is_empty()),
            "{label}: {val:#}"
        );
        fs::remove_dir_all(work)?;
    }
    Ok(())
}

#[test]
fn land_execute_blocks_annotation_drift_and_rejects_substring_waiver_bypass(
) -> Result<(), Box<dyn Error>> {
    let work = temp_dir("land-drift-and-no-waiver")?;
    copy_dir_all(&repo_root().join("fixtures/archive-ready"), &work)?;

    fs::write(
        work.join(".cairn/changes/ready/metadata.json"),
        serde_json::to_string_pretty(&serde_json::json!({
            "workflow_profile": {"id": "spec-driven", "version": 1, "source": "change_create"}
        }))?,
    )?;
    let reg_hash = "a".repeat(64);
    fs::write(
        work.join(".cairn/changes/ready/footprint.json"),
        serde_json::json!({"changed_requirements": ["demo.ready"]}).to_string(),
    )?;
    fs::write(
        work.join(".cairn/requirement-registry.json"),
        serde_json::json!({
            "registry_blake3": reg_hash,
            "rows": [{"requirement_id": "demo.ready"}]
        })
        .to_string(),
    )?;
    fs::write(
        work.join(".cairn/trace-index.json"),
        serde_json::json!({
            "requirement_registry_blake3": reg_hash,
            "links": [{"requirement_id": "demo.ready", "source_path": "src/ready.rs"}]
        })
        .to_string(),
    )?;
    fs::create_dir_all(work.join("src"))?;
    fs::write(work.join("src/ready.rs"), "pub fn ready() {}\n")?;

    let ann_out = cairn()
        .args([
            "annotate",
            "record",
            "blocker",
            "src/ready.rs:1",
            "Blocked unrelated to cross_repo_dependency.waiver",
            "--root",
        ])
        .arg(&work)
        .args([
            "--issuer",
            "rev",
            "--issuer-type",
            "human",
            "--created-at",
            "2026-12-01T00:00:00Z",
        ])
        .output()?;
    assert!(
        ann_out.status.success(),
        "{}",
        String::from_utf8_lossy(&ann_out.stderr)
    );

    let mut policy_val: Value = serde_json::from_slice(&fs::read(
        repo_root().join("cairn-policy/generated/cairn-policy.json"),
    )?)?;
    policy_val["annotation_drift"] = serde_json::json!({
        "version": 1,
        "default_mode": "off",
        "profiles": {
            "spec-driven": {
                "mode": "required",
                "block_on": ["open_blocker"]
            }
        }
    });
    let policy_path = work.join("drift-policy.json");
    fs::write(&policy_path, serde_json::to_vec_pretty(&policy_val)?)?;

    // Also supply an external cross-repo evidence directory so any substring waiver for
    // `cross_repo_dependency.` would have activated previously.
    let ev_dir = work.join("ev-dir");
    fs::create_dir_all(&ev_dir)?;
    let matrix: Value = serde_json::from_slice(&fs::read(
        repo_root().join("fixtures/cross-repo-dependencies/matrix.json"),
    )?)?;
    fs::write(
        ev_dir.join("upstream.json"),
        serde_json::to_vec_pretty(&matrix["positive"][0]["evidence"])?,
    )?;

    let accepted_path = work.join(".cairn/specs/demo/spec.md");
    let accepted_before = fs::read_to_string(&accepted_path)?;

    let land_out = cairn()
        .args(["land", "ready", "--root"])
        .arg(&work)
        .arg("--policy")
        .arg(&policy_path)
        .arg("--cross-repo-evidence")
        .arg(&ev_dir)
        .args(["--date", "2026-12-06", "--execute"])
        .output()?;
    assert!(
        land_out.status.success(),
        "{}",
        String::from_utf8_lossy(&land_out.stderr)
    );
    let land_val: Value = serde_json::from_slice(&land_out.stdout)?;
    assert_eq!(land_val["blocked"], true, "{land_val:#}");
    assert_eq!(land_val["executed"], false, "{land_val:#}");
    assert_eq!(land_val["mutated"], false, "{land_val:#}");
    assert!(
        land_val["reasons"]
            .as_array()
            .is_some_and(|reasons| reasons.iter().any(|r| r
                .as_str()
                .unwrap_or_default()
                .contains("annotation_drift.blocked"))),
        "{land_val:#}"
    );
    assert_eq!(fs::read_to_string(&accepted_path)?, accepted_before);
    assert!(work.join(".cairn/changes/ready").exists());
    assert!(!work.join(".cairn/archive/2026-12-06-ready").exists());

    fs::remove_dir_all(work)?;
    Ok(())
}

#[test]
fn validate_help_documents_mneme_check_and_mneme_bin() -> Result<(), Box<dyn Error>> {
    let sub_help = cairn().args(["validate", "--help"]).output()?;
    assert!(
        sub_help.status.success(),
        "validate --help failed: {}",
        String::from_utf8_lossy(&sub_help.stderr)
    );
    let sub_stdout = String::from_utf8(sub_help.stdout)?;
    assert!(sub_stdout.contains("usage: cairn validate"), "{sub_stdout}");
    assert!(sub_stdout.contains("--mneme-check"), "{sub_stdout}");
    assert!(sub_stdout.contains("--mneme-bin PATH"), "{sub_stdout}");
    assert!(sub_stdout.contains("CAIRN_MNEME_CHECK=1"), "{sub_stdout}");
    assert!(sub_stdout.contains("CAIRN_MNEME_BIN"), "{sub_stdout}");

    // Ensure boolean flags do not swallow a following --help flag
    let after_flag_help = cairn()
        .args(["validate", "--mneme-check", "--help"])
        .output()?;
    assert!(after_flag_help.status.success());
    let after_flag_stdout = String::from_utf8(after_flag_help.stdout)?;
    assert!(
        after_flag_stdout.contains("--mneme-check") && after_flag_stdout.contains("--mneme-bin"),
        "{after_flag_stdout}"
    );

    // Top-level --help also lists validate with --mneme-check and --mneme-bin
    let top_help = cairn().arg("--help").output()?;
    assert!(top_help.status.success());
    let top_stdout = String::from_utf8(top_help.stdout)?;
    let validate_line = top_stdout
        .lines()
        .find(|line| line.trim_start().starts_with("validate "))
        .ok_or("missing validate line in top-level --help")?;
    assert!(validate_line.contains("--mneme-check"), "{validate_line}");
    assert!(
        validate_line.contains("--mneme-bin PATH"),
        "{validate_line}"
    );
    Ok(())
}
