use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
};

use cairn_core::{admit_embedded_registry, AgentsCliPolicy, EMBEDDED_PAGES};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cairn_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cairn"))
}

fn cairn() -> Command {
    let mut cmd = Command::new(cairn_bin());
    cmd.current_dir(repo_root());
    cmd
}

fn temp_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cairn-agents-cli-{label}-{}-{n}",
        std::process::id()
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn snapshot_tree(root: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, Box<dyn Error>> {
    let mut map = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(root)?.to_path_buf();
                map.insert(rel, fs::read(&path)?);
            }
        }
    }
    Ok(map)
}

#[test]
fn bare_and_topic_pages_and_first_contact_work_without_state() -> Result<(), Box<dyn Error>> {
    let bare = cairn().arg("agents").output()?;
    assert_eq!(bare.status.code(), Some(0));
    assert!(bare.stderr.is_empty());
    let bare_text = String::from_utf8(bare.stdout)?;
    assert!(bare_text.contains("## What Cairn is"));
    assert!(bare_text.contains("## When to use Cairn"));
    assert!(bare_text.contains("## When not to use Cairn"));
    assert!(bare_text.contains("## Invariants"));
    assert!(bare_text.contains("## Topics"));
    assert!(!bare_text.starts_with("---"));

    let bare_json = cairn().args(["agents", "--format", "json"]).output()?;
    assert_eq!(bare_json.status.code(), Some(0));
    let bare_val: Value = serde_json::from_slice(&bare_json.stdout)?;
    assert_eq!(bare_val["schema"], "cairn.agents.page.v1");
    assert_eq!(bare_val["convention"], "agents-cli/0.1");
    assert_eq!(bare_val["topic"], "index");
    assert_eq!(bare_val["markdown"], bare_text);
    assert_eq!(bare_val["topics"].as_array().map(Vec::len), Some(9));

    let readiness_md = cairn().args(["agents", "readiness"]).output()?;
    assert_eq!(readiness_md.status.code(), Some(0));
    assert!(readiness_md.stderr.is_empty());
    let readiness_json = cairn()
        .args(["agents", "readiness", "--format", "json"])
        .output()?;
    assert_eq!(readiness_json.status.code(), Some(0));
    let r_val: Value = serde_json::from_slice(&readiness_json.stdout)?;
    assert_eq!(r_val["topic"], "readiness");
    assert_eq!(r_val["markdown"], String::from_utf8(readiness_md.stdout)?);

    // Ergonomic --json and --list aliases
    let list_out = cairn().args(["agents", "--list", "--json"]).output()?;
    assert_eq!(list_out.status.code(), Some(0));
    let list_val: Value = serde_json::from_slice(&list_out.stdout)?;
    assert_eq!(list_val["topics"].as_array().map(Vec::len), Some(9));

    // First-contact control: empty dir, no .cairn, unreadable CAIRN_POLICY, empty HOME
    let empty_work = temp_dir("first-contact-work")?;
    let empty_home = temp_dir("first-contact-home")?;
    let fc_bare = Command::new(cairn_bin())
        .arg("agents")
        .current_dir(&empty_work)
        .env_clear()
        .env("HOME", &empty_home)
        .env("CAIRN_POLICY", "/nonexistent/unreadable/policy.json")
        .output()?;
    assert_eq!(fc_bare.status.code(), Some(0));
    assert!(fc_bare.stderr.is_empty());
    assert_eq!(String::from_utf8(fc_bare.stdout)?, bare_text);
    assert_eq!(fs::read_dir(&empty_home)?.count(), 0);
    assert_eq!(fs::read_dir(&empty_work)?.count(), 0);

    let fc_concepts = Command::new(cairn_bin())
        .args(["agents", "concepts"])
        .current_dir(&empty_work)
        .env_clear()
        .env("HOME", &empty_home)
        .env("CAIRN_POLICY", "/nonexistent/unreadable/policy.json")
        .output()?;
    assert_eq!(fc_concepts.status.code(), Some(0));
    let repo_concepts = cairn().args(["agents", "concepts"]).output()?;
    assert_eq!(fc_concepts.stdout, repo_concepts.stdout);

    fs::remove_dir_all(empty_work)?;
    fs::remove_dir_all(empty_home)?;
    Ok(())
}

#[test]
fn unknown_topics_and_invalid_arguments_follow_status_2_contract() -> Result<(), Box<dyn Error>> {
    let unknown = cairn().args(["agents", "nosuch"]).output()?;
    assert_eq!(unknown.status.code(), Some(2));
    assert!(unknown.stdout.is_empty());
    assert_eq!(
        String::from_utf8(unknown.stderr)?,
        "cairn agents: no such topic 'nosuch'. Available: concepts, conventions, gate, machine-mode, observe, pitfalls, readiness, traceability, workflows\n"
    );

    let index_topic = cairn().args(["agents", "index"]).output()?;
    assert_eq!(index_topic.status.code(), Some(2));
    assert!(index_topic.stdout.is_empty());

    let hostile = format!("evil\n\x1b{}", "z".repeat(100));
    let bounded = cairn().args(["agents", &hostile]).output()?;
    assert_eq!(bounded.status.code(), Some(2));
    assert!(bounded.stdout.is_empty());
    let bounded_err = String::from_utf8(bounded.stderr)?;
    assert!(bounded_err.contains("evil??"));
    assert!(bounded_err.contains("...(truncated, 106 bytes)"));

    for bad in [
        &["agents", "readiness", "extra"][..],
        &["agents", "--bogus"][..],
        &["agents", "--format", "yaml"][..],
    ] {
        let out = cairn().args(bad).output()?;
        assert_eq!(out.status.code(), Some(2), "{bad:?}");
        assert!(out.stdout.is_empty(), "{bad:?}");
        assert_eq!(
            String::from_utf8(out.stderr)?,
            "cairn agents: usage: cairn agents [topic] [--format markdown|json]\n",
            "{bad:?}"
        );
    }
    Ok(())
}

#[test]
fn help_announces_agents_before_commands() -> Result<(), Box<dyn Error>> {
    let out = cairn().arg("--help").output()?;
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout)?;
    let agents_pos = text
        .find("For AI agents:")
        .ok_or("missing For AI agents:")?;
    let commands_pos = text.find("commands:").ok_or("missing commands:")?;
    assert!(agents_pos < commands_pos);
    assert!(text.contains("agents [topic] [--format markdown|json]"));
    Ok(())
}

#[test]
fn machine_mode_wraps_agents_page_and_errors() -> Result<(), Box<dyn Error>> {
    let direct = cairn()
        .args(["agents", "readiness", "--format", "json"])
        .output()?;
    assert_eq!(direct.status.code(), Some(0));
    let direct_val: Value = serde_json::from_slice(&direct.stdout)?;

    let machine = cairn()
        .args(["--machine", "agents", "readiness"])
        .output()?;
    assert_eq!(machine.status.code(), Some(0));
    assert!(machine.stderr.is_empty());
    let envelope: Value = serde_json::from_slice(&machine.stdout)?;
    assert_eq!(envelope["ok"], true);
    assert_eq!(envelope["command"], "agents");
    assert_eq!(envelope["result"]["page_blake3"], direct_val["page_blake3"]);

    let unknown = cairn().args(["--machine", "agents", "nosuch"]).output()?;
    assert_eq!(unknown.status.code(), Some(2));
    assert!(unknown.stderr.is_empty());
    let err_env: Value = serde_json::from_slice(&unknown.stdout)?;
    assert_eq!(err_env["ok"], false);
    assert_eq!(err_env["result"], Value::Null);
    assert_eq!(err_env["exit_class"], "invalid_arguments");

    let incompatible = cairn()
        .args(["--machine", "agents", "--format", "markdown"])
        .output()?;
    assert_eq!(incompatible.status.code(), Some(2));
    let inc_env: Value = serde_json::from_slice(&incompatible.stdout)?;
    assert_eq!(inc_env["ok"], false);
    assert_eq!(
        inc_env["diagnostics"][0]["code"],
        "cairn.cli.incompatible_option"
    );
    Ok(())
}

#[test]
fn embedded_pages_directory_matches_table_and_catalog_is_dispatchable() -> Result<(), Box<dyn Error>>
{
    let pages_dir = repo_root().join("crates/cairn-core/agents/pages");
    let mut disk_files = BTreeSet::new();
    for entry in fs::read_dir(&pages_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".md") {
            disk_files.insert(name);
        }
    }
    let table_files: BTreeSet<String> = EMBEDDED_PAGES
        .iter()
        .map(|(name, _)| (*name).to_string())
        .collect();
    assert_eq!(
        disk_files, table_files,
        "every .md file in crates/cairn-core/agents/pages must be listed in EMBEDDED_PAGES"
    );

    let policy_raw: Value = serde_json::from_slice(&fs::read(
        repo_root().join("cairn-policy/generated/cairn-policy.json"),
    )?)?;
    let catalog = policy_raw["generated_agent_workflow_policy"]["command_catalog"]
        .as_array()
        .ok_or("command_catalog")?;
    for entry in catalog {
        let invocation = entry["invocation"].as_str().ok_or("invocation")?;
        let words: Vec<&str> = invocation.split_whitespace().collect();
        assert_eq!(words.first().copied(), Some("cairn"));
        let cmd = words.get(1).copied().ok_or("missing first command word")?;
        // Every cataloged command must not fail with `unknown command:` when dispatched.
        let out = cairn().args([cmd, "--help"]).output()?;
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stderr.contains("unknown command:"),
            "catalog entry {} names unknown command {cmd}: {stderr}",
            entry["id"]
        );
    }
    Ok(())
}

#[test]
fn agents_cli_policy_projection_is_fresh() -> Result<(), Box<dyn Error>> {
    let nickel_check = Command::new("nickel").args(["--version"]).output();
    if nickel_check.is_err() {
        // Fallback: validate bundled JSON admission directly when nickel binary isn't on PATH.
        let policy = AgentsCliPolicy::bundled().expect("bundled policy admits");
        assert_eq!(policy.schema, "cairn.agents-cli.policy.v1");
        return Ok(());
    }
    let exported = Command::new("nickel")
        .args(["export", "--format", "json", "cairn-policy/agents-cli.ncl"])
        .current_dir(repo_root())
        .output()?;
    assert!(
        exported.status.success(),
        "nickel export failed: {}",
        String::from_utf8_lossy(&exported.stderr)
    );
    let exported_val: Value = serde_json::from_slice(&exported.stdout)?;
    let committed_val: Value = serde_json::from_slice(&fs::read(
        repo_root().join("cairn-policy/generated/agents-cli.json"),
    )?)?;
    assert_eq!(
        exported_val, committed_val,
        "cairn-policy/generated/agents-cli.json is stale; re-export cairn-policy/agents-cli.ncl"
    );
    Ok(())
}

fn split_sh_example(line: &str) -> Result<Vec<String>, String> {
    for forbidden in ['|', '>', '<', '$', ';', '&', '\\', '`'] {
        if line.contains(forbidden) {
            return Err(format!("forbidden shell syntax `{forbidden}` in: {line}"));
        }
    }
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    for ch in line.chars() {
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                current.push(ch);
            }
        } else if ch == '\'' {
            in_single = true;
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                args.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if in_single {
        return Err(format!("unclosed single quote in: {line}"));
    }
    if !current.is_empty() {
        args.push(current);
    }
    for arg in &args {
        if (arg.starts_with('<') && arg.ends_with('>'))
            || (arg.len() >= 2
                && arg
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c == '_' || c == '-'))
        {
            return Err(format!("placeholder `{arg}` in example: {line}"));
        }
    }
    Ok(args)
}

fn extract_sh_examples(markdown: &str) -> Vec<String> {
    let mut examples = Vec::new();
    let mut in_sh = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_sh {
                in_sh = false;
            } else if trimmed == "```sh" {
                in_sh = true;
            }
            continue;
        }
        if in_sh && !trimmed.is_empty() && !trimmed.starts_with('#') {
            examples.push(trimmed.to_string());
        }
    }
    examples
}

#[test]
fn executable_examples_oracle_runs_every_printed_example() -> Result<(), Box<dyn Error>> {
    let registry = admit_embedded_registry(env!("CARGO_PKG_VERSION")).expect("admit");
    let max_examples = registry.policy.bounds.max_examples_per_page;

    let exceptions_val: Value = serde_json::from_slice(&fs::read(
        repo_root().join("fixtures/agents-cli/examples.json"),
    )?)?;
    let exception_rows = exceptions_val["exceptions"]
        .as_array()
        .ok_or("exceptions array")?;
    let mut matched_exceptions = vec![false; exception_rows.len()];

    let mut topics = vec![None];
    for topic in registry.topic_names() {
        topics.push(Some(topic.to_string()));
    }

    let fixture_src = repo_root().join("fixtures/agents-cli/repo");
    let fixture_before = snapshot_tree(&fixture_src)?;
    let policy_abs = repo_root().join("cairn-policy/generated/cairn-policy.json");

    for topic_opt in topics {
        let mut cmd = cairn();
        cmd.arg("agents");
        if let Some(ref topic) = topic_opt {
            cmd.arg(topic);
        }
        cmd.args(["--format", "json"]);
        let out = cmd.output()?;
        assert_eq!(out.status.code(), Some(0));
        let page_val: Value = serde_json::from_slice(&out.stdout)?;
        let page_name = page_val["topic"].as_str().ok_or("topic")?;
        let md = page_val["markdown"].as_str().ok_or("markdown")?;

        let examples = extract_sh_examples(md);
        assert!(
            examples.len() <= max_examples,
            "page {page_name} has {} examples > {max_examples}",
            examples.len()
        );
        if matches!(page_name, "gate" | "observe" | "readiness" | "traceability") {
            let expected_prefix = format!("cairn {page_name} ");
            assert!(
                examples.iter().any(|e| e.starts_with(&expected_prefix)),
                "page {page_name} must contain at least one `{expected_prefix}...` example"
            );
        }

        for ex in examples {
            let parts = split_sh_example(&ex).map_err(|e| format!("{page_name}: {e}"))?;
            assert_eq!(
                parts.first().map(String::as_str),
                Some("cairn"),
                "example on {page_name} must start with cairn: {ex}"
            );
            let args = &parts[1..];
            let mut expected_status = 0i32;
            for (idx, row) in exception_rows.iter().enumerate() {
                if row["page"].as_str() == Some(page_name)
                    && row["args"].as_array().is_some_and(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .eq(args.iter().map(String::as_str))
                    })
                {
                    expected_status = i32::try_from(row["status"].as_i64().unwrap_or(0))?;
                    matched_exceptions[idx] = true;
                }
            }

            let work = temp_dir(&format!("ex-{page_name}"))?;
            let home = temp_dir(&format!("ex-home-{page_name}"))?;
            copy_dir_recursive(&fixture_src, &work)?;

            let result = Command::new(cairn_bin())
                .args(args)
                .current_dir(&work)
                .env_clear()
                .env("HOME", &home)
                .env("CAIRN_POLICY", &policy_abs)
                .output()?;

            assert_eq!(
                result.status.code(),
                Some(expected_status),
                "page {page_name} example `{ex}` exited {:?}, expected {expected_status}\nstdout:\n{}\nstderr:\n{}",
                result.status.code(),
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            assert_eq!(
                fs::read_dir(&home)?.count(),
                0,
                "HOME mutated by example `{ex}` on {page_name}"
            );

            fs::remove_dir_all(work)?;
            fs::remove_dir_all(home)?;
        }
    }

    for (idx, matched) in matched_exceptions.iter().enumerate() {
        assert!(
            *matched,
            "orphan exception row in fixtures/agents-cli/examples.json at index {idx}"
        );
    }

    let fixture_after = snapshot_tree(&fixture_src)?;
    assert_eq!(fixture_before, fixture_after, "fixture source tree mutated");

    // Negative controls for example parser
    assert!(split_sh_example("cairn status --root . | jq").is_err());
    assert!(split_sh_example("cairn readiness <change> --root .").is_err());
    assert!(split_sh_example("cairn status --root PATH").is_err());
    Ok(())
}

#[test]
fn pointer_preview_execute_idempotent_drift_and_refusals() -> Result<(), Box<dyn Error>> {
    let work = temp_dir("pointer-work")?;
    let home = temp_dir("pointer-home")?;
    copy_dir_recursive(&repo_root().join("fixtures/agents-cli/repo"), &work)?;

    // Add symlinked CLAUDE.md -> AGENTS.md; GEMINI.md remains absent.
    symlink("AGENTS.md", work.join("CLAUDE.md"))?;

    let preview = Command::new(cairn_bin())
        .args(["agent", "workflow", "pointer", "--root"])
        .arg(&work)
        .env("HOME", &home)
        .output()?;
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let preview_val: Value = serde_json::from_slice(&preview.stdout)?;
    assert_eq!(preview_val["schema"], "cairn.agent-workflow-pointer.v1");
    assert_eq!(preview_val["mode"], "preview");
    assert_eq!(preview_val["mutated"], false);
    assert_eq!(preview_val["effects"], 1);
    let plan_hash = preview_val["plan_hash"]
        .as_str()
        .ok_or("plan_hash")?
        .to_string();

    let targets = preview_val["targets"].as_array().ok_or("targets")?;
    assert!(targets
        .iter()
        .any(|t| t["path"] == "AGENTS.md" && t["state"] == "append"));
    assert!(targets
        .iter()
        .any(|t| t["path"] == "CLAUDE.md" && t["state"] == "symlink"));
    assert!(targets
        .iter()
        .any(|t| t["path"] == "GEMINI.md" && t["state"] == "absent"));

    // Reviewed execution appends line once.
    let exec = Command::new(cairn_bin())
        .args(["agent", "workflow", "pointer", "--root"])
        .arg(&work)
        .args(["--execute", "--plan-hash", &plan_hash])
        .env("HOME", &home)
        .output()?;
    assert!(
        exec.status.success(),
        "{}",
        String::from_utf8_lossy(&exec.stderr)
    );
    let exec_val: Value = serde_json::from_slice(&exec.stdout)?;
    assert_eq!(exec_val["mode"], "execute");
    assert_eq!(exec_val["mutated"], true);

    let agents_md = fs::read_to_string(work.join("AGENTS.md"))?;
    assert!(agents_md.contains("`cairn agents`"));
    assert!(!work.join("GEMINI.md").exists());

    // Second run is a no-op (`current`).
    let preview2 = Command::new(cairn_bin())
        .args(["agent", "workflow", "pointer", "--root"])
        .arg(&work)
        .output()?;
    assert!(preview2.status.success());
    let preview2_val: Value = serde_json::from_slice(&preview2.stdout)?;
    assert_eq!(preview2_val["effects"], 0);
    let plan_hash2 = preview2_val["plan_hash"].as_str().ok_or("plan_hash2")?;
    let exec2 = Command::new(cairn_bin())
        .args(["agent", "workflow", "pointer", "--root"])
        .arg(&work)
        .args(["--execute", "--plan-hash", plan_hash2])
        .output()?;
    assert!(exec2.status.success());
    let exec2_val: Value = serde_json::from_slice(&exec2.stdout)?;
    assert_eq!(exec2_val["mutated"], false);

    // Drift between preview and execution blocks all writes.
    fs::write(work.join("CUSTOM.md"), "Custom guide\n")?;
    let custom_prev = Command::new(cairn_bin())
        .args(["agent", "workflow", "pointer", "--root"])
        .arg(&work)
        .args(["--target", "CUSTOM.md"])
        .output()?;
    assert!(custom_prev.status.success());
    let custom_val: Value = serde_json::from_slice(&custom_prev.stdout)?;
    let custom_hash = custom_val["plan_hash"].as_str().ok_or("custom_hash")?;

    fs::write(work.join("CUSTOM.md"), "Drifted guide\n")?;
    let drifted_exec = Command::new(cairn_bin())
        .args(["agent", "workflow", "pointer", "--root"])
        .arg(&work)
        .args([
            "--target",
            "CUSTOM.md",
            "--execute",
            "--plan-hash",
            custom_hash,
        ])
        .output()?;
    assert!(!drifted_exec.status.success());
    assert_eq!(
        fs::read_to_string(work.join("CUSTOM.md"))?,
        "Drifted guide\n"
    );

    // Named target refusals: absent, symlink, unsafe paths
    for bad_target in [
        "/etc/passwd",
        "../escape.md",
        "~/.agents",
        "*.md",
        "ABSENT.md",
        "CLAUDE.md",
    ] {
        let out = Command::new(cairn_bin())
            .args(["agent", "workflow", "pointer", "--root"])
            .arg(&work)
            .args(["--target", bad_target])
            .output()?;
        assert!(!out.status.success(), "{bad_target} should be refused");
    }

    // Reworded line containing the marker still counts as current.
    fs::write(
        work.join("AGENTS.md"),
        "Please inspect `cairn agents` first.\n",
    )?;
    let reworded = Command::new(cairn_bin())
        .args(["agent", "workflow", "pointer", "--root"])
        .arg(&work)
        .output()?;
    assert!(reworded.status.success());
    let reworded_val: Value = serde_json::from_slice(&reworded.stdout)?;
    assert_eq!(reworded_val["effects"], 0);

    assert_eq!(fs::read_dir(&home)?.count(), 0);
    fs::remove_dir_all(work)?;
    fs::remove_dir_all(home)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn pointer_execute_preserves_existing_unix_file_permissions() -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::PermissionsExt;

    let work = temp_dir("pointer-perms")?;
    let home = temp_dir("pointer-perms-home")?;
    copy_dir_recursive(&repo_root().join("fixtures/agents-cli/repo"), &work)?;

    let target = work.join("AGENTS.md");
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600))?;

    let preview = Command::new(cairn_bin())
        .args(["agent", "workflow", "pointer", "--root"])
        .arg(&work)
        .env("HOME", &home)
        .output()?;
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let preview_val: Value = serde_json::from_slice(&preview.stdout)?;
    let plan_hash = preview_val["plan_hash"]
        .as_str()
        .ok_or("plan_hash")?
        .to_string();

    let exec = Command::new(cairn_bin())
        .args(["agent", "workflow", "pointer", "--root"])
        .arg(&work)
        .args(["--execute", "--plan-hash", &plan_hash])
        .env("HOME", &home)
        .output()?;
    assert!(
        exec.status.success(),
        "{}",
        String::from_utf8_lossy(&exec.stderr)
    );
    let exec_val: Value = serde_json::from_slice(&exec.stdout)?;
    assert_eq!(exec_val["mutated"], true);

    let mode = fs::metadata(&target)?.permissions().mode() & 0o777;
    assert_eq!(
        mode, 0o600,
        "expected AGENTS.md mode 0o600 to be preserved, got {mode:#o}"
    );

    fs::remove_dir_all(work)?;
    fs::remove_dir_all(home)?;
    Ok(())
}
