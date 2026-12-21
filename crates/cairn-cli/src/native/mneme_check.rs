use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

const ENV_MNEME_BIN: &str = "CAIRN_MNEME_BIN";
const DEFAULT_MNEME_BIN: &str = "mneme";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MnemeBlock {
    pub(crate) source_label: String,
    pub(crate) start_line: usize,
    pub(crate) body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MnemeCheckReport {
    pub(crate) checked_files: Vec<String>,
    pub(crate) checked_blocks: usize,
    pub(crate) consistent: bool,
    pub(crate) issues: Vec<String>,
}

impl MnemeCheckReport {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "checked_files": self.checked_files,
            "checked_blocks": self.checked_blocks,
            "consistent": self.consistent,
            "issues": self.issues,
        })
    }
}

/// Extracts fenced ```` ```mneme ````, `~~~mneme`, or AsciiDoc `[mneme]\n----`
/// contract blocks from a specification or change document.
pub(crate) fn extract_mneme_blocks(source_label: &str, content: &str) -> Vec<MnemeBlock> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = content.lines().collect();
    let mut idx = 0usize;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed == "```mneme" || trimmed == "~~~mneme" {
            let fence = &trimmed[..3];
            let start_line = idx + 2;
            idx += 1;
            let mut body_lines = Vec::new();
            while idx < lines.len() && lines[idx].trim() != fence {
                body_lines.push(lines[idx]);
                idx += 1;
            }
            if !body_lines.is_empty() {
                blocks.push(MnemeBlock {
                    source_label: source_label.to_string(),
                    start_line,
                    body: body_lines.join("\n"),
                });
            }
            idx += 1;
            continue;
        }
        if (trimmed == "[mneme]" || trimmed == "[source,mneme]")
            && idx + 1 < lines.len()
            && lines[idx + 1].trim() == "----"
        {
            let start_line = idx + 3;
            idx += 2;
            let mut body_lines = Vec::new();
            while idx < lines.len() && lines[idx].trim() != "----" {
                body_lines.push(lines[idx]);
                idx += 1;
            }
            if !body_lines.is_empty() {
                blocks.push(MnemeBlock {
                    source_label: source_label.to_string(),
                    start_line,
                    body: body_lines.join("\n"),
                });
            }
            idx += 1;
            continue;
        }
        idx += 1;
    }
    blocks
}

fn resolve_mneme_bin(explicit: Option<&str>) -> String {
    if let Some(bin) = explicit.filter(|s| !s.trim().is_empty()) {
        return bin.to_string();
    }
    if let Ok(env_bin) = std::env::var(ENV_MNEME_BIN) {
        if !env_bin.trim().is_empty() {
            return env_bin;
        }
    }
    DEFAULT_MNEME_BIN.to_string()
}

fn run_mneme_check_file(bin: &str, file_path: &Path, label: &str) -> Vec<String> {
    let output = match Command::new(bin)
        .args(["check"])
        .arg(file_path)
        .args(["--strict", "--json"])
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            return vec![format!(
                "cairn.mneme.unavailable: failed to invoke `{bin}` for {label}: {err}"
            )];
        }
    };
    let parsed: Result<Value, _> = serde_json::from_slice(&output.stdout);
    match parsed {
        Ok(value) => {
            let consistent = value.get("consistent").and_then(Value::as_bool);
            if output.status.success() && consistent == Some(true) {
                return Vec::new();
            }
            let mut issues = Vec::new();
            if let Some(diags) = value.get("diagnostics").and_then(Value::as_array) {
                for diag in diags {
                    let msg = diag
                        .get("message")
                        .and_then(Value::as_str)
                        .or_else(|| diag.as_str())
                        .unwrap_or("mneme diagnostic");
                    issues.push(format!("cairn.mneme.inconsistent: {label}: {msg}"));
                }
            }
            if issues.is_empty() {
                issues.push(format!(
                    "cairn.mneme.inconsistent: {label}: mneme check exited with status {}",
                    output.status
                ));
            }
            issues
        }
        Err(_) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            vec![format!(
                "cairn.mneme.invalid_output: {label}: mneme check failed ({}) {stderr}",
                output.status
            )]
        }
    }
}

fn collect_change_markdown_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for base in [root.join(".cairn/changes"), root.join("openspec/changes")] {
        let Ok(entries) = fs::read_dir(base) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            for doc in ["proposal.md", "design.md", "proposal.adoc", "design.adoc"] {
                let candidate = path.join(doc);
                if candidate.is_file() {
                    files.push(candidate);
                }
            }
        }
    }
    files.sort();
    files
}

/// Validates `docs/architecture.mneme` (when present) and any embedded
/// `[mneme]` / ```` ```mneme ```` blocks in active change documents via
/// zero-write `mneme check --strict --json`.
pub(crate) fn validate_mneme_contracts(root: &Path, mneme_bin: Option<&str>) -> MnemeCheckReport {
    let bin = resolve_mneme_bin(mneme_bin);
    let mut checked_files = Vec::new();
    let mut issues = Vec::new();
    let mut checked_blocks = 0usize;

    let arch_path = root.join("docs/architecture.mneme");
    if arch_path.is_file() {
        checked_files.push("docs/architecture.mneme".to_string());
        issues.extend(run_mneme_check_file(
            &bin,
            &arch_path,
            "docs/architecture.mneme",
        ));
    }

    let change_docs = collect_change_markdown_files(root);
    let pid = std::process::id();
    for doc_path in change_docs {
        let Ok(content) = fs::read_to_string(&doc_path) else {
            continue;
        };
        let rel = doc_path
            .strip_prefix(root)
            .unwrap_or(&doc_path)
            .to_string_lossy()
            .replace('\\', "/");
        let blocks = extract_mneme_blocks(&rel, &content);
        for (block_idx, block) in blocks.into_iter().enumerate() {
            checked_blocks += 1;
            let label = format!("{}:L{}", block.source_label, block.start_line);
            let scratch = std::env::temp_dir().join(format!(
                "cairn-mneme-{pid}-{checked_blocks}-{block_idx}.mneme"
            ));
            if let Err(err) = fs::write(&scratch, &block.body) {
                issues.push(format!("cairn.mneme.io: failed to stage {label}: {err}"));
                continue;
            }
            let block_issues = run_mneme_check_file(&bin, &scratch, &label);
            let _ = fs::remove_file(&scratch);
            issues.extend(block_issues);
        }
    }

    issues.sort();
    issues.dedup();
    MnemeCheckReport {
        checked_files,
        checked_blocks,
        consistent: issues.is_empty(),
        issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn extracts_markdown_and_asciidoc_mneme_blocks() {
        let md = r#"
# Proposal

```mneme
scope project:demo
declare functional x
```

[source,mneme]
----
scope project:demo2
declare functional y
----
"#;
        let blocks = extract_mneme_blocks("proposal.md", md);
        assert_eq!(blocks.len(), 2);
        assert!(blocks[0].body.contains("scope project:demo"));
        assert!(blocks[1].body.contains("scope project:demo2"));
    }

    #[test]
    fn validates_architecture_and_change_blocks_with_stub_mneme() {
        let tmp = std::env::temp_dir().join(format!("cairn-mneme-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("docs")).expect("create docs");
        fs::create_dir_all(tmp.join(".cairn/changes/c1")).expect("create change");
        fs::write(tmp.join("docs/architecture.mneme"), "scope project:test\n").expect("write arch");
        fs::write(
            tmp.join(".cairn/changes/c1/design.md"),
            "```mneme\nscope project:c1\n```\n",
        )
        .expect("write design");

        let pass_bin = tmp.join("fake-mneme-pass");
        fs::write(
            &pass_bin,
            "#!/bin/sh\nprintf '{\"consistent\":true,\"diagnostics\":[]}\\n'\n",
        )
        .expect("write pass stub");
        fs::set_permissions(&pass_bin, fs::Permissions::from_mode(0o755)).expect("chmod");

        let ok_report = validate_mneme_contracts(&tmp, pass_bin.to_str());
        assert!(
            ok_report.consistent,
            "unexpected issues: {:?}",
            ok_report.issues
        );
        assert_eq!(ok_report.checked_files, vec!["docs/architecture.mneme"]);
        assert_eq!(ok_report.checked_blocks, 1);

        let fail_bin = tmp.join("fake-mneme-fail");
        fs::write(
            &fail_bin,
            "#!/bin/sh\nprintf '{\"consistent\":false,\"diagnostics\":[{\"message\":\"functional conflict\"}]}\\n'\nexit 1\n",
        )
        .expect("write fail stub");
        fs::set_permissions(&fail_bin, fs::Permissions::from_mode(0o755)).expect("chmod");

        let bad_report = validate_mneme_contracts(&tmp, fail_bin.to_str());
        assert!(!bad_report.consistent);
        assert_eq!(bad_report.issues.len(), 2);
        assert!(bad_report.issues[0].contains("functional conflict"));

        let missing_report = validate_mneme_contracts(&tmp, Some("/nonexistent/mneme-bin"));
        assert!(!missing_report.consistent);
        assert!(missing_report.issues[0].contains("cairn.mneme.unavailable"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
