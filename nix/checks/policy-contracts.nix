{
  inputs,
  pkgs,
  nickelCohort,
}:
let
  inherit (inputs) self;
  system = pkgs.stdenv.hostPlatform.system;
  exactNickel = nickelCohort system;
  cairnPkg = self.packages.${system}.cairn;
in
{
  # r[verify cairn.supersede.rust_nickel_only_gates.no_python_scripts]
  policy-fresh =
    pkgs.runCommand "cairn-policy-fresh"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        ${cairnPkg}/bin/cairn policy export --check
        touch $out
      '';

  # r[verify cairn.unified_readiness.conformance]
  readiness-policy-fresh =
    pkgs.runCommand "cairn-readiness-policy-fresh"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        cp -r ${self}/cairn-policy policy
        chmod -R u+w policy
        nickel export --format json --field policy policy/readiness.ncl > readiness.json
        cmp readiness.json policy/generated/readiness.json
        nickel export --format json --field view_policy policy/readiness.ncl > readiness-view.json
        cmp readiness-view.json policy/generated/readiness-view.json
        nickel export --format json policy/fixtures/readiness-positive.ncl > positive.json
        if nickel export --format json policy/fixtures/readiness-negative.ncl > negative.json 2> negative.err; then
          echo "expected readiness authority rejection" >&2
          exit 1
        fi
        grep -q 'advisory' negative.err
        if nickel export --format json policy/fixtures/readiness-view-negative.ncl > view-negative.json 2> view-negative.err; then
          echo "expected readiness selector rejection" >&2
          exit 1
        fi
        grep -q 'DetailKind' view-negative.err
        substituteInPlace policy/readiness.ncl \
          --replace-fail 'max_blockers | Positive = 512' 'max_blockers | Positive = 511'
        nickel export --format json --field policy policy/readiness.ncl > drift.json
        if cmp -s drift.json policy/generated/readiness.json; then
          echo "expected readiness policy drift" >&2
          exit 1
        fi
        substituteInPlace policy/readiness.ncl \
          --replace-fail 'max_bytes = 16384' 'max_bytes = 16383'
        nickel export --format json --field view_policy policy/readiness.ncl > view-drift.json
        if cmp -s view-drift.json policy/generated/readiness-view.json; then
          echo "expected readiness view policy drift" >&2
          exit 1
        fi
        touch $out
      '';

  # r[verify cairn.agent_efficiency.conformance]
  agent-benchmark-contracts =
    pkgs.runCommand "cairn-agent-benchmark-contracts"
      {
        nativeBuildInputs = [
          exactNickel
          pkgs.jq
        ];
      }
      ''
        cp -r ${self}/cairn-policy policy
        cp -r ${self}/contracts contracts
        mkdir fixtures
        cp -r ${self}/fixtures/agent-benchmark fixtures/agent-benchmark
        chmod -R u+w policy
        nickel export --format json policy/agent-benchmark.ncl | jq -S . > benchmark-policy.json
        cmp benchmark-policy.json policy/generated/agent-benchmark.json
        for fixture in positive-input positive-comparison; do
          nickel export --format json "fixtures/agent-benchmark/$fixture.ncl" | jq -S . > "$fixture.json"
          cmp "$fixture.json" "fixtures/agent-benchmark/$fixture.json"
        done
        for fixture in fixtures/agent-benchmark/negative-*.ncl; do
          if nickel export --format json "$fixture" > negative.json 2> negative.err; then
            echo "expected benchmark contract rejection: $fixture" >&2
            exit 1
          fi
          test -s negative.err
        done
        substituteInPlace policy/agent-benchmark.ncl \
          --replace-fail 'max_repetitions = 16,' 'max_repetitions = 15,'
        nickel export --format json policy/agent-benchmark.ncl | jq -S . > drift.json
        if cmp -s drift.json policy/generated/agent-benchmark.json; then
          echo "expected benchmark policy drift" >&2
          exit 1
        fi
        touch $out
      '';

  # r[verify cairn.assurance_targets.contract]
  # r[verify cairn.assurance_targets.projection]
  assurance-targets-contracts =
    pkgs.runCommand "cairn-assurance-targets-contracts"
      {
        nativeBuildInputs = [
          exactNickel
          pkgs.jq
        ];
      }
      ''
        cp -r ${self}/cairn-policy policy
        cp -r ${self}/contracts contracts
        mkdir fixtures
        cp -r ${self}/fixtures/assurance-targets fixtures/assurance-targets
        chmod -R u+w policy
        nickel export --format json policy/assurance-targets.ncl | jq -S . > targets-policy.json
        cmp targets-policy.json policy/generated/assurance-targets.json
        for fixture in targets generated contract; do
          nickel export --format json "fixtures/assurance-targets/octet-example/$fixture.ncl" | jq -S . > "$fixture.json"
          cmp "$fixture.json" "fixtures/assurance-targets/octet-example/$fixture.json"
        done
        nickel export --format json fixtures/assurance-targets/registry-derived/targets.ncl | jq -S . > registry-derived.json
        cmp registry-derived.json fixtures/assurance-targets/octet-example/targets.json
        test "$(jq '.clauses | length' contract.json)" = 1
        jq -S '.clauses[0]' contract.json > clause-0.json
        cmp clause-0.json fixtures/assurance-targets/octet-example/octet-clause-0.json
        jq -S '{contract_id, reviewed_specification, assumptions, exclusions, non_claims}' contract.json > contract-meta.json
        cmp contract-meta.json fixtures/assurance-targets/octet-example/octet-contract-meta.json
        for fixture in fixtures/assurance-targets/negative-*.ncl; do
          if nickel export --format json "$fixture" > negative.json 2> negative.err; then
            echo "expected assurance targets rejection: $fixture" >&2
            exit 1
          fi
          test -s negative.err
        done
        substituteInPlace policy/assurance-targets.ncl \
          --replace-fail 'max_contracts = 64,' 'max_contracts = 63,'
        nickel export --format json policy/assurance-targets.ncl | jq -S . > drift.json
        if cmp -s drift.json policy/generated/assurance-targets.json; then
          echo "expected assurance targets policy drift" >&2
          exit 1
        fi
        touch $out
      '';

  # r[verify cairn.agent_workflow_readiness.compatibility]
  workflow-readiness-policy-fresh =
    pkgs.runCommand "cairn-workflow-readiness-policy-fresh"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        cp -r ${self}/cairn-policy policy
        chmod -R u+w policy
        nickel export --format json --field policy policy/workflow-readiness.ncl > workflow-readiness.json
        cmp workflow-readiness.json policy/generated/workflow-readiness.json
        nickel export --format json policy/fixtures/workflow-readiness-positive.ncl > positive.json
        if nickel export --format json policy/fixtures/workflow-readiness-negative.ncl > negative.json 2> negative.err; then
          echo "expected duplicate change selector rejection" >&2
          exit 1
        fi
        substituteInPlace policy/workflow-readiness.ncl \
          --replace-fail 'max_actions | Positive = 128' 'max_actions | Positive = 127'
        nickel export --format json --field policy policy/workflow-readiness.ncl > drift.json
        if cmp -s drift.json policy/generated/workflow-readiness.json; then
          echo "expected workflow readiness policy drift" >&2
          exit 1
        fi
        touch $out
      '';

  # r[verify cairn.incremental_observations.conformance]
  incremental-observations-policy-fresh =
    pkgs.runCommand "cairn-incremental-observations-policy-fresh"
      { nativeBuildInputs = [ exactNickel ]; }
      ''
        cp -r ${self}/cairn-policy policy
        chmod -R u+w policy
        nickel export --format json --field policy policy/incremental-observations.ncl > incremental-observations.json
        cmp incremental-observations.json policy/generated/incremental-observations.json
        nickel export --format json policy/fixtures/incremental-observations-positive.ncl > positive.json
        if nickel export --format json policy/fixtures/incremental-observations-negative.ncl > negative.json 2> negative.err; then
          echo "expected incremental observation bound rejection" >&2
          exit 1
        fi
        substituteInPlace policy/incremental-observations.ncl \
          --replace-fail 'default_page_entries = 32' 'default_page_entries = 31'
        nickel export --format json --field policy policy/incremental-observations.ncl > drift.json
        if cmp -s drift.json policy/generated/incremental-observations.json; then
          echo "expected incremental observation policy drift" >&2
          exit 1
        fi
        touch $out
      '';

  # r[verify cairn.targeted_context.conformance]
  targeted-context-policy-fresh =
    pkgs.runCommand "cairn-targeted-context-policy-fresh"
      { nativeBuildInputs = [ exactNickel ]; }
      ''
        cp -r ${self}/cairn-policy policy
        chmod -R u+w policy
        nickel export --format json --field policy policy/targeted-context.ncl > targeted-context.json
        cmp targeted-context.json policy/generated/targeted-context.json
        nickel export --format json policy/fixtures/targeted-context-positive.ncl > positive.json
        if nickel export --format json policy/fixtures/targeted-context-negative.ncl > negative.json 2> negative.err; then
          echo "expected targeted-context bound rejection" >&2
          exit 1
        fi
        substituteInPlace policy/targeted-context.ncl \
          --replace-fail 'max_selected_bytes = 65536' 'max_selected_bytes = 65535'
        nickel export --format json --field policy policy/targeted-context.ncl > drift.json
        if cmp -s drift.json policy/generated/targeted-context.json; then
          echo "expected targeted-context policy drift" >&2
          exit 1
        fi
        touch $out
      '';

  # r[verify cairn.mcp_projection.profile]
  mcp-response-policy-fresh =
    pkgs.runCommand "cairn-mcp-response-policy-fresh"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        cp -r ${self}/cairn-policy policy
        chmod -R u+w policy
        nickel typecheck policy/mcp-response-profile.ncl
        nickel export --format json policy/mcp-response-profile.ncl > response-profile.json
        cmp response-profile.json policy/generated/mcp-response-profile.json
        substituteInPlace policy/mcp-response-profile.ncl \
          --replace-fail 'max_summary_bytes = 256' 'max_summary_bytes = 255'
        nickel export --format json policy/mcp-response-profile.ncl > drift.json
        if cmp -s drift.json policy/generated/mcp-response-profile.json; then
          echo "expected MCP response policy drift" >&2
          exit 1
        fi
        touch $out
      '';

  # r[verify cairn.adoption_report.inputs]
  # r[verify cairn.adoption_report.stages]
  adoption-report-contracts =
    pkgs.runCommand "cairn-adoption-report-contracts"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        cp -r ${self}/cairn-policy policy
        chmod -R u+w policy
        nickel export --format json --field policy policy/adoption-report.ncl > adoption-policy.json
        nickel export --format json policy/fixtures/adoption-report-positive.ncl > positive.json
        if nickel export --format json policy/fixtures/adoption-report-negative.ncl > negative.json 2> negative.err; then
          echo "expected adoption report bound rejection" >&2
          exit 1
        fi
        grep -q 'max_relationships' negative.err
        touch $out
      '';

  authenticated-policy-profiles-fresh =
    pkgs.runCommand "cairn-authenticated-policy-profiles-fresh"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        # r[verify cairn.stack_provenance_gates.authenticated_inputs.policy_identity]
        nickel export --format json cairn-policy/stack-provenance-authentication-profile.ncl > stack-profile.json
        nickel export --format json cairn-policy/function-address-authentication-profile.ncl > function-profile.json
        cmp stack-profile.json cairn-policy/generated/stack-provenance-authentication-profile.json
        cmp function-profile.json cairn-policy/generated/function-address-authentication-profile.json
        touch $out
      '';

  mcp-discovery-policy-fresh =
    pkgs.runCommand "cairn-mcp-discovery-policy-fresh"
      { nativeBuildInputs = [ exactNickel ]; }
      ''
        # r[verify cairn.mcp_discovery.profiles]
        nickel export --format json ${self}/cairn-policy/mcp-discovery.ncl > discovery.json
        cmp discovery.json ${self}/cairn-policy/generated/mcp-discovery.json
        touch $out
      '';

  # r[verify cairn.selected_work.contract]
  # r[verify cairn.selected_work.obligations]
  selected-work-contracts =
    pkgs.runCommand "cairn-selected-work-contracts"
      { nativeBuildInputs = [ exactNickel ]; }
      ''
        cp -r ${self}/cairn-policy policy
        cp -r ${self}/contracts contracts
        chmod -R u+w policy
        nickel typecheck contracts/selected-work.ncl
        nickel export --format json policy/selected-work.ncl > selected-work.json
        cmp selected-work.json policy/generated/selected-work.json
        nickel export --format json policy/fixtures/selected-work-positive.ncl > positive.json
        if nickel export --format json policy/fixtures/selected-work-negative.ncl > negative.json 2> negative.err; then
          echo "expected forged obligation state rejection" >&2
          exit 1
        fi
        grep -q 'state' negative.err
        substituteInPlace policy/selected-work.ncl \
          --replace-fail '= selected.max_units,' '= 511,'
        nickel export --format json policy/selected-work.ncl > drift.json
        if cmp -s drift.json policy/generated/selected-work.json; then
          echo "expected selected-work policy drift" >&2
          exit 1
        fi
        touch $out
      '';

  policy-stale-detects-drift =
    pkgs.runCommand "cairn-policy-stale-detects-drift"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        # r[verify cairn.supersede.deterministic_gates.policy_freshness]
        substituteInPlace cairn-policy/default.ncl \
          --replace-fail 'name = "cairn-default"' 'name = "cairn-default-stale-probe"'
        if ${cairnPkg}/bin/cairn policy export --check >policy-check.out 2>policy-check.err; then
          echo "expected stale generated policy check to fail" >&2
          exit 1
        fi
        grep -q "generated policy is stale" policy-check.err
        touch $out
      '';

  packaged-policy-export-runtime =
    pkgs.runCommand "cairn-packaged-policy-export-runtime"
      {
        nativeBuildInputs = [ ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        # r[verify cairn.supersede.policy_export_packaged_runtime.check]
        ${pkgs.coreutils}/bin/env -i \
          HOME="$TMPDIR" \
          PATH=${pkgs.coreutils}/bin \
          ${cairnPkg}/bin/cairn \
          policy export --check >packaged-policy-export.out
        grep -q "policy fresh: cairn-policy/generated/cairn-policy.json" packaged-policy-export.out
        touch $out
      '';

  prose-profile-export =
    pkgs.runCommand "cairn-prose-profile-export"
      { nativeBuildInputs = [ ]; }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        cairn=${cairnPkg}/bin/cairn
        # r[verify cairn.prose_workflow.configuration]
        # r[verify cairn.prose_workflow.verification]
        "$cairn" prose profiles export --check
        "$cairn" prose profiles export --source cairn-policy/fixtures/prose-valid.ncl --output cairn-policy/generated/prose-probe.json
        if "$cairn" prose profiles export --source cairn-policy/fixtures/prose-invalid-selector.ncl --output cairn-policy/generated/prose-invalid.json; then
          echo "unknown prose rule selector was accepted" >&2
          exit 1
        fi
        printf '\n' >> cairn-policy/generated/prose.json
        if "$cairn" prose profiles export --check; then
          echo "stale prose profile export was accepted" >&2
          exit 1
        fi
        touch $out
      '';

  claim-units =
    pkgs.runCommand "cairn-claim-units"
      {
        nativeBuildInputs = [
          exactNickel
          pkgs.jq
        ];
      }
      ''
        nickel export --format json ${self}/.cairn/claim-units.ncl > claim-units.json
        test "$(jq -r '.schema_version' claim-units.json)" = "1"
        test "$(jq '.units | length' claim-units.json)" -gt 0
        test "$(jq '.generated | length' claim-units.json)" -gt 0
        test "$(jq '.shared_append | length' claim-units.json)" -gt 0
        touch "$out"
      '';
}
