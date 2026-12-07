use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

use serde_json::Value;

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "cairn-hybrid-authoring-{label}-{}-{seq}",
            std::process::id()
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cairn_cmd(args: &[&str]) -> Result<Output, Box<dyn Error>> {
    Ok(Command::new(env!("CARGO_BIN_EXE_cairn"))
        .current_dir(repo_root())
        .env_remove("CAIRN_GLOBAL_REGISTRY")
        .env(
            "CAIRN_POLICY",
            repo_root().join("cairn-policy/generated/cairn-policy.json"),
        )
        .args(args)
        .output()?)
}

fn cairn_json(args: &[&str]) -> Result<Value, Box<dyn Error>> {
    let output = cairn_cmd(args)?;
    assert!(
        output.status.success(),
        "command {:?} failed ({:?})\nstdout:\n{}\nstderr:\n{}",
        args,
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}

#[test]
fn new_hybrid_supports_adoc_md_none_preview_and_fails_closed() -> Result<(), Box<dyn Error>> {
    let dir = TempDir::new("new-hybrid")?;
    let root = dir.path().to_str().ok_or("utf8 root")?;

    // Preview-first (default no --execute) does not mutate disk.
    let preview = cairn_json(&[
        "lifecycle",
        "new-hybrid",
        "alpha",
        "--summary",
        "Preview only",
        "--root",
        root,
    ])?;
    assert_eq!(preview["dry_run"], true);
    assert_eq!(preview["mutated"], false);
    assert_eq!(preview["prose_format"], "adoc");
    assert_eq!(preview["prose_doc"], "design.adoc");
    assert!(!dir.path().join(".cairn/changes/alpha").exists());

    // --prose adoc --execute creates change.ncl and design.adoc.
    let adoc = cairn_json(&[
        "lifecycle",
        "new-hybrid",
        "alpha",
        "--summary",
        "AsciiDoc hybrid change",
        "--prose",
        "adoc",
        "--profile",
        "spec-driven",
        "--root",
        root,
        "--execute",
    ])?;
    assert_eq!(adoc["dry_run"], false);
    assert_eq!(adoc["mutated"], true);
    assert!(dir.path().join(".cairn/changes/alpha/change.ncl").is_file());
    assert!(dir
        .path()
        .join(".cairn/changes/alpha/design.adoc")
        .is_file());

    // Re-running on an existing change fails closed.
    let duplicate = cairn_cmd(&[
        "lifecycle",
        "new-hybrid",
        "alpha",
        "--root",
        root,
        "--execute",
    ])?;
    assert!(!duplicate.status.success());

    // --prose md --execute creates change.ncl and design.md.
    let md = cairn_json(&[
        "lifecycle",
        "new-hybrid",
        "beta",
        "--prose",
        "md",
        "--root",
        root,
        "--execute",
    ])?;
    assert_eq!(md["prose_format"], "md");
    assert_eq!(md["prose_doc"], "design.md");
    assert!(dir.path().join(".cairn/changes/beta/change.ncl").is_file());
    assert!(dir.path().join(".cairn/changes/beta/design.md").is_file());

    // --prose none --execute creates only change.ncl.
    let none = cairn_json(&[
        "lifecycle",
        "new-hybrid",
        "gamma",
        "--prose",
        "none",
        "--root",
        root,
        "--execute",
    ])?;
    assert_eq!(none["prose_format"], "none");
    assert_eq!(none["prose_doc"], Value::Null);
    assert!(dir.path().join(".cairn/changes/gamma/change.ncl").is_file());
    assert!(!dir.path().join(".cairn/changes/gamma/design.adoc").exists());
    assert!(!dir.path().join(".cairn/changes/gamma/design.md").exists());

    // `cairn status` recognizes .adoc sibling (design.adoc) gracefully.
    let status = cairn_json(&["status", "--root", root])?;
    let changes = status["changes"].as_array().ok_or("changes array")?;
    let alpha_status = changes
        .iter()
        .find(|entry| entry["name"] == "alpha")
        .ok_or("alpha in status")?;
    assert_eq!(alpha_status["has_design"], true);
    assert_eq!(alpha_status["has_proposal"], false);

    Ok(())
}

#[cfg(unix)]
#[test]
fn new_hybrid_rejects_symlinked_change_directory() -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new("new-hybrid-symlink")?;
    let root = dir.path().to_str().ok_or("utf8 root")?;
    fs::create_dir_all(dir.path().join(".cairn/changes"))?;
    let outside = TempDir::new("new-hybrid-outside")?;
    symlink(outside.path(), dir.path().join(".cairn/changes/sym-change"))?;

    let output = cairn_cmd(&[
        "lifecycle",
        "new-hybrid",
        "sym-change",
        "--root",
        root,
        "--execute",
    ])?;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("already exists or is symlinked"),
        "unexpected stderr: {stderr}"
    );
    Ok(())
}

#[test]
fn check_hybrid_evaluates_real_nickel_and_validates_prose_and_links() -> Result<(), Box<dyn Error>>
{
    let dir = TempDir::new("check-hybrid")?;
    let root = dir.path().to_str().ok_or("utf8 root")?;

    // Scaffolded adoc change passes check-hybrid cleanly via real Nickel evaluation.
    cairn_json(&[
        "lifecycle",
        "new-hybrid",
        "valid-adoc",
        "--summary",
        "Valid hybrid change",
        "--prose",
        "adoc",
        "--root",
        root,
        "--execute",
    ])?;
    let pass = cairn_json(&["lifecycle", "check-hybrid", "valid-adoc", "--root", root])?;
    assert_eq!(pass["valid"], true);
    assert_eq!(pass["verdict"], "PASS");
    assert_eq!(pass["prose_doc"], "design.adoc");
    assert!(pass["document_hash"]
        .as_str()
        .is_some_and(|h| h.len() == 64));
    assert!(pass["receipt_hash"].as_str().is_some_and(|h| h.len() == 64));
    assert_eq!(
        pass["prose_lint_diagnostics"].as_array().map(Vec::len),
        Some(0)
    );

    // Inject stray Markdown into design.adoc -> check-hybrid reports valid=false + exact line numbers.
    fs::write(
        dir.path().join(".cairn/changes/valid-adoc/design.adoc"),
        "= Title\n\n## Stray Markdown Heading\n\nUse **bold**.\n",
    )?;
    let stray = cairn_json(&["lifecycle", "check-hybrid", "valid-adoc", "--root", root])?;
    assert_eq!(stray["valid"], false);
    assert_eq!(stray["verdict"], "FAIL");
    let lint_diags = stray["prose_lint_diagnostics"]
        .as_array()
        .ok_or("prose_lint_diagnostics")?;
    assert_eq!(lint_diags.len(), 2);
    assert_eq!(lint_diags[0]["line"], 3);
    assert_eq!(lint_diags[1]["line"], 5);

    // Remove linked design.adoc -> check-hybrid reports missing prose_doc.
    fs::remove_file(dir.path().join(".cairn/changes/valid-adoc/design.adoc"))?;
    let missing_prose = cairn_json(&["lifecycle", "check-hybrid", "valid-adoc", "--root", root])?;
    assert_eq!(missing_prose["valid"], false);
    assert!(missing_prose["issues"]
        .as_array()
        .ok_or("issues")?
        .iter()
        .any(|issue| issue["code"] == "hybrid_authoring.prose_doc.unreadable"));

    // Unknown task-to-requirement link in change.ncl -> check-hybrid reports unknown requirement ref.
    let mut broken_ncl =
        fs::read_to_string(dir.path().join(".cairn/changes/valid-adoc/change.ncl"))?;
    broken_ncl = broken_ncl.replace("valid-adoc.req-1", "missing.req-99");
    fs::write(
        dir.path().join(".cairn/changes/valid-adoc/change.ncl"),
        broken_ncl,
    )?;
    // Restore valid design.adoc and break only task covers link.
    fs::write(
        dir.path().join(".cairn/changes/valid-adoc/design.adoc"),
        "= Clean Design\n",
    )?;
    let ncl_bad_link = r#"{
  schema = "cairn.hybrid-change.v1",
  id = "bad-link",
  summary = "Bad task link",
  profile = "spec-driven",
  prose_doc = "design.adoc",
  requirements = [{
    id = "bad-link.req-1",
    strength = "MUST",
    statement = "defined req",
    scenarios = [{
      id = "s1",
      given = ["g"],
      "when" = ["w"],
      "then" = ["t"],
    }],
  }],
  tasks = [{
    id = "t1",
    covers = ["nonexistent.req"],
  }],
}
"#;
    fs::create_dir_all(dir.path().join(".cairn/changes/bad-link"))?;
    fs::write(
        dir.path().join(".cairn/changes/bad-link/change.ncl"),
        ncl_bad_link,
    )?;
    fs::write(
        dir.path().join(".cairn/changes/bad-link/design.adoc"),
        "= Clean\n",
    )?;
    let bad_link_receipt = cairn_json(&["lifecycle", "check-hybrid", "bad-link", "--root", root])?;
    assert_eq!(bad_link_receipt["valid"], false);
    assert!(bad_link_receipt["issues"]
        .as_array()
        .ok_or("issues")?
        .iter()
        .any(|issue| issue["code"] == "hybrid_authoring.requirement_ref.unknown"));

    // Contract violation (unknown field) fails Nickel evaluation closed.
    fs::create_dir_all(dir.path().join(".cairn/changes/bad-contract"))?;
    fs::write(
        dir.path().join(".cairn/changes/bad-contract/change.ncl"),
        "{ schema = \"cairn.hybrid-change.v1\", id = \"bad-contract\", summary = \"x\", bogus = 1 }\n",
    )?;
    let contract_fail = cairn_cmd(&["lifecycle", "check-hybrid", "bad-contract", "--root", root])?;
    assert!(!contract_fail.status.success());

    Ok(())
}

#[test]
fn render_adoc_previews_and_writes_clean_asciidoc_for_bundle_and_hybrid(
) -> Result<(), Box<dyn Error>> {
    // 1. Preview structured bundle
    let bundle_preview = cairn_json(&[
        "lifecycle",
        "render-adoc",
        "--source",
        "fixtures/structured-lifecycle/positive-bundle.ncl",
    ])?;
    assert_eq!(bundle_preview["valid"], true);
    assert_eq!(bundle_preview["dry_run"], true);
    assert_eq!(bundle_preview["mutated"], false);
    let artifacts = bundle_preview["artifacts"]
        .as_array()
        .ok_or("bundle artifacts")?;
    assert_eq!(artifacts.len(), 2);
    assert_eq!(artifacts[0]["path"], "specs/structured-lifecycle/spec.adoc");
    assert_eq!(artifacts[1]["path"], "changes/demo-change/change.adoc");

    // 2. Write hybrid change.ncl to --out-dir and verify output passes `prose check-adoc`
    let dir = TempDir::new("render-adoc")?;
    let out_dir = dir.path().join("adoc-out");
    let out_str = out_dir.to_str().ok_or("utf8 out_dir")?;
    let rendered = cairn_json(&[
        "lifecycle",
        "render-adoc",
        "--source",
        "fixtures/hybrid-authoring/positive-change.ncl",
        "--out-dir",
        out_str,
    ])?;
    assert_eq!(rendered["valid"], true);
    assert_eq!(rendered["dry_run"], false);
    assert_eq!(rendered["mutated"], true);

    let out_file = out_dir.join("changes/hybrid-demo-change/change.adoc");
    assert!(out_file.is_file());
    let adoc_text = fs::read_to_string(&out_file)?;
    assert!(adoc_text.contains(":change-id: hybrid-demo-change"));
    assert!(adoc_text.contains(":status: in_progress"));
    assert!(adoc_text.contains(":profile: spec-driven"));
    assert!(adoc_text.contains("[[req.cairn.hybrid.fixture.valid]]"));
    assert!(adoc_text.contains("include::design.adoc[leveloffset=+1]"));
    assert!(adoc_text.contains("xref:../bootstrap-foundation/change.adoc[bootstrap-foundation]"));
    assert!(adoc_text.contains("|==="));

    // Verify rendered .adoc is 100% clean under `prose check-adoc`!
    let lint_rendered = cairn_json(&[
        "prose",
        "check-adoc",
        "changes/hybrid-demo-change/change.adoc",
        "--root",
        out_str,
    ])?;
    assert_eq!(lint_rendered["clean"], true);
    assert_eq!(lint_rendered["diagnostic_count"], 0);

    // 3. Preview hybrid spec.ncl
    let spec_preview = cairn_json(&[
        "lifecycle",
        "render-adoc",
        "--source",
        "fixtures/hybrid-authoring/positive-spec.ncl",
    ])?;
    assert_eq!(spec_preview["valid"], true);
    let spec_content = spec_preview["artifacts"][0]["preview"]
        .as_str()
        .ok_or("spec preview")?;
    assert!(spec_content.contains(":spec-id: hybrid-authoring-spec"));
    assert!(spec_content.contains("[[req.cairn.hybrid.spec.contract]]"));

    Ok(())
}

#[test]
fn prose_check_adoc_accepts_clean_and_flags_stray_markdown() -> Result<(), Box<dyn Error>> {
    // Positive fixtures
    let clean = cairn_json(&[
        "prose",
        "check-adoc",
        "fixtures/hybrid-authoring/design.adoc",
        "fixtures/hybrid-authoring/spec-notes.adoc",
    ])?;
    assert_eq!(clean["schema_version"], "cairn.prose-adoc-check.v1");
    assert_eq!(clean["advisory"], true);
    assert_eq!(clean["mutated"], false);
    assert_eq!(clean["clean"], true);
    assert_eq!(clean["diagnostic_count"], 0);

    // Negative fixture with stray Markdown
    let dirty = cairn_json(&[
        "prose",
        "check-adoc",
        "fixtures/hybrid-authoring/negative-stray-markdown.adoc",
    ])?;
    assert_eq!(dirty["clean"], false);
    assert_eq!(dirty["mutated"], false);
    assert_eq!(dirty["diagnostic_count"], 4);
    let diags = dirty["files"][0]["diagnostics"]
        .as_array()
        .ok_or("diagnostics")?;
    assert_eq!(diags[0]["code"], "adoc.stray_markdown.atx_heading");
    assert_eq!(diags[0]["line"], 1);
    assert_eq!(diags[0]["suggestion"], "= Accidental Markdown Heading");
    assert_eq!(diags[1]["code"], "adoc.stray_markdown.bold_double_asterisk");
    assert_eq!(diags[1]["line"], 3);
    assert_eq!(diags[1]["suggestion"], "*accidental bold*");
    assert_eq!(diags[2]["code"], "adoc.stray_markdown.markdown_link");
    assert_eq!(diags[2]["line"], 3);
    assert_eq!(
        diags[2]["suggestion"],
        "link:https://example.com[Markdown link]"
    );
    assert_eq!(diags[3]["code"], "adoc.stray_markdown.fenced_code_block");
    assert_eq!(diags[3]["line"], 5);
    assert_eq!(diags[3]["suggestion"], "[source,rust]\n----");

    // Reject path traversal
    let traversal = cairn_cmd(&["prose", "check-adoc", "../outside.adoc"])?;
    assert!(!traversal.status.success());

    Ok(())
}

#[cfg(unix)]
#[test]
fn check_hybrid_and_prose_check_adoc_reject_symlinks() -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new("symlinks")?;
    let outside = TempDir::new("symlinks-outside")?;
    fs::write(outside.path().join("secret.adoc"), "= Secret\n")?;
    symlink(
        outside.path().join("secret.adoc"),
        dir.path().join("linked.adoc"),
    )?;

    let root = dir.path().to_str().ok_or("utf8 root")?;
    let lint_symlink = cairn_cmd(&["prose", "check-adoc", "linked.adoc", "--root", root])?;
    assert!(!lint_symlink.status.success());

    // Symlinked prose_doc in a hybrid change is rejected by check-hybrid.
    cairn_json(&[
        "lifecycle",
        "new-hybrid",
        "sym-prose",
        "--prose",
        "adoc",
        "--root",
        root,
        "--execute",
    ])?;
    let linked_design = dir.path().join(".cairn/changes/sym-prose/design.adoc");
    fs::remove_file(&linked_design)?;
    symlink(outside.path().join("secret.adoc"), &linked_design)?;

    let check_receipt = cairn_json(&["lifecycle", "check-hybrid", "sym-prose", "--root", root])?;
    assert_eq!(check_receipt["valid"], false);
    assert!(check_receipt["issues"]
        .as_array()
        .ok_or("issues")?
        .iter()
        .any(|issue| issue["code"] == "hybrid_authoring.prose_doc.unreadable"));

    // Symlinked --out-dir in render-adoc is rejected.
    let link_out = dir.path().join("out-link");
    symlink(outside.path(), &link_out)?;
    let render_sym = cairn_cmd(&[
        "lifecycle",
        "render-adoc",
        "--source",
        "fixtures/hybrid-authoring/positive-change.ncl",
        "--out-dir",
        link_out.to_str().ok_or("utf8 link_out")?,
    ])?;
    assert!(!render_sym.status.success());

    Ok(())
}

#[test]
fn hybrid_commands_reject_invalid_options_and_support_advisory_prose_check_adoc(
) -> Result<(), Box<dyn Error>> {
    for bad in [
        &["lifecycle", "render-adoc", "--source", "x", "--bogus"][..],
        &["lifecycle", "render-adoc", "--source"][..],
        &["lifecycle", "new-hybrid", "demo", "--bogus"][..],
        &["lifecycle", "new-hybrid", "demo", "--prose", "rst"][..],
        &["lifecycle", "check-hybrid", "demo", "--bogus"][..],
        &["prose", "check-adoc", "--bogus", "a.adoc"][..],
        &["prose", "check-adoc"][..],
    ] {
        let output = cairn_cmd(bad)?;
        assert!(!output.status.success(), "{bad:?} unexpectedly succeeded");
    }

    let advisory = cairn_json(&[
        "advisory",
        "prose",
        "check-adoc",
        "fixtures/hybrid-authoring/design.adoc",
    ])?;
    assert_eq!(advisory["clean"], true);
    assert_eq!(advisory["advisory"], true);
    assert_eq!(advisory["mutated"], false);

    Ok(())
}
