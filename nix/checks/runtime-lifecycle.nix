{
  inputs,
  pkgs,
  rustCargoLock,
  nickelCohort,
}:
let
  inherit (inputs) self;
  system = pkgs.stdenv.hostPlatform.system;
  cairnPkg = self.packages.${system}.cairn;
in
{
  # r[impl cairn.nickel_toolchain.runtime_boundary]
  # r[verify cairn.nickel_toolchain.runtime_boundary]
  runtime-generated-policy-only =
    pkgs.runCommand "cairn-runtime-generated-policy-only"
      {
        nativeBuildInputs = [ ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        poison="$TMPDIR/poison"
        sentinel="$TMPDIR/nickel-started"
        mkdir -p "$poison"
        cat > "$poison/nickel" <<EOF
        #!${pkgs.runtimeShell}
        touch "$sentinel"
        exit 1
        EOF
        chmod +x "$poison/nickel"
        ${pkgs.coreutils}/bin/env -i \
          HOME="$TMPDIR" \
          PATH="$poison" \
          ${cairnPkg}/bin/.cairn-wrapped \
          status --root fixtures/basic > runtime-status.json
        grep -q '"valid": true' runtime-status.json
        test ! -e "$sentinel"
        touch $out
      '';

  # r[verify cairn.supersede.packaged_default_policy.foreign]
  # r[verify cairn.supersede.packaged_default_policy.explicit]
  packaged-foreign-working-directory =
    pkgs.runCommand "cairn-packaged-foreign-working-directory" { } ''
      pkg=${cairnPkg}
      mkdir -p "$TMPDIR/work"
      cd "$TMPDIR/work"
      "$pkg/bin/cairn" --version | grep -q '^cairn '
      "$pkg/bin/cairn" init --root repo > init.json
      "$pkg/bin/cairn" validate --root repo > validate.json
      grep -q '"valid": true' validate.json
      "$pkg/bin/cairn" status --root repo > status.json
      grep -q '"layout": "cairn"' status.json
      ${pkgs.coreutils}/bin/env CAIRN_POLICY=/nonexistent \
        "$pkg/bin/cairn" validate --root repo \
        --policy "$pkg/share/cairn/cairn-policy.json" > override.json
      grep -q '"source": "explicit"' override.json
      touch $out
    '';

  preserves-corpus-fresh =
    pkgs.runCommand "cairn-preserves-corpus-fresh"
      {
        nativeBuildInputs = [ ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        # r[impl cairn.determinism.preserves_corpus_ci_guard.clean_check]
        # r[verify cairn.determinism.preserves_corpus_ci_guard.clean_check]
        # r[verify cairn.determinism.preserves_corpus_ci_guard.validation]
        ${cairnPkg}/bin/cairn preserves-corpus update --path fixtures/preserves-canonicalization/corpus.json >preserves-corpus-fresh.json
        grep -q '"valid": true' preserves-corpus-fresh.json
        grep -q '"stale_count": 0' preserves-corpus-fresh.json
        touch $out
      '';

  preserves-corpus-stale-detects-drift =
    pkgs.runCommand "cairn-preserves-corpus-stale-detects-drift"
      {
        nativeBuildInputs = [ ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        # r[impl cairn.determinism.preserves_corpus_ci_guard.stale_detection]
        # r[verify cairn.determinism.preserves_corpus_ci_guard.stale_detection]
        substituteInPlace fixtures/preserves-canonicalization/corpus.json \
          --replace-fail '4111d2d01cd6f342ffbf86955fa72cd2af2e4cbb38d4db96bb3c28f77eb9661a' \
                         '0000000000000000000000000000000000000000000000000000000000000000'
        if ${cairnPkg}/bin/cairn preserves-corpus update --path fixtures/preserves-canonicalization/corpus.json >preserves-corpus-stale.json 2>preserves-corpus-stale.err; then
          echo "expected stale Preserves corpus check to fail" >&2
          exit 1
        fi
        grep -q '"valid": false' preserves-corpus-stale.json
        grep -q '"stale_count": 1' preserves-corpus-stale.json
        grep -q '"mutated": false' preserves-corpus-stale.json
        touch $out
      '';

  cairn-validate =
    pkgs.runCommand "cairn-validate"
      {
        nativeBuildInputs = [ ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        # r[verify cairn.supersede.repo_native_labels.check]
        ${cairnPkg}/bin/cairn validate --root . --strict > "$TMPDIR/cairn-validate.json"
        touch $out
      '';

  tracey-coverage =
    pkgs.runCommand "cairn-traceability-coverage"
      {
        nativeBuildInputs = [ ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        ${cairnPkg}/bin/cairn traceability coverage --root .
        touch $out
      '';

  trace-index-live-proof =
    pkgs.runCommand "cairn-trace-index-live-proof"
      {
        nativeBuildInputs = [ pkgs.gnugrep ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        cairn=${cairnPkg}/bin/cairn
        proof=proof
        stale_source=stale-source
        mkdir -p "$proof"

        "$cairn" requirement-registry export \
          --root . \
          --repository-id onixresearch/cairn \
          --revision-kind opaque \
          --revision nix-source-snapshot \
          --out "$proof/requirement-registry.json" \
          > "$proof/requirement-registry-export-receipt.json"
        "$cairn" traceability export \
          --root . \
          --registry "$proof/requirement-registry.json" \
          --out "$proof/trace-index.json" \
          > "$proof/trace-index-export-receipt.json"
        "$cairn" traceability verify \
          --root . \
          --registry "$proof/requirement-registry.json" \
          --index "$proof/trace-index.json" \
          > "$proof/trace-index-verify-receipt.json"
        "$cairn" traceability show cairn.trace_index.query \
          --index "$proof/trace-index.json" \
          > "$proof/trace-index-show-receipt.json"

        for receipt in \
          "$proof/requirement-registry-export-receipt.json" \
          "$proof/trace-index-export-receipt.json" \
          "$proof/trace-index-verify-receipt.json" \
          "$proof/trace-index-show-receipt.json"
        do
          grep -q '"valid": true' "$receipt"
          grep -q '"verdict": "pass"' "$receipt"
        done
        grep -Eq '"link_count": [1-9][0-9]*' \
          "$proof/trace-index-export-receipt.json"
        grep -Eq '"links": \[' \
          "$proof/trace-index-show-receipt.json"

        cp -r ${self} "$stale_source"
        chmod -R u+w "$stale_source"
        printf '\n// r[impl cairn.trace_index.query]\n' \
          >> "$stale_source/crates/cairn-cli/src/trace_index.rs"
        if "$cairn" traceability verify \
          --root "$stale_source" \
          --registry "$proof/requirement-registry.json" \
          --index "$proof/trace-index.json" \
          > "$proof/trace-index-stale-verify-receipt.json"
        then
          echo "expected stale trace-index verification to fail" >&2
          exit 1
        fi
        grep -q '"valid": false' \
          "$proof/trace-index-stale-verify-receipt.json"
        grep -q '"verdict": "fail"' \
          "$proof/trace-index-stale-verify-receipt.json"
        grep -Eq 'trace_index\.(link_stale|source_stale|source_unexpected)' \
          "$proof/trace-index-stale-verify-receipt.json"

        mkdir -p "$out"
        cp "$proof"/*.json "$out"/
      '';

  buoy-traceability-comparison =
    pkgs.runCommand "cairn-buoy-traceability-comparison"
      {
        nativeBuildInputs = [
          pkgs.gnugrep
          pkgs.diffutils
          pkgs.jq
        ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        cairn=${cairnPkg}/bin/cairn
        fixtures=fixtures/buoy-comparison/v1
        work=target/buoy-comparison-check
        mkdir -p "$work"

        find "$fixtures" -type f -print0 | sort -z | xargs -0 sha256sum \
          > "$work/fixtures-before.sha256"

        check_start=$(date +%s)
        "$cairn" traceability compare \
          --root . \
          --fixtures "$fixtures" \
          --out "$work/receipt.json" \
          --observations "$work/observations" \
          > "$work/stdout.json"
        check_end=$(date +%s)
        echo "$((check_end - check_start))" > "$work/check-elapsed-seconds.txt"
        wc -c < "$work/receipt.json" > "$work/receipt-size-bytes.txt"

        grep -q '"valid":true' "$work/receipt.json"
        grep -q '"verdict":"pass"' "$work/receipt.json"
        grep -q '"complete":false' "$work/receipt.json"
        grep -q '"upstream_executed":false' "$work/receipt.json"
        grep -q '"artifact_available":false' "$work/receipt.json"
        grep -q '"planted_drift_detected":true' "$work/receipt.json"
        grep -q '"restated_observation_rejected":true' "$work/receipt.json"
        grep -q '"restated_native_expectation_rejected":true' "$work/receipt.json"
        for case in \
          clean \
          missing_marker \
          duplicate_marker \
          moved_span \
          changed_requirement_body \
          schema_version_drift \
          unicode_crlf \
          cfg_not_any
        do
          grep -q "\"id\":\"$case\"" "$work/receipt.json"
        done

        grep -q '"comparison":"agreement"' "$work/receipt.json"
        grep -q '"comparison":"expected_divergence"' "$work/receipt.json"
        grep -q '"comparison":"comparison_unsupported"' "$work/receipt.json"
        grep -q '"native_semantic":"current"' "$work/receipt.json"
        grep -q '"native_semantic":"stale_item"' "$work/receipt.json"
        grep -q '"native_semantic":"stale_requirement"' "$work/receipt.json"
        grep -q '"native_semantic":"unsupported"' "$work/receipt.json"

        grep -q '"valid": true' "$work/observations/clean/stdout.json"
        grep -q 'trace_index.source_stale' \
          "$work/observations/missing_marker/stdout.json"
        grep -q 'trace_index.source_unexpected' \
          "$work/observations/duplicate_marker/stdout.json"
        grep -q 'trace_index.source_stale' \
          "$work/observations/moved_span/stdout.json"
        grep -q 'trace_index.registry_stale' \
          "$work/observations/changed_requirement_body/stdout.json"
        grep -q 'trace_index.schema_unsupported' \
          "$work/observations/schema_version_drift/stdout.json"
        test -f "$work/observations/schema_version_drift/stderr.txt"
        test ! -s "$work/observations/schema_version_drift/stderr.txt"
        test "$(cat "$work/observations/schema_version_drift/exit.txt")" = "1"
        grep -q '"valid": true' "$work/observations/unicode_crlf/stdout.json"
        grep -q '"valid": true' "$work/observations/cfg_not_any/stdout.json"

        find "$fixtures" -type f -print0 | sort -z | xargs -0 sha256sum \
          > "$work/fixtures-after.sha256"
        cmp "$work/fixtures-before.sha256" "$work/fixtures-after.sha256"

        cp -r "$fixtures" restated-fixtures
        jq '(.cases[] | select(.id == "missing_marker") | .buoy_observation.semantic) = "current"' \
          restated-fixtures/manifest.json > restated-manifest.json
        mv restated-manifest.json restated-fixtures/manifest.json
        if "$cairn" traceability compare \
          --root . \
          --fixtures restated-fixtures \
          --out "$work/restated-receipt.json" \
          > "$work/restated-stdout.json"
        then
          echo "expected a restated mutation observation to be rejected" >&2
          exit 1
        fi
        grep -q '"valid":false' "$work/restated-receipt.json"
        grep -q 'comparison.mutation_restated' "$work/restated-receipt.json"

        mkdir -p "$out"
        cp -r "$work"/* "$out"/
      '';

  rename-classification =
    pkgs.runCommand "cairn-rename-classification"
      {
        nativeBuildInputs = [ ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        ${cairnPkg}/bin/cairn rename-classification >"$TMPDIR/cairn-rename-classification.json"
        touch $out
      '';

  self-dogfood = pkgs.rustPlatform.buildRustPackage {
    pname = "cairn-self-dogfood";
    version = "0.1.0";
    src = self;
    cargoLock = rustCargoLock;
    cargoBuildFlags = [
      "-p"
      "cairn-cli"
      "--features"
      "redb-registry"
    ];
    nativeCheckInputs = [
      pkgs.jq
      (nickelCohort system)
    ];
    doCheck = true;
    checkPhase = ''
      runHook preCheck
      ${cairnPkg}/bin/cairn policy export --check
      cairn=target/${pkgs.stdenv.hostPlatform.config}/release/cairn
      $cairn policy >"$TMPDIR/cairn-policy.json"
      scratch=$(mktemp -d)
      $cairn init --root "$scratch" >"$TMPDIR/cairn-init.json"
      $cairn change create native-lifecycle --root "$scratch" >"$TMPDIR/cairn-change-create.json"
      $cairn change list --root "$scratch" >"$TMPDIR/cairn-change-list.json"
      $cairn change show native-lifecycle --root "$scratch" >"$TMPDIR/cairn-change-show.json"
      $cairn status --root "$scratch" >"$TMPDIR/cairn-scratch-status.json"
      # r[verify cairn.supersede.repo_native_only.doctor] r[verify cairn.supersede.repo_native_verification.import]
      $cairn doctor --root . >"$TMPDIR/cairn-doctor.json"
      $cairn status --root . >"$TMPDIR/cairn-status.json"
      $cairn validate --root . --strict >"$TMPDIR/cairn-validate.json"
      $cairn status --root fixtures/basic >"$TMPDIR/cairn-fixture-status.json"
      registry_store=$(mktemp --suffix=.redb)
      rm -f "$registry_store"
      $cairn registry import --scope workspace:self-dogfood --adapter redb.v1 --store "$registry_store" --ingest cairn.canonical-records.v1 --input fixtures/global-registry/canonical-records.json --execute >"$TMPDIR/cairn-registry-import.json"
      $cairn registry query --scope workspace:self-dogfood --adapter redb.v1 --registry "$registry_store" --tag operator:channel=dev >"$TMPDIR/cairn-registry-query.json"
      $cairn registry graph --scope workspace:self-dogfood --adapter redb.v1 --registry "$registry_store" --profile change-dependencies >"$TMPDIR/cairn-registry-graph.json"
      $cairn registry export --scope workspace:self-dogfood --adapter redb.v1 --registry "$registry_store" --output "$TMPDIR/cairn-registry-export.json" --execute >"$TMPDIR/cairn-registry-export-receipt.json"
      $cairn registry verify --registry "$TMPDIR/cairn-registry-export.json" >"$TMPDIR/cairn-registry-verify.json"
      legacy=$(mktemp -d)
      cp -R fixtures/basic/. "$legacy"/
      rm -rf "$legacy/.cairn"
      $cairn status --root "$legacy" >"$TMPDIR/cairn-legacy-status.json"
      # r[verify cairn.lifecycle_directory.legacy_migration]
      legacy_cairn=$(mktemp -d)
      cp -R fixtures/basic/. "$legacy_cairn"/
      mv "$legacy_cairn/.cairn" "$legacy_cairn/cairn"
      if $cairn status --root "$legacy_cairn" >"$TMPDIR/cairn-old-directory-status.json" 2>"$TMPDIR/cairn-old-directory-status.stderr"; then
        echo "legacy-only Cairn status unexpectedly succeeded" >&2
        exit 1
      fi
      grep -F 'cairn.lifecycle_directory.migration_required' "$TMPDIR/cairn-old-directory-status.stderr"
      $cairn migrate cairn --root "$legacy_cairn" >"$TMPDIR/cairn-migrate-old-directory-plan.json"
      old_directory_plan_hash=$(jq -r .plan_hash "$TMPDIR/cairn-migrate-old-directory-plan.json")
      $cairn migrate cairn --root "$legacy_cairn" --execute --plan-hash "$old_directory_plan_hash" >"$TMPDIR/cairn-migrate-old-directory-execute.json"
      $cairn status --root "$legacy_cairn" >"$TMPDIR/cairn-migrated-old-directory-status.json"
      legacy_ironspec=$(mktemp -d)
      cp -R fixtures/basic/. "$legacy_ironspec"/
      mv "$legacy_ironspec/.cairn" "$legacy_ironspec/ironspec"
      $cairn status --root "$legacy_ironspec" >"$TMPDIR/cairn-legacy-ironspec-status.json"
      $cairn migrate ironspec --root "$legacy_ironspec" >"$TMPDIR/cairn-migrate-ironspec-plan.json"
      ironspec_plan_hash=$(jq -r .plan_hash "$TMPDIR/cairn-migrate-ironspec-plan.json")
      $cairn migrate ironspec --root "$legacy_ironspec" --execute --plan-hash "$ironspec_plan_hash" >"$TMPDIR/cairn-migrate-ironspec-execute.json"
      $cairn migrate openspec --root "$legacy" >"$TMPDIR/cairn-migrate-plan.json"
      openspec_plan_hash=$(jq -r .plan_hash "$TMPDIR/cairn-migrate-plan.json")
      $cairn migrate openspec --root "$legacy" --execute --plan-hash "$openspec_plan_hash" >"$TMPDIR/cairn-migrate-execute.json"
      $cairn status --root "$legacy" >"$TMPDIR/cairn-native-status.json"
      $cairn change list --root fixtures/basic >"$TMPDIR/cairn-fixture-change-list.json"
      $cairn change show demo --root fixtures/basic >"$TMPDIR/cairn-fixture-change-show.json"
      $cairn spec list --root fixtures/basic >"$TMPDIR/cairn-fixture-spec-list.json"
      $cairn spec show demo --root fixtures/basic >"$TMPDIR/cairn-fixture-spec-show.json"
      $cairn sync demo --root fixtures/basic >"$TMPDIR/cairn-fixture-sync.json"
      $cairn archive demo --root fixtures/basic >"$TMPDIR/cairn-fixture-archive.json"
      $cairn archive ready --root fixtures/archive-ready >"$TMPDIR/cairn-archive-ready.json"
      $cairn sync no-delta --root fixtures/no-delta >"$TMPDIR/cairn-no-delta-sync.json"
      $cairn archive no-delta --root fixtures/no-delta >"$TMPDIR/cairn-no-delta-archive.json"
      $cairn sync missing --root fixtures/missing-artifacts >"$TMPDIR/cairn-missing-artifacts-sync.json"
      runHook postCheck
    '';
  };
}
