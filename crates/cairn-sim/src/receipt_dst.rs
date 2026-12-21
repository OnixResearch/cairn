//! Suite 2: Cryptographic Receipt Forgery & Canonical Hash Property Sweep.
//!
//! Drives `RecipeVerificationReceiptV1`, `ScopedClaimArchivePackV1`,
//! `FloatingCairnSyncTipV1`, `agent_receipt`, and `ValenceVerificationCache`
//! across `100+` deterministic seeds, randomly flipping bytes, nibbles, fields,
//! and ordering while asserting fail-closed rejection and canonical hash
//! determinism, plus explicit negative oracles.

use std::collections::BTreeMap;

use cairn_advisory::governance_fabric::{
    compute_floating_cairn_sync_tip, pack_scoped_claim_archive,
    verify_and_unpack_scoped_claim_archive, ArchivedSpecChangeDelta, ScopedClaimArchivePayload,
};
use cairn_advisory::CLAIM_SCHEMA_V1;
use cairn_core::{
    agent_run_preserves_receipt_hash, agent_run_receipt_hash, agent_run_receipt_issues,
    evaluate_agent_run_completion, positive_agent_run_fixture, ValenceVerificationCache,
    VALENCE_VERIFICATION_CACHE_SCHEMA_V1,
};
use cairn_gate_contract::{
    compute_recipe_attestation_digest, partition_review_surface, validate_floating_cairn_sync_tip,
    validate_recipe_verification_receipt, validate_scoped_claim_archive_pack,
    FloatingCairnSyncTipV1, FodProvenanceBinding, OctetCheckBundleBinding, RecipeDerivationMode,
    RecipeVerificationReceiptV1, ReviewSurfacePartition, ScopedClaimArchivePackV1,
    RECIPE_VERIFICATION_RECEIPT_SCHEMA_V1,
};

use crate::error::SimError;
use crate::rng::SimRng;

/// Default seed count for the cryptographic receipt forgery sweep.
pub const DEFAULT_RECEIPT_SEEDS: u64 = 128;

/// Telemetry summary produced by a single seeded receipt forgery sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptSweepSummary {
    pub seed: u64,
    pub repro: String,
    pub forgeries_rejected: usize,
    pub valid_checks_passed: usize,
}

/// Asserts that a forged receipt/cache validation returned `Err` (or invalid verdict).
pub fn assert_forgery_rejected(
    repro: &str,
    target: &'static str,
    mutation: &str,
    accepted: bool,
) -> Result<(), SimError> {
    if accepted {
        return Err(SimError::ForgeryAccepted {
            repro: repro.to_string(),
            target,
            mutation: mutation.to_string(),
        });
    }
    Ok(())
}

/// Runs all 5 receipt/cache forgery and determinism sweeps for a single seed.
pub fn run_receipt_seed(seed: u64) -> Result<ReceiptSweepSummary, SimError> {
    let mut rng = SimRng::from_seed(seed);
    let repro = rng.repro_token();
    let mut forgeries_rejected: usize = 0;
    let mut valid_checks_passed: usize = 0;

    let (v1, f1) = sweep_recipe_verification_receipt(&mut rng, &repro)?;
    valid_checks_passed = valid_checks_passed.saturating_add(v1);
    forgeries_rejected = forgeries_rejected.saturating_add(f1);

    let (v2, f2) = sweep_scoped_claim_archive_pack(&mut rng, &repro)?;
    valid_checks_passed = valid_checks_passed.saturating_add(v2);
    forgeries_rejected = forgeries_rejected.saturating_add(f2);

    let (v3, f3) = sweep_floating_cairn_sync_tip(&mut rng, &repro)?;
    valid_checks_passed = valid_checks_passed.saturating_add(v3);
    forgeries_rejected = forgeries_rejected.saturating_add(f3);

    let (v4, f4) = sweep_agent_receipt(&mut rng, &repro)?;
    valid_checks_passed = valid_checks_passed.saturating_add(v4);
    forgeries_rejected = forgeries_rejected.saturating_add(f4);

    let (v5, f5) = sweep_valence_verification_cache(&mut rng, &repro)?;
    valid_checks_passed = valid_checks_passed.saturating_add(v5);
    forgeries_rejected = forgeries_rejected.saturating_add(f5);

    Ok(ReceiptSweepSummary {
        seed,
        repro,
        forgeries_rejected,
        valid_checks_passed,
    })
}

/// Runs `seed_count` consecutive receipt forgery sweeps.
pub fn run_receipt_sweep(seed_count: u64) -> Result<Vec<ReceiptSweepSummary>, SimError> {
    let mut summaries = Vec::with_capacity(usize::try_from(seed_count).unwrap_or(0));
    for seed in 1..=seed_count {
        summaries.push(run_receipt_seed(seed)?);
    }
    Ok(summaries)
}

/// Negative oracle proof: when a broken validator accepts a forged receipt,
/// [`assert_forgery_rejected`] MUST return [`SimError::ForgeryAccepted`].
pub fn verify_negative_forgery_oracle() -> Result<(), SimError> {
    match assert_forgery_rejected(
        "negative-oracle:forgery",
        "RecipeVerificationReceiptV1",
        "simulated_permissive_validator",
        true,
    ) {
        Err(SimError::ForgeryAccepted { .. }) => Ok(()),
        Ok(()) | Err(_) => Err(SimError::NegativeOracleDidNotFire {
            oracle: "receipt_forgery_accepted",
        }),
    }
}

fn sweep_recipe_verification_receipt(
    rng: &mut SimRng,
    repro: &str,
) -> Result<(usize, usize), SimError> {
    let mode_idx = rng.next_usize(3);
    let (mode, review_partition) = match mode_idx {
        0 => (
            RecipeDerivationMode::HermeticRecipe,
            ReviewSurfacePartition::VerifiedDerived,
        ),
        1 => (
            RecipeDerivationMode::PijulResidual,
            ReviewSurfacePartition::IrreducibleDelta,
        ),
        _ => (
            RecipeDerivationMode::FodInference,
            ReviewSurfacePartition::FodPinnedBoundary,
        ),
    };

    let claimed = rng.next_blake3_hex("recipe-claimed");
    let replayed = if matches!(
        mode,
        RecipeDerivationMode::HermeticRecipe | RecipeDerivationMode::FodInference
    ) {
        claimed.clone()
    } else {
        rng.next_blake3_hex("recipe-replayed")
    };
    let fod_provenance = if mode == RecipeDerivationMode::FodInference {
        Some(FodProvenanceBinding {
            expected_tree_id: claimed.clone(),
            prompt_digest: rng.next_blake3_hex("fod-prompt"),
            model_weights_blake3: rng.next_blake3_hex("fod-weights"),
            seed: rng.next_u64(),
        })
    } else {
        None
    };
    let octet_bundle =
        if review_partition == ReviewSurfacePartition::VerifiedDerived || rng.chance(2, 3) {
            Some(OctetCheckBundleBinding {
                bundle_digest: rng.next_blake3_hex("octet-bundle"),
                passed_checks: vec![String::from("verified_purity"), String::from("no_panics")],
                failed_checks: Vec::new(),
            })
        } else {
            None
        };

    let mut receipt = RecipeVerificationReceiptV1 {
        schema_version: RECIPE_VERIFICATION_RECEIPT_SCHEMA_V1.to_string(),
        drv_id: rng.next_blake3_hex("drv-id"),
        mode,
        claimed_tree_id: claimed,
        replayed_tree_id: replayed,
        recipe_digest: rng.next_blake3_hex("recipe-digest"),
        tool_closure_digest: rng.next_blake3_hex("tool-closure"),
        review_partition,
        fod_provenance,
        octet_bundle,
        attestation_digest: String::new(),
    };
    receipt.attestation_digest = compute_recipe_attestation_digest(&receipt);

    // Valid checks + deterministic digest + JSON roundtrip + review partition summary.
    if let Err(err) = validate_recipe_verification_receipt(&receipt) {
        return Err(SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "RecipeVerificationReceiptV1",
            detail: err.to_string(),
        });
    }
    let digest_a = compute_recipe_attestation_digest(&receipt);
    let json = serde_json::to_string(&receipt)?;
    let decoded: RecipeVerificationReceiptV1 = serde_json::from_str(&json)?;
    let digest_b = compute_recipe_attestation_digest(&decoded);
    if digest_a != digest_b {
        return Err(SimError::DeterminismDivergence {
            repro: repro.to_string(),
            subject: String::from("RecipeVerificationReceiptV1.attestation_digest"),
            expected: digest_a,
            actual: digest_b,
        });
    }
    let summary_a = partition_review_surface(std::slice::from_ref(&receipt)).map_err(|err| {
        SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "ReviewSurfaceSummary",
            detail: err.to_string(),
        }
    })?;
    let summary_b = partition_review_surface(std::slice::from_ref(&decoded)).map_err(|err| {
        SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "ReviewSurfaceSummary",
            detail: err.to_string(),
        }
    })?;
    if summary_a.surface_digest != summary_b.surface_digest {
        return Err(SimError::DeterminismDivergence {
            repro: repro.to_string(),
            subject: String::from("ReviewSurfaceSummary.surface_digest"),
            expected: summary_a.surface_digest,
            actual: summary_b.surface_digest,
        });
    }

    let mut forgeries: usize = 0;

    // Mutation 1: Flip nibble in attestation_digest.
    let mut m1 = receipt.clone();
    m1.attestation_digest = rng.flip_hex_nibble(&m1.attestation_digest);
    assert_forgery_rejected(
        repro,
        "RecipeVerificationReceiptV1",
        "flip_attestation_nibble",
        validate_recipe_verification_receipt(&m1).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 2: Flip nibble in drv_id without updating attestation.
    let mut m2 = receipt.clone();
    m2.drv_id = rng.flip_hex_nibble(&m2.drv_id);
    assert_forgery_rejected(
        repro,
        "RecipeVerificationReceiptV1",
        "flip_drv_id_nibble",
        validate_recipe_verification_receipt(&m2).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 3: Uppercase non-canonical hex in recipe_digest.
    let mut m3 = receipt.clone();
    m3.recipe_digest = m3.recipe_digest.to_ascii_uppercase();
    if m3.recipe_digest == receipt.recipe_digest {
        m3.recipe_digest.replace_range(0..1, "A");
    }
    m3.attestation_digest = compute_recipe_attestation_digest(&m3);
    assert_forgery_rejected(
        repro,
        "RecipeVerificationReceiptV1",
        "uppercase_recipe_digest",
        validate_recipe_verification_receipt(&m3).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 4: Wrong schema version (even with recomputed attestation).
    let mut m4 = receipt.clone();
    m4.schema_version = String::from("cairn.recipe-verification-receipt.v99");
    m4.attestation_digest = compute_recipe_attestation_digest(&m4);
    assert_forgery_rejected(
        repro,
        "RecipeVerificationReceiptV1",
        "corrupt_schema_version",
        validate_recipe_verification_receipt(&m4).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 5: Mode-specific policy violation with recomputed attestation.
    let mut m5 = receipt.clone();
    match m5.mode {
        RecipeDerivationMode::HermeticRecipe => {
            m5.replayed_tree_id = rng.flip_hex_nibble(&m5.replayed_tree_id);
        }
        RecipeDerivationMode::PijulResidual => {
            m5.review_partition = ReviewSurfacePartition::VerifiedDerived;
        }
        RecipeDerivationMode::FodInference => {
            m5.fod_provenance = None;
        }
    }
    m5.attestation_digest = compute_recipe_attestation_digest(&m5);
    assert_forgery_rejected(
        repro,
        "RecipeVerificationReceiptV1",
        "policy_invariant_bypass",
        validate_recipe_verification_receipt(&m5).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 6: Inject failed Octet check with recomputed attestation.
    let mut m6 = receipt;
    m6.octet_bundle = Some(OctetCheckBundleBinding {
        bundle_digest: rng.next_blake3_hex("forged-octet"),
        passed_checks: vec![String::from("verified_purity")],
        failed_checks: vec![String::from("no_unwrap")],
    });
    m6.attestation_digest = compute_recipe_attestation_digest(&m6);
    assert_forgery_rejected(
        repro,
        "RecipeVerificationReceiptV1",
        "failed_octet_check_bundle",
        validate_recipe_verification_receipt(&m6).is_ok(),
    )?;
    forgeries += 1;

    Ok((2, forgeries))
}

fn sweep_scoped_claim_archive_pack(
    rng: &mut SimRng,
    repro: &str,
) -> Result<(usize, usize), SimError> {
    let claim_count = rng.range_inclusive(2, 4);
    let shared_chunk = {
        let mut buf = [0_u8; 32];
        rng.fill_bytes(&mut buf);
        buf
    };

    let mut payloads = Vec::with_capacity(claim_count);
    for idx in 0..claim_count {
        let mut raw = Vec::with_capacity(64);
        raw.extend_from_slice(&shared_chunk);
        let mut tail = [0_u8; 24];
        rng.fill_bytes(&mut tail);
        raw.extend_from_slice(&tail);
        payloads.push(ScopedClaimArchivePayload {
            claim_id: rng.next_blake3_hex(&format!("claim-{idx}")),
            claim_schema: CLAIM_SCHEMA_V1.to_string(),
            receipt_digest: rng.next_blake3_hex(&format!("claim-receipt-{idx}")),
            canonical_payload: raw,
        });
    }

    let packed_a =
        pack_scoped_claim_archive("sim-archive-change", 32, &payloads).map_err(|err| {
            SimError::ValidFixtureRejected {
                repro: repro.to_string(),
                target: "ScopedClaimArchivePackV1",
                detail: err.to_string(),
            }
        })?;

    // Order-independence check: shuffling input payloads yields bit-identical pack root digest.
    let mut shuffled = payloads.clone();
    rng.shuffle(&mut shuffled);
    let packed_b =
        pack_scoped_claim_archive("sim-archive-change", 32, &shuffled).map_err(|err| {
            SimError::ValidFixtureRejected {
                repro: repro.to_string(),
                target: "ScopedClaimArchivePackV1",
                detail: err.to_string(),
            }
        })?;
    if packed_a.manifest.pack_root_digest != packed_b.manifest.pack_root_digest {
        return Err(SimError::DeterminismDivergence {
            repro: repro.to_string(),
            subject: String::from("ScopedClaimArchivePackV1.pack_root_digest"),
            expected: packed_a.manifest.pack_root_digest,
            actual: packed_b.manifest.pack_root_digest,
        });
    }

    // Wire-contract validation via JSON projection to cairn-gate-contract.
    let manifest_json = serde_json::to_string(&packed_a.manifest)?;
    let wire_pack: ScopedClaimArchivePackV1 = serde_json::from_str(&manifest_json)?;
    if let Err(err) = validate_scoped_claim_archive_pack(&wire_pack) {
        return Err(SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "ScopedClaimArchivePackV1",
            detail: err.to_string(),
        });
    }

    // Exact lossless unpack check.
    let unpacked =
        verify_and_unpack_scoped_claim_archive(&packed_a.manifest, &packed_a.iroh_cas_chunks)
            .map_err(|err| SimError::ValidFixtureRejected {
                repro: repro.to_string(),
                target: "ScopedClaimArchivePackV1.unpack",
                detail: err.to_string(),
            })?;
    for claim in &payloads {
        if unpacked.get(&claim.claim_id) != Some(&claim.canonical_payload) {
            return Err(SimError::DeterminismDivergence {
                repro: repro.to_string(),
                subject: format!("ScopedClaimArchivePackV1.payload[{}]", claim.claim_id),
                expected: blake3::hash(&claim.canonical_payload).to_hex().to_string(),
                actual: String::from("mismatch"),
            });
        }
    }

    let mut forgeries: usize = 0;

    // Mutation 1: Flip nibble in pack_root_digest.
    let mut m1 = wire_pack.clone();
    m1.pack_root_digest = rng.flip_hex_nibble(&m1.pack_root_digest);
    assert_forgery_rejected(
        repro,
        "ScopedClaimArchivePackV1",
        "flip_pack_root_digest",
        validate_scoped_claim_archive_pack(&m1).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 2: Break canonical ordering of entries.
    let mut m2 = wire_pack.clone();
    m2.entries.reverse();
    assert_forgery_rejected(
        repro,
        "ScopedClaimArchivePackV1",
        "non_canonical_entry_order",
        validate_scoped_claim_archive_pack(&m2).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 3: Tamper uncompressed_bytes accounting.
    let mut m3 = wire_pack.clone();
    m3.uncompressed_bytes = m3.uncompressed_bytes.saturating_add(1);
    assert_forgery_rejected(
        repro,
        "ScopedClaimArchivePackV1",
        "tamper_uncompressed_bytes",
        validate_scoped_claim_archive_pack(&m3).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 4: Corrupt one byte inside an Iroh CAS chunk.
    let mut corrupted_chunks = packed_a.iroh_cas_chunks.clone();
    if let Some(first_val) = corrupted_chunks.values_mut().next() {
        if let Some(first_byte) = first_val.first_mut() {
            *first_byte ^= 0x01;
        }
    }
    assert_forgery_rejected(
        repro,
        "ScopedClaimArchivePackV1",
        "corrupt_iroh_cas_chunk_byte",
        verify_and_unpack_scoped_claim_archive(&packed_a.manifest, &corrupted_chunks).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 5: Drop one Iroh CAS chunk.
    let mut missing_chunks = packed_a.iroh_cas_chunks;
    if let Some(first_key) = missing_chunks.keys().next().cloned() {
        missing_chunks.remove(&first_key);
    }
    assert_forgery_rejected(
        repro,
        "ScopedClaimArchivePackV1",
        "missing_iroh_cas_chunk",
        verify_and_unpack_scoped_claim_archive(&packed_a.manifest, &missing_chunks).is_ok(),
    )?;
    forgeries += 1;

    Ok((2, forgeries))
}

fn sweep_floating_cairn_sync_tip(
    rng: &mut SimRng,
    repro: &str,
) -> Result<(usize, usize), SimError> {
    let mut base_specs = BTreeMap::new();
    base_specs.insert(
        String::from(".cairn/specs/core/spec.md"),
        format!("# Core Spec seed={}\n", rng.next_u64()).into_bytes(),
    );

    let delta_count = rng.range_inclusive(2, 4);
    let mut deltas = Vec::with_capacity(delta_count);
    for idx in 0..delta_count {
        let mut added = BTreeMap::new();
        let mut reqs = BTreeMap::new();
        reqs.insert(
            format!("sim.req.{idx}"),
            format!(
                "Requirement text for delta {idx} entropy={}",
                rng.next_u64()
            ),
        );
        added.insert(String::from(".cairn/specs/core/spec.md"), reqs);
        deltas.push(ArchivedSpecChangeDelta {
            change_id: format!("chg-{idx:02}-{}", rng.next_usize(1000)),
            added_requirements: added,
            removed_requirements: BTreeMap::new(),
        });
    }

    let res_a = compute_floating_cairn_sync_tip(&base_specs, &deltas, None).map_err(|err| {
        SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "FloatingCairnSyncTipV1",
            detail: err.to_string(),
        }
    })?;

    // Commutativity check under random permutation of archived deltas.
    let mut permuted = deltas.clone();
    rng.shuffle(&mut permuted);
    let res_b = compute_floating_cairn_sync_tip(
        &base_specs,
        &permuted,
        Some(&res_a.tip.accepted_specs_digest),
    )
    .map_err(|err| SimError::ValidFixtureRejected {
        repro: repro.to_string(),
        target: "FloatingCairnSyncTipV1",
        detail: err.to_string(),
    })?;

    if res_a.tip.accepted_specs_digest != res_b.tip.accepted_specs_digest
        || res_a.materialized_specs != res_b.materialized_specs
    {
        return Err(SimError::DeterminismDivergence {
            repro: repro.to_string(),
            subject: String::from("FloatingCairnSyncTipV1.commutativity"),
            expected: res_a.tip.accepted_specs_digest,
            actual: res_b.tip.accepted_specs_digest,
        });
    }
    if !res_b.tip.early_cutoff_reused {
        return Err(SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "FloatingCairnSyncTipV1.early_cutoff",
            detail: String::from(
                "expected early_cutoff_reused == true on identical accepted digest",
            ),
        });
    }

    let tip_json = serde_json::to_string(&res_a.tip)?;
    let wire_tip: FloatingCairnSyncTipV1 = serde_json::from_str(&tip_json)?;
    if let Err(err) = validate_floating_cairn_sync_tip(&wire_tip) {
        return Err(SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "FloatingCairnSyncTipV1",
            detail: err.to_string(),
        });
    }

    let mut forgeries: usize = 0;

    // Mutation 1: Flip nibble in tip_digest.
    let mut m1 = wire_tip.clone();
    m1.tip_digest = rng.flip_hex_nibble(&m1.tip_digest);
    assert_forgery_rejected(
        repro,
        "FloatingCairnSyncTipV1",
        "flip_tip_digest",
        validate_floating_cairn_sync_tip(&m1).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 2: Flip nibble in accepted_specs_digest.
    let mut m2 = wire_tip.clone();
    m2.accepted_specs_digest = rng.flip_hex_nibble(&m2.accepted_specs_digest);
    assert_forgery_rejected(
        repro,
        "FloatingCairnSyncTipV1",
        "flip_accepted_specs_digest",
        validate_floating_cairn_sync_tip(&m2).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 3: Non-canonical archived_change_ids ordering.
    let mut m3 = wire_tip.clone();
    m3.archived_change_ids.reverse();
    assert_forgery_rejected(
        repro,
        "FloatingCairnSyncTipV1",
        "non_canonical_change_id_order",
        validate_floating_cairn_sync_tip(&m3).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 4: Duplicate archived_change_id.
    let mut m4 = wire_tip;
    if let Some(first) = m4.archived_change_ids.first().cloned() {
        m4.archived_change_ids.insert(0, first);
    }
    assert_forgery_rejected(
        repro,
        "FloatingCairnSyncTipV1",
        "duplicate_archived_change_id",
        validate_floating_cairn_sync_tip(&m4).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 5: Conflicting requirement text across two deltas must fail closed.
    let mut conflicting = deltas;
    let mut conflict_added = BTreeMap::new();
    let mut conflict_reqs = BTreeMap::new();
    conflict_reqs.insert(
        String::from("sim.req.0"),
        String::from("CONFLICTING requirement text"),
    );
    conflict_added.insert(String::from(".cairn/specs/core/spec.md"), conflict_reqs);
    conflicting.push(ArchivedSpecChangeDelta {
        change_id: String::from("chg-conflict"),
        added_requirements: conflict_added,
        removed_requirements: BTreeMap::new(),
    });
    assert_forgery_rejected(
        repro,
        "FloatingCairnSyncTipV1",
        "conflicting_spec_delta",
        compute_floating_cairn_sync_tip(&base_specs, &conflicting, None).is_ok(),
    )?;
    forgeries += 1;

    Ok((2, forgeries))
}

fn sweep_agent_receipt(rng: &mut SimRng, repro: &str) -> Result<(usize, usize), SimError> {
    let mut base = positive_agent_run_fixture();
    let task_id = format!("sim-task-{}", rng.next_u64());
    base["task_id"] = serde_json::Value::String(task_id.clone());
    let computed_hash = agent_run_receipt_hash(&base);
    base["receipt_hash"] = serde_json::Value::String(computed_hash.clone());

    // Canonical Preserves hash determinism + key-order invariance.
    let preserves_a =
        agent_run_preserves_receipt_hash(&base).map_err(|err| SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "agent_receipt.preserves_hash",
            detail: err,
        })?;
    let mut reordered_map = serde_json::Map::new();
    if let Some(obj) = base.as_object() {
        let mut keys: Vec<String> = obj.keys().cloned().collect();
        rng.shuffle(&mut keys);
        for key in keys {
            if let Some(val) = obj.get(&key) {
                reordered_map.insert(key, val.clone());
            }
        }
    }
    let reordered = serde_json::Value::Object(reordered_map);
    let preserves_b = agent_run_preserves_receipt_hash(&reordered).map_err(|err| {
        SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "agent_receipt.preserves_hash",
            detail: err,
        }
    })?;
    if preserves_a != preserves_b {
        return Err(SimError::DeterminismDivergence {
            repro: repro.to_string(),
            subject: String::from("agent_receipt.preserves_key_order"),
            expected: preserves_a,
            actual: preserves_b,
        });
    }

    let mut forgeries: usize = 0;

    // Mutation 1: Flip nibble in receipt_hash -> must emit hash mismatch issue.
    let mut m1 = base.clone();
    m1["receipt_hash"] = serde_json::Value::String(rng.flip_hex_nibble(&computed_hash));
    let m1_issues = agent_run_receipt_issues(&m1);
    let m1_caught = m1_issues.iter().any(|i| i.code.contains("hash"));
    assert_forgery_rejected(repro, "agent_receipt", "flip_receipt_hash", !m1_caught)?;
    forgeries += 1;

    // Mutation 2: Mutate task_id without updating receipt_hash -> must emit hash mismatch.
    let mut m2 = base.clone();
    m2["task_id"] = serde_json::Value::String(format!("{task_id}-tampered"));
    let m2_issues = agent_run_receipt_issues(&m2);
    let m2_caught = m2_issues.iter().any(|i| i.code.contains("hash"));
    assert_forgery_rejected(
        repro,
        "agent_receipt",
        "tamper_task_id_stale_hash",
        !m2_caught,
    )?;
    forgeries += 1;

    // Mutation 3: Blank plan_hash even with recomputed receipt_hash -> must fail completion gate.
    let mut m3 = base.clone();
    m3["plan_hash"] = serde_json::Value::String(String::new());
    let m3_hash = agent_run_receipt_hash(&m3);
    m3["receipt_hash"] = serde_json::Value::String(m3_hash);
    let m3_report = evaluate_agent_run_completion(&m3);
    assert_forgery_rejected(
        repro,
        "agent_receipt",
        "empty_plan_hash",
        m3_report.valid
            || !m3_report
                .issues
                .iter()
                .any(|i| i.code == "plan.missing_hash"),
    )?;
    forgeries += 1;

    // Mutation 4: Uncaptured forbidden nondeterminism -> must fail completion gate.
    let mut m4 = base;
    m4["nondeterminism_manifest"] = serde_json::json!({
        "captured": [],
        "forbidden_uncaptured": [{"class": "clock"}]
    });
    let m4_hash = agent_run_receipt_hash(&m4);
    m4["receipt_hash"] = serde_json::Value::String(m4_hash);
    let m4_report = evaluate_agent_run_completion(&m4);
    assert_forgery_rejected(
        repro,
        "agent_receipt",
        "uncaptured_nondeterminism",
        m4_report.valid
            || !m4_report
                .issues
                .iter()
                .any(|i| i.code == "nondeterminism.uncaptured"),
    )?;
    forgeries += 1;

    Ok((1, forgeries))
}

fn sweep_valence_verification_cache(
    rng: &mut SimRng,
    repro: &str,
) -> Result<(usize, usize), SimError> {
    let entry_count = rng.range_inclusive(2, 4);
    let mut keys_and_entries = Vec::with_capacity(entry_count);
    let mut target_fn_hash = String::new();
    for idx in 0..entry_count {
        let fn_hash = rng.next_blake3_hex(&format!("val-fn-{idx}"));
        if idx == 0 {
            target_fn_hash = fn_hash.clone();
        }
        let contract_hash = rng.next_blake3_hex(&format!("val-contract-{idx}"));
        let policy_hash = rng.next_blake3_hex(&format!("val-policy-{idx}"));
        let proof_hash = rng.next_blake3_hex(&format!("val-proof-{idx}"));
        let key_hash = rng.next_blake3_hex(&format!("val-key-{idx}"));
        let entry_val = serde_json::json!({
            "key_hash": key_hash,
            "canonical_fn_blake3": fn_hash,
            "contract_hash": contract_hash,
            "policy_hash": policy_hash,
            "verifier_kind": "lean4_proof",
            "verdict": "verified",
            "verifier_version": "lean-4.35",
            "proof_artifact_hash": proof_hash,
            "provenance_badge": "lean4-triple-kernel",
            "observed_repos": ["cairn", "vein"]
        });
        keys_and_entries.push((key_hash, entry_val));
    }

    let json_a = build_valence_cache_json(VALENCE_VERIFICATION_CACHE_SCHEMA_V1, &keys_and_entries)?;
    let mut shuffled = keys_and_entries.clone();
    rng.shuffle(&mut shuffled);
    let json_b = build_valence_cache_json(VALENCE_VERIFICATION_CACHE_SCHEMA_V1, &shuffled)?;

    let cache_a = ValenceVerificationCache::from_json_str(&json_a).map_err(|err| {
        SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "ValenceVerificationCache",
            detail: err,
        }
    })?;
    let cache_b = ValenceVerificationCache::from_json_str(&json_b).map_err(|err| {
        SimError::ValidFixtureRejected {
            repro: repro.to_string(),
            target: "ValenceVerificationCache",
            detail: err,
        }
    })?;

    if cache_a.verified_summaries() != cache_b.verified_summaries()
        || cache_a.lookup_verified_for_hash(&target_fn_hash)
            != cache_b.lookup_verified_for_hash(&target_fn_hash)
    {
        return Err(SimError::DeterminismDivergence {
            repro: repro.to_string(),
            subject: String::from("ValenceVerificationCache.summary_order_invariance"),
            expected: format!("{:?}", cache_a.verified_summaries()),
            actual: format!("{:?}", cache_b.verified_summaries()),
        });
    }

    let mut forgeries: usize = 0;

    // Mutation 1: Wrong schema tag.
    let bad_schema = build_valence_cache_json("valence.verification-cache.v99", &keys_and_entries)?;
    assert_forgery_rejected(
        repro,
        "ValenceVerificationCache",
        "invalid_schema",
        ValenceVerificationCache::from_json_str(&bad_schema).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 2: Uppercase / non-canonical canonical_fn_blake3.
    let mut bad_hex_entries = keys_and_entries.clone();
    bad_hex_entries[0].1["canonical_fn_blake3"] = serde_json::Value::String("Z".repeat(64));
    let bad_hex_json =
        build_valence_cache_json(VALENCE_VERIFICATION_CACHE_SCHEMA_V1, &bad_hex_entries)?;
    assert_forgery_rejected(
        repro,
        "ValenceVerificationCache",
        "non_hex_fn_blake3",
        ValenceVerificationCache::from_json_str(&bad_hex_json).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 3: Unsupported verdict value.
    let mut bad_verdict_entries = keys_and_entries.clone();
    bad_verdict_entries[0].1["verdict"] = serde_json::Value::String(String::from("forged_pass"));
    let bad_verdict_json =
        build_valence_cache_json(VALENCE_VERIFICATION_CACHE_SCHEMA_V1, &bad_verdict_entries)?;
    assert_forgery_rejected(
        repro,
        "ValenceVerificationCache",
        "unsupported_verdict",
        ValenceVerificationCache::from_json_str(&bad_verdict_json).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 4: Truncated contract_hash.
    let mut bad_contract_entries = keys_and_entries.clone();
    bad_contract_entries[0].1["contract_hash"] =
        serde_json::Value::String(String::from("deadbeef"));
    let bad_contract_json =
        build_valence_cache_json(VALENCE_VERIFICATION_CACHE_SCHEMA_V1, &bad_contract_entries)?;
    assert_forgery_rejected(
        repro,
        "ValenceVerificationCache",
        "truncated_contract_hash",
        ValenceVerificationCache::from_json_str(&bad_contract_json).is_ok(),
    )?;
    forgeries += 1;

    // Mutation 5: Empty entry key.
    let mut empty_key_entries = keys_and_entries;
    empty_key_entries[0].0 = String::from("   ");
    let empty_key_json =
        build_valence_cache_json(VALENCE_VERIFICATION_CACHE_SCHEMA_V1, &empty_key_entries)?;
    assert_forgery_rejected(
        repro,
        "ValenceVerificationCache",
        "empty_entry_key",
        ValenceVerificationCache::from_json_str(&empty_key_json).is_ok(),
    )?;
    forgeries += 1;

    Ok((1, forgeries))
}

fn build_valence_cache_json(
    schema: &str,
    entries: &[(String, serde_json::Value)],
) -> Result<String, SimError> {
    let mut map = serde_json::Map::new();
    for (k, v) in entries {
        map.insert(k.clone(), v.clone());
    }
    let doc = serde_json::json!({
        "schema": schema,
        "entries": serde_json::Value::Object(map),
    });
    Ok(serde_json::to_string(&doc)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dst_receipt_forgery_and_canonical_hash_128_seeds() -> Result<(), SimError> {
        let summaries = run_receipt_sweep(DEFAULT_RECEIPT_SEEDS)?;
        assert_eq!(summaries.len(), 128);
        let total_forgeries: usize = summaries.iter().map(|s| s.forgeries_rejected).sum();
        let total_valid: usize = summaries.iter().map(|s| s.valid_checks_passed).sum();
        // 25 distinct forgery mutations per seed * 128 seeds = 3,200 rejected forgeries.
        assert!(total_forgeries >= 128 * 25);
        assert!(total_valid >= 128 * 8);
        Ok(())
    }

    #[test]
    fn negative_oracle_fires_when_forgery_is_accepted() -> Result<(), SimError> {
        verify_negative_forgery_oracle()
    }
}
