use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Component, Path, PathBuf},
};

use nickel_export_core::{
    build_receipt, ArtifactMaterial, Diagnostic, DiagnosticSeverity, EvaluationObservation,
    EvaluatorDescriptor, ExportFormat, ExportRequest, ImportPathPolicy, REQUEST_SCHEMA,
};

use crate::support::{
    create_private_temp_dir_in, path_string, run_bounded_command, BoundedExecResult,
    DEFAULT_STDERR_MAX_BYTES, DEFAULT_STDOUT_MAX_BYTES, DEFAULT_TOOL_TIMEOUT_MS,
};

pub(crate) const STANDALONE_SOURCE_REVISION: &str = "257fafc1c746f1faf156207043a4c826bfb16d49";
// r[impl cairn.nickel_toolchain.cohort] r[impl cairn.nickel_toolchain.lockfile]
pub(crate) const NICKEL_EVALUATOR_SOURCE_REVISION: &str =
    "1320a983e6c3d1e2fb53dd2464b084b4903b1426";
pub(crate) const NICKEL_EVALUATOR_IDENTITY: &str =
    "github:nickel-lang/nickel@1320a983e6c3d1e2fb53dd2464b084b4903b1426";
pub(crate) const NICKEL_EVALUATOR_VERSION: &str = "nickel-lang-cli-1.17.0";
const EXPORT_FORMAT_OPTION: &str = "format=json";
const SOURCE_REVISION_OPTION_PREFIX: &str = "source-revision=";
const EXPORTER_SOURCE_REVISION_OPTION_PREFIX: &str = "exporter-source-revision=";
const GIT_SHA_HEX_LENGTH: usize = 40;

#[derive(Debug)]
pub(crate) struct DualRunExport {
    pub(crate) bytes: Vec<u8>,
}

#[derive(Debug)]
struct OwnedDependency {
    path: String,
    bytes: Vec<u8>,
}

pub(crate) fn export_json_dual_run(
    family_id: &str,
    source: &Path,
    destination: &Path,
    allow_reviewed_secret_markers: bool,
) -> Result<DualRunExport, Box<dyn Error>> {
    export_json_dual_run_inner(
        family_id,
        source,
        destination,
        None,
        allow_reviewed_secret_markers,
    )
}

pub(crate) fn export_json_dual_run_with_contract(
    family_id: &str,
    source: &Path,
    destination: &Path,
    contract: &Path,
    allow_reviewed_secret_markers: bool,
) -> Result<DualRunExport, Box<dyn Error>> {
    export_json_dual_run_inner(
        family_id,
        source,
        destination,
        Some(contract),
        allow_reviewed_secret_markers,
    )
}

fn export_json_dual_run_inner(
    family_id: &str,
    source: &Path,
    destination: &Path,
    contract: Option<&Path>,
    allow_reviewed_secret_markers: bool,
) -> Result<DualRunExport, Box<dyn Error>> {
    validate_pinned_cohort(
        STANDALONE_SOURCE_REVISION,
        NICKEL_EVALUATOR_SOURCE_REVISION,
        NICKEL_EVALUATOR_IDENTITY,
        NICKEL_EVALUATOR_VERSION,
    )?;
    let source_path = portable_relative_path(source)?;
    let destination_path = portable_relative_path(destination)?;
    reject_symlink_components(source)?;
    reject_symlink_components(destination)?;
    let source_bytes = fs::read(source)?;
    let mut dependencies = load_declared_dependencies(source, &source_bytes)?;
    let contract_path = if let Some(contract) = contract {
        reject_symlink_components(contract)?;
        let bytes = fs::read(contract)?;
        dependencies.extend(load_declared_dependencies(contract, &bytes)?);
        dependencies.push(OwnedDependency {
            path: portable_relative_path(contract)?,
            bytes,
        });
        dependencies.sort_by(|left, right| left.path.cmp(&right.path));
        dependencies.dedup_by(|left, right| left.path == right.path);
        portable_relative_path(contract)?
    } else {
        String::new()
    };

    let request = ExportRequest {
        schema: REQUEST_SCHEMA.to_string(),
        family_id: family_id.to_string(),
        source: source_path.clone(),
        dependencies: dependencies
            .iter()
            .map(|dependency| dependency.path.clone())
            .collect(),
        import_paths: Vec::new(),
        selector: String::new(),
        contract: contract_path,
        format: ExportFormat::Json,
        destination: destination_path.clone(),
        allow_secret_material: allow_reviewed_secret_markers,
    };
    let legacy = run_nickel(source, contract)?;
    let standalone = run_standalone_shell(&request)?;
    require_matching_observations(&legacy, &standalone)?;

    let dependency_material = dependencies
        .iter()
        .map(|dependency| ArtifactMaterial {
            path: dependency.path.as_str(),
            bytes: dependency.bytes.as_slice(),
        })
        .collect();
    let evaluator = EvaluatorDescriptor {
        identity: NICKEL_EVALUATOR_IDENTITY.to_string(),
        version: NICKEL_EVALUATOR_VERSION.to_string(),
        options: vec![
            EXPORT_FORMAT_OPTION.to_string(),
            format!("{SOURCE_REVISION_OPTION_PREFIX}{NICKEL_EVALUATOR_SOURCE_REVISION}"),
            format!("{EXPORTER_SOURCE_REVISION_OPTION_PREFIX}{STANDALONE_SOURCE_REVISION}"),
        ],
        import_path_policy: ImportPathPolicy::DeclaredOnly,
    };
    let observation = EvaluationObservation {
        request: &request,
        source: ArtifactMaterial {
            path: source_path.as_str(),
            bytes: source_bytes.as_slice(),
        },
        dependencies: dependency_material,
        output: ArtifactMaterial {
            path: destination_path.as_str(),
            bytes: standalone.stdout.as_slice(),
        },
        evaluator: &evaluator,
        observed_dependencies: Vec::new(),
        diagnostics: diagnostics_from_output(&standalone),
    };
    let _receipt = build_receipt(&observation)
        .map_err(|error| format!("standalone Nickel export admission failed: {error:?}"))?;

    Ok(DualRunExport {
        bytes: legacy.stdout,
    })
}

fn validate_pinned_cohort(
    exporter_revision: &str,
    evaluator_revision: &str,
    evaluator_identity: &str,
    evaluator_version: &str,
) -> Result<(), Box<dyn Error>> {
    let exporter_revision_is_hex = exporter_revision.len() == GIT_SHA_HEX_LENGTH
        && exporter_revision
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase());
    if !exporter_revision_is_hex {
        return Err("standalone Nickel export source must use an exact Git revision".into());
    }
    let evaluator_revision_is_hex = evaluator_revision.len() == GIT_SHA_HEX_LENGTH
        && evaluator_revision
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase());
    if !evaluator_revision_is_hex
        || evaluator_revision != NICKEL_EVALUATOR_SOURCE_REVISION
        || evaluator_identity != NICKEL_EVALUATOR_IDENTITY
        || evaluator_version != NICKEL_EVALUATOR_VERSION
    {
        return Err("Nickel evaluator cohort drift".into());
    }
    Ok(())
}

fn run_standalone_shell(request: &ExportRequest) -> Result<BoundedExecResult, Box<dyn Error>> {
    let base_relative = PathBuf::from("target").join("cairn-nickel-export-observation");
    reject_symlink_components(&base_relative)?;
    fs::create_dir_all(&base_relative)?;
    let scratch_relative = create_private_temp_dir_in(&base_relative, "run")?;
    let request_path = scratch_relative.join("request.json");
    let output_path = scratch_relative.join("output.json");
    let manifest_path = scratch_relative.join("manifest.json");
    let mut isolated_request = request.clone();
    isolated_request.destination = portable_relative_path(&output_path)?;
    fs::write(&request_path, serde_json::to_vec_pretty(&isolated_request)?)?;

    let write_args = vec![
        "export".to_string(),
        "--spec".to_string(),
        path_string(&request_path),
        "--root".to_string(),
        ".".to_string(),
        "--evaluator".to_string(),
        "nickel".to_string(),
        "--evaluator-identity".to_string(),
        NICKEL_EVALUATOR_IDENTITY.to_string(),
        "--evaluator-version".to_string(),
        NICKEL_EVALUATOR_VERSION.to_string(),
        "--manifest".to_string(),
        path_string(&manifest_path),
        "--write".to_string(),
    ];
    let write = run_bounded_command(
        "nickel-export",
        &write_args,
        None,
        DEFAULT_TOOL_TIMEOUT_MS,
        DEFAULT_STDOUT_MAX_BYTES,
        DEFAULT_STDERR_MAX_BYTES,
    )?;
    if !write.success {
        let _ = fs::remove_dir_all(&scratch_relative);
        return Ok(write);
    }
    let bytes = fs::read(&output_path)?;
    let check_args = vec![
        "export".to_string(),
        "--spec".to_string(),
        path_string(&request_path),
        "--root".to_string(),
        ".".to_string(),
        "--evaluator".to_string(),
        "nickel".to_string(),
        "--evaluator-identity".to_string(),
        NICKEL_EVALUATOR_IDENTITY.to_string(),
        "--evaluator-version".to_string(),
        NICKEL_EVALUATOR_VERSION.to_string(),
        "--manifest".to_string(),
        path_string(&manifest_path),
        "--check".to_string(),
    ];
    let check = run_bounded_command(
        "nickel-export",
        &check_args,
        None,
        DEFAULT_TOOL_TIMEOUT_MS,
        DEFAULT_STDOUT_MAX_BYTES,
        DEFAULT_STDERR_MAX_BYTES,
    )?;
    let mut stderr = write.stderr;
    stderr.extend(check.stderr);
    let _ = fs::remove_dir_all(&scratch_relative);
    Ok(BoundedExecResult {
        success: check.success,
        exit_code: check.exit_code,
        stdout: bytes,
        stderr,
        stdout_truncated: check.stdout_truncated,
        stderr_truncated: write.stderr_truncated || check.stderr_truncated,
        timed_out: write.timed_out || check.timed_out,
    })
}

fn safe_nickel_file_arg(path: &Path) -> Result<String, Box<dyn Error>> {
    let raw = path_string(path);
    if raw.is_empty() {
        return Err("nickel file path must not be empty".into());
    }
    let normalized = if path.is_absolute() || raw.starts_with("./") {
        raw
    } else {
        format!("./{raw}")
    };
    if normalized.starts_with('-') {
        return Err(format!("unsafe nickel file path argument: {normalized}").into());
    }
    Ok(normalized)
}

fn run_nickel(source: &Path, contract: Option<&Path>) -> Result<BoundedExecResult, Box<dyn Error>> {
    let mut args = vec![
        "export".to_string(),
        "--format".to_string(),
        "json".to_string(),
    ];
    if let Some(contract) = contract {
        args.push("--apply-contract".to_string());
        args.push(safe_nickel_file_arg(contract)?);
    }
    // Nickel treats `--` as Customize Mode (reading stdin when no files precede `--`),
    // so prevent option injection by normalizing relative paths with `./` and rejecting `-*`.
    args.push(safe_nickel_file_arg(source)?);
    let output = run_bounded_command(
        "nickel",
        &args,
        None,
        DEFAULT_TOOL_TIMEOUT_MS,
        DEFAULT_STDOUT_MAX_BYTES,
        DEFAULT_STDERR_MAX_BYTES,
    )?;
    if output.success && !output.stdout_truncated && !output.stderr_truncated {
        Ok(output)
    } else {
        Err(format!(
            "nickel export failed for {}: {}{}",
            source.display(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

fn require_matching_observations(
    legacy: &BoundedExecResult,
    standalone: &BoundedExecResult,
) -> Result<(), Box<dyn Error>> {
    if legacy.success != standalone.success {
        return Err("legacy and standalone Nickel export status drift".into());
    }
    if legacy.stdout != standalone.stdout {
        return Err("legacy and standalone Nickel export byte drift".into());
    }
    if legacy.stderr != standalone.stderr {
        return Err("legacy and standalone Nickel export diagnostic drift".into());
    }
    Ok(())
}

fn diagnostics_from_output(output: &BoundedExecResult) -> Vec<Diagnostic> {
    if output.stderr.is_empty() {
        Vec::new()
    } else {
        vec![Diagnostic::new(
            "evaluator-stderr",
            "nickel",
            String::from_utf8_lossy(&output.stderr).trim(),
            DiagnosticSeverity::Warning,
        )]
    }
}

fn load_declared_dependencies(
    source: &Path,
    source_bytes: &[u8],
) -> Result<Vec<OwnedDependency>, Box<dyn Error>> {
    let mut pending = declared_imports(source, source_bytes)?;
    let mut visited = BTreeSet::new();
    let mut dependencies = Vec::new();
    while let Some(path) = pending.pop() {
        let portable = portable_relative_path(&path)?;
        if !visited.insert(portable.clone()) {
            continue;
        }
        reject_symlink_components(&path)?;
        let bytes = fs::read(&path)?;
        pending.extend(declared_imports(&path, &bytes)?);
        dependencies.push(OwnedDependency {
            path: portable,
            bytes,
        });
    }
    dependencies.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(dependencies)
}

fn declared_imports(source: &Path, bytes: &[u8]) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let text = std::str::from_utf8(bytes)?;
    let parent = source.parent().unwrap_or_else(|| Path::new("."));
    let mut paths = Vec::new();
    let raw = text.as_bytes();
    let mut idx = 0usize;
    while idx < raw.len() {
        if raw[idx] == b'#' {
            while idx < raw.len() && raw[idx] != b'\n' {
                idx += 1;
            }
            continue;
        }
        if raw[idx] == b'"' {
            idx += 1;
            while idx < raw.len() {
                if raw[idx] == b'\\' {
                    idx = idx.saturating_add(2);
                    continue;
                }
                if raw[idx] == b'"' {
                    idx += 1;
                    break;
                }
                idx += 1;
            }
            continue;
        }
        let starts_import = raw[idx..].starts_with(b"import")
            && (idx == 0 || !is_ident_byte(raw[idx - 1]))
            && raw.get(idx + 6).is_some_and(|next| !is_ident_byte(*next));
        if starts_import {
            let mut cursor = idx + 6;
            while cursor < raw.len() {
                if raw[cursor].is_ascii_whitespace() {
                    cursor += 1;
                } else if raw[cursor] == b'#' {
                    while cursor < raw.len() && raw[cursor] != b'\n' {
                        cursor += 1;
                    }
                } else {
                    break;
                }
            }
            if raw.get(cursor) == Some(&b'"') {
                cursor += 1;
                let start = cursor;
                while cursor < raw.len() && raw[cursor] != b'"' {
                    if raw[cursor] == b'\\' {
                        cursor = cursor.saturating_add(2);
                        continue;
                    }
                    cursor += 1;
                }
                if cursor >= raw.len() {
                    return Err(
                        format!("unterminated Nickel import in {}", source.display()).into(),
                    );
                }
                let import = &text[start..cursor];
                paths.push(normalize_join(parent, Path::new(import))?);
                idx = cursor + 1;
                continue;
            }
        }
        idx += 1;
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' || byte == b'\''
}

fn normalize_join(parent: &Path, child: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let mut normalized = PathBuf::new();
    for component in parent.join(child).components() {
        match component {
            Component::CurDir => {}
            Component::Normal(value) => normalized.push(value),
            Component::ParentDir => {
                if !normalized.pop() {
                    return Err("Nickel import escapes the repository root".into());
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err("Nickel import must be repository-root-relative".into());
            }
        }
    }
    Ok(normalized)
}

fn reject_symlink_components(path: &Path) -> Result<(), Box<dyn Error>> {
    let mut observed = PathBuf::new();
    for component in path.components() {
        observed.push(component.as_os_str());
        match fs::symlink_metadata(&observed) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(format!(
                    "Nickel export path contains a symlink: {}",
                    observed.display()
                )
                .into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

fn portable_relative_path(path: &Path) -> Result<String, Box<dyn Error>> {
    let normalized = normalize_join(Path::new("."), path)?;
    let rendered = normalized.to_string_lossy().replace('\\', "/");
    if rendered.is_empty() {
        return Err("Nickel export path must name an artifact".into());
    }
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(success: bool, stdout: &[u8], stderr: &[u8]) -> BoundedExecResult {
        BoundedExecResult {
            success,
            exit_code: Some(if success { 0 } else { 1 }),
            stdout: stdout.to_vec(),
            stderr: stderr.to_vec(),
            stdout_truncated: false,
            stderr_truncated: false,
            timed_out: false,
        }
    }

    #[test]
    // r[verify cairn.nickel_export_cutover.authority]
    // r[verify cairn.nickel_export_cutover.rollback]
    fn matching_observations_preserve_legacy_authority() {
        let legacy = obs(true, b"{\"ok\":true}\n", &[]);
        let standalone = obs(true, b"{\"ok\":true}\n", &[]);
        assert!(require_matching_observations(&legacy, &standalone).is_ok());
    }

    #[test]
    // r[verify cairn.nickel_export_cutover.dual_run]
    // r[verify cairn.nickel_export_cutover.validation]
    fn byte_or_diagnostic_drift_fails_closed() {
        let legacy = obs(true, b"legacy", &[]);
        let byte_drift = obs(true, b"standalone", &[]);
        let diagnostic_drift = obs(true, b"legacy", b"warning");
        assert!(require_matching_observations(&legacy, &byte_drift).is_err());
        assert!(require_matching_observations(&legacy, &diagnostic_drift).is_err());
    }

    #[test]
    fn declared_imports_detects_extra_whitespace_multiline_and_multiple_imports_per_line() {
        let src = b"let a = import  \"secret.ncl\" in let b = (import\t\"a.ncl\") & (import \"b.ncl\") in # import \"commented.ncl\"\nlet c = import\n  \"multiline.ncl\"\nin { a, b, c }\n";
        let found =
            declared_imports(Path::new("cairn-policy/default.ncl"), src).expect("declared_imports");
        assert_eq!(
            found,
            vec![
                PathBuf::from("cairn-policy/a.ncl"),
                PathBuf::from("cairn-policy/b.ncl"),
                PathBuf::from("cairn-policy/multiline.ncl"),
                PathBuf::from("cairn-policy/secret.ncl"),
            ]
        );
    }

    #[test]
    // r[verify cairn.nickel_export_cutover.boundary]
    fn path_escape_and_absolute_paths_are_rejected() {
        assert!(portable_relative_path(Path::new("../outside.ncl")).is_err());
        assert!(portable_relative_path(Path::new("/outside.ncl")).is_err());
        assert!(portable_relative_path(Path::new("")).is_err());
        assert_eq!(
            portable_relative_path(Path::new("cairn-policy/default.ncl"))
                .unwrap_or_else(|error| panic!("unexpected path error: {error}")),
            "cairn-policy/default.ncl"
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_inputs_are_rejected() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "cairn-nickel-export-symlink-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root)
            .unwrap_or_else(|error| panic!("failed to create fixture root: {error}"));
        let target = root.join("target.ncl");
        let link = root.join("source.ncl");
        fs::write(&target, "{}\n")
            .unwrap_or_else(|error| panic!("failed to write fixture: {error}"));
        symlink(&target, &link)
            .unwrap_or_else(|error| panic!("failed to create fixture symlink: {error}"));
        assert!(reject_symlink_components(&link).is_err());
        fs::remove_dir_all(&root)
            .unwrap_or_else(|error| panic!("failed to clean fixture root: {error}"));
    }

    #[test]
    // r[verify cairn.nickel_export_cutover.source]
    // r[verify cairn.nickel_toolchain.cohort] r[verify cairn.nickel_toolchain.lockfile]
    fn source_pin_and_evaluator_cohort_are_exact() {
        assert!(validate_pinned_cohort(
            STANDALONE_SOURCE_REVISION,
            NICKEL_EVALUATOR_SOURCE_REVISION,
            NICKEL_EVALUATOR_IDENTITY,
            NICKEL_EVALUATOR_VERSION,
        )
        .is_ok());
        assert!(validate_pinned_cohort(
            "main",
            NICKEL_EVALUATOR_SOURCE_REVISION,
            NICKEL_EVALUATOR_IDENTITY,
            NICKEL_EVALUATOR_VERSION,
        )
        .is_err());
        assert!(validate_pinned_cohort(
            STANDALONE_SOURCE_REVISION,
            "main",
            NICKEL_EVALUATOR_IDENTITY,
            NICKEL_EVALUATOR_VERSION,
        )
        .is_err());
        assert!(validate_pinned_cohort(
            STANDALONE_SOURCE_REVISION,
            NICKEL_EVALUATOR_SOURCE_REVISION,
            "ambient:nickel",
            NICKEL_EVALUATOR_VERSION,
        )
        .is_err());
        assert!(validate_pinned_cohort(
            STANDALONE_SOURCE_REVISION,
            NICKEL_EVALUATOR_SOURCE_REVISION,
            NICKEL_EVALUATOR_IDENTITY,
            "nickel-floating",
        )
        .is_err());
        assert!(validate_pinned_cohort(
            &STANDALONE_SOURCE_REVISION.to_ascii_uppercase(),
            NICKEL_EVALUATOR_SOURCE_REVISION,
            NICKEL_EVALUATOR_IDENTITY,
            NICKEL_EVALUATOR_VERSION,
        )
        .is_err());
    }
}
