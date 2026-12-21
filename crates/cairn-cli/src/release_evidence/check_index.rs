// r[impl release_evidence.current_head_staleness_guard.command]
// r[impl release_evidence.current_head_staleness_guard.parser]
// r[impl release_evidence.current_head_staleness_guard.git_checks]
// r[impl release_evidence.current_head_snapshot.check_index]
// r[verify release_evidence.current_head_snapshot.validation]
// r[verify release_evidence.current_head_staleness_guard.operator_docs]
// r[verify release_evidence.current_head_staleness_guard.archive_ready]
use std::{error::Error, path::PathBuf};

use serde_json::{json, Value};

use crate::support::{
    path_string, print_json, read_option, read_string_option, reject_positional_arguments,
    reject_unknown_options, run_bounded_git, with_portable_content_hash_receipt, CapabilityRoot,
    CapabilityRootKind,
};

use super::common::release_evidence_issue;

#[derive(Clone, Debug, Eq, PartialEq)]
struct GitCommitOid(String);

impl GitCommitOid {
    fn parse(raw: &str) -> Result<Self, &'static str> {
        if !(7..=40).contains(&raw.len()) {
            return Err("commit OID must be 7 to 40 lowercase hex characters");
        }
        if !raw
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err("commit OID must contain only lowercase hexadecimal characters");
        }
        Ok(Self(raw.to_owned()))
    }

    fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CheckIndexMode {
    AuditedPayload,
    CurrentHead,
}

impl CheckIndexMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::AuditedPayload => "audited-payload",
            Self::CurrentHead => "current-head",
        }
    }
}

pub(super) fn run_release_evidence_check_index(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let options = release_evidence_check_index_options(&args)?;
    let receipt = release_evidence_check_index_receipt(&options);
    let valid = receipt
        .get("valid")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    print_json(receipt)?;
    if !valid {
        std::process::exit(1);
    }
    Ok(())
}

pub(super) struct ReleaseEvidenceCheckIndexOptions {
    pub(super) root: PathBuf,
    pub(super) index: PathBuf,
    pub(super) mode: Option<CheckIndexMode>,
}

fn release_evidence_check_index_options(
    args: &[String],
) -> Result<ReleaseEvidenceCheckIndexOptions, Box<dyn Error>> {
    reject_unknown_options(args, &["--root", "--index", "--mode"])?;
    reject_positional_arguments(args)?;
    let root = read_option(args.to_vec(), "--root", ".");
    let Some(index) = read_string_option(args, "--index").map(PathBuf::from) else {
        return Err("release-evidence check-index requires --index <file>".into());
    };
    let mode = match read_string_option(args, "--mode").as_deref() {
        Some("audited-payload") => Some(CheckIndexMode::AuditedPayload),
        Some("current-head") => Some(CheckIndexMode::CurrentHead),
        Some(other) => {
            return Err(format!("unsupported release-evidence check-index mode: {other}").into())
        }
        None => None,
    };
    Ok(ReleaseEvidenceCheckIndexOptions { root, index, mode })
}

pub(crate) fn release_evidence_check_index_receipt_for_path(
    root: PathBuf,
    index: PathBuf,
) -> Value {
    release_evidence_check_index_receipt(&ReleaseEvidenceCheckIndexOptions {
        root,
        index,
        mode: None,
    })
}

const RELEASE_EVIDENCE_INDEX_MAX_BYTES: u64 = 4 * 1024 * 1024;

pub(super) fn release_evidence_check_index_receipt(
    options: &ReleaseEvidenceCheckIndexOptions,
) -> Value {
    let root = options.root.clone();
    let index = options.index.clone();
    let mut issues = Vec::new();
    let markdown = CapabilityRoot::open_file_parent(CapabilityRootKind::Release, &index, false)
        .and_then(|(index_root, relative)| {
            index_root.read_bounded(&relative, RELEASE_EVIDENCE_INDEX_MAX_BYTES)
        })
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    let mode = options
        .mode
        .unwrap_or_else(|| infer_check_index_mode(&index, markdown.as_deref()));

    let parsed = match markdown {
        Some(markdown) => parse_release_evidence_index_payload(&markdown, &mut issues),
        None => {
            issues.push(release_evidence_issue(
                "release_evidence.check_index.unreadable",
                "index",
                "readable release evidence Markdown index",
                "unreadable",
            ));
            None
        }
    };

    let live_head = git_output(&root, &["rev-parse", "--short", "HEAD"]);
    let live_head_full = git_output(&root, &["rev-parse", "--verify", "HEAD"])
        .filter(|oid| oid.len() == 40 && GitCommitOid::parse(oid).is_ok());
    if live_head.is_none() || live_head_full.is_none() {
        issues.push(release_evidence_issue(
            "release_evidence.check_index.git_head_unavailable",
            "git.head",
            "readable git HEAD",
            "unavailable",
        ));
    }

    let payload_commit = parsed
        .as_ref()
        .map(|payload| payload.payload_commit.clone());
    let validated_payload_oid = match payload_commit.as_deref() {
        Some(raw) => match GitCommitOid::parse(raw) {
            Ok(oid) => Some(oid),
            Err(reason) => {
                issues.push(release_evidence_issue(
                    "release_evidence.check_index.payload_commit_malformed",
                    "payload.commit",
                    "7 to 40 lowercase hexadecimal commit OID",
                    reason,
                ));
                None
            }
        },
        None => None,
    };

    let resolved_payload_oid = validated_payload_oid
        .as_ref()
        .and_then(|oid| {
            let spec = format!("{}^{{commit}}", oid.as_str());
            git_output(&root, &["rev-parse", "--verify", "--end-of-options", &spec])
        })
        .filter(|oid| oid.len() == 40 && GitCommitOid::parse(oid).is_ok());
    let payload_exists = resolved_payload_oid.is_some();
    if validated_payload_oid.is_some() && !payload_exists {
        issues.push(release_evidence_issue(
            "release_evidence.check_index.payload_commit_missing",
            "payload.commit",
            "commit present in local repository",
            "missing",
        ));
    }

    let payload_ancestor_of_head = resolved_payload_oid
        .as_deref()
        .map(|oid| {
            git_command_success(
                &root,
                &[
                    "merge-base",
                    "--is-ancestor",
                    "--end-of-options",
                    oid,
                    "HEAD",
                ],
            )
        })
        .unwrap_or(false);
    if payload_exists && !payload_ancestor_of_head {
        issues.push(release_evidence_issue(
            "release_evidence.check_index.payload_not_ancestor",
            "payload.commit",
            "payload commit ancestor of HEAD",
            "not_ancestor",
        ));
    }

    let current_head_match = resolved_payload_oid
        .as_deref()
        .zip(live_head_full.as_deref())
        .is_some_and(|(payload_full, head_full)| payload_full == head_full);
    if mode == CheckIndexMode::CurrentHead && payload_commit.is_some() && !current_head_match {
        issues.push(release_evidence_issue(
            "release_evidence.check_index.stale_current_head",
            "payload.commit",
            "payload commit equals live HEAD for current-head index",
            "stale",
        ));
    }

    let valid = issues.is_empty();
    with_portable_content_hash_receipt(
        &root,
        json!({
            "schema": "cairn.release-evidence.check-index.v1",
            "command": "release-evidence check-index",
            "root": path_string(&root),
            "index": path_string(&index),
            "mode": mode.as_str(),
            "valid": valid,
            "verdict": if valid { "pass" } else { "fail" },
            "payload_commit": payload_commit.unwrap_or_default(),
            "payload": parsed.map(|payload| payload.to_json()).unwrap_or_else(|| json!({})),
            "live_head": live_head.unwrap_or_default(),
            "payload_exists": payload_exists,
            "payload_ancestor_of_head": payload_ancestor_of_head,
            "current_head_match": current_head_match,
            "issues": issues,
        }),
    )
}

fn infer_check_index_mode(index: &std::path::Path, markdown: Option<&str>) -> CheckIndexMode {
    let path_claims_current = index
        .to_string_lossy()
        .to_ascii_lowercase()
        .contains("current-head");
    let title_claims_current = markdown
        .map(|text| {
            text.lines()
                .take(5)
                .any(|line| line.to_ascii_lowercase().contains("current-head"))
        })
        .unwrap_or(false);
    if path_claims_current || title_claims_current {
        CheckIndexMode::CurrentHead
    } else {
        CheckIndexMode::AuditedPayload
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct ReleaseEvidenceIndexPayload {
    pub(super) payload_commit: String,
    pub(super) branch: String,
    pub(super) clean: bool,
    pub(super) upstream: String,
    pub(super) ahead_behind: String,
}

impl ReleaseEvidenceIndexPayload {
    fn to_json(&self) -> Value {
        json!({
            "payload_commit": self.payload_commit,
            "branch": self.branch,
            "clean": self.clean,
            "upstream": self.upstream,
            "ahead_behind": self.ahead_behind,
        })
    }
}

pub(super) fn parse_release_evidence_index_payload(
    markdown: &str,
    issues: &mut Vec<Value>,
) -> Option<ReleaseEvidenceIndexPayload> {
    let payload_commit =
        parse_backticked_field(markdown, "Payload commit", issues, "payload.commit");
    let branch = parse_backticked_field(markdown, "Branch", issues, "payload.branch");
    let clean_text = parse_backticked_field(markdown, "Worktree clean", issues, "payload.clean");
    let upstream = parse_backticked_field(markdown, "Upstream", issues, "payload.upstream");
    let ahead_behind =
        parse_backticked_field(markdown, "Ahead/behind", issues, "payload.ahead_behind");
    let clean = match clean_text.as_deref() {
        Some("true") => Some(true),
        Some("false") => Some(false),
        Some(_) => {
            issues.push(release_evidence_issue(
                "release_evidence.check_index.payload_clean_malformed",
                "payload.clean",
                "true or false",
                "malformed",
            ));
            None
        }
        None => None,
    };
    Some(ReleaseEvidenceIndexPayload {
        payload_commit: payload_commit?,
        branch: branch?,
        clean: clean?,
        upstream: upstream?,
        ahead_behind: ahead_behind?,
    })
}

fn parse_backticked_field(
    markdown: &str,
    label: &str,
    issues: &mut Vec<Value>,
    field_path: &str,
) -> Option<String> {
    let prefix = format!("- {label}: `");
    let Some(line) = markdown.lines().find(|line| line.starts_with(&prefix)) else {
        issues.push(release_evidence_issue(
            "release_evidence.check_index.payload_field_missing",
            field_path,
            "generated payload field",
            "missing",
        ));
        return None;
    };
    let rest = line.strip_prefix(&prefix)?;
    let Some((value, suffix)) = rest.split_once('`') else {
        issues.push(release_evidence_issue(
            "release_evidence.check_index.payload_field_malformed",
            field_path,
            "backticked field value",
            "malformed",
        ));
        return None;
    };
    if !suffix.is_empty() || value.is_empty() {
        issues.push(release_evidence_issue(
            "release_evidence.check_index.payload_field_malformed",
            field_path,
            "single non-empty backticked value",
            "malformed",
        ));
        return None;
    }
    Some(value.to_owned())
}

fn git_output(root: &std::path::Path, args: &[&str]) -> Option<String> {
    let output = run_bounded_git(root, args).ok()?;
    if !output.success || output.stdout_truncated {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn git_command_success(root: &std::path::Path, args: &[&str]) -> bool {
    run_bounded_git(root, args)
        .map(|output| output.success)
        .unwrap_or(false)
}

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn git_commit_oid_rejects_flag_injection_and_short_prefixes() {
        assert!(GitCommitOid::parse("--exec=touch /tmp/pwn").is_err());
        assert!(GitCommitOid::parse("-n").is_err());
        assert!(GitCommitOid::parse("HEAD").is_err());
        assert!(GitCommitOid::parse("abcdef").is_err());
        assert!(GitCommitOid::parse("ABCDEF0").is_err());
        assert!(GitCommitOid::parse("0123456789abcdef0123456789abcdef012345678").is_err());
        assert!(GitCommitOid::parse("0123456").is_ok());
        assert!(GitCommitOid::parse("0123456789abcdef0123456789abcdef01234567").is_ok());
    }

    #[test]
    fn check_index_rejects_flag_injection_and_short_prefix_spoofing() {
        let dir = crate::support::create_private_temp_dir("cairn-check-index-sec")
            .expect("create private temp dir");
        let run = |args: &[&str]| {
            let out = run_bounded_git(&dir, args).expect("git exec");
            assert!(
                out.success,
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_owned()
        };
        run(&["init"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Test"]);
        std::fs::write(dir.join("file.txt"), "hello\n").expect("write file");
        run(&["add", "file.txt"]);
        run(&["commit", "-m", "init"]);
        let full_head = run(&["rev-parse", "HEAD"]);
        let short_prefix = &full_head[..4];

        let flag_index = dir.join("current-head-flag.md");
        std::fs::write(
            &flag_index,
            "# Current-Head Release Evidence\n\n- Payload commit: `--exec=sh`\n- Branch: `main`\n- Worktree clean: `true`\n- Upstream: `origin/main`\n- Ahead/behind: `0 0`\n",
        )
        .expect("write flag index");
        let flag_receipt = release_evidence_check_index_receipt_for_path(dir.clone(), flag_index);
        assert_eq!(flag_receipt["valid"], Value::Bool(false));
        assert_eq!(flag_receipt["payload_exists"], Value::Bool(false));
        assert_eq!(flag_receipt["current_head_match"], Value::Bool(false));
        assert!(flag_receipt["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["code"] == "release_evidence.check_index.payload_commit_malformed"));

        let short_index = dir.join("current-head-short.md");
        std::fs::write(
            &short_index,
            format!(
                "# Current-Head Release Evidence\n\n- Payload commit: `{short_prefix}`\n- Branch: `main`\n- Worktree clean: `true`\n- Upstream: `origin/main`\n- Ahead/behind: `0 0`\n"
            ),
        )
        .expect("write short index");
        let short_receipt = release_evidence_check_index_receipt_for_path(dir.clone(), short_index);
        assert_eq!(short_receipt["valid"], Value::Bool(false));
        assert_eq!(short_receipt["current_head_match"], Value::Bool(false));
        assert!(short_receipt["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["code"] == "release_evidence.check_index.payload_commit_malformed"));

        let exact_index = dir.join("current-head-exact.md");
        std::fs::write(
            &exact_index,
            format!(
                "# Current-Head Release Evidence\n\n- Payload commit: `{}`\n- Branch: `main`\n- Worktree clean: `true`\n- Upstream: `origin/main`\n- Ahead/behind: `0 0`\n",
                &full_head[..7]
            ),
        )
        .expect("write exact index");
        let exact_receipt = release_evidence_check_index_receipt_for_path(dir.clone(), exact_index);
        assert_eq!(exact_receipt["valid"], Value::Bool(true));
        assert_eq!(exact_receipt["current_head_match"], Value::Bool(true));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
