use std::{
    collections::BTreeSet,
    error::Error,
    fs, io,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use cairn_core::{
    blake3_hex, canonical_json_hash, changes_dir, hybrid_document_hash, hybrid_issue_json,
    lint_adoc_stray_markdown, parse_hybrid_change_document_with_external, render_hybrid_value_adoc,
    scaffold_hybrid_change_ncl, scaffold_prose_doc, specs_dir, validate_change_name,
    AdocLintDiagnostic, HybridAuthoringIssue, ProseFormat,
};
use serde_json::{json, Value};

use crate::{
    nickel_export_boundary::{export_json_dual_run, export_json_dual_run_with_contract},
    support::{
        detect_layout, path_string, print_json, read_bounded_text_no_symlink, with_receipt_hash,
        CapabilityRoot, CapabilityRootKind,
    },
};

const MAX_HYBRID_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ADOC_LINT_FILES: usize = 64;
const HYBRID_CONTRACTS_NCL: &str =
    include_str!("../../../cairn-policy/hybrid-change-contracts.ncl");
const HYBRID_RENDER_RECEIPT_SCHEMA: &str = "cairn.hybrid-authoring.render-receipt.v1";
const HYBRID_NEW_RECEIPT_SCHEMA: &str = "cairn.hybrid-authoring.new-receipt.v1";
const HYBRID_CHECK_RECEIPT_SCHEMA: &str = "cairn.hybrid-authoring.check-receipt.v1";
const PROSE_ADOC_CHECK_SCHEMA: &str = "cairn.prose-adoc-check.v1";

static STAGE_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) fn run_render_adoc(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let parsed = parse_render_adoc_args(&args)?;
    let source_path = Path::new(&parsed.source);
    let source_text =
        read_bounded_text_no_symlink(source_path, MAX_HYBRID_BYTES, "hybrid lifecycle source")?;
    let is_nickel = source_path.extension().and_then(|ext| ext.to_str()) == Some("ncl");
    let value: Value = if is_nickel {
        evaluate_hybrid_ncl_source(source_path, source_text.as_bytes(), None)?
    } else {
        serde_json::from_str(&source_text)?
    };

    let (artifacts, issues) = match render_hybrid_value_adoc(&value) {
        Ok(artifacts) => (artifacts, Vec::new()),
        Err(issues) => (Vec::new(), issues),
    };

    let mut artifact_entries = Vec::with_capacity(artifacts.len());
    let mut mutated = false;
    if issues.is_empty() {
        if let Some(out_dir) = parsed.out_dir.as_deref() {
            ensure_dir_nofollow(Path::new(out_dir))?;
            let out_root = CapabilityRoot::open_nofollow(
                CapabilityRootKind::EvidenceBundle,
                Path::new(out_dir),
            )?;
            for artifact in &artifacts {
                publish_exclusive_atomic(
                    &out_root,
                    Path::new(&artifact.path),
                    artifact.content.as_bytes(),
                    true,
                )?;
                mutated = true;
            }
        }
        for artifact in &artifacts {
            let mut entry = json!({
                "path": artifact.path,
                "hash": blake3_hex(artifact.content.as_bytes()),
            });
            if parsed.out_dir.is_none() {
                entry["preview"] = Value::String(artifact.content.clone());
            }
            artifact_entries.push(entry);
        }
    }

    let valid = issues.is_empty() && !artifact_entries.is_empty();
    let issue_json = issues.iter().map(hybrid_issue_json).collect::<Vec<_>>();
    print_json(with_receipt_hash(json!({
        "schema": HYBRID_RENDER_RECEIPT_SCHEMA,
        "command": "lifecycle render-adoc",
        "source": parsed.source,
        "source_format": if is_nickel { "nickel" } else { "json" },
        "document_hash": hybrid_document_hash(&value),
        "dry_run": parsed.out_dir.is_none(),
        "mutated": mutated,
        "artifacts": artifact_entries,
        "issues": issue_json,
        "valid": valid,
        "verdict": if valid { "PASS" } else { "FAIL" },
    })))
}

pub(crate) fn run_new_hybrid(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let parsed = parse_new_hybrid_args(&args)?;
    validate_change_name(&parsed.name)?;
    if !is_stable_id(&parsed.profile) {
        return Err(format!("invalid hybrid profile id: {}", parsed.profile).into());
    }
    if parsed.summary.trim().is_empty() {
        return Err("hybrid summary must not be empty".into());
    }

    let root_path = PathBuf::from(&parsed.root);
    let root = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &root_path)?;
    let layout = detect_layout(&root_path).layout;
    let changes_rel = PathBuf::from(changes_dir(layout));
    let change_rel = changes_rel.join(&parsed.name);

    reject_existing_or_symlinked_change(&root, &changes_rel, &change_rel)?;

    let prose_filename = parsed
        .prose_format
        .map(ProseFormat::default_design_filename);
    let change_ncl = scaffold_hybrid_change_ncl(
        &parsed.name,
        &parsed.summary,
        &parsed.profile,
        prose_filename,
    );
    let prose_doc_content = parsed
        .prose_format
        .map(|fmt| scaffold_prose_doc(&parsed.name, &parsed.summary, fmt));

    let change_ncl_rel = change_rel.join("change.ncl");
    let mut file_entries = vec![json!({
        "path": portable_rel_string(&change_ncl_rel),
        "blake3": blake3_hex(change_ncl.as_bytes()),
    })];
    if let (Some(prose_name), Some(prose_body)) = (prose_filename, prose_doc_content.as_deref()) {
        file_entries.push(json!({
            "path": portable_rel_string(&change_rel.join(prose_name)),
            "blake3": blake3_hex(prose_body.as_bytes()),
        }));
    }

    if parsed.execute {
        ensure_relative_dir_nofollow(&root, &changes_rel)?;
        let changes_cap = root.open_dir_nofollow(&changes_rel)?;
        changes_cap.create_dir(&parsed.name)?;
        publish_exclusive_atomic(&root, &change_ncl_rel, change_ncl.as_bytes(), false)?;
        if let (Some(prose_name), Some(prose_body)) = (prose_filename, prose_doc_content.as_deref())
        {
            publish_exclusive_atomic(
                &root,
                &change_rel.join(prose_name),
                prose_body.as_bytes(),
                false,
            )?;
        }
    }

    let prose_label = match parsed.prose_format {
        Some(ProseFormat::Adoc) => "adoc",
        Some(ProseFormat::Md) => "md",
        None => "none",
    };

    print_json(with_receipt_hash(json!({
        "schema": HYBRID_NEW_RECEIPT_SCHEMA,
        "command": "lifecycle new-hybrid",
        "change": parsed.name,
        "summary": parsed.summary,
        "profile": parsed.profile,
        "prose_format": prose_label,
        "prose_doc": prose_filename,
        "dry_run": !parsed.execute,
        "mutated": parsed.execute,
        "files": file_entries,
        "valid": true,
        "verdict": "PASS",
    })))
}

pub(crate) fn run_check_hybrid(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let parsed = parse_check_hybrid_args(&args)?;
    validate_change_name(&parsed.name)?;
    let root_path = PathBuf::from(&parsed.root);
    let root = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &root_path)?;
    let layout = detect_layout(&root_path).layout;
    let change_rel = PathBuf::from(changes_dir(layout)).join(&parsed.name);
    let change_ncl_rel = change_rel.join("change.ncl");

    let ncl_bytes = root.read_bounded(&change_ncl_rel, MAX_HYBRID_BYTES)?;
    let exported =
        evaluate_hybrid_ncl_source(&root_path.join(&change_ncl_rel), &ncl_bytes, Some("Change"))?;
    let external_reqs = collect_accepted_requirement_ids(&root, Path::new(&specs_dir(layout)))?;

    let mut issues: Vec<HybridAuthoringIssue> = Vec::new();
    let mut prose_doc_rel: Option<String> = None;
    let mut prose_doc_blake3: Option<String> = None;
    let mut prose_lint_diagnostics: Vec<AdocLintDiagnostic> = Vec::new();

    match parse_hybrid_change_document_with_external(&exported, &external_reqs) {
        Ok(doc) => {
            if let Some(prose_ref) = doc.prose_doc.as_deref() {
                prose_doc_rel = Some(prose_ref.to_string());
                let prose_rel = change_rel.join(prose_ref);
                match root.read_bounded(&prose_rel, MAX_HYBRID_BYTES) {
                    Ok(bytes) => {
                        prose_doc_blake3 = Some(blake3_hex(&bytes));
                        match String::from_utf8(bytes) {
                            Ok(text) => {
                                if prose_ref.ends_with(".adoc") {
                                    prose_lint_diagnostics = lint_adoc_stray_markdown(&text);
                                    for diag in &prose_lint_diagnostics {
                                        issues.push(HybridAuthoringIssue {
                                            code: diag.code.clone(),
                                            message: format!(
                                                "line {}: {} (suggestion: {})",
                                                diag.line, diag.message, diag.suggestion
                                            ),
                                            field_path: format!("prose_doc:{}", diag.line),
                                        });
                                    }
                                }
                            }
                            Err(err) => issues.push(HybridAuthoringIssue {
                                code: "hybrid_authoring.prose_doc.invalid_utf8".to_string(),
                                message: format!("linked prose_doc is not valid UTF-8: {err}"),
                                field_path: "prose_doc".to_string(),
                            }),
                        }
                    }
                    Err(err) => issues.push(HybridAuthoringIssue {
                        code: "hybrid_authoring.prose_doc.unreadable".to_string(),
                        message: format!(
                            "linked prose_doc `{}` could not be read: {err}",
                            portable_rel_string(&prose_rel)
                        ),
                        field_path: "prose_doc".to_string(),
                    }),
                }
            }
        }
        Err(validation_issues) => issues.extend(validation_issues),
    }

    let valid = issues.is_empty();
    let issue_json = issues.iter().map(hybrid_issue_json).collect::<Vec<_>>();
    print_json(with_receipt_hash(json!({
        "schema": HYBRID_CHECK_RECEIPT_SCHEMA,
        "command": "lifecycle check-hybrid",
        "change": parsed.name,
        "source": portable_rel_string(&change_ncl_rel),
        "document_hash": hybrid_document_hash(&exported),
        "prose_doc": prose_doc_rel,
        "prose_doc_blake3": prose_doc_blake3,
        "prose_lint_diagnostics": prose_lint_diagnostics,
        "issues": issue_json,
        "valid": valid,
        "verdict": if valid { "PASS" } else { "FAIL" },
    })))
}

pub(crate) fn run_prose_check_adoc(args: &[String]) -> Result<(), Box<dyn Error>> {
    let parsed = parse_prose_check_adoc_args(args)?;
    let root =
        CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, Path::new(&parsed.root))?;

    let mut file_reports = Vec::with_capacity(parsed.files.len());
    let mut total_diagnostics = 0usize;

    for file in &parsed.files {
        let relative = root.relative(Path::new(file))?;
        let display = portable_rel_string(&relative);
        let bytes = root.read_bounded(&relative, MAX_HYBRID_BYTES)?;
        let text = String::from_utf8(bytes)?;
        let content_blake3 = blake3_hex(text.as_bytes());
        let diagnostics = lint_adoc_stray_markdown(&text);
        total_diagnostics += diagnostics.len();
        file_reports.push(json!({
            "path": display,
            "content_blake3": content_blake3,
            "diagnostic_count": diagnostics.len(),
            "diagnostics": diagnostics,
        }));
    }

    let mut report = json!({
        "schema_version": PROSE_ADOC_CHECK_SCHEMA,
        "advisory": true,
        "mutated": false,
        "files": file_reports,
        "diagnostic_count": total_diagnostics,
        "clean": total_diagnostics == 0,
    });
    report["report_blake3"] = Value::String(canonical_json_hash(&report));
    print_json(report)
}

struct RenderAdocArgs {
    source: String,
    out_dir: Option<String>,
}

fn parse_render_adoc_args(args: &[String]) -> Result<RenderAdocArgs, Box<dyn Error>> {
    let mut source = None;
    let mut out_dir = None;
    let mut idx = 0;
    while idx < args.len() {
        let token = &args[idx];
        match token.as_str() {
            "--source" => {
                let value = next_option_value(args, idx, "--source")?;
                set_unique(&mut source, value, "--source")?;
                idx += 2;
            }
            "--out-dir" => {
                let value = next_option_value(args, idx, "--out-dir")?;
                set_unique(&mut out_dir, value, "--out-dir")?;
                idx += 2;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option: {other}").into());
            }
            other => {
                return Err(format!("unexpected positional argument: {other}").into());
            }
        }
    }
    Ok(RenderAdocArgs {
        source: source.ok_or("lifecycle render-adoc requires --source")?,
        out_dir,
    })
}

struct NewHybridArgs {
    name: String,
    summary: String,
    prose_format: Option<ProseFormat>,
    profile: String,
    root: String,
    execute: bool,
}

fn parse_new_hybrid_args(args: &[String]) -> Result<NewHybridArgs, Box<dyn Error>> {
    let mut name: Option<String> = None;
    let mut summary: Option<String> = None;
    let mut prose: Option<String> = None;
    let mut profile: Option<String> = None;
    let mut root: Option<String> = None;
    let mut execute = false;
    let mut idx = 0;
    while idx < args.len() {
        let token = &args[idx];
        match token.as_str() {
            "--execute" => {
                if execute {
                    return Err("duplicate option: --execute".into());
                }
                execute = true;
                idx += 1;
            }
            "--summary" => {
                let value = next_option_value(args, idx, "--summary")?;
                set_unique(&mut summary, value, "--summary")?;
                idx += 2;
            }
            "--prose" => {
                let value = next_option_value(args, idx, "--prose")?;
                set_unique(&mut prose, value, "--prose")?;
                idx += 2;
            }
            "--profile" => {
                let value = next_option_value(args, idx, "--profile")?;
                set_unique(&mut profile, value, "--profile")?;
                idx += 2;
            }
            "--root" => {
                let value = next_option_value(args, idx, "--root")?;
                set_unique(&mut root, value, "--root")?;
                idx += 2;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option: {other}").into());
            }
            positional => {
                if name.is_some() {
                    return Err(format!("unexpected positional argument: {positional}").into());
                }
                name = Some(positional.to_string());
                idx += 1;
            }
        }
    }
    let name = name.ok_or(
        "usage: cairn lifecycle new-hybrid <name> [--summary TEXT] [--prose adoc|md|none] [--profile PROFILE] [--root PATH] [--execute]",
    )?;
    let prose_format = match prose.as_deref().unwrap_or("adoc") {
        "adoc" => Some(ProseFormat::Adoc),
        "md" => Some(ProseFormat::Md),
        "none" => None,
        other => return Err(format!("--prose must be adoc, md, or none; got {other:?}").into()),
    };
    let summary = summary.unwrap_or_else(|| format!("Hybrid change {name}."));
    let profile = profile.unwrap_or_else(|| "spec-driven".to_string());
    let root = root.unwrap_or_else(|| ".".to_string());
    Ok(NewHybridArgs {
        name,
        summary,
        prose_format,
        profile,
        root,
        execute,
    })
}

struct CheckHybridArgs {
    name: String,
    root: String,
}

fn parse_check_hybrid_args(args: &[String]) -> Result<CheckHybridArgs, Box<dyn Error>> {
    let mut name: Option<String> = None;
    let mut root: Option<String> = None;
    let mut idx = 0;
    while idx < args.len() {
        let token = &args[idx];
        match token.as_str() {
            "--root" => {
                let value = next_option_value(args, idx, "--root")?;
                set_unique(&mut root, value, "--root")?;
                idx += 2;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option: {other}").into());
            }
            positional => {
                if name.is_some() {
                    return Err(format!("unexpected positional argument: {positional}").into());
                }
                name = Some(positional.to_string());
                idx += 1;
            }
        }
    }
    let name = name.ok_or("usage: cairn lifecycle check-hybrid <name> [--root PATH]")?;
    Ok(CheckHybridArgs {
        name,
        root: root.unwrap_or_else(|| ".".to_string()),
    })
}

struct ProseCheckAdocArgs {
    root: String,
    files: Vec<String>,
}

fn parse_prose_check_adoc_args(args: &[String]) -> Result<ProseCheckAdocArgs, Box<dyn Error>> {
    let mut root: Option<String> = None;
    let mut files = Vec::new();
    let mut idx = 0;
    while idx < args.len() {
        let token = &args[idx];
        match token.as_str() {
            "--root" => {
                let value = next_option_value(args, idx, "--root")?;
                set_unique(&mut root, value, "--root")?;
                idx += 2;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option: {other}").into());
            }
            file => {
                files.push(file.to_string());
                if files.len() > MAX_ADOC_LINT_FILES {
                    return Err("prose check-adoc accepts at most 64 files".into());
                }
                idx += 1;
            }
        }
    }
    if files.is_empty() {
        return Err("usage: cairn prose check-adoc FILE... [--root PATH]".into());
    }
    Ok(ProseCheckAdocArgs {
        root: root.unwrap_or_else(|| ".".to_string()),
        files,
    })
}

fn next_option_value(args: &[String], idx: usize, flag: &str) -> Result<String, Box<dyn Error>> {
    args.get(idx + 1)
        .filter(|value| !value.is_empty() && !value.starts_with('-'))
        .cloned()
        .ok_or_else(|| format!("{flag} requires a value").into())
}

fn set_unique(
    target: &mut Option<String>,
    value: String,
    flag: &str,
) -> Result<(), Box<dyn Error>> {
    if target.is_some() {
        return Err(format!("duplicate option: {flag}").into());
    }
    *target = Some(value);
    Ok(())
}

fn evaluate_hybrid_ncl_source(
    source_path: &Path,
    source_bytes: &[u8],
    expected_contract: Option<&str>,
) -> Result<Value, Box<dyn Error>> {
    let source_text = std::str::from_utf8(source_bytes)?;
    if source_text.contains("import \"") {
        if let Some(rel) = relative_to_cwd(source_path)? {
            let output_dest = PathBuf::from("target").join(format!(
                "cairn-hybrid-export-{}-{}.json",
                std::process::id(),
                STAGE_SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            let exported =
                export_json_dual_run("cairn.hybrid-authoring", &rel, &output_dest, false)?;
            return Ok(serde_json::from_slice(&exported.bytes)?);
        }
    }

    let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let stage = PathBuf::from("target")
        .join("cairn-hybrid-authoring-stage")
        .join(format!("{}-{seq}", std::process::id()));
    let _guard = StageDirGuard(stage.clone());
    fs::create_dir_all(&stage)?;

    let staged_source = stage.join("source.ncl");
    let staged_contracts = stage.join("hybrid-change-contracts.ncl");
    let staged_output = stage.join("output.json");
    fs::write(&staged_source, source_bytes)?;
    fs::write(&staged_contracts, HYBRID_CONTRACTS_NCL.as_bytes())?;

    let export = if let Some(contract_field) = expected_contract {
        let staged_contract = stage.join("selected-contract.ncl");
        let contract = format!(
            "let contracts = import \"hybrid-change-contracts.ncl\" in contracts.{contract_field}\n"
        );
        fs::write(&staged_contract, contract)?;
        export_json_dual_run_with_contract(
            "cairn.hybrid-authoring",
            &staged_source,
            &staged_output,
            &staged_contract,
            false,
        )?
    } else {
        export_json_dual_run(
            "cairn.hybrid-authoring",
            &staged_source,
            &staged_output,
            false,
        )?
    };
    Ok(serde_json::from_slice(&export.bytes)?)
}

fn relative_to_cwd(path: &Path) -> Result<Option<PathBuf>, Box<dyn Error>> {
    if !path.is_absolute() {
        return Ok(Some(path.to_path_buf()));
    }
    let cwd = std::env::current_dir()?;
    Ok(path.strip_prefix(&cwd).ok().map(Path::to_path_buf))
}

struct StageDirGuard(PathBuf);

impl Drop for StageDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn reject_existing_or_symlinked_change(
    root: &CapabilityRoot,
    changes_rel: &Path,
    change_rel: &Path,
) -> Result<(), Box<dyn Error>> {
    let mut current = PathBuf::new();
    for component in changes_rel.components() {
        if let Component::Normal(segment) = component {
            current.push(segment);
            match root.metadata_nofollow(&current) {
                Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                    return Err(format!(
                        "lifecycle directory must be a non-symlink directory: {}",
                        portable_rel_string(&current)
                    )
                    .into());
                }
                Ok(_) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(err) => return Err(err.into()),
            }
        }
    }
    match root.metadata_nofollow(change_rel) {
        Ok(_) => Err(format!(
            "hybrid change already exists or is symlinked: {}",
            portable_rel_string(change_rel)
        )
        .into()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn ensure_dir_nofollow(path: &Path) -> Result<(), Box<dyn Error>> {
    let absolute = std::path::absolute(path)?;
    let anchor = absolute
        .ancestors()
        .last()
        .ok_or("directory path requires an anchor")?;
    let mut dir = cap_std::fs::Dir::open_ambient_dir(anchor, cap_std::ambient_authority())?;
    for component in absolute.components() {
        if let Component::Normal(segment) = component {
            use cap_fs_ext::DirExt;
            match dir.symlink_metadata(segment) {
                Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                    return Err(format!(
                        "output directory component must not be a symlink: {}",
                        segment.to_string_lossy()
                    )
                    .into());
                }
                Ok(_) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => dir.create_dir(segment)?,
                Err(err) => return Err(err.into()),
            }
            dir = dir.open_dir_nofollow(segment)?;
        }
    }
    Ok(())
}

fn ensure_relative_dir_nofollow(
    root: &CapabilityRoot,
    relative: &Path,
) -> Result<(), Box<dyn Error>> {
    let mut current = PathBuf::new();
    for component in relative.components() {
        if let Component::Normal(segment) = component {
            current.push(segment);
            match root.metadata_nofollow(&current) {
                Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                    return Err(format!(
                        "directory component must be a non-symlink directory: {}",
                        portable_rel_string(&current)
                    )
                    .into());
                }
                Ok(_) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => root.create_dir(&current)?,
                Err(err) => return Err(err.into()),
            }
        }
    }
    Ok(())
}

fn publish_exclusive_atomic(
    root: &CapabilityRoot,
    relative: &Path,
    bytes: &[u8],
    allow_replace: bool,
) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = relative
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        ensure_relative_dir_nofollow(root, parent)?;
    }

    match root.metadata_nofollow(relative) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "refusing to write to symlink destination: {}",
                portable_rel_string(relative)
            )
            .into());
        }
        Ok(_) if !allow_replace => {
            return Err(format!(
                "destination already exists: {}",
                portable_rel_string(relative)
            )
            .into());
        }
        Ok(meta) if !meta.is_file() => {
            return Err(format!(
                "destination is not a regular file: {}",
                portable_rel_string(relative)
            )
            .into());
        }
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }

    let leaf = relative
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("destination requires a UTF-8 file name")?;
    let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_rel =
        relative.with_file_name(format!(".{leaf}.cairn-tmp-{}-{seq}", std::process::id()));
    root.write_new(&temp_rel, bytes)?;
    if let Err(err) = root.rename(&temp_rel, root, relative) {
        let _ = root.remove_file(&temp_rel);
        return Err(err.into());
    }
    let readback = root.read_bounded(relative, bytes.len() as u64 + 1)?;
    if readback != bytes {
        return Err("atomic write readback mismatch".into());
    }
    Ok(())
}

fn collect_accepted_requirement_ids(
    root: &CapabilityRoot,
    specs_rel: &Path,
) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut ids = BTreeSet::new();
    match root.metadata_nofollow(specs_rel) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err("specs directory must be a non-symlink directory".into()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(ids),
        Err(err) => return Err(err.into()),
    }

    let mut dirs = vec![specs_rel.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries = root.entries_bounded(&dir, 4096)?;
        for entry in entries {
            let child = dir.join(entry.file_name());
            if entry.file_type().is_symlink() {
                continue;
            }
            if entry.file_type().is_dir() {
                dirs.push(child);
            } else if child.file_name().is_some_and(|name| name == "spec.md") {
                if let Ok(bytes) = root.read_bounded(&child, MAX_HYBRID_BYTES) {
                    if let Ok(text) = std::str::from_utf8(&bytes) {
                        extract_r_markers(text, &mut ids);
                    }
                }
            }
        }
    }
    Ok(ids)
}

fn extract_r_markers(text: &str, out: &mut BTreeSet<String>) {
    let mut rest = text;
    while let Some(pos) = rest.find("r[") {
        let after = &rest[pos + 2..];
        let Some(end) = after.find(']') else {
            break;
        };
        let marker = after[..end].trim();
        if !marker.is_empty()
            && marker
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        {
            out.insert(marker.to_string());
        }
        rest = &after[end + 1..];
    }
}

fn is_stable_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn portable_rel_string(path: &Path) -> String {
    path_string(path).replace('\\', "/")
}
