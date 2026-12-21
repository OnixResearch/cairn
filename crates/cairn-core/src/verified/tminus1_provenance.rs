//! Pure, zero-I/O T-Minus-1 quantity contract and Valence proof-cache parsers,
//! `design.md` injectors, and contract verification cache matchers.
//!
//! Used during `cairn change create`, `cairn scaffold change`, and
//! `cairn change verify-contracts` to surface:
//! - registered dimensional/refined quantity newtypes from
//!   `kamacite.quantities-codegen.v1` receipts, and
//! - content-addressed verification receipts & provenance badges from
//!   `valence.verification-cache.v1` stores.

use std::collections::{BTreeMap, BTreeSet};

use crate::verified::{evidence::blake3_hex, fleet_reuse::FleetReuseMatch};

/// Canonical schema identifier for Kamacite quantity codegen receipts.
pub const KAMACITE_QUANTITIES_SCHEMA_V1: &str = "kamacite.quantities-codegen.v1";

/// Canonical schema identifier for Valence content-addressed verification caches.
pub const VALENCE_VERIFICATION_CACHE_SCHEMA_V1: &str = "valence.verification-cache.v1";

/// Markdown heading injected into `design.md` when `--quantity-receipt` or
/// `--valence-cache` is supplied.
pub const TMINUS1_QUANTITIES_VALENCE_DESIGN_HEADING: &str =
    "## T-Minus-1 Verified Quantities & Valence Provenance";

/// One generated dimensional/refined quantity newtype from a
/// `kamacite.quantities-codegen.v1` JSON receipt.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KamaciteQuantityContract {
    pub type_name: String,
    #[serde(default)]
    pub meaning: String,
    pub dimension: String,
    pub unit: String,
    #[serde(default)]
    pub character: String,
    #[serde(default)]
    pub non_negative: bool,
    #[serde(default)]
    pub field_stems: Vec<String>,
    #[serde(default)]
    pub banned_raw_types: Vec<String>,
}

/// Parsed, deterministically normalized `kamacite.quantities-codegen.v1` receipt.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KamaciteQuantitiesInventory {
    #[serde(alias = "schema_version")]
    pub schema: String,
    #[serde(default)]
    pub spec_blake3: Option<String>,
    #[serde(default)]
    pub rust_blake3: Option<String>,
    #[serde(default)]
    pub lean_blake3: Option<String>,
    pub quantities: Vec<KamaciteQuantityContract>,
}

impl KamaciteQuantitiesInventory {
    /// Parse and validate a `kamacite.quantities-codegen.v1` JSON receipt fail-closed.
    ///
    /// Accepts both the direct receipt form
    /// (`{ "schema": "kamacite.quantities-codegen.v1", "quantities": [...] }`)
    /// and a wrapped report object (`{ "passed": true, "receipt": { ... } }`).
    pub fn from_json_str(json: &str) -> Result<Self, String> {
        let value: serde_json::Value = serde_json::from_str(json)
            .map_err(|err| format!("quantity_receipt: invalid JSON: {err}"))?;
        let Some(object) = value.as_object() else {
            return Err("quantity_receipt: expected JSON object".to_string());
        };

        let receipt_value = if object.contains_key("passed") || object.contains_key("receipt") {
            match object.get("passed").and_then(serde_json::Value::as_bool) {
                Some(true) => {}
                Some(false) => {
                    return Err(
                        "quantity_receipt: codegen report failed (passed=false)".to_string()
                    );
                }
                None => {
                    return Err(
                        "quantity_receipt: wrapped report must contain boolean 'passed: true'"
                            .to_string(),
                    );
                }
            }
            match object.get("receipt") {
                Some(receipt) if receipt.is_object() => receipt.clone(),
                _ => {
                    return Err(
                        "quantity_receipt: wrapped report missing 'receipt' object".to_string()
                    );
                }
            }
        } else {
            value
        };

        let mut inventory: Self = serde_json::from_value(receipt_value)
            .map_err(|err| format!("quantity_receipt: invalid receipt payload: {err}"))?;
        if inventory.schema != KAMACITE_QUANTITIES_SCHEMA_V1 {
            return Err(format!(
                "quantity_receipt.schema: expected '{KAMACITE_QUANTITIES_SCHEMA_V1}', got '{}'",
                inventory.schema
            ));
        }

        validate_optional_blake3(
            "quantity_receipt.spec_blake3",
            inventory.spec_blake3.as_deref(),
        )?;
        validate_optional_blake3(
            "quantity_receipt.rust_blake3",
            inventory.rust_blake3.as_deref(),
        )?;
        validate_optional_blake3(
            "quantity_receipt.lean_blake3",
            inventory.lean_blake3.as_deref(),
        )?;

        for (index, quantity) in inventory.quantities.iter_mut().enumerate() {
            if quantity.type_name.trim().is_empty() {
                return Err(format!(
                    "quantity_receipt.quantities[{index}].type_name: must not be empty"
                ));
            }
            if quantity.dimension.trim().is_empty() {
                return Err(format!(
                    "quantity_receipt.quantities[{index}].dimension: must not be empty"
                ));
            }
            if quantity.unit.trim().is_empty() {
                return Err(format!(
                    "quantity_receipt.quantities[{index}].unit: must not be empty"
                ));
            }
            if !quantity.character.trim().is_empty() {
                let normalized = quantity.character.trim().to_ascii_lowercase();
                if !matches!(normalized.as_str(), "absolute" | "point" | "difference") {
                    return Err(format!(
                        "quantity_receipt.quantities[{index}].character: unsupported character '{}'",
                        quantity.character
                    ));
                }
                quantity.character = normalized;
            }
            normalize_string_vec(&mut quantity.field_stems);
            normalize_string_vec(&mut quantity.banned_raw_types);
        }

        inventory.quantities.sort_by(|left, right| {
            left.type_name
                .cmp(&right.type_name)
                .then(left.dimension.cmp(&right.dimension))
                .then(left.unit.cmp(&right.unit))
                .then(left.character.cmp(&right.character))
                .then(left.meaning.cmp(&right.meaning))
        });
        inventory.quantities.dedup();
        Ok(inventory)
    }
}

/// One cached verification receipt entry inside a `valence.verification-cache.v1` store.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ValenceCacheEntry {
    #[serde(default)]
    pub schema: Option<String>,
    #[serde(default)]
    pub key_hash: String,
    pub canonical_fn_blake3: String,
    #[serde(default)]
    pub contract_hash: String,
    #[serde(default)]
    pub policy_hash: String,
    #[serde(default)]
    pub verifier_kind: String,
    #[serde(default)]
    pub verifier_version: String,
    pub verdict: String,
    #[serde(default)]
    pub proof_artifact_hash: Option<String>,
    #[serde(default)]
    pub provenance_badge: String,
    #[serde(default)]
    pub observed_repos: Vec<String>,
}

impl ValenceCacheEntry {
    /// Returns `true` when this receipt carries a `Verified` verdict.
    pub fn is_verified(&self) -> bool {
        self.verdict.eq_ignore_ascii_case("verified")
    }

    /// Returns `true` when this receipt attests Lean 4 proof verification.
    pub fn is_lean4_proof(&self) -> bool {
        self.verifier_kind.eq_ignore_ascii_case("lean4_proof")
            || self.verifier_kind.eq_ignore_ascii_case("lean4proof")
            || self.provenance_badge.contains("Lean 4")
    }

    /// Returns the human-readable badge string for this receipt, falling back
    /// to `verifier_kind` when `provenance_badge` is empty.
    pub fn display_badge(&self) -> Option<&str> {
        let badge = self.provenance_badge.trim();
        if !badge.is_empty() {
            return Some(badge);
        }
        let kind = self.verifier_kind.trim();
        if !kind.is_empty() {
            return Some(kind);
        }
        None
    }
}

/// Aggregated deterministic Valence provenance summary for one canonical BLAKE3 hash.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ValenceProvenanceSummary {
    pub canonical_fn_blake3: String,
    pub badges: Vec<String>,
    pub observed_repos: Vec<String>,
    pub verified_count: usize,
}

/// Result of matching a change's executable contract digests against a
/// `valence.verification-cache.v1` store.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ValenceContractCacheMatch {
    pub cache_hit: bool,
    pub matched_contracts: usize,
    pub total_contracts: usize,
    pub provenance_badges: Vec<String>,
    pub lean_verified: bool,
}

/// Parsed, deterministically validated `valence.verification-cache.v1` store.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ValenceVerificationCache {
    #[serde(alias = "schema_version")]
    pub schema: String,
    pub entries: BTreeMap<String, ValenceCacheEntry>,
}

impl ValenceVerificationCache {
    /// Parse and validate a `valence.verification-cache.v1` JSON document fail-closed.
    pub fn from_json_str(json: &str) -> Result<Self, String> {
        let mut store: Self = serde_json::from_str(json)
            .map_err(|err| format!("valence_cache: invalid JSON: {err}"))?;
        if store.schema != VALENCE_VERIFICATION_CACHE_SCHEMA_V1 {
            return Err(format!(
                "valence_cache.schema: expected '{VALENCE_VERIFICATION_CACHE_SCHEMA_V1}', got '{}'",
                store.schema
            ));
        }

        for (key, entry) in &mut store.entries {
            if key.trim().is_empty() {
                return Err("valence_cache.entries: key must not be empty".to_string());
            }
            if !content_identity_core::is_blake3_hex(&entry.canonical_fn_blake3) {
                return Err(format!(
                    "valence_cache.entries['{key}'].canonical_fn_blake3: expected canonical lowercase 64-hex BLAKE3 digest"
                ));
            }
            if !entry.contract_hash.is_empty()
                && !content_identity_core::is_blake3_hex(&entry.contract_hash)
            {
                return Err(format!(
                    "valence_cache.entries['{key}'].contract_hash: expected canonical lowercase 64-hex BLAKE3 digest"
                ));
            }
            if !entry.policy_hash.is_empty()
                && !content_identity_core::is_blake3_hex(&entry.policy_hash)
            {
                return Err(format!(
                    "valence_cache.entries['{key}'].policy_hash: expected canonical lowercase 64-hex BLAKE3 digest"
                ));
            }
            validate_optional_blake3(
                &format!("valence_cache.entries['{key}'].proof_artifact_hash"),
                entry.proof_artifact_hash.as_deref(),
            )?;

            let normalized_verdict = match entry.verdict.trim().to_ascii_lowercase().as_str() {
                "verified" => "Verified",
                "refuted" => "Refuted",
                "unknown" => "Unknown",
                other => {
                    return Err(format!(
                        "valence_cache.entries['{key}'].verdict: unsupported verdict '{other}'"
                    ));
                }
            };
            entry.verdict = normalized_verdict.to_string();
            normalize_string_vec(&mut entry.observed_repos);
        }

        Ok(store)
    }

    /// Return all `Verified` cache entries whose `canonical_fn_blake3` or
    /// `contract_hash` matches `digest`, sorted deterministically.
    pub fn lookup_verified_for_hash(&self, digest: &str) -> Vec<&ValenceCacheEntry> {
        let mut matched = self
            .entries
            .values()
            .filter(|entry| {
                entry.is_verified()
                    && (entry.canonical_fn_blake3 == digest
                        || (!entry.contract_hash.is_empty() && entry.contract_hash == digest))
            })
            .collect::<Vec<_>>();
        matched.sort_by(|left, right| {
            left.provenance_badge
                .cmp(&right.provenance_badge)
                .then(left.verifier_kind.cmp(&right.verifier_kind))
                .then(left.key_hash.cmp(&right.key_hash))
                .then(left.canonical_fn_blake3.cmp(&right.canonical_fn_blake3))
                .then(left.contract_hash.cmp(&right.contract_hash))
        });
        matched
    }

    /// Aggregate all `Verified` entries grouped by `canonical_fn_blake3` in
    /// deterministic lexicographical order.
    pub fn verified_summaries(&self) -> Vec<ValenceProvenanceSummary> {
        struct Accumulator {
            badges: BTreeSet<String>,
            repos: BTreeSet<String>,
            verified_count: usize,
        }

        let mut grouped: BTreeMap<String, Accumulator> = BTreeMap::new();
        for entry in self.entries.values().filter(|entry| entry.is_verified()) {
            let acc = grouped
                .entry(entry.canonical_fn_blake3.clone())
                .or_insert_with(|| Accumulator {
                    badges: BTreeSet::new(),
                    repos: BTreeSet::new(),
                    verified_count: 0,
                });
            acc.verified_count = acc.verified_count.saturating_add(1);
            if let Some(badge) = entry.display_badge() {
                acc.badges.insert(badge.to_string());
            }
            for repo in &entry.observed_repos {
                acc.repos.insert(repo.clone());
            }
        }

        grouped
            .into_iter()
            .map(|(canonical_fn_blake3, acc)| ValenceProvenanceSummary {
                canonical_fn_blake3,
                badges: acc.badges.into_iter().collect(),
                observed_repos: acc.repos.into_iter().collect(),
                verified_count: acc.verified_count,
            })
            .collect()
    }

    /// Match executable contract BLAKE3 digests against `Verified` cache entries.
    ///
    /// A full cache hit requires every contract digest to match at least one
    /// `Verified` entry (either individually, or via a sorted multi-contract
    /// bundle digest when multiple contracts are verified together).
    pub fn match_contracts(&self, contract_hashes: &[String]) -> ValenceContractCacheMatch {
        if contract_hashes.is_empty() {
            return ValenceContractCacheMatch {
                cache_hit: false,
                matched_contracts: 0,
                total_contracts: 0,
                provenance_badges: Vec::new(),
                lean_verified: false,
            };
        }

        let mut matched_contracts = 0usize;
        let mut badges = BTreeSet::new();
        let mut all_lean_verified = true;

        for hash in contract_hashes {
            let hits = self.lookup_verified_for_hash(hash);
            if hits.is_empty() {
                all_lean_verified = false;
                continue;
            }
            matched_contracts = matched_contracts.saturating_add(1);
            let mut contract_lean = false;
            for entry in hits {
                if let Some(badge) = entry.display_badge() {
                    badges.insert(badge.to_string());
                }
                if entry.is_lean4_proof() {
                    contract_lean = true;
                }
            }
            if !contract_lean {
                all_lean_verified = false;
            }
        }

        if matched_contracts == contract_hashes.len() {
            return ValenceContractCacheMatch {
                cache_hit: true,
                matched_contracts,
                total_contracts: contract_hashes.len(),
                provenance_badges: badges.into_iter().collect(),
                lean_verified: all_lean_verified,
            };
        }

        if contract_hashes.len() > 1 {
            let mut sorted = contract_hashes.to_vec();
            sorted.sort();
            let bundle_hash = blake3_hex(sorted.join("\n").as_bytes());
            let bundle_hits = self.lookup_verified_for_hash(&bundle_hash);
            if !bundle_hits.is_empty() {
                let mut bundle_badges = BTreeSet::new();
                let mut bundle_lean = false;
                for entry in bundle_hits {
                    if let Some(badge) = entry.display_badge() {
                        bundle_badges.insert(badge.to_string());
                    }
                    if entry.is_lean4_proof() {
                        bundle_lean = true;
                    }
                }
                return ValenceContractCacheMatch {
                    cache_hit: true,
                    matched_contracts: contract_hashes.len(),
                    total_contracts: contract_hashes.len(),
                    provenance_badges: bundle_badges.into_iter().collect(),
                    lean_verified: bundle_lean,
                };
            }
        }

        ValenceContractCacheMatch {
            cache_hit: false,
            matched_contracts,
            total_contracts: contract_hashes.len(),
            provenance_badges: badges.into_iter().collect(),
            lean_verified: false,
        }
    }
}

/// Render the `## T-Minus-1 Verified Quantities & Valence Provenance` markdown section.
pub fn render_tminus1_quantities_and_valence_design_section(
    quantities: Option<&[KamaciteQuantityContract]>,
    valence_cache: Option<&ValenceVerificationCache>,
    fleet_matches: Option<&[FleetReuseMatch]>,
) -> String {
    let mut out = String::new();
    out.push_str(TMINUS1_QUANTITIES_VALENCE_DESIGN_HEADING);
    out.push_str("\n\n");

    if let Some(quantity_list) = quantities {
        out.push_str("### Registered Quantity Newtypes\n\n");
        if quantity_list.is_empty() {
            out.push_str(
                "No Kamacite quantity newtypes were found in the supplied quantity receipt.\n",
            );
        } else {
            out.push_str(
                "Import these generated quantity newtypes BEFORE writing raw `u64`/`f64`/`Duration` primitives:\n\n",
            );
            for quantity in quantity_list {
                if quantity.meaning.trim().is_empty() {
                    out.push_str(&format!("- **`{}`**\n", quantity.type_name));
                } else {
                    out.push_str(&format!(
                        "- **`{}`** (`{}`)\n",
                        quantity.type_name, quantity.meaning
                    ));
                }
                let mut traits = vec![format!(
                    "dimension: `{}`, unit: `{}`",
                    quantity.dimension, quantity.unit
                )];
                if !quantity.character.trim().is_empty() {
                    traits.push(format!("character: `{}`", quantity.character));
                }
                traits.push(format!("non_negative: `{}`", quantity.non_negative));
                out.push_str(&format!("  - Specification: {}\n", traits.join(", ")));
                if !quantity.banned_raw_types.is_empty() {
                    let banned = quantity
                        .banned_raw_types
                        .iter()
                        .map(|raw| format!("`{raw}`"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push_str(&format!("  - Banned raw types: {banned}\n"));
                }
                if !quantity.field_stems.is_empty() {
                    let stems = quantity
                        .field_stems
                        .iter()
                        .map(|stem| format!("`{stem}`"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push_str(&format!("  - Governed field stems: {stems}\n"));
                }
            }
        }
        if valence_cache.is_some() {
            out.push('\n');
        }
    }

    if let Some(cache) = valence_cache {
        out.push_str("### Verified Fleet Primitives (Valence Provenance)\n\n");
        let summaries = cache.verified_summaries();
        if summaries.is_empty() {
            out.push_str(
                "No verified Valence proof entries were found in the supplied verification cache.\n",
            );
        } else {
            out.push_str(
                "Prefer these fleet primitives that already carry verified Valence proof badges:\n\n",
            );
            let fleet_by_hash: BTreeMap<&str, &FleetReuseMatch> = fleet_matches
                .unwrap_or(&[])
                .iter()
                .map(|item| (item.entry.ast_hash.as_str(), item))
                .collect();
            for summary in &summaries {
                if let Some(matched) = fleet_by_hash.get(summary.canonical_fn_blake3.as_str()) {
                    out.push_str(&format!(
                        "- **`{}::{}`** (`{}`)\n",
                        matched.entry.crate_name,
                        matched.entry.fn_name,
                        summary.canonical_fn_blake3
                    ));
                    if !matched.entry.signature.trim().is_empty() {
                        out.push_str(&format!("  - Signature: `{}`\n", matched.entry.signature));
                    }
                } else {
                    out.push_str(&format!("- **`{}`**\n", summary.canonical_fn_blake3));
                }
                if !summary.badges.is_empty() {
                    out.push_str(&format!(
                        "  - Proof badges: {}\n",
                        summary.badges.join(" · ")
                    ));
                }
                let repo_count = summary.observed_repos.len();
                if repo_count == 0 {
                    out.push_str(&format!(
                        "  - Cross-repo reuse: 0 repos ({} verified receipt(s))\n",
                        summary.verified_count
                    ));
                } else {
                    let repos = summary
                        .observed_repos
                        .iter()
                        .map(|repo| format!("`{repo}`"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let noun = if repo_count == 1 { "repo" } else { "repos" };
                    out.push_str(&format!(
                        "  - Cross-repo reuse: {repo_count} {noun} ({repos})\n"
                    ));
                }
            }
        }
    }

    out
}

/// Append the T-Minus-1 quantities & Valence provenance section cleanly to `design.md`.
pub fn inject_tminus1_quantities_and_valence_into_design(
    design_markdown: &str,
    quantities: Option<&[KamaciteQuantityContract]>,
    valence_cache: Option<&ValenceVerificationCache>,
    fleet_matches: Option<&[FleetReuseMatch]>,
) -> String {
    if quantities.is_none() && valence_cache.is_none() {
        return design_markdown.to_string();
    }
    let section = render_tminus1_quantities_and_valence_design_section(
        quantities,
        valence_cache,
        fleet_matches,
    );
    let trimmed = design_markdown.trim_end_matches('\n');
    format!("{trimmed}\n\n{section}")
}

fn validate_optional_blake3(field_name: &str, value: Option<&str>) -> Result<(), String> {
    if let Some(digest) = value {
        if !content_identity_core::is_blake3_hex(digest) {
            return Err(format!(
                "{field_name}: expected canonical lowercase 64-hex BLAKE3 digest"
            ));
        }
    }
    Ok(())
}

fn normalize_string_vec(values: &mut Vec<String>) {
    values.retain(|value| !value.trim().is_empty());
    values.sort();
    values.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verified::fleet_reuse::{FleetReuseInventory, DEFAULT_FLEET_REUSE_LIMIT};

    fn sample_quantity_receipt_json() -> &'static str {
        r#"{
            "schema": "kamacite.quantities-codegen.v1",
            "spec_blake3": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "rust_blake3": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "lean_blake3": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
            "quantities": [
                {
                    "type_name": "TimeoutMs",
                    "meaning": "rpc_timeout",
                    "dimension": "time",
                    "unit": "ms",
                    "character": "absolute",
                    "non_negative": true,
                    "field_stems": ["rpc_timeout_ms", "timeout_ms"],
                    "banned_raw_types": ["u64", "f64", "Duration"]
                },
                {
                    "type_name": "ByteBudget",
                    "meaning": "payload_limit",
                    "dimension": "information",
                    "unit": "bytes",
                    "character": "absolute",
                    "non_negative": true,
                    "field_stems": ["byte_budget", "max_bytes"],
                    "banned_raw_types": ["usize", "u64"]
                }
            ]
        }"#
    }

    fn sample_valence_cache_json() -> &'static str {
        r#"{
            "schema": "valence.verification-cache.v1",
            "entries": {
                "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee": {
                    "canonical_fn_blake3": "1111111111111111111111111111111111111111111111111111111111111111",
                    "contract_hash": "2222222222222222222222222222222222222222222222222222222222222222",
                    "verifier_kind": "lean4_proof",
                    "verdict": "Verified",
                    "provenance_badge": "✓ Lean 4 proved",
                    "observed_repos": ["vein", "cairn", "kiln"]
                },
                "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff": {
                    "canonical_fn_blake3": "1111111111111111111111111111111111111111111111111111111111111111",
                    "verifier_kind": "octet_fcis_pure",
                    "verdict": "Verified",
                    "provenance_badge": "✓ FCIS pure",
                    "observed_repos": ["cairn"]
                },
                "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd": {
                    "canonical_fn_blake3": "3333333333333333333333333333333333333333333333333333333333333333",
                    "verifier_kind": "lean4_proof",
                    "verdict": "Refuted",
                    "provenance_badge": "✓ Lean 4 proved",
                    "observed_repos": ["broken-repo"]
                }
            }
        }"#
    }

    #[test]
    fn parses_kamacite_quantities_direct_and_wrapped_deterministically() {
        let direct =
            KamaciteQuantitiesInventory::from_json_str(sample_quantity_receipt_json()).expect("ok");
        assert_eq!(direct.schema, KAMACITE_QUANTITIES_SCHEMA_V1);
        assert_eq!(direct.quantities.len(), 2);
        // Sorted deterministically by type_name: ByteBudget before TimeoutMs.
        assert_eq!(direct.quantities[0].type_name, "ByteBudget");
        assert_eq!(direct.quantities[1].type_name, "TimeoutMs");
        assert_eq!(
            direct.quantities[1].banned_raw_types,
            vec!["Duration", "f64", "u64"]
        );

        let wrapped_json = format!(
            r#"{{"passed": true, "receipt": {}}}"#,
            sample_quantity_receipt_json()
        );
        let wrapped = KamaciteQuantitiesInventory::from_json_str(&wrapped_json).expect("wrapped");
        assert_eq!(direct, wrapped);
    }

    #[test]
    fn quantity_receipt_fails_closed_on_invalid_inputs() {
        assert!(KamaciteQuantitiesInventory::from_json_str("{bad").is_err());
        assert!(KamaciteQuantitiesInventory::from_json_str("[]").is_err());
        assert!(KamaciteQuantitiesInventory::from_json_str(
            r#"{"passed": false, "receipt": null}"#
        )
        .expect_err("passed=false")
        .contains("passed=false"));
        assert!(KamaciteQuantitiesInventory::from_json_str(
            r#"{"schema": "kamacite.wrong.v1", "quantities": []}"#
        )
        .expect_err("wrong schema")
        .contains("quantity_receipt.schema"));
        assert!(KamaciteQuantitiesInventory::from_json_str(
            r#"{"schema": "kamacite.quantities-codegen.v1", "quantities": [{"type_name": "X", "dimension": "time", "unit": "ms", "character": "bogus"}]}"#
        )
        .expect_err("bad character")
        .contains("character"));
    }

    #[test]
    fn parses_valence_cache_and_matches_contracts_deterministically() {
        let cache =
            ValenceVerificationCache::from_json_str(sample_valence_cache_json()).expect("cache");
        assert_eq!(cache.schema, VALENCE_VERIFICATION_CACHE_SCHEMA_V1);

        let summaries = cache.verified_summaries();
        // Refuted entry is excluded from verified summaries.
        assert_eq!(summaries.len(), 1);
        assert_eq!(
            summaries[0].canonical_fn_blake3,
            "1111111111111111111111111111111111111111111111111111111111111111"
        );
        assert_eq!(summaries[0].badges, vec!["✓ FCIS pure", "✓ Lean 4 proved"]);
        assert_eq!(summaries[0].observed_repos, vec!["cairn", "kiln", "vein"]);
        assert_eq!(summaries[0].verified_count, 2);

        // Matches by contract_hash
        let hit = cache.match_contracts(&[
            "2222222222222222222222222222222222222222222222222222222222222222".to_string(),
        ]);
        assert!(hit.cache_hit);
        assert!(hit.lean_verified);
        assert_eq!(hit.matched_contracts, 1);
        assert_eq!(hit.provenance_badges, vec!["✓ Lean 4 proved"]);

        // Refuted hash does NOT hit
        let refuted_miss = cache.match_contracts(&[
            "3333333333333333333333333333333333333333333333333333333333333333".to_string(),
        ]);
        assert!(!refuted_miss.cache_hit);
        assert_eq!(refuted_miss.matched_contracts, 0);

        // Unknown hash does NOT hit
        let unknown_miss = cache.match_contracts(&[
            "9999999999999999999999999999999999999999999999999999999999999999".to_string(),
        ]);
        assert!(!unknown_miss.cache_hit);
    }

    #[test]
    fn valence_cache_fails_closed_on_malformed_hashes_or_schema() {
        assert!(ValenceVerificationCache::from_json_str("not json").is_err());
        assert!(ValenceVerificationCache::from_json_str(
            r#"{"schema": "valence.other.v1", "entries": {}}"#
        )
        .expect_err("wrong schema")
        .contains("valence_cache.schema"));
        // Uppercase non-canonical BLAKE3 hex must fail closed.
        assert!(ValenceVerificationCache::from_json_str(
            r#"{"schema": "valence.verification-cache.v1", "entries": {"k": {"canonical_fn_blake3": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", "verdict": "Verified"}}}"#
        )
        .expect_err("uppercase hash")
        .contains("canonical_fn_blake3"));
        assert!(ValenceVerificationCache::from_json_str(
            r#"{"schema": "valence.verification-cache.v1", "entries": {"k": {"canonical_fn_blake3": "1111111111111111111111111111111111111111111111111111111111111111", "verdict": "Bogus"}}}"#
        )
        .expect_err("bad verdict")
        .contains("verdict"));
    }

    #[test]
    fn renders_and_injects_tminus1_section_with_fleet_correlation() {
        let quantities = KamaciteQuantitiesInventory::from_json_str(sample_quantity_receipt_json())
            .expect("quantities");
        let cache =
            ValenceVerificationCache::from_json_str(sample_valence_cache_json()).expect("cache");
        let fleet = FleetReuseInventory::from_json_str(
            r#"{
                "schema_version": 1,
                "entries": [{
                    "crate_name": "content_identity_core",
                    "qualified_path": "content_identity_core::hex::is_blake3_hex",
                    "fn_name": "is_blake3_hex",
                    "signature": "pub fn is_blake3_hex(value: &str) -> bool",
                    "ast_hash": "1111111111111111111111111111111111111111111111111111111111111111"
                }]
            }"#,
        )
        .expect("fleet");
        let matches = fleet.rank_matches("blake3-hex", None, DEFAULT_FLEET_REUSE_LIMIT);

        let design = inject_tminus1_quantities_and_valence_into_design(
            "# Design\n\n## Context\n\nDemo.\n",
            Some(&quantities.quantities),
            Some(&cache),
            Some(&matches),
        );
        assert!(design.contains(TMINUS1_QUANTITIES_VALENCE_DESIGN_HEADING));
        assert!(design.contains("- **`TimeoutMs`** (`rpc_timeout`)"));
        assert!(design.contains(
            "dimension: `time`, unit: `ms`, character: `absolute`, non_negative: `true`"
        ));
        assert!(design.contains("Banned raw types: `Duration`, `f64`, `u64`"));
        assert!(design.contains("Governed field stems: `rpc_timeout_ms`, `timeout_ms`"));
        assert!(design.contains("- **`content_identity_core::is_blake3_hex`**"));
        assert!(design.contains("Proof badges: ✓ FCIS pure · ✓ Lean 4 proved"));
        assert!(design.contains("Cross-repo reuse: 3 repos (`cairn`, `kiln`, `vein`)"));
    }
}
