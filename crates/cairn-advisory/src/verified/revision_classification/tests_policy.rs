use super::*;

#[test]
// r[verify cairn.revision_classification.transfer_disabled]
fn automated_evidence_transfer_is_always_disabled() {
    let (old_row, old_contract, new_row, new_contract) = base_contracts(is_true("flag"));
    let mapping = same_mapping(&["flag"]);
    let report = compare(
        &old_row,
        &old_contract,
        &new_row,
        &new_contract,
        &mapping,
        Vec::new(),
        no_correspondence(),
    );
    let request = EvidenceTransferRequest {
        schema: EVIDENCE_TRANSFER_SCHEMA_V1.into(),
        evidence_blake3: digest('e'),
        old_claim_blake3: digest('1'),
        new_claim_blake3: digest('2'),
        comparison_report_blake3: report.report_blake3.clone(),
        subject_blake3: report.context.subject_blake3.clone(),
        environment: report.context.environment.clone(),
        assumptions: BTreeSet::from(["finite-worlds".into()]),
    };
    let error = plan_evidence_transfer(&test_policy(), &report, &request).unwrap_err();
    assert_eq!(error.outcome(), "unsupported");
    assert!(error.to_string().contains("disabled"));
}

fn universe() -> EvidenceUniverse {
    EvidenceUniverse {
        checks: BTreeSet::from(["c1".into(), "c2".into()]),
        evidence_roles: BTreeSet::from(["r1".into(), "r2".into()]),
        assumptions: BTreeSet::from(["a".into()]),
    }
}

fn fragment(
    required_checks: &[&str],
    roles: &[&str],
    assumption_sets: &[&[&str]],
    universe: EvidenceUniverse,
) -> AcceptanceFragment {
    AcceptanceFragment {
        schema: ACCEPTANCE_FRAGMENT_SCHEMA_V1.into(),
        fragment: SUPPORTED_POLICY_FRAGMENT_V1.into(),
        required_checks: required_checks
            .iter()
            .map(|value| (*value).into())
            .collect(),
        evidence_roles: roles.iter().map(|value| (*value).into()).collect(),
        assumption_sets: assumption_sets
            .iter()
            .map(|set| set.iter().map(|value| (*value).into()).collect())
            .collect(),
        universe,
    }
}

fn policy_request(old: AcceptanceFragment, new: AcceptanceFragment) -> PolicyRevisionRequest {
    PolicyRevisionRequest {
        schema: POLICY_REVISION_REQUEST_SCHEMA_V1.into(),
        binding: PolicyRevisionBinding {
            old_policy_blake3: digest('1'),
            new_policy_blake3: digest('2'),
        },
        old,
        new,
    }
}

fn compare_fragments(old: AcceptanceFragment, new: AcceptanceFragment) -> PolicyComparisonReport {
    compare_policy_revisions(&test_policy(), &policy_request(old, new)).unwrap()
}

#[test]
// r[verify cairn.revision_classification.policy_fragment]
fn policy_tightening_is_distinct_from_widening_and_replays_its_witness() {
    let old = fragment(&["c1"], &["r1", "r2"], &[&["a"][..]], universe());
    let new = fragment(&["c1"], &["r1"], &[&["a"][..]], universe());
    let tightened = compare_fragments(old.clone(), new.clone());
    assert_eq!(tightened.classification, RevisionClass::Strengthening);
    assert_eq!(tightened.relation, SetRelation::Tightened);
    assert_eq!(tightened.supported_fragment, SUPPORTED_POLICY_FRAGMENT_V1);
    assert_eq!(tightened.universe.checks.len(), 2);
    assert_eq!(tightened.universe.evidence_roles.len(), 2);
    assert_eq!(tightened.universe.assumptions.len(), 1);
    assert_eq!(tightened.old.accepted_count, Some(4));
    assert_eq!(tightened.new.accepted_count, Some(2));
    assert!(tightened.inclusion[0].holds);
    assert!(!tightened.inclusion[1].holds);
    let witness = tightened.inclusion[1].witness.as_ref().unwrap();
    let replay = replay_policy_witness(&old, &new, witness).unwrap();
    assert!(replay.distinguishing);

    let widened = compare_fragments(new, old);
    assert_eq!(widened.classification, RevisionClass::Weakening);
    assert_eq!(widened.relation, SetRelation::Widened);
}

#[test]
// r[verify cairn.revision_classification.policy_fragment]
fn policy_incomparable_and_infeasible_sets_stay_visible() {
    let old = fragment(&["c1"], &["r1"], &[&["a"][..]], universe());
    let new = fragment(&["c2"], &["r1"], &[&["a"][..]], universe());
    let incompatible = compare_fragments(old, new);
    assert_eq!(incompatible.classification, RevisionClass::Incompatible);
    assert_eq!(incompatible.relation, SetRelation::Incomparable);
    for inclusion in &incompatible.inclusion {
        assert!(inclusion.witness.is_some());
    }

    let old = fragment(&["c1"], &["r1"], &[&["a"][..]], universe());
    let empty = fragment(&["c1"], &[], &[&["a"][..]], universe());
    let infeasible = compare_fragments(old, empty);
    assert_eq!(infeasible.classification, RevisionClass::Strengthening);
    assert!(infeasible.feasibility.new_accepted_empty);
    assert!(!infeasible.feasibility.new_feasible);
    assert!(infeasible.feasibility.vacuous_inclusion);
    assert_eq!(infeasible.new.accepted_count, Some(0));
    assert!(infeasible.inclusion[0].vacuous);
}

#[test]
// r[verify cairn.revision_classification.policy_fragment]
// r[verify cairn.revision_classification.bounds]
fn policy_universe_mismatch_is_incompatible_and_bounded_fragments_are_undetermined() {
    let mut other_universe = universe();
    other_universe.evidence_roles = BTreeSet::from(["r1".into()]);
    let old = fragment(&["c1"], &["r1"], &[&["a"][..]], universe());
    let new = fragment(&["c1"], &["r1"], &[&["a"][..]], other_universe);
    let mismatch = compare_fragments(old, new);
    assert_eq!(mismatch.classification, RevisionClass::Incompatible);
    assert_eq!(
        mismatch.unsupported.as_ref().unwrap().code,
        "universe_mismatch"
    );

    let mut policy = test_policy();
    policy.policy_fragment.max_checks = 1;
    let bounded = compare_policy_revisions(
        &policy,
        &policy_request(
            fragment(&["c1"], &["r1"], &[&["a"][..]], universe()),
            fragment(&["c1"], &["r1"], &[&["a"][..]], universe()),
        ),
    )
    .unwrap();
    assert_eq!(bounded.classification, RevisionClass::Undetermined);
    assert_eq!(bounded.relation, SetRelation::Unknown);
    assert_eq!(
        bounded.inconclusive.as_ref().unwrap().code,
        "fragment_bound"
    );
}
