use super::*;

#[test]
// r[verify cairn.concurrent_footprints.outcomes]
fn unknown_scope_unsupported_interpretation_and_bounds_stay_explicit() {
    let mut unknown = compatible_case();
    unknown.changes[0].unknown.push(UnknownScope {
        scope: "scheduler interaction".into(),
        kind: UnknownKind::IncompleteFootprint,
        detail: "scheduling behaviour is not declared".into(),
    });
    let report = analyze_concurrent_changes(&policy(), &unknown).unwrap();
    assert_eq!(report.obligations[0].outcome, ObligationOutcome::Unknown);
    assert!(!report.declaration_complete);
    assert_eq!(report.scoped_unknown.len(), 1);

    let mut unsupported = compatible_case();
    unsupported.changes[1].assumptions[0].finite_predicate = Some(FiniteExpr::Unsupported {
        construct: "affine-arithmetic".into(),
    });
    let report = analyze_concurrent_changes(&policy(), &unsupported).unwrap();
    assert_eq!(report.obligations[0].outcome, ObligationOutcome::Unknown);
    assert!(report.obligations[0]
        .outcome_basis
        .contains("unsupported finite interpretation"));

    let mut bounded = policy();
    bounded.bounds.max_worlds = 1;
    let report = analyze_concurrent_changes(&bounded, &compatible_case()).unwrap();
    assert_eq!(report.obligations[0].outcome, ObligationOutcome::Unknown);
    assert!(!report.exploration.bound_exhausted.is_empty());
    assert!(!report.exploration.complete);
}

#[test]
// r[verify cairn.concurrent_footprints.footprint]
fn incomplete_declaration_is_reported_instead_of_silently_ignored() {
    let mut case = compatible_case();
    case.changes[1].assumptions[0].consumed_change = "not-declared".into();
    let report = analyze_concurrent_changes(&policy(), &case).unwrap();
    assert!(report.obligations.is_empty());
    assert_eq!(report.gaps.len(), 1);
    assert_eq!(report.gaps[0].kind, "unresolved_change");
    assert!(!report.declaration_complete);
    assert!(!report.footprints.iter().all(|footprint| footprint.complete));
}

#[test]
// r[verify cairn.concurrent_footprints.obligation]
fn interface_configuration_and_operation_conflicts_are_explicit() {
    let mut mismatch = compatible_case();
    mismatch.changes[1].interfaces[0].configuration_blake3 = digest('d');
    mismatch.context.configurations.clear();
    let report = analyze_concurrent_changes(&policy(), &mismatch).unwrap();
    assert_eq!(report.obligations[0].outcome, ObligationOutcome::Conflict);
    assert!(report
        .interactions
        .iter()
        .any(|interaction| interaction.kind == InteractionKind::InterfaceConfigurationMismatch));

    let mut operation = compatible_case();
    operation.changes[0].interfaces[0].change_kind = InterfaceChange::Remove;
    operation.changes[1].interfaces[0].change_kind = InterfaceChange::Modify;
    let report = analyze_concurrent_changes(&policy(), &operation).unwrap();
    assert_eq!(report.obligations[0].outcome, ObligationOutcome::Conflict);
    assert!(report
        .interactions
        .iter()
        .any(|interaction| interaction.kind == InteractionKind::InterfaceOperationConflict));
}

#[test]
// r[verify cairn.concurrent_footprints.footprint]
fn malformed_declarations_are_rejected() {
    let mut unsupported = compatible_case();
    unsupported.schema = "cairn.unknown-case.v1".into();
    assert!(matches!(
        analyze_concurrent_changes(&policy(), &unsupported),
        Err(FootprintError::Unsupported(_))
    ));

    let mut duplicate = compatible_case();
    let extra = duplicate.changes[0].clone();
    duplicate.changes.push(extra);
    assert!(matches!(
        analyze_concurrent_changes(&policy(), &duplicate),
        Err(FootprintError::InvalidInput(_))
    ));

    let mut tampered = compatible_case();
    tampered.changes[0].revisions[0].contract_blake3 = digest('9');
    assert!(matches!(
        analyze_concurrent_changes(&policy(), &tampered),
        Err(FootprintError::RevisionMismatch(_))
    ));

    let mut self_consuming = compatible_case();
    self_consuming.changes[1].assumptions[0].consumed_change = "beta".into();
    assert!(matches!(
        analyze_concurrent_changes(&policy(), &self_consuming),
        Err(FootprintError::InvalidInput(_))
    ));

    let mut bad_order = compatible_case();
    bad_order.compositions[0].order = vec!["alpha".into(), "alpha".into()];
    assert!(matches!(
        analyze_concurrent_changes(&policy(), &bad_order),
        Err(FootprintError::InvalidInput(_))
    ));

    let mut bad_evidence = compatible_case();
    bad_evidence.joint_evidence.push(JointEvidence {
        id: "bad.evidence".into(),
        obligation: "unused".into(),
        combined_candidate_blake3: digest('1'),
        participants: vec!["alpha".into(), "beta".into()],
        compositions: Vec::new(),
        context: context(),
        affected_claims: Vec::new(),
        propositions: Vec::new(),
        assurance: AssuranceScope::Reviewed,
        scope: EvidenceScope::DeclaredComposition,
        artifact_blake3: "not-a-digest".into(),
    });
    assert!(matches!(
        analyze_concurrent_changes(&policy(), &bad_evidence),
        Err(FootprintError::InvalidInput(_))
    ));

    let mut empty_bounds = policy();
    empty_bounds.bounds.max_worlds = 0;
    assert!(matches!(
        analyze_concurrent_changes(&empty_bounds, &compatible_case()),
        Err(FootprintError::BoundExhaustion(_))
    ));
}

#[test]
// r[verify cairn.concurrent_footprints.bounds]
fn identical_inputs_produce_identical_reports_and_identities() {
    let case = compatible_case();
    let first = analyze_concurrent_changes(&policy(), &case).unwrap();
    let second = analyze_concurrent_changes(&policy(), &case).unwrap();
    assert_eq!(first.input_blake3, second.input_blake3);
    assert_eq!(first.policy_blake3, second.policy_blake3);
    assert_eq!(first.report_blake3, second.report_blake3);
    assert_eq!(first.obligations[0].id, second.obligations[0].id);
    assert_eq!(
        first.obligations[0].candidate.combined_candidate_blake3,
        second.obligations[0].candidate.combined_candidate_blake3
    );
}

#[test]
// r[verify cairn.concurrent_footprints.independence]
fn textual_collaboration_and_verification_impact_reports_remain_independent() {
    // These references are compile-time evidence that the existing reports
    // keep their own public surfaces and schemas.
    let _inspection: Option<cairn_core::verified::collaboration_resolution::Inspection> = None;
    assert_eq!(
        cairn_core::verified::verification_impact::VERIFICATION_IMPACT_SCHEMA_V1,
        "cairn.verification-impact.v1"
    );
    let report = analyze_concurrent_changes(&policy(), &compatible_case()).unwrap();
    assert_eq!(report.schema, REPORT_SCHEMA_V1);
    assert!(report
        .independent_reports
        .contains(&"textual_collaboration_conflict_resolution".to_string()));
    assert!(report
        .independent_reports
        .contains(&"verification_impact".to_string()));
    assert!(report.boundary.contains("remain independently usable"));
}
