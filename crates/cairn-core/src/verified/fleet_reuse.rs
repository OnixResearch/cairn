//! Pure, zero-I/O spec-time reuse inventory parser and ranker for `vein`
//! `FleetLeafIndex` JSON files.
//!
//! Used during `cairn change create` and `cairn scaffold change` to surface
//! existing proven primitives from owned fleet crates inside `design.md`
//! before implementation begins.

use std::collections::BTreeSet;

/// Default maximum number of ranked reuse matches injected into `design.md`.
pub const DEFAULT_FLEET_REUSE_LIMIT: usize = 12;

/// Markdown heading injected into `design.md` when `--fleet-index` is supplied.
pub const FLEET_REUSE_DESIGN_HEADING: &str = "## Existing Proven Primitives & Contracts";

const STOP_WORDS: &[&str] = &[
    "add", "all", "and", "any", "are", "for", "from", "into", "new", "not", "our", "out", "per",
    "run", "set", "the", "this", "use", "via", "with",
];

/// One indexed public function or method from a `vein` `FleetLeafIndex`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FleetReuseEntry {
    pub crate_name: String,
    pub qualified_path: String,
    pub fn_name: String,
    pub signature: String,
    pub ast_hash: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub source_path: String,
}

/// Parsed, deterministically normalized `FleetLeafIndex` reuse inventory.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FleetReuseInventory {
    #[serde(default)]
    pub schema_version: Option<u32>,
    pub entries: Vec<FleetReuseEntry>,
}

/// Ranked primitive match for a change slug and optional request description.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FleetReuseMatch {
    pub score: u32,
    pub matched_keywords: Vec<String>,
    pub entry: FleetReuseEntry,
}

impl FleetReuseInventory {
    /// Parse and validate a `vein` `FleetLeafIndex` JSON document fail-closed.
    pub fn from_json_str(json: &str) -> Result<Self, String> {
        let mut inventory: Self = serde_json::from_str(json)
            .map_err(|err| format!("fleet_index: invalid JSON: {err}"))?;
        if let Some(0) = inventory.schema_version {
            return Err("fleet_index.schema_version: must be >= 1".to_string());
        }
        for (index, entry) in inventory.entries.iter().enumerate() {
            if entry.crate_name.trim().is_empty() {
                return Err(format!(
                    "fleet_index.entries[{index}].crate_name: must not be empty"
                ));
            }
            if entry.fn_name.trim().is_empty() {
                return Err(format!(
                    "fleet_index.entries[{index}].fn_name: must not be empty"
                ));
            }
            if entry.ast_hash.trim().is_empty() {
                return Err(format!(
                    "fleet_index.entries[{index}].ast_hash: must not be empty"
                ));
            }
        }
        inventory.entries.sort_by(|left, right| {
            left.crate_name
                .cmp(&right.crate_name)
                .then(left.qualified_path.cmp(&right.qualified_path))
                .then(left.fn_name.cmp(&right.fn_name))
                .then(left.ast_hash.cmp(&right.ast_hash))
                .then(left.repo.cmp(&right.repo))
                .then(left.source_path.cmp(&right.source_path))
        });
        inventory.entries.dedup();
        Ok(inventory)
    }

    /// Rank relevant proven primitives matching `change_slug` and optional `request`.
    ///
    /// Ordering is completely deterministic: highest score first, then most
    /// distinct matched keywords, then lexicographical by `(crate_name,
    /// qualified_path, fn_name, ast_hash)`.
    pub fn rank_matches(
        &self,
        change_slug: &str,
        request: Option<&str>,
        limit: usize,
    ) -> Vec<FleetReuseMatch> {
        if limit == 0 {
            return Vec::new();
        }
        let mut query_keywords = tokenize_keywords(change_slug);
        if let Some(request_text) = request {
            query_keywords.extend(tokenize_keywords(request_text));
        }
        if query_keywords.is_empty() {
            return Vec::new();
        }

        let mut ranked = Vec::new();
        for entry in &self.entries {
            let fn_tokens = tokenize_keywords(&entry.fn_name);
            let qualified_tokens = tokenize_keywords(&entry.qualified_path);
            let crate_tokens = {
                let mut set = tokenize_keywords(&entry.crate_name);
                set.extend(tokenize_keywords(&entry.repo));
                set
            };
            let context_tokens = {
                let mut set = tokenize_keywords(&entry.signature);
                set.extend(tokenize_keywords(&entry.source_path));
                set
            };

            let mut score: u32 = 0;
            let mut matched = BTreeSet::new();
            for keyword in &query_keywords {
                let mut hit = false;
                if token_set_matches(&fn_tokens, keyword) {
                    score = score.saturating_add(4);
                    hit = true;
                }
                if token_set_matches(&qualified_tokens, keyword) {
                    score = score.saturating_add(3);
                    hit = true;
                }
                if token_set_matches(&crate_tokens, keyword) {
                    score = score.saturating_add(2);
                    hit = true;
                }
                if token_set_matches(&context_tokens, keyword) {
                    score = score.saturating_add(1);
                    hit = true;
                }
                if hit {
                    matched.insert(keyword.clone());
                }
            }

            if score > 0 {
                ranked.push(FleetReuseMatch {
                    score,
                    matched_keywords: matched.into_iter().collect(),
                    entry: entry.clone(),
                });
            }
        }

        ranked.sort_by(|left, right| {
            right
                .score
                .cmp(&left.score)
                .then(right.matched_keywords.len().cmp(&left.matched_keywords.len()))
                .then(left.entry.crate_name.cmp(&right.entry.crate_name))
                .then(left.entry.qualified_path.cmp(&right.entry.qualified_path))
                .then(left.entry.fn_name.cmp(&right.entry.fn_name))
                .then(left.entry.ast_hash.cmp(&right.entry.ast_hash))
        });
        ranked.truncate(limit);
        ranked
    }
}

/// Render the `## Existing Proven Primitives & Contracts` markdown section.
pub fn render_fleet_reuse_design_section(matches: &[FleetReuseMatch]) -> String {
    let mut out = String::new();
    out.push_str(FLEET_REUSE_DESIGN_HEADING);
    out.push_str("\n\n");
    if matches.is_empty() {
        out.push_str(
            "No matching proven primitives were found in the supplied fleet index for this change.\n",
        );
        return out;
    }
    out.push_str("Reuse these proven fleet primitives before authoring new helpers:\n\n");
    for item in matches {
        let short_symbol = format!("{}::{}", item.entry.crate_name, item.entry.fn_name);
        if item.entry.qualified_path.is_empty() || item.entry.qualified_path == short_symbol {
            out.push_str(&format!("- **`{short_symbol}`**\n"));
        } else {
            out.push_str(&format!(
                "- **`{short_symbol}`** (`{}`)\n",
                item.entry.qualified_path
            ));
        }
        if !item.entry.signature.is_empty() {
            out.push_str(&format!("  - Signature: `{}`\n", item.entry.signature));
        }
        out.push_str(&format!("  - AST hash: `{}`\n", item.entry.ast_hash));
        match (
            item.entry.repo.is_empty(),
            item.entry.source_path.is_empty(),
        ) {
            (false, false) => out.push_str(&format!(
                "  - Source: `{}` (`{}`)\n",
                item.entry.repo, item.entry.source_path
            )),
            (false, true) => out.push_str(&format!("  - Source: `{}`\n", item.entry.repo)),
            (true, false) => out.push_str(&format!("  - Source: `{}`\n", item.entry.source_path)),
            (true, true) => {}
        }
        if !item.matched_keywords.is_empty() {
            let keywords = item
                .matched_keywords
                .iter()
                .map(|kw| format!("`{kw}`"))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!("  - Matched keywords: {keywords}\n"));
        }
    }
    out
}

/// Append the reuse inventory section cleanly to a `design.md` document.
pub fn inject_fleet_reuse_into_design(
    design_markdown: &str,
    matches: &[FleetReuseMatch],
) -> String {
    let section = render_fleet_reuse_design_section(matches);
    let trimmed = design_markdown.trim_end_matches('\n');
    format!("{trimmed}\n\n{section}")
}

fn token_set_matches(tokens: &BTreeSet<String>, keyword: &str) -> bool {
    if tokens.contains(keyword) {
        return true;
    }
    keyword.len() >= 4
        && tokens
            .iter()
            .any(|token| token.len() >= 4 && (token.contains(keyword) || keyword.contains(token.as_str())))
}

fn tokenize_keywords(input: &str) -> BTreeSet<String> {
    let mut keywords = BTreeSet::new();
    let mut current = String::new();
    let mut prev_was_lower = false;

    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && prev_was_lower && !current.is_empty() {
                push_keyword(&mut keywords, &current);
                current.clear();
            }
            current.push(ch.to_ascii_lowercase());
            prev_was_lower = ch.is_ascii_lowercase();
        } else {
            if !current.is_empty() {
                push_keyword(&mut keywords, &current);
                current.clear();
            }
            prev_was_lower = false;
        }
    }
    if !current.is_empty() {
        push_keyword(&mut keywords, &current);
    }
    keywords
}

fn push_keyword(keywords: &mut BTreeSet<String>, token: &str) {
    if token.len() < 2 || STOP_WORDS.contains(&token) {
        return;
    }
    keywords.insert(token.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_index_json() -> &'static str {
        r#"{
            "schema_version": 1,
            "shingle_width": 5,
            "crates": [],
            "entries": [
                {
                    "crate_name": "secret_screen_core",
                    "package_name": "secret-screen-core",
                    "repo": "secret-screen-core",
                    "qualified_path": "secret_screen_core::redact::redact_bearer_tokens",
                    "fn_name": "redact_bearer_tokens",
                    "signature": "pub fn redact_bearer_tokens(input: &str) -> String",
                    "param_count": 1,
                    "source_path": "src/redact.rs",
                    "start_line": 10,
                    "end_line": 22,
                    "token_count": 30,
                    "ast_hash": "2222222222222222222222222222222222222222222222222222222222222222",
                    "literal_blind_hash": "bbbb",
                    "shingles": [1, 2],
                    "unit_kind": "Function"
                },
                {
                    "crate_name": "content_identity_core",
                    "package_name": "content-identity-core",
                    "repo": "content-identity-core",
                    "qualified_path": "content_identity_core::hex::is_blake3_hex",
                    "fn_name": "is_blake3_hex",
                    "signature": "pub fn is_blake3_hex(value: &str) -> bool",
                    "param_count": 1,
                    "source_path": "src/hex.rs",
                    "start_line": 1,
                    "end_line": 8,
                    "token_count": 14,
                    "ast_hash": "1111111111111111111111111111111111111111111111111111111111111111",
                    "literal_blind_hash": "aaaa",
                    "shingles": [3, 4],
                    "unit_kind": "Function"
                }
            ],
            "type_entries": []
        }"#
    }

    #[test]
    fn parses_vein_fleet_leaf_index_and_ranks_deterministically() {
        let inventory = FleetReuseInventory::from_json_str(sample_index_json()).expect("valid");
        let matches = inventory.rank_matches(
            "blake3-hex-validation",
            Some("Validate blake3 hex digests for receipts"),
            DEFAULT_FLEET_REUSE_LIMIT,
        );
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].entry.crate_name, "content_identity_core");
        assert_eq!(matches[0].entry.fn_name, "is_blake3_hex");
        assert!(matches[0].matched_keywords.contains(&"blake3".to_string()));
        assert!(matches[0].matched_keywords.contains(&"hex".to_string()));

        let section = render_fleet_reuse_design_section(&matches);
        assert!(section.starts_with(FLEET_REUSE_DESIGN_HEADING));
        assert!(section.contains("`content_identity_core::is_blake3_hex`"));
        assert!(section.contains("`pub fn is_blake3_hex(value: &str) -> bool`"));
        assert!(section.contains("1111111111111111111111111111111111111111111111111111111111111111"));
    }

    #[test]
    fn ranking_is_invariant_to_input_entry_order() {
        let forward = FleetReuseInventory::from_json_str(sample_index_json()).expect("forward");
        let mut reversed_value: serde_json::Value =
            serde_json::from_str(sample_index_json()).expect("json");
        reversed_value["entries"]
            .as_array_mut()
            .expect("entries")
            .reverse();
        let reversed =
            FleetReuseInventory::from_json_str(&reversed_value.to_string()).expect("reversed");
        assert_eq!(forward, reversed);
        assert_eq!(
            forward.rank_matches("redact-blake3", None, 10),
            reversed.rank_matches("redact-blake3", None, 10)
        );
    }

    #[test]
    fn rejects_invalid_json_zero_schema_and_empty_required_fields() {
        assert!(FleetReuseInventory::from_json_str("not json").is_err());
        let zero_schema = r#"{"schema_version": 0, "entries": []}"#;
        assert!(FleetReuseInventory::from_json_str(zero_schema)
            .expect_err("zero schema")
            .contains("schema_version"));
        let missing_hash = r#"{"entries": [{"crate_name": "a", "qualified_path": "a::f", "fn_name": "f", "signature": "fn f()", "ast_hash": ""}]}"#;
        assert!(FleetReuseInventory::from_json_str(missing_hash)
            .expect_err("empty ast_hash")
            .contains("entries[0].ast_hash"));
    }

    #[test]
    fn injects_section_cleanly_into_design_markdown() {
        let base = "## Context\n\nDemo.\n";
        let injected = inject_fleet_reuse_into_design(base, &[]);
        assert!(injected.contains("## Context"));
        assert!(injected.contains(FLEET_REUSE_DESIGN_HEADING));
        assert!(injected.contains("No matching proven primitives"));
    }
}
